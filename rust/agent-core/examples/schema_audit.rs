//! Test-only pipe for the exact public v0.46.0 catalog. No files, networking,
//! dynamic loading or execution. Check the complete input digest BEFORE
//! parsing anything. Neither errors nor output contain descriptions or schemas.
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::process::ExitCode;
use tianxuan_agent_core::context::schema::{
    components_v0460, estimate_tool_definition_tokens_v0460, separate_schema_tokens_v0460,
    ApiFunctionDefinition, ApiToolDefinition, TOOL_SCHEMA_RESERVE_TOKENS,
};
use tianxuan_agent_core::message::projector::ToolCallMode;
use tianxuan_agent_core::message::ToolArguments;

const MAX_BYTES: u64 = 128 * 1024;
const CATALOG_SHA256: &str = "060c462143c953ba220f46f2a5cc1de24edc8d412d084e93fab4aeb4f5b6ae73";

fn digest(input: &[u8]) -> String {
    format!("{:x}", Sha256::digest(input))
}

fn decode(input: &[u8]) -> Option<Vec<ApiToolDefinition>> {
    if digest(input) != CATALOG_SHA256 {
        return None;
    }
    let tools = std::str::from_utf8(input)
        .ok()?
        .lines()
        .map(|line| {
            let [kind, name, description, parameters]: [String; 4] =
                serde_json::from_str(line).ok()?;
            Some(ApiToolDefinition {
                r#type: kind,
                function: ApiFunctionDefinition {
                    name,
                    description,
                    parameters: ToolArguments::from_kotlin_object(parameters).ok()?,
                },
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (tools.len() == 25).then_some(tools)
}

fn audit(input: &[u8]) -> Option<()> {
    let tools = decode(input)?;
    let total = estimate_tool_definition_tokens_v0460(&tools);
    if total.arithmetic_wrapped {
        return None;
    }
    println!(
        "summary\t{}\t{}\t{}\t{}",
        tools.len(),
        total.tokens,
        TOOL_SCHEMA_RESERVE_TOKENS,
        CATALOG_SHA256
    );
    for (i, (tool, line)) in tools
        .iter()
        .zip(std::str::from_utf8(input).ok()?.lines())
        .enumerate()
    {
        let row = components_v0460(tool);
        println!(
            "tool\t{i}\t{}\t{}\t{}\t{}\t{}\t{}",
            tool.function.name,
            row.name,
            row.description,
            row.parameters,
            row.total().tokens,
            digest(line.as_bytes())
        );
    }
    for pure in [false, true] {
        for (name, mode) in [
            ("NATIVE", ToolCallMode::Native),
            ("JSON_TEXT", ToolCallMode::JsonText),
            ("DISABLED", ToolCallMode::Disabled),
        ] {
            let charge = separate_schema_tokens_v0460(pure, mode, &tools);
            for protocol in ["Chat", "Responses", "Anthropic"] {
                println!("budget\t{protocol}\t{pure}\t{name}\t{}", charge.tokens);
            }
        }
    }
    Some(())
}

fn main() -> ExitCode {
    let mut input = Vec::new();
    if io::stdin()
        .lock()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut input)
        .is_ok()
        && input.len() as u64 <= MAX_BYTES
        && audit(&input).is_some()
    {
        return ExitCode::SUCCESS;
    }
    eprintln!("Expected the exact pinned offline catalog fixture");
    ExitCode::FAILURE
}
