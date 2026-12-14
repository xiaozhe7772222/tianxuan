#[path = "support/stale.rs"]
mod support;
use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::{
        pre_fold::plan_v0460,
        prompt::{fit_system_prompt_v0460, FitPath},
    },
    message::{projector::ToolCallMode, HarnessMessage, UserMessage},
    session::{
        assembler::{
            InputError, ModelSlice,
            Observation::{self, Cancelled, Failed, Unread, Value},
            PreferenceReads, Setting,
        },
        fold::{preview_fold, FoldPreview, FoldStop, Layer, Layers},
        ordinary::{IntentObservations, OrdinaryInput, Stop},
        recall::{
            BlockShape::{Blank, NonBlank},
            Disposition, RecallError, RecallObservations as Trace, Stage,
        },
        route::InputRoute,
    },
};

const EMPTY: Layers<'static> = Layers {
    raw_system: Value(&[]),
    ordered_recall: Value(&[]),
    summary: Value(&[]),
};
const MISSING: Layers<'static> = Layers {
    raw_system: Unread,
    ordered_recall: Unread,
    summary: Unread,
};
const PURE: Trace = Trace::UNREAD;
const EXISTING: Trace = Trace {
    latest_key_present: Value(true),
    ..PURE
};
const ABSENT: Trace = Trace {
    latest_key_present: Value(false),
    ..PURE
};
const BLANK: Trace = Trace {
    selector: Value(Blank),
    ..ABSENT
};
const SELECTED: Trace = Trace {
    selector: Value(NonBlank),
    ..ABSENT
};
const REPORTED: Trace = Trace {
    append: Value(true),
    ..SELECTED
};
const CASES: &str = include_str!("fixtures/fold-preview.tsv");

fn user(text: &str) -> HarnessMessage {
    UserMessage::new("u".into(), 0, text.into()).into()
}
fn input(history: &[HarnessMessage], trace: Trace, enabled: bool) -> OrdinaryInput<'_> {
    let model = ModelSlice {
        pure_chat_mode: trace == PURE,
        tool_call_mode: ToolCallMode::Disabled,
        compaction_reserve_tokens: Some(0),
        ..ModelSlice::new("fixture", "unlisted")
    };
    OrdinaryInput {
        model,
        preferences: PreferenceReads::values(enabled, 100, 854),
        messages: history,
        recall: trace,
        intent: IntentObservations {
            session: Some("plan"),
            global: Unread,
        },
    }
}
fn rows(tag: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    CASES
        .lines()
        .map(|s| s.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == tag)
}
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
struct Shape {
    trace: Trace,
    raw: Vec<u16>,
    summary: Vec<u16>,
    blocks: Vec<&'static str>,
}
impl Shape {
    fn layers(&self) -> Layers<'_> {
        Layers {
            raw_system: Value(&self.raw),
            summary: Value(&self.summary),
            ordered_recall: Value(&self.blocks),
        }
    }
    fn digest(&self) -> String {
        let mut digest = Sha256::new();
        let mut mix = |s: &[u16]| {
            digest.update(format!("{}:", s.len()));
            digest.update(s.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<_>>());
        };
        mix(&self.raw);
        mix(&self.summary);
        for block in &self.blocks {
            mix(&units(block));
        }
        format!("{:x}", digest.finalize())
    }
}
fn shapes() -> Vec<Shape> {
    let fixtures = [
        (BLANK, vec![], vec![], vec![]),
        (PURE, vec![], units("s"), vec![""]),
        (PURE, vec![], units("zz"), vec!["a", "b"]),
        (EXISTING, units("\u{1c} \u{3000}"), vec![], vec!["", " "]),
        (
            REPORTED,
            vec![120; 1282],
            units("s"),
            vec!["one", "", "two"],
        ),
        (
            Trace {
                selector: Failed,
                ..ABSENT
            },
            vec![120; 1283],
            units("s"),
            vec![],
        ),
        (
            EXISTING,
            units(&"甲".repeat(1751)),
            units(&"文".repeat(50)),
            vec!["a", "", "b"],
        ),
        (
            REPORTED,
            units("q😀").into_iter().cycle().take(2048).collect(),
            units("文😀").into_iter().cycle().take(14).collect(),
            vec!["a", "b"],
        ),
        (
            EXISTING,
            units(&"💭".repeat(4096)),
            units("s"),
            vec!["\u{85}", "界"],
        ),
        (EXISTING, vec![122; 10000], vec![120; 1000], vec!["", "z"]),
    ];
    let mut lines = rows("layer");
    let mut all = vec![];
    for (trace, raw, summary, blocks) in fixtures {
        let s = Shape {
            trace,
            raw,
            summary,
            blocks,
        };
        let row = lines.next().unwrap();
        assert_eq!(row[1], all.len().to_string());
        assert_eq!(row[2], (trace == PURE).to_string());
        assert_eq!(row[3], s.blocks.len().to_string());
        assert_eq!(row[4], s.digest());
        all.push(s);
    }
    assert!(lines.next().is_none());
    all
}
fn show(v: FoldPreview) -> String {
    let path = match v.fit {
        FitPath::Blank => "B",
        FitPath::Fits => "F",
        FitPath::Clipped => "C",
        FitPath::NonPositiveBudget => panic!("R43 must clamp the budget"),
    };
    let total = v
        .system_tokens
        .map_or_else(|| "null".to_string(), |s| s.tokens.to_string());
    format!(
        "{path}:{}:{}:{total}:{}:{}:{}",
        v.fitted_units,
        v.recall_tokens,
        v.replacement_count,
        v.keep_from(),
        v.ordinary.prepared().pre_fold.tool_schema_reserve_tokens
    )
}

