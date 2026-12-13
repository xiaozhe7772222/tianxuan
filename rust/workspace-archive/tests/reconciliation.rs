use tianxuan_workspace_archive::{
    reconciliation::{
        review_existing, AliasField as Name, ArchiveBoundary as Archive, DuplicatePrimaryKey,
        ExistingPrivateTarget as Target, Finding as F, LinkBoundary as Link, Marker, NameRelation,
        OtherContents, RegisteredPath as Path, RegisteredRow as Row, TypeField as Type,
    },
    MetadataProbe, ProjectType, SelectedName,
};

fn selected() -> SelectedName<'static> {
    SelectedName::parse("  Demo  ").unwrap()
}
fn target<'a>(flags: u8, exact: bool) -> Target<'a> {
    Target {
        canonical_equals_requested: exact,
        marker: if flags & 1 != 0 {
            Marker::Unavailable
        } else {
            Marker::Absent
        },
        unlink_marker: flags & 2 != 0,
        staging_name: flags & 4 != 0,
        other_contents: if flags & 16 != 0 {
            OtherContents::ListingUnavailable
        } else if flags & 8 != 0 {
            OtherContents::Present
        } else {
            OtherContents::None
        },
    }
}
fn row(name: &str, code: char) -> Row<'_> {
    Row {
        name,
        created_at_ms: 17,
        owns_directory: true,
        path: match code {
            'T' => Path::SameCanonicalTarget,
            'U' => Path::CanonicalLookupFailed,
            'S' => Path::OutsidePrivate,
            'E' | 'M' | 'A' => Path::OtherPrivate {
                canonical_equals_absolute: code != 'A',
                absent_confirmed_without_following_links: code != 'E',
            },
            _ => panic!("unexpected row relation"),
        },
    }
}

#[test]
fn compare_original_link_and_archive_guards_for_all_synthetic_registries() {
    let (mut cases, mut links, mut archives, mut stale_only) = (0, 0, 0, 0);
    for line in include_str!("../evidence/reconciliation.tsv")
        .lines()
        .skip(1)
    {
        let columns: Vec<_> = line.split('\t').collect();
        assert_eq!(columns.len(), 6);
        let mut rows = vec![];
        if columns[0] != "-" {
            rows.push(row("Demo", columns[0].chars().next().unwrap()));
        }
        if columns[1] != "-" {
            for (i, kind) in columns[1].chars().enumerate() {
                rows.push(row(["Other0", "Other1", "Other2"][i], kind));
            }
        }
        let t = target(columns[3].parse().unwrap(), columns[2] == "1");
        let original = rows.clone();
        let review = review_existing(selected(), t, &rows).unwrap();
        assert_eq!(rows, original);
        let link = match review.legacy_link {
            Link::ExistingName => "name-io",
            Link::DirectoryAlreadyLinked => "duplicate-io",
            Link::BeforeUnlinkMarkerCleanup => "before-marker",
        };
        let archive = match review.legacy_archive {
            Archive::ExistingName => "name-io",
            Archive::ExistingNameLookupFailed => "lookup-io",
            Archive::DirectoryAlreadyLinked => "duplicate-io",
            Archive::NonCanonicalTarget => "canonical-io",
            Archive::EmptyDirectoryRequired => "nonempty-io",
            Archive::BeforeMaterialization => "before-input",
        };
        assert_eq!((link, archive), (columns[4], columns[5]), "{line}");
        for (time, owner) in [(i64::MIN, false), (0, true), (i64::MAX, false)] {
            for record in &mut rows {
                record.created_at_ms = time;
                record.owns_directory = owner;
            }
            assert_eq!(review_existing(selected(), t, &rows).unwrap(), review);
        }
        cases += 1;
        links += usize::from(link == "before-marker");
        archives += usize::from(archive == "before-input");
        stale_only += usize::from(link == "name-io" && archive == "before-input");
    }
    assert_eq!((cases, links, archives, stale_only), (400, 56, 5, 2));
}

