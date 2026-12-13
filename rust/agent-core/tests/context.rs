use sha2::{Digest, Sha256};
use std::collections::HashSet;
use tianxuan_agent_core::context::{
    normalize_model, ModelWindow, Resolution, Source, DEFAULT_FALLBACK_TOKENS, MAX_CONTEXT_BUDGET,
};

const DATA: &str = include_str!("fixtures/model-window.tsv");

fn rows(prefix: &str) -> Vec<Vec<&'static str>> {
    DATA.lines()
        .filter_map(|r| r.strip_prefix(prefix))
        .map(|r| r.split('\t').collect())
        .collect()
}
fn arg(value: &str) -> Option<String> {
    serde_json::from_str(value).unwrap()
}
fn number(value: &str) -> Option<i32> {
    serde_json::from_str(value).unwrap()
}
fn model(id: &str) -> ModelWindow<'_> {
    ModelWindow {
        model_id: Some(id),
        provider_id: None,
    }
}

#[test]
fn normalized_identifiers_and_first_match_indices_cover_all_thirty_four_families() {
    let models = rows("model\t");
    assert_eq!(models.len(), 154);
    let mut rules = HashSet::new();
    for row in models {
        let input = arg(row[0]);
        let id = ModelWindow {
            model_id: input.as_deref(),
            provider_id: None,
        };
        assert_eq!(normalize_model(id.model_id), arg(row[1]));
        let found = id.resolve();
        assert_eq!(found.map(|r| r.tokens), number(row[3]));
        let index = match found.map(|r| r.source) {
            Some(Source::Model { index, .. }) => {
                rules.insert(index);
                Some(index as i32)
            }
            None => None,
            _ => panic!("unexpected source"),
        };
        assert_eq!(index, number(row[2]));
        assert_eq!(
            id.resolve_or_default(DEFAULT_FALLBACK_TOKENS).tokens,
            number(row[4]).unwrap()
        );
    }
    assert_eq!(rules.len(), 34);
}

#[test]
fn all_provider_aliases_and_overlapping_names_keep_original_group_precedence() {
    let providers = rows("provider\t");
    assert_eq!(providers.len(), 59);
    let mut groups = HashSet::new();
    for row in providers {
        let input = arg(row[0]);
        let id = ModelWindow {
            model_id: None,
            provider_id: input.as_deref(),
        };
        let found = id.resolve();
        assert_eq!(found.map(|r| r.tokens), number(row[2]));
        let index = match found.map(|r| r.source) {
            Some(Source::Provider { index }) => {
                groups.insert(index);
                Some(index as i32)
            }
            None => None,
            _ => panic!("unexpected source"),
        };
        assert_eq!(index, number(row[1]));
    }
    assert_eq!(groups.len(), 13);
}

#[test]
fn jvm_matrix_matches_all_models_providers_and_signed_budget_profiles() {
    let models: Vec<_> = rows("model\t").into_iter().map(|r| arg(r[0])).collect();
    let providers: Vec<_> = rows("provider\t").into_iter().map(|r| arg(r[0])).collect();
    let mut profiles = HashSet::new();
    let mut covered = 0;
    for row in rows("matrix\t") {
        let declared = number(row[0]);
        let global = number(row[1]).unwrap();
        assert!(profiles.insert((declared, global)));
        let mut count = 0;
        let mut digest = Sha256::new();
        for m in &models {
            for p in &providers {
                let id = ModelWindow {
                    model_id: m.as_deref(),
                    provider_id: p.as_deref(),
                };
                let a = id.resolve_or_default(global).tokens;
                let b = id
                    .resolve_context_window(declared)
                    .map_or_else(|| "null".to_owned(), |r| r.tokens.to_string());
                let c = id.resolve_budget(declared, global).tokens;
                let d = id.clamped_budget(declared, global).tokens;
                digest.update(format!("{a}\t{b}\t{c}\t{d}\n"));
                count += 1;
            }
        }
        assert_eq!(count, row[2].parse::<usize>().unwrap());
        assert_eq!(format!("{:x}", digest.finalize()), row[3]);
        covered += count;
    }
    assert_eq!((profiles.len(), covered), (9, 81774));
}

#[test]
fn profile_priority_does_not_turn_zero_into_a_provider_lookup_or_clamp_every_layer() {
    let id = ModelWindow {
        model_id: Some("unknown"),
        provider_id: Some("anthropic"),
    };
    assert_eq!(
        id.resolve_context_window(Some(0)),
        Some(Resolution {
            tokens: 0,
            source: Source::Profile
        })
    );
    assert_eq!(id.resolve_budget(Some(0), 128_000).tokens, 1);
    assert_eq!(id.resolve_budget(None, -1).tokens, 200_000);
    assert_eq!(id.resolve_budget(Some(i32::MAX), 0).tokens, i32::MAX);
    assert_eq!(
        id.clamped_budget(Some(i32::MAX), 0).tokens,
        MAX_CONTEXT_BUDGET
    );
    let unknown = ModelWindow::default();
    assert!(unknown.resolve().is_none());
    assert_eq!(
        unknown.resolve_or_default(-1),
        Resolution {
            tokens: -1,
            source: Source::Fallback
        }
    );
    assert_eq!(unknown.resolve_budget(None, -1).tokens, 1);
}

#[test]
fn comma_slash_colon_whitespace_and_literal_dots_are_order_sensitive() {
    let id = ModelWindow {
        model_id: Some(" \u{1c}A:B/org/GpT-4.1:free,gemini"),
        provider_id: Some("google"),
    };
    assert_eq!(id.resolve().unwrap().tokens, 1_047_576);
    assert_eq!(normalize_model(Some(",gemini")), None);
    assert_eq!(normalize_model(Some("org/ :free")), None);
    assert_eq!(model("gpt-4x1").resolve().unwrap().tokens, 128_000);
    assert_eq!(model("qwen2x5").resolve().unwrap().tokens, 131_072);
    assert_eq!(model("qwen2.5").resolve().unwrap().tokens, 32_768);
}

#[test]
fn wildcard_patterns_stop_at_each_jvm_line_terminator_and_respect_priority() {
    for eol in ['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'] {
        assert_eq!(
            model(&format!("doubao-seed{eol}32k"))
                .resolve()
                .unwrap()
                .tokens,
            262_144
        );
        assert_eq!(
            model(&format!("qwen3{eol}max")).resolve().unwrap().tokens,
            262_144
        );
    }
    assert_eq!(model("doubao-seed-32k").resolve().unwrap().tokens, 32_768);
    assert_eq!(
        model("qwen3-coder-max").resolve().unwrap().source,
        Source::Model {
            index: 17,
            label: "Qwen3 Coder"
        }
    );
    assert_eq!(model("qwen3🌙max").resolve().unwrap().tokens, 1_000_000);
}
