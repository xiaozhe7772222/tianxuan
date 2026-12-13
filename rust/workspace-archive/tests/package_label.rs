use tianxuan_workspace_archive::{
    detection::{detect_project_type, Check, Observations},
    package_label::{
        extract_package_name, Candidate, Inputs, Source, Status, TextProbe, MAX_PROBE_UNITS,
    },
    MetadataProbe, ProjectType,
};
use Check::{No, Threw, Yes};
use ProjectType::{Android, Flutter, General, Reverse};
use Source::{ApkInfoProperties, AppBuildGradle, AppBuildGradleKts, PubspecYaml};

fn hex(raw: &str) -> Vec<u16> {
    if raw == "-" {
        return vec![];
    }
    assert_eq!(raw.len() % 4, 0);
    (0..raw.len())
        .step_by(4)
        .map(|pos| u16::from_str_radix(&raw[pos..pos + 4], 16).unwrap())
        .collect()
}

fn probe(raw: &str) -> Option<TextProbe> {
    let simple = match raw {
        "-" | "!" | "?" => return None,
        "." => "other",
        "k" => "namespace='K'",
        "g" => "applicationId='G'",
        "y" => "name: Y",
        "i" => "packageName=I",
        _ => {
            let parts: Vec<_> = raw.strip_prefix('@').unwrap().split(':').collect();
            assert_eq!(parts.len(), 3);
            let pad = parts[0].parse::<usize>().unwrap();
            assert!(pad <= MAX_PROBE_UNITS + 1);
            let mut units = vec![u16::from(b'x'); pad];
            units.extend(hex(parts[2]));
            let length = if parts[1] == "_" {
                char::decode_utf16(units.iter().copied())
                    .map(|ch| ch.map_or(1, char::len_utf8) as i64)
                    .sum()
            } else {
                parts[1].parse::<i64>().unwrap()
            };
            return Some(TextProbe::from_utf16(&units, length));
        }
    };
    Some(TextProbe::from_text(simple))
}

fn candidate<'a>(token: &str, probe: Option<&'a TextProbe>) -> Candidate<'a> {
    Candidate {
        exists: match token {
            "-" => No,
            "!" => Threw,
            _ => Yes,
        },
        probe,
    }
}

fn trace(kind: ProjectType, status: Status) -> &'static str {
    match status {
        Status::General => "-",
        Status::Missing if kind == Android => "KG",
        Status::Missing => "Y",
        Status::ExistsThrew(AppBuildGradleKts) => "K",
        Status::ExistsThrew(AppBuildGradle) => "KG",
        Status::ExistsThrew(PubspecYaml) => "Y",
        Status::ExistsThrew(ApkInfoProperties) => panic!("direct probe has no exists call"),
        Status::Matched { source, .. } | Status::NoProbe(source) | Status::NoMatch(source) => {
            match source {
                AppBuildGradleKts => "Kk",
                AppBuildGradle => "KGg",
                PubspecYaml => "Yy",
                ApkInfoProperties => "i",
            }
        }
    }
}

#[test]
fn kotlin_first_match_and_file_selection_match_all_synthetic_rows() {
    let mut counts = [0; 4];
    let mut nonempty = [0; 4];
    let mut events = 0;
    for row in include_str!("../evidence/package-label.tsv")
        .lines()
        .skip(1)
    {
        let c: Vec<_> = row.split('\t').collect();
        assert_eq!(c.len(), 7);
        let (idx, kind) = ProjectType::ALL
            .into_iter()
            .enumerate()
            .find(|(_, kind)| kind.as_str() == c[0])
            .unwrap();
        let k = probe(c[1]);
        let g = probe(c[2]);
        let y = probe(c[3]);
        let i = probe(c[4]);
        let result = extract_package_name(
            kind,
            &Inputs {
                app_build_gradle_kts: candidate(c[1], k.as_ref()),
                app_build_gradle: candidate(c[2], g.as_ref()),
                pubspec_yaml: candidate(c[3], y.as_ref()),
                apk_info_properties: i.as_ref(),
            },
        );
        assert_eq!(trace(kind, result.status()), c[5], "{row}");
        assert_eq!(result.as_utf16(), hex(c[6]), "{row}");
        counts[idx] += 1;
        nonempty[idx] += usize::from(!result.as_utf16().is_empty());
        if c[5] != "-" {
            events += c[5].len();
        }
    }
    assert_eq!(counts, [486, 435, 488, 375]);
    assert_eq!(nonempty, [169, 123, 219, 0]);
    assert_eq!(events, 2194);
}