#[test]
fn stale_alias_exception_is_narrow_and_never_applies_to_reassociation() {
    for canonical in [false, true] {
        for absent in [false, true] {
            let stale = canonical && absent;
            let mut record = row("Demo", 'E');
            record.path = Path::OtherPrivate {
                canonical_equals_absolute: canonical,
                absent_confirmed_without_following_links: absent,
            };
            let r = review_existing(selected(), target(0, true), &[record]).unwrap();
            assert_eq!(r.legacy_link, Link::ExistingName);
            assert_eq!(
                r.legacy_archive,
                if stale {
                    Archive::BeforeMaterialization
                } else {
                    Archive::ExistingName
                }
            );
            assert_eq!(
                r.findings,
                [F::RegisteredName {
                    row: 0,
                    relation: if stale {
                        NameRelation::ConfirmedMissingPrivate
                    } else {
                        NameRelation::DifferentPrivate
                    }
                }]
            );
        }
    }
    for (code, relation) in [
        ('T', NameRelation::SameDirectory),
        ('S', NameRelation::OutsidePrivate),
        ('U', NameRelation::Unresolved),
    ] {
        let r = review_existing(selected(), target(0, true), &[row("Demo", code)]).unwrap();
        assert_eq!(r.findings, [F::RegisteredName { row: 0, relation }]);
        assert_eq!(r.legacy_link, Link::ExistingName);
        assert_eq!(
            r.legacy_archive,
            if code == 'U' {
                Archive::ExistingNameLookupFailed
            } else {
                Archive::ExistingName
            }
        );
    }
}

#[test]
fn unrelated_lookup_failures_remain_reviewable_even_when_old_checks_ignored_them() {
    let other = [row("Elsewhere", 'U')];
    let free = review_existing(selected(), target(0, true), &other).unwrap();
    assert_eq!(free.findings, [F::UnresolvedOtherPath { row: 0 }]);
    assert_eq!(free.legacy_link, Link::BeforeUnlinkMarkerCleanup);
    assert_eq!(free.legacy_archive, Archive::BeforeMaterialization);
    let many = [
        row("demo", 'T'),
        row("Unknown", 'U'),
        row("Renamed", 'T'),
        row("Demo", 'M'),
    ];
    let r = review_existing(selected(), target(0, true), &many).unwrap();
    assert_eq!(
        r.findings,
        [
            F::OtherAliasAtTarget { row: 0 },
            F::UnresolvedOtherPath { row: 1 },
            F::OtherAliasAtTarget { row: 2 },
            F::RegisteredName {
                row: 3,
                relation: NameRelation::ConfirmedMissingPrivate
            },
        ]
    );
    assert_eq!(r.legacy_link, Link::ExistingName);
    assert_eq!(r.legacy_archive, Archive::DirectoryAlreadyLinked);
}

#[test]
fn unlink_and_private_canonical_aliases_have_different_historical_boundaries() {
    let unlink = review_existing(selected(), target(2, true), &[]).unwrap();
    assert_eq!(unlink.findings, [F::UnlinkMarker]);
    assert_eq!(unlink.legacy_link, Link::BeforeUnlinkMarkerCleanup);
    assert_eq!(unlink.legacy_archive, Archive::EmptyDirectoryRequired);
    let opaque = review_existing(selected(), target(23, false), &[]).unwrap();
    assert_eq!(
        opaque.findings,
        [
            F::NonCanonicalRequest,
            F::UnlinkMarker,
            F::StagingName,
            F::ListingUnavailable,
            F::UnavailableMarker
        ]
    );
    assert_eq!(opaque.legacy_link, Link::BeforeUnlinkMarkerCleanup);
    assert_eq!(opaque.legacy_archive, Archive::NonCanonicalTarget);
    let duplicate = review_existing(selected(), target(8, false), &[row("Other", 'T')]).unwrap();
    assert_eq!(
        duplicate.findings,
        [
            F::OtherAliasAtTarget { row: 0 },
            F::NonCanonicalRequest,
            F::OtherEntries
        ]
    );
    assert_eq!(duplicate.legacy_link, Link::DirectoryAlreadyLinked);
    assert_eq!(duplicate.legacy_archive, Archive::NonCanonicalTarget);
}

