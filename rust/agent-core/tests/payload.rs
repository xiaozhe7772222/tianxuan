use tianxuan_agent_core::{
    context::bytes::{
        estimate_harness_payload_bytes_v0460, ByteEstimate, REQUEST_BODY_HARD_LIMIT_BYTES as CAP,
    },
    message::{
        projector::ToolCallMode, AssistantText, HarnessMessage as Row, ToolArguments, ToolCall,
        ToolImageRef, ToolResult, UserMessage,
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
        payload::{preview_payload, PayloadPreview},
        recall::RecallObservations,
        retained::{RetainedStop, ReturnedWindow},
        window::{WindowOrigin, WindowStop},
    },
    tool::Tool,
};

const LAYERS: Layers<'static> = Layers {
    raw_system: Value(&[]),
    ordered_recall: Value(&[""]),
    summary: Value(&[]),
};
fn input(messages: &[Row], enabled: bool) -> OrdinaryInput<'_> {
    OrdinaryInput {
        model: ModelSlice {
            tool_call_mode: ToolCallMode::Disabled,
            compaction_reserve_tokens: Some(0),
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

fn observed<'a>(
    rows: &'a [Row],
    summary: Observation<&'a [u16]>,
) -> Observation<ReturnedWindow<'a>> {
    Value(ReturnedWindow { rows, summary })
}
fn row(tag: &str) -> Row {
    let cap = CAP as usize;
    let user = |text| UserMessage::new("u".into(), 1, text).into();
    let result =
        |len, id: &str| ToolResult::new(id.into(), 2, "c".into(), true, "y".repeat(len)).into();
    match tag {
        "u" => user("x".into()),
        "lead" => user("x".repeat(2200)),
        "giant" => user("x".repeat(7000)),
        "split" => user("x".to_owned() + &"😀".repeat(3500)),
        "pad" => user("p".repeat(cap - 64)),
        "high" => user("p".repeat(cap - 63)),
        "old" => result(9000, "old"),
        "recent" => result(1, "short"),
        "under" => result(cap - 130, "r"),
        "equal" => result(cap - 129, "r"),
        "over" => result(cap - 128, "r"),
        "edge" => result(7500, "r"),
        "stuck" => result(7501, "r"),
        "again" => result(9000, "r"),
        "near" => result(cap - 4500, "r"),
        "bulk" => result(cap, "r"),
        "short" | "longer" | "initial-detail" => {
            let args = ToolArguments::from_kotlin_object("{}".into()).unwrap();
            let mut call = ToolCall::new("c".into(), 3, Tool::Read, args);
            call.raw_tool_name = Some(tag.into());
            call.into()
        }
        "esc" => {
            let mut assistant = AssistantText::new("a".into(), 4, "\"\\\n中".into());
            assistant.reasoning = Some("\u{1}".into());
            assistant.into()
        }
        _ => panic!("unknown fixture tag"),
    }
}
fn source() -> [Row; 3] {
    [row("lead"), row("initial-detail"), row("u")]
}
fn bytes(estimate: Option<ByteEstimate>) -> String {
    estimate.map_or_else(
        || "-".into(),
        |e| {
            assert!(!e.arithmetic_wrapped);
            e.bytes.to_string()
        },
    )
}

#[test]
fn all_seventeen_pinned_a220_windows_match_the_actual_default_and_selected_call_details() {
    let mut table = include_str!("fixtures/session-payload.tsv").lines();
    assert_eq!(table.next().unwrap(), format!("limit\t{CAP}"));
    let mut counts = [0; 5];
    for line in table {
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 12);
        let selected = f[2]
            .split(',')
            .filter(|s| *s != "-")
            .map(row)
            .collect::<Vec<_>>();
        let summary = vec![115; f[3].parse().unwrap()];
        let initial = source();
        let (rows, enabled, returned) = match f[1] {
            "off" => (selected.as_slice(), false, Unread),
            "initial" => (selected.as_slice(), true, Unread),
            "return" => (
                initial.as_slice(),
                true,
                observed(&selected, Value(&summary)),
            ),
            _ => panic!("unknown fixture mode"),
        };
        let preview = preview_payload(input(rows, enabled), LAYERS, returned).unwrap();
        let before = preview.before.retained();
        let w = before.window;
        assert_eq!(preview.limit_bytes, CAP);
        assert_eq!(w.origin == WindowOrigin::ObservedReturn, f[1] == "return");
        assert_eq!(before.impact.is_some(), enabled);
        // Counterfactual raw size is test evidence only, never an input to A220.
        let raw = (!selected.is_empty()).then(|| estimate_harness_payload_bytes_v0460(&selected));
        let actual = [
            w.before.keep_from().to_string(),
            w.window_rows.to_string(),
            w.window_replacements.to_string(),
            before.impact.map_or(0, |v| v.shortened_rows).to_string(),
            bytes(raw),
            bytes(preview.initial),
            bytes(preview.final_size),
            preview.changed_rows.to_string(),
        ];
        assert_eq!(actual.as_slice(), &f[4..], "{}", f[0]);
        let overrun = preview.estimated_overrun();
        assert_eq!(overrun, preview.final_size.map(|v| v.bytes > CAP));
        counts[0] += 1;
        counts[1] += usize::from(f[1] == "return");
        counts[2] += usize::from(!enabled);
        counts[3] += preview.changed_rows;
        counts[4] += usize::from(overrun == Some(true));
        match f[0] {
            "protected" => {
                assert!(raw.unwrap().bytes > CAP);
                assert!(preview.initial.unwrap().bytes < CAP);
                assert_eq!(preview.shortening_steps, 0);
            }
            "no-candidate" | "edge" => {
                assert_eq!((preview.stalled_at, overrun), (None, Some(true)))
            }
            "stuck" => assert_eq!((preview.stalled_at, preview.shortening_steps), (Some(1), 0)),
            "again" => {
                assert_eq!(preview.stalled_at, Some(1));
                assert!(preview.shortening_steps > preview.changed_rows);
            }
            _ => assert_eq!(preview.stalled_at, None),
        }
    }
    assert_eq!(counts, [17, 8, 7, 5, 4]);
}

