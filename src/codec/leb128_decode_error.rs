// =============================================================================
//    Copyright (c) 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================
use core::fmt;
use core::fmt::Display;
use core::fmt::Formatter;
use core::num::NonZeroUsize;
use std::error::Error;

use qubit_utils::nonzero;

use super::internal::leb128_decode_error_details::Leb128DecodeErrorDetails;
use crate::Leb128DecodeErrorKind;

/// Error reported while decoding a LEB128 integer from a byte buffer.
///
/// # Examples
///
/// ```
/// use core::num::NonZeroUsize;
/// use qubit_codec_binary::Leb128DecodeError;
///
/// let error = Leb128DecodeError::incomplete(
///     4,
///     NonZeroUsize::new(3).expect("three is non-zero"),
///     1,
/// );
/// assert_eq!(error.start_index(), 4);
/// assert_eq!(error.required().map(NonZeroUsize::get), Some(3));
/// assert_eq!(error.additional().map(NonZeroUsize::get), Some(2));
/// ```
#[must_use]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Leb128DecodeError {
    /// Absolute byte index where the attempted value starts.
    start_index: usize,
    /// Absolute byte index where the error became observable.
    error_index: usize,
    /// Kind-specific context for the decode failure.
    details: Leb128DecodeErrorDetails,
}

impl Leb128DecodeError {
    /// Creates an incomplete-input decoding error.
    ///
    /// # Parameters
    ///
    /// - `start_index`: Byte index where the incomplete value starts.
    /// - `required`: Non-zero lower bound for total bytes that must be readable
    ///   from `start_index` before decoding can make progress.
    /// - `available`: Bytes currently available from `start_index`.
    ///
    /// # Returns
    ///
    /// Returns an error carrying incomplete-input context.
    ///
    /// # Panics
    ///
    /// Panics when `required <= available`, or when the one-past-available
    /// error boundary overflows `usize`.
    pub const fn incomplete(start_index: usize, required: NonZeroUsize, available: usize) -> Self {
        assert!(
            required.get() > available,
            "incomplete LEB128 required bytes must exceed available bytes",
        );
        Self {
            start_index,
            error_index: add_offset(start_index, available),
            details: Leb128DecodeErrorDetails::Incomplete { required, available },
        }
    }

    /// Creates a malformed-input decoding error.
    ///
    /// # Parameters
    ///
    /// - `start_index`: Byte index where the malformed value starts.
    /// - `error_index`: Byte index at which the malformed input was detected.
    /// - `consumed`: Non-zero bytes the caller may consume to make progress.
    ///
    /// # Returns
    ///
    /// Returns an error carrying malformed-input context.
    ///
    /// # Panics
    ///
    /// Panics when the inclusive consumed interval's last index,
    /// `start_index + (consumed - 1)`, overflows `usize`, or when
    /// `error_index` is outside that interval. The last index may be
    /// `usize::MAX`.
    pub const fn malformed(start_index: usize, error_index: usize, consumed: NonZeroUsize) -> Self {
        assert_error_index_in_consumed_span(start_index, error_index, consumed);
        Self {
            start_index,
            error_index,
            details: Leb128DecodeErrorDetails::Invalid {
                kind: Leb128DecodeErrorKind::Malformed,
                consumed,
            },
        }
    }

    /// Creates a non-canonical-input decoding error.
    ///
    /// # Parameters
    ///
    /// - `start_index`: Byte index where the non-canonical value starts.
    /// - `consumed`: Non-zero bytes the caller may consume to make progress.
    ///
    /// # Returns
    ///
    /// Returns an error carrying non-canonical-input context.
    ///
    /// # Panics
    ///
    /// Panics when the last consumed byte index overflows `usize`.
    pub const fn noncanonical(start_index: usize, consumed: NonZeroUsize) -> Self {
        Self {
            start_index,
            error_index: last_consumed_index(start_index, consumed),
            details: Leb128DecodeErrorDetails::Invalid {
                kind: Leb128DecodeErrorKind::NonCanonical,
                consumed,
            },
        }
    }

