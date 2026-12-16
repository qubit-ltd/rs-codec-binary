// =============================================================================
//    Copyright (c) 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

use core::convert::Infallible;
use core::hash::Hash;
use core::hash::Hasher;
use core::marker::PhantomData;
use core::num::NonZeroUsize;

use qubit_codec::BigEndian;
use qubit_codec::ByteOrderSpec;
use qubit_codec::Codec;
use qubit_codec::DecodeFailure;
use qubit_codec::LittleEndian;
use qubit_codec::NativeEndian;
use qubit_utils::UncheckedSlice;
use qubit_utils::nonzero;

/// Type-level unchecked binary codec for one scalar type and one byte order.
///
/// `BinaryCodec` is intentionally a zero-sized codec type. It exposes
/// type-level unchecked helpers for direct hot-path use and also implements
/// [`Codec`] for generic codec pipelines. Callers must validate buffer lengths
/// before entering the hot path.
///
/// # Type Parameters
///
/// - `T`: Scalar value type to decode from bytes and encode into bytes.
/// - `O`: Type-level byte order marker. Multi-byte scalar implementations use
///   [`BigEndian`], [`LittleEndian`], or [`NativeEndian`]. Prefer big- or
///   little-endian formats for persistent and cross-platform data;
///   native-endian encoding is only suitable for platform-local data. Single-
///   byte scalar implementations accept any [`ByteOrderSpec`] marker because
///   byte order does not affect one-byte values.
///
/// # Trait Bounds
///
/// The manual [`Hash`] implementation has no bounds on `T` or `O`. The derived
/// `PartialEq` and `Eq` implementations require the corresponding traits on
/// both type parameters. Generic uses such as `HashMap` still require `Eq`
/// even though hashing itself has no type-parameter bounds.
///
/// # Examples
///
/// ```
/// use qubit_codec::BigEndian;
/// use qubit_codec_binary::BinaryCodec;
///
/// let mut output = [0_u8; BinaryCodec::<u32, BigEndian>::MAX_ENCODE_UNITS_PER_VALUE];
/// let written = unsafe {
///     BinaryCodec::<u32, BigEndian>::encode(0x0102_0304, &mut output, 0)
/// };
/// assert_eq!(4, written);
/// assert_eq!([1, 2, 3, 4], output);
///
/// let (decoded, consumed) = unsafe {
///     BinaryCodec::<u32, BigEndian>::decode(&output, 0)
/// };
/// assert_eq!(0x0102_0304, decoded);
/// assert_eq!(4, consumed.get());
/// ```
///
/// Byte-order markers are also required for single-byte codecs, even though
/// the marker has no effect on the encoded bytes:
///
/// ```compile_fail
/// use qubit_codec_binary::{BinaryCodec, Strict};
///
/// let mut output = [0_u8; 1];
/// let _ = unsafe { BinaryCodec::<u8, Strict>::encode(1, &mut output, 0) };
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BinaryCodec<T, O> {
    /// Associates the value and byte-order types without storing either one.
    marker: PhantomData<fn() -> (T, O)>,
}

impl<T, O> Hash for BinaryCodec<T, O> {
    /// Hashes the codec marker without requiring bounds on `T` or `O`.
    ///
    /// # Type Parameters
    ///
    /// - `H`: The hasher type.
    ///
    /// # Parameters
    ///
    /// - `self`: The codec marker to hash.
    /// - `state`: The hasher state to update.
    fn hash<H: Hasher>(&self, state: &mut H) {
        Hash::hash(&self.marker, state);
    }
}

