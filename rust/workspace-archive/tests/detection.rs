use tianxuan_workspace_archive::{
    detection::{
        detect_project_type, Basis, Check, Child, Detection, Listing, Observations, Query,
    },
    MetadataProbe, ProjectType, MAX_METADATA_UNITS,
};
use Check::{No, Threw, Yes};
use ProjectType::{Android, Flutter, General, Reverse};
use Query::*;

fn unescape(value: &str) -> String {
    value
        .replace("\\r", "\r")
        .replace("\\n", "\n")
        .replace("\\t", "\t")
        .replace("\\uFEFF", "\u{feff}")
        .replace("\\u0020", " ")
        .replace("\\u00A0", "\u{a0}")
}

fn signal(code: &str) -> Query {
    match code {
        "P" => PubspecYaml,
        "S" => SettingsGradleKts,
        "A" => AppBuildGradleKts,
        "B" => BuildGradle,
        "I" => ApkInfoProperties,
        "R" => RootListing,
        "D" => UnpackedDirectory,
        "U" => UnpackedListing,
        _ if code.starts_with('r') => RootFile(code[1..].parse().unwrap()),
        _ if code.starts_with('u') => UnpackedFile(code[1..].parse().unwrap()),
        _ => panic!("unknown signal {code}"),
    }
}

fn flag(byte: u8) -> Check {
    match byte {
        b'0' => No,
        b'1' => Yes,
        b'!' => Threw,
        _ => panic!("invalid check"),
    }
}

fn children(raw: &str) -> Vec<(String, Check)> {
    if matches!(raw, "[]" | "-" | "!") {
        return Vec::new();
    }
    raw.split(',')
        .map(|item| (unescape(&item[1..]), flag(item.as_bytes()[0])))
        .collect()
}

fn entries<'a>(
    items: &'a [(String, Check)],
    constructor: fn(usize) -> Query,
    forced: &[Query],
) -> Vec<Child<'a>> {
    items
        .iter()
        .enumerate()
        .map(|(row, (name, status))| {
            let value = if forced.contains(&constructor(row)) {
                Threw
            } else {
                *status
            };
            Child::new(name, value).unwrap()
        })
        .collect()
}

fn replay(columns: &[&str], forced: &[Query]) -> Result<Detection, Query> {
    let metadata = match columns[0] {
        "-" | "!" => None,
        value => Some(MetadataProbe::from_text(&unescape(value))),
    };
    let check = |query, value| {
        if forced.contains(&query) {
            Threw
        } else {
            value
        }
    };
    let flags = columns[1].as_bytes();
    let root = children(columns[2]);
    let unpacked = children(columns[3]);
    let roots = entries(&root, RootFile, forced);
    let unpacked_items = entries(&unpacked, UnpackedFile, forced);
    let listing = |raw: &str, query, items| {
        if forced.contains(&query) || raw == "!" {
            Listing::Threw
        } else if raw == "-" {
            Listing::Null
        } else {
            Listing::Entries(items)
        }
    };
    detect_project_type(&Observations {
        metadata: metadata.as_ref(),
        pubspec_yaml_exists: check(PubspecYaml, flag(flags[0])),
        settings_gradle_kts_exists: check(SettingsGradleKts, flag(flags[1])),
        app_build_gradle_kts_exists: check(AppBuildGradleKts, flag(flags[2])),
        build_gradle_exists: check(BuildGradle, flag(flags[3])),
        apk_info_properties_is_file: check(ApkInfoProperties, flag(flags[4])),
        root_children: listing(columns[2], RootListing, &roots),
        unpacked_is_directory: check(UnpackedDirectory, flag(flags[5])),
        unpacked_children: listing(columns[3], UnpackedListing, &unpacked_items),
    })
}

fn expected(result: &str, structural_trace: &[Query]) -> Result<Detection, Query> {
    if let Some(code) = result.strip_prefix('!') {
        assert_eq!(structural_trace.last(), Some(&signal(code)));
        return Err(signal(code));
    }
    let kind = ProjectType::ALL
        .into_iter()
        .find(|kind| kind.as_str() == result)
        .unwrap();
    let basis = match structural_trace.last() {
        None => Basis::Metadata,
        Some(_) if kind == General => Basis::Fallback,
        Some(query) => Basis::Structure(*query),
    };
    Ok(Detection { kind, basis })
}

