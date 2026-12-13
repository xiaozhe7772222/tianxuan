use std::borrow::Cow;
use tianxuan_data_contracts::blob::*;

#[test]
fn chars_count_like_kotlin_below_at_and_above_the_threshold() {
    let n = INLINE_BELOW_UTF16_UNITS;
    assert_eq!(n, 49_152);
    for token in ["a", "字", "é", "🚀", "e\u{301}", "\r\n", "👩‍💻"] {
        let unit_count = token.encode_utf16().count();
        for length in [n - 1, n, n + 1] {
            let payload = token.repeat(length / unit_count) + &"a".repeat(length % unit_count);
            assert_eq!(payload.encode_utf16().count(), length);
            assert_eq!(requires_blob(&payload), length >= n);
        }
    }
}

#[test]
fn large_utf8_payload_can_still_be_inline_and_never_become_a_pointer() {
    let payload = "玄".repeat(49_151);
    assert!(payload.len() > INLINE_BELOW_UTF16_UNITS);
    let plan = WritePlan::for_row("s", "e", &payload);
    assert!(matches!(plan.placement(), Placement::Inline));
    assert!(matches!(plan.value_after_host_write(true),Cow::Borrowed(s) if s == payload));
    assert_eq!(
        ReadPlan::for_row("s", "e", &payload).legacy_value(Some("wrong")),
        payload
    );
}

#[test]
fn normalized_names_and_utf8_roundtrip_require_host_success() {
    let payload = "🌌".repeat(24_576);
    let plan = WritePlan::for_row("s A", "id:2-_.", &payload);
    match plan.placement() {
        Placement::ExternalCandidate(c) => {
            assert_eq!(c.relative(), "harness_blobs/s_A/id_2-_..json");
            assert!(c.ids_were_normalized());
        }
        _ => panic!("expected external candidate"),
    }
    let pointer = plan.value_after_host_write(true);
    assert_eq!(pointer, "@@TIANXUAN_BLOB@@:harness_blobs/s_A/id_2-_..json");
    let read = ReadPlan::for_row("s A", "id:2-_.", &pointer);
    assert!(matches!(read.lookup(), Lookup::ExternalCandidate(_)));
    assert_eq!(read.legacy_value(Some(&payload)), payload);
}

#[test]
fn absent_file_read_failure_and_write_failure_preserve_original_text() {
    let payload = "A".repeat(120 * 1024);
    let plan = WritePlan::for_row("s", "e", &payload);
    assert_eq!(plan.value_after_host_write(false), payload);
    let reference = WritePlan::for_row("s", "e", &payload).value_after_host_write(true);
    assert_eq!(
        ReadPlan::for_row("s", "e", &reference).legacy_value(None),
        reference
    );
    assert_eq!(
        ReadPlan::for_row("s", "e", &reference).legacy_value(Some("")),
        ""
    );
}

#[test]
fn invalid_or_foreign_pointer_is_not_dereferenced_and_inline_prefix_is_exact() {
    for bad in [
        "",
        "other/session/id.json",
        "harness_blobs/s/other.json",
        "harness_blobs/session/e.json",
        "harness_blobs/s/e.json/extra",
    ] {
        let value = format!("{PREFIX}{bad}");
        let plan = ReadPlan::for_row("s", "e", &value);
        assert!(matches!(plan.lookup(), Lookup::UnverifiedPointer));
        assert_eq!(plan.legacy_value(Some("ignore")), value);
    }
    for inline in [
        "",
        " @@TIANXUAN_BLOB@@:harness_blobs/s/e.json",
        "{\"text\":\"@@TIANXUAN_BLOB@@:\"}",
    ] {
        let plan = ReadPlan::for_row("s", "e", inline);
        assert!(matches!(plan.lookup(), Lookup::Inline));
        assert_eq!(plan.legacy_value(Some("ignored")), inline);
    }
}

#[test]
fn ambiguous_directory_or_empty_id_never_produces_a_target() {
    let payload = "x".repeat(49_152);
    for (s, e) in [("", "e"), (".", "e"), ("..", "e"), ("s", "")] {
        let plan = WritePlan::for_row(s, e, &payload);
        assert!(matches!(plan.placement(), Placement::InvalidIdentifiers));
        assert_eq!(plan.value_after_host_write(true), payload);
    }
}

#[test]
fn distinct_input_ids_can_sanitize_to_one_candidate_this_is_not_ownership() {
    let payload = "x".repeat(49_152);
    let a = WritePlan::for_row("s a", "e", &payload);
    let b = WritePlan::for_row("s_a", "e", &payload);
    let (Placement::ExternalCandidate(a), Placement::ExternalCandidate(b)) =
        (a.placement(), b.placement())
    else {
        panic!("expected candidate")
    };
    assert_eq!(a.relative(), b.relative());
    assert!(a.ids_were_normalized());
    assert!(!b.ids_were_normalized());
}