impl<O> BinaryCodec<u8, O>
where
    O: ByteOrderSpec,
{
    /// Minimum number of bytes required to encode or decode this type.
    pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;

    /// Maximum number of bytes emitted when encoding this type.
    pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;

    /// Maximum number of bytes consumed when decoding this type.
    pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

    /// Decodes a value from `input` starting at `input_index` without bounds
    /// checks.
    ///
    /// # Parameters
    ///
    /// - `input`: Source byte buffer.
    /// - `input_index`: Start index in `input`.
    ///
    /// # Returns
    ///
    /// Returns the decoded value and the non-zero number of consumed bytes.
    ///
    /// # Safety
    ///
    /// The caller must guarantee that `input_index < input.len()` and that
    /// the byte at that index is readable.
    #[must_use]
    #[inline]
    pub unsafe fn decode(input: &[u8], input_index: usize) -> (u8, NonZeroUsize) {
        debug_assert!(
            input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE,
            "BinaryCodec decode requires sufficient readable bytes",
        );

        // SAFETY: The caller guarantees that the indexed byte is readable.
        (
            unsafe { UncheckedSlice::read(input, input_index) },
            nonzero(Self::MIN_UNITS_PER_VALUE),
        )
    }

    /// Encodes `value` into `output` starting at `output_index` without bounds
    /// checks.
    ///
    /// # Parameters
    ///
    /// - `value`: Value to encode.
    /// - `output`: Destination byte buffer.
    /// - `output_index`: Start index in `output`.
    ///
    /// # Returns
    ///
    /// Returns the number of bytes written, equal to
    /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`], independently of `output_index`.
    /// The next output position is `output_index + written`, where `written`
    /// is the returned byte count.
    ///
    /// # Safety
    ///
    /// The caller must guarantee that `output_index < output.len()` and that
    /// the byte at that index is writable.
    #[inline]
    pub unsafe fn encode(value: u8, output: &mut [u8], output_index: usize) -> usize {
        debug_assert!(
            output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE,
            "BinaryCodec encode requires sufficient writable bytes",
        );

        // SAFETY: The caller guarantees that the indexed byte is writable.
        unsafe {
            UncheckedSlice::write(output, output_index, value);
        }
        Self::MAX_ENCODE_UNITS_PER_VALUE
    }
}

impl<O> Codec for BinaryCodec<u8, O>
where
    O: ByteOrderSpec,
{
    /// Logical unsigned byte decoded from or encoded into the unit buffer.
    type Value = u8;
    /// One byte used as both the input and output unit.
    type Unit = u8;
    /// Decoding a byte cannot fail after the caller satisfies the safety
    /// contract.
    type DecodeError = Infallible;
    /// Encoding a byte cannot fail after the caller satisfies the safety
    /// contract.
    type EncodeError = Infallible;

    const MIN_UNITS_PER_VALUE: usize = 1;
    const MAX_ENCODE_UNITS_PER_VALUE: usize = 1;

    const MAX_DECODE_UNITS_PER_VALUE: usize = 1;

    /// Decodes one byte from the supplied input slice.
    ///
    /// # Parameters
    ///
    /// - `input`: Source byte buffer.
    /// - `input_index`: Index of the byte to decode.
    ///
    /// # Returns
    ///
    /// Returns the decoded byte and the number of bytes consumed.
    ///
    /// # Safety
    ///
    /// The caller must satisfy the `Codec::decode` buffer and index
    /// preconditions; the input must contain the byte at `input_index`.
    #[inline]
    unsafe fn decode(
        &mut self,
        input: &[u8],
        input_index: usize,
    ) -> Result<(u8, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
        // SAFETY: The caller upholds the `Codec::decode` contract.
        Ok(unsafe { Self::decode(input, input_index) })
    }

    /// Encodes one byte into the supplied output slice.
    ///
    /// # Parameters
    ///
    /// - `value`: Byte value to encode.
    /// - `output`: Destination byte buffer.
    /// - `output_index`: Index where the encoded byte is written.
    ///
    /// # Returns
    ///
    /// Returns the number of bytes written.
    ///
    /// # Safety
    ///
    /// The caller must satisfy the `Codec::encode` buffer and index
    /// preconditions; the output must have space at `output_index`.
    #[inline]
    unsafe fn encode(
        &mut self,
        value: &u8,
        output: &mut [u8],
        output_index: usize,
    ) -> Result<usize, Self::EncodeError> {
        // SAFETY: The caller upholds the `Codec::encode` contract.
        unsafe {
            Self::encode(*value, output, output_index);
        }
        Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
    }
}

impl<O> BinaryCodec<i8, O>
where
    O: ByteOrderSpec,
{
    /// Minimum number of bytes required to encode or decode this type.
    pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;

    /// Maximum number of bytes emitted when encoding this type.
    pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;

    /// Maximum number of bytes consumed when decoding this type.
    pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

    /// Decodes a value from `input` starting at `input_index` without bounds
    /// checks.
    ///
    /// # Parameters
    ///
    /// - `input`: Source byte buffer.
    /// - `input_index`: Start index in `input`.
    ///
    /// # Returns
    ///
    /// Returns the decoded value and the non-zero number of consumed bytes.
    ///
    /// # Safety
    ///
    /// The caller must guarantee that `input_index < input.len()` and that
    /// the byte at that index is readable.
    #[must_use]
    #[inline]
    pub unsafe fn decode(input: &[u8], input_index: usize) -> (i8, NonZeroUsize) {
        debug_assert!(
            input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE,
            "BinaryCodec decode requires sufficient readable bytes",
        );

        // SAFETY: The caller guarantees that the indexed byte is readable.
        (
            unsafe { UncheckedSlice::read(input, input_index) } as i8,
            nonzero(Self::MIN_UNITS_PER_VALUE),
        )
    }

    /// Encodes `value` into `output` starting at `output_index` without bounds
    /// checks.
    ///
    /// # Parameters
    ///
    /// - `value`: Value to encode.
    /// - `output`: Destination byte buffer.
    /// - `output_index`: Start index in `output`.
    ///
    /// # Returns
    ///
    /// Returns the number of bytes written, equal to
    /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`], independently of `output_index`.
    /// The next output position is `output_index + written`, where `written`
    /// is the returned byte count.
    ///
    /// # Safety
    ///
    /// The caller must guarantee that `output_index < output.len()` and that
    /// the byte at that index is writable.
    #[inline]
    pub unsafe fn encode(value: i8, output: &mut [u8], output_index: usize) -> usize {
        debug_assert!(
            output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE,
            "BinaryCodec encode requires sufficient writable bytes",
        );

        // SAFETY: The caller guarantees that the indexed byte is writable.
        unsafe {
            UncheckedSlice::write(output, output_index, value as u8);
        }
        Self::MAX_ENCODE_UNITS_PER_VALUE
    }
}

