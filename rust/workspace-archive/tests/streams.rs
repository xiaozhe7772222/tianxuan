use tianxuan_workspace_archive::entries::{
    Entry, Rejected, FORMAT, MAX_COMPRESSED_BYTES, MAX_ENTRY_BYTES,
};
use tianxuan_workspace_archive::streams::{CompressedBytes, InputCounter, StreamError, Verifier};

fn measured() -> CompressedBytes {
    let mut input = InputCounter::default();
    assert_eq!(input.record_read(511), Ok(511));
    assert_eq!(input.record_read(2), Ok(513));
    input.finish().unwrap()
}

fn check_file(bytes: &[u8], crc: i64, width: usize) {
    let entries = [Entry {
        name: "file",
        size: bytes.len() as i64,
        crc,
    }];
    let mut reader = Verifier::new("fixture.zip", measured(), None, &entries).unwrap();
    assert_eq!(reader.next_file(), Some(0));
    let mut consumed = 0;
    for block in bytes.chunks(width) {
        consumed += block.len() as u64;
        assert_eq!(reader.push(0, block), Ok(consumed));
        assert_eq!(reader.verified_bytes(), 0);
    }
    reader.end_file(0).unwrap();
    assert_eq!(reader.next_file(), None);
    assert_eq!(reader.verified_bytes(), bytes.len() as u64);
    assert_eq!(reader.finish().unwrap().declared_total, bytes.len() as u64);
}

#[test]
fn jdk_and_node_vectors_match_chunked_rust_crc_for_all_256_bytes_and_38_lengths() {
    let (mut singles, mut patterns) = (0, 0);
    for line in include_str!("../evidence/streams.tsv").lines().skip(1) {
        let parts: Vec<_> = line.split('\t').collect();
        let arg: usize = parts[1].parse().unwrap();
        let crc: i64 = parts[2].parse().unwrap();
        match parts[0] {
            "single" => {
                assert_eq!(arg, singles);
                check_file(&[u8::try_from(arg).unwrap()], crc, 1);
                singles += 1;
            }
            "pattern" => {
                assert!(arg <= 1048579);
                let bytes: Vec<u8> = (0..arg)
                    .map(|i| ((73 * i + (i >> 8) + 17) & 255) as u8)
                    .collect();
                for width in [7, 8191, 8192, 8193, arg.max(1)] {
                    check_file(&bytes, crc, width);
                }
                patterns += 1;
            }
            _ => panic!("unexpected synthetic vector"),
        }
    }
    assert_eq!((singles, patterns), (256, 38));
}

const CHECK: i64 = 0xcbf43926;
fn sample() -> [Entry<'static>; 5] {
    [
        Entry {
            name: "./",
            size: 0,
            crc: 0,
        },
        Entry {
            name: "__MACOSX/ignored",
            size: 9,
            crc: CHECK,
        },
        Entry {
            name: "repo/",
            size: 0,
            crc: 0,
        },
        Entry {
            name: "repo/empty",
            size: 0,
            crc: 0,
        },
        Entry {
            name: "repo/data",
            size: 9,
            crc: CHECK,
        },
    ]
}

#[test]
fn ignored_files_and_empty_files_count_in_original_order_and_crc_resets_per_member() {
    let entries = sample();
    let mut v = Verifier::new("fixture.zip", measured(), None, &entries).unwrap();
    assert_eq!(v.next_file(), Some(1));
    assert_eq!(v.push(1, b"123"), Ok(3));
    assert_eq!(v.push(1, b"456789"), Ok(9));
    assert_eq!(v.verified_bytes(), 0);
    v.end_file(1).unwrap();
    assert_eq!(v.verified_bytes(), 9);
    assert_eq!(v.next_file(), Some(3));
    v.end_file(3).unwrap();
    assert_eq!(v.next_file(), Some(4));
    assert_eq!(v.push(4, b"123456789"), Ok(18));
    assert_eq!(v.verified_bytes(), 9);
    v.end_file(4).unwrap();
    assert_eq!(v.verified_bytes(), 18);
    let result = v.finish().unwrap();
    assert_eq!(result.declared_total, 18);
    assert!(result.members[1].relative_path.is_none());
    assert_eq!(result.members[3].relative_path.as_deref(), Some("empty"));
    assert_eq!(result.members[4].relative_path.as_deref(), Some("data"));
}

#[test]
fn reject_truncation_oversize_no_progress_and_every_single_bit_error_before_releasing_plan() {
    let entries = sample();
    for end in 0..9 {
        let mut v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
        if end > 0 {
            v.push(1, &b"123456789"[..end]).unwrap();
        }
        assert_eq!(v.end_file(1), Err(StreamError::Truncated));
        assert_eq!(v.push(1, b"123456789"), Err(StreamError::Truncated));
        assert_eq!(v.finish().err(), Some(StreamError::Truncated));
    }
    for bit in 0..72 {
        let mut bytes = *b"123456789";
        bytes[bit / 8] ^= 1 << (bit % 8);
        let mut v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
        v.push(1, &bytes).unwrap();
        assert_eq!(v.end_file(1), Err(StreamError::CrcMismatch));
        assert_eq!(v.verified_bytes(), 0);
        assert_eq!(v.finish().err(), Some(StreamError::CrcMismatch));
    }
    for (bad, error) in [
        (&b""[..], StreamError::ZeroProgress),
        (&b"7890"[..], StreamError::DeclaredLengthExceeded),
    ] {
        let mut v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
        v.push(1, b"123456").unwrap();
        assert_eq!(v.push(1, bad), Err(error));
        assert_eq!(v.push(1, b"789"), Err(error));
        assert_eq!(v.end_file(1), Err(error));
        assert_eq!(v.finish().err(), Some(error));
    }
}

