// =============================================================================
//    Copyright (c) 2026 Haixing Hu.
//
//    SPDX-License-Identifier: Apache-2.0
//
//    Licensed under the Apache License, Version 2.0.
// =============================================================================

use core::fmt::Debug;
use core::num::NonZeroUsize;

use qubit_codec::Codec;
use qubit_codec::DecodeFailure;
use qubit_codec_binary::Leb128Codec;
use qubit_codec_binary::Leb128DecodeError;
use qubit_codec_binary::Leb128DecodeErrorKind;
use qubit_codec_binary::NonStrict;
use qubit_codec_binary::Strict;
use qubit_codec_binary::ZigZagCodec;

type DecodeResult<T> = Result<(T, NonZeroUsize), Leb128DecodeError>;

fn nonzero(value: usize) -> NonZeroUsize {
    NonZeroUsize::new(value).expect("fixture length must be positive")
}

/// Checks explicit expected results through both public decode entry points.
fn assert_decode_offset_cases<C>(
    decode: unsafe fn(&[u8], usize) -> DecodeResult<C::Value>,
    expected_one: C::Value,
    strict: bool,
) where
    C: Codec<Unit = u8, DecodeError = Leb128DecodeError> + Default,
    C::Value: Copy + Debug + Default + PartialEq,
{
    let malformed = vec![0x80; C::MAX_DECODE_UNITS_PER_VALUE];
    let cases: [(&str, &[u8]); 4] = [
        ("canonical_with_trailing", &[0x01, 0x7f]),
        ("incomplete", &[0x80]),
        ("malformed", &malformed),
        ("noncanonical_zero", &[0x80, 0x00]),
    ];
    for offset in [0, 1, 3, 7] {
        for (case, payload) in cases {
            let expected = match case {
                "canonical_with_trailing" => Ok((expected_one, nonzero(1))),
                "incomplete" => Err(Leb128DecodeError::incomplete(offset, nonzero(2), 1)),
                "malformed" => Err(Leb128DecodeError::malformed(
                    offset,
                    offset + malformed.len() - 1,
                    nonzero(malformed.len()),
                )),
                "noncanonical_zero" if strict => Err(Leb128DecodeError::noncanonical(offset, nonzero(2))),
                "noncanonical_zero" => Ok((C::Value::default(), nonzero(2))),
                _ => unreachable!("unknown fixture"),
            };
            let mut input: Vec<u8> = [0x00, 0x80, 0xff].into_iter().cycle().take(offset).collect();
            input.extend_from_slice(payload);
            let label = format!("{} {case} offset={offset}", core::any::type_name::<C>());
            // SAFETY: Every fixture is non-empty at the checked start index.
            assert!(offset < input.len());
            let actual = unsafe { decode(&input, offset) };
            assert_eq!(expected, actual, "{label}: inherent decode");

            let expected_trait = expected.map_err(|source| {
                if let Some(required) = source.required() {
                    DecodeFailure::incomplete_with_source(source, required)
                } else {
                    DecodeFailure::invalid(source, source.consumed().expect("invalid fixture must consume bytes"))
                }
            });
            // SAFETY: Every binary codec tested here requires one readable
            // byte.
            let actual_trait = unsafe { Codec::decode(&mut C::default(), &input, offset) };
            assert_eq!(expected_trait, actual_trait, "{label}: trait decode");
        }
    }
}

#[test]
fn test_decode_offset_unsigned_leb128() {
    macro_rules! check {
        ($ty:ty) => {
            assert_decode_offset_cases::<Leb128Codec<$ty, NonStrict>>(Leb128Codec::<$ty, NonStrict>::decode, 1, false);
            assert_decode_offset_cases::<Leb128Codec<$ty, Strict>>(Leb128Codec::<$ty, Strict>::decode, 1, true);
        };
    }
    check!(u8);
    check!(u16);
    check!(u32);
    check!(u64);
    check!(u128);
    check!(usize);
}

#[test]
fn test_decode_offset_signed_leb128() {
    macro_rules! check {
        ($ty:ty) => {
            assert_decode_offset_cases::<Leb128Codec<$ty, NonStrict>>(Leb128Codec::<$ty, NonStrict>::decode, 1, false);
            assert_decode_offset_cases::<Leb128Codec<$ty, Strict>>(Leb128Codec::<$ty, Strict>::decode, 1, true);
        };
    }
    check!(i8);
    check!(i16);
    check!(i32);
    check!(i64);
    check!(i128);
    check!(isize);
}