impl<O> Codec for BinaryCodec<i8, O>
where
    O: ByteOrderSpec,
{
    /// Logical signed byte decoded from or encoded into the unit buffer.
    type Value = i8;
    /// One byte used as both the input and output unit.
    type Unit = u8;
    /// Decoding a byte cannot fail after the caller satisfies the safety
    /// contract.
    type DecodeError = Infallible;
    /// Encoding a byte cannot fail after the caller satisfies the safety
    /// contract.
    type EncodeError = Infallible;

    const MIN_UNITS_PER_VALUE: usize = 1;
    const MAX_ENCODE_UNITS_PER_VALUE: usize = 1;

    const MAX_DECODE_UNITS_PER_VALUE: usize = 1;

    /// Decodes one signed byte from the supplied input slice.
    ///
    /// # Parameters
    ///
    /// - `input`: Source byte buffer.
    /// - `input_index`: Index of the byte to decode.
    ///
    /// # Returns
    ///
    /// Returns the decoded signed byte and the number of bytes consumed.
    ///
    /// # Safety
    ///
    /// The caller must satisfy the `Codec::decode` buffer and index
    /// preconditions; the input must contain the byte at `input_index`.
    #[inline]
    unsafe fn decode(
        &mut self,
        input: &[u8],
        input_index: usize,
    ) -> Result<(i8, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
        // SAFETY: The caller upholds the `Codec::decode` contract.
        Ok(unsafe { Self::decode(input, input_index) })
    }

    /// Encodes one signed byte into the supplied output slice.
    ///
    /// # Parameters
    ///
    /// - `value`: Signed byte value to encode.
    /// - `output`: Destination byte buffer.
    /// - `output_index`: Index where the encoded byte is written.
    ///
    /// # Returns
    ///
    /// Returns the number of bytes written.
    ///
    /// # Safety
    ///
    /// The caller must satisfy the `Codec::encode` buffer and index
    /// preconditions; the output must have space at `output_index`.
    #[inline]
    unsafe fn encode(
        &mut self,
        value: &i8,
        output: &mut [u8],
        output_index: usize,
    ) -> Result<usize, Self::EncodeError> {
        // SAFETY: The caller upholds the `Codec::encode` contract.
        unsafe {
            Self::encode(*value, output, output_index);
        }
        Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
    }
}

