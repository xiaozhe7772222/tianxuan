use sha2::{Digest, Sha256};
use std::fmt::Write;
use tianxuan_agent_core::{
    message::{
        AssistantText, CapabilityEvent, HarnessMessage, Kind, ModelSwitchEvent, SkillSuggestion,
        ToolArguments, ToolCall, ToolResult, UserMessage,
    },
    session::{
        assembler::Observation,
        chat::{project_flat, FlatChat, Phase, Role, Row, Snapshot, Stop},
    },
    tool::Tool,
};

const FIXTURE: &str = include_str!("fixtures/chat.tsv");
const WAITS: [&str; 6] = ["", "a", "b", "c", "aac", "x"];

fn call(id: &str, tool: Tool) -> ToolCall {
    ToolCall::new(
        id.into(),
        2,
        tool,
        ToolArguments::from_kotlin_object("{}".into()).unwrap(),
    )
}

fn receipt(id: &str, success: bool, code: Option<&str>) -> ToolResult {
    let mut result = ToolResult::new(
        "r".into(),
        4,
        id.into(),
        success,
        if success { "ok" } else { "??" }.into(),
    );
    if let Some(code) = code {
        result.metadata.insert("errorCode".into(), code.into());
    }
    result
}

fn sample(c: char, mask: i32) -> HarnessMessage {
    match c {
        'U' | 'V' => UserMessage::new(
            c.to_ascii_lowercase().to_string(),
            if c == 'U' { 5 } else { 0 },
            String::new(),
        )
        .into(),
        'T' | 'F' | 'N' => AssistantText {
            total_ms: match c {
                'F' => Some(0),
                'N' => Some(-1),
                _ => None,
            },
            ..AssistantText::new(c.to_ascii_lowercase().to_string(), 3, String::new())
        }
        .into(),
        'A' => call("a", Tool::Read).into(),
        'B' => call("b", Tool::Subagent).into(),
        'C' => call("c", Tool::Read).into(),
        'D' => call("a", Tool::Subagent).into(),
        'K' => SkillSuggestion::new(
            "k".into(),
            1,
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        )
        .into(),
        'P' => CapabilityEvent::new("p".into(), 1, Kind::Skill, String::new()).into(),
        'M' => ModelSwitchEvent::new("m".into(), 1, String::new(), 0).into(),
        'S' => ToolResult {
            created_at: i64::MAX,
            ..receipt("a", true, None)
        }
        .into(),
        'E' => ToolResult {
            created_at: i64::MIN,
            ..receipt("a", false, None)
        }
        .into(),
        'I' => receipt("a", false, Some("TOOL_INTERRUPTED")).into(),
        'Q' => ToolResult {
            created_at: i64::MAX,
            ..receipt("a", false, Some("TOOL_OUTCOME_UNKNOWN"))
        }
        .into(),
        'W' => ToolResult {
            awaiting_approval: true,
            ..receipt("a", true, None)
        }
        .into(),
        'R' => receipt("b", true, None).into(),
        'O' => receipt("other", true, None).into(),
        'J' => {
            let codes = [
                None,
                Some("TOOL_INTERRUPTED"),
                Some("TOOL_OUTCOME_UNKNOWN"),
                Some("APPROVAL_UNAVAILABLE"),
                Some("tool_interrupted"),
                Some(""),
            ];
            assert!((0..48).contains(&mask));
            ToolResult {
                awaiting_approval: mask & 2 != 0,
                approval_deferred: mask & 4 != 0,
                ..receipt("a", mask & 1 != 0, codes[mask as usize / 8])
            }
            .into()
        }
        _ => panic!("unrecognized synthetic row"),
    }
}

fn rows(code: &str, mask: i32) -> Vec<HarnessMessage> {
    code.chars().map(|c| sample(c, mask)).collect()
}

fn snapshot<'a>(messages: &'a [HarnessMessage], wait: &'a [&'a str]) -> Snapshot<'a> {
    Snapshot {
        messages,
        running: true,
        initializing: false,
        waiting_call_ids: wait,
        hidden_suggestion_ids: &[],
    }
}

