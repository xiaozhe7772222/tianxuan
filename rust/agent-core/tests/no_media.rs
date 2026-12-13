use tianxuan_agent_core::{
    message::{
        projector::ToolCallMode, AssistantText, CapabilityEvent, HarnessMessage as Row, Kind,
        ModelSwitchEvent, SkillSuggestion, ToolArguments, ToolCall, ToolImageRef, ToolResult,
        UserMessage,
    },
    session::{
        assembler::{
            ModelSlice,
            Observation::{self, Cancelled, Failed, Unread, Value},
            PreferenceReads,
        },
        fold::{FoldStop, Layer, Layers},
        no_media::{preview_no_media, NoMediaStop},
        ordinary::{IntentObservations, OrdinaryInput},
        recall::RecallObservations,
        retained::{preview_retained, RetainedStop, ReturnedWindow},
        window::{WindowOrigin, WindowStop},
    },
    tool::Tool,
};

const LAYERS: Layers<'static> = Layers {
    raw_system: Value(&[]),
    ordered_recall: Value(&[""]),
    summary: Value(&[]),
};

fn input(messages: &[Row], enabled: bool, vision: bool) -> OrdinaryInput<'_> {
    OrdinaryInput {
        model: ModelSlice {
            tool_call_mode: ToolCallMode::Disabled,
            compaction_reserve_tokens: Some(0),
            vision_enabled: vision,
            ..ModelSlice::new("fixture", "unlisted")
        },
        preferences: PreferenceReads::values(enabled, 100, 854),
        messages,
        recall: RecallObservations {
            latest_key_present: Value(true),
            ..RecallObservations::UNREAD
        },
        intent: IntentObservations {
            session: Some("plan"),
            global: Unread,
        },
    }
}

fn observed(rows: &[Row]) -> Observation<ReturnedWindow<'_>> {
    Value(ReturnedWindow {
        rows,
        summary: Value(&[]),
    })
}

fn user(len: usize, references: usize) -> Row {
    UserMessage {
        image_urls: vec![String::new(); references],
        ..UserMessage::new("u".into(), 1, "x".repeat(len))
    }
    .into()
}
fn assistant() -> Row {
    AssistantText::new("a".into(), 2, "y".into()).into()
}
fn result() -> ToolResult {
    ToolResult::new("t".into(), 4, "c".into(), true, "r".into())
}
fn history() -> [Row; 3] {
    [user(2200, 0), assistant(), user(1, 0)]
}
fn sample() -> [Row; 7] {
    [
        user(1, 0),
        assistant(),
        ToolCall::new(
            "c".into(),
            3,
            Tool::Read,
            ToolArguments::from_kotlin_object("{}".into()).unwrap(),
        )
        .into(),
        result().into(),
        CapabilityEvent::new("e".into(), 5, Kind::Skill, "k".into()).into(),
        SkillSuggestion::new(
            "s".into(),
            6,
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        )
        .into(),
        ModelSwitchEvent::new("m".into(), 7, "n".into(), 128).into(),
    ]
}

#[test]
fn each_jvm_identity_case_keeps_r49_metadata_without_mutating_any_row() {
    let mut lines = include_str!("fixtures/no-media-identity.tsv").lines();
    let rows = sample();
    let tags = rows
        .iter()
        .map(Row::serial_type)
        .collect::<Vec<_>>()
        .join("\t");
    assert_eq!(lines.next().unwrap(), format!("types\t{tags}"));
    let source = history();
    let mut total = 0;
    for len in 0..=3 {
        let count = rows.len().pow(len);
        let mut positions = 0;
        for mut cursor in 0..count {
            let mut window = Vec::new();
            for _ in 0..len {
                window.push(rows[cursor % rows.len()].clone());
                cursor /= rows.len();
            }
            let saved = window.clone();
            let reply = observed(&window);
            let prior = preview_retained(input(&source, true, true), LAYERS, reply).unwrap();
            let identity = preview_no_media(input(&source, true, true), LAYERS, reply).unwrap();
            assert!(identity.retained() == &prior);
            assert_eq!(prior.window.origin, WindowOrigin::ObservedReturn);
            assert_eq!(prior.window.window_rows, saved.len());
            assert_eq!(prior.window.window_replacements, 0);
            assert_eq!(prior.impact.unwrap().changed_rows, 0);
            assert!(saved == window);
            positions += window.len();
            total += 1;
        }
        assert_eq!(
            lines.next().unwrap(),
            format!("length\t{len}\t{count}\t{positions}")
        );
    }
    assert!(lines.next().is_none());
    assert_eq!(total, 400);
}

