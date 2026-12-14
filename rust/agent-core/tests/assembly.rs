use serde_json::Value;
use std::collections::BTreeSet;
use tianxuan_agent_core::{
    context::{pre_fold::plan_v0460, Source},
    message::{
        projector::ToolCallMode::{self, *},
        AssistantText, HarnessMessage, UserMessage,
    },
    session::assembler::{
        inspect_preferences_v0460 as inspect, prepare_assembly as prepare, InputError, ModelSlice,
        Observation::{self, *},
        Origin, PreferenceReads,
        Setting::{self, *},
    },
};

const DATA: &str = include_str!("fixtures/assembly.tsv");
const KEYS: [Setting; 3] = [CompactionEnabled, FoldingRatioPercent, ContextBudgetTokens];
fn rows(tag: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    DATA.lines()
        .filter(move |s| s.starts_with(tag) && s.as_bytes().get(tag.len()) == Some(&b'\t'))
        .map(|line| line.split('\t').collect())
}
fn mode(value: &str) -> ToolCallMode {
    match value {
        "NATIVE" => Native,
        "JSON_TEXT" => JsonText,
        "DISABLED" => Disabled,
        _ => unreachable!(),
    }
}
fn observe<T>(code: u8, value: T) -> Observation<T> {
    match code {
        b'V' => Value(value),
        b'F' => Failed,
        b'C' => Cancelled,
        b'U' => Unread,
        _ => unreachable!(),
    }
}
fn observations(code: &[u8], (enabled, ratio, budget): (bool, i32, i32)) -> PreferenceReads {
    PreferenceReads {
        compaction_enabled: observe(code[0], enabled),
        folding_ratio_percent: observe(code[1], ratio),
        context_budget_tokens: observe(code[2], budget),
    }
}

fn history() -> Vec<HarnessMessage> {
    rows("history")
        .enumerate()
        .map(|(i, row)| {
            assert_eq!(row[1], i.to_string());
            let v: Value = serde_json::from_str(row[3]).unwrap();
            let id = v[0].as_str().unwrap().to_owned();
            let time = v[1].as_i64().unwrap();
            let text = v[2].as_str().unwrap().to_owned();
            match row[2] {
                "user" => UserMessage::new(id, time, text).into(),
                "assistant" => AssistantText::new(id, time, text).into(),
                _ => unreachable!(),
            }
        })
        .collect()
}

