//! v0.46.0 offline heuristic for possibly dynamic text. Emits only a fixed
//! set of labels, never input snippets, offsets, logs or cache decisions.
//! A hit is not evidence of current data; no hit does not prove stability.
use super::{jvm_letters::LETTER_OR_DIGIT, jvm_nonspacing::NONSPACING};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamicPattern {
    IsoDate,
    ClockTime,
    UnixTimestamp,
    ChineseDate,
    BatteryPercent,
}
impl DynamicPattern {
    pub const ALL: [Self; 5] = [
        Self::IsoDate,
        Self::ClockTime,
        Self::UnixTimestamp,
        Self::ChineseDate,
        Self::BatteryPercent,
    ];
    pub const fn label(self) -> &'static str {
        match self {
            Self::IsoDate => "ISO 日期（YYYY-MM-DD）",
            Self::ClockTime => "时间（HH:MM）",
            Self::UnixTimestamp => "UNIX 时间戳",
            Self::ChineseDate => "中文日期（YYYY年M月D日）",
            Self::BatteryPercent => "实时电量百分比",
        }
    }
}

fn mark(c: char) -> bool {
    let n = c as u32;
    let pos = NONSPACING.partition_point(|&(_, hi)| hi < n);
    NONSPACING.get(pos).is_some_and(|&(lo, _)| lo <= n)
}

// The original regex uses default OpenJDK 21 word boundaries. ASCII word
// characters block a boundary. A nonspacing mark may also block it if a
// letter or digit precedes the run of marks. That backwards base search
// visits UTF-16 indices, including the low unit of supplementary characters.
#[derive(Clone, Copy, Default)]
struct Previous {
    word: bool,
    base: bool,
}
impl Previous {
    fn push(self, c: char) -> Self {
        if c.is_ascii() {
            let base = c.is_ascii_alphanumeric();
            return Self {
                word: base || c == '_',
                base,
            };
        }
        if c.len_utf16() != 1 {
            return Self::default();
        }
        if mark(c) {
            return Self {
                word: self.base,
                base: self.base,
            };
        }
        let unit = c as u16;
        let pos = LETTER_OR_DIGIT.partition_point(|&(_, hi)| hi < unit);
        let base = LETTER_OR_DIGIT.get(pos).is_some_and(|&(lo, _)| lo <= unit);
        Self { word: false, base }
    }
}

// On the right, the preceding matched ASCII digit is always a base.
fn after_digit(next: Option<char>) -> bool {
    match next {
        None => true,
        Some(c) if c.is_ascii() => !c.is_ascii_alphanumeric() && c != '_',
        Some(c) => !mark(c),
    }
}
fn digit(c: Option<char>) -> bool {
    c.is_some_and(|x| x.is_ascii_digit())
}
fn digits(it: &mut impl Iterator<Item = char>, n: usize) -> bool {
    (0..n).all(|_| digit(it.next()))
}

// First digit already consumed. There is no calendar validation.
fn iso(mut it: impl Iterator<Item = char>) -> bool {
    it.next() == Some('0')
        && digits(&mut it, 2)
        && matches!(it.next(), Some('-' | '/'))
        && digits(&mut it, 2)
        && matches!(it.next(), Some('-' | '/'))
        && digits(&mut it, 2)
        && after_digit(it.next())
}

fn optional_digit_then(it: &mut impl Iterator<Item = char>, separator: char) -> bool {
    let next = it.next();
    next == Some(separator) || (digit(next) && it.next() == Some(separator))
}

fn time(mut it: impl Iterator<Item = char>) -> bool {
    // The optional seconds cannot change "contains": a colon following
    // two minute digits already supplies the boundary for the short form.
    optional_digit_then(&mut it, ':') && digits(&mut it, 2) && after_digit(it.next())
}

fn timestamp(mut it: impl Iterator<Item = char> + Clone) -> bool {
    // Both explicit 17 alternatives are included in 1[6-9].
    matches!(it.next(), Some('6'..='9'))
        && digits(&mut it, 8)
        && (after_digit(it.clone().next()) || (digits(&mut it, 3) && after_digit(it.next())))
}

fn chinese(mut it: impl Iterator<Item = char>) -> bool {
    digits(&mut it, 3)
        && it.next() == Some('年')
        && digit(it.next())
        && optional_digit_then(&mut it, '月')
        && digit(it.next())
        && optional_digit_then(&mut it, '日')
}

fn marker_eq(c: char, expected: char) -> bool {
    // Exact for the eight distinct marker characters, not general folding.
    c.eq_ignore_ascii_case(&expected)
}

