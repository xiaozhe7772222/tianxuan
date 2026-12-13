use tianxuan_workspace_summary_reply::{decode, encode, Counts, Invalid, Reply, Window};

const AT: Window = Window {
    binding: 0x89ab_cdef,
    round: 0xfedc,
    confirmed_ms: 0x0102_0304_0506_0700,
    now_ms: 0x0102_0304_0506_0707,
    expires_ms: 0x0102_0304_0506_0708,
};
const GOOD: &str = "545853520101000089abcdeffedc0102030405060708000300020001";
const BAD: &str = "545853520101010089abcdeffedc0102030405060708";

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}
fn counts(rows: u16, marked_owned: u16, adjacent_ties: u16) -> Reply {
    Reply::Complete(Counts {
        rows,
        marked_owned,
        adjacent_ties,
    })
}
fn put(bytes: &mut [u8], at: usize, width: usize, value: i64) {
    for k in 0..width {
        bytes[at + width - 1 - k] = ((value >> (8 * k)) & 255) as u8;
    }
}
fn verify(at: Window, reply: Reply, expected: &[u8]) {
    let wire = encode(at, reply).unwrap();
    assert_eq!(wire.bytes(), expected);
    assert_eq!(decode(at, expected), Ok(reply));
}

#[test]
fn literal_network_vectors_cover_both_statuses_unaligned_views_and_extrema() {
    let max = Window {
        binding: 0xffff_ffff,
        round: 0xffff,
        confirmed_ms: i64::MAX - 60_000,
        now_ms: i64::MAX - 1,
        expires_ms: i64::MAX,
    };
    let min = Window {
        binding: 1,
        round: 1,
        confirmed_ms: 0,
        now_ms: 0,
        expires_ms: 1,
    };
    let sign = Window {
        binding: 0x8000_0000,
        round: 0x8000,
        confirmed_ms: 0xffff_ffff,
        now_ms: 0xffff_ffff,
        expires_ms: 0x1_0000_0000,
    };
    for (w, reply, raw) in [
        (AT, counts(3, 2, 1), GOOD),
        (AT, Reply::Unavailable, BAD),
        (
            max,
            counts(256, 256, 255),
            "5458535201010000ffffffffffff7fffffffffffffff0100010000ff",
        ),
        (
            min,
            counts(0, 0, 0),
            "54585352010100000000000100010000000000000001000000000000",
        ),
        (
            sign,
            counts(1, 0, 0),
            "54585352010100008000000080000000000100000000000100000000",
        ),
    ] {
        let wanted = hex(raw);
        verify(w, reply, &wanted);
        for offset in 1..=16 {
            let mut padded = vec![0xaf; wanted.len() + offset + 1];
            padded[offset..offset + wanted.len()].copy_from_slice(&wanted);
            assert_eq!(decode(w, &padded[offset..offset + wanted.len()]), Ok(reply));
            assert_eq!(decode(w, &padded), Err(Invalid));
        }
        // Grammar only: parsing twice does not confer or consume a grant.
        assert_eq!(decode(w, &wanted), Ok(reply));
    }
}

#[test]
fn strict_lengths_reject_all_prefixes_extra_bytes_and_concatenations() {
    for raw in [GOOD, BAD] {
        let bytes = hex(raw);
        for length in (0..=80).chain([65_558, 65_564]) {
            let mut changed = bytes.clone();
            changed.resize(length, 0);
            assert_eq!(decode(AT, &changed).is_ok(), length == bytes.len());
        }
        for suffix in [GOOD, BAD] {
            let mut joined = bytes.clone();
            joined.extend(hex(suffix));
            assert_eq!(decode(AT, &joined), Err(Invalid));
        }
    }
}