#[test]
fn all_9720_legacy_inspections_and_2880_noncancelled_handoffs_match_jvm() {
    let sample = history();
    let models: Vec<_> = rows("model")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(i.to_string(), r[1]);
            type Model = (
                &'static str,
                &'static str,
                Option<i32>,
                Option<i32>,
                Option<i32>,
                bool,
            );
            let (provider, model, context, keep, reserve, vision): Model =
                serde_json::from_str(r[2]).unwrap();
            ModelSlice {
                context_tokens: context,
                compaction_keep_recent_tokens: keep,
                compaction_reserve_tokens: reserve,
                vision_enabled: vision,
                ..ModelSlice::new(provider, model)
            }
        })
        .collect();
    let prefs: Vec<_> = rows("prefs")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            serde_json::from_str::<(bool, i32, i32)>(r[2]).unwrap()
        })
        .collect();
    let states: Vec<_> = rows("state")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            let code = r[2].as_bytes();
            assert_eq!(code.len(), 3);
            assert!(code.iter().all(|b| b"VFC".contains(b)));
            code
        })
        .collect();
    assert_eq!((models.len(), prefs.len(), sample.len()), (10, 6, 5));
    assert_eq!(states.iter().copied().collect::<BTreeSet<_>>().len(), 27);
    let expected: Vec<_> = rows("expected")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            let f: Vec<_> = r[2].split(',').collect();
            assert_eq!(f.len(), 6);
            (
                f[0].parse::<bool>().unwrap(),
                f[1].parse::<i32>().unwrap(),
                f[2].parse::<i32>().unwrap(),
                mode(f[3]),
                f[4].parse::<i32>().unwrap(),
                f[5].parse::<usize>().unwrap(),
            )
        })
        .collect();
    assert_eq!(expected.len(), 211);
    let mut used = BTreeSet::new();
    let mut keeps = BTreeSet::new();
    let (mut checked, mut stopped) = (0, 0);
    let mut matrix = rows("matrix");
    for (i, &base) in models.iter().enumerate() {
        for (j, &preference) in prefs.iter().enumerate() {
            for pure in [false, true] {
                for requested in [Native, JsonText, Disabled] {
                    let group = matrix.next().unwrap();
                    assert_eq!(
                        (group[1], group[2]),
                        (i.to_string().as_str(), j.to_string().as_str())
                    );
                    assert_eq!(
                        (group[3].parse::<bool>().unwrap(), mode(group[4])),
                        (pure, requested)
                    );
                    let answers: Vec<_> = group[5]
                        .split(',')
                        .map(|v| v.parse::<usize>().unwrap())
                        .collect();
                    assert_eq!(answers.len(), states.len());
                    let model = ModelSlice {
                        tool_call_mode: requested,
                        pure_chat_mode: pure,
                        ..base
                    };
                    for (&state, index) in states.iter().zip(answers) {
                        used.insert(index);
                        let reads = observations(state, preference);
                        let probe = inspect(model, reads).unwrap();
                        let (enabled, ratio, budget, effective, schema, keep) = expected[index];
                        assert_eq!(
                            (
                                probe.compaction_enabled,
                                probe.folding_ratio_percent,
                                probe.budget.tokens,
                                probe.tool_call_mode,
                                probe.tool_schema_reserve_tokens
                            ),
                            (enabled, ratio, budget, effective, schema),
                            "model {i} prefs {j} states {state:?}"
                        );
                        let origins = probe.origins;
                        for (result, code) in [
                            origins.compaction_enabled,
                            origins.folding_ratio_percent,
                            origins.context_budget_tokens,
                        ]
                        .into_iter()
                        .zip(state)
                        {
                            assert_eq!(
                                result,
                                match code {
                                    b'V' => Origin::Observed,
                                    b'F' => Origin::FailureDefault,
                                    b'C' => Origin::LegacyCancellationDefault,
                                    _ => unreachable!(),
                                }
                            );
                        }
                        let result = prepare(model, reads);
                        if let Some(at) = state.iter().position(|&c| c == b'C') {
                            assert_eq!(result.unwrap_err(), InputError::Cancelled(KEYS[at]));
                            stopped += 1;
                            continue;
                        }
                        let prepared = result.unwrap();
                        assert_eq!(prepared.origins, origins);
                        assert_eq!(prepared.budget_source, probe.budget.source);
                        assert_eq!(
                            (
                                prepared.tool_call_mode,
                                prepared.pure_chat_mode,
                                prepared.vision_enabled
                            ),
                            (effective, pure, model.vision_enabled)
                        );
                        let fold = prepared.pre_fold;
                        assert_eq!(
                            (
                                fold.compaction_enabled,
                                fold.folding_ratio_percent,
                                fold.budget_tokens,
                                fold.tool_schema_reserve_tokens
                            ),
                            (enabled, ratio, budget, schema)
                        );
                        assert_eq!(
                            (
                                fold.compaction_keep_recent_tokens,
                                fold.compaction_reserve_tokens
                            ),
                            (
                                model.compaction_keep_recent_tokens,
                                model.compaction_reserve_tokens
                            )
                        );
                        let decision = plan_v0460(&sample, fold, &[], &[], &[]);
                        assert_eq!(decision.keep_from(), keep);
                        assert_eq!(decision.boundary.is_some(), enabled);
                        keeps.insert(keep);
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(matrix.next().is_none());
    assert_eq!(used.len(), expected.len());
    assert_eq!((checked, stopped), (2880, 6840));
    assert_eq!(keeps, BTreeSet::from([0, 2, 4]));
}

#[test]
fn all_64_partial_snapshot_shapes_stop_at_the_first_unavailable_read() {
    let model = ModelSlice::new("unknown", "unlisted");
    for a in b"VFCU" {
        for b in b"VFCU" {
            for c in b"VFCU" {
                let codes = [*a, *b, *c];
                let prefs = observations(&codes, (true, 100, 0));
                let expected = codes.iter().enumerate().find_map(|(i, code)| match code {
                    b'U' => Some(InputError::Unread(KEYS[i])),
                    b'C' => Some(InputError::Cancelled(KEYS[i])),
                    _ => None,
                });
                assert_eq!(prepare(model, prefs).err(), expected);
                let unread = codes
                    .iter()
                    .position(|&v| v == b'U')
                    .map(|i| InputError::Unread(KEYS[i]));
                assert_eq!(inspect(model, prefs).err(), unread);
            }
        }
    }
}

#[test]
fn explicit_window_does_not_skip_budget_cancellation_or_establish_tool_privileges() {
    let model = ModelSlice {
        context_tokens: Some(42),
        ..ModelSlice::new("unknown", "unlisted")
    };
    let prefs = PreferenceReads {
        context_budget_tokens: Cancelled,
        ..PreferenceReads::values(true, 100, 1)
    };
    let audit = inspect(model, prefs).unwrap();
    assert_eq!(
        (audit.budget.tokens, audit.budget.source),
        (42, Source::Profile)
    );
    assert_eq!(
        audit.origins.context_budget_tokens,
        Origin::LegacyCancellationDefault
    );
    assert_eq!(
        prepare(model, prefs),
        Err(InputError::Cancelled(ContextBudgetTokens))
    );
    let interrupted = PreferenceReads {
        compaction_enabled: Cancelled,
        folding_ratio_percent: Unread,
        context_budget_tokens: Unread,
    };
    assert_eq!(
        prepare(model, interrupted),
        Err(InputError::Cancelled(CompactionEnabled))
    );
    assert_eq!(
        inspect(model, interrupted),
        Err(InputError::Unread(FoldingRatioPercent))
    );
}

#[test]
fn failure_defaults_are_distinct_from_identical_observed_values() {
    let model = ModelSlice::new("unknown", "unlisted");
    let prefs = PreferenceReads {
        compaction_enabled: Failed,
        folding_ratio_percent: Failed,
        context_budget_tokens: Failed,
    };
    let defaulted = prepare(model, prefs).unwrap();
    let observed = prepare(model, PreferenceReads::values(true, 100, 128000)).unwrap();
    assert_eq!(defaulted.pre_fold, observed.pre_fold);
    assert_eq!(defaulted.budget_source, Source::Fallback);
    assert_ne!(defaulted.origins, observed.origins);
    assert_eq!(defaulted.tool_call_mode, Native);
    assert!(defaulted.vision_enabled && !defaulted.pure_chat_mode);
    assert_eq!(defaulted.pre_fold.compaction_keep_recent_tokens, None);
    assert_eq!(defaulted.pre_fold.compaction_reserve_tokens, None);
}

#[test]
fn model_precedence_and_borrowed_identifiers_are_not_echoed() {
    let prefs = PreferenceReads::values(false, 250, -8);
    let provider = "SYNTHETIC-provider-ANTHROPIC";
    let model = "SYNTHETIC-id/GPT-4.1:suffix";
    let prepared = prepare(ModelSlice::new(provider, model), prefs).unwrap();
    assert!(matches!(prepared.budget_source, Source::Model { .. }));
    assert_eq!(prepared.pre_fold.budget_tokens, 1047576);
    assert_eq!(prepared.pre_fold.folding_ratio_percent, 250);
    assert!(!format!("{prepared:?}").contains("SYNTHETIC"));
    let fallback = prepare(ModelSlice::new(provider, "unlisted"), prefs).unwrap();
    assert!(matches!(fallback.budget_source, Source::Provider { .. }));
    assert_eq!(fallback.pre_fold.budget_tokens, 200000);
    assert_eq!(
        prepare(ModelSlice::new("unknown", "unlisted"), prefs)
            .unwrap()
            .pre_fold
            .budget_tokens,
        1
    );
}

#[test]
fn pure_chat_forces_disabled_even_for_json_text_but_keeps_vision_independent() {
    let prefs = PreferenceReads::values(true, 100, 15000);
    for input in [Native, JsonText, Disabled] {
        for pure in [false, true] {
            for vision in [false, true] {
                let model = ModelSlice {
                    tool_call_mode: input,
                    pure_chat_mode: pure,
                    vision_enabled: vision,
                    ..ModelSlice::new("unknown", "unlisted")
                };
                let prepared = prepare(model, prefs).unwrap();
                assert_eq!(prepared.tool_call_mode, if pure { Disabled } else { input });
                assert_eq!(prepared.vision_enabled, vision);
                assert_eq!(
                    prepared.pre_fold.tool_schema_reserve_tokens,
                    if pure || input == Disabled { 0 } else { 6700 }
                );
            }
        }
    }
}

#[test]
fn pinned_dependencies_and_deferred_android_cases_remain_distinct_from_the_gate() {
    let names = |kind: &str| rows(kind).map(|r| r[2]).collect::<Vec<_>>();
    assert_eq!(
        names("constructor"),
        [
            "compactionManager",
            "settingsDataStore",
            "systemPromptBuilder",
            "sessionStore",
            "memoryRecallSelector",
            "agentApprovalRepository",
            "knowledgeManager"
        ]
    );
    assert_eq!(
        names("input"),
        [
            "sessId",
            "model",
            "workspacePath",
            "projectTypeOverride",
            "thinkingMode",
            "sessionRunMode",
            "onKnowledgeSources"
        ]
    );
    assert_eq!(
        names("model-field"),
        [
            "provider",
            "model",
            "toolCallMode",
            "contextTokens",
            "compactionKeepRecentTokens",
            "compactionReserveTokens",
            "pureChatMode",
            "visionEnabled"
        ]
    );
    assert_eq!(
        names("model-excluded"),
        [
            "name",
            "baseUrl",
            "apiKey",
            "apiKeys",
            "requestsPerMinutePerKey",
            "protocol",
            "temperature",
            "maxTokens",
            "topP",
            "reasoningMode",
            "reasoningEffort",
            "dynamicMcpTools",
            "customHeaders",
            "responseApiEnabled",
            "promptCachingEnabled",
            "promptCacheTtl1h"
        ]
    );
    assert_eq!(
        names("model-field")
            .into_iter()
            .chain(names("model-excluded"))
            .collect::<BTreeSet<_>>()
            .len(),
        24
    );
    assert_eq!(
        names("compacted"),
        [
            "summary",
            "messages",
            "branchSummaries",
            "recallBlocks",
            "sourceMaxSequence"
        ]
    );
    assert_eq!(names("computed"), ["summaryLayer"]);
    assert_eq!(
        names("summary-request"),
        [
            "systemPrompt",
            "summaryLayer",
            "toolCallMode",
            "visionEnabled",
            "recallBlocks",
            "replayPrefix"
        ]
    );
    assert_eq!(
        rows("read").map(|r| r[1]).collect::<Vec<_>>(),
        [
            "contextCompactionEnabled",
            "contextFoldingRatioPercent",
            "contextBudgetTokens"
        ]
    );
    let tests: Vec<_> = rows("android-test").collect();
    assert_eq!(tests.len(), 30);
    assert!(tests.iter().all(|r| r[2] == "not-run"));
    assert_eq!(
        tests.iter().map(|r| r[3]).collect::<BTreeSet<_>>().len(),
        30
    );
}
