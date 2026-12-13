use tianxuan_data_contracts::*;

fn fields() -> SharedFields {
    SharedFields {
        name: "档案🚀".into(),
        provider: "Synthetic".into(),
        model: "one,two".into(),
        base_url: "https://unit.invalid/v1".into(),
        requests_per_minute_per_key: 12,
        temperature: Some(0.6),
        max_tokens: Some(8192),
        top_p: Some(0.91),
        reasoning_mode: Some("enabled".into()),
        reasoning_effort: Some("high".into()),
        tool_call_mode: Some("json".into()),
        context_tokens: Some(123456),
        custom_headers: "X-Fixture: demo".into(),
        pure_chat_mode: true,
        vision_enabled: false,
        image_generation_enabled: true,
        response_api_enabled: true,
        prompt_caching_enabled: false,
        prompt_cache_ttl_1h: true,
    }
}
fn row(id: &str, active: bool) -> StoredModel {
    StoredModel {
        id: id.into(),
        fields: fields(),
        secret_ref: format!("slot_{id}"),
        is_active: active,
        created_at: 9_007_199_254_740_993,
        api_key_count: 42,
        compaction_keep_recent_tokens: Some(8000),
        compaction_reserve_tokens: Some(2000),
    }
}
fn profile(id: &str) -> LegacyProfile {
    LegacyProfile {
        id: Some(id.into()),
        fields: fields(),
        ..LegacyProfile::default()
    }
}
fn plan(existing: &[StoredModel], incoming: Vec<LegacyProfile>) -> ImportPlan {
    plan_import(existing, incoming, || "new-id".into(), || 123, |_| 2).unwrap()
}

#[test]
fn default_values_and_key_free_projection_keep_private_headers() {
    let defaults = LegacyProfile::default();
    assert!(defaults.fields.prompt_caching_enabled && defaults.fields.vision_enabled);
    assert!(!defaults.fields.pure_chat_mode && !defaults.fields.response_api_enabled);
    assert!(!defaults.fields.prompt_cache_ttl_1h && !defaults.fields.image_generation_enabled);
    assert!(defaults.id.is_none() && defaults.api_keys.is_empty() && defaults.api_key.is_none());
    let db = row("main", true);
    let out = LegacyProfile::project(&db, ExportKeys::default(), |_| panic!("no lookup"));
    assert!(out.fields == db.fields);
    assert_eq!(out.id.as_deref(), Some("main"));
    assert_eq!(out.fields.custom_headers, "X-Fixture: demo");
    assert!(out.api_keys.is_empty() && out.api_key.is_none());
}

#[test]
fn include_only_reads_nonblank_slot_and_preserves_dao_order() {
    let mut quiet = row("quiet", false);
    quiet.secret_ref = "\u{1c}\t".into();
    let rows = [row("first", true), quiet];
    let mut calls = 0;
    let bundle = LegacyBundle::project(&rows, 1234, ExportKeys::Include, |slot| {
        calls += 1;
        assert_eq!(slot, "slot_first");
        vec![KeyHandle(2), KeyHandle(1)]
    });
    assert_eq!(calls, 1);
    assert_eq!(bundle.schema_version, 1);
    assert_eq!(bundle.exported_at, 1234);
    assert_eq!(bundle.source, "TianXuan");
    assert_eq!(bundle.profiles[0].id.as_deref(), Some("first"));
    assert!(bundle.profiles[0].api_key == Some(KeyHandle(2)));
    assert!(bundle.profiles[0].api_keys == [KeyHandle(2), KeyHandle(1)]);
    assert!(bundle.profiles[1].api_keys.is_empty());
}