#[test]
fn every_single_octet_substitution_including_header_reserved_and_status() {
    let mut total = 0;
    let mut allowed = 0;
    for label in [GOOD, BAD] {
        let mut data = hex(label);
        for index in 0..data.len() {
            let original = data[index];
            for value in 0..=u8::MAX {
                if original == value {
                    continue;
                }
                data[index] = value;
                let wanted = if index < 22 {
                    Err(Invalid)
                } else {
                    let n = |i: usize| 256 * u16::from(data[i]) + u16::from(data[i + 1]);
                    let (r, m, t) = (n(22), n(24), n(26));
                    if r <= 256 && m <= r && t < r.max(1) {
                        Ok(counts(r, m, t))
                    } else {
                        Err(Invalid)
                    }
                };
                assert_eq!(decode(AT, &data), wanted);
                if let Ok(reply) = wanted {
                    verify(AT, reply, &data);
                    allowed += 1;
                }
                total += 1;
            }
            data[index] = original;
        }
    }
    // Some payload mutations are still valid triples. This is not a MAC.
    assert_eq!((total, allowed), (12_750, 258));
}

#[test]
fn individual_route_bits_and_expiry_bits_round_trip_at_full_width() {
    let mut raw = hex(GOOD);
    for bit in 0..32 {
        for binding in [1i64 << bit, 0xffff_ffff ^ (1i64 << bit)] {
            put(&mut raw, 8, 4, binding);
            verify(Window { binding, ..AT }, counts(3, 2, 1), &raw);
            assert_eq!(decode(AT, &raw), Err(Invalid));
        }
    }
    raw = hex(GOOD);
    for bit in 0..16 {
        for round in [1i64 << bit, 0xffff ^ (1i64 << bit)] {
            put(&mut raw, 12, 2, round);
            verify(Window { round, ..AT }, counts(3, 2, 1), &raw);
            assert_eq!(decode(AT, &raw), Err(Invalid));
        }
    }
    raw = hex(GOOD);
    for bit in 0..63 {
        let end = 1i64 << bit;
        let w = Window {
            confirmed_ms: end - 1,
            now_ms: end - 1,
            expires_ms: end,
            ..AT
        };
        put(&mut raw, 14, 8, end);
        verify(w, counts(3, 2, 1), &raw);
        assert_eq!(
            decode(
                Window {
                    expires_ms: end + 1,
                    ..w
                },
                &raw
            ),
            Err(Invalid)
        );
    }
    raw[14] |= 0x80;
    assert_eq!(decode(AT, &raw), Err(Invalid));
}

#[test]
fn invalid_context_and_deadline_cannot_encode_or_accept_either_status() {
    let reject = |w| {
        for (raw, reply) in [(GOOD, counts(3, 2, 1)), (BAD, Reply::Unavailable)] {
            assert!(encode(w, reply).is_err());
            assert_eq!(decode(w, &hex(raw)), Err(Invalid));
        }
    };
    for binding in [i64::MIN, -1, 0, 0x1_0000_0000, 0x1_89ab_cdef, i64::MAX] {
        reject(Window { binding, ..AT });
    }
    for round in [i64::MIN, -1, 0, 65_536, 0x1_fedc, i64::MAX] {
        reject(Window { round, ..AT });
    }
    for (start, now, end) in [
        (i64::MIN, 0, i64::MAX),
        (-1, 0, 1),
        (0, -1, 1),
        (1, 0, 2),
        (0, 0, 0),
        (0, 1, 1),
        (0, 2, 1),
        (0, 0, 60_001),
        (0, 0, i64::MAX),
        (0, 1, i64::MIN),
        (i64::MAX - 1, i64::MAX, i64::MAX),
        (i64::MAX, i64::MAX, i64::MAX),
        (AT.confirmed_ms, AT.expires_ms, AT.expires_ms),
        (AT.expires_ms - 60_001, AT.now_ms, AT.expires_ms),
    ] {
        reject(Window {
            confirmed_ms: start,
            now_ms: now,
            expires_ms: end,
            ..AT
        });
    }
    let valid = Window {
        confirmed_ms: AT.expires_ms - 60_000,
        ..AT
    };
    verify(valid, Reply::Unavailable, &hex(BAD));
    for wrong in [
        Window {
            binding: AT.binding - 1,
            ..AT
        },
        Window {
            round: AT.round - 1,
            ..AT
        },
        Window {
            expires_ms: AT.expires_ms + 1,
            ..AT
        },
    ] {
        for raw in [GOOD, BAD] {
            assert_eq!(decode(wrong, &hex(raw)), Err(Invalid));
        }
    }
}

