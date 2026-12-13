use tianxuan_runtime_core::pty::{DecodeError, IncrementalUtf8Decoder};

fn decoder() -> IncrementalUtf8Decoder {
    IncrementalUtf8Decoder::new(8).unwrap()
}

// The three cases from IncrementalUtf8DecoderTest.kt at v0.46.0.
#[test]
fn preserves_multibyte_character_across_chunks() {
    let mut d = decoder();
    let bytes = "天玄".as_bytes();
    assert_eq!(d.decode(&bytes[..2], 2).unwrap(), "");
    let second = &bytes[2..];
    assert_eq!(
        d.decode(second, second.len()).unwrap() + &d.finish().unwrap(),
        "天玄"
    );
}

#[test]
fn preserves_four_byte_emoji_across_every_utf8_boundary() {
    let bytes = "🚀".as_bytes();
    for split in 1..bytes.len() {
        let mut d = decoder();
        let left = d.decode(&bytes[..split], split).unwrap();
        let right = d.decode(&bytes[split..], bytes.len() - split).unwrap();
        assert_eq!(left + &right + &d.finish().unwrap(), "🚀");
    }
}

#[test]
fn replaces_incomplete_sequence_at_end_of_input() {
    let mut d = decoder();
    assert_eq!(d.decode("太".as_bytes(), 2).unwrap(), "");
    assert_eq!(d.finish().unwrap(), "�");
}

#[test]
fn old_bytes_after_the_read_length_do_not_leak_even_at_the_8192_byte_boundary() {
    let mut d = IncrementalUtf8Decoder::new(8192).unwrap();
    let mut buf = [b'a'; 8192];
    buf[8190..].copy_from_slice(&[0xf0, 0x9f]);
    assert_eq!(d.decode(&buf, buf.len()).unwrap(), "a".repeat(8190));
    buf[..2].copy_from_slice(&[0x9a, 0x80]);
    assert_eq!(d.decode(&buf, 0).unwrap(), "");
    assert_eq!(d.decode(&buf, 2).unwrap(), "🚀");
    assert_eq!(d.finish().unwrap(), "");
}

#[test]
fn length_and_remaining_capacity_errors_leave_pending_bytes_intact() {
    let mut d = IncrementalUtf8Decoder::new(1).unwrap();
    assert_eq!(d.decode(&[0xf0, 0x9f, 0x9a], 3).unwrap(), "");
    assert_eq!(d.decode(b"", 1), Err(DecodeError::LengthOutOfRange));
    assert_eq!(d.decode(b"abc", 3), Err(DecodeError::ChunkExceedsCapacity));
    assert_eq!(d.decode(&[0x80, b'x'], 2).unwrap(), "🚀x");
    assert_eq!(d.decode(b"12345", 5).unwrap(), "12345");
    assert_eq!(
        d.decode(b"123456", 6),
        Err(DecodeError::ChunkExceedsCapacity)
    );
    assert!(matches!(
        IncrementalUtf8Decoder::new(i32::MAX as usize - 3),
        Err(DecodeError::CapacityOutOfRange)
    ));
    assert!(matches!(
        IncrementalUtf8Decoder::new(usize::MAX),
        Err(DecodeError::CapacityOutOfRange)
    ));
}

#[test]
fn finishing_twice_or_reading_after_flush_is_rejected() {
    let mut d = decoder();
    assert_eq!(d.finish().unwrap(), "");
    assert_eq!(d.finish(), Err(DecodeError::AlreadyFinished));
    assert_eq!(d.decode(b"x", 1), Err(DecodeError::AlreadyFinished));
}

#[test]
fn malformed_sequences_match_nio_replacement_boundaries_and_recover() {
    // Each tuple includes what is emitted by every byte, then the final flush.
    let cases: &[(&[u8], &[&str])] = &[
        (&[0xed, 0xa0], &["", "", "�"]),
        (&[0xed, 0xa0, 0x80], &["", "", "�", ""]),
        (&[0xed, 0xbf, 0xbf], &["", "", "�", ""]),
        (&[0xed, 0xa0, 0x7f], &["", "", "�\u{7f}", ""]),
        (&[0xed, 0xa0, 0xc2, 0xa0], &["", "", "�", "\u{a0}", ""]),
        (&[0xf4, 0x90], &["", "��", ""]),
        (&[0xe0, 0x80, 0x80], &["", "��", "�", ""]),
        (&[0xf1, 0x80, 0x8f], &["", "", "", "�"]),
        (&[0xe1, 0xbf, 0xff], &["", "", "��", ""]),
        (
            &[0x80, 0xc0, 0xbf, 0xfe, 0xff],
            &["�", "�", "�", "�", "�", ""],
        ),
    ];
    for &(bytes, expected) in cases {
        let mut d = decoder();
        let mut got: Vec<_> = bytes.chunks(1).map(|b| d.decode(b, 1).unwrap()).collect();
        got.push(d.finish().unwrap());
        assert_eq!(got, expected, "{bytes:x?}");
        for split in 0..=bytes.len() {
            let mut d = decoder();
            let left = d.decode(bytes, split).unwrap();
            let right = d.decode(&bytes[split..], bytes.len() - split).unwrap();
            assert_eq!(left + &right + &d.finish().unwrap(), expected.concat());
        }
    }
}

#[test]
fn preserves_nul_controls_crlf_and_terminal_escape_sequences() {
    let text = "\0\r\n\x1b[31m天玄\x1b[0m\x07";
    let mut d = decoder();
    let mut got = String::new();
    for bytes in text.as_bytes().chunks(2) {
        got.push_str(&d.decode(bytes, bytes.len()).unwrap());
    }
    got.push_str(&d.finish().unwrap());
    assert_eq!(got, text);
}

#[test]
fn every_unicode_scalar_survives_one_byte_at_a_time() {
    let mut d = decoder();
    let mut chars = 0;
    for ch in (0..=0x10ffff).filter_map(char::from_u32) {
        let mut buf = [0; 4];
        let expected: &str = ch.encode_utf8(&mut buf);
        for (i, byte) in expected.as_bytes().chunks(1).enumerate() {
            let got = d.decode(byte, 1).unwrap();
            if i + 1 == expected.len() {
                assert_eq!(got, expected, "U+{:04X}", ch as u32);
            } else {
                assert!(got.is_empty());
            }
        }
        chars += 1;
    }
    assert_eq!(chars, 1_112_064);
    assert_eq!(d.finish().unwrap(), "");
}

#[test]
fn every_two_byte_input_agrees_across_chunk_boundaries() {
    for pair in 0..=u16::MAX {
        let input = pair.to_be_bytes();
        let mut joined = decoder();
        let mut split = decoder();
        let whole = joined.decode(&input, 2).unwrap() + &joined.finish().unwrap();
        let parts = split.decode(&input, 1).unwrap()
            + &split.decode(&input[1..], 1).unwrap()
            + &split.finish().unwrap();
        assert_eq!(whole, parts, "{pair:04x}");
    }
}
