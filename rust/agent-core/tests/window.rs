#[path = "support/stale.rs"]
mod support;
use tianxuan_agent_core::{
    message::{projector::ToolCallMode, HarnessMessage, UserMessage},
    session::{
        assembler::{
            ModelSlice,
            Observation::{self, Cancelled, Failed, Unread, Value},
            PreferenceReads,
        },
        fold::{preview_fold, FoldStop, Layer, Layers},
        ordinary::{IntentObservations, OrdinaryInput, Stop},
        recall::{RecallError, RecallObservations},
        route::InputRoute,
        window::{
            preview_window,
            WindowOrigin::{Initial, ObservedReturn},
            WindowPreview, WindowStop,
        },
    },
};
const DATA: &str = include_str!("fixtures/window.tsv");
const RAW: [u16; 1283] = [120; 1283];
const LAYERS: Layers<'static> = Layers {
    raw_system: Value(&RAW),
    summary: Value(&[122]),
    ordered_recall: Value(&["a", "b"]),
};
const TINY: Profile = Profile {
    budget: 1,
    enabled: true,
    mode: ToolCallMode::Disabled,
    pure: false,
    vision: true,
    keep: None,
};
#[derive(Clone, Copy)]
struct Profile {
    budget: i32,
    enabled: bool,
    mode: ToolCallMode,
    pure: bool,
    vision: bool,
    keep: Option<i32>,
}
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
    fn request(self, source: &[HarnessMessage]) -> OrdinaryInput<'_> {
        let model = ModelSlice {
            pure_chat_mode: self.pure,
            tool_call_mode: self.mode,
            vision_enabled: self.vision,
            compaction_keep_recent_tokens: self.keep,
            compaction_reserve_tokens: Some(0),
            ..ModelSlice::new("fixture", "unlisted")
        };
        let mut recall = RecallObservations::UNREAD;
        if !self.pure {
            recall.latest_key_present = Value(true);
        }
        OrdinaryInput {
            model,
            preferences: PreferenceReads::values(self.enabled, 100, self.budget),
            messages: source,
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
        observed: Observation<&[HarnessMessage]>,
    ) -> Result<WindowPreview, WindowStop> {
        preview_window(self.request(source), self.layers(), observed)
    }
}
fn rows(tag: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    DATA.lines()
        .map(|line| line.split('\t').collect::<Vec<_>>())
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
                mode: match r[4] {
                    "NATIVE" => ToolCallMode::Native,
                    "JSON_TEXT" => ToolCallMode::JsonText,
                    "DISABLED" => ToolCallMode::Disabled,
                    _ => unreachable!(),
                },
                pure: r[5].parse().unwrap(),
                vision: r[6].parse().unwrap(),
                keep: serde_json::from_str(r[7]).unwrap(),
            }
        })
        .collect()
}
fn select(sample: &[HarnessMessage], indices: &str) -> Vec<HarnessMessage> {
    let ids = indices
        .split(',')
        .filter(|&v| v != "-")
        .map(|v| v.parse().unwrap())
        .collect::<Vec<_>>();
    support::select(sample, &ids)
}
fn fixture_observation<'a>(
    entered: bool,
    code: &str,
    original: &'a [HarnessMessage],
    reply: &'a [HarnessMessage],
) -> Observation<&'a [HarnessMessage]> {
    if !entered {
        return Unread;
    }
    match code {
        "S" => Value(original),
        "R" => Value(reply),
        "F" => Failed,
        "C" => Cancelled,
        _ => unreachable!(),
    }
}

