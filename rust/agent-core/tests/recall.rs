use tianxuan_agent_core::{
    context::pre_fold,
    message::{AssistantText, HarnessMessage, UserMessage},
    session::{
        assembler::{
            prepare_assembly, InputError, ModelSlice,
            Observation::{self, Cancelled, Failed, Unread, Value},
            PreferenceReads, Setting,
        },
        recall::{
            check_recall,
            BlockShape::{self, Blank, NonBlank},
            Disposition::{self, *},
            RecallError as Error, RecallObservations as Trace,
            Stage::{Append, Membership, Selector},
        },
        route::{route_prepared, InputRoute, RoutedInput},
    },
};

const EMPTY: Trace = Trace::UNREAD;
const MISSING: Trace = Trace {
    latest_key_present: Value(false),
    ..EMPTY
};
const SELECTED: Trace = Trace {
    selector: Value(NonBlank),
    ..MISSING
};
const DATA: &str = include_str!("fixtures/recall.tsv");

fn user(id: &str, stamp: i64, text: &str, images: usize) -> HarnessMessage {
    UserMessage {
        image_urls: vec![String::new(); images],
        ..UserMessage::new(id.into(), stamp, text.into())
    }
    .into()
}
fn assistant(stamp: i64, text: &str) -> HarnessMessage {
    AssistantText::new("a".into(), stamp, text.into()).into()
}
fn histories() -> [Vec<HarnessMessage>; 3] {
    [
        vec![user("u", 1, "ordinary", 0)],
        vec![
            user("p", 90, "@kb:", 0),
            user("u", 1, "ordinary", 0),
            assistant(99, "@kb:"),
        ],
        vec![
            user("u", 1, "@kb:", 0),
            user("u", 1, "", 1),
            assistant(1, "tail"),
        ],
    ]
}
fn route(pure: bool, rows: &[HarnessMessage]) -> Result<RoutedInput, InputError> {
    let model = ModelSlice {
        pure_chat_mode: pure,
        ..ModelSlice::new("fixture", "unlisted")
    };
    route_prepared(
        prepare_assembly(model, PreferenceReads::values(true, 100, 1)),
        rows,
    )
}
fn audit(pure: bool, trace: Trace) -> Result<Disposition, Error> {
    check_recall(route(pure, &histories()[0]), trace).map(|v| v.disposition())
}

fn label(decision: Result<Disposition, Error>) -> u8 {
    match decision {
        Ok(PureChat) => b'P',
        Ok(ExistingKey) => b'E',
        Ok(SelectorFailed) => b'S',
        Ok(BlankBlock) => b'B',
        Err(Error::Cancelled(Selector)) => b'C',
        Ok(AppendReturnedFalse) => b'N',
        Ok(AppendReturnedTrue) => b'T',
        Err(Error::Failed(Append)) => b'F',
        Err(Error::Cancelled(Append)) => b'X',
        other => panic!("unexpected audit result {other:?}"),
    }
}

