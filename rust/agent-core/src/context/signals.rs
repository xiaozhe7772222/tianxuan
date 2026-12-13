//! Candidate strings for the deterministic v0.46.0 summary. The original
//! heuristic mixes user and assistant text, and a substring is not proof of
//! a decision or instruction. Origin is descriptive, never authority.
use super::compact::kotlin_lines;
use crate::message::{
    text::{marker_char, omit_generated_images_v0460},
    HarnessMessage,
};
use crate::task::jvm_whitespace;
use std::collections::{HashSet, VecDeque};

const CONSTRAINTS: [&str; 9] = [
    "必须",
    "不得",
    "禁止",
    "不能",
    "严禁",
    "要求",
    "must",
    "never",
    "should not",
];
const DECISIONS: [&str; 8] = [
    "决定", "采用", "改为", "选择", "方案", "decision", "use", "采用",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoricalRole {
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Line(usize),
    Utf16Offset(usize),
}

/// Positions are zero-based in the *projected* text of the first matching
/// historical row after assistant-generated image omission.
pub struct Candidate {
    pub row: usize,
    pub role: HistoricalRole,
    pub position: Position,
    pub text: Vec<u16>,
}

pub struct Signals {
    pub constraints: Vec<Candidate>,
    pub decisions: Vec<Candidate>,
    /// Opaque text matches, never opened or resolved as filesystem paths.
    pub files: Vec<Candidate>,
}

// Equivalent to distinct().toList().takeLast(n): an evicted earlier value
// stays in the seen set and cannot come back as a later duplicate.
#[derive(Default)]
struct Distinct<const N: usize> {
    seen: HashSet<Vec<u16>>,
    tail: VecDeque<Candidate>,
}

impl<const N: usize> Distinct<N> {
    fn insert(&mut self, candidate: Candidate) {
        if !self.seen.insert(candidate.text.clone()) {
            return;
        }
        if self.tail.len() == N {
            self.tail.pop_front();
        }
        self.tail.push_back(candidate);
    }
}

fn regex_space(unit: u16) -> bool {
    matches!(unit, 9..=13 | 32)
}

// The pinned JVM regex uses ASCII \s; trim uses Kotlin Char.isWhitespace.
// Check markers on the original line before either normalization step.
fn normalized(line: &str) -> Vec<u16> {
    let mut out = Vec::new();
    let mut whitespace = false;
    for unit in line.trim_matches(jvm_whitespace).encode_utf16() {
        if regex_space(unit) {
            if whitespace {
                continue;
            }
            whitespace = true;
            out.push(32);
        } else {
            whitespace = false;
            out.push(unit);
        }
        if out.len() == 220 {
            break;
        }
    }
    out
}

fn delimiter(unit: u16) -> bool {
    regex_space(unit) || matches!(unit, 41 | 44 | 59 | 93 | 0x3002 | 0xff0c | 0xff1b)
}

fn ascii_prefix(units: &[u16], prefix: &[u8]) -> bool {
    units.len() >= prefix.len()
        && units
            .iter()
            .zip(prefix)
            .all(|(&actual, &expected)| actual == u16::from(expected))
}

fn path_prefix(units: &[u16]) -> Option<usize> {
    match units {
        [47, ..] if ascii_prefix(units, b"/workspace") => Some(10),
        [47, ..] if ascii_prefix(units, b"/sdcard") => Some(7),
        [65..=90 | 97..=122, 58, 47 | 92, ..] => Some(3),
        _ => None,
    }
}

fn collect_paths(row: usize, role: HistoricalRole, text: &str, files: &mut Distinct<24>) {
    let units: Vec<_> = text.encode_utf16().take(4000).collect();
    let mut start = 0;
    while start < units.len() {
        let Some(prefix) = path_prefix(&units[start..]) else {
            start += 1;
            continue;
        };
        let mut end = start + prefix;
        while end < units.len() && !delimiter(units[end]) {
            end += 1;
        }
        if end == start + prefix {
            start += 1;
            continue;
        }
        files.insert(Candidate {
            row,
            role,
            position: Position::Utf16Offset(start),
            text: units[start..end.min(start + 180)].to_vec(),
        });
        // Greedy non-overlapping match, even when only 180 units are kept.
        start = end;
    }
}

pub fn collect_signals_v0460(messages: &[HarnessMessage]) -> Signals {
    let mut constraints = Distinct::<16>::default();
    let mut decisions = Distinct::<16>::default();
    let mut files = Distinct::<24>::default();
    for (row, message) in messages.iter().enumerate() {
        let projected;
        let (role, text) = match message {
            HarnessMessage::UserMessage(m) => (HistoricalRole::User, m.text.as_str()),
            HarnessMessage::AssistantText(m) => {
                projected = omit_generated_images_v0460(&m.text);
                (HistoricalRole::Assistant, projected.as_str())
            }
            _ => continue,
        };
        for (index, line) in kotlin_lines(text).enumerate() {
            let folded: String = line.chars().map(marker_char).collect();
            let constraint = CONSTRAINTS.iter().any(|marker| folded.contains(marker));
            let decision = DECISIONS.iter().any(|marker| folded.contains(marker));
            if !constraint && !decision {
                continue;
            }
            let text = normalized(line);
            if text
                .iter()
                .all(|&unit| char::from_u32(u32::from(unit)).is_some_and(jvm_whitespace))
            {
                continue;
            }
            let new = |text| Candidate {
                row,
                role,
                position: Position::Line(index),
                text,
            };
            if constraint {
                constraints.insert(new(text.clone()));
            }
            if decision {
                decisions.insert(new(text));
            }
        }
        collect_paths(row, role, text, &mut files);
    }
    Signals {
        constraints: constraints.tail.into(),
        decisions: decisions.tail.into(),
        files: files.tail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
        include_str!("../../tests/fixtures/signals.tsv")
            .lines()
            .map(|line| line.split('\t').collect::<Vec<_>>())
            .filter(move |r| r[0] == kind)
    }

    #[test]
    fn both_marker_lists_and_all_35_jvm_case_equivalence_classes_are_exact() {
        let groups = rows("markers")
            .map(|r| serde_json::from_str::<Vec<String>>(r[2]).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(groups[0], CONSTRAINTS);
        assert_eq!(groups[1], DECISIONS);
        let mut alphabet = Vec::new();
        for c in CONSTRAINTS
            .into_iter()
            .chain(DECISIONS)
            .flat_map(str::chars)
        {
            if !alphabet.contains(&c) {
                alphabet.push(c);
            }
        }
        assert_eq!(alphabet.len(), 35);
        assert_eq!(rows("casefold").count(), 35);
        for (expected, row) in alphabet.into_iter().zip(rows("casefold")) {
            assert_eq!(u32::from(expected).to_string(), row[1]);
            let actual: Vec<_> = (0..=65535u32)
                .filter(|&n| char::from_u32(n).is_some_and(|c| marker_char(c) == expected))
                .map(|n| n.to_string())
                .collect();
            assert_eq!(actual.join(","), row[2]);
        }
    }

    #[test]
    fn all_utf16_units_match_jvm_regex_space_and_excluded_path_tail_sets() {
        for (kind, predicate) in [
            ("spaces", regex_space as fn(u16) -> bool),
            ("delimiters", delimiter),
        ] {
            let actual = (u16::MIN..=u16::MAX)
                .filter(|&c| predicate(c))
                .map(|n| n.to_string())
                .collect::<Vec<_>>();
            assert_eq!(actual.join(","), rows(kind).next().unwrap()[1]);
        }
    }
}