#[test]
fn all_720_jvm_traces_distinguish_skip_observed_return_failure_and_cancel() {
    let sample = support::corpus();
    let profiles = profiles();
    let histories = rows("history")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            select(&sample, r[2])
        })
        .collect::<Vec<_>>();
    let replies = rows("reply")
        .enumerate()
        .map(|(i, r)| {
            assert_eq!(r[1], i.to_string());
            (r[2], select(&sample, r[3]))
        })
        .collect::<Vec<_>>();
    assert_eq!((profiles.len(), histories.len(), replies.len()), (9, 8, 10));
    let mut lines = rows("result");
    let mut counts = [0; 4];
    for (i, profile) in profiles.into_iter().enumerate() {
        for (j, source) in histories.iter().enumerate() {
            let expected = lines.next().unwrap();
            assert_eq!(expected.len(), 3 + replies.len());
            assert_eq!(expected[1], i.to_string());
            assert_eq!(expected[2], j.to_string());
            let prior = preview_fold(profile.request(source), profile.layers()).unwrap();
            let keep = prior.keep_from();
            let changes = prior.replacement_count;
            let before = source.clone();
            for (k, (code, reply)) in replies.iter().enumerate() {
                let original_reply = reply.clone();
                let observed = fixture_observation(keep > 0, code, source, reply);
                let actual = match profile.run(source, observed) {
                    Ok(output) => {
                        assert!(output.before == prior);
                        let prefix = output
                            .replay_prefix_rows
                            .map_or("-1".to_owned(), |v| v.to_string());
                        let tag = match output.origin {
                            Initial => {
                                counts[0] += 1;
                                "I"
                            }
                            ObservedReturn => {
                                counts[1] += 1;
                                "R"
                            }
                        };
                        format!(
                            "{tag}:{keep}:{changes}:{prefix}:{}:{}",
                            output.window_rows, output.window_replacements
                        )
                    }
                    // No output on error. Compare JVM's argument trace with
                    // the independent R47 input calculation in the test only.
                    Err(WindowStop::Failed) => {
                        counts[2] += 1;
                        format!("F:{keep}:{changes}:{keep}:-1:-1")
                    }
                    Err(WindowStop::Cancelled) => {
                        counts[3] += 1;
                        format!("C:{keep}:{changes}:{keep}:-1:-1")
                    }
                    Err(err) => panic!("unexpected gate result {err:?}"),
                };
                assert_eq!(actual, expected[k + 3], "profile {i}, input {j}, reply {k}");
                assert!(source == &before && reply == &original_reply);
            }
        }
    }
    assert!(lines.next().is_none());
    assert_eq!(counts, [360, 288, 36, 36]);
    assert_eq!(DATA.lines().last(), Some("total\t720\tIRFC\t360,288,36,36"));
}

#[test]
fn a_positive_cut_requires_the_observation_and_never_invents_a_suffix() {
    let sample = support::corpus();
    let history = select(&sample, "0,1,0");
    for (observation, expected) in [
        (Unread, WindowStop::Unread),
        (Failed, WindowStop::Failed),
        (Cancelled, WindowStop::Cancelled),
    ] {
        assert_eq!(TINY.run(&history, observation).err(), Some(expected));
    }
    let expanded = select(&sample, "0,2,4,13,15,0,16,18,19,20,21,22,23,24,0,1");
    for returned in [
        &[][..],
        &history[..1],
        history.as_slice(),
        expanded.as_slice(),
    ] {
        let result = TINY.run(&history, Value(returned)).unwrap();
        assert_eq!(result.origin, ObservedReturn);
        assert_eq!(result.before.keep_from(), 2);
        assert_eq!(result.replay_prefix_rows, Some(2));
        assert_eq!(result.window_rows, returned.len());
        assert_eq!(
            result.window_replacements,
            support::project(returned, "on", 4).replacements().len()
        );
    }
}