fn index(i: Option<usize>) -> String {
    i.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

// Serialize only the safe projection, independently of the Kotlin wrapper.
fn encode(view: FlatChat) -> String {
    let (prompt, latest, items) = match view {
        FlatChat::Initializing => return "L".into(),
        FlatChat::Empty => return "E".into(),
        FlatChat::Rows {
            prompt_index,
            latest_call_index,
            items,
        } => (prompt_index, latest_call_index, items),
    };
    let mut out = format!("{}/{}|", index(prompt), index(latest));
    for (i, row) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(&mut out, "{}", row.raw_index).unwrap();
        match row.role {
            Role::User => out.push('U'),
            Role::Assistant => out.push('A'),
            Role::Capability => out.push('C'),
            Role::ModelSwitch => out.push('M'),
            Role::SkillSuggestion { hidden } => out.push(if hidden { 'H' } else { 'S' }),
            Role::Tool {
                subagent,
                phase,
                result_index,
            } => {
                out.push(if subagent { 'B' } else { 'T' });
                out.push_str(&index(result_index));
                out.push(':');
                out.push_str(match phase {
                    Phase::Running => "RUNNING",
                    Phase::Waiting => "WAITING",
                    Phase::NoResult => "NO_RESULT",
                    Phase::Interrupted => "INTERRUPTED",
                    Phase::Unknown => "UNKNOWN",
                    Phase::Success => "SUCCESS",
                    Phase::Failure => "FAILURE",
                });
            }
        }
    }
    out
}

fn signatures(messages: &[HarnessMessage], wait: &str, hide: bool) -> String {
    let ids: Vec<_> = wait.split("").filter(|id| !id.is_empty()).collect();
    let mut result = String::new();
    for flags in 0..4 {
        let input = Snapshot {
            running: flags & 1 != 0,
            initializing: flags & 2 != 0,
            hidden_suggestion_ids: if hide { &["k"] } else { &[] },
            ..snapshot(messages, &ids)
        };
        if flags > 0 {
            result.push('\t');
        }
        result.push_str(&encode(project_flat(Observation::Value(input)).unwrap()));
    }
    result
}

#[test]
fn all_named_cases_and_every_receipt_mask_match_the_pinned_jvm() {
    let named = [
        "",
        "O",
        "U",
        "T",
        "A",
        "KPM",
        "UAT",
        "UAF",
        "UAN",
        "UATF",
        "UABC",
        "UABCR",
        "UAVBC",
        "UAVBCS",
        "UAS",
        "UAE",
        "UASE",
        "UAES",
        "UAWS",
        "UASW",
        "UAI",
        "UAQ",
        "SUA",
        "AU",
        "FAV",
        "UAFB",
        "UAVD",
        "UADW",
        "UAWBCTF",
        "UKAPMBCRTV",
        "UASBRCFVTA",
        "TUAEBKPCMQV",
    ];
    let cases = named
        .into_iter()
        .map(|s| (s, -1))
        .chain((0..48).map(|mask| ("UABCKPJM", mask)));
    let mut oracle = FIXTURE.lines();
    let mut n = 0;
    for (code, mask) in cases {
        let messages = rows(code, mask);
        let before = messages.clone();
        for wait in WAITS {
            for hide in [false, true] {
                let signature = signatures(&messages, wait, hide);
                let label = if code.is_empty() { "-" } else { code };
                let awaited = if wait.is_empty() { "-" } else { wait };
                let line = format!("case\t{label}\t{mask}\t{awaited}\t{hide}\t{signature}");
                assert_eq!(oracle.next(), Some(line.as_str()));
                n += 4;
            }
        }
        assert!(before == messages);
    }
    assert_eq!(n, 3840);
    assert_eq!(oracle.count(), 4);
}

#[test]
fn every_ordered_sequence_through_three_symbols_has_the_jvm_digest() {
    let alphabet = b"UTFABKPMSEWIQR";
    let mut oracle = FIXTURE.lines().skip(960);
    for n in 0..=3usize {
        let mut digest = Sha256::new();
        let mut count = 0;
        for mut id in 0..alphabet.len().pow(n as u32) {
            let mut word = vec![0; n];
            for tag in word.iter_mut().rev() {
                *tag = alphabet[id % alphabet.len()];
                id /= alphabet.len();
            }
            let messages = rows(std::str::from_utf8(&word).unwrap(), -1);
            for wait in WAITS {
                for hide in [false, true] {
                    digest.update(signatures(&messages, wait, hide));
                    digest.update(b"\n");
                    count += 4;
                }
            }
        }
        assert_eq!(count, [48, 672, 9408, 131712][n]);
        let line = format!("all\t{n}\t{count}\t{:x}", digest.finalize());
        assert_eq!(oracle.next(), Some(line.as_str()));
    }
    assert_eq!(oracle.next(), None);
}

#[test]
fn a_missing_failed_or_cancelled_view_is_not_empty_or_a_retry() {
    assert_eq!(project_flat(Observation::Unread), Err(Stop::Unread));
    assert_eq!(project_flat(Observation::Failed), Err(Stop::Failed));
    assert_eq!(project_flat(Observation::Cancelled), Err(Stop::Cancelled));
    assert_eq!(
        project_flat(Observation::Value(snapshot(&[], &[]))),
        Ok(FlatChat::Empty)
    );
    let only_results = rows("OR", -1);
    let view = snapshot(&only_results, &[]);
    assert_eq!(
        project_flat(Observation::Value(view)),
        Ok(FlatChat::Rows {
            prompt_index: None,
            latest_call_index: None,
            items: vec![],
        })
    );
    assert_eq!(
        project_flat(Observation::Value(Snapshot {
            initializing: true,
            ..view
        })),
        Ok(FlatChat::Initializing)
    );
}

