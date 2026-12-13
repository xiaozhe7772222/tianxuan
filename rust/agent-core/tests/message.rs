use serde_json::{json, Value};
use std::collections::HashSet;
use tianxuan_agent_core::message::{
    AssistantText, CapabilityEvent, HarnessMessage, Kind, Metadata, ModelSwitchEvent,
    SkillSuggestion, ToolArguments, ToolCall, ToolImageRef, ToolResult, UserMessage,
};
use tianxuan_agent_core::provider_response::KnowledgeCitation;
use tianxuan_agent_core::tool::Tool;
use tianxuan_agent_core::transcript::ApiMessage;

const FIXTURE: &str = include_str!("fixtures/harness-message.tsv");

fn object(s: &str) -> ToolArguments {
    ToolArguments::from_kotlin_object(s.into()).unwrap()
}

fn samples() -> Vec<HarnessMessage> {
    let first = SkillSuggestion::new(
        "s1".into(),
        1,
        "create".into(),
        "id".into(),
        "description".into(),
        "private-system".into(),
    );
    let mut second = SkillSuggestion::new(
        "s2".into(),
        2,
        "update".into(),
        "other".into(),
        "desc".into(),
        "private-edited".into(),
    );
    second.trigger_command = Some("trigger".into());
    second.target_skill_id = Some("target".into());
    second.reason = "reason".into();
    second.status = "applied".into();
    let mut event = CapabilityEvent::new("c2".into(), 4, Kind::Mcp, "fixture".into());
    event.details = "private-detail".into();
    let mut switch = ModelSwitchEvent::new("m2".into(), 6, "newer".into(), 79);
    switch.from_label = "old".into();
    switch.from_context_tokens = Some(22);
    switch.compacted = true;
    switch.folded_message_count = 7;
    switch.compaction_pending = true;
    let mut question = UserMessage::new("u2".into(), i64::MIN, "你好🌙".into());
    question.image_urls = vec!["fixture:A".into(), "fixture:B".into(), "fixture:A".into()];
    let mut reply = AssistantText::new("a2".into(), i64::MAX, "body".into());
    reply.reasoning = Some("reason".into());
    reply.total_ms = Some(9001);
    reply.model_id = Some("local-model".into());
    reply.provider_id = Some("local-provider".into());
    reply.prompt_tokens = Some(8);
    reply.completion_tokens = Some(13);
    reply.cached_tokens = Some(3);
    reply.reasoning_ms = Some(29);
    reply.knowledge_sources = vec![KnowledgeCitation {
        doc_id: "doc".into(),
        name: "private-title".into(),
        source: "local".into(),
        chunk_index: 17,
        excerpt: "private-excerpt".into(),
    }];
    let mut call = ToolCall::new(
        "t2".into(),
        12,
        Tool::Mcp,
        object(r#"{"z":1.20e+04,"a":[null,"\n"]}"#),
    );
    call.reasoning = Some("tool-think".into());
    call.raw_tool_name = Some("fixture_dynamic".into());
    let mut empty_name = ToolCall::new("t3".into(), 13, Tool::Base, object("{}"));
    empty_name.raw_tool_name = Some(String::new());
    let mut rich = ToolResult::new("r2".into(), 15, "t2".into(), true, "body".into());
    rich.duration_ms = Some(51);
    rich.awaiting_approval = true;
    rich.approval_request_id = Some("private-approval".into());
    rich.image_attachments = vec![
        ToolImageRef::new("im".into(), "fixture:0".into()),
        ToolImageRef {
            id: "im2".into(),
            uri: "fixture:1".into(),
            mime: "image/jpeg".into(),
            width: 31,
            height: 47,
            caption: "private-caption".into(),
        },
    ];
    rich.metadata.insert("z".into(), "private-diff".into());
    rich.metadata.insert("a".into(), "meta".into());
    rich.image_data_url = Some("private-image".into());
    let mut deferred = ToolResult::new("r3".into(), 16, "t3".into(), false, "deferred".into());
    deferred.approval_deferred = true;
    vec![
        first.into(),
        second.into(),
        CapabilityEvent::new("c1".into(), 3, Kind::Skill, "local".into()).into(),
        event.into(),
        ModelSwitchEvent::new("m1".into(), 5, "new".into(), 12).into(),
        switch.into(),
        UserMessage::new("u1".into(), 7, "hello".into()).into(),
        question.into(),
        AssistantText::new("a1".into(), 9, "done".into()).into(),
        reply.into(),
        ToolCall::new("t1".into(), 11, Tool::Read, object(r#"{"path":"x.txt"}"#)).into(),
        call.into(),
        empty_name.into(),
        ToolResult::new("r1".into(), 14, "t1".into(), false, "boom".into()).into(),
        rich.into(),
        deferred.into(),
    ]
}

// Serialize test values only, in the constructor order discovered from the
// Kotlin source. These arrays are deliberately not a production Room codec.
fn fields(row: &HarnessMessage) -> Value {
    match row {
        HarnessMessage::SkillSuggestion(m) => json!([
            m.id,
            m.created_at,
            m.action,
            m.skill_name,
            m.description,
            m.system_prompt,
            m.trigger_command,
            m.target_skill_id,
            m.reason,
            m.status
        ]),
        HarnessMessage::CapabilityEvent(m) => {
            let kind = match m.kind {
                Kind::Skill => "SKILL",
                Kind::Mcp => "MCP",
            };
            json!([m.id, m.created_at, kind, m.name, m.details])
        }
        HarnessMessage::ModelSwitchEvent(m) => json!([
            m.id,
            m.created_at,
            m.from_label,
            m.to_label,
            m.from_context_tokens,
            m.to_context_tokens,
            m.compacted,
            m.folded_message_count,
            m.compaction_pending
        ]),
        HarnessMessage::UserMessage(m) => json!([m.id, m.created_at, m.text, m.image_urls]),
        HarnessMessage::AssistantText(m) => {
            let citations: Vec<_> = m
                .knowledge_sources
                .iter()
                .map(|c| json!([c.doc_id, c.name, c.source, c.chunk_index, c.excerpt]))
                .collect();
            json!([
                m.id,
                m.created_at,
                m.text,
                m.reasoning,
                m.total_ms,
                m.model_id,
                m.provider_id,
                m.prompt_tokens,
                m.completion_tokens,
                m.cached_tokens,
                m.reasoning_ms,
                citations
            ])
        }
        HarnessMessage::ToolCall(m) => json!([
            m.id,
            m.created_at,
            m.tool.source_name(),
            m.args.as_json(),
            m.reasoning,
            m.raw_tool_name
        ]),
        HarnessMessage::ToolResult(m) => {
            let images: Vec<_> = m
                .image_attachments
                .iter()
                .map(|i| json!([i.id, i.uri, i.mime, i.width, i.height, i.caption]))
                .collect();
            let metadata: Vec<_> = m.metadata.iter().collect();
            json!([
                m.id,
                m.created_at,
                m.tool_call_id,
                m.success,
                m.output,
                m.duration_ms,
                m.awaiting_approval,
                m.approval_request_id,
                m.approval_deferred,
                images,
                metadata,
                m.image_data_url
            ])
        }
    }
}

fn projected(m: &ApiMessage) -> Value {
    let calls = m.tool_calls.as_ref().map(|calls| {
        calls
            .iter()
            .map(|c| json!([c.id, c.r#type, [c.function.name, c.function.arguments]]))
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
}

#[test]
fn all_pinned_constructor_fields_defaults_and_nested_dtos_are_accounted_for() {
    let mut counts = vec![];
    for row in FIXTURE
        .lines()
        .filter_map(|row| row.strip_prefix("fields\t"))
    {
        let (name, raw) = row.split_once('\t').unwrap();
        let values: Vec<(String, String, Option<String>)> = serde_json::from_str(raw).unwrap();
        assert_eq!(
            values.iter().map(|v| &v.0).collect::<HashSet<_>>().len(),
            values.len()
        );
        counts.push((name, values.len()));
    }
    assert_eq!(
        counts,
        [
            ("SkillSuggestion", 10),
            ("CapabilityEvent", 5),
            ("ModelSwitchEvent", 9),
            ("UserMessage", 4),
            ("AssistantText", 12),
            ("ToolCall", 6),
            ("ToolResult", 12),
            ("ToolImageRef", 6),
            ("KnowledgeCitation", 5),
            ("ApiMessage", 6),
            ("ApiToolCall", 3),
            ("ApiFunctionCall", 2),
        ]
    );
    assert_eq!(counts[..7].iter().map(|v| v.1).sum::<usize>(), 58);
}

#[test]
fn jvm_and_rust_all_fields_and_single_row_mapper_outputs_match() {
    let sample = samples();
    let rows: Vec<_> = FIXTURE
        .lines()
        .filter_map(|row| row.strip_prefix("message\t"))
        .collect();
    assert_eq!(rows.len(), 16);
    assert_eq!(rows.len(), sample.len());
    let mut tags = HashSet::new();
    for (m, row) in sample.iter().zip(rows) {
        let mut columns = row.split('\t');
        let name = columns.next().unwrap();
        let input = columns.next().unwrap();
        let output = columns.next().unwrap();
        assert!(columns.next().is_none());
        assert_eq!(m.serial_type(), name);
        tags.insert(name);
        let payload = fields(m);
        assert_eq!(payload[0], m.id());
        assert_eq!(payload[1], m.created_at());
        assert_eq!(payload.to_string(), input);
        assert_eq!(projected(&m.to_api_message_v0460()).to_string(), output);
    }
    assert_eq!(tags.len(), 7);
}

#[test]
fn local_fields_never_become_system_instructions_or_model_visible_evidence() {
    let mut placeholders = 0;
    for row in samples() {
        let mapped = row.to_api_message_v0460();
        if row.ui_only() {
            placeholders += 1;
            assert!(mapped == ApiMessage::new("system"));
        }
        let text = projected(&mapped).to_string();
        for local in [
            "private-",
            "local-model",
            "local-provider",
            "fixture:0",
            "fixture:1",
        ] {
            assert!(!text.contains(local));
        }
    }
    assert_eq!(placeholders, 6);
}

#[test]
fn all_tool_names_and_legacy_reverse_lookup_match_the_jvm_including_mcp_asymmetry() {
    let tools: Vec<_> = FIXTURE
        .lines()
        .filter_map(|row| row.strip_prefix("tool\t"))
        .collect();
    assert_eq!(tools.len(), Tool::ALL.len());
    for (row, tool) in tools.into_iter().zip(Tool::ALL) {
        let mapped = ToolCall::new("i".into(), 0, tool, object("{}")).api_call();
        let reverse = Tool::legacy_lookup(&mapped.function.name);
        assert_eq!(
            row,
            [
                tool.source_name(),
                &mapped.function.name,
                reverse.source_name()
            ]
            .join("\t")
        );
        assert_eq!(mapped.r#type, "function");
    }
    assert_eq!(Tool::legacy_lookup(Tool::Mcp.api_name()), Tool::Base);
}

#[test]
fn argument_envelope_checks_do_not_reserialize_numeric_lexemes_or_bind_approvals() {
    for invalid in ["", "null", "true", "[]", " {} ", "{}{}", "{", "{\"x\":}"] {
        assert!(ToolArguments::from_kotlin_object(invalid.into()).is_err());
    }
    for source in [
        r#"{"b":1.2300e+03,"a":{"z":-0}}"#,
        r#"{"n":123456789012345678901234567890}"#,
    ] {
        assert_eq!(object(source).as_json(), source);
    }
}

#[test]
fn metadata_overwrite_preserves_insertion_order_but_map_equality_is_order_independent() {
    let mut first = Metadata::default();
    first.insert("z".into(), "old".into());
    first.insert("a".into(), "one".into());
    assert_eq!(
        first.insert("z".into(), "two".into()).as_deref(),
        Some("old")
    );
    assert_eq!(first.get("z"), Some("two"));
    assert_eq!(first.get("x"), None);
    assert_eq!(
        first.iter().collect::<Vec<_>>(),
        [("z", "two"), ("a", "one")]
    );
    let mut second = Metadata::default();
    second.insert("a".into(), "one".into());
    second.insert("z".into(), "two".into());
    assert!(first == second);
}

#[path = "message/projector.rs"]
mod projector;
