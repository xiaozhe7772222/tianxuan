use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::pre_fold,
    message::{AssistantText, HarnessMessage, UserMessage},
    session::{
        assembler::{
            prepare_assembly, InputError, ModelSlice,
            Observation::{self, Cancelled, Failed, Unread, Value},
            PreferenceReads, Setting,
        },
        ordinary::{
            preview_ordinary, IntentObservations as Intent,
            IntentTag::{self, *},
            LegacyLabel, OrdinaryInput, OrdinaryPreview, Stop,
        },
        recall::{
            check_recall,
            BlockShape::{Blank, NonBlank},
            Disposition, RecallError, RecallObservations as Trace, Stage,
        },
        route::{route_prepared, InputRoute},
    },
};

const PREFS: PreferenceReads = PreferenceReads::values(true, 75, 15_000);
const SESSION: Intent<'static> = Intent {
    session: Some("plan"),
    global: Unread,
};
const EMPTY: Trace = Trace::UNREAD;
const MAPPED: Trace = Trace {
    latest_key_present: Value(true),
    ..EMPTY
};
const MISSING: Trace = Trace {
    latest_key_present: Value(false),
    ..EMPTY
};
const BLANK: Trace = Trace {
    selector: Value(Blank),
    ..MISSING
};
const SELECTED: Trace = Trace {
    selector: Value(NonBlank),
    ..MISSING
};
const TRACES: [Trace; 5] = [
    MAPPED,
    BLANK,
    Trace {
        selector: Failed,
        ..MISSING
    },
    Trace {
        append: Value(false),
        ..SELECTED
    },
    Trace {
        append: Value(true),
        ..SELECTED
    },
];

fn user(text: &str, images: usize) -> HarnessMessage {
    UserMessage {
        image_urls: vec![String::new(); images],
        ..UserMessage::new("u".into(), 1, text.into())
    }
    .into()
}
fn assistant() -> HarnessMessage {
    AssistantText::new("a".into(), 2, "@kb:".into()).into()
}
fn histories() -> [Vec<HarnessMessage>; 6] {
    [
        vec![],
        vec![assistant()],
        vec![user(" \u{3000}", 0)],
        vec![user("@kb:", 0)],
        vec![user("@kb:", 1)],
        vec![user("ordinary", 0)],
    ]
}
fn model(pure: bool) -> ModelSlice<'static> {
    ModelSlice {
        pure_chat_mode: pure,
        ..ModelSlice::new("fixture", "unlisted")
    }
}
fn preview(
    pure: bool,
    preferences: PreferenceReads,
    messages: &[HarnessMessage],
    recall: Trace,
    intent: Intent<'_>,
) -> Result<OrdinaryPreview, Stop> {
    preview_ordinary(OrdinaryInput {
        model: model(pure),
        preferences,
        messages,
        recall,
        intent,
    })
}
fn states<T>(value: T) -> [Observation<T>; 4] {
    [Value(value), Failed, Cancelled, Unread]
}

fn all_preferences() -> Vec<PreferenceReads> {
    let mut inputs = Vec::new();
    for compaction_enabled in states(true) {
        for folding_ratio_percent in states(75) {
            for context_budget_tokens in states(15_000) {
                inputs.push(PreferenceReads {
                    compaction_enabled,
                    folding_ratio_percent,
                    context_budget_tokens,
                });
            }
        }
    }
    inputs
}

fn all_traces() -> Vec<Trace> {
    let flags = [Unread, Failed, Cancelled, Value(true), Value(false)];
    let shapes = [Unread, Failed, Cancelled, Value(Blank), Value(NonBlank)];
    let mut traces = Vec::new();
    for latest_key_present in flags {
        for selector in shapes {
            for append in flags {
                traces.push(Trace {
                    latest_key_present,
                    selector,
                    append,
                });
            }
        }
    }
    traces
}

