//! Offline compatibility transforms for historical text, NOT safe redaction,
//! prompt isolation, image ingestion, schema validation or tool execution.
use crate::provider_response::strip_think_tags;
use crate::task::jvm_whitespace;
use serde_json::Value;

const IMAGE: &str = "[助手生成了一张图片；图片二进制已从模型上下文中省略]";
const BINARY: &str = r#""b64_json":"[图片二进制已省略]""#;
const DATA: &str = "data:image/";
const JSON_KEY: &str = r#""b64_json""#;
const HTML: &str = "<img";

// For the tested marker alphabets only. Kotlin Char.equals(ignoreCase)
// admits three non-ASCII equivalents. Not a general Unicode case fold.
pub(crate) fn marker_char(ch: char) -> char {
    match ch {
        '\u{130}' | '\u{131}' => 'i',
        '\u{17f}' => 's',
        _ => ch.to_ascii_lowercase(),
    }
}

fn prefix_len(input: &str, marker: &str) -> Option<usize> {
    let mut chars = input.chars();
    for expected in marker.chars() {
        if marker_char(chars.next()?) != expected {
            return None;
        }
    }
    Some(input.len() - chars.as_str().len())
}

pub(crate) fn starts_data_image(input: &str) -> bool {
    prefix_len(input, DATA).is_some()
}

enum Marker {
    Data { wrapper: usize, start: usize },
    Json { start: usize, after_key: usize },
}

fn next_marker(input: &str) -> Option<Marker> {
    let mut markdown = None;
    let mut has_link = false;
    let mut html = None;
    // A single forward scan per consumed suffix. Kotlin uses lastIndexOf
    // for these two wrappers and first indexOf for the payload markers.
    for (at, ch) in input.char_indices() {
        let tail = &input[at..];
        match ch {
            '!' if tail.starts_with("![") => {
                markdown = Some(at);
                has_link = false;
            }
            ']' if tail.starts_with("](") => has_link = true,
            '<' if prefix_len(tail, HTML).is_some() => html = Some(at),
            'd' | 'D' if starts_data_image(tail) => {
                let wrapper = markdown.filter(|_| has_link).max(html).unwrap_or(at);
                return Some(Marker::Data { wrapper, start: at });
            }
            '"' => {
                if let Some(len) = prefix_len(tail, JSON_KEY) {
                    return Some(Marker::Json {
                        start: at,
                        after_key: at + len,
                    });
                }
            }
            _ => {}
        }
    }
    None
}

/// Only the legacy data:image/ and "b64_json" heuristics. This is not a
/// Markdown, HTML or JSON parser. In particular, an escaped quote can end
/// the JSON heuristic early. Do not use it as a general secret filter.
pub fn omit_generated_images_v0460(input: &str) -> String {
    let mut text = input;
    let mut output = String::with_capacity(input.len().min(4096));
    while let Some(marker) = next_marker(text) {
        match marker {
            Marker::Data { wrapper, start } => {
                output.push_str(&text[..wrapper]);
                output.push_str(IMAGE);
                text = text[start..]
                    .split_once([')', '"', '\'', '>', ' ', '\n', '\r', '\t'])
                    .map_or("", |(_, tail)| tail);
            }
            Marker::Json { start, after_key } => {
                output.push_str(&text[..start]);
                output.push_str(BINARY);
                text = text[after_key..]
                    .split_once(':')
                    .and_then(|(_, tail)| tail.split_once('"'))
                    .and_then(|(_, tail)| tail.split_once('"'))
                    .map_or("", |(_, tail)| tail);
            }
        }
    }
    output.push_str(text);
    output
}

/// Legacy fallback restores the original input if stripping tags leaves
/// nothing. A tag-only assistant message can therefore contain those tags.
pub fn assistant_context_v0460(text: &str) -> String {
    let stripped = strip_think_tags(Some(text));
    omit_generated_images_v0460(stripped.as_deref().unwrap_or(text))
}

/// Historical JSON_TEXT encoding. Only name is JSON-quoted. Arguments are
/// inserted verbatim after JVM trimming, even for malformed input. No parser
/// or dispatcher is invoked here; never treat the returned text as authority.
pub fn encode_call_v0460(name: &str, args: &str) -> String {
    let name = Value::String(name.into());
    let args = args.trim_matches(jvm_whitespace);
    let args = if args.is_empty() { "{}" } else { args };
    format!(r#"[[tool_call]]{{"name":{name},"arguments":{args}}}[[/tool_call]]"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_alphabet_matches_all_jvm_char_equivalence_classes() {
        let mut targets = Vec::new();
        for ch in [DATA, HTML, JSON_KEY].concat().chars() {
            if !targets.contains(&ch) {
                targets.push(ch)
            }
        }
        let src = include_str!("../../tests/fixtures/message-text.tsv");
        let mut count = 0;
        for row in src.lines().filter_map(|r| r.strip_prefix("casefold\t")) {
            let (target, units) = row.split_once('\t').unwrap();
            let expected = targets[count];
            assert_eq!(target.parse::<u32>().unwrap(), expected as u32);
            let matches: Vec<_> = (0..=65535u32)
                .filter(|&n| char::from_u32(n).is_some_and(|ch| marker_char(ch) == expected))
                .map(|n| n.to_string())
                .collect();
            assert_eq!(matches.join(","), units);
            count += 1;
        }
        assert_eq!(count, targets.len());
        assert_eq!(count, 19);
    }
}
