use tianxuan_agent_core::{
    context::giant::truncate_oversized_user_messages_v0460,
    message::{projector::ToolCallMode, AssistantText, HarnessMessage, ToolResult, UserMessage},
    session::{
        assembler::{
            ModelSlice,
            Observation::{self, Cancelled, Failed, Unread, Value},
            PreferenceReads,
        },
        fold::{preview_fold, FoldStop, Layer, Layers},
        ordinary::{IntentObservations, OrdinaryInput},
        recall::RecallObservations,
        retained::{preview_retained, RetainedPreview, RetainedStop, ReturnedWindow},
        window::{preview_window, WindowOrigin, WindowStop},
    },
};
const DATA: &str = include_str!("fixtures/retained-budget.tsv");
const LAYERS: Layers<'static> = Layers {
    raw_system: Value(&[120; 1283]),
    summary: Value(&[115; 50]),
    ordered_recall: Value(&["a", "b"]),
};
#[derive(Clone, Copy)]
struct Profile {
    budget: i32,
    enabled: bool,
    ratio: i32,
    native: bool,
    pure: bool,
    keep: Option<i32>,
    reserve: Option<i32>,
}
const BASE: Profile = Profile {
    budget: 854,
    enabled: true,
    ratio: 100,
    native: false,
    pure: false,
    keep: None,
    reserve: Some(0),
};
impl Profile {
    fn layers(self) -> Layers<'static> {
        if self.pure {
            Layers {
                raw_system: Value(&[]),
                ..LAYERS
            }
        } else {
            LAYERS
        }
    }
    fn request(self, rows: &[HarnessMessage]) -> OrdinaryInput<'_> {
        let model = ModelSlice {
            tool_call_mode: if self.native {
                ToolCallMode::Native
            } else {
                ToolCallMode::Disabled
            },
            pure_chat_mode: self.pure,
            compaction_keep_recent_tokens: self.keep,
            compaction_reserve_tokens: self.reserve,
            ..ModelSlice::new("fixture", "unlisted")
        };
        let mut recall = RecallObservations::UNREAD;
        if !self.pure {
            recall.latest_key_present = Value(true);
        }
        OrdinaryInput {
            model,
            preferences: PreferenceReads::values(self.enabled, self.ratio, self.budget),
            messages: rows,
            recall,
            intent: IntentObservations {
                session: Some("plan"),
                global: Unread,
            },
        }
    }
    fn run(
        self,
        source: &[HarnessMessage],
        returned: Observation<ReturnedWindow<'_>>,
    ) -> Result<RetainedPreview, RetainedStop> {
        preview_retained(self.request(source), self.layers(), returned)
    }
}
fn user(n: usize, images: usize) -> HarnessMessage {
    UserMessage {
        image_urls: vec![String::new(); images],
        ..UserMessage::new("u".into(), 1, "x".repeat(n))
    }
    .into()
}
fn corpus() -> Vec<HarnessMessage> {
    vec![
        user(1, 0),
        user(6000, 0),
        user(7000, 2),
        user(0, 2),
        user(5000, 0),
        AssistantText::new("a".into(), 2, "z".repeat(10)).into(),
        ToolResult::new("r".into(), 3, "none".into(), true, "y".repeat(6000)).into(),
        ToolResult::new("s".into(), 4, "none".into(), true, "y".into()).into(),
        user(12000, 0),
        user(5003, 0),
    ]
}
fn select(sample: &[HarnessMessage], ids: &str) -> Vec<HarnessMessage> {
    ids.split(',')
        .filter(|&id| id != "-")
        .map(|id| sample[id.parse::<usize>().unwrap()].clone())
        .collect()
}
fn rows(tag: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    DATA.lines()
        .map(|s| s.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == tag)
}
fn profiles() -> Vec<Profile> {
    rows("profile")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            Profile {
                budget: r[2].parse().unwrap(),
                enabled: r[3].parse().unwrap(),
                ratio: r[4].parse().unwrap(),
                native: r[5].parse().unwrap(),
                pure: r[6].parse().unwrap(),
                keep: serde_json::from_str(r[7]).unwrap(),
                reserve: serde_json::from_str(r[8]).unwrap(),
            }
        })
        .collect()
}
fn observed<'a>(
    rows: &'a [HarnessMessage],
    summary: Observation<&'a [u16]>,
) -> Observation<ReturnedWindow<'a>> {
    Value(ReturnedWindow { rows, summary })
}
fn describe(v: RetainedPreview) -> String {
    let w = v.window;
    let header = format!(
        "{}:{}:{}:{}",
        w.before.keep_from(),
        w.window_rows,
        w.window_replacements,
        w.before.recall_tokens
    );
    match v.impact {
        None => format!("{header}:off"),
        Some(a) => format!(
            "{header}:{}:{}:{}:{}:{}:{}:{}",
            a.fitted_tokens,
            a.summary_tokens,
            a.overhead.tokens,
            a.limit.tokens,
            a.changed_rows,
            a.shortened_rows,
            a.omitted_image_rows
        ),
    }
}