#[test]
fn all_unsigned_count_words_checked_in_each_slot() {
    let mut raw = hex(GOOD);
    let mut total = 0;
    let mut valid = 0;
    for value in 0..=u16::MAX {
        for (r, m, t, ok) in [
            (value, 0, 0, value <= 256),
            (256, value, 0, value <= 256),
            (256, 0, value, value < 256),
        ] {
            let reply = counts(r, m, t);
            put(&mut raw, 22, 2, i64::from(r));
            put(&mut raw, 24, 2, i64::from(m));
            put(&mut raw, 26, 2, i64::from(t));
            if ok {
                verify(AT, reply, &raw);
                valid += 1;
            } else {
                assert!(encode(AT, reply).is_err());
                assert_eq!(decode(AT, &raw), Err(Invalid));
            }
            total += 1;
        }
    }
    for reply in [
        counts(0, 1, 0),
        counts(0, 0, 1),
        counts(1, 0, 1),
        counts(2, 3, 0),
        counts(2, 0, 2),
    ] {
        assert!(encode(AT, reply).is_err());
    }
    assert_eq!((total, valid), (196_608, 770));
}

#[test]
fn every_legal_triple_matches_independent_header_and_payload_oracle() {
    let mut expected = hex(GOOD);
    let mut n = 0;
    for rows in 0..=256 {
        put(&mut expected, 22, 2, i64::from(rows));
        for marked in 0..=rows {
            put(&mut expected, 24, 2, i64::from(marked));
            for ties in 0..rows.max(1) {
                put(&mut expected, 26, 2, i64::from(ties));
                verify(AT, counts(rows, marked, ties), &expected);
                n += 1;
            }
        }
    }
    assert_eq!(n, 5_658_113);
}

// The oracle assembles ordered words, not an encoded Window. Both
// languages check every byte; the checksum is only a compact run label.
#[test]
fn canonical_cross_language_tape_uses_every_nonzero_round() {
    let mut digest: u32 = 0x811c_9dc5;
    let mut total = 0;
    let mut octets = 0;
    for n in 1i64..=65_535 {
        let round = (n * 40_503) & 0xffff;
        let until = ((n & 0x7fff) << 48) | (n << 32) | ((n ^ 0x5a5a) << 16) | n;
        let w = Window {
            binding: ((n ^ 0xa5a5) << 16) | n,
            round,
            confirmed_ms: until - 60_000,
            now_ms: until - 1,
            expires_ms: until,
        };
        let r = n % 257;
        let m = (n * 17) % (r + 1);
        let t = (n * 61) % r.max(1);
        for status in [0u8, 1] {
            let mut expected = [0u8; 28];
            expected[..8].copy_from_slice(&[84, 88, 83, 82, 1, 1, status, 0]);
            let words = [n ^ 0xa5a5, n, round, n & 0x7fff, n, n ^ 0x5a5a, n, r, m, t];
            for (i, word) in words.iter().enumerate() {
                expected[8 + 2 * i] = (word / 256) as u8;
                expected[9 + 2 * i] = (word % 256) as u8;
            }
            let (reply, length) = if status == 0 {
                (counts(r as u16, m as u16, t as u16), 28)
            } else {
                (Reply::Unavailable, 22)
            };
            let frame = encode(w, reply).unwrap();
            assert_eq!(frame.bytes(), &expected[..length]);
            assert_eq!(decode(w, &expected[..length]), Ok(reply));
            for &b in frame.bytes() {
                digest = (digest ^ u32::from(b)).wrapping_mul(0x0100_0193);
                octets += 1;
            }
            total += 1;
        }
    }
    assert_eq!((total, octets, digest), (131_070, 3_276_750, 0x3fbf_5088));
    println!("TXSR-CROSS {total} {octets} {digest:08x}");
}