#[test]
fn all_960_connected_decisions_match_pinned_jvm_with_exact_input_units() {
    let sample = support::corpus();
    let histories = rows("history")
        .enumerate()
        .map(|(i, row)| {
            assert_eq!(row[1], i.to_string());
            let ids = row[2]
                .split(',')
                .map(|s| s.parse().unwrap())
                .collect::<Vec<_>>();
            support::select(&sample, &ids)
        })
        .collect::<Vec<_>>();
    let shapes = shapes();
    let profiles = rows("profile").collect::<Vec<_>>();
    assert_eq!((profiles.len(), shapes.len(), histories.len()), (12, 10, 8));
    let mut results = rows("result");
    let (mut seen, mut disabled, mut changed, mut positive) = (0, 0, 0, 0);
    let mut fits = [0; 3];
    for (i, p) in profiles.iter().enumerate() {
        assert_eq!(p[1], i.to_string());
        let enabled = p[3].parse::<bool>().unwrap();
        let preferences =
            PreferenceReads::values(enabled, p[4].parse().unwrap(), p[2].parse().unwrap());
        for (j, shape) in shapes.iter().enumerate() {
            let row = results.next().unwrap();
            assert_eq!(row.len(), histories.len() + 3);
            assert_eq!(row[1], i.to_string());
            assert_eq!(row[2], j.to_string());
            for (k, history) in histories.iter().enumerate() {
                let mut request = input(history, shape.trace, enabled);
                request.preferences = preferences;
                request.model.tool_call_mode = if p[5].parse::<bool>().unwrap() {
                    ToolCallMode::Native
                } else {
                    ToolCallMode::Disabled
                };
                request.model.compaction_keep_recent_tokens = serde_json::from_str(p[6]).unwrap();
                request.model.compaction_reserve_tokens = serde_json::from_str(p[7]).unwrap();
                let before = history.clone();
                let real = preview_fold(request, shape.layers()).unwrap();
                assert_eq!(
                    show(real),
                    row[k + 3],
                    "profile {i}, layer {j}, history {k}"
                );
                assert!(history == &before);
                assert_eq!(real.boundary.is_some(), enabled);
                let projected = support::project(history, if enabled { "on" } else { "off" }, 4);
                assert_eq!(real.replacement_count, projected.replacements().len());
                fits[match real.fit {
                    FitPath::Blank => 0,
                    FitPath::Fits => 1,
                    FitPath::Clipped => 2,
                    _ => unreachable!(),
                }] += 1;
                seen += 1;
                disabled += usize::from(!enabled);
                changed += usize::from(real.replacement_count > 0);
                positive += usize::from(real.keep_from() > 0);
            }
        }
    }
    assert!(results.next().is_none());
    assert_eq!(rows("total").next().unwrap()[1], seen.to_string());
    assert_eq!((seen, disabled, changed, positive), (960, 160, 500, 413));
    assert_eq!(fits, [384, 264, 312]);
}