fn projected(code: &str, running: bool, wait: &[&str]) -> String {
    let messages = rows(code, -1);
    encode(
        project_flat(Observation::Value(Snapshot {
            running,
            ..snapshot(&messages, wait)
        }))
        .unwrap(),
    )
}

#[test]
fn open_turn_only_and_late_results_do_not_require_a_clock_or_restart() {
    assert_eq!(
        projected("UABCR", true, &["c"]),
        "0/1|0U,1T-:RUNNING,2B4:SUCCESS,3T-:WAITING"
    );
    assert_eq!(
        projected("UABCR", false, &["a"]),
        "-/-|0U,1T-:WAITING,2B4:SUCCESS,3T-:NO_RESULT"
    );
    assert_eq!(
        projected("UAVBC", true, &[]),
        "2/4|0U,1T-:NO_RESULT,2U,3B-:RUNNING,4T-:RUNNING"
    );
    assert_eq!(
        projected("UAVBCS", true, &["a"]),
        "2/4|0U,1T5:SUCCESS,2U,3B-:RUNNING,4T-:RUNNING"
    );
    assert_eq!(projected("UAT", true, &[]), "0/1|0U,1T-:RUNNING,2A");
    for code in ["UAF", "UAN"] {
        assert_eq!(projected(code, true, &[]), "-/-|0U,1T-:NO_RESULT,2A");
    }
}

#[test]
fn no_shared_cache_even_for_equal_length_replacements_and_reused_ids() {
    let mut messages = rows("UAS", -1);
    let a = projected("UAS", false, &[]);
    let HarnessMessage::ToolResult(result) = &mut messages[2] else {
        unreachable!()
    };
    assert_eq!(result.output.len(), "??".len());
    result.success = false;
    result.output = "??".into();
    result
        .metadata
        .insert("errorCode".into(), "TOOL_OUTCOME_UNKNOWN".into());
    assert!(messages == rows("UAQ", -1));
    let stopped = Snapshot {
        running: false,
        ..snapshot(&messages, &[])
    };
    assert_eq!(
        encode(project_flat(Observation::Value(stopped)).unwrap()),
        "-/-|0U,1T2:UNKNOWN"
    );
    assert_eq!(a, "-/-|0U,1T2:SUCCESS");
    assert_eq!(projected("UAQ", false, &["a"]), "-/-|0U,1T2:UNKNOWN");
    assert_eq!(projected("UAS", false, &[]), a);
    assert_eq!(projected("UA", false, &[]), "-/-|0U,1T-:NO_RESULT");
    assert_eq!(projected("UAI", false, &[]), "-/-|0U,1T2:INTERRUPTED");
    assert_eq!(projected("UASE", true, &["a"]), "0/-|0U,1T3:FAILURE");
    assert_eq!(projected("UASW", true, &[]), "0/-|0U,1T3:WAITING");
}

#[test]
fn duplicate_ids_keep_raw_positions_and_original_id_based_lookup_rules() {
    // The legacy display does not narrow by turn when an ID is repeated.
    assert_eq!(
        projected("UAVD", true, &[]),
        "2/3|0U,1T-:RUNNING,2U,3B-:RUNNING"
    );
    assert_eq!(
        projected("UADS", true, &[]),
        "0/-|0U,1T3:SUCCESS,2B3:SUCCESS"
    );
    assert_eq!(projected("SUA", true, &[]), "1/-|1U,2T0:SUCCESS");
}

#[test]
fn every_tool_identity_selects_only_a_card_shape_without_carrying_content() {
    for tool in Tool::ALL {
        let plan = {
            let mut c = call("marker", tool);
            c.raw_tool_name = Some("marker".into());
            let mut result = receipt("marker", true, None);
            result.output = "marker".into();
            result.metadata.insert("diff".into(), "marker".into());
            let messages = [c.into(), result.into()];
            project_flat(Observation::Value(snapshot(&messages, &[]))).unwrap()
        };
        assert_eq!(
            plan,
            FlatChat::Rows {
                prompt_index: None,
                latest_call_index: None,
                items: vec![Row {
                    raw_index: 0,
                    role: Role::Tool {
                        subagent: tool == Tool::Subagent,
                        phase: Phase::Success,
                        result_index: Some(1),
                    }
                }],
            }
        );
        assert!(!format!("{plan:?}").contains("marker"));
    }
}
