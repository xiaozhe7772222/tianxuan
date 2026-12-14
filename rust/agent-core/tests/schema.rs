use std::collections::HashSet;
use tianxuan_agent_core::context::schema::{
    components_v0460, estimate_tool_definition_tokens_v0460 as estimate,
    separate_schema_tokens_v0460 as separate, ApiFunctionDefinition, ApiToolDefinition, Components,
    TOOL_SCHEMA_RESERVE_TOKENS,
};
use tianxuan_agent_core::context::tokens::{
    estimate_text_v0460 as text, output_budget_v0460 as budget, Estimate,
};
use tianxuan_agent_core::context::ModelWindow;
use tianxuan_agent_core::message::projector::ToolCallMode;
use tianxuan_agent_core::message::ToolArguments;
use tianxuan_agent_core::transcript::ApiMessage;

const ORACLE: &str = include_str!("fixtures/tool-schema-audit.tsv");
fn definition(name: &str, description: &str, parameters: &str) -> ApiToolDefinition {
    ApiToolDefinition::new(ApiFunctionDefinition {
        name: name.into(),
        description: description.into(),
        parameters: ToolArguments::from_kotlin_object(parameters.into()).unwrap(),
    })
}

#[test]
fn all_pinned_accounting_rows_balance_without_embedding_the_catalog() {
    let mut lines = ORACLE.lines();
    let summary: Vec<_> = lines.next().unwrap().split('\t').collect();
    assert_eq!(
        summary,
        [
            "summary",
            "25",
            "6513",
            "6700",
            "060c462143c953ba220f46f2a5cc1de24edc8d412d084e93fab4aeb4f5b6ae73"
        ]
    );
    let mut labels = HashSet::new();
    let mut hashes = HashSet::new();
    let mut sum = 0;
    for row in lines.filter_map(|r| r.strip_prefix("tool\t")) {
        let cols: Vec<_> = row.split('\t').collect();
        assert_eq!(cols.len(), 7);
        assert_eq!(cols[0].parse::<usize>().unwrap(), labels.len());
        assert!(labels.insert(cols[1]));
        assert_eq!(text(cols[1]), cols[2].parse::<i32>().unwrap());
        let pieces = Components {
            name: cols[2].parse().unwrap(),
            description: cols[3].parse().unwrap(),
            parameters: cols[4].parse().unwrap(),
        };
        let expected = cols[5].parse::<i32>().unwrap();
        assert_eq!(
            pieces.total(),
            Estimate {
                tokens: expected,
                arithmetic_wrapped: false
            }
        );
        assert_eq!(cols[6].len(), 64);
        assert!(cols[6].bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(hashes.insert(cols[6]));
        sum += expected;
    }
    assert_eq!((labels.len(), hashes.len(), sum), (25, 25, 6513));
    assert_eq!(TOOL_SCHEMA_RESERVE_TOKENS - sum, 187);
}

#[test]
fn all_eighteen_legacy_charge_decisions_match_the_synthetic_probe() {
    let synthetic = [definition("fixture", "样例", r#"{"n":1}"#)];
    let counted = estimate(&synthetic);
    assert!(counted.tokens > 0);
    let mut groups = HashSet::new();
    let mut nonzero = 0;
    for row in ORACLE.lines().filter_map(|r| r.strip_prefix("budget\t")) {
        let cols: Vec<_> = row.split('\t').collect();
        assert_eq!(cols.len(), 4);
        assert!(matches!(cols[0], "Chat" | "Responses" | "Anthropic"));
        assert!(groups.insert((cols[0], cols[1], cols[2])));
        let pure = cols[1].parse::<bool>().unwrap();
        let mode = match cols[2] {
            "NATIVE" => ToolCallMode::Native,
            "JSON_TEXT" => ToolCallMode::JsonText,
            "DISABLED" => ToolCallMode::Disabled,
            _ => panic!("unknown mode"),
        };
        let expected = match cols[3] {
            "0" => Estimate::default(),
            "6513" => {
                nonzero += 1;
                counted
            }
            _ => panic!("unexpected charge"),
        };
        assert_eq!(separate(pure, mode, &synthetic), expected);
    }
    assert_eq!((groups.len(), nonzero), (18, 3));
}

#[test]
fn no_deduplication_and_no_type_charge_even_when_the_name_is_reused() {
    let mut a = definition("fixture", "example", r#"{"z":1.20e+04,"a":0}"#);
    assert_eq!(a.r#type, "function");
    let accounting = components_v0460(&a);
    assert_eq!(accounting.name, text("fixture"));
    assert_eq!(accounting.description, text("example"));
    assert_eq!(accounting.parameters, text(r#"{"z":1.20e+04,"a":0}"#));
    a.r#type = "not-counted".repeat(100);
    assert_eq!(components_v0460(&a), accounting);
    let same = a.clone();
    assert_eq!(estimate(&[a, same]).tokens, accounting.total().tokens * 2);
}

#[test]
fn empty_lists_and_blank_functions_are_distinct() {
    assert_eq!(estimate(&[]), Estimate::default());
    let blank = definition("", "\u{3000}", "{}");
    assert_eq!(
        components_v0460(&blank),
        Components {
            name: 0,
            description: 0,
            parameters: 1
        }
    );
    assert_eq!(estimate(&[blank]).tokens, 5);
}

#[test]
fn native_accounting_changes_available_output_exactly_once() {
    let schema = [definition("example", "demo", r#"{"type":"object"}"#)];
    let messages = [ApiMessage::new("user")];
    let charge = separate(false, ToolCallMode::Native, &schema);
    let model = ModelWindow::default();
    let active = budget(None, 8192, &messages, Some(200), model, charge.tokens);
    let embedded = separate(false, ToolCallMode::JsonText, &schema);
    let other = budget(None, 8192, &messages, Some(200), model, embedded.tokens);
    assert_eq!(other.effective, 196);
    assert_eq!(other.effective - active.effective, charge.tokens);
}

#[test]
fn wrapped_components_are_explicit_even_if_the_final_sum_looks_positive() {
    let parts = Components {
        name: i32::MAX,
        description: i32::MAX,
        parameters: 1,
    };
    assert_eq!(
        parts.total(),
        Estimate {
            tokens: 3,
            arithmetic_wrapped: true
        }
    );
}