#[test]
fn inspect_all_marker_field_combinations_without_trusting_source_or_time() {
    let aliases = [
        ("", Name::Missing),
        ("name=\n", Name::Invalid),
        ("name=sdcard\n", Name::Invalid),
        ("name=bad/name\n", Name::Invalid),
        ("name=  Demo  \n", Name::SelectedName),
        ("name=Taken\n", Name::OtherRegisteredName { row: 1 }),
        ("name=taken\n", Name::OtherName),
        ("name=New\nname=Demo\n", Name::OtherName),
    ];
    let mut types = vec![
        ("".to_owned(), Type::Missing),
        ("type=\n".to_owned(), Type::Empty),
        ("type=Unknown\n".to_owned(), Type::Unknown),
    ];
    for kind in ProjectType::ALL {
        types.push((format!("type={}\n", kind.as_str()), Type::Known(kind)));
    }
    let rows = [row("First", 'E'), row("Taken", 'S')];
    let mut checks = 0;
    for (label, name) in aliases {
        for (text, kind) in &types {
            for extras in [
                "",
                "source=GITHUB\nimportedAt=-1\n",
                "source=unknown\nimportedAt=wrong\n",
            ] {
                let marker = MetadataProbe::from_text(&format!("{extras}{label}{text}"));
                let t = Target {
                    marker: Marker::Probe(&marker),
                    ..target(0, true)
                };
                let r = review_existing(selected(), t, &rows).unwrap();
                assert_eq!(r.findings, [F::MarkerFields { name, kind: *kind }]);
                assert_eq!(r.legacy_link, Link::BeforeUnlinkMarkerCleanup);
                assert_eq!(r.legacy_archive, Archive::EmptyDirectoryRequired);
                checks += 1;
            }
        }
    }
    assert_eq!(checks, 168);
}

#[test]
fn unusable_or_truncated_marker_does_not_erase_other_conflicts() {
    let units = "type=FUTURE\nname=Demo"
        .encode_utf16()
        .chain([0xd800])
        .collect::<Vec<_>>();
    let marker = MetadataProbe::from_utf16(&units);
    let t = Target {
        marker: Marker::Probe(&marker),
        ..target(2, true)
    };
    let r = review_existing(selected(), t, &[row("Original", 'T')]).unwrap();
    assert_eq!(
        r.findings,
        [
            F::OtherAliasAtTarget { row: 0 },
            F::UnlinkMarker,
            F::MarkerFields {
                name: Name::Invalid,
                kind: Type::Unknown
            }
        ]
    );
    let unreadable = review_existing(selected(), target(1, true), &[]).unwrap();
    assert_eq!(unreadable.findings, [F::UnavailableMarker]);
    assert_eq!(unreadable.legacy_archive, Archive::EmptyDirectoryRequired);
}

#[test]
fn duplicate_primary_keys_do_not_silently_select_a_winner() {
    for duplicate in ["Demo", "Other"] {
        let rows = [
            row(duplicate, 'U'),
            row("Elsewhere", 'S'),
            row(duplicate, 'M'),
        ];
        assert_eq!(
            review_existing(selected(), target(0, true), &rows),
            Err(DuplicatePrimaryKey {
                first: 0,
                repeated: 2
            })
        );
    }
    let case_distinct = [row("demo", 'E'), row("DEMO", 'E')];
    let review = review_existing(selected(), target(0, true), &case_distinct).unwrap();
    assert!(review.findings.is_empty());
    assert_eq!(review.legacy_link, Link::BeforeUnlinkMarkerCleanup);
}
