use tianxuan_runtime_core::pty::BoundedTextBuffer;

fn reference(input: &str, max_bytes: usize, max_lines: Option<usize>) -> (String, bool) {
    for (i, _) in input.char_indices() {
        let tail = &input[i..];
        if tail.len() <= max_bytes && max_lines.is_none_or(|n| tail.matches('\n').count() < n) {
            return (tail.to_owned(), i != 0);
        }
    }
    (String::new(), !input.is_empty())
}

#[test]
fn every_four_part_combination_agrees_with_a_suffix_reference_after_each_append() {
    let alphabet = ["a", "中", "🚀", "\n", "\r", "\0"];
    for mut code in 0..alphabet.len().pow(4) {
        let chunks: [&str; 4] = std::array::from_fn(|_| {
            let s = alphabet[code % alphabet.len()];
            code /= alphabet.len();
            s
        });
        for bytes in 0..=16 {
            for lines in [None, Some(0), Some(1), Some(2), Some(3)] {
                let mut buf = BoundedTextBuffer::new(bytes, lines);
                let mut all = String::new();
                for part in chunks {
                    all.push_str(part);
                    buf.append(part);
                    assert_eq!(
                        buf.snapshot(),
                        reference(&all, bytes, lines),
                        "input={all:?}, bytes={bytes}, lines={lines:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn truncation_is_sticky_until_consume_and_empty_appends_do_not_reset_it() {
    let mut b = BoundedTextBuffer::new(3, None);
    assert!(b.is_empty());
    assert!(!b.truncated());
    b.append("🚀");
    assert!(b.is_empty() && b.truncated());
    b.append("");
    b.append("好");
    assert_eq!(b.snapshot(), ("好".into(), true));
    assert_eq!(b.consume(), ("好".into(), true));
    assert!(b.is_empty() && !b.truncated());
    assert_eq!(b.consume(), (String::new(), false));
    b.append("abc");
    assert_eq!(b.consume(), ("abc".into(), false));
}

#[test]
fn newlines_include_the_final_empty_line_but_not_a_carriage_return() {
    let mut b = BoundedTextBuffer::new(1024, Some(2));
    b.append("one\r\ntwo\r");
    assert_eq!(b.snapshot(), ("one\r\ntwo\r".into(), false));
    b.append("\n");
    assert_eq!(b.consume(), ("two\r\n".into(), true));
    b.append("a\nb\nc\nd");
    assert_eq!(b.consume(), ("c\nd".into(), true));
}

#[test]
fn oversized_blocks_use_whole_scalars_and_evict_every_older_chunk() {
    let mut b = BoundedTextBuffer::new(8, Some(3));
    b.append("old");
    b.append(&format!("{}🚀中abc", "x".repeat(1_000_000)));
    assert_eq!(b.snapshot(), ("中abc".into(), true));
    b.append("🚀");
    assert_eq!(b.consume(), ("abc🚀".into(), true));
    b.append("one\ntwo\nthree\nfour\n");
    assert_eq!(b.consume(), ("ee\nfour\n".into(), true));
}

#[test]
fn many_tiny_reads_cross_the_coalescing_limit_without_losing_utf8() {
    let mut b = BoundedTextBuffer::new(8200, None);
    for _ in 0..14000 {
        b.append("🚀");
    }
    assert_eq!(b.consume(), ("🚀".repeat(2050), true));
}

#[test]
fn defaults_keep_four_mib_and_at_most_ten_thousand_logical_lines() {
    let mut b = BoundedTextBuffer::default();
    b.append(&"x".repeat(4 * 1024 * 1024));
    assert!(!b.truncated());
    b.append("x");
    let (s, dropped) = b.consume();
    assert!(dropped);
    assert_eq!(s.len(), 4 * 1024 * 1024);
    b.append(&"\n".repeat(9999));
    assert!(!b.truncated());
    b.append("\n");
    assert_eq!(b.snapshot(), ("\n".repeat(9999), true));
}