fn observe<T>(index: usize, v: T) -> Observation<T> {
    match index {
        0 => Value(v),
        1 => Unread,
        2 => Failed,
        3 => Cancelled,
        _ => unreachable!(),
    }
}
fn layer_error(index: usize, key: Layer) -> Option<FoldStop> {
    match index {
        0 => None,
        1 => Some(FoldStop::Unread(key)),
        2 => Some(FoldStop::Failed(key)),
        3 => Some(FoldStop::Cancelled(key)),
        _ => unreachable!(),
    }
}

#[test]
fn all_768_layer_traces_stop_at_first_unavailable_layer_even_if_compaction_is_off() {
    let history = [user("x")];
    let traces = [
        PURE,
        EXISTING,
        BLANK,
        Trace {
            selector: Failed,
            ..ABSENT
        },
        Trace {
            append: Value(false),
            ..SELECTED
        },
        REPORTED,
    ];
    let (mut count, mut ready) = (0, 0);
    for enabled in [false, true] {
        for trace in traces {
            for index in 0..64 {
                let (a, b, c) = (index / 16, index / 4 % 4, index % 4);
                let layers = Layers {
                    raw_system: observe(a, &[]),
                    ordered_recall: observe(b, &["x"]),
                    summary: observe(c, &[]),
                };
                let error = layer_error(a, Layer::RawSystem)
                    .or(layer_error(b, Layer::OrderedRecall))
                    .or(layer_error(c, Layer::Summary));
                let result = preview_fold(input(&history, trace, enabled), layers);
                assert_eq!(result.err(), error);
                count += 1;
                ready += usize::from(result.is_ok());
            }
        }
    }
    assert_eq!((count, ready), (768, 12));
}

#[test]
fn empty_values_are_explicit_and_a_successful_append_is_neither_empty_nor_whitespace() {
    let history = [user("x")];
    for trace in [EXISTING, REPORTED] {
        assert_eq!(
            preview_fold(input(&history, trace, true), EMPTY).err(),
            Some(FoldStop::MissingReportedRecall)
        );
    }
    for text in ["", " ", "\u{1c}\u{3000}", "\t\n"] {
        let values = ["older", text];
        let layers = Layers {
            ordered_recall: Value(&values),
            ..EMPTY
        };
        assert_eq!(
            preview_fold(input(&history, REPORTED, true), layers).err(),
            Some(FoldStop::BlankReportedAppend)
        );
        assert_eq!(
            preview_fold(input(&history, EXISTING, true), layers)
                .unwrap()
                .ordinary
                .recall(),
            Disposition::ExistingKey
        );
    }
    for text in ["x", "\u{85}", "\u{200b}"] {
        let values = ["", text];
        let layers = Layers {
            ordered_recall: Value(&values),
            ..EMPTY
        };
        assert_eq!(
            preview_fold(input(&history, REPORTED, true), layers)
                .unwrap()
                .ordinary
                .recall(),
            Disposition::AppendReturnedTrue
        );
    }
    let result = preview_fold(input(&history, BLANK, true), EMPTY).unwrap();
    assert_eq!((result.fitted_units, result.recall_tokens), (0, 0));
}

#[test]
fn pure_mode_keeps_prior_costs_but_rejects_even_a_nonempty_whitespace_system_layer() {
    let history = [user("x")];
    for raw in [&[32u16][..], &[120][..], &[0xd800][..]] {
        assert_eq!(
            preview_fold(
                input(&history, PURE, true),
                Layers {
                    raw_system: Value(raw),
                    ..EMPTY
                }
            )
            .err(),
            Some(FoldStop::NonemptyPureSystem)
        );
    }
    let result = preview_fold(
        input(&history, PURE, true),
        Layers {
            ordered_recall: Value(&["a", "b"]),
            summary: Value(&[120; 10]),
            ..EMPTY
        },
    )
    .unwrap();
    assert_eq!(result.recall_tokens, 1);
    assert_eq!(result.system_tokens.unwrap().tokens, 5);
    assert_eq!(result.fit, FitPath::Blank);
}

