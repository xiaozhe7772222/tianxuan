//! Pure v0.46.0 output formatting. Text and file hints are untrusted historical
//! data, not instructions. No file access, tool lookup, approval, or execution.
use crate::message::ToolArguments;
use crate::task::jvm_whitespace;
use serde_json::value::RawValue;
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Family {
    Read,
    Mutation,
    Process,
    Command,
    Generic,
}

fn family(name: Option<&str>) -> Family {
    match name
        .unwrap_or_default()
        .trim_matches(jvm_whitespace)
        .to_lowercase()
        .as_str()
    {
        "read" => Family::Read,
        "write" | "edit" => Family::Mutation,
        "process" => Family::Process,
        "base" | "download" => Family::Command,
        _ => Family::Generic,
    }
}

/// Thresholds are in JVM UTF-16 units. The caller decides whether to compact;
/// compact_tool_output_v0460 itself also transforms very short messages.
pub fn compact_threshold_for_v0460(name: Option<&str>) -> usize {
    match family(name) {
        Family::Read => 800,
        Family::Mutation => 200,
        Family::Process => 300,
        Family::Command => 400,
        Family::Generic => 240,
    }
}

// Kotlin String.lines() recognizes CR, LF and CRLF, including a final empty
// row. Avoid allocating a vector of every row of a large historical result.
pub(super) fn kotlin_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut remaining = Some(text);
    std::iter::from_fn(move || {
        let rest = remaining.take()?;
        if let Some(index) = rest.find(['\r', '\n']) {
            let end = if rest[index..].starts_with("\r\n") {
                2
            } else {
                1
            };
            remaining = Some(&rest[index + end..]);
            Some(&rest[..index])
        } else {
            Some(rest)
        }
    })
}

// Input has already been validated as a quoted JSON scalar by serde_json.
// Decode escapes as JVM Char units: a Rust String cannot preserve a lone
// escaped surrogate. Never normalize the argument object or a path.
fn quoted_units(raw: &str) -> Option<Vec<u16>> {
    let mut chars = raw.strip_prefix('"')?.strip_suffix('"')?.chars();
    let mut out = Vec::new();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            continue;
        }
        out.push(match chars.next()? {
            c @ ('"' | '/' | '\\') => c as u16,
            'b' => 8,
            'f' => 12,
            'n' => 10,
            'r' => 13,
            't' => 9,
            'u' => {
                let mut unit = 0u16;
                for _ in 0..4 {
                    unit = (unit << 4) | chars.next()?.to_digit(16)? as u16;
                }
                unit
            }
            _ => return None,
        });
    }
    Some(out)
}

// Summary lookup propagates a non-primitive error, whereas compactRead
// and active tool hints catch it. Do not merge these source behaviors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitiveError {
    Composite,
    InvalidEncoding,
}

pub(super) fn primitive_value(
    args: &ToolArguments,
    key: &str,
) -> Result<Option<Vec<u16>>, PrimitiveError> {
    let object = serde_json::from_str::<HashMap<String, &RawValue>>(args.as_json())
        .map_err(|_| PrimitiveError::InvalidEncoding)?;
    let Some(value) = object.get(key) else {
        return Ok(None);
    };
    let raw = value.get();
    match raw.as_bytes().first() {
        Some(b'"') => quoted_units(raw)
            .map(Some)
            .ok_or(PrimitiveError::InvalidEncoding),
        Some(b'{' | b'[') => Err(PrimitiveError::Composite),
        Some(b'n') => Ok(None),
        Some(_) => Ok(Some(raw.encode_utf16().collect())),
        None => Err(PrimitiveError::InvalidEncoding),
    }
}

pub(super) fn primitive_hint(args: Option<&ToolArguments>, key: &str) -> Option<Vec<u16>> {
    primitive_value(args?, key).ok().flatten()
}

fn marker(out: &mut Vec<u16>, kind: Family, omitted: usize, args: Option<&ToolArguments>) {
    match kind {
        Family::Read => {
            out.extend(format!("... [历史 read 输出已压缩，省略 {omitted} 行]").encode_utf16());
            if let Some(path) = primitive_hint(args, "path") {
                out.extend("（文件: ".encode_utf16());
                out.extend(path);
                out.extend("）".encode_utf16());
            }
            out.extend(" ...".encode_utf16());
        }
        Family::Command => {
            out.extend(format!("... [历史命令输出已压缩，省略 {omitted} 行] ...").encode_utf16())
        }
        Family::Process => {
            out.extend(format!("... [列表 已压缩，省略 {omitted} 项] ...").encode_utf16())
        }
        Family::Generic => out.extend(
            format!("... [历史工具输出已压缩，已略去 {omitted} 行日志] ...").encode_utf16(),
        ),
        Family::Mutation => unreachable!("mutations only retain a prefix"),
    }
}

/// Exact Kotlin character sequence, including split surrogates created by a
/// prefix cut. No lossy UTF-8 conversion, no redaction, and no size guarantee.
pub fn compact_tool_output_v0460(
    name: Option<&str>,
    args: Option<&ToolArguments>,
    output: &str,
    success: bool,
) -> Vec<u16> {
    compact_iter(name, args, output.encode_utf16(), success)
}

// A prior projection may have split a surrogate. Recompaction must consume
// those exact units, not a lossy reconstruction of the earlier text.
pub(super) fn compact_iter(
    name: Option<&str>,
    args: Option<&ToolArguments>,
    output: impl Iterator<Item = u16> + Clone,
    success: bool,
) -> Vec<u16> {
    let header = if success {
        "【历史执行结果·状态:成功】\n"
    } else {
        "【历史执行结果·状态:失败】\n"
    };
    let mut out: Vec<u16> = header.encode_utf16().collect();
    let kind = family(name);
    let (head, tail, line_limit, prefix) = match kind {
        Family::Read => (6, 4, 12, 600),
        Family::Command => (4, 4, 10, 500),
        Family::Process => (4, 2, 8, 300),
        Family::Generic => (3, 2, 6, 180),
        Family::Mutation => {
            out.extend(output.take(160));
            out.extend("…[文件操作结果已压缩]".encode_utf16());
            return out;
        }
    };
    let normalized = output
        .clone()
        .scan(false, |after_cr, unit| {
            let skip = *after_cr && unit == 10;
            *after_cr = unit == 13;
            Some((!skip).then_some(if unit == 13 { 10 } else { unit }))
        })
        .flatten();
    let count = 1 + normalized.clone().filter(|&unit| unit == 10).count();
    if count <= line_limit {
        out.extend(output.take(prefix));
        if matches!(kind, Family::Generic) {
            out.extend("... [已自动压缩]".encode_utf16());
        }
        return out;
    }
    let mut line = 0;
    for unit in normalized {
        if unit == 10 {
            line += 1;
            if line == head {
                out.push(10);
                marker(&mut out, kind, count - head - tail, args);
                continue;
            }
        }
        if line < head || line >= count - tail {
            out.push(unit);
        }
    }
    out
}