#[test]
fn rejecting_skipped_replayed_or_unfinished_members_is_sticky() {
    let entries = sample();
    for index in [0, 2, 3, 4, 5, usize::MAX] {
        let mut v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
        assert_eq!(
            v.push(index, b"123456789"),
            Err(StreamError::UnexpectedMember)
        );
        assert_eq!(v.end_file(1), Err(StreamError::UnexpectedMember));
        assert_eq!(v.finish().err(), Some(StreamError::UnexpectedMember));
    }
    let mut v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
    v.push(1, b"123456789").unwrap();
    v.end_file(1).unwrap();
    assert_eq!(v.end_file(1), Err(StreamError::UnexpectedMember));
    assert_eq!(v.finish().err(), Some(StreamError::UnexpectedMember));
    let mut v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
    v.push(1, b"123456789").unwrap();
    v.end_file(1).unwrap();
    assert_eq!(v.finish().err(), Some(StreamError::Incomplete));
    let entries = [Entry {
        name: "empty",
        size: 0,
        crc: 0,
    }];
    let v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
    // Byte totals match, but EOF for the zero-length file is still required.
    assert_eq!(v.finish().err(), Some(StreamError::Incomplete));
}

#[test]
fn directories_have_no_payload_stream_but_files_even_empty_ones_require_crc() {
    let entries = [Entry {
        name: "repo/",
        size: 0,
        crc: 0,
    }];
    let v = Verifier::new("x.zip", measured(), Some(FORMAT), &entries).unwrap();
    assert_eq!(v.next_file(), None);
    assert_eq!(v.finish().unwrap().declared_total, 0);
    let entries = [Entry {
        name: "empty",
        size: 0,
        crc: 1,
    }];
    let mut v = Verifier::new("x.zip", measured(), None, &entries).unwrap();
    assert_eq!(v.end_file(0), Err(StreamError::CrcMismatch));
    assert_eq!(v.finish().err(), Some(StreamError::CrcMismatch));
}

#[test]
fn preflight_failure_does_not_start_streaming() {
    let entries = [Entry {
        name: "a",
        size: (MAX_ENTRY_BYTES + 1) as i64,
        crc: 0,
    }];
    assert_eq!(
        Verifier::new("x.zip", measured(), None, &entries).err(),
        Some(Rejected::Size)
    );
    let entries = [Entry {
        name: "a",
        size: 0,
        crc: 0,
    }];
    assert_eq!(
        Verifier::new("x.zip", measured(), Some(FORMAT), &entries).err(),
        Some(Rejected::MissingWrapper)
    );
    assert_eq!(
        Verifier::new("x.zip", measured(), None, &[]).err(),
        Some(Rejected::EntryCount)
    );
}

#[test]
fn compressed_counter_checks_inclusive_limit_and_cannot_continue_after_failure() {
    assert_eq!(
        InputCounter::default().finish(),
        Err(StreamError::EmptyInput)
    );
    let mut input = InputCounter::default();
    assert_eq!(input.record_read(0), Err(StreamError::ZeroProgress));
    assert_eq!(input.record_read(1), Err(StreamError::ZeroProgress));
    assert_eq!(input.finish(), Err(StreamError::ZeroProgress));
    for extra in [false, true] {
        let mut input = InputCounter::default();
        // No large allocation: each value represents the count from a successful read.
        for _ in 0..17 {
            input.record_read(256 * 1024 * 1024).unwrap();
        }
        if extra {
            assert_eq!(input.record_read(1), Err(StreamError::CompressedLimit));
            assert_eq!(input.record_read(1), Err(StreamError::CompressedLimit));
            assert_eq!(input.finish(), Err(StreamError::CompressedLimit));
        } else {
            assert_eq!(input.finish().unwrap().get(), MAX_COMPRESSED_BYTES);
        }
    }
}

#[test]
fn every_jvm_layout_is_preflighted_and_its_synthetic_bytes_checked_in_order() {
    fn text(hex: &str) -> String {
        String::from_utf8(
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect(),
        )
        .unwrap()
    }

    let (mut success, mut rejection) = (0, 0);
    for line in include_str!("../evidence/layouts.tsv").lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let mut input = InputCounter::default();
        input.record_read(row[3].parse().unwrap()).unwrap();
        let file = text(row[1]);
        let comment = (row[2] != "-").then(|| text(row[2]));
        let source: Vec<_> = row[4]
            .split(',')
            .filter(|x| *x != "-")
            .map(|e| {
                let cols: Vec<_> = e.split(':').collect();
                (
                    text(cols[0]),
                    cols[1].parse::<i64>().unwrap(),
                    cols[2].parse::<i64>().unwrap(),
                )
            })
            .collect();
        let entries: Vec<_> = source
            .iter()
            .map(|(name, size, crc)| Entry {
                name,
                size: *size,
                crc: *crc,
            })
            .collect();
        let attempt = Verifier::new(&file, input.finish().unwrap(), comment.as_deref(), &entries);
        if row[5] == "ERR" {
            assert!(attempt.is_err(), "{}", row[0]);
            rejection += 1;
            continue;
        }
        let mut reader = attempt.unwrap();
        while let Some(index) = reader.next_file() {
            match entries[index].size {
                0 => (),
                1 => {
                    reader.push(index, b"X").unwrap();
                }
                _ => panic!("unexpected fixture size"),
            }
            reader.end_file(index).unwrap();
        }
        let measured = reader.verified_bytes();
        let plan = reader.finish().unwrap();
        assert_eq!(measured, plan.declared_total);
        assert_eq!(plan.members.len(), entries.len());
        success += 1;
    }
    assert_eq!((success, rejection), (29, 27));
}
