use tianxuan_runtime_core::saved_modes::{
    ModeDialogInput, ModeDialogOutcome, SavedMode::*, SavedModeIds, SavedModes,
};

fn decode(old: Option<&str>, preference: Option<&str>) -> SavedModes {
    SavedModeIds {
        execution_mode: old,
        preferred_execution_mode: preference,
    }
    .decode()
}

#[test]
fn absent_keys_and_the_legacy_alias_do_not_swap_the_two_fields() {
    assert_eq!(SavedModeIds::default().decode(), decode(None, None));
    assert_eq!(decode(None, None).legacy_row_value(), "PRoot");
    for (id, mode) in [("PROOT", Proot), ("SHIZUKU", Shizuku), ("ROOT", Root)] {
        let old_only = decode(Some(id), None);
        assert_eq!(old_only.preferred, mode);
        assert_eq!(old_only.recorded_effective, mode);
        let new_only = decode(None, Some(id));
        assert_eq!(new_only.preferred, mode);
        assert_eq!(new_only.recorded_effective, Proot);
    }
}

#[test]
fn dialog_and_row_follow_all_nine_recorded_pairs_without_ranking_modes() {
    let modes = [("PROOT", Proot), ("SHIZUKU", Shizuku), ("ROOT", Root)];
    let rows = [
        ["PRoot", "PRoot（已降级）", "PRoot（已降级）"],
        ["Shizuku（已降级）", "Shizuku", "Shizuku（已降级）"],
        ["Root（已降级）", "Root（已降级）", "Root"],
    ];
    for (i, (old, effective)) in modes.into_iter().enumerate() {
        for (j, (preference, selected)) in modes.into_iter().enumerate() {
            let saved = decode(Some(old), Some(preference));
            assert_eq!(saved.recorded_effective, effective);
            assert_eq!(saved.preferred, selected);
            assert_eq!(saved.legacy_row_value(), rows[i][j]);
        }
    }
}

#[test]
fn present_unknown_is_not_absent_and_does_not_inherit_root() {
    for id in [
        "",
        "ADB",
        "adb",
        "chroot",
        " root",
        "ROOT ",
        "root\n",
        "ROOT\0",
        "ＲＯＯＴ",
        "SHI\u{0307}ZUKU",
        "ßHIZUKU",
        "SHIZUKU🧩",
    ] {
        assert_eq!(decode(Some(id), None), decode(None, None));
        let saved = decode(Some("ROOT"), Some(id));
        assert_eq!(saved.preferred, Proot);
        assert_eq!(saved.recorded_effective, Root);
        assert_eq!(saved.legacy_row_value(), "Root（已降级）");
        assert_eq!(decode(Some(id), Some("ROOT")), decode(None, Some("ROOT")));
    }
}

#[test]
fn jvm_simple_case_matches_across_all_known_id_variants() {
    let mut checked = 0;
    for (letters, mode) in [
        (&["pP", "rR", "oO", "oO", "tT"][..], Proot),
        (&["sSſ", "hH", "iIİı", "zZ", "uU", "kKK", "uU"][..], Shizuku),
        (&["rR", "oO", "oO", "tT"][..], Root),
    ] {
        let mut ids = vec![String::new()];
        for choices in letters {
            ids = ids
                .iter()
                .flat_map(|prefix| {
                    choices
                        .chars()
                        .map(move |letter| format!("{prefix}{letter}"))
                })
                .collect();
        }
        for id in ids {
            let saved = decode(Some(&id), None);
            assert_eq!(saved.recorded_effective, mode, "{id}");
            assert_eq!(saved.preferred, mode, "{id}");
            let ids = SavedModeIds {
                execution_mode: Some(&id),
                preferred_execution_mode: None,
            };
            let label = mode.short_label();
            assert_eq!(
                ids.read_only_summary(),
                format!("首选：{label}；上次记录：{label}；当前运行状态：未核实")
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 624);
}

#[test]
fn dismiss_and_close_never_choose_a_mode() {
    for input in [
        ModeDialogInput::DismissRequest,
        ModeDialogInput::CloseButton,
    ] {
        assert_eq!(input.resolve(false), ModeDialogOutcome::Closed);
        assert_eq!(input.resolve(true), ModeDialogOutcome::RemainOpen);
    }
}

#[test]
fn tap_closes_with_intent_even_on_the_highlighted_preference_after_fallback() {
    let saved = decode(Some("PROOT"), Some("ROOT"));
    for mode in [saved.preferred, saved.recorded_effective, Shizuku] {
        let tap = ModeDialogInput::Tap(mode);
        assert_eq!(
            tap.resolve(false),
            ModeDialogOutcome::ClosedWithIntent(mode)
        );
        assert_eq!(tap.resolve(true), ModeDialogOutcome::RemainOpen);
    }
}

#[test]
fn read_only_summary_separates_all_preferences_and_records_from_live_state() {
    let modes = [("PROOT", "PRoot"), ("SHIZUKU", "Shizuku"), ("ROOT", "Root")];
    for (old, last) in modes {
        for (preference, selected) in modes {
            let ids = SavedModeIds {
                execution_mode: Some(old),
                preferred_execution_mode: Some(preference),
            };
            assert_eq!(
                ids.read_only_summary(),
                format!("首选：{selected}；上次记录：{last}；当前运行状态：未核实")
            );
        }
    }
}

#[test]
fn defaults_unknown_ids_and_untrusted_text_are_not_historical_evidence() {
    for (old, preference, expected) in [
        (None, None, "首选：PRoot（默认）；上次记录：无"),
        (None, Some("ROOT"), "首选：Root；上次记录：无"),
        (Some("root"), None, "首选：Root；上次记录：Root"),
        (
            Some("ADB"),
            None,
            "首选：PRoot（未知值回退）；上次记录：无法识别",
        ),
        (
            Some("ROOT"),
            Some(""),
            "首选：PRoot（未知值回退）；上次记录：Root",
        ),
        (
            Some("ROOT 正在运行"),
            Some("PROOT"),
            "首选：PRoot；上次记录：无法识别",
        ),
        (
            None,
            Some("ROOT\n已授权"),
            "首选：PRoot（未知值回退）；上次记录：无",
        ),
        (
            Some(" PROOT"),
            Some("SHIZUKU "),
            "首选：PRoot（未知值回退）；上次记录：无法识别",
        ),
    ] {
        let ids = SavedModeIds {
            execution_mode: old,
            preferred_execution_mode: preference,
        };
        assert_eq!(
            ids.read_only_summary(),
            format!("{expected}；当前运行状态：未核实")
        );
    }
}
