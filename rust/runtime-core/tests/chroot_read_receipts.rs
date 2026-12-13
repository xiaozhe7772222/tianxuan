#[path = "../examples/chroot_read_receipts.rs"]
mod example;

use std::collections::HashSet;
use std::num::NonZeroU64;
use tianxuan_runtime_core::chroot_probe::{
    ObjectId, Registration, ReleaseSource, Report, MAX_RECEIPT_BYTES, RECEIPT_SCHEMA,
};

#[test]
fn fixture_matches_all_seventeen_variants_byte_for_byte() {
    let mut actual = String::new();
    let mut keys = HashSet::new();
    for report in example::synthetic_reports() {
        assert!(keys.insert((report.status(), report.reason())));
        let json = report.receipt_json();
        assert!(json.len() <= MAX_RECEIPT_BYTES);
        assert!(json.is_ascii());
        assert!(!json.contains(['\r', '\n']));
        actual.push_str(&json);
        actual.push('\n');
    }
    assert_eq!(RECEIPT_SCHEMA, "tianxuan.registered_chroot_read.v1");
    assert_eq!(actual, include_str!("fixtures/chroot-read-v1.ndjson"));
}

#[test]
fn failures_do_not_disclose_a_verified_backend_or_identity() {
    for report in example::synthetic_reports().into_iter().skip(1) {
        let json = report.receipt_json();
        assert!(json.contains(r#""verifiedBackend":null,"identity":null"#));
        assert!(!json.contains("registrationLabel"));
        assert!(!json.contains("inode"));
        assert!(report.reason().is_some());
    }
}

#[test]
fn full_length_identifiers_and_u64_numbers_fit_the_wire_budget() {
    let label = "x".repeat(64);
    let distro = "d".repeat(32);
    let id = "o".repeat(64);
    let r = Registration::new(
        &label,
        &distro,
        &id,
        ObjectId {
            device: u64::MAX,
            inode: NonZeroU64::MAX,
        },
        ReleaseSource::Etc,
        ObjectId {
            device: u64::MAX - 1,
            inode: NonZeroU64::MAX,
        },
    )
    .unwrap();
    let json = Report::Supported(r).receipt_json();
    assert!(json.len() <= MAX_RECEIPT_BYTES);
    assert!(json.contains(r#""source":"etc""#));
    assert!(json.contains(r#""device":"18446744073709551614","inode":"18446744073709551615""#));
    assert!(json.contains(r#""reason":null"#));
    assert!(!json.contains("command"));
}