    /// Returns the decoding error kind.
    ///
    /// # Returns
    ///
    /// Returns [`Leb128DecodeErrorKind::Incomplete`] for an incomplete prefix,
    /// or the specific invalid-input kind for a rejected payload.
    #[inline]
    pub const fn kind(self) -> Leb128DecodeErrorKind {
        match self.details {
            Leb128DecodeErrorDetails::Incomplete { .. } => Leb128DecodeErrorKind::Incomplete,
            Leb128DecodeErrorDetails::Invalid { kind, .. } => kind,
        }
    }

    /// Returns the absolute byte index where the attempted value starts.
    ///
    /// # Returns
    ///
    /// Returns the byte offset at which decoding began.
    #[must_use]
    #[inline]
    pub const fn start_index(self) -> usize {
        self.start_index
    }

    /// Returns the absolute byte index where the error was detected.
    ///
    /// # Returns
    ///
    /// Returns the byte index that made the error observable. For incomplete
    /// input this is the one-past-available boundary where the next byte would
    /// be required, so it may be equal to the input length visible to the
    /// caller.
    #[must_use]
    #[inline]
    pub const fn error_index(self) -> usize {
        self.error_index
    }

    /// Returns bytes that may be consumed after an invalid-input error.
    ///
    /// # Returns
    ///
    /// Returns `Some(consumed)` for invalid input, or `None` for incomplete
    /// input.
    ///
    /// An unterminated over-width value may leave its tail unread after this
    /// count. Advancing by the reported count does not establish the start of
    /// the next protocol field. Recover only at an outer framing boundary or
    /// a trusted checkpoint. The codec itself does not advance a caller-owned
    /// cursor.
    ///
    /// # Examples
    ///
    /// ```
    /// use qubit_codec_binary::Leb128Codec;
    /// use qubit_codec_binary::Leb128DecodeErrorKind;
    /// use qubit_codec_binary::NonStrict;
    ///
    /// let input = [0x80, 0x80, 0x01, 0x2a];
    /// // SAFETY: The non-empty slice provides the required first readable byte.
    /// let error = unsafe { Leb128Codec::<u8, NonStrict>::decode(&input, 0) }
    ///     .expect_err("u8 cannot use two unterminated LEB128 bytes");
    /// assert_eq!(Leb128DecodeErrorKind::Malformed, error.kind());
    /// assert_eq!(Some(2), error.consumed().map(|count| count.get()));
    /// // The unread 0x01 may still belong to the rejected over-width value.
    /// // An outer framing boundary is needed before decoding the next field.
    /// ```
    #[inline]
    pub const fn consumed(self) -> Option<NonZeroUsize> {
        match self.details {
            Leb128DecodeErrorDetails::Incomplete { .. } => None,
            Leb128DecodeErrorDetails::Invalid { consumed, .. } => Some(consumed),
        }
    }

    /// Returns whether this error reports an incomplete input prefix.
    ///
    /// # Returns
    ///
    /// Returns `true` only for an incomplete input prefix.
    #[must_use]
    #[inline]
    pub const fn is_incomplete(self) -> bool {
        matches!(self.details, Leb128DecodeErrorDetails::Incomplete { .. })
    }

    /// Returns whether this error reports malformed input.
    ///
    /// # Returns
    ///
    /// Returns `true` only for a malformed payload.
    #[must_use]
    #[inline]
    pub const fn is_malformed(self) -> bool {
        matches!(
            self.details,
            Leb128DecodeErrorDetails::Invalid {
                kind: Leb128DecodeErrorKind::Malformed,
                ..
            }
        )
    }

    /// Returns whether this error reports a non-canonical representation.
    ///
    /// # Returns
    ///
    /// Returns `true` only for a non-canonical payload rejected by strict
    /// decoding.
    #[must_use]
    #[inline]
    pub const fn is_noncanonical(self) -> bool {
        matches!(
            self.details,
            Leb128DecodeErrorDetails::Invalid {
                kind: Leb128DecodeErrorKind::NonCanonical,
                ..
            }
        )
    }