macro_rules! impl_integer_binary_codec {
    ($ty:ty, $len:expr) => {
        impl BinaryCodec<$ty, BigEndian> {
            /// Minimum number of bytes required to encode or decode this type.
            pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;

            /// Maximum number of bytes emitted when encoding this type.
            pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;

            /// Maximum number of bytes consumed when decoding this type.
            pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

            /// Decodes a value from `input` starting at `input_index` without
            /// bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Start byte index in `input`.
            ///
            /// # Returns
            ///
            /// Returns the decoded value and the non-zero number of consumed
            /// bytes.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `input_index + Self::MIN_UNITS_PER_VALUE <= input.len()`
            /// - `input[input_index..input_index + Self::MIN_UNITS_PER_VALUE]` is valid
            ///   for reading.
            #[must_use]
            #[inline]
            pub unsafe fn decode(input: &[u8], input_index: usize) -> ($ty, NonZeroUsize) {
                debug_assert!(
                    input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE,
                    "BinaryCodec decode requires sufficient readable bytes",
                );

                // SAFETY:
                // The caller guarantees that the readable range is fully
                // in-bounds. This unaligned helper handles byte-aligned load.
                let raw = unsafe { UncheckedSlice::read_ne_unaligned(input, input_index) };

                (<$ty>::from_be(raw), nonzero(Self::MIN_UNITS_PER_VALUE))
            }

            /// Encodes `value` into `output` starting at `output_index`
            /// without bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `value`: Value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Start byte index in `output`.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written, equal to
            /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`], independently of `output_index`.
            /// The next output position is `output_index + written`, where `written`
            /// is the returned byte count.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `output_index + Self::MAX_ENCODE_UNITS_PER_VALUE <= output.len()`
            /// - `output[output_index..output_index +
            ///   Self::MAX_ENCODE_UNITS_PER_VALUE]` is valid for writing.
            #[inline]
            pub unsafe fn encode(value: $ty, output: &mut [u8], output_index: usize) -> usize {
                debug_assert!(output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE);

                let raw = value.to_be();

                // SAFETY:
                // The caller guarantees that the writable range is fully
                // in-bounds. This unaligned helper handles byte-aligned store.
                unsafe {
                    UncheckedSlice::write_ne_unaligned::<$ty>(output, output_index, raw);
                }
                Self::MAX_ENCODE_UNITS_PER_VALUE
            }
        }

        impl Codec for BinaryCodec<$ty, BigEndian> {
            /// The scalar value represented by this codec implementation.
            type Value = $ty;
            /// One byte of the encoded representation.
            type Unit = u8;
            /// Decoding cannot fail after the buffer preconditions are met.
            type DecodeError = Infallible;
            /// Encoding cannot fail after the buffer preconditions are met.
            type EncodeError = Infallible;

            const MIN_UNITS_PER_VALUE: usize = $len;
            const MAX_ENCODE_UNITS_PER_VALUE: usize = $len;

            const MAX_DECODE_UNITS_PER_VALUE: usize = $len;

            /// Decodes one scalar value from the supplied input slice.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded scalar and the number of bytes consumed.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::decode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn decode(
                &mut self,
                input: &[u8],
                input_index: usize,
            ) -> Result<($ty, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
                // SAFETY: The caller upholds the `Codec::decode`
                // contract.
                Ok(unsafe { Self::decode(input, input_index) })
            }

            /// Encodes one scalar value into the supplied output slice.
            ///
            /// # Parameters
            ///
            /// - `value`: Scalar value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::encode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn encode(
                &mut self,
                value: &$ty,
                output: &mut [u8],
                output_index: usize,
            ) -> Result<usize, Self::EncodeError> {
                // SAFETY: The caller upholds the `Codec::encode`
                // contract.
                unsafe {
                    Self::encode(*value, output, output_index);
                }
                Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
            }
        }

        impl BinaryCodec<$ty, LittleEndian> {
            /// Minimum number of bytes required to encode or decode this type.
            pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;

            /// Maximum number of bytes emitted when encoding this type.
            pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;

            /// Maximum number of bytes consumed when decoding this type.
            pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

            /// Decodes a value from `input` starting at `input_index` without
            /// bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Start byte index in `input`.
            ///
            /// # Returns
            ///
            /// Returns the decoded value and the non-zero number of consumed
            /// bytes.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `input_index + Self::MIN_UNITS_PER_VALUE <= input.len()`
            /// - `input[input_index..input_index + Self::MIN_UNITS_PER_VALUE]` is valid
            ///   for reading.
            #[must_use]
            #[inline]
            pub unsafe fn decode(input: &[u8], input_index: usize) -> ($ty, NonZeroUsize) {
                debug_assert!(input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE);

                // SAFETY:
                // The caller guarantees that the readable range is fully
                // in-bounds. This unaligned helper handles byte-aligned load.
                let raw = unsafe { UncheckedSlice::read_ne_unaligned(input, input_index) };

                (<$ty>::from_le(raw), nonzero(Self::MIN_UNITS_PER_VALUE))
            }

            /// Encodes `value` into `output` starting at `output_index`
            /// without bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `value`: Value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Start byte index in `output`.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written, equal to
            /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`], independently of `output_index`.
            /// The next output position is `output_index + written`, where `written`
            /// is the returned byte count.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `output_index + Self::MAX_ENCODE_UNITS_PER_VALUE <= output.len()`
            /// - `output[output_index..output_index +
            ///   Self::MAX_ENCODE_UNITS_PER_VALUE]` is valid for writing.
            #[inline]
            pub unsafe fn encode(value: $ty, output: &mut [u8], output_index: usize) -> usize {
                debug_assert!(
                    output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE,
                    "BinaryCodec encode requires sufficient writable bytes",
                );

                let raw = value.to_le();

                // SAFETY:
                // The caller guarantees that the writable range is fully
                // in-bounds. This unaligned helper handles byte-aligned store.
                unsafe {
                    UncheckedSlice::write_ne_unaligned::<$ty>(output, output_index, raw);
                }
                Self::MAX_ENCODE_UNITS_PER_VALUE
            }
        }

        impl Codec for BinaryCodec<$ty, LittleEndian> {
            /// The scalar value represented by this codec implementation.
            type Value = $ty;
            /// One byte of the encoded representation.
            type Unit = u8;
            /// Decoding cannot fail after the buffer preconditions are met.
            type DecodeError = Infallible;
            /// Encoding cannot fail after the buffer preconditions are met.
            type EncodeError = Infallible;

            const MIN_UNITS_PER_VALUE: usize = $len;
            const MAX_ENCODE_UNITS_PER_VALUE: usize = $len;

            const MAX_DECODE_UNITS_PER_VALUE: usize = $len;

            /// Decodes one scalar value from the supplied input slice.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded scalar and the number of bytes consumed.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::decode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn decode(
                &mut self,
                input: &[u8],
                input_index: usize,
            ) -> Result<($ty, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
                // SAFETY: The caller upholds the `Codec::decode`
                // contract.
                Ok(unsafe { Self::decode(input, input_index) })
            }

            /// Encodes one scalar value into the supplied output slice.
            ///
            /// # Parameters
            ///
            /// - `value`: Scalar value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::encode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn encode(
                &mut self,
                value: &$ty,
                output: &mut [u8],
                output_index: usize,
            ) -> Result<usize, Self::EncodeError> {
                // SAFETY: The caller upholds the `Codec::encode`
                // contract.
                unsafe {
                    Self::encode(*value, output, output_index);
                }
                Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
            }
        }
    };
}

