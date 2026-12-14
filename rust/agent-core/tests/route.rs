use sha2::{Digest, Sha256};
use tianxuan_agent_core::{
    context::pre_fold,
    message::{projector::ToolCallMode, *},
    session::{
        assembler::{
            prepare_assembly, InputError, ModelSlice, Observation, PreferenceReads, Setting,
        },
        route::{
            classify_input_v0460 as classify, route_prepared,
            InputRoute::{self, *},
            LegacyBranch,
        },
    },
    tool::Tool,
};

const FIXTURE: &str = include_str!("fixtures/route.tsv");
fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    FIXTURE
        .lines()
        .filter(move |s| s.starts_with(kind) && s.as_bytes().get(kind.len()) == Some(&b'\t'))
        .map(|line| line.split('\t').collect())
        .collect::<Vec<Vec<_>>>()
        .into_iter()
}
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn user(text: &str, images: usize) -> HarnessMessage {
    UserMessage {
        image_urls: vec![String::new(); images],
        ..UserMessage::new("same".into(), 10, text.into())
    }
    .into()
}
fn corpus() -> Vec<HarnessMessage> {
    let sample = vec![
        user("", 0),
        user("\u{3000}\u{1c}", 0),
        user("ordinary", 0),
        user("", 1),
        user("@kb:#doc question", 0),
        user("\u{a0}@kb:", 0),
        user("@kb:\"", 1),
        user("\r\n@kb:#doc question", 2),
        user("prefix @kb:", 0),
        AssistantText::new("same".into(), 90, "@kb:".into()).into(),
        ToolCall::new(
            "same".into(),
            91,
            Tool::Read,
            ToolArguments::from_kotlin_object(r#"{"literal":"@kb:"}"#.into()).unwrap(),
        )
        .into(),
        ToolResult {
            image_data_url: Some("fixture:".into()),
            ..ToolResult::new("same".into(), 92, "same".into(), true, "@kb:".into())
        }
        .into(),
        SkillSuggestion::new(
            "same".into(),
            93,
            "a".into(),
            "s".into(),
            "d".into(),
            "@kb:".into(),
        )
        .into(),
        CapabilityEvent::new("same".into(), 94, Kind::Mcp, "@kb:".into()).into(),
        ModelSwitchEvent::new("same".into(), 95, "@kb:".into(), 10).into(),
    ];
    let mut records = rows("sample");
    for (i, m) in sample.iter().enumerate() {
        let row = records.next().unwrap();
        assert_eq!(row[1], i.to_string());
        assert_eq!(row[2], m.serial_type());
        if let HarnessMessage::UserMessage(m) = m {
            assert_eq!(row[3], hash(&m.text));
            assert_eq!(row[4], m.image_urls.len().to_string());
        } else {
            assert_eq!(row[3..], ["-", "-"]);
        }
    }
    assert!(records.next().is_none());
    sample
}

fn sequence(group: &str) -> Vec<u8> {
    let mut all = Vec::new();
    for row in rows("row").filter(|r| r[1] == group) {
        assert_eq!(row[2], all.len().to_string());
        all.extend_from_slice(row[3].as_bytes());
    }
    let totals = rows("totals").find(|r| r[1] == group).unwrap();
    assert_eq!(totals[2], all.len().to_string());
    let counts = b"ENBOKI".map(|c| all.iter().filter(|&&v| v == c).count().to_string());
    assert_eq!(totals[3], counts.join(","));
    all
}
fn compare(code: u8, route: InputRoute, index: usize) {
    let (expected, branch) = match code {
        b'E' => (EmptyHistory, LegacyBranch::Continue),
        b'N' => (NoUserMessage, LegacyBranch::Continue),
        b'B' => (BlankUser, LegacyBranch::Continue),
        b'O' => (Ordinary, LegacyBranch::Continue),
        b'K' => (KnowledgeRequested, LegacyBranch::Knowledge),
        b'I' => (KnowledgeImageConflict, LegacyBranch::RejectImages),
        _ => unreachable!(),
    };
    assert_eq!(route, expected, "index {index}");
    assert_eq!(route.legacy_branch(), branch, "index {index}");
}

#[test]
fn every_ordered_history_of_up_to_four_rows_matches_the_pinned_jvm_branch() {
    let sample = corpus();
    assert_eq!(sample.len(), 15);
    let expected = sequence("ordered");
    let ready = prepare_assembly(
        ModelSlice::new("fixture", "unlisted"),
        PreferenceReads::values(true, 100, 128000),
    );
    let mut index = 0;
    for n in 0..=4 {
        let mut input = vec![sample[0].clone(); n];
        for mut value in 0..sample.len().pow(n as u32) {
            for slot in input.iter_mut().rev() {
                slot.clone_from(&sample[value % sample.len()]);
                value /= sample.len();
            }
            let selected = route_prepared(ready, &input).unwrap();
            compare(expected[index], selected.route(), index);
            assert_eq!(selected.ordinary().is_some(), expected[index] == b'O');
            index += 1;
        }
    }
    assert_eq!((index, expected.len()), (54241, 54241));
}

#[test]
fn all_unicode_scalars_match_the_original_single_character_prefix_probe() {
    let mut input = [user("", 0)];
    let mut accepted = vec![];
    let mut checked = 0;
    for c in (0..=0x10ffff).filter_map(char::from_u32) {
        let HarnessMessage::UserMessage(m) = &mut input[0] else {
            unreachable!()
        };
        m.text.clear();
        m.text.push(c);
        m.text.push_str("@kb:");
        match classify(&input) {
            KnowledgeRequested => accepted.push((c as u32).to_string()),
            Ordinary => {}
            _ => unreachable!(),
        }
        checked += 1;
    }
    assert_eq!((checked, accepted.len()), (1112064, 28));
    assert_eq!(rows("leading").next().unwrap()[1], accepted.join(","));
}

#[test]
fn prefix_marker_suffix_and_image_grid_keeps_malformed_markers_on_the_separate_route() {
    let prefixes = [
        "",
        " ",
        "\t\n",
        "\u{a0}",
        "\u{1c}\u{1d}\u{1e}\u{1f}",
        "\u{85}",
        "\u{200b}",
        "\u{feff}",
        "a",
        "x ",
        "\u{3000}\u{2002}",
        "💭",
    ];
    let markers = [
        "@kb:", "@Kb:", "@KB:", "@kb", "@kb：", "＠kb:", "@@kb:", "\n@kb:", "",
    ];
    let tails = ["", "#x question", "\"", "@kb:", " \n", "💭"];
    let axes = [
        ("prefix", prefixes.as_slice()),
        ("marker", markers.as_slice()),
        ("tail", tails.as_slice()),
    ];
    for (name, axis) in axes {
        let saved = rows("axis").find(|r| r[1] == name).unwrap();
        assert_eq!(
            saved[2],
            axis.iter().map(|v| hash(v)).collect::<Vec<_>>().join(",")
        );
    }
    let answers = sequence("grid");
    let mut index = 0;
    for p in prefixes {
        for m in markers {
            for s in tails {
                for count in 0..=2 {
                    let text = format!("{p}{m}{s}");
                    compare(answers[index], classify(&[user(&text, count)]), index);
                    index += 1;
                }
            }
        }
    }
    assert_eq!((index, answers.len()), (1944, 1944));
}

#[test]
fn actual_preparation_flows_into_ordinary_only_then_into_real_pre_fold_selection() {
    let metadata = ModelSlice::new("fixture", "unlisted");
    let preferences = PreferenceReads::values(true, 100, 1);
    let sample = corpus();
    let ordinary = [
        sample[7].clone(),
        sample[9].clone(),
        sample[2].clone(),
        sample[11].clone(),
    ];
    let before = ordinary.clone();
    let selected = route_prepared(prepare_assembly(metadata, preferences), &ordinary).unwrap();
    let checked = selected.ordinary().unwrap();
    let result = pre_fold::plan_v0460(&ordinary, checked.pre_fold, &[], &[], &[]);
    assert_eq!(selected.route(), Ordinary);
    assert_eq!(result.keep_from(), 2);
    assert!(ordinary == before);
    for (index, route) in [
        (0, BlankUser),
        (1, BlankUser),
        (4, KnowledgeRequested),
        (5, KnowledgeRequested),
        (6, KnowledgeImageConflict),
        (7, KnowledgeImageConflict),
        (9, NoUserMessage),
        (10, NoUserMessage),
        (11, NoUserMessage),
    ] {
        let selected = route_prepared(
            prepare_assembly(metadata, preferences),
            &sample[index..index + 1],
        )
        .unwrap();
        assert_eq!(selected.route(), route);
        assert!(selected.ordinary().is_none());
    }
}

#[test]
fn prior_cancellation_and_unread_errors_win_before_any_routing() {
    let model = ModelSlice::new("fixture", "unlisted");
    let values = PreferenceReads::values(true, 100, 1);
    for (prefs, error) in [
        (
            PreferenceReads {
                compaction_enabled: Observation::Cancelled,
                ..values
            },
            InputError::Cancelled(Setting::CompactionEnabled),
        ),
        (
            PreferenceReads {
                folding_ratio_percent: Observation::Unread,
                ..values
            },
            InputError::Unread(Setting::FoldingRatioPercent),
        ),
        (
            PreferenceReads {
                context_budget_tokens: Observation::Cancelled,
                ..values
            },
            InputError::Cancelled(Setting::ContextBudgetTokens),
        ),
    ] {
        let previous = prepare_assembly(model, prefs);
        assert_eq!(route_prepared(previous, &[]).err(), Some(error));
        for sample in corpus() {
            assert_eq!(route_prepared(previous, &[sample]).err(), Some(error));
        }
    }
}

#[test]
fn explicit_reference_never_falls_back_to_ordinary_or_inherits_a_mode() {
    for enabled in [true, false] {
        for tool_call_mode in [
            ToolCallMode::Native,
            ToolCallMode::JsonText,
            ToolCallMode::Disabled,
        ] {
            for pure_chat_mode in [true, false] {
                let model = ModelSlice {
                    tool_call_mode,
                    pure_chat_mode,
                    vision_enabled: false,
                    ..ModelSlice::new("fixture", "unlisted")
                };
                let ready = prepare_assembly(model, PreferenceReads::values(enabled, 100, 10000));
                for text in ["@kb:", "@kb:\"", "@kb: @kb:", " \t@kb:#doc question"] {
                    for count in [0, 1] {
                        let selected = route_prepared(ready, &[user(text, count)]).unwrap();
                        let expected = if count == 0 {
                            KnowledgeRequested
                        } else {
                            KnowledgeImageConflict
                        };
                        assert_eq!(selected.route(), expected);
                        assert!(selected.ordinary().is_none());
                    }
                }
            }
        }
    }
}

#[test]
fn only_the_last_typed_user_counts_even_when_ids_and_timestamps_collide() {
    let s = corpus();
    let mut input = vec![s[6].clone(), s[4].clone()];
    input.extend_from_slice(&s[9..]);
    assert_eq!(classify(&input), KnowledgeRequested);
    input.push(user("", 1));
    assert_eq!(classify(&input), Ordinary);
    input.push(user("", 0));
    assert_eq!(classify(&input), BlankUser);
    assert_eq!(classify(&s[9..]), NoUserMessage);
    assert_eq!(classify(&[]), EmptyHistory);
}