    /// Returns a lower bound for bytes required to continue incomplete
    /// decoding.
    ///
    /// # Returns
    ///
    /// Returns `Some(required)` for incomplete input, or `None` otherwise. The
    /// returned value is a non-zero lower bound for the total readable bytes
    /// required from [`Self::start_index`] before decoding can make progress;
    /// it does not guarantee that the value will be complete at exactly that
    /// length.
    #[inline]
    pub const fn required(self) -> Option<NonZeroUsize> {
        match self.details {
            Leb128DecodeErrorDetails::Incomplete { required, .. } => Some(required),
            Leb128DecodeErrorDetails::Invalid { .. } => None,
        }
    }

    /// Returns additional bytes required to continue incomplete decoding.
    ///
    /// # Returns
    ///
    /// Returns `Some(additional)` for incomplete input, or `None` otherwise.
    /// The value is `required - available` and is guaranteed to be non-zero.
    #[inline]
    pub const fn additional(self) -> Option<NonZeroUsize> {
        match self.details {
            Leb128DecodeErrorDetails::Incomplete { required, available } => {
                let additional = required.get() - available;
                Some(nonzero(additional))
            }
            Leb128DecodeErrorDetails::Invalid { .. } => None,
        }
    }

    /// Returns bytes available for an incomplete value.
    ///
    /// # Returns
    ///
    /// Returns `Some(available)` for incomplete input, or `None` otherwise.
    #[inline]
    pub const fn available(self) -> Option<usize> {
        match self.details {
            Leb128DecodeErrorDetails::Incomplete { available, .. } => Some(available),
            Leb128DecodeErrorDetails::Invalid { .. } => None,
        }
    }
}

impl Display for Leb128DecodeError {
    /// Formats the error with its kind, byte positions, and recovery context.
    ///
    /// # Parameters
    ///
    /// - `formatter`: Destination formatter for the error message.
    ///
    /// # Errors
    ///
    /// Returns [`fmt::Error`] if writing the formatted message fails.
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self.details {
            Leb128DecodeErrorDetails::Incomplete { required, available } => {
                write!(
                    formatter,
                    "{} at byte {}: need at least {} bytes, only {} available (next byte boundary {})",
                    Leb128DecodeErrorKind::Incomplete,
                    self.start_index,
                    required,
                    available,
                    self.error_index,
                )
            }
            Leb128DecodeErrorDetails::Invalid { kind, consumed } => {
                write!(
                    formatter,
                    "{} at byte {}: detected at byte {}; consumable byte count: {}",
                    kind, self.start_index, self.error_index, consumed,
                )
            }
        }
    }
}

impl Error for Leb128DecodeError {}

/// Adds an absolute byte offset to an index.
///
/// # Parameters
///
/// - `index`: Base byte index.
/// - `offset`: Byte offset to add.
///
/// # Returns
///
/// Returns `index + offset`.
///
/// # Panics
///
/// Panics when the sum overflows `usize`.
const fn add_offset(index: usize, offset: usize) -> usize {
    match index.checked_add(offset) {
        Some(value) => value,
        None => panic!("LEB128 byte index overflow"),
    }
}

/// Returns the absolute index of the last consumed byte.
///
/// # Parameters
///
/// - `start_index`: Byte index where the value starts.
/// - `consumed`: Non-zero number of consumed bytes.
///
/// # Returns
///
/// Returns `start_index + consumed - 1`.
///
/// # Panics
///
/// Panics when the index overflows `usize`.
const fn last_consumed_index(start_index: usize, consumed: NonZeroUsize) -> usize {
    add_offset(start_index, consumed.get() - 1)
}

/// Validates that an error index lies inside a consumed byte span.
///
/// # Parameters
///
/// - `start_index`: Byte index where the value starts.
/// - `error_index`: Byte index where the error was detected.
/// - `consumed`: Non-zero number of consumed bytes.
///
/// # Panics
///
/// Panics when `error_index` is before `start_index` or after the last consumed
/// byte.
const fn assert_error_index_in_consumed_span(start_index: usize, error_index: usize, consumed: NonZeroUsize) {
    let last_index = last_consumed_index(start_index, consumed);
    assert!(
        error_index >= start_index,
        "LEB128 error index must not precede value start",
    );
    assert!(
        error_index <= last_index,
        "LEB128 error index must lie inside consumed input",
    );
}