#[test]
fn profile_format_is_not_a_full_database_backup() {
    let original = row("same", true);
    let dto = LegacyProfile::project(&original, ExportKeys::Omit, |_| unreachable!());
    let p = plan(&[], vec![dto.clone()]);
    let restored = &p.writes[0].row;
    assert!(restored.fields == original.fields);
    assert!(restored.secret_ref != original.secret_ref);
    assert_eq!(restored.api_key_count, 0);
    assert_eq!(restored.created_at, 123);
    assert_eq!(restored.compaction_keep_recent_tokens, None);
    assert_eq!(restored.compaction_reserve_tokens, None);
    assert_eq!(p.activate_last_step.as_deref(), Some("same"));
    let same = plan(&[original], vec![dto]);
    let edit = &same.writes[0];
    assert!(edit.loses_compaction_override && !edit.retains_keys_across_destination_change);
    assert!(edit.clear_active_before && edit.row.is_active && edit.replace_keys.is_none());
    assert_eq!(edit.row.secret_ref, "slot_same");
    assert_eq!(edit.row.api_key_count, 2);
    assert_eq!(edit.row.created_at, 9_007_199_254_740_993);
    assert!(same.activate_last_step.is_none());
}

#[test]
fn endpoint_changes_are_visible_even_if_the_key_pool_is_not_replaced() {
    let mut dto = profile("same");
    dto.fields.base_url = " https://other.invalid/v1 ".into();
    let p = plan(&[row("same", true)], vec![dto]);
    assert!(p.writes[0].retains_keys_across_destination_change);
    assert_eq!(p.writes[0].row.fields.base_url, "https://other.invalid/v1");
}

#[test]
fn lines_follow_kotlin_trim_cr_lf_order_and_scalar_after_array() {
    let dto = profile("target").with_key_lines(
        ["  red \r\nblue\rred", "\u{1f}green\u{a0}"],
        Some("blue\n \t\rwhite\nred"),
        |label| {
            KeyHandle(match label {
                "red" => 1,
                "blue" => 2,
                "green" => 3,
                "white" => 4,
                _ => panic!("unexpected label"),
            })
        },
    );
    assert!(dto.api_keys == [KeyHandle(1), KeyHandle(2), KeyHandle(3), KeyHandle(4)]);
    let nel = normalize_key_lines(["\u{85}"], |_| KeyHandle(5));
    assert_eq!(nel.len(), 1);
}

#[test]
fn repeat_ids_preserve_write_order_and_prior_replacement_pool() {
    let mut a = profile("a-a");
    a.api_keys = vec![KeyHandle(3), KeyHandle(1), KeyHandle(3)];
    a.api_key = Some(KeyHandle(2));
    let b = profile("a-a");
    let p = plan_import(
        &[],
        vec![a, b],
        || unreachable!(),
        || 44,
        |_| panic!("stale pool read"),
    )
    .unwrap();
    assert_eq!(p.writes.len(), 2);
    assert!(
        p.writes[0].replace_keys.as_deref()
            == Some([KeyHandle(3), KeyHandle(1), KeyHandle(2)].as_slice())
    );
    assert!(p.writes[1].replace_keys.is_none());
    assert_eq!(p.writes[1].row.api_key_count, 3);
    assert_eq!(p.writes[1].row.created_at, 44);
    assert_eq!(p.writes[1].row.secret_ref, "model_aa");
}

#[test]
fn first_imported_id_activated_at_end_even_if_existing_row_was_inactive() {
    let p = plan(
        &[row("prior", false)],
        vec![profile("prior"), profile("next")],
    );
    assert!(!p.writes[0].row.is_active);
    assert!(p.writes[1].row.is_active);
    assert_eq!(p.activate_last_step.as_deref(), Some("prior"));
    let other = plan(&[row("unrelated", true)], vec![profile("next")]);
    assert!(!other.writes[0].row.is_active && !other.writes[0].clear_active_before);
    assert!(other.activate_last_step.is_none());
}

#[test]
fn empty_bad_or_mixed_profiles_have_distinct_results() {
    let input_error = |profiles| {
        plan_import(
            &[],
            profiles,
            || unreachable!(),
            || unreachable!(),
            |_| unreachable!(),
        )
        .err()
    };
    assert_eq!(input_error(vec![]), Some(PlanError::EmptyInput));
    assert_eq!(
        input_error(vec![LegacyProfile::default()]),
        Some(PlanError::NoValidProfile)
    );
    let p = plan(&[], vec![LegacyProfile::default(), profile("   ")]);
    assert_eq!(p.writes.len(), 1);
    assert_eq!(p.writes[0].row.id, "new-id");
    assert_eq!(p.writes[0].row.secret_ref, "model_newid");
    assert_eq!(p.activate_last_step.as_deref(), Some("new-id"));
}