macro_rules! impl_float_binary_codec {
    ($ty:ty, $bits:ty, $len:expr) => {
        impl BinaryCodec<$ty, BigEndian> {
            /// Minimum number of bytes required to encode or decode this type.
            pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;

            /// Maximum number of bytes emitted when encoding this type.
            pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;

            /// Maximum number of bytes consumed when decoding this type.
            pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

            /// Decodes a value from `input` starting at `input_index` without
            /// bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Start byte index in `input`.
            ///
            /// # Returns
            ///
            /// Returns the decoded floating-point value and the non-zero number
            /// of consumed bytes.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `input_index + Self::MIN_UNITS_PER_VALUE <= input.len()`
            /// - `input[input_index..input_index + Self::MIN_UNITS_PER_VALUE]` is valid
            ///   for reading.
            #[must_use]
            #[inline]
            pub unsafe fn decode(input: &[u8], input_index: usize) -> ($ty, NonZeroUsize) {
                debug_assert!(
                    input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE,
                    "BinaryCodec decode requires sufficient readable bytes",
                );

                // SAFETY:
                // The caller guarantees that the readable range is fully
                // in-bounds. This unaligned helper handles byte-aligned load.
                let raw = unsafe { UncheckedSlice::read_ne_unaligned(input, input_index) };

                (
                    <$ty>::from_bits(<$bits>::from_be(raw)),
                    nonzero(Self::MIN_UNITS_PER_VALUE),
                )
            }

            /// Encodes `value` into `output` starting at `output_index`
            /// without bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `value`: Floating-point value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Start byte index in `output`.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written, equal to
            /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`], independently of `output_index`.
            /// The next output position is `output_index + written`, where `written`
            /// is the returned byte count.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `output_index + Self::MAX_ENCODE_UNITS_PER_VALUE <= output.len()`
            /// - `output[output_index..output_index +
            ///   Self::MAX_ENCODE_UNITS_PER_VALUE]` is valid for writing.
            #[inline]
            pub unsafe fn encode(value: $ty, output: &mut [u8], output_index: usize) -> usize {
                debug_assert!(output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE);

                let raw = value.to_bits().to_be();

                // SAFETY:
                // The caller guarantees that the writable range is fully
                // in-bounds. This unaligned helper handles byte-aligned store.
                unsafe {
                    UncheckedSlice::write_ne_unaligned::<$bits>(output, output_index, raw);
                }
                Self::MAX_ENCODE_UNITS_PER_VALUE
            }
        }

        impl Codec for BinaryCodec<$ty, BigEndian> {
            /// The scalar value represented by this codec implementation.
            type Value = $ty;
            /// One byte of the encoded representation.
            type Unit = u8;
            /// Decoding cannot fail after the buffer preconditions are met.
            type DecodeError = Infallible;
            /// Encoding cannot fail after the buffer preconditions are met.
            type EncodeError = Infallible;

            const MIN_UNITS_PER_VALUE: usize = $len;
            const MAX_ENCODE_UNITS_PER_VALUE: usize = $len;

            const MAX_DECODE_UNITS_PER_VALUE: usize = $len;

            /// Decodes one scalar value from the supplied input slice.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded scalar and the number of bytes consumed.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::decode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn decode(
                &mut self,
                input: &[u8],
                input_index: usize,
            ) -> Result<($ty, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
                // SAFETY: The caller upholds the `Codec::decode`
                // contract.
                Ok(unsafe { Self::decode(input, input_index) })
            }

            /// Encodes one scalar value into the supplied output slice.
            ///
            /// # Parameters
            ///
            /// - `value`: Scalar value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::encode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn encode(
                &mut self,
                value: &$ty,
                output: &mut [u8],
                output_index: usize,
            ) -> Result<usize, Self::EncodeError> {
                // SAFETY: The caller upholds the `Codec::encode`
                // contract.
                unsafe {
                    Self::encode(*value, output, output_index);
                }
                Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
            }
        }

        impl BinaryCodec<$ty, LittleEndian> {
            /// Minimum number of bytes required to encode or decode this type.
            pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;

            /// Maximum number of bytes emitted when encoding this type.
            pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;

            /// Maximum number of bytes consumed when decoding this type.
            pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

            /// Decodes a value from `input` starting at `input_index` without
            /// bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Start byte index in `input`.
            ///
            /// # Returns
            ///
            /// Returns the decoded floating-point value and the non-zero number
            /// of consumed bytes.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `input_index + Self::MIN_UNITS_PER_VALUE <= input.len()`
            /// - `input[input_index..input_index + Self::MIN_UNITS_PER_VALUE]` is valid
            ///   for reading.
            #[must_use]
            #[inline]
            pub unsafe fn decode(input: &[u8], input_index: usize) -> ($ty, NonZeroUsize) {
                debug_assert!(input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE);

                // SAFETY:
                // The caller guarantees that the readable range is fully
                // in-bounds. This unaligned helper handles byte-aligned load.
                let raw = unsafe { UncheckedSlice::read_ne_unaligned(input, input_index) };

                (
                    <$ty>::from_bits(<$bits>::from_le(raw)),
                    nonzero(Self::MIN_UNITS_PER_VALUE),
                )
            }

            /// Encodes `value` into `output` starting at `output_index`
            /// without bounds checks.
            ///
            /// This function is intended for hot binary codec paths where the
            /// caller has already validated the buffer length externally.
            ///
            /// # Parameters
            ///
            /// - `value`: Floating-point value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Start byte index in `output`.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written, equal to
            /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`], independently of `output_index`.
            /// The next output position is `output_index + written`, where `written`
            /// is the returned byte count.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that:
            ///
            /// - `output_index + Self::MAX_ENCODE_UNITS_PER_VALUE <= output.len()`
            /// - `output[output_index..output_index +
            ///   Self::MAX_ENCODE_UNITS_PER_VALUE]` is valid for writing.
            #[inline]
            pub unsafe fn encode(value: $ty, output: &mut [u8], output_index: usize) -> usize {
                debug_assert!(
                    output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE,
                    "BinaryCodec encode requires sufficient writable bytes",
                );

                let raw = value.to_bits().to_le();

                // SAFETY:
                // The caller guarantees that the writable range is fully
                // in-bounds. This unaligned helper handles byte-aligned store.
                unsafe {
                    UncheckedSlice::write_ne_unaligned::<$bits>(output, output_index, raw);
                }
                Self::MAX_ENCODE_UNITS_PER_VALUE
            }
        }

        impl Codec for BinaryCodec<$ty, LittleEndian> {
            /// The scalar value represented by this codec implementation.
            type Value = $ty;
            /// One byte of the encoded representation.
            type Unit = u8;
            /// Decoding cannot fail after the buffer preconditions are met.
            type DecodeError = Infallible;
            /// Encoding cannot fail after the buffer preconditions are met.
            type EncodeError = Infallible;

            const MIN_UNITS_PER_VALUE: usize = $len;
            const MAX_ENCODE_UNITS_PER_VALUE: usize = $len;

            const MAX_DECODE_UNITS_PER_VALUE: usize = $len;

            /// Decodes one scalar value from the supplied input slice.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded scalar and the number of bytes consumed.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::decode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn decode(
                &mut self,
                input: &[u8],
                input_index: usize,
            ) -> Result<($ty, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
                // SAFETY: The caller upholds the `Codec::decode`
                // contract.
                Ok(unsafe { Self::decode(input, input_index) })
            }

            /// Encodes one scalar value into the supplied output slice.
            ///
            /// # Parameters
            ///
            /// - `value`: Scalar value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::encode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn encode(
                &mut self,
                value: &$ty,
                output: &mut [u8],
                output_index: usize,
            ) -> Result<usize, Self::EncodeError> {
                // SAFETY: The caller upholds the `Codec::encode`
                // contract.
                unsafe {
                    Self::encode(*value, output, output_index);
                }
                Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
            }
        }
    };
}

