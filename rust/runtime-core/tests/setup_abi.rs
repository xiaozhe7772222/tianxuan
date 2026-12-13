use tianxuan_runtime_core::setup_abi::{SetupAbiText, SetupEntry::*};

#[test]
fn all_four_abi_names_match_independently_of_ascii_case() {
    let mut checked = 0;
    for (abi, name) in [
        ("arm64-v8a", "ARM64"),
        ("armeabi-v7a", "ARM32"),
        ("x86_64", "X86_64"),
        ("x86", "X86"),
    ] {
        let mut forms = vec![String::new()];
        for ch in abi.chars() {
            let mut next = Vec::new();
            for mut prefix in forms {
                if ch.is_ascii_alphabetic() {
                    next.push(format!("{prefix}{}", ch.to_ascii_uppercase()));
                }
                prefix.push(ch);
                next.push(prefix);
            }
            forms = next;
        }
        for form in forms {
            for entry in [Initialize, ManualImport] {
                assert_eq!(
                    SetupAbiText::from_abis(entry, &[&form]).architecture,
                    name,
                    "{form}"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 548);
}

#[test]
fn no_second_choice_no_trimming_no_aliases_and_no_raw_text_in_errors() {
    for first in [
        "",
        "aarch64",
        "arm64",
        "arm64_v8a",
        "arm64-v8a ",
        " arm64-v8a",
        "arm64-v8a\0",
        "arm64-v8a\n已授权",
        "armeabi",
        "armeabİ-v7a",
        "x86-64",
        "X８６",
        "riscv64",
    ] {
        for entry in [Initialize, ManualImport] {
            assert_eq!(
                SetupAbiText::from_abis(entry, &[first, "arm64-v8a"]),
                SetupAbiText::from_abis(entry, &[]),
                "{first:?}"
            );
        }
    }
}

#[test]
fn arm64_first_has_no_architecture_error_in_either_flow() {
    for entry in [Initialize, ManualImport] {
        assert_eq!(
            SetupAbiText::from_abis(entry, &["arm64-v8a", "x86_64"]),
            SetupAbiText {
                architecture: "ARM64",
                runtime_error: None,
                import_error: None
            }
        );
    }
}

#[test]
fn initialization_and_manual_import_populate_different_error_fields() {
    for (abis, name) in [
        (&["armeabi-v7a", "arm64-v8a"][..], "ARM32"),
        (&["x86_64", "arm64-v8a"], "X86_64"),
        (&["x86", "arm64-v8a"], "X86"),
        (&[], "UNKNOWN"),
    ] {
        let init = SetupAbiText::from_abis(Initialize, abis);
        assert_eq!(init.architecture, name);
        assert_eq!(
            init.runtime_error,
            Some(format!(
                "Unsupported CPU architecture: {name}. Phase 1 supports ARM64 only."
            ))
        );
        assert_eq!(init.import_error, None);
        let import = SetupAbiText::from_abis(ManualImport, abis);
        assert_eq!(import.architecture, name);
        assert_eq!(
            import.runtime_error.as_deref(),
            Some("手动导入仅支持 ARM64 RootFS")
        );
        assert_eq!(import.import_error, Some("手动导入仅支持 ARM64 RootFS"));
    }
}
