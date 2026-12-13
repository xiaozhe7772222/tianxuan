//! Offline synthetic R43–R51 probe. A case ID is the only input.
//! No external data, dispatch, persistence, ABI or bridge.
#![forbid(unsafe_code)]
use std::{ffi::OsString, process::ExitCode};
use tianxuan_agent_core::{
    message::{projector::ToolCallMode, AssistantText, HarnessMessage, UserMessage},
    session::{
        assembler::{
            InputError, ModelSlice,
            Observation::{Cancelled, Unread, Value},
            PreferenceReads, Setting,
        },
        fold::{FoldStop, Layer, Layers},
        no_media::NoMediaStop,
        ordinary::{IntentObservations, OrdinaryInput, Stop},
        payload::{preview_payload, PayloadPreview},
        recall::{RecallError, RecallObservations, Stage},
        retained::{RetainedStop, ReturnedWindow},
        route::InputRoute,
        window::WindowStop,
    },
};

// Ordered by first failing stage. Earlier cases also have later faults,
// so bypassing a gate changes the observed diagnostic rather than passing.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Case {
    Settings,
    Route,
    Recall,
    Intent,
    Layer,
    Window,
    Summary,
    Media,
    Complete,
}

fn select(mut args: impl Iterator<Item = OsString>) -> Option<Case> {
    let one = args.next()?;
    if args.next().is_some() {
        return None;
    }
    Some(match one.to_str()? {
        "43" => Case::Settings,
        "44" => Case::Route,
        "45" => Case::Recall,
        "46" => Case::Intent,
        "47" => Case::Layer,
        "48" => Case::Window,
        "49" => Case::Summary,
        "50" => Case::Media,
        "51" => Case::Complete,
        _ => return None,
    })
}

fn probe(case: Case) -> Result<PayloadPreview, NoMediaStop> {
    let first = UserMessage::new("u".into(), 1, "x".into());
    let middle = AssistantText::new("a".into(), 2, "y".into());
    let last = UserMessage::new(
        "v".into(),
        3,
        if case <= Case::Route {
            "@kb:".into()
        } else {
            "z".repeat(7000)
        },
    );
    let history: [HarnessMessage; 3] = [first.into(), middle.clone().into(), last.clone().into()];
    let mut preferences = PreferenceReads::values(true, 100, 854);
    if case == Case::Settings {
        preferences.compaction_enabled = Cancelled;
    }
    let input = OrdinaryInput {
        model: ModelSlice {
            tool_call_mode: ToolCallMode::Disabled,
            compaction_reserve_tokens: Some(0),
            vision_enabled: false,
            ..ModelSlice::new("fixture", "unlisted")
        },
        preferences,
        messages: &history,
        recall: if case <= Case::Recall {
            RecallObservations {
                latest_key_present: Value(false),
                selector: Cancelled,
                append: Unread,
            }
        } else {
            RecallObservations {
                latest_key_present: Value(true),
                ..RecallObservations::UNREAD
            }
        },
        intent: IntentObservations {
            session: (case > Case::Intent).then_some("plan"),
            global: Unread,
        },
    };
    let layers = Layers {
        raw_system: if case <= Case::Layer {
            Unread
        } else {
            Value(&[])
        },
        ordered_recall: Value(&[""]),
        summary: Value(&[]),
    };
    // Explicit synthetic observation, not the result of a real operation
    // or a window inferred from the fold index.
    let mut observed = last;
    if case <= Case::Media {
        observed.image_urls.push(String::new());
    }
    let after = [middle.into(), observed.into()];
    let returned = if case <= Case::Window {
        Unread
    } else {
        Value(ReturnedWindow {
            rows: &after,
            summary: if case == Case::Summary {
                Cancelled
            } else {
                Value(&[])
            },
        })
    };
    preview_payload(input, layers, returned)
}

