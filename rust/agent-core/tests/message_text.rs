use serde_json::Value;
use sha2::{Digest, Sha256};
use tianxuan_agent_core::message::text::{
    assistant_context_v0460, encode_call_v0460, omit_generated_images_v0460,
};
use tianxuan_agent_core::provider_response::strip_think_tags;

const FIXTURE: &str = include_str!("fixtures/message-text.tsv");

#[test]
fn every_jvm_text_transform_matches_including_wrappers_and_malformed_values() {
    let mut count = 0;
    for row in FIXTURE
        .lines()
        .filter_map(|line| line.strip_prefix("text\t"))
    {
        let (input, omitted, stripped, projected): (String, String, Option<String>, String) =
            serde_json::from_str(row).unwrap();
        assert_eq!(omit_generated_images_v0460(&input), omitted, "omit {count}");
        assert_eq!(strip_think_tags(Some(&input)), stripped, "strip {count}");
        assert_eq!(
            assistant_context_v0460(&input),
            projected,
            "project {count}"
        );
        count += 1;
    }
    assert_eq!(count, 46);
}

#[test]
fn jvm_text_encoding_quotes_names_but_preserves_untrusted_argument_text() {
    let mut count = 0;
    for row in FIXTURE
        .lines()
        .filter_map(|line| line.strip_prefix("encode\t"))
    {
        let [name, args, expected]: [String; 3] = serde_json::from_str(row).unwrap();
        assert_eq!(encode_call_v0460(&name, &args), expected, "encode {count}");
        count += 1;
    }
    assert_eq!(count, 9);
    let value = encode_call_v0460("fixture", "\u{1c}\u{a0}");
    assert_eq!(
        value,
        r#"[[tool_call]]{"name":"fixture","arguments":{}}[[/tool_call]]"#
    );
}

#[test]
fn one_million_character_generated_image_matches_the_original_kotlin_test() {
    let encoded = FIXTURE
        .lines()
        .find_map(|line| line.strip_prefix("large\t"))
        .unwrap();
    let expected: String = serde_json::from_str(encoded).unwrap();
    let payload = "A".repeat(1_000_000);
    let input = format!("完成：![图](data:image/png;base64,{payload}) 请继续");
    assert_eq!(omit_generated_images_v0460(&input), expected);
    assert!(!expected.contains(&payload[..64]));
    assert!(expected.contains("生成了一张图片"));
    assert!(expected.contains("请继续"));
}

#[test]
fn heuristic_fallbacks_are_not_a_security_or_redaction_boundary() {
    let only = "<think>fixture only</think>";
    assert!(strip_think_tags(Some(only)).is_none());
    assert_eq!(assistant_context_v0460(only), only);
    assert_eq!(assistant_context_v0460("   "), "   ");
    let malformed = r#""b64_json":"ignored\"retained" trailing"#;
    assert_eq!(
        omit_generated_images_v0460(malformed),
        r#""b64_json":"[图片二进制已省略]"retained" trailing"#
    );
    assert_eq!(
        omit_generated_images_v0460("data:audio/fake"),
        "data:audio/fake"
    );
}

#[test]
fn all_zero_to_four_fragment_combinations_match_independent_jvm_digests() {
    let raw = FIXTURE
        .lines()
        .find_map(|line| line.strip_prefix("fragments\t"))
        .unwrap();
    let alphabet: Vec<String> = serde_json::from_str(raw).unwrap();
    assert_eq!(alphabet.len(), 10);
    let mut covered = 0;
    let mut lengths = 0;
    for row in FIXTURE
        .lines()
        .filter_map(|line| line.strip_prefix("matrix\t"))
    {
        let mut columns = row.split('\t');
        let len = columns.next().unwrap().parse::<u32>().unwrap();
        assert_eq!(len, lengths);
        lengths += 1;
        let count = alphabet.len().pow(len);
        assert_eq!(count, columns.next().unwrap().parse::<usize>().unwrap());
        let mut hash = Sha256::new();
        for ordinal in 0..count {
            let mut input = String::new();
            for position in (0..len).rev() {
                input.push_str(&alphabet[ordinal / alphabet.len().pow(position) % alphabet.len()]);
            }
            let result = omit_generated_images_v0460(&input);
            hash.update(Value::String(result).to_string());
            hash.update(b"\n");
        }
        assert_eq!(
            format!("{:x}", hash.finalize()),
            columns.next().unwrap(),
            "length {len}"
        );
        assert!(columns.next().is_none());
        covered += count;
    }
    assert_eq!((lengths, covered), (5, 11111));
}

#[test]
fn many_adjacent_payloads_do_not_skip_or_duplicate_surrounding_text() {
    let input = "A![img](data:image/x)B\"b64_json\":\"C\"D".repeat(8192);
    let output = omit_generated_images_v0460(&input);
    let expected = "A[助手生成了一张图片；图片二进制已从模型上下文中省略]B\"b64_json\":\"[图片二进制已省略]\"D".repeat(8192);
    assert_eq!(output.len(), expected.len());
    assert!(output == expected);
}