#[test]
fn empty_observed_return_skips_measurement_not_a_zero_or_a_success() {
    let source = source();
    let got = preview_payload(input(&source, true), LAYERS, observed(&[], Value(&[]))).unwrap();
    assert_eq!(
        (got.initial, got.final_size, got.estimated_overrun()),
        (None, None, None)
    );
    assert_eq!(
        (got.changed_rows, got.shortening_steps, got.stalled_at),
        (0, 0, None)
    );
    assert_eq!(
        preview_payload(input(&source, true), LAYERS, Unread).err(),
        Some(NoMediaStop::Earlier(RetainedStop::Window(
            WindowStop::Unread
        )))
    );
}

#[test]
fn missing_layers_or_cancelled_observations_never_reach_the_byte_estimate() {
    let initial = source();
    let after = [row("u")];
    for (summary, cause) in [
        (Unread, RetainedStop::SummaryUnread),
        (Failed, RetainedStop::SummaryFailed),
        (Cancelled, RetainedStop::SummaryCancelled),
    ] {
        let result = preview_payload(input(&initial, true), LAYERS, observed(&after, summary));
        assert_eq!(result.err(), Some(NoMediaStop::Earlier(cause)));
    }
    for (layers, cause) in [
        (
            Layers {
                raw_system: Cancelled,
                ..LAYERS
            },
            FoldStop::Cancelled(Layer::RawSystem),
        ),
        (
            Layers {
                summary: Unread,
                ..LAYERS
            },
            FoldStop::Unread(Layer::Summary),
        ),
        (
            Layers {
                ordered_recall: Failed,
                ..LAYERS
            },
            FoldStop::Failed(Layer::OrderedRecall),
        ),
    ] {
        let error = RetainedStop::Window(WindowStop::Prior(cause));
        assert_eq!(
            preview_payload(input(&initial, false), layers, Unread).err(),
            Some(NoMediaStop::Earlier(error))
        );
    }
}

#[test]
fn each_media_field_stops_before_a220_even_when_token_folding_is_off() {
    let mut user = UserMessage::new("u".into(), 1, "x".into());
    user.image_urls.push(String::new());
    let mut attached = ToolResult::new("t".into(), 2, "c".into(), true, String::new());
    let mut inline = attached.clone();
    attached
        .image_attachments
        .push(ToolImageRef::new(String::new(), String::new()));
    inline.image_data_url = Some(String::new());
    for item in [Row::from(user), attached.into(), inline.into()] {
        let initial = source();
        let media = [item, row("u")];
        for (request, reply) in [
            (input(&initial, true), observed(&media, Value(&[]))),
            (input(&media, false), Unread),
        ] {
            assert_eq!(
                preview_payload(request, LAYERS, reply).err(),
                Some(NoMediaStop::MediaNotHandled)
            );
        }
    }
}

#[test]
fn earlier_diagnostics_survive_both_sparse_overlays_without_borrowing_their_rows() {
    let output = {
        let initial = source();
        let after = [
            row("u"),
            row("old"),
            row("giant"),
            row("recent"),
            row("recent"),
            row("recent"),
            row("recent"),
        ];
        let saved = after.clone();
        let reply = observed(&after, Value(&[]));
        let prior = preview_no_media(input(&initial, true), LAYERS, reply).unwrap();
        let result = preview_payload(input(&initial, true), LAYERS, reply).unwrap();
        assert!(result.before == prior && after == saved);
        result
    };
    let before = output.before.retained();
    assert_eq!(before.window.window_replacements, 1);
    assert_eq!(before.impact.unwrap().changed_rows, 1);
    assert_eq!(output.changed_rows, 0);
    assert_eq!(output.initial.unwrap().bytes, 2142);
}

#[test]
fn neither_a_wrapped_total_nor_an_absent_estimate_produces_a_verdict() {
    let base: PayloadPreview = preview_payload(input(&[row("u")], false), LAYERS, Unread).unwrap();
    let wrapped = Some(ByteEstimate {
        bytes: i32::MIN,
        arithmetic_wrapped: true,
    });
    for untrusted in [wrapped, None] {
        let mut value = base;
        value.initial = untrusted;
        assert_eq!(value.estimated_overrun(), None);
        let mut value = base;
        value.final_size = untrusted;
        assert_eq!(value.estimated_overrun(), None);
    }
}