fn reason(error: NoMediaStop) -> &'static str {
    let prior = match error {
        NoMediaStop::MediaNotHandled => return "stop:r50:media",
        NoMediaStop::Earlier(RetainedStop::SummaryCancelled) => {
            return "stop:r49:summary-cancelled"
        }
        NoMediaStop::Earlier(RetainedStop::Window(WindowStop::Unread)) => {
            return "stop:r48:window-unread"
        }
        NoMediaStop::Earlier(RetainedStop::Window(WindowStop::Prior(p))) => p,
        _ => return "stop:unexpected",
    };
    match prior {
        FoldStop::Unread(Layer::RawSystem) => "stop:r47:system-unread",
        FoldStop::Earlier(Stop::GlobalUnread) => "stop:r46:intent-unread",
        FoldStop::Earlier(Stop::Earlier(RecallError::Cancelled(Stage::Selector))) => {
            "stop:r45:selector-cancelled"
        }
        FoldStop::Earlier(Stop::Earlier(RecallError::NotOrdinary(
            InputRoute::KnowledgeRequested,
        ))) => "stop:r44:knowledge",
        FoldStop::Earlier(Stop::Earlier(RecallError::Preparation(InputError::Cancelled(
            Setting::CompactionEnabled,
        )))) => "stop:r43:settings-cancelled",
        _ => "stop:unexpected",
    }
}

// Never derive the output from the case number or format a raw error.
fn diagnostic(args: impl Iterator<Item = OsString>) -> (u8, String) {
    let Some(case) = select(args) else {
        return (2, "invalid-id".into());
    };
    let preview = match probe(case) {
        Err(stop) => return (1, reason(stop).into()),
        Ok(preview) => preview,
    };
    let prior = preview.before.retained();
    match (
        prior.impact,
        preview.final_size,
        preview.estimated_overrun(),
    ) {
        (Some(impact), Some(size), Some(false)) => (
            0,
            format!(
                "ok:r51 keep={} rows={} shortened={} est_bytes={}",
                prior.window.before.keep_from(),
                prior.window.window_rows,
                impact.shortened_rows,
                size.bytes
            ),
        ),
        _ => (1, "stop:estimate".into()),
    }
}

fn main() -> ExitCode {
    let (code, line) = diagnostic(std::env::args_os().skip(1));
    println!("{line}");
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tianxuan_agent_core::session::{
        assembler::Origin, ordinary::IntentTag, recall::Disposition, window::WindowOrigin,
    };

    fn cli(args: &[&str]) -> (u8, String) {
        diagnostic(args.iter().map(OsString::from))
    }

    #[test]
    fn the_first_fault_reaches_the_single_exit_without_a_budget_or_history() {
        for (id, line) in [
            ("43", "stop:r43:settings-cancelled"),
            ("44", "stop:r44:knowledge"),
            ("45", "stop:r45:selector-cancelled"),
            ("46", "stop:r46:intent-unread"),
            ("47", "stop:r47:system-unread"),
            ("48", "stop:r48:window-unread"),
            ("49", "stop:r49:summary-cancelled"),
            ("50", "stop:r50:media"),
        ] {
            assert_eq!(cli(&[id]), (1, line.into()));
        }
    }

    #[test]
    fn the_complete_case_crosses_the_observed_window_and_preserves_numeric_diagnostics() {
        let result = probe(Case::Complete).unwrap();
        let prior = result.before.retained();
        let window = prior.window;
        let ordinary = window.before.ordinary;
        assert_eq!(
            ordinary.prepared().origins.compaction_enabled,
            Origin::Observed
        );
        assert_eq!(ordinary.recall(), Disposition::ExistingKey);
        assert_eq!(ordinary.intent(), IntentTag::SessionPlan);
        assert_eq!(window.origin, WindowOrigin::ObservedReturn);
        assert_eq!(window.replay_prefix_rows, Some(1));
        assert_eq!(prior.impact.unwrap().shortened_rows, 1);
        assert_eq!(result.changed_rows, 0);
        assert_eq!(result.estimated_overrun(), Some(false));
        assert_eq!(
            cli(&["51"]),
            (0, "ok:r51 keep=1 rows=2 shortened=1 est_bytes=1530".into())
        );
    }

    #[test]
    fn only_one_exact_ascii_id_is_accepted() {
        for args in [
            &[][..],
            &[""],
            &["42"],
            &["52"],
            &["+51"],
            &["051"],
            &["51 "],
            &["51\n"],
            &["５１"],
            &["51", "unexpected"],
        ] {
            assert_eq!(cli(args), (2, "invalid-id".into()));
        }
    }
}
