use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tianxuan_agent_core::transcript::{
    detached_tool_indices, sanitize_v0460, ApiFunctionCall, ApiMessage, ApiToolCall, Entry, Origin,
};

const CASES: &str = include_str!("fixtures/transcript.tsv");

fn transcript(encoded: &str) -> Vec<ApiMessage> {
    let rows: Vec<Value> = serde_json::from_str(encoded).unwrap();
    rows.into_iter()
        .map(|row| {
            let raw = row.as_array().unwrap();
            assert_eq!(raw.len(), 6);
            let text = |index: usize| raw[index].as_str().map(str::to_owned);
            let calls = raw[3].as_array().map(|calls| {
                calls
                    .iter()
                    .map(|call| {
                        assert_eq!(call.as_array().unwrap().len(), 4);
                        let field = |i: usize| call[i].as_str().unwrap().to_owned();
                        ApiToolCall {
                            id: field(0),
                            r#type: field(1),
                            function: ApiFunctionCall {
                                name: field(2),
                                arguments: field(3),
                            },
                        }
                    })
                    .collect()
            });
            ApiMessage {
                role: text(0).unwrap(),
                content: text(1),
                reasoning_content: text(2),
                tool_calls: calls,
                tool_call_id: text(4),
                image_urls: serde_json::from_value(raw[5].clone()).unwrap(),
            }
        })
        .collect()
}

fn fields(entries: &[Entry<'_>]) -> String {
    let values: Vec<_> = entries
        .iter()
        .map(|entry| {
            let m = entry.message();
            let calls = m.tool_calls.as_ref().map(|calls| {
                calls
                    .iter()
                    .map(|call| {
                        json!([
                            call.id,
                            call.r#type,
                            call.function.name,
                            call.function.arguments
                        ])
                    })
                    .collect::<Vec<_>>()
            });
            json!([
                m.role,
                m.content,
                m.reasoning_content,
                calls,
                m.tool_call_id,
                m.image_urls
            ])
        })
        .collect();
    serde_json::to_string(&values).unwrap()
}

// Independent positional invariant from TranscriptSanitizerTest.kt:22–35.
// Walk back across consecutive tools, without using Rust provenance indices.
fn disconnected(entries: &[Entry<'_>]) -> Vec<usize> {
    let mut result = vec![];
    for (i, entry) in entries.iter().enumerate() {
        let m = entry.message();
        if m.role != "tool" {
            continue;
        }
        let owner = entries[..i]
            .iter()
            .rev()
            .map(Entry::message)
            .find(|m| m.role != "tool");
        let matched = owner.is_some_and(|o| {
            o.role == "assistant"
                && o.tool_calls
                    .iter()
                    .flatten()
                    .any(|call| Some(&call.id) == m.tool_call_id.as_ref())
        });
        if !matched {
            result.push(i);
        }
    }
    result
}

#[test]
fn six_original_jvm_transcripts_match_in_all_fields() {
    let mut count = 0;
    for line in CASES
        .lines()
        .filter_map(|line| line.strip_prefix("original\t"))
    {
        let mut row = line.split('\t');
        count += 1;
        assert_eq!(row.next().unwrap().parse::<usize>().unwrap(), count);
        let input = transcript(row.next().unwrap());
        let entries = sanitize_v0460(&input);
        assert_eq!(fields(&entries), row.next().unwrap());
        assert!(row.next().is_none());
        assert!(disconnected(&entries).is_empty());
        assert!(detached_tool_indices(&entries).is_empty());
    }
    assert_eq!(count, 6);
}

#[test]
fn jvm_digest_covers_every_sequence_of_zero_to_four_from_the_eleven_tokens() {
    let tokens = transcript(
        CASES
            .lines()
            .find_map(|line| line.strip_prefix("tokens\t"))
            .unwrap(),
    );
    assert_eq!(tokens.len(), 11);
    let mut covered = 0;
    let mut split_result = 0;
    let mut lengths = 0;
    for line in CASES
        .lines()
        .filter_map(|line| line.strip_prefix("matrix\t"))
    {
        let mut row = line.split('\t');
        let length = row.next().unwrap().parse::<u32>().unwrap();
        assert_eq!(length, lengths);
        lengths += 1;
        let count = tokens.len().pow(length);
        assert_eq!(row.next().unwrap().parse::<usize>().unwrap(), count);
        let mut digest = Sha256::new();
        let mut detached_count = 0;
        for ordinal in 0..count {
            // Kotlin oracle: depth-first, rightmost token changes fastest.
            let sequence: Vec<_> = (0..length)
                .rev()
                .map(|pos| tokens[ordinal / tokens.len().pow(pos) % tokens.len()].clone())
                .collect();
            let entries = sanitize_v0460(&sequence);
            let detached = disconnected(&entries);
            assert_eq!(detached_tool_indices(&entries), detached);
            detached_count += usize::from(!detached.is_empty());
            digest.update(fields(&entries));
            digest.update(b"\n");
        }
        assert_eq!(
            row.next().unwrap().parse::<usize>().unwrap(),
            detached_count
        );
        split_result += detached_count;
        assert_eq!(format!("{:x}", digest.finalize()), row.next().unwrap());
        assert!(row.next().is_none());
        covered += count;
    }
    assert_eq!((lengths, covered), (5, 16105));
    assert_eq!(split_result, 3955);
}

fn assistant(ids: &[&str]) -> ApiMessage {
    let mut m = ApiMessage::new("assistant");
    m.tool_calls = Some(
        ids.iter()
            .map(|&id| {
                ApiToolCall::new(
                    id,
                    ApiFunctionCall {
                        name: "fixture".into(),
                        arguments: "not-json".into(),
                    },
                )
            })
            .collect(),
    );
    m
}

fn answer(id: Option<&str>) -> ApiMessage {
    let mut m = ApiMessage::new("tool");
    m.tool_call_id = id.map(str::to_owned);
    m
}

#[test]
fn retained_and_matched_messages_borrow_every_field_and_do_not_reorder_results() {
    let mut history = vec![
        assistant(&["b", "a", "b"]),
        answer(Some("a")),
        answer(Some("b")),
    ];
    history[1].content = Some("answer".into());
    history[1].reasoning_content = Some("reason".into());
    history[1].image_urls = vec!["test:opaque".into()];
    history[1].tool_calls = Some(vec![]);
    let rows = sanitize_v0460(&history);
    assert_eq!(rows.len(), 3);
    for (entry, original) in rows.iter().zip(&history) {
        assert!(std::ptr::eq(entry.message(), original));
    }
    assert_eq!(
        rows[0].message().tool_calls.as_ref().unwrap()[0].r#type,
        "function"
    );
    assert_eq!(rows[0].origin(), Origin::Retained { input: 0 });
    assert_eq!(
        rows[1].origin(),
        Origin::MatchedTool {
            input: 1,
            owner: 0,
            call: 1
        }
    );
    assert_eq!(
        rows[2].origin(),
        Origin::MatchedTool {
            input: 2,
            owner: 0,
            call: 0
        }
    );
}

#[test]
fn unmatched_results_are_not_authentic_user_input_and_drop_non_text_fields() {
    for id in [Some(""), Some("unknown"), None] {
        let mut m = answer(id);
        m.reasoning_content = Some("not retained".into());
        m.image_urls = vec!["test:do-not-copy".into()];
        m.tool_calls = assistant(&["ghost"]).tool_calls;
        let source = [m];
        let rows = sanitize_v0460(&source);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].origin(), Origin::RewrittenTool { input: 0 });
        let mut expected = ApiMessage::new("user");
        expected.content = Some("【工具执行结果（历史顺序异常，已转写为文本）】\n".into());
        assert!(rows[0].message() == &expected);
    }
}