#[test]
fn every_earlier_gate_stops_before_missing_layers_are_considered() {
    let history = [user("x")];
    let mut request = input(&history, BLANK, true);
    request.preferences.compaction_enabled = Cancelled;
    assert_eq!(
        preview_fold(request, MISSING).err(),
        Some(FoldStop::Earlier(Stop::Earlier(RecallError::Preparation(
            InputError::Cancelled(Setting::CompactionEnabled)
        ))))
    );
    for (history, route) in [
        (vec![], InputRoute::EmptyHistory),
        (vec![user("")], InputRoute::BlankUser),
        (vec![user("@kb:")], InputRoute::KnowledgeRequested),
    ] {
        assert_eq!(
            preview_fold(input(&history, BLANK, true), MISSING).err(),
            Some(FoldStop::Earlier(Stop::Earlier(RecallError::NotOrdinary(
                route
            ))))
        );
    }
    let trace = Trace {
        selector: Cancelled,
        ..ABSENT
    };
    assert_eq!(
        preview_fold(input(&history, trace, true), MISSING).err(),
        Some(FoldStop::Earlier(Stop::Earlier(RecallError::Cancelled(
            Stage::Selector
        ))))
    );
    let mut request = input(&history, BLANK, true);
    request.intent = IntentObservations {
        session: None,
        global: Cancelled,
    };
    assert_eq!(
        preview_fold(request, MISSING).err(),
        Some(FoldStop::Earlier(Stop::GlobalCancelled))
    );
}

#[test]
fn disabling_compaction_skips_stale_projection_but_not_fitting_or_recall_estimation() {
    let history = support::select(
        &support::corpus(),
        &[0, 2, 4, 13, 15, 0, 16, 18, 19, 20, 21, 22, 23, 24, 0],
    );
    let before = history.clone();
    let raw = vec![120; 1283];
    let layers = Layers {
        raw_system: Value(&raw),
        ordered_recall: Value(&["a", "b"]),
        ..EMPTY
    };
    let with = preview_fold(input(&history, EXISTING, true), layers).unwrap();
    let without = preview_fold(input(&history, EXISTING, false), layers).unwrap();
    assert_eq!(
        (with.fit, without.fit),
        (FitPath::Clipped, FitPath::Clipped)
    );
    assert_eq!((with.recall_tokens, without.recall_tokens), (1, 1));
    assert!(with.replacement_count > 0 && with.boundary.is_some());
    assert_eq!((without.replacement_count, without.keep_from()), (0, 0));
    assert!(without.system_tokens.is_none() && without.boundary.is_none());
    assert!(history == before);
}

#[test]
fn numeric_result_outlives_all_rows_and_layers_and_uses_fitted_not_raw_units() {
    let result = {
        let history = [user("x"), user("y")];
        let raw = vec![120; 1283];
        let summary = vec![0xd83d];
        let blocks = ["z"];
        let record = preview_fold(
            input(&history, REPORTED, true),
            Layers {
                raw_system: Value(&raw),
                ordered_recall: Value(&blocks),
                summary: Value(&summary),
            },
        )
        .unwrap();
        let settings = record.ordinary.prepared().pre_fold;
        let fitted = fit_system_prompt_v0460(&raw, settings.budget_tokens).unwrap();
        let wanted = plan_v0460(&history, settings, fitted.units(), &summary, &blocks);
        let wrong = plan_v0460(&history, settings, &raw, &summary, &blocks);
        assert_eq!(record.boundary, wanted.boundary);
        assert_eq!(record.system_tokens, wanted.system_tokens);
        assert_ne!(record.system_tokens, wrong.system_tokens);
        record
    };
    assert_eq!(result.fit, FitPath::Clipped);
    assert!(result.fitted_units < 1283);
}