#[test]
fn compare_original_kotlin_types_failures_and_short_circuit_trace() {
    let (mut cases, mut errors, mut probes, mut pairs) = (0, 0, 0, 0);
    for row in include_str!("../evidence/detection.tsv").lines().skip(1) {
        let columns: Vec<_> = row.split('\t').collect();
        assert_eq!(columns.len(), 6);
        let mut events = columns[4].split(',');
        assert_eq!(events.next(), Some("M"));
        let trace: Vec<_> = events.map(signal).collect();
        let result = expected(columns[5], &trace);
        assert_eq!(replay(&columns, &[]), result, "{row}");
        // Fail every possible query one at a time. An unvisited observation
        // must remain irrelevant; a visited one must be the stopping point.
        let all = [
            PubspecYaml,
            SettingsGradleKts,
            AppBuildGradleKts,
            BuildGradle,
            ApkInfoProperties,
            RootListing,
            UnpackedDirectory,
            UnpackedListing,
        ]
        .into_iter()
        .chain((0..children(columns[2]).len()).map(RootFile))
        .chain((0..children(columns[3]).len()).map(UnpackedFile));
        for probe in all {
            let outcome = if trace.contains(&probe) {
                Err(probe)
            } else {
                result
            };
            assert_eq!(replay(&columns, &[probe]), outcome, "{row} at {probe:?}");
            probes += 1;
        }
        // When adjacent probes both throw, the original earlier one must win.
        for pair in trace.windows(2) {
            assert_eq!(replay(&columns, pair), Err(pair[0]), "{row} at {pair:?}");
            pairs += 1;
        }
        cases += 1;
        errors += usize::from(result.is_err());
    }
    assert_eq!((cases, errors, probes, pairs), (950, 17, 8544, 1421));
}

#[test]
fn explicit_metadata_including_general_overrides_all_structural_hints() {
    for kind in ProjectType::ALL {
        let marker = MetadataProbe::from_text(&format!("type= {}\r\ntype=OTHER\n", kind.as_str()));
        let snapshot = Observations {
            metadata: Some(&marker),
            pubspec_yaml_exists: Yes,
            settings_gradle_kts_exists: Yes,
            app_build_gradle_kts_exists: Yes,
            build_gradle_exists: Yes,
            apk_info_properties_is_file: Yes,
            root_children: Listing::Threw,
            unpacked_is_directory: Threw,
            unpacked_children: Listing::Threw,
        };
        assert_eq!(
            detect_project_type(&snapshot),
            Ok(Detection {
                kind,
                basis: Basis::Metadata
            })
        );
    }
}