#[test]
fn identity_starts_after_r49_not_before_its_user_projection() {
    let preview = {
        let rows = [user(7000, 0)];
        let original = rows.clone();
        let result = preview_no_media(input(&rows, true, false), LAYERS, Unread).unwrap();
        assert!(rows == original);
        result
    };
    let prior = preview.retained();
    assert_eq!(prior.window.origin, WindowOrigin::Initial);
    assert_eq!(prior.impact.unwrap().shortened_rows, 1);
    assert_eq!(prior.impact.unwrap().omitted_image_rows, 0);
}

#[test]
fn disabled_compaction_is_not_a_bypass_or_a_media_operation() {
    let rows = sample();
    let preview = preview_no_media(input(&rows, false, true), LAYERS, Unread).unwrap();
    assert_eq!(preview.retained().window.window_rows, 7);
    assert!(preview.retained().impact.is_none());
    let source = [user(1, 1), assistant(), user(1, 0)];
    assert_eq!(
        preview_no_media(input(&source, false, false), LAYERS, Unread).err(),
        Some(NoMediaStop::MediaNotHandled)
    );
}

#[test]
fn every_typed_media_field_in_either_snapshot_stops_even_when_empty_or_vision_is_off() {
    let source = history();
    for flags in 1..=7 {
        let mut tool = result();
        if flags & 2 != 0 {
            tool.image_attachments
                .push(ToolImageRef::new(String::new(), String::new()));
        }
        if flags & 4 != 0 {
            tool.image_data_url = Some(String::new());
        }
        let rows = [user(2200, flags & 1), tool.into(), user(1, 0)];
        for vision in [false, true] {
            for (initial, reply) in [(&source, &rows), (&rows, &source)] {
                assert_eq!(
                    preview_no_media(input(initial, true, vision), LAYERS, observed(reply)).err(),
                    Some(NoMediaStop::MediaNotHandled)
                );
            }
        }
    }
}

#[test]
fn earlier_omission_does_not_certify_media_free_input() {
    let source = [user(7000, 2)];
    let earlier = preview_retained(input(&source, true, true), LAYERS, Unread).unwrap();
    assert_eq!(earlier.impact.unwrap().omitted_image_rows, 1);
    assert_eq!(
        preview_no_media(input(&source, true, true), LAYERS, Unread).err(),
        Some(NoMediaStop::MediaNotHandled)
    );
}

#[test]
fn no_media_diagnosis_must_not_mask_earlier_stops() {
    let source = history();
    let rows = [user(1, 1)];
    for (summary, reason) in [
        (Unread, RetainedStop::SummaryUnread),
        (Failed, RetainedStop::SummaryFailed),
        (Cancelled, RetainedStop::SummaryCancelled),
    ] {
        let reply = Value(ReturnedWindow {
            rows: &rows,
            summary,
        });
        assert_eq!(
            preview_no_media(input(&source, true, true), LAYERS, reply).err(),
            Some(NoMediaStop::Earlier(reason))
        );
    }
    let earlier = RetainedStop::Window(WindowStop::Prior(FoldStop::Cancelled(Layer::RawSystem)));
    assert_eq!(
        preview_no_media(
            input(&rows, true, true),
            Layers {
                raw_system: Cancelled,
                ..LAYERS
            },
            Unread
        )
        .err(),
        Some(NoMediaStop::Earlier(earlier))
    );
    assert_eq!(
        preview_no_media(input(&source, false, true), LAYERS, observed(&rows)).err(),
        Some(NoMediaStop::Earlier(RetainedStop::Window(
            WindowStop::UnexpectedObservation
        )))
    );
}