#[test]
fn every_setting_route_and_recall_trace_matches_the_three_frozen_stages_in_order() {
    let histories = histories();
    let inputs = all_preferences();
    let traces = all_traces();
    assert_eq!((inputs.len(), histories.len(), traces.len()), (64, 6, 125));
    let mut counts = [0; 4];
    for preferences in inputs {
        for pure in [false, true] {
            let ready = prepare_assembly(model(pure), preferences);
            for messages in &histories {
                let routed = route_prepared(ready, messages);
                for &trace in &traces {
                    let result = preview(pure, preferences, messages, trace, SESSION);
                    match check_recall(routed, trace) {
                        Err(expected) => {
                            assert_eq!(result.err(), Some(Stop::Earlier(expected)));
                            let index = match expected {
                                RecallError::Preparation(_) => 0,
                                RecallError::NotOrdinary(_) => 1,
                                _ => 2,
                            };
                            counts[index] += 1;
                        }
                        Ok(expected) => {
                            let actual = result.unwrap();
                            assert_eq!(actual.prepared(), expected.prepared());
                            assert_eq!(actual.recall(), expected.disposition());
                            assert_eq!(actual.intent(), if pure { PureChat } else { SessionPlan });
                            counts[3] += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(counts, [84_000, 10_000, 1_952, 48]);
}

const IDS: [Option<&str>; 16] = [
    None,
    Some("plan"),
    Some("build"),
    Some(""),
    Some(" "),
    Some("Plan"),
    Some("PLAN"),
    Some("BUILD"),
    Some(" plan"),
    Some("plan "),
    Some("plan\n"),
    Some("plan\0"),
    Some("p\u{200b}lan"),
    Some("ＰＬＡＮ"),
    Some("计划"),
    Some("other"),
];

fn recorded_label(tag: IntentTag) -> u8 {
    match tag.legacy_label() {
        None => b'-',
        Some(LegacyLabel::Build) => b'B',
        Some(LegacyLabel::Plan) => b'P',
    }
}

#[test]
fn jvm_labels_and_lookup_counts_flow_through_all_six_successful_traces() {
    let cases = [
        vec![user("ordinary", 0)],
        vec![user("", 1)],
        vec![user("@kb:", 1), user("ordinary", 0), assistant()],
    ];
    let mut rows = include_str!("fixtures/ordinary.tsv").lines();
    let ids = IDS.map(|id| {
        id.map_or_else(
            || "-".to_owned(),
            |v| format!("{:x}", Sha256::digest(v.as_bytes())),
        )
    });
    assert_eq!(rows.next().unwrap(), format!("ids\t{}", ids.join(",")));
    assert_eq!(rows.next(), Some("extras\tfailed,cancelled"));
    let (mut oracle, mut reads, mut previews, mut cancelled) = (0, 0, 0, 0);
    for pure in [false, true] {
        let traces = if pure {
            std::slice::from_ref(&EMPTY)
        } else {
            TRACES.as_slice()
        };
        for (i, session) in IDS.into_iter().enumerate() {
            let parts: Vec<_> = rows.next().unwrap().split('\t').collect();
            assert_eq!(parts.len(), 5);
            assert_eq!(parts[0], "group");
            assert_eq!(parts[1], pure.to_string());
            assert_eq!(parts[2], i.to_string());
            let (lookups, labels) = (parts[3].as_bytes(), parts[4].as_bytes());
            assert_eq!((lookups.len(), labels.len()), (18, 18));
            for j in 0..18 {
                oracle += 1;
                let global = match lookups[j] {
                    b'0' => Unread,
                    b'1' => {
                        reads += 1;
                        match j {
                            16 => Failed,
                            17 => Cancelled,
                            _ => Value(IDS[j]),
                        }
                    }
                    _ => unreachable!(),
                };
                for &trace in traces {
                    for messages in &cases {
                        let result =
                            preview(pure, PREFS, messages, trace, Intent { session, global });
                        if global == Cancelled {
                            // The historical runCatching reports BUILD; strict preview stops.
                            assert_eq!(labels[j], b'B');
                            assert_eq!(result.err(), Some(Stop::GlobalCancelled));
                            cancelled += 1;
                        } else {
                            let output = result.unwrap();
                            assert_eq!(recorded_label(output.intent()), labels[j]);
                            previews += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!((oracle, reads, previews, cancelled), (576, 18, 5169, 15));
    assert_eq!(rows.next(), Some("totals\t576\t18"));
    assert!(rows.next().is_none());
}

#[test]
fn null_is_not_empty_and_a_historical_fallback_is_identifiable_without_echoing_the_id() {
    let history = [user("ordinary", 0)];
    for (pure, session, global, tag) in [
        (true, Some("plan"), Unread, PureChat),
        (false, Some("plan"), Unread, SessionPlan),
        (false, Some("build"), Unread, SessionBuild),
        (false, Some(""), Unread, UnrecognizedSession),
        (false, Some("plan "), Unread, UnrecognizedSession),
        (false, None, Value(Some("plan")), GlobalPlan),
        (false, None, Value(Some("build")), GlobalBuild),
        (false, None, Value(Some("PLAN")), UnrecognizedGlobal),
        (false, None, Value(None), MissingGlobal),
        (false, None, Failed, GlobalReadFailed),
    ] {
        let result = preview(
            pure,
            PREFS,
            &history,
            if pure { EMPTY } else { BLANK },
            Intent { session, global },
        )
        .unwrap();
        assert_eq!(result.intent(), tag);
    }
}

#[test]
fn unreachable_global_observations_never_count_as_a_permission_or_valid_trace() {
    let history = [user("ordinary", 0)];
    for (pure, session) in [
        (true, None),
        (true, Some("plan")),
        (false, Some("")),
        (false, Some("build")),
    ] {
        for global in [
            Value(None),
            Value(Some("plan")),
            Value(Some("build")),
            Failed,
            Cancelled,
        ] {
            let trace = if pure { EMPTY } else { MAPPED };
            assert_eq!(
                preview(pure, PREFS, &history, trace, Intent { session, global }).err(),
                Some(Stop::UnexpectedGlobal)
            );
        }
    }
    for (global, error) in [
        (Unread, Stop::GlobalUnread),
        (Cancelled, Stop::GlobalCancelled),
    ] {
        assert_eq!(
            preview(
                false,
                PREFS,
                &history,
                BLANK,
                Intent {
                    session: None,
                    global
                }
            )
            .err(),
            Some(error)
        );
    }
}

#[test]
fn earlier_failure_always_wins_over_a_later_global_cancellation() {
    let intent = Intent {
        session: None,
        global: Cancelled,
    };
    let broken = PreferenceReads {
        folding_ratio_percent: Cancelled,
        ..PREFS
    };
    let histories = histories();
    for history in &histories {
        assert_eq!(
            preview(false, broken, history, EMPTY, intent).err(),
            Some(Stop::Earlier(RecallError::Preparation(
                InputError::Cancelled(Setting::FoldingRatioPercent)
            )))
        );
    }
    let held = [
        InputRoute::EmptyHistory,
        InputRoute::NoUserMessage,
        InputRoute::BlankUser,
        InputRoute::KnowledgeRequested,
        InputRoute::KnowledgeImageConflict,
    ];
    for (history, kind) in histories.iter().zip(held) {
        assert_eq!(
            preview(false, PREFS, history, EMPTY, intent).err(),
            Some(Stop::Earlier(RecallError::NotOrdinary(kind)))
        );
    }
    let ordinary = &histories[5];
    for (trace, error) in [
        (EMPTY, RecallError::Unread(Stage::Membership)),
        (MISSING, RecallError::Unread(Stage::Selector)),
        (
            Trace {
                selector: Cancelled,
                ..MISSING
            },
            RecallError::Cancelled(Stage::Selector),
        ),
        (
            Trace {
                append: Failed,
                ..SELECTED
            },
            RecallError::Failed(Stage::Append),
        ),
        (
            Trace {
                append: Value(true),
                ..BLANK
            },
            RecallError::Unexpected(Stage::Append),
        ),
    ] {
        assert_eq!(
            preview(false, PREFS, ordinary, trace, intent).err(),
            Some(Stop::Earlier(error))
        );
    }
}

#[test]
fn preview_outlives_synthetic_rows_and_exposes_no_borrowed_snapshot() {
    let output = {
        let messages = vec![user("ordinary", 0), assistant()];
        let before = messages.clone();
        let transient = String::from("unrecognized-session-tag");
        let result = preview(
            false,
            PREFS,
            &messages,
            MAPPED,
            Intent {
                session: Some(&transient),
                global: Unread,
            },
        )
        .unwrap();
        assert!(messages == before);
        result
    };
    assert_eq!(output.intent(), UnrecognizedSession);
    assert_eq!(output.recall(), Disposition::ExistingKey);
    assert_eq!(output.prepared().pre_fold.budget_tokens, 15_000);
}

#[test]
fn only_explicitly_supplied_synthetic_layer_costs_feed_the_separate_pre_fold_stage() {
    let history = [user("ordinary", 0), assistant()];
    let preview = preview(false, PREFS, &history, MAPPED, SESSION).unwrap();
    let inputs = preview.prepared().pre_fold;
    let empty = pre_fold::plan_v0460(&history, inputs, &[], &[], &[]);
    let observed = pre_fold::plan_v0460(&history, inputs, &[120; 80], &[121; 40], &["z"]);
    assert_eq!(preview.recall(), Disposition::ExistingKey);
    assert_eq!(empty.recall_tokens, 0);
    assert!(observed.recall_tokens > 0);
    assert!(observed.system_tokens.unwrap().tokens > empty.system_tokens.unwrap().tokens);
    assert_eq!(inputs, preview.prepared().pre_fold);
}