macro_rules! impl_native_integer_binary_codec {
    ($ty:ty, $len:expr) => {
        impl BinaryCodec<$ty, NativeEndian> {
            /// Minimum number of bytes required to encode or decode this type.
            pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;
            /// Maximum number of bytes emitted when encoding this type.
            pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;
            /// Maximum number of bytes consumed when decoding this type.
            pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

            /// Decodes a native-endian value without bounds checks.
            ///
            /// # Parameters
            ///
            /// - `input`: Byte slice containing the encoded value.
            /// - `input_index`: Absolute byte index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded value and the fixed number of bytes read.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that at least
            /// [`Self::MIN_UNITS_PER_VALUE`] bytes are readable from `input_index`
            /// within `input`.
            #[must_use]
            #[inline]
            pub unsafe fn decode(input: &[u8], input_index: usize) -> ($ty, NonZeroUsize) {
                debug_assert!(
                    input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE,
                    "BinaryCodec decode requires sufficient readable bytes",
                );

                // SAFETY: The caller guarantees the full fixed-width range is
                // inside `input`; the helper performs an unaligned native read.
                let raw = unsafe { UncheckedSlice::read_ne_unaligned(input, input_index) };
                (raw, nonzero(Self::MIN_UNITS_PER_VALUE))
            }

            /// Encodes a native-endian value without bounds checks.
            ///
            /// # Parameters
            ///
            /// - `value`: Value to encode.
            /// - `output`: Destination byte slice.
            /// - `output_index`: Absolute byte index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the fixed number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that at least
            /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`] bytes are writable from
            /// `output_index` within `output`.
            #[inline]
            pub unsafe fn encode(value: $ty, output: &mut [u8], output_index: usize) -> usize {
                debug_assert!(output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE);

                // SAFETY: The caller guarantees the full fixed-width range is
                // inside `output`; the helper performs an unaligned native write.
                unsafe { UncheckedSlice::write_ne_unaligned(output, output_index, value) };
                Self::MAX_ENCODE_UNITS_PER_VALUE
            }
        }

        impl Codec for BinaryCodec<$ty, NativeEndian> {
            /// The scalar value represented by this codec implementation.
            type Value = $ty;
            /// One byte of the encoded representation.
            type Unit = u8;
            /// Decoding cannot fail after the buffer preconditions are met.
            type DecodeError = Infallible;
            /// Encoding cannot fail after the buffer preconditions are met.
            type EncodeError = Infallible;
            const MIN_UNITS_PER_VALUE: usize = $len;
            const MAX_ENCODE_UNITS_PER_VALUE: usize = $len;
            const MAX_DECODE_UNITS_PER_VALUE: usize = $len;

            /// Decodes one scalar value from the supplied input slice.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded scalar and the number of bytes consumed.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::decode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn decode(
                &mut self,
                input: &[u8],
                input_index: usize,
            ) -> Result<($ty, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
                // SAFETY: The caller's `Codec::decode` preconditions guarantee
                // the range required by the forwarded inherent method.
                Ok(unsafe { Self::decode(input, input_index) })
            }

            /// Encodes one scalar value into the supplied output slice.
            ///
            /// # Parameters
            ///
            /// - `value`: Scalar value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::encode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn encode(
                &mut self,
                value: &$ty,
                output: &mut [u8],
                output_index: usize,
            ) -> Result<usize, Self::EncodeError> {
                // SAFETY: The caller's `Codec::encode` preconditions guarantee
                // the range required by the forwarded inherent method.
                unsafe { Self::encode(*value, output, output_index) };
                Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
            }
        }
    };
}

macro_rules! impl_native_float_binary_codec {
    ($ty:ty, $bits:ty, $len:expr) => {
        impl BinaryCodec<$ty, NativeEndian> {
            /// Minimum number of bytes required to encode or decode this type.
            pub const MIN_UNITS_PER_VALUE: usize = <Self as Codec>::MIN_UNITS_PER_VALUE;
            /// Maximum number of bytes emitted when encoding this type.
            pub const MAX_ENCODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_ENCODE_UNITS_PER_VALUE;
            /// Maximum number of bytes consumed when decoding this type.
            pub const MAX_DECODE_UNITS_PER_VALUE: usize = <Self as Codec>::MAX_DECODE_UNITS_PER_VALUE;

            /// Decodes a native-endian floating-point value without bounds
            /// checks.
            ///
            /// # Parameters
            ///
            /// - `input`: Byte slice containing the encoded value.
            /// - `input_index`: Absolute byte index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded floating-point value and fixed byte count.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that at least
            /// [`Self::MIN_UNITS_PER_VALUE`] bytes are readable from `input_index`
            /// within `input`.
            #[must_use]
            #[inline]
            pub unsafe fn decode(input: &[u8], input_index: usize) -> ($ty, NonZeroUsize) {
                debug_assert!(input.len().saturating_sub(input_index) >= Self::MIN_UNITS_PER_VALUE);

                // SAFETY: The caller guarantees the full fixed-width range is
                // inside `input`; the helper performs an unaligned native read.
                let raw = unsafe { UncheckedSlice::read_ne_unaligned(input, input_index) };
                (<$ty>::from_bits(raw), nonzero(Self::MIN_UNITS_PER_VALUE))
            }

            /// Encodes a native-endian floating-point value without bounds
            /// checks.
            ///
            /// # Parameters
            ///
            /// - `value`: Floating-point value to encode.
            /// - `output`: Destination byte slice.
            /// - `output_index`: Absolute byte index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the fixed number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must guarantee that at least
            /// [`Self::MAX_ENCODE_UNITS_PER_VALUE`] bytes are writable from
            /// `output_index` within `output`.
            #[inline]
            pub unsafe fn encode(value: $ty, output: &mut [u8], output_index: usize) -> usize {
                debug_assert!(
                    output.len().saturating_sub(output_index) >= Self::MAX_ENCODE_UNITS_PER_VALUE,
                    "BinaryCodec encode requires sufficient writable bytes",
                );

                // SAFETY: The caller guarantees the full fixed-width range is
                // inside `output`; the helper performs an unaligned native write.
                unsafe { UncheckedSlice::write_ne_unaligned(output, output_index, value.to_bits()) };
                Self::MAX_ENCODE_UNITS_PER_VALUE
            }
        }

        impl Codec for BinaryCodec<$ty, NativeEndian> {
            /// The scalar value represented by this codec implementation.
            type Value = $ty;
            /// One byte of the encoded representation.
            type Unit = u8;
            /// Decoding cannot fail after the buffer preconditions are met.
            type DecodeError = Infallible;
            /// Encoding cannot fail after the buffer preconditions are met.
            type EncodeError = Infallible;
            const MIN_UNITS_PER_VALUE: usize = $len;
            const MAX_ENCODE_UNITS_PER_VALUE: usize = $len;
            const MAX_DECODE_UNITS_PER_VALUE: usize = $len;

            /// Decodes one scalar value from the supplied input slice.
            ///
            /// # Parameters
            ///
            /// - `input`: Source byte buffer.
            /// - `input_index`: Index where decoding starts.
            ///
            /// # Returns
            ///
            /// Returns the decoded scalar and the number of bytes consumed.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::decode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn decode(
                &mut self,
                input: &[u8],
                input_index: usize,
            ) -> Result<($ty, NonZeroUsize), DecodeFailure<Self::DecodeError>> {
                // SAFETY: The caller's `Codec::decode` preconditions guarantee
                // the range required by the forwarded inherent method.
                Ok(unsafe { Self::decode(input, input_index) })
            }

            /// Encodes one scalar value into the supplied output slice.
            ///
            /// # Parameters
            ///
            /// - `value`: Scalar value to encode.
            /// - `output`: Destination byte buffer.
            /// - `output_index`: Index where encoding starts.
            ///
            /// # Returns
            ///
            /// Returns the number of bytes written.
            ///
            /// # Safety
            ///
            /// The caller must satisfy the `Codec::encode` buffer and index
            /// preconditions for this scalar's fixed encoded width.
            #[inline]
            unsafe fn encode(
                &mut self,
                value: &$ty,
                output: &mut [u8],
                output_index: usize,
            ) -> Result<usize, Self::EncodeError> {
                // SAFETY: The caller's `Codec::encode` preconditions guarantee
                // the range required by the forwarded inherent method.
                unsafe { Self::encode(*value, output, output_index) };
                Ok(Self::MAX_ENCODE_UNITS_PER_VALUE)
            }
        }
    };
}

impl_integer_binary_codec!(u16, 2);
impl_integer_binary_codec!(u32, 4);
impl_integer_binary_codec!(u64, 8);
impl_integer_binary_codec!(u128, 16);
impl_integer_binary_codec!(i16, 2);
impl_integer_binary_codec!(i32, 4);
impl_integer_binary_codec!(i64, 8);
impl_integer_binary_codec!(i128, 16);
impl_float_binary_codec!(f32, u32, 4);
impl_float_binary_codec!(f64, u64, 8);
impl_native_integer_binary_codec!(u16, 2);
impl_native_integer_binary_codec!(u32, 4);
impl_native_integer_binary_codec!(u64, 8);
impl_native_integer_binary_codec!(u128, 16);
impl_native_integer_binary_codec!(i16, 2);
impl_native_integer_binary_codec!(i32, 4);
impl_native_integer_binary_codec!(i64, 8);
impl_native_integer_binary_codec!(i128, 16);
impl_native_float_binary_codec!(f32, u32, 4);
impl_native_float_binary_codec!(f64, u64, 8);