fn battery(first: char, mut it: impl Iterator<Item = char>) -> bool {
    let tail = match first {
        '电' => "量",
        'b' | 'B' => "attery",
        _ => return false,
    };
    if !tail
        .chars()
        .all(|expected| it.next().is_some_and(|c| marker_eq(c, expected)))
    {
        return false;
    }
    // Up to 20 non-LF code points, 1..3 ASCII digits, then a literal %.
    // Earlier digits and percent signs can themselves be part of the gap.
    let mut run = 0;
    for (pos, c) in it.take(24).enumerate() {
        if c == '\n' {
            break;
        }
        if c == '%' && run > 0 && pos - run <= 20 {
            return true;
        }
        run = if c.is_ascii_digit() {
            (run + 1).min(3)
        } else {
            0
        };
    }
    false
}

fn scan(mut it: impl Iterator<Item = char> + Clone) -> Vec<DynamicPattern> {
    let mut previous = Previous::default();
    let mut found = [false; 5];
    while let Some(c) = it.next() {
        if c.is_ascii_digit() {
            if !previous.word {
                if !found[0] && c == '2' {
                    found[0] = iso(it.clone());
                }
                if !found[1] {
                    found[1] = time(it.clone());
                }
                if !found[2] && c == '1' {
                    found[2] = timestamp(it.clone());
                }
            }
            if !found[3] {
                found[3] = chinese(it.clone());
            }
        } else if !found[4] && matches!(c, '电' | 'b' | 'B') {
            found[4] = battery(c, it.clone());
        }
        if found == [true; 5] {
            break;
        }
        previous = previous.push(c);
    }
    DynamicPattern::ALL
        .into_iter()
        .zip(found)
        .filter_map(|(issue, yes)| yes.then_some(issue))
        .collect()
}

/// Scan a caller-provided string with bounded lookahead. Empty and blank
/// inputs cannot satisfy any of the five patterns. No prompt is constructed.
pub fn detect_dynamic_system_prompt_patterns_v0460(text: &str) -> Vec<DynamicPattern> {
    scan(text.chars())
}

/// Also accept isolated JVM surrogate units. For these five tests each is
/// equivalent to one non-word, non-mark, non-LF replacement character.
pub fn detect_dynamic_utf16_v0460(units: &[u16]) -> Vec<DynamicPattern> {
    scan(
        char::decode_utf16(units.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    const FIXTURE: &str = include_str!("../../tests/fixtures/dynamic.tsv");

    fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
        FIXTURE
            .lines()
            .map(|s| s.split('\t').collect::<Vec<_>>())
            .filter(move |r| r[0] == kind)
    }
    fn scalar(code: u32) -> char {
        char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
    }

    #[test]
    fn all_jvm_code_points_match_each_of_five_word_boundary_probes() {
        let mut hash = Sha256::new();
        let mut counts = [0_u32; 5];
        let mut next = 0_u32;
        for row in rows("word-run") {
            let start = row[1].parse::<u32>().unwrap();
            let end = row[2].parse::<u32>().unwrap();
            let mask = row[3].parse::<u8>().unwrap();
            assert_eq!(start, next);
            assert!(end >= start);
            for code in start..=end {
                let c = scalar(code);
                let bare = Previous::default().push(c);
                let with_base = Previous::default().push('a').push(c);
                let tests = [
                    !bare.word,
                    after_digit(Some(c)),
                    !with_base.word,
                    !bare.push('\u{300}').word,
                    !with_base.push('\u{300}').word,
                ];
                let mut flags = 0_u8;
                for (index, yes) in tests.into_iter().enumerate() {
                    if yes {
                        counts[index] += 1;
                        flags |= 1 << index;
                    }
                }
                assert_eq!(flags, mask, "U+{code:04X}");
                hash.update([flags]);
            }
            next = end + 1;
        }
        let summary = rows("word").next().unwrap();
        assert_eq!(next, 0x110000);
        assert_eq!(summary[1], next.to_string());
        assert_eq!(summary[2], counts.map(|n| n.to_string()).join(","));
        assert_eq!(summary[3], format!("{:x}", hash.finalize()));
    }

    #[test]
    fn all_eight_literal_marker_equivalence_sets_match_jvm_ignore_case() {
        let mut records = rows("fold");
        for expected in "batery电量".chars() {
            let row = records.next().unwrap();
            assert_eq!(row[1], (expected as u32).to_string());
            let actual = (0..=0x10ffff)
                .filter(|&n| marker_eq(scalar(n), expected))
                .map(|n| n.to_string())
                .collect::<Vec<_>>();
            assert_eq!(row[2], actual.join(","));
        }
        assert!(records.next().is_none());
    }
}