#[test]
fn presence_for_discovery_does_not_imply_a_recognized_marker() {
    for text in [
        "type=",
        "type=unknown\ntype=GENERAL",
        "type=android",
        "type=ANDROIDX",
        "type=GENERA\u{fffd}",
    ] {
        let marker = MetadataProbe::from_text(text);
        assert!(marker.has_type_marker());
        let result = detect_project_type(&Observations {
            metadata: Some(&marker),
            pubspec_yaml_exists: Yes,
            settings_gradle_kts_exists: Yes,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            result,
            Detection {
                kind: Flutter,
                basis: Basis::Structure(PubspecYaml)
            }
        );
    }
    let units = "type=GENERAL"
        .encode_utf16()
        .chain([0xd800])
        .collect::<Vec<_>>();
    let broken = MetadataProbe::from_utf16(&units);
    let cutoff = MetadataProbe::from_text(&format!(
        "{}\ntype=GENERAL",
        "x".repeat(MAX_METADATA_UNITS - 2)
    ));
    for marker in [&broken, &cutoff] {
        let result = detect_project_type(&Observations {
            metadata: Some(marker),
            app_build_gradle_kts_exists: Yes,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            result,
            Detection {
                kind: Android,
                basis: Basis::Structure(AppBuildGradleKts)
            }
        );
    }
}

#[test]
fn null_listing_does_not_mask_unpacked_and_exception_is_not_null() {
    let unpacked = [Child::new("classesMore.dex", Yes).unwrap()];
    let base = Observations {
        root_children: Listing::Null,
        unpacked_is_directory: Yes,
        unpacked_children: Listing::Entries(&unpacked),
        ..Default::default()
    };
    assert_eq!(
        detect_project_type(&base),
        Ok(Detection {
            kind: Reverse,
            basis: Basis::Structure(UnpackedFile(0))
        })
    );
    assert_eq!(
        detect_project_type(&Observations {
            root_children: Listing::Threw,
            ..base
        }),
        Err(RootListing)
    );
    assert_eq!(
        detect_project_type(&Observations {
            unpacked_children: Listing::Null,
            ..base
        }),
        Ok(Detection {
            kind: General,
            basis: Basis::Fallback
        })
    );
    assert_eq!(
        detect_project_type(&Observations {
            unpacked_is_directory: No,
            unpacked_children: Listing::Threw,
            ..base
        }),
        Ok(Detection {
            kind: General,
            basis: Basis::Fallback
        })
    );
}

#[test]
fn only_direct_names_are_representable_and_extension_uses_last_dot() {
    for name in [
        "",
        ".",
        "..",
        "dir/app.apk",
        "/app.apk",
        "bad\0.apk",
        "unpacked/classes.dex",
    ] {
        assert!(Child::new(name, Yes).is_none(), "{name:?}");
    }
    let children = [
        "dir\\app.apk.bak",
        "app.apk.",
        "app.apk ",
        "x.ＡＰＫ",
        "apk",
        ".ApK",
        "other.apk",
    ]
    .map(|name| Child::new(name, Yes).unwrap());
    let detected = detect_project_type(&Observations {
        root_children: Listing::Entries(&children),
        ..Default::default()
    });
    assert_eq!(
        detected,
        Ok(Detection {
            kind: Reverse,
            basis: Basis::Structure(RootFile(5))
        })
    );
}

#[test]
fn every_representable_bmp_substitution_matches_the_jvm_apk_case_table() {
    let mut count = 0;
    for (index, allowed) in ["aA", "pP", "kKK"].into_iter().enumerate() {
        for unit in 0..=u16::MAX {
            let Some(c) = char::from_u32(u32::from(unit)) else {
                continue;
            };
            let mut name = "f.apk".to_owned();
            name.replace_range(2 + index..3 + index, &c.to_string());
            let Some(child) = Child::new(&name, Yes) else {
                assert!(matches!(c, '/' | '\0'));
                continue;
            };
            let result = detect_project_type(&Observations {
                root_children: Listing::Entries(&[child]),
                ..Default::default()
            })
            .unwrap();
            assert_eq!(result.kind == Reverse, allowed.contains(c), "{name:?}");
            count += 1;
        }
    }
    assert_eq!(count, 190_458);
}

#[test]
fn structural_check_order_is_not_file_suffix_precedence() {
    let apk = [
        Child::new("first.apk", No).unwrap(),
        Child::new("later.apk", Yes).unwrap(),
    ];
    let dex = [Child::new("classes.dex", Yes).unwrap()];
    let mut input = Observations {
        metadata: None,
        pubspec_yaml_exists: Yes,
        settings_gradle_kts_exists: Yes,
        app_build_gradle_kts_exists: Yes,
        build_gradle_exists: Yes,
        apk_info_properties_is_file: Yes,
        root_children: Listing::Entries(&apk),
        unpacked_is_directory: Yes,
        unpacked_children: Listing::Entries(&dex),
    };
    for (expected, query) in [
        (Flutter, PubspecYaml),
        (Android, SettingsGradleKts),
        (Android, AppBuildGradleKts),
        (Android, BuildGradle),
        (Reverse, ApkInfoProperties),
        (Reverse, RootFile(1)),
        (Reverse, UnpackedFile(0)),
    ] {
        assert_eq!(
            detect_project_type(&input),
            Ok(Detection {
                kind: expected,
                basis: Basis::Structure(query)
            })
        );
        match query {
            PubspecYaml => input.pubspec_yaml_exists = No,
            SettingsGradleKts => input.settings_gradle_kts_exists = No,
            AppBuildGradleKts => input.app_build_gradle_kts_exists = No,
            BuildGradle => input.build_gradle_exists = No,
            ApkInfoProperties => input.apk_info_properties_is_file = No,
            RootFile(_) => input.root_children = Listing::Null,
            UnpackedFile(_) => input.unpacked_children = Listing::Null,
            _ => unreachable!(),
        }
    }
    assert_eq!(
        detect_project_type(&input),
        Ok(Detection {
            kind: General,
            basis: Basis::Fallback
        })
    );
}