#[test]
fn fitting_or_disabled_keeps_the_initial_projection_and_forbids_a_spurious_return() {
    let sample = support::corpus();
    let source = select(&sample, "0,6,12,18,19,20,21,0");
    for profile in [
        Profile {
            budget: 1700,
            ..TINY
        },
        Profile {
            enabled: false,
            ..TINY
        },
    ] {
        let result = profile.run(&source, Unread).unwrap();
        assert_eq!(result.origin, Initial);
        assert_eq!(result.before.keep_from(), 0);
        assert_eq!(result.replay_prefix_rows, None);
        assert_eq!(result.window_rows, source.len());
        assert_eq!(result.window_replacements, usize::from(profile.enabled));
        for later in [Value(&[][..]), Value(source.as_slice()), Failed, Cancelled] {
            assert_eq!(
                profile.run(&source, later).err(),
                Some(WindowStop::UnexpectedObservation)
            );
        }
    }
}

#[test]
fn replay_uses_returned_call_details_and_protected_ids_not_the_initial_ones() {
    let sample = support::corpus();
    let read = select(&sample, "0,2,12,18,19,20,21,0");
    let write = select(&sample, "0,6,12,18,19,20,21,0");
    let a = TINY.run(&read, Value(&write)).unwrap();
    let b = TINY.run(&write, Value(&read)).unwrap();
    assert_eq!((a.before.replacement_count, a.window_replacements), (0, 1));
    assert_eq!((b.before.replacement_count, b.window_replacements), (1, 0));
    // The duplicate result ID on a later row protects its older instance.
    // Keep the displaced result under its own threshold.
    let prior = select(&sample, "0,6,12,11,19,20,21,0");
    let mut duplicate = prior.clone();
    duplicate.push(sample[12].clone());
    let result = TINY.run(&prior, Value(&duplicate)).unwrap();
    assert_eq!(
        (result.before.replacement_count, result.window_replacements),
        (1, 0)
    );
}

#[test]
fn already_observed_unmodified_rows_are_not_an_instruction_to_keep_the_old_count() {
    let sample = support::corpus();
    let source = select(&sample, "0,2,4,13,15,0,16,18,19,20,21,22,23,24,0");
    let full = TINY.run(&source, Value(&source)).unwrap();
    assert_eq!(full.origin, ObservedReturn);
    assert_eq!((full.window_rows, full.window_replacements), (15, 5));
    let no_user = select(&sample, "6,12,18,19,20,21");
    let updated = TINY.run(&source, Value(&no_user)).unwrap();
    assert_eq!((updated.window_rows, updated.window_replacements), (6, 0));
    assert!(full.before == updated.before);
}

#[test]
fn upstream_rejection_precedes_even_a_complete_return_slice() {
    let held = [HarnessMessage::from(UserMessage::new(
        "u".into(),
        1,
        "@kb:".into(),
    ))];
    let history = select(&support::corpus(), "0,1,0");
    assert_eq!(
        TINY.run(&held, Value(&history)).err(),
        Some(WindowStop::Prior(FoldStop::Earlier(Stop::Earlier(
            RecallError::NotOrdinary(InputRoute::KnowledgeRequested)
        ))))
    );
    let missing = Layers {
        ordered_recall: Unread,
        ..LAYERS
    };
    assert_eq!(
        preview_window(TINY.request(&history), missing, Value(&history)).err(),
        Some(WindowStop::Prior(FoldStop::Unread(Layer::OrderedRecall)))
    );
    let mut interrupted = TINY.request(&history);
    interrupted.intent = IntentObservations {
        session: None,
        global: Cancelled,
    };
    assert_eq!(
        preview_window(interrupted, LAYERS, Value(&history)).err(),
        Some(WindowStop::Prior(FoldStop::Earlier(Stop::GlobalCancelled)))
    );
}

#[test]
fn numeric_window_does_not_retain_original_or_returned_content() {
    let output = {
        let sample = support::corpus();
        let history = select(&sample, "0,1,0");
        let returned = select(&sample, "0,6,12,18,19,20,21,0");
        TINY.run(&history, Value(&returned)).unwrap()
    };
    assert_eq!(output.replay_prefix_rows, Some(2));
    assert_eq!(output.origin, ObservedReturn);
    assert_eq!((output.window_rows, output.window_replacements), (8, 1));
}