#[test]
fn empty_ids_are_never_matched_but_whitespace_is_an_exact_id() {
    let input = [
        assistant(&["", " ", "", "x"]),
        answer(Some("")),
        answer(Some(" ")),
    ];
    let rows = sanitize_v0460(&input);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[1].origin(), Origin::RewrittenTool { input: 1 });
    assert_eq!(
        rows[2].origin(),
        Origin::MatchedTool {
            input: 2,
            owner: 0,
            call: 1
        }
    );
    assert_eq!(rows[3].origin(), Origin::MissingTool { owner: 0, call: 0 });
    assert_eq!(rows[3].message().tool_call_id.as_deref(), Some(""));
    assert_eq!(rows[4].origin(), Origin::MissingTool { owner: 0, call: 3 });
    assert_eq!(rows[4].message().tool_call_id.as_deref(), Some("x"));
    assert_eq!(detached_tool_indices(&rows), [2, 3, 4]);
}

#[test]
fn a_duplicate_can_separate_other_results_without_flushing_the_legacy_pending_set() {
    let history = [
        assistant(&["a", "b", "c"]),
        answer(Some("a")),
        answer(Some("a")),
        answer(Some("b")),
    ];
    let entries = sanitize_v0460(&history);
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[2].origin(), Origin::RewrittenTool { input: 2 });
    assert_eq!(
        entries[3].origin(),
        Origin::MatchedTool {
            input: 3,
            owner: 0,
            call: 1
        }
    );
    assert_eq!(
        entries[4].origin(),
        Origin::MissingTool { owner: 0, call: 2 }
    );
    assert_eq!(detached_tool_indices(&entries), [3, 4]);
    assert_eq!(disconnected(&entries), [3, 4]);
}

#[test]
fn all_non_tool_boundaries_flush_in_first_occurrence_order_then_reset() {
    for boundary in [
        ApiMessage::new("assistant"),
        assistant(&[]),
        ApiMessage::new("Tool"),
        ApiMessage::new("SYSTEM"),
        ApiMessage::new("other"),
        ApiMessage::new("user"),
    ] {
        let history = [assistant(&["z", "a", "z"]), boundary, answer(Some("a"))];
        let entries = sanitize_v0460(&history);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[1].message().tool_call_id.as_deref(), Some("z"));
        assert_eq!(entries[2].message().tool_call_id.as_deref(), Some("a"));
        assert_eq!(entries[3].origin(), Origin::Retained { input: 1 });
        assert_eq!(entries[4].origin(), Origin::RewrittenTool { input: 2 });
        assert!(detached_tool_indices(&entries).is_empty());
    }
    let history = [assistant(&["a"]), assistant(&["a"]), answer(Some("a"))];
    let entries = sanitize_v0460(&history);
    assert_eq!(
        entries[1].origin(),
        Origin::MissingTool { owner: 0, call: 0 }
    );
    assert_eq!(
        entries[3].origin(),
        Origin::MatchedTool {
            input: 2,
            owner: 1,
            call: 0
        }
    );
}

#[path = "transcript/review.rs"]
mod review;