#[test]
fn test_decode_offset_zig_zag() {
    macro_rules! check {
        ($ty:ty) => {
            assert_decode_offset_cases::<ZigZagCodec<$ty, NonStrict>>(ZigZagCodec::<$ty, NonStrict>::decode, -1, false);
            assert_decode_offset_cases::<ZigZagCodec<$ty, Strict>>(ZigZagCodec::<$ty, Strict>::decode, -1, true);
        };
    }
    check!(i8);
    check!(i16);
    check!(i32);
    check!(i64);
    check!(i128);
    check!(isize);
}

#[test]
fn test_decode_offset_truncated_u8_terminal_payload() {
    fn check<C>(decode: unsafe fn(&[u8], usize) -> DecodeResult<u8>)
    where
        C: Codec<Value = u8, Unit = u8, DecodeError = Leb128DecodeError> + Default,
    {
        for offset in [0, 1, 3, 7] {
            let mut input: Vec<u8> = [0x00, 0x80, 0xff].into_iter().cycle().take(offset).collect();
            input.push(0x81);

            // SAFETY: The single-byte fixture is readable at every tested
            // offset.
            let actual = unsafe { decode(&input, offset) };
            let error = actual.expect_err("a truncated terminal payload must be incomplete");
            assert_eq!(Leb128DecodeErrorKind::Incomplete, error.kind());
            assert_eq!(offset, error.start_index());
            assert_eq!(offset + 1, error.error_index());
            assert_eq!(None, error.consumed());
            assert_eq!(Some(2), error.required().map(NonZeroUsize::get));
            assert_eq!(Some(1), error.available());

            let expected = Err(DecodeFailure::incomplete_with_source(error, nonzero(2)));
            // SAFETY: The codec requires one readable byte at the supplied
            // offset.
            let actual = unsafe { Codec::decode(&mut C::default(), &input, offset) };
            assert_eq!(expected, actual, "trait mapping offset={offset}");
            let failure = actual.expect_err("trait decode must preserve incomplete status");
            assert_eq!(Some(nonzero(2)), failure.required_total());
            assert_eq!(None, failure.consumed_units());
            let source = failure
                .incomplete_source()
                .expect("trait decode must preserve codec error context");
            assert_eq!(Leb128DecodeErrorKind::Incomplete, source.kind());
            assert_eq!(offset, source.start_index());
            assert_eq!(offset + 1, source.error_index());
            assert_eq!(None, source.consumed());
            assert_eq!(Some(2), source.required().map(NonZeroUsize::get));
            assert_eq!(Some(1), source.available());
        }
    }

    check::<Leb128Codec<u8, NonStrict>>(Leb128Codec::<u8, NonStrict>::decode);
    check::<Leb128Codec<u8, Strict>>(Leb128Codec::<u8, Strict>::decode);
}

#[test]
fn test_decode_offset_u8_out_of_range_terminal_payload() {
    fn check<C>(decode: unsafe fn(&[u8], usize) -> DecodeResult<u8>)
    where
        C: Codec<Value = u8, Unit = u8, DecodeError = Leb128DecodeError> + Default,
    {
        let payload = [0x81, 0x02];
        for offset in [0, 3] {
            let mut input: Vec<u8> = [0x00, 0x80, 0xff].into_iter().cycle().take(offset).collect();
            input.extend_from_slice(&payload);

            // SAFETY: The two-byte fixture is readable at every tested offset.
            let actual = unsafe { decode(&input, offset) };
            let error = actual.expect_err("out-of-range terminal payload must be malformed");
            assert_eq!(Leb128DecodeErrorKind::Malformed, error.kind());
            assert_eq!(offset, error.start_index());
            assert_eq!(offset + 1, error.error_index());
            assert_eq!(Some(2), error.consumed().map(NonZeroUsize::get));
            assert_eq!(None, error.required());

            // SAFETY: The codec requires one readable byte at the supplied
            // offset.
            let actual = unsafe { Codec::decode(&mut C::default(), &input, offset) };
            let failure = actual.expect_err("trait decode must preserve malformed status");
            let source = failure
                .invalid_source()
                .expect("trait decode must preserve codec error context");
            assert_eq!(Leb128DecodeErrorKind::Malformed, source.kind());
            assert_eq!(offset, source.start_index());
            assert_eq!(offset + 1, source.error_index());
            assert_eq!(Some(2), source.consumed().map(NonZeroUsize::get));
            assert_eq!(None, source.required());
            assert_eq!(Some(nonzero(2)), failure.consumed_units());
            assert_eq!(None, failure.required_total());
        }
    }

    check::<Leb128Codec<u8, NonStrict>>(Leb128Codec::<u8, NonStrict>::decode);
    check::<Leb128Codec<u8, Strict>>(Leb128Codec::<u8, Strict>::decode);
}