#[test]
fn all_1920_jvm_branches_consume_only_observations_made_by_the_original_gate() {
    let mut rows = DATA.lines();
    assert_eq!(rows.next(), Some("keys\t00001111"));
    assert_eq!(rows.next(), Some("blocks\tBBBBVVVVFC"));
    assert_eq!(rows.next(), Some("append\tNTFC"));
    let candidates = [
        Value(Blank),
        Value(Blank),
        Value(Blank),
        Value(Blank),
        Value(NonBlank),
        Value(NonBlank),
        Value(NonBlank),
        Value(NonBlank),
        Failed,
        Cancelled,
    ];
    let replies = [Value(false), Value(true), Failed, Cancelled];
    let mut outputs = Vec::new();
    let mut depths = [0; 4];
    for pure in [false, true] {
        for (h, history) in histories().iter().enumerate() {
            let prior = route(pure, history);
            let ready = *prior.unwrap().ordinary().unwrap();
            for m in 0..8 {
                let fields: Vec<_> = rows.next().unwrap().split('\t').collect();
                assert_eq!(fields.len(), 6);
                assert_eq!(fields[0], "group");
                assert_eq!(fields[1], pure.to_string());
                assert_eq!(fields[2], h.to_string());
                assert_eq!(fields[3], m.to_string());
                let (seen, expected) = (fields[4].as_bytes(), fields[5].as_bytes());
                assert_eq!((seen.len(), expected.len()), (40, 40));
                for (s, &selector) in candidates.iter().enumerate() {
                    for (r, &append) in replies.iter().enumerate() {
                        let i = s * replies.len() + r;
                        let depth = (seen[i] - b'0') as usize;
                        depths[depth] += 1;
                        let trace = Trace {
                            latest_key_present: if depth >= 1 { Value(m >= 4) } else { Unread },
                            selector: if depth >= 2 { selector } else { Unread },
                            append: if depth >= 3 { append } else { Unread },
                        };
                        let result = check_recall(prior, trace).map(|audit| {
                            assert_eq!(*audit.prepared(), ready);
                            audit.disposition()
                        });
                        let output = label(result);
                        assert_eq!(output, expected[i], "group {pure} {h} {m} case {i}");
                        outputs.push(output);
                    }
                }
            }
        }
    }
    assert_eq!(outputs.len(), 1920);
    assert_eq!(depths, [960, 480, 288, 192]);
    let order = "PESBCNTFX";
    let counts = order
        .bytes()
        .map(|b| outputs.iter().filter(|&&v| v == b).count())
        .collect::<Vec<_>>();
    assert_eq!(counts, [960, 480, 48, 192, 48, 48, 48, 48, 48]);
    let csv = counts
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(
        rows.next().unwrap(),
        format!("totals\t1920\t{order}\t{csv}")
    );
    assert!(rows.next().is_none());
}

#[test]
fn only_six_complete_success_traces_out_of_250_status_combinations() {
    let bools = [Unread, Failed, Cancelled, Value(false), Value(true)];
    let candidates = [Unread, Failed, Cancelled, Value(Blank), Value(NonBlank)];
    let (mut count, mut accepted) = (0, 0);
    for pure in [false, true] {
        for key in bools {
            for selector in candidates {
                for append in bools {
                    let trace = Trace {
                        latest_key_present: key,
                        selector,
                        append,
                    };
                    let expected = match (pure, key, selector, append) {
                        (true, Unread, Unread, Unread) => Some(PureChat),
                        (false, Value(true), Unread, Unread) => Some(ExistingKey),
                        (false, Value(false), Failed, Unread) => Some(SelectorFailed),
                        (false, Value(false), Value(Blank), Unread) => Some(BlankBlock),
                        (false, Value(false), Value(NonBlank), Value(false)) => {
                            Some(AppendReturnedFalse)
                        }
                        (false, Value(false), Value(NonBlank), Value(true)) => {
                            Some(AppendReturnedTrue)
                        }
                        _ => None,
                    };
                    let actual = audit(pure, trace).ok();
                    assert_eq!(actual, expected, "pure {pure}, trace {trace:?}");
                    count += 1;
                    accepted += usize::from(actual.is_some());
                }
            }
        }
    }
    assert_eq!((count, accepted), (250, 6));
}

#[test]
fn cancellation_is_not_selector_failure_or_a_reported_false() {
    let membership = |x: Observation<bool>| Trace {
        latest_key_present: x,
        ..EMPTY
    };
    let selection = |x: Observation<BlockShape>| Trace {
        selector: x,
        ..MISSING
    };
    let append = |x: Observation<bool>| Trace {
        append: x,
        ..SELECTED
    };
    assert_eq!(
        audit(false, membership(Cancelled)),
        Err(Error::Cancelled(Membership))
    );
    assert_eq!(
        audit(false, membership(Failed)),
        Err(Error::Failed(Membership))
    );
    assert_eq!(
        audit(false, selection(Cancelled)),
        Err(Error::Cancelled(Selector))
    );
    assert_eq!(audit(false, selection(Failed)), Ok(SelectorFailed));
    assert_eq!(
        audit(false, append(Cancelled)),
        Err(Error::Cancelled(Append))
    );
    assert_eq!(audit(false, append(Failed)), Err(Error::Failed(Append)));
    assert_eq!(audit(false, append(Value(false))), Ok(AppendReturnedFalse));
    assert_eq!(audit(false, append(Value(true))), Ok(AppendReturnedTrue));
}