#[test]
fn all_945_pinned_decisions_use_the_observed_window_summary_and_original_recall() {
    let profiles = profiles();
    let sample = corpus();
    let originals = rows("initial")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            select(&sample, r[2])
        })
        .collect::<Vec<_>>();
    let windows = rows("window")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            (r[2] != "same").then(|| select(&sample, r[2]))
        })
        .collect::<Vec<_>>();
    let summaries = rows("summaries").next().unwrap()[1]
        .split(',')
        .map(|s| vec![115u16; s.parse().unwrap()])
        .collect::<Vec<_>>();
    assert_eq!(
        (
            profiles.len(),
            originals.len(),
            windows.len(),
            summaries.len()
        ),
        (9, 5, 7, 3)
    );
    let mut results = rows("result");
    let mut counts = [0; 7];
    for (i, p) in profiles.into_iter().enumerate() {
        for (j, source) in originals.iter().enumerate() {
            let prior = preview_fold(p.request(source), p.layers()).unwrap();
            let entered = prior.keep_from() > 0;
            for (k, reply) in windows.iter().enumerate() {
                let expected = results.next().unwrap();
                assert_eq!(expected.len(), 7);
                assert_eq!(expected[1], i.to_string());
                assert_eq!(expected[2], j.to_string());
                assert_eq!(expected[3], k.to_string());
                let current = reply.as_deref().unwrap_or(source);
                let observed_rows = if entered { Value(current) } else { Unread };
                let earlier = preview_window(p.request(source), p.layers(), observed_rows).unwrap();
                for (s, summary) in summaries.iter().enumerate() {
                    let trace = if entered {
                        observed(current, Value(summary))
                    } else {
                        Unread
                    };
                    let output = p.run(source, trace).unwrap();
                    assert!(output.window == earlier && output.window.before == prior);
                    assert_eq!(describe(output), expected[4 + s], "{i}:{j}:{k}:{s}");
                    counts[0] += 1;
                    counts[1] += usize::from(entered);
                    counts[2] += usize::from(output.impact.is_none());
                    if let Some(v) = output.impact {
                        counts[3] += usize::from(v.changed_rows > 0);
                        counts[4] += usize::from(v.shortened_rows > 0);
                        counts[5] += usize::from(v.omitted_image_rows > 0);
                        counts[6] +=
                            usize::from(v.shortened_rows + v.omitted_image_rows > v.changed_rows);
                    }
                }
            }
        }
    }
    assert!(results.next().is_none());
    assert_eq!(counts, [945, 420, 105, 199, 182, 130, 107]);
    assert_eq!(DATA.lines().last(), Some("total\t945"));
}

#[test]
fn a_returned_summary_must_be_observed_even_when_rows_are_identical_or_empty() {
    let original = select(&corpus(), "8,5,2");
    for after in [&[][..], original.as_slice()] {
        for (summary, error) in [
            (Unread, RetainedStop::SummaryUnread),
            (Failed, RetainedStop::SummaryFailed),
            (Cancelled, RetainedStop::SummaryCancelled),
        ] {
            assert_eq!(
                BASE.run(&original, observed(after, summary)).err(),
                Some(error)
            );
        }
        let explicit = BASE.run(&original, observed(after, Value(&[]))).unwrap();
        assert_eq!(explicit.impact.unwrap().summary_tokens, 0);
        assert_eq!(explicit.window.origin, WindowOrigin::ObservedReturn);
    }
}