fn supplied(probe: &TextProbe) -> Candidate<'_> {
    Candidate {
        exists: Yes,
        probe: Some(probe),
    }
}

fn capture(kind: ProjectType, probe: &TextProbe) -> (&[u16], Status) {
    let result = extract_package_name(
        kind,
        &Inputs {
            app_build_gradle_kts: supplied(probe),
            app_build_gradle: Candidate::default(),
            pubspec_yaml: supplied(probe),
            apk_info_properties: Some(probe),
        },
    );
    (result.as_utf16(), result.status())
}

#[test]
fn kts_presence_not_success_controls_groovy_fallback() {
    let groovy = TextProbe::from_text("applicationId = 'groovy'");
    let blank = TextProbe::from_text("namespace 'no equals'");
    for (check, probe, expected) in [
        (Yes, Some(&blank), Status::NoMatch(AppBuildGradleKts)),
        (Yes, None, Status::NoProbe(AppBuildGradleKts)),
        (Threw, Some(&groovy), Status::ExistsThrew(AppBuildGradleKts)),
        (
            No,
            Some(&blank),
            Status::Matched {
                source: AppBuildGradle,
                key_offset: 0,
            },
        ),
    ] {
        let input = Inputs {
            app_build_gradle_kts: Candidate {
                exists: check,
                probe,
            },
            app_build_gradle: supplied(&groovy),
            ..Default::default()
        };
        let result = extract_package_name(Android, &input);
        assert_eq!(result.status(), expected);
        if check == No {
            assert_eq!(result.as_utf16(), hex("00670072006f006f00760079"));
        } else {
            assert!(result.as_utf16().is_empty());
        }
    }
}

#[test]
fn label_is_not_an_identifier_parser_and_offsets_are_utf16_units() {
    for (kind, text, value, source, key_offset) in [
        (
            Android,
            "🚀// applicationId = 'literal\" namespace='other'",
            "literal",
            AppBuildGradleKts,
            5,
        ),
        (
            Android,
            "namespace='  x\0y\n '",
            "  x\0y\n ",
            AppBuildGradleKts,
            0,
        ),
        (
            Android,
            "namespace=''applicationId=\"abc\"",
            "abc",
            AppBuildGradleKts,
            12,
        ),
        (
            Flutter,
            "username: 9_ab-CD\nname: x",
            "9_ab",
            PubspecYaml,
            4,
        ),
        (Flutter, "name:\nversion: 1", "version", PubspecYaml, 0),
        (
            Reverse,
            "# packageName = \"not validated\" # text",
            "\"not validated\" # text",
            ApkInfoProperties,
            2,
        ),
        (
            Reverse,
            "packageName=\npackageName=second",
            "packageName=second",
            ApkInfoProperties,
            0,
        ),
    ] {
        let probe = TextProbe::from_text(text);
        let (units, status) = capture(kind, &probe);
        assert_eq!(units, value.encode_utf16().collect::<Vec<_>>(), "{text:?}");
        assert_eq!(status, Status::Matched { source, key_offset }, "{text:?}");
    }
}

#[test]
fn greedy_whitespace_can_backtrack_to_a_matched_but_empty_label() {
    for separator in ['\u{85}', '\u{2028}', '\u{2029}'] {
        let prefix = format!("packageName={separator}");
        let second = TextProbe::from_text(&format!("{prefix}packageName=second"));
        let (label, status) = capture(Reverse, &second);
        assert_eq!(label, "second".encode_utf16().collect::<Vec<_>>());
        assert_eq!(
            status,
            Status::Matched {
                source: ApkInfoProperties,
                key_offset: prefix.encode_utf16().count()
            }
        );
        let first =
            TextProbe::from_text(&format!("packageName= \r\n{separator}packageName=second"));
        let (label, status) = capture(Reverse, &first);
        assert!(label.is_empty());
        assert_eq!(
            status,
            Status::Matched {
                source: ApkInfoProperties,
                key_offset: 0
            }
        );
    }
    let miss = TextProbe::from_text("packageName=\r\n");
    assert_eq!(
        capture(Reverse, &miss).1,
        Status::NoMatch(ApkInfoProperties)
    );
}