#[test]
fn normalization_preserves_original_nonblank_id_and_optional_mode_text() {
    let mut a = profile(" id ");
    a.fields.name = " \t ".into();
    a.fields.provider = "\r".into();
    a.fields.model = "  ,second   ".into();
    a.fields.requests_per_minute_per_key = -3;
    a.fields.reasoning_mode = Some("  enabled  ".into());
    a.fields.reasoning_effort = Some("  ".into());
    a.fields.tool_call_mode = Some("\r\n".into());
    a.fields.custom_headers = "\n  X-Example: fixture \t\n".into();
    let mut b = profile("two");
    b.fields.name.clear();
    b.fields.model = " alpha , beta ".into();
    let mut c = profile("three");
    c.fields.name = "  label  ".into();
    c.fields.model.clear();
    let p = plan(&[], vec![a, b, c]);
    let f = &p.writes[0].row.fields;
    assert_eq!(p.writes[0].row.id, " id ");
    assert_eq!(f.provider, "Custom");
    assert_eq!(f.name, "Custom");
    assert_eq!(f.model, ",second");
    assert_eq!(f.requests_per_minute_per_key, 0);
    assert_eq!(f.reasoning_mode.as_deref(), Some("  enabled  "));
    assert!(f.reasoning_effort.is_none() && f.tool_call_mode.is_none());
    assert_eq!(f.custom_headers, "X-Example: fixture");
    assert_eq!(p.writes[1].row.fields.name, "alpha");
    assert_eq!(p.writes[2].row.fields.model, "label");
}

#[test]
fn bundle_only_wins_when_it_contains_profiles() {
    let b = LegacyBundle {
        schema_version: 99,
        profiles: vec![profile("in-bundle")],
        ..Default::default()
    };
    let selected =
        LegacyBundle::object_profiles::<()>(Some(b), || panic!("must not decode fallback"))
            .unwrap();
    assert_eq!(selected[0].id.as_deref(), Some("in-bundle"));
    for decoded in [None, Some(LegacyBundle::default())] {
        let result =
            LegacyBundle::object_profiles::<()>(decoded, || Ok(profile("single"))).unwrap();
        assert_eq!(result[0].id.as_deref(), Some("single"));
    }
    assert!(LegacyBundle::object_profiles(None, || Err(7)).is_err());
}

#[test]
fn invalid_host_inputs_fail_without_simulating_a_write() {
    assert_eq!(
        plan_import(&[], vec![profile("")], String::new, || 0, |_| 0).err(),
        Some(PlanError::MissingGeneratedId)
    );
    assert_eq!(
        plan_import(
            &[row("main", true)],
            vec![profile("main")],
            String::new,
            || 0,
            |_| usize::MAX
        )
        .err(),
        Some(PlanError::KeyCountOverflow)
    );
}

#[test]
fn colliding_and_invalid_slots_are_flagged_without_performing_a_write() {
    let mut invalid = profile("bad id");
    invalid.api_key = Some(KeyHandle(1));
    let p = plan(&[], vec![profile("ab-c"), profile("abc"), invalid]);
    assert!(!p.writes[0].shared_secret_slot);
    assert!(p.writes[1].shared_secret_slot);
    assert!(!p.writes[1].invalid_secret_slot_for_write);
    assert!(p.writes[2].invalid_secret_slot_for_write);
}

#[test]
fn replacing_an_active_row_clears_other_inconsistent_active_flags() {
    let p = plan(
        &[row("first", true), row("second", true)],
        vec![profile("first"), profile("second")],
    );
    assert!(p.writes[0].row.is_active);
    assert!(!p.writes[1].row.is_active);
    assert!(!p.writes[1].clear_active_before);
}
