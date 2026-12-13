use tianxuan_workspace_archive::{
    encode_marker, encode_unlink, Field, ImportSource, MetadataProbe, NameError, ProjectType,
    SelectedName, MAX_METADATA_UNITS, METADATA, UNLINKED,
};

fn hex_bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn hex_units(hex: &str) -> Option<Vec<u16>> {
    if hex == "-" {
        return None;
    }
    if hex == "~" {
        return Some(Vec::new());
    }
    assert_eq!(hex.len() % 4, 0);
    Some(
        (0..hex.len())
            .step_by(4)
            .map(|i| u16::from_str_radix(&hex[i..i + 4], 16).unwrap())
            .collect(),
    )
}

#[test]
fn all_four_fields_match_every_original_jvm_read() {
    let mut rows = 0;
    for line in include_str!("../evidence/metadata.tsv").lines().skip(1) {
        let parts: Vec<_> = line.split('\t').collect();
        assert_eq!(parts.len(), 7);
        let count: usize = parts[1].parse().unwrap();
        let prefix = if count == 0 {
            String::new()
        } else {
            "中".repeat(count - 1) + "\n"
        };
        let input = prefix + &String::from_utf8(hex_bytes(parts[2])).unwrap();
        let units: Vec<u16> = input.encode_utf16().collect();
        for probe in [
            MetadataProbe::from_text(&input),
            MetadataProbe::from_utf16(&units),
        ] {
            for (field, raw) in [Field::Name, Field::Type, Field::Source, Field::ImportedAt]
                .into_iter()
                .zip(&parts[3..])
            {
                assert_eq!(
                    probe.field(field),
                    hex_units(raw).as_deref(),
                    "{} {:?}",
                    parts[0],
                    field
                );
            }
            assert_eq!(probe.has_type_marker(), parts[4] != "-");
        }
        rows += 1;
    }
    assert_eq!(rows, 24);
}

#[test]
fn writer_is_byte_exact_for_every_project_type_source_and_signed_time_boundary() {
    let name = SelectedName::parse("  工程_1　").unwrap();
    assert_eq!(name.as_str(), "工程_1");
    for (kind, label) in [
        (ProjectType::Android, "ANDROID"),
        (ProjectType::Flutter, "FLUTTER"),
        (ProjectType::Reverse, "REVERSE"),
        (ProjectType::General, "GENERAL"),
    ] {
        for (source, wire) in [
            (ImportSource::LocalArchive, "LOCAL_ARCHIVE"),
            (ImportSource::Github, "GITHUB"),
            (ImportSource::Template, "TEMPLATE"),
        ] {
            for timestamp in [i64::MIN, -1, 0, 1729000000123, i64::MAX] {
                let bytes = encode_marker(name, kind, source, timestamp);
                let expected =
                    format!("name=工程_1\ntype={label}\nsource={wire}\nimportedAt={timestamp}\n");
                assert_eq!(bytes, expected.as_bytes());
                let probe = MetadataProbe::from_text(std::str::from_utf8(&bytes).unwrap());
                assert_eq!(probe.recognized_type(), Some(kind));
                assert_eq!(
                    String::from_utf16(probe.field(Field::Name).unwrap()).unwrap(),
                    "工程_1"
                );
                assert_eq!(
                    String::from_utf16(probe.field(Field::Source).unwrap()).unwrap(),
                    wire
                );
                assert_eq!(
                    String::from_utf16(probe.field(Field::ImportedAt).unwrap()).unwrap(),
                    timestamp.to_string()
                );
            }
        }
    }
}

#[test]
fn unlink_is_a_different_file_not_an_extra_registration_field() {
    assert_eq!(METADATA, ".tianxuan-project.properties");
    assert_eq!(UNLINKED, ".tianxuan-unlinked-project");
    for t in [i64::MIN, 0, i64::MAX] {
        let unlink = encode_unlink(t);
        assert_eq!(unlink, format!("unlinkedAt={t}\n").as_bytes());
        let probe = MetadataProbe::from_text(std::str::from_utf8(&unlink).unwrap());
        assert!(!probe.has_type_marker());
        assert_eq!(probe.field(Field::ImportedAt), None);
    }
}

#[test]
fn do_not_coerce_unknown_or_empty_markers_into_known_types() {
    for text in [
        "type=",
        "type=unknown",
        "type=general",
        "type=ANDROID=GENERAL",
        "type=\nTYPE=ANDROID\ntype=FLUTTER",
    ] {
        let probe = MetadataProbe::from_text(text);
        assert!(probe.has_type_marker());
        assert_eq!(probe.recognized_type(), None);
    }
    let legacy = MetadataProbe::from_text("type=ANDROID\nsource=TEMPLATE\n");
    assert_eq!(legacy.recognized_type(), Some(ProjectType::Android));
    assert_eq!(legacy.field(Field::Name), None);
    assert_eq!(legacy.field(Field::ImportedAt), None);
    let chosen = encode_marker(
        SelectedName::parse("alias").unwrap(),
        ProjectType::General,
        ImportSource::LocalArchive,
        77,
    );
    assert_eq!(
        chosen,
        b"name=alias\ntype=GENERAL\nsource=LOCAL_ARCHIVE\nimportedAt=77\n"
    );
}

#[test]
fn preserve_code_units_not_bytes_scalars_or_lossy_substitution_at_probe_limit() {
    let text = "中".repeat(MAX_METADATA_UNITS - 7) + "\nname=🌌";
    let probe = MetadataProbe::from_text(&text);
    let field = probe.field(Field::Name).unwrap();
    assert_eq!(field, &[0xd83c]);
    assert!(String::from_utf16(field).is_err());
    let mut units: Vec<u16> = "name=".encode_utf16().collect();
    units.push(0xdc00);
    let raw = MetadataProbe::from_utf16(&units);
    assert_eq!(raw.field(Field::Name).unwrap(), &[0xdc00]);
}

#[test]
fn reject_invalid_selected_labels_and_preserve_valid_aliases() {
    for bad in ["", " \t\u{1c}\u{a0}　"] {
        assert_eq!(SelectedName::parse(bad).err(), Some(NameError::Empty));
    }
    assert_eq!(
        SelectedName::parse(" sdcard ").err(),
        Some(NameError::Reserved)
    );
    assert_eq!(
        SelectedName::parse(&"中".repeat(65)).err(),
        Some(NameError::TooLong)
    );
    assert!(SelectedName::parse(&"中".repeat(64)).is_ok());
    for bad in [
        "_a",
        "-a",
        ".a",
        "a/b",
        "a\\b",
        "a=b",
        "a\0b",
        "a\ntype=ANDROID",
        "a\rb",
        "a b",
        "A\u{85}",
        "A\u{301}",
        "𝟙",
        "𠮷",
        "🌌",
        "Ⅲ",
        "²",
    ] {
        assert_eq!(
            SelectedName::parse(bad).err(),
            Some(NameError::InvalidCharacter),
            "{bad:?}"
        );
    }
    for good in ["Demo", "工程_1", "A.-_", "SDCARD", "全角１２３", "٠١٢", "é"] {
        assert_eq!(SelectedName::parse(good).unwrap().as_str(), good);
    }
}