#[test]
fn bounded_reader_does_not_invent_closing_quotes_or_repair_split_surrogates() {
    let android = TextProbe::from_text(&format!(
        "{}namespace=\"x\"",
        "x".repeat(MAX_PROBE_UNITS - 12)
    ));
    assert_eq!(
        capture(Android, &android).1,
        Status::NoMatch(AppBuildGradleKts)
    );
    let reverse = TextProbe::from_text(&format!(
        "{}packageName=🚀",
        "x".repeat(MAX_PROBE_UNITS - 13)
    ));
    let (units, status) = capture(Reverse, &reverse);
    assert_eq!(units, [0xd83d]);
    assert_eq!(
        status,
        Status::Matched {
            source: ApkInfoProperties,
            key_offset: MAX_PROBE_UNITS - 13
        }
    );
    let raw = "name: xyz".encode_utf16().collect::<Vec<_>>();
    for (size, value) in [
        (i64::MIN, ""),
        (0, ""),
        (6, ""),
        (7, "x"),
        (8, "xy"),
        (9, "xyz"),
        (i64::MAX, "xyz"),
    ] {
        let probe = TextProbe::from_utf16(&raw, size);
        assert_eq!(
            capture(Flutter, &probe).0,
            value.encode_utf16().collect::<Vec<_>>()
        );
    }
}

#[test]
fn detected_type_controls_the_text_branch_not_the_other_way_around() {
    let yaml = TextProbe::from_text("name: visible");
    let marker = MetadataProbe::from_text("type=GENERAL\nsource=LOCAL_ARCHIVE\n");
    let inputs = Inputs {
        pubspec_yaml: supplied(&yaml),
        ..Default::default()
    };
    for metadata in [None, Some(&marker)] {
        let project = detect_project_type(&Observations {
            metadata,
            pubspec_yaml_exists: Yes,
            ..Default::default()
        })
        .unwrap();
        let label = extract_package_name(project.kind, &inputs);
        if metadata.is_some() {
            assert_eq!(project.kind, General);
            assert_eq!(label.status(), Status::General);
            assert!(label.as_utf16().is_empty());
        } else {
            assert_eq!(project.kind, Flutter);
            assert_eq!(
                label.as_utf16(),
                "visible".encode_utf16().collect::<Vec<_>>()
            );
        }
    }
}

fn replace(kind: ProjectType, pattern: &str, unit: u16) -> Vec<u16> {
    let raw = pattern
        .encode_utf16()
        .map(|ch| if ch == u16::from(b'~') { unit } else { ch })
        .collect::<Vec<_>>();
    let probe = TextProbe::from_utf16(&raw, i64::MAX);
    capture(kind, &probe).0.to_vec()
}

#[test]
fn all_jvm_char_classes_match_the_four_reference_tables() {
    for u in 0..=u16::MAX {
        let space = matches!(u, 9..=13 | 32);
        let word = matches!(u,48..=57|65..=90|95|97..=122);
        let no_dot = matches!(u, 10 | 13 | 133 | 8232 | 8233);
        let trim = matches!(u,9..=13|28..=32|160|5760|8192..=8202|8232|8233|8239|8287|12288);
        assert_eq!(
            !replace(Android, "namespace~='x'", u).is_empty(),
            space,
            "space {u}"
        );
        assert_eq!(!replace(Flutter, "name:~!", u).is_empty(), word, "word {u}");
        assert_eq!(
            replace(Reverse, "packageName=X~Y", u).len(),
            if no_dot { 1 } else { 3 },
            "dot {u}"
        );
        assert_eq!(
            replace(Reverse, "packageName=~", u).is_empty(),
            trim || no_dot,
            "trim {u}"
        );
    }
}
