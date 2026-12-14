use tianxuan_workspace_archive::guest_display::{
    linux_path_for, uses_shared_storage, Canonical, Error, Fallback, Query, Registration, Space,
    StorageHint,
};
use Canonical::{Key, Threw};
use Query::{Directory, InternalRoot, SharedRoot};
use StorageHint::*;

fn query(raw: &str) -> Canonical<'_> {
    if raw == "!" {
        Threw
    } else {
        Key(raw)
    }
}

fn found<'a>(stored: &'a str, canonical: Canonical<'a>) -> Registration<'a> {
    Registration::Found { stored, canonical }
}

#[test]
fn compare_both_kotlin_decisions_and_stop_points_in_every_row() {
    let mut maps = [0; 6];
    let mut hints = [0; 3];
    let mut events = 0;
    let mut unresolved = 0;
    let mut positive_fallbacks = 0;
    let mut overlap = 0;
    for line in include_str!("../evidence/guest-display.tsv")
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 10);
        let d = query(fields[3]);
        let i = query(fields[4]);
        let s = query(fields[5]);
        let row = match fields[1] {
            "M" => Registration::Missing,
            "!" => Registration::Threw,
            "F" => found(fields[2], d),
            _ => panic!("bad registry token"),
        };
        let (tag, order, label) = match linux_path_for(d, i, s) {
            Ok(result) => {
                let tag = match result.space() {
                    Space::Internal => 0,
                    Space::Shared => 1,
                };
                assert_eq!(
                    result.is_root(),
                    matches!(fields[7], "/workspace" | "/sdcard")
                );
                (tag, "DIS", result.display_text())
            }
            Err(Error::CanonicalLookupThrew(Directory)) => (2, "D", "!D".into()),
            Err(Error::CanonicalLookupThrew(InternalRoot)) => (3, "DI", "!I".into()),
            Err(Error::CanonicalLookupThrew(SharedRoot)) => (4, "DIS", "!S".into()),
            Err(Error::OutsideBothRoots) => (5, "DIS", "!outside".into()),
            Err(err) => panic!("unexpected mapping error {err:?}"),
        };
        assert_eq!((order, label.as_str()), (fields[6], fields[7]), "{line}");
        maps[tag] += 1;
        events += order.len();
        let (lookup, value) = match uses_shared_storage(fields[0], row, s) {
            Err(Error::RegistrationLookupThrew) => {
                hints[2] += 1;
                ("Q", "!Q")
            }
            Err(err) => panic!("unexpected storage error {err:?}"),
            Ok(hint) => {
                let lookup = match hint {
                    ReservedName => "-",
                    MissingRegistration => "Q",
                    _ => "QDS",
                };
                let value = hint.legacy_indicator();
                hints[usize::from(value)] += 1;
                if let Unresolved { legacy_match, .. } = hint {
                    unresolved += 1;
                    positive_fallbacks += usize::from(legacy_match);
                    assert_eq!(hint.observed_shared_membership(), None);
                }
                if tag == 0 && hint == CanonicalInsideShared {
                    overlap += 1;
                }
                (lookup, if value { "1" } else { "0" })
            }
        };
        assert_eq!((lookup, value), (fields[8], fields[9]), "{line}");
        if lookup != "-" {
            events += lookup.len();
        }
    }
    assert_eq!(maps, [111, 79, 133, 76, 97, 136]);
    assert_eq!(hints, [432, 170, 30]);
    assert_eq!(
        (events, unresolved, positive_fallbacks, overlap),
        (3276, 193, 40, 29)
    );
}

#[test]
fn eager_queries_fail_before_even_an_obvious_location_can_be_displayed() {
    for d in [
        Threw,
        Key("/v/private/demo"),
        Key("/v/shared/demo"),
        Key("/unknown"),
    ] {
        for i in [Threw, Key("/v/private")] {
            for s in [Threw, Key("/v/shared")] {
                let expected = if d == Threw {
                    Directory
                } else if i == Threw {
                    InternalRoot
                } else if s == Threw {
                    SharedRoot
                } else {
                    continue;
                };
                assert_eq!(
                    linux_path_for(d, i, s),
                    Err(Error::CanonicalLookupThrew(expected))
                );
            }
        }
    }
}

#[test]
fn exact_reserved_name_short_circuits_but_is_not_a_canonical_observation() {
    let hint = uses_shared_storage("sdcard", Registration::Threw, Key("bad")).unwrap();
    assert_eq!(hint, ReservedName);
    assert!(hint.legacy_indicator());
    assert_eq!(hint.observed_shared_membership(), None);
    for name in ["SDCARD", "sdcard ", "/sdcard", "sdcard/file", "", "alias"] {
        assert_eq!(
            uses_shared_storage(name, Registration::Threw, Threw),
            Err(Error::RegistrationLookupThrew)
        );
        let miss = uses_shared_storage(name, Registration::Missing, Key("bad")).unwrap();
        assert_eq!(miss, MissingRegistration);
        assert!(!miss.legacy_indicator());
        assert_eq!(miss.observed_shared_membership(), None);
    }
}

