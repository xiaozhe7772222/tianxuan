use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use tianxuan_agent_core::context::dynamic::{
    detect_dynamic_system_prompt_patterns_v0460 as scan, detect_dynamic_utf16_v0460 as scan16,
    DynamicPattern::{self, *},
};

const FIXTURE: &str = include_str!("fixtures/dynamic.tsv");
fn rows(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    FIXTURE
        .lines()
        .map(|s| s.split('\t').collect::<Vec<_>>())
        .filter(move |r| r[0] == kind)
}

fn units(hex: &str) -> Vec<u16> {
    if hex == "-" {
        return vec![];
    }
    assert_eq!(hex.len() % 4, 0);
    (0..hex.len())
        .step_by(4)
        .map(|i| u16::from_str_radix(&hex[i..i + 4], 16).unwrap())
        .collect()
}

fn expected(mask: u8) -> Vec<DynamicPattern> {
    assert!(mask <= 31);
    DynamicPattern::ALL
        .into_iter()
        .enumerate()
        .filter_map(|(i, issue)| (mask & (1 << i) != 0).then_some(issue))
        .collect()
}

#[test]
fn exact_labels_once_in_source_order_for_all_ordered_subsets_and_duplicates() {
    let labels = rows("labels").next().unwrap();
    assert_eq!(labels[1..], DynamicPattern::ALL.map(DynamicPattern::label));
    let examples: Vec<_> = rows("example")
        .enumerate()
        .map(|(i, row)| {
            assert_eq!(row[1], i.to_string());
            String::from_utf16(&units(row[2])).unwrap()
        })
        .collect();
    assert_eq!(examples.len(), 5);
    let mut seen = HashSet::new();
    for row in rows("order") {
        let repeats = row[2].parse::<usize>().unwrap();
        assert!((1..=2).contains(&repeats));
        let ids: Vec<usize> = if row[1] == "-" {
            vec![]
        } else {
            row[1].split(',').map(|n| n.parse().unwrap()).collect()
        };
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
        let text = ids
            .iter()
            .map(|&i| examples[i].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let input = vec![text; repeats].join(" ");
        assert!(seen.insert((ids, repeats)));
        let answer = expected(row[3].parse().unwrap());
        assert_eq!(scan(&input), answer);
        assert_eq!(scan16(&input.encode_utf16().collect::<Vec<_>>()), answer);
    }
    assert_eq!(seen.len(), 652);
}

#[test]
fn exact_hits_and_misses_for_utf16_blank_combining_and_unpaired_surrogate_inputs() {
    let (mut hits, mut misses, mut isolated) = (0, 0, 0);
    for (i, row) in rows("sample").enumerate() {
        assert_eq!(row[1], i.to_string());
        let input = units(row[2]);
        let answer = expected(row[3].parse().unwrap());
        assert_eq!(scan16(&input), answer, "sample {i}");
        if answer.is_empty() {
            misses += 1;
        } else {
            hits += 1;
        }
        match String::from_utf16(&input) {
            Ok(text) => assert_eq!(scan(&text), answer, "sample {i}"),
            Err(_) => isolated += 1,
        }
    }
    assert_eq!((hits, misses, isolated), (23, 23, 3));
}

#[test]
fn every_cartesian_case_compares_its_own_mask_including_45494_nonmatches() {
    let axes: HashMap<_, Vec<_>> = rows("axis")
        .map(|r| (r[1], r[2].split(',').map(units).collect()))
        .collect();
    let mut seen = HashSet::new();
    let mut total = 0;
    let mut total_misses = 0;
    for row in rows("matrix") {
        let name = row[1];
        assert!(seen.insert(name));
        let dimensions: Vec<_> = row[2].split(',').map(|key| &axes[key]).collect();
        let count = dimensions.iter().map(|axis| axis.len()).product::<usize>();
        assert_eq!(row[3], count.to_string());
        let mut masks = vec![];
        for block in rows("expected").filter(|r| r[1] == name) {
            assert_eq!(block[2], masks.len().to_string());
            masks.extend(block[3].chars().map(|c| c.to_digit(32).unwrap() as u8));
        }
        assert_eq!(masks.len(), count);
        let mut hash = Sha256::new();
        let mut misses = 0;
        let mut indices = vec![0; dimensions.len()];
        let mut input = Vec::new();
        for (index, mask) in masks.into_iter().enumerate() {
            let mut remaining = index;
            for (dimension, slot) in dimensions.iter().zip(&mut indices).rev() {
                *slot = remaining % dimension.len();
                remaining /= dimension.len();
            }
            input.clear();
            for (axis, &slot) in dimensions.iter().zip(&indices) {
                input.extend_from_slice(&axis[slot]);
            }
            let actual = scan16(&input);
            assert_eq!(actual, expected(mask), "{name} #{index}, axes {indices:?}");
            assert_eq!(
                actual,
                scan(&String::from_utf16(&input).unwrap()),
                "{name} #{index}"
            );
            if actual.is_empty() {
                misses += 1;
            }
            hash.update([mask]);
        }
        assert_eq!(row[4], format!("{:x}", hash.finalize()));
        assert_eq!(row[5], misses.to_string());
        total += count;
        total_misses += misses;
    }
    assert_eq!((seen.len(), total, total_misses), (7, 48479, 45494));
}

#[test]
fn bounded_shapes_are_not_calendar_clock_or_timestamp_validation() {
    assert_eq!(
        scan("2099/99-88 39:85 0000年0月0日"),
        [IsoDate, ClockTime, ChineseDate]
    );
    assert_eq!(scan("a02:30:47"), [ClockTime]); // inner 30:47
    assert_eq!(scan("1:23:45suffix"), [ClockTime]); // short form before colon
    assert_eq!(scan("x12026年1月2日y"), [ChineseDate]);
    for bad in [
        "1999-12-31",
        "2023-1-01",
        "2023-01-1",
        "２0２１年1月1日",
        "1:3",
        "1500000000",
        "2000000000",
        "17000000000",
        "170000000000",
        "17000000000000",
        "_1600000000",
        "1900000000000_",
        "١٧٠٠٠٠٠٠٠٠",
    ] {
        assert!(scan(bad).is_empty());
    }
    for good in ["1600000000", "1700000000", "1800000000000", "1900000000000"] {
        assert_eq!(scan(good), [UnixTimestamp]);
    }
}

#[test]
fn openjdk_21_word_boundaries_distinguish_side_base_and_code_unit_width() {
    for hit in [
        "中12:00é",
        "_\u{300}12:00",
        "\u{300}12:00",
        "a\u{e0100}12:00",
        "\u{20000}\u{300}12:00",
        "12:00\u{20dd}",
    ] {
        assert_eq!(scan(hit), [ClockTime]);
    }
    for miss in [
        "a12:00",
        "12:00_",
        "中\u{300}12:00",
        "12:00\u{300}",
        "a\u{300}\u{300}12:00",
        "12:00\u{e0100}",
    ] {
        assert!(scan(miss).is_empty());
    }
}

#[test]
fn battery_gap_counts_code_points_not_utf16_units_and_only_lf_breaks_it() {
    for hit in [
        format!("battery{}123%", "😀".repeat(20)),
        format!("电量{}%", "7".repeat(23)),
        "BaTteRy\r1%".into(),
        "电量\u{2028}0%".into(),
        "battery%1%".into(),
        "电量-1%".into(),
    ] {
        assert_eq!(scan(&hit), [BatteryPercent]);
    }
    for miss in [
        format!("battery{}1%", "😀".repeat(21)),
        format!("电量{}%", "7".repeat(24)),
        "BATTERY\n1%".into(),
        "电量1 %".into(),
        "battery0％".into(),
        "电量１%".into(),
    ] {
        assert!(scan(&miss).is_empty());
    }
}

#[test]
fn long_runs_do_not_recurse_or_turn_a_negative_result_into_a_cache_guarantee() {
    let marks = "\u{300}".repeat(80000);
    assert!(scan(&format!("a{marks}11:22")).is_empty());
    assert_eq!(scan(&format!("_{marks}11:22")), [ClockTime]);
    assert!(scan(&"battery".repeat(10000)).is_empty());
}