#[test]
fn missing_or_unreachable_observations_cannot_synthesize_an_append() {
    for (trace, stage) in [(EMPTY, Membership), (MISSING, Selector), (SELECTED, Append)] {
        assert_eq!(audit(false, trace), Err(Error::Unread(stage)));
    }
    let positive = Value(true);
    let extra = Trace {
        append: positive,
        ..SELECTED
    };
    for (pure, trace, stage) in [
        (true, extra, Membership),
        (
            true,
            Trace {
                selector: Failed,
                ..EMPTY
            },
            Selector,
        ),
        (
            true,
            Trace {
                append: positive,
                ..EMPTY
            },
            Append,
        ),
        (
            false,
            Trace {
                latest_key_present: positive,
                ..extra
            },
            Selector,
        ),
        (
            false,
            Trace {
                latest_key_present: positive,
                selector: Unread,
                ..extra
            },
            Append,
        ),
        (
            false,
            Trace {
                selector: Failed,
                ..extra
            },
            Append,
        ),
        (
            false,
            Trace {
                selector: Value(Blank),
                ..extra
            },
            Append,
        ),
    ] {
        assert_eq!(audit(pure, trace), Err(Error::Unexpected(stage)));
    }
    assert_eq!(
        audit(
            false,
            Trace {
                selector: Cancelled,
                ..extra
            }
        ),
        Err(Error::Cancelled(Selector))
    );
}

#[test]
fn prior_preparation_errors_and_all_nonordinary_routes_stay_closed() {
    use InputRoute::*;
    let extra = Trace {
        append: Value(true),
        ..SELECTED
    };
    for (history, route_kind) in [
        (vec![], EmptyHistory),
        (vec![assistant(0, "@kb:")], NoUserMessage),
        (vec![user("u", 1, "\u{3000}", 0)], BlankUser),
        (vec![user("u", 1, "@kb:", 0)], KnowledgeRequested),
        (vec![user("u", 1, "@kb:", 1)], KnowledgeImageConflict),
    ] {
        for pure in [false, true] {
            for trace in [EMPTY, extra] {
                assert_eq!(
                    check_recall(route(pure, &history), trace).err(),
                    Some(Error::NotOrdinary(route_kind))
                );
            }
        }
    }
    for (observed, error) in [
        (Cancelled, InputError::Cancelled(Setting::CompactionEnabled)),
        (Unread, InputError::Unread(Setting::CompactionEnabled)),
    ] {
        let prefs = PreferenceReads {
            compaction_enabled: observed,
            ..PreferenceReads::values(true, 100, 1)
        };
        let first = prepare_assembly(ModelSlice::new("fixture", "unlisted"), prefs);
        let second = route_prepared(first, &histories()[0]);
        assert_eq!(
            check_recall(second, extra).err(),
            Some(Error::Preparation(error))
        );
    }
}

#[test]
fn observed_success_does_not_persist_anything_or_implicitly_freeze_the_next_snapshot() {
    let history = histories()[1].clone();
    let before = history.clone();
    let prior = route(false, &history);
    let ready = check_recall(
        prior,
        Trace {
            append: Value(true),
            ..SELECTED
        },
    )
    .unwrap();
    assert_eq!(ready.disposition(), AppendReturnedTrue);
    // No map or payload exists here: still require a fresh membership observation.
    assert_eq!(
        check_recall(route(false, &history), EMPTY).err(),
        Some(Error::Unread(Membership))
    );
    let repeated = check_recall(
        route(false, &history),
        Trace {
            latest_key_present: Value(true),
            ..EMPTY
        },
    )
    .unwrap();
    assert_eq!(repeated.disposition(), ExistingKey);
    assert_eq!(repeated.prepared(), ready.prepared());
    assert!(history == before);
}

#[test]
fn direct_preparation_route_recall_and_pre_fold_handoff_needs_no_recall_payload() {
    let history = histories()[1].clone();
    let first = prepare_assembly(
        ModelSlice::new("fixture", "unlisted"),
        PreferenceReads::values(true, 100, 1),
    );
    let checked = check_recall(
        route_prepared(first, &history),
        Trace {
            selector: Value(Blank),
            ..MISSING
        },
    )
    .unwrap();
    assert_eq!(checked.disposition(), BlankBlock);
    let input = checked.prepared().pre_fold;
    let projection = pre_fold::plan_v0460(&history, input, &[], &[], &[]);
    assert_eq!(projection.keep_from(), 1);
    assert_eq!(projection.recall_tokens, 0);
}