#[test]
fn old_summary_is_replaced_but_recall_charge_is_never_recomputed_from_a_new_map() {
    let source = select(&corpus(), "8,5,2");
    let fresh = [user(7000, 2)];
    let a = BASE.run(&source, observed(&fresh, Value(&[]))).unwrap();
    let b = BASE
        .run(&source, observed(&fresh, Value(&[115; 2000])))
        .unwrap();
    assert!(a.window == b.window);
    assert_eq!(a.window.before.recall_tokens, 1);
    assert_eq!(a.window.before.system_tokens.unwrap().tokens, 533);
    let (a, b) = (a.impact.unwrap(), b.impact.unwrap());
    assert_eq!(
        (
            a.fitted_tokens,
            a.summary_tokens,
            a.overhead.tokens,
            a.limit.tokens
        ),
        (512, 0, 513, 341)
    );
    assert_eq!(
        (
            b.fitted_tokens,
            b.summary_tokens,
            b.overhead.tokens,
            b.limit.tokens
        ),
        (512, 800, 1313, -459)
    );
    assert_eq!(
        (a.changed_rows, a.shortened_rows, a.omitted_image_rows),
        (1, 1, 1)
    );
    assert_eq!(b.changed_rows, 0);
}

#[test]
fn stale_overlay_is_applied_before_user_accounting_not_to_the_original_history_again() {
    let p = Profile {
        budget: 11000,
        native: true,
        ..BASE
    };
    let source = select(&corpus(), "8,5,2");
    let fresh = select(&corpus(), "0,6,1,7,7,7,7");
    let original = fresh.clone();
    let result = p.run(&source, observed(&fresh, Value(&[]))).unwrap();
    assert_eq!(result.window.window_replacements, 1);
    let impact = result.impact.unwrap();
    assert_eq!(impact.changed_rows, 0);
    let wrong = truncate_oversized_user_messages_v0460(&fresh, impact.limit.tokens).unwrap();
    assert_eq!(wrong.changes().len(), 1);
    assert!(fresh == original);
}

#[test]
fn disabled_skips_the_entire_budget_step_and_prior_errors_win() {
    let history = select(&corpus(), "8,5,2");
    let disabled = Profile {
        enabled: false,
        ..BASE
    };
    assert!(disabled.run(&history, Unread).unwrap().impact.is_none());
    assert_eq!(
        disabled.run(&history, observed(&history, Cancelled)).err(),
        Some(RetainedStop::Window(WindowStop::UnexpectedObservation))
    );
    for (state, error) in [
        (Unread, WindowStop::Unread),
        (Failed, WindowStop::Failed),
        (Cancelled, WindowStop::Cancelled),
    ] {
        assert_eq!(
            BASE.run(&history, state).err(),
            Some(RetainedStop::Window(error))
        );
    }
    let layers = Layers {
        summary: Unread,
        ..LAYERS
    };
    assert_eq!(
        preview_retained(
            BASE.request(&history),
            layers,
            observed(&history, Cancelled)
        )
        .err(),
        Some(RetainedStop::Window(WindowStop::Prior(FoldStop::Unread(
            Layer::Summary
        ))))
    );
}

#[test]
fn explicit_reserve_wrap_is_visible_and_not_treated_as_a_positive_budget() {
    let source = select(&corpus(), "8,5,2");
    let p = Profile {
        budget: 2000,
        reserve: Some(i32::MIN),
        ..BASE
    };
    let output = p.run(&source, observed(&source, Value(&[]))).unwrap();
    let impact = output.impact.unwrap();
    assert!(impact.limit.arithmetic_wrapped);
    assert!(impact.limit.tokens < 0);
    assert_eq!(impact.changed_rows, 0);
}

#[test]
fn initial_window_without_a_cut_keeps_its_original_layer_and_returns_only_counts() {
    let output = {
        let source = vec![user(7000, 2)];
        let saved = source.clone();
        let result = BASE.run(&source, Unread).unwrap();
        assert!(saved == source);
        result
    };
    assert_eq!(output.window.origin, WindowOrigin::Initial);
    let impact = output.impact.unwrap();
    assert_eq!(impact.summary_tokens, 20);
    assert_eq!(impact.overhead, output.window.before.system_tokens.unwrap());
    assert_eq!(
        (
            impact.changed_rows,
            impact.shortened_rows,
            impact.omitted_image_rows
        ),
        (1, 1, 1)
    );
}
