use tianxuan_workspace_ingress::{
    Decision, Delivery, Receiver, Reject, Scope, Summary, MAX_BYTES, MAX_RECORDS, SCHEMA, VERSION,
};
const BINDING: u32 = 0x89abcdef;
fn check(payload: &[u8]) -> Result<Summary, Reject> {
    // The trusted synthetic reference has independent backing storage.
    let reviewed = payload.to_vec();
    let decision = Decision::Confirmed {
        binding: BINDING,
        round: 1,
        scope: Scope::SyntheticWorkspaceSummary,
        confirmed_ms: 10,
        expires_ms: 20,
        reviewed: &reviewed,
    };
    Receiver::new(BINDING).unwrap().ingest(Delivery {
        binding: BINDING,
        round: 1,
        now_ms: 15,
        decision,
        payload,
    })
}
fn decode(hex: &str) -> Vec<u8> {
    if hex == "-" {
        return Vec::new();
    }
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn complete_big_endian_corpus_matches_independent_node_reference() {
    let (mut all, mut accepted, mut invalid, mut oversized) = (0, 0, 0, 0);
    for line in include_str!("../evidence/frames.tsv").lines().skip(1) {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 3);
        let actual = match check(&decode(fields[1])) {
            Ok(Summary {
                rows,
                marked_owned,
                adjacent_ties,
            }) => {
                accepted += 1;
                format!("{rows}:{marked_owned}:{adjacent_ties}")
            }
            Err(Reject::Frame(error)) => {
                invalid += 1;
                format!("{error:?}")
            }
            Err(Reject::TooLarge) => {
                oversized += 1;
                "TooLarge".into()
            }
            Err(other) => panic!("unexpected {other:?}"),
        };
        assert_eq!(actual, fields[2], "{}", fields[0]);
        all += 1;
    }
    assert_eq!((all, accepted, invalid, oversized), (1562, 145, 1415, 2));
}

fn header(n: u16) -> Vec<u8> {
    let mut bytes = b"TXWI\x01\x01\x00\x39\x89\xab\xcd\xef\x00\x01".to_vec();
    bytes.extend(n.to_be_bytes());
    bytes
}

#[test]
fn every_count_and_all_proper_prefixes_of_a_maximum_frame() {
    use tianxuan_workspace_ingress::FrameError::*;
    assert_eq!(
        (VERSION, SCHEMA, MAX_RECORDS, MAX_BYTES),
        (1, 57, 256, 3088)
    );
    let mut bytes = header(0);
    assert_eq!(
        check(&bytes),
        Ok(Summary {
            rows: 0,
            marked_owned: 0,
            adjacent_ties: 0
        })
    );
    for count in 1..=u16::MAX {
        bytes[14..16].copy_from_slice(&count.to_be_bytes());
        if usize::from(count) <= MAX_RECORDS {
            bytes.extend(count.to_be_bytes());
            bytes.extend(i64::MIN.to_be_bytes());
            bytes.extend([1, 0]);
            assert_eq!(
                check(&bytes),
                Ok(Summary {
                    rows: count,
                    marked_owned: count,
                    adjacent_ties: count - 1
                })
            );
        } else {
            assert_eq!(check(&bytes), Err(Reject::Frame(Count)));
        }
    }
    bytes[14..16].copy_from_slice(&256u16.to_be_bytes());
    assert_eq!(bytes.len(), MAX_BYTES);
    for end in 0..MAX_BYTES {
        let error = if end < 16 { Header } else { Length };
        assert_eq!(check(&bytes[..end]), Err(Reject::Frame(error)));
    }
    bytes.push(0);
    assert_eq!(check(&bytes), Err(Reject::TooLarge));
}

#[test]
fn all_16_bit_slot_schema_and_round_values_fail_closed_except_exact_matches() {
    use tianxuan_workspace_ingress::FrameError::*;
    let mut bytes = header(1);
    bytes.extend([0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
    let valid = Ok(Summary {
        rows: 1,
        marked_owned: 1,
        adjacent_ties: 0,
    });
    for (index, required, error) in [(6, 57, Schema), (12, 1, Context), (16, 1, Slot)] {
        for value in 0..=u16::MAX {
            bytes[index..index + 2].copy_from_slice(&value.to_be_bytes());
            assert_eq!(
                check(&bytes),
                if value == required {
                    valid
                } else {
                    Err(Reject::Frame(error))
                }
            );
        }
        bytes[index..index + 2].copy_from_slice(&required.to_be_bytes());
    }
}

#[test]
fn every_signed_time_edge_and_order_preserve_ties_not_raw_values() {
    use tianxuan_workspace_ingress::FrameError::TimeOrder;
    let values = [i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX - 1, i64::MAX];
    for a in values {
        for b in values {
            let mut bytes = header(2);
            for (slot, time, bit) in [(2, a, 1), (1, b, 0)] {
                bytes.extend([0, slot]);
                bytes.extend(time.to_be_bytes());
                bytes.extend([bit, 0]);
            }
            let expected = if a > b {
                Err(Reject::Frame(TimeOrder))
            } else {
                Ok(Summary {
                    rows: 2,
                    marked_owned: 1,
                    adjacent_ties: u16::from(a == b),
                })
            };
            assert_eq!(check(&bytes), expected);
        }
    }
}