#[test]
fn fallback_spellings_can_be_misleading_and_never_become_a_guest_label() {
    let shared = "/storage/emulated/0";
    let raw = "/storage/emulated/0/../elsewhere";
    let cases = [
        (raw, Threw, Key(shared), Fallback::StoredSpelling, true),
        (
            raw,
            Threw,
            Key("/virtual/s"),
            Fallback::StoredSpelling,
            false,
        ),
        (
            raw,
            Key("/virtual/s/other"),
            Threw,
            Fallback::SharedRootSpelling,
            false,
        ),
        (
            "ignored",
            Key("/storage/emulated/0/name"),
            Threw,
            Fallback::SharedRootSpelling,
            true,
        ),
        (raw, Threw, Threw, Fallback::BothSpellings, true),
        (
            "/storage/emulated/01/name",
            Threw,
            Threw,
            Fallback::BothSpellings,
            false,
        ),
        ("/sdcard/name", Threw, Threw, Fallback::BothSpellings, false),
    ];
    for (stored, d, s, fallback, legacy_match) in cases {
        let hint = uses_shared_storage("alias", found(stored, d), s).unwrap();
        assert_eq!(
            hint,
            Unresolved {
                fallback,
                legacy_match
            }
        );
        assert_eq!(hint.observed_shared_membership(), None);
        assert!(linux_path_for(d, Key("/virtual/i"), s).is_err());
    }
    let different =
        uses_shared_storage("alias", found(raw, Key("/virtual/other")), Key(shared)).unwrap();
    assert_eq!(different, CanonicalOutsideShared);
    assert_eq!(different.observed_shared_membership(), Some(false));
    assert_eq!(
        linux_path_for(Key("/virtual/other"), Key("/virtual/i"), Key(shared)),
        Err(Error::OutsideBothRoots)
    );
}

#[test]
fn more_specific_shared_root_does_not_override_the_internal_branch() {
    let d = Key("/v/i/shared/a/b");
    let s = Key("/v/i/shared");
    let out = linux_path_for(d, Key("/v/i"), s).unwrap();
    assert_eq!(out.space(), Space::Internal);
    assert_eq!(out.display_text(), "/workspace/shared/a/b");
    assert!(!out.is_root());
    let hint = uses_shared_storage("alias", found("other", d), s).unwrap();
    assert_eq!(hint, CanonicalInsideShared);
    assert_eq!(hint.observed_shared_membership(), Some(true));
}

#[test]
fn exact_roots_are_representable_but_prefix_lookalikes_and_dot_segments_are_not() {
    for (key, want) in [("/v/i", "/workspace"), ("/v/s", "/sdcard")] {
        let label = linux_path_for(Key(key), Key("/v/i"), Key("/v/s")).unwrap();
        assert!(label.is_root());
        assert_eq!(label.display_text(), want);
    }
    for raw in [
        "/v/i2",
        "/v/S",
        "/v/i\\file",
        "/v/same",
        "/v",
        "/v/i-old/demo",
        "/unknown",
    ] {
        assert_eq!(
            linux_path_for(Key(raw), Key("/v/i"), Key("/v/s")),
            Err(Error::OutsideBothRoots)
        );
    }
    for bad in [
        "",
        "relative",
        "/v//s",
        "/v/i/",
        "/v/i/../s",
        "/v/s/.",
        "/v/i/a\0b",
    ] {
        assert_eq!(
            linux_path_for(Key(bad), Key("/v/i"), Key("/v/s")),
            Err(Error::InvalidObservation(Directory))
        );
        assert_eq!(
            linux_path_for(Key("/v/s"), Key(bad), Key("/v/s")),
            Err(Error::InvalidObservation(InternalRoot))
        );
        assert_eq!(
            linux_path_for(Key("/v/i"), Key("/v/i"), Key(bad)),
            Err(Error::InvalidObservation(SharedRoot))
        );
        assert_eq!(
            uses_shared_storage("a", found("/v/s", Key(bad)), Key("/v/s")),
            Err(Error::InvalidObservation(Directory))
        );
        assert_eq!(
            uses_shared_storage("a", found("/v/s", Threw), Key(bad)),
            Err(Error::InvalidObservation(SharedRoot))
        );
    }
    // The historical "/" + separator test literally requires a "//" prefix.
    assert_eq!(
        linux_path_for(Key("/other"), Key("/"), Key("/v/s")),
        Err(Error::OutsideBothRoots)
    );
    assert_eq!(
        linux_path_for(Key("/"), Key("/"), Key("/v/s"))
            .unwrap()
            .display_text(),
        "/workspace"
    );
}

#[test]
fn names_are_not_paths_and_display_never_normalizes_or_decodes_segments() {
    for leaf in [
        "projects/demo",
        "existing-source",
        "Пример",
        "文/🚀",
        "a\\b",
        "a%2Fb",
        " %2E%2E ",
        "é",
        "e\u{301}",
        "sdcard",
        "a b/ c ",
        "#?x=1",
    ] {
        let key = format!("/virtual/{leaf}");
        let display = linux_path_for(Key(&key), Key("/virtual"), Key("/shared")).unwrap();
        assert_eq!(display.display_text(), format!("/workspace/{leaf}"));
        let lookup = found("/shared/spelling", Key(&key));
        for name in ["other", "alias", "/workspace/demo"] {
            assert_eq!(
                uses_shared_storage(name, lookup, Key("/shared")),
                Ok(CanonicalOutsideShared)
            );
        }
    }
}
