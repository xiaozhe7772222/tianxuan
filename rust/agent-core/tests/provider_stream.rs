use std::sync::{Arc, Barrier};
use tianxuan_agent_core::{
    provider_retry::{Action, Exit, Observed, Partial, RetryPolicy, Round},
    provider_stream::{
        first_event_timeout_ms, Chunk, Demux, FirstEventGate, ReasoningTiming, StreamBuffer,
        StreamFault, LOOP_NOTICE, MAX_STREAM_REASONING_CHARS, NON_STREAM_CALL_TIMEOUT_MS,
        READ_TIMEOUT_MS, STREAM_CALL_TIMEOUT_MS, STREAM_PUBLISH_INTERVAL_MS,
    },
};

#[test]
fn source_deadlines_and_all_repetition_length_edges_match_the_independent_oracle() {
    let mut counts = (0, 0);
    for line in include_str!("fixtures/stream.tsv").lines().skip(1) {
        let p: Vec<_> = line.split('\t').collect();
        match p[0] {
            "timeout" => {
                assert_eq!(
                    first_event_timeout_ms(p[1].parse().unwrap()),
                    p[3].parse::<i64>().unwrap()
                );
                counts.0 += 1;
            }
            "repeat" => {
                let size = p[1].parse::<usize>().unwrap();
                let n = p[2].parse::<usize>().unwrap();
                let history = "x".repeat(size - 1) + "!";
                let pattern = "a".repeat(n - 1) + "b";
                let mut demux = Demux::default();
                demux.explicit(&history, &mut |_| Ok(())).unwrap();
                demux.explicit(&pattern.repeat(4), &mut |_| Ok(())).unwrap();
                assert_eq!(demux.muted(), p[3].parse::<bool>().unwrap(), "{line}");
                counts.1 += 1;
            }
            _ => panic!("unknown source vector"),
        }
    }
    assert_eq!(counts, (6, 198));
    assert_eq!(
        (
            first_event_timeout_ms(i32::MIN),
            first_event_timeout_ms(i32::MAX)
        ),
        (90_000, 240_000)
    );
    assert_eq!(
        (
            READ_TIMEOUT_MS,
            NON_STREAM_CALL_TIMEOUT_MS,
            STREAM_CALL_TIMEOUT_MS
        ),
        (300_000, 300_000, 0)
    );
}

#[test]
fn first_event_and_timeout_can_never_both_win_even_when_concurrent() {
    for _ in 0..12 {
        let gate = Arc::new(FirstEventGate::default());
        let start = Arc::new(Barrier::new(3));
        let jobs: Vec<_> = [true, false]
            .into_iter()
            .map(|receive| {
                let g = gate.clone();
                let barrier = start.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    if receive {
                        g.received()
                    } else {
                        g.timeout()
                    }
                })
            })
            .collect();
        start.wait();
        let results: Vec<_> = jobs.into_iter().map(|t| t.join().unwrap()).collect();
        assert_ne!(results[0], results[1]);
        assert_eq!(gate.timed_out(), results[1]);
        gate.close();
        assert!(!gate.received());
        assert!(!gate.timeout());
        assert_eq!(gate.timed_out(), results[1]);
    }
}

#[test]
fn closed_empty_stream_prevents_late_watchdog_or_callback() {
    let gate = FirstEventGate::default();
    gate.close();
    gate.close();
    assert!(!gate.timed_out());
    assert!(!gate.received());
    assert!(!gate.timeout());
    let gate = FirstEventGate::default();
    assert!(gate.received());
    assert!(!gate.timeout());
    let gate = FirstEventGate::default();
    assert!(gate.timeout());
    assert!(!gate.received());
    assert!(gate.timed_out());
}

#[test]
fn timing_starts_on_first_reasoning_and_stops_on_first_later_body_or_finish() {
    let mut t = ReasoningTiming::default();
    t.content(1);
    assert_eq!(t.finish(2), None);
    t.reasoning(1000);
    t.reasoning(1200);
    t.content(4800);
    t.content(4900);
    assert_eq!(t.finish(5000), Some(3800));
    assert_eq!(t.finish(7000), Some(3800));
    let mut no_body = ReasoningTiming::default();
    no_body.reasoning(100);
    assert_eq!(no_body.finish(900), Some(800));
    let mut reverse = ReasoningTiming::default();
    reverse.reasoning(5000);
    reverse.content(4000);
    assert_eq!(reverse.finish(5500), Some(0));
}

#[test]
fn publication_requires_new_units_and_interval_clear_resets_both_counters() {
    let mut b = StreamBuffer::default();
    assert_eq!(STREAM_PUBLISH_INTERVAL_MS, 100);
    assert_eq!(b.publish_if_due(1000, 100), None);
    b.append("a");
    assert_eq!(b.publish_if_due(99, 100), None);
    assert_eq!(b.publish_if_due(100, 100), Some(&[97_u16][..]));
    assert_eq!(b.publish_if_due(500, 100), None);
    b.append("b");
    assert_eq!(b.publish_if_due(199, 100), None);
    assert_eq!(b.publish_if_due(200, 100), Some(&[97_u16, 98][..]));
    b.clear();
    b.append("cd");
    assert_eq!(b.publish_if_due(201, 100), Some(&[99_u16, 100][..]));
    b.append("终");
    assert_eq!(b.publish_if_due(202, 100), None);
    assert_eq!(b.lossy_text(), "cd终");
}

#[test]
fn cap_counts_exact_utf16_units_even_for_split_surrogates_or_negative_limit() {
    assert_eq!(MAX_STREAM_REASONING_CHARS, 131_072);
    for cap in [-1, 0, 1, 2, 3, 4, 5] {
        let mut b = StreamBuffer::new(cap);
        b.append("a🌓b");
        b.append("c");
        let expected: Vec<u16> = "a🌓bc".encode_utf16().take(cap.max(0) as usize).collect();
        assert_eq!(b.as_utf16(), expected.as_slice());
        if cap == 2 {
            assert_eq!(b.lossy_text(), "a�");
        }
        let _ = b.publish_if_due(100, 100);
        b.append("frozen");
        assert_eq!(b.publish_if_due(200, 100), None);
    }
}

#[test]
fn every_three_chunk_split_routes_tags_cjk_newlines_and_emoji_in_order() {
    let input = "前🌓<think>内部样本\nX</think>后<think>Y</think>尾";
    let indices: Vec<_> = input
        .char_indices()
        .map(|(i, _)| i)
        .chain([input.len()])
        .collect();
    let mut splits = 0;
    for (i, &a) in indices.iter().enumerate() {
        for &b in &indices[i..] {
            let mut d = Demux::default();
            let mut text = String::new();
            let mut reasoning = String::new();
            let mut emit = |chunk: Chunk<'_>| {
                match chunk {
                    Chunk::Text(s) => text.push_str(s),
                    Chunk::Reasoning(s) => reasoning.push_str(s),
                };
                Ok(())
            };
            for part in [&input[..a], &input[a..b], &input[b..]] {
                d.content(part, &mut emit).unwrap();
            }
            d.flush(&mut emit).unwrap();
            d.flush(&mut emit).unwrap();
            assert_eq!(d.text(), "前🌓后尾");
            assert_eq!(d.text(), text);
            assert_eq!(
                String::from_utf16(d.reasoning_utf16()).unwrap(),
                "内部样本\nXY"
            );
            assert_eq!(String::from_utf16(d.reasoning_utf16()).unwrap(), reasoning);
            splits += 1;
        }
    }
    assert_eq!(splits, indices.len() * (indices.len() + 1) / 2);
}

#[test]
fn incomplete_markers_flush_in_current_channel_and_explicit_chunks_stay_separate() {
    for (input, body, reasoning) in [
        ("x<th", "x<th", ""),
        ("x<think>r</thi", "x", "r</thi"),
        ("<thx>outside", "<thx>outside", ""),
        ("x</think>", "x</think>", ""),
        ("<THINK>", "<THINK>", ""),
        ("<think><think>x</think>y", "y", "<think>x"),
    ] {
        let mut d = Demux::default();
        d.explicit("explicit:", &mut |_| Ok(())).unwrap();
        for ch in input.chars() {
            d.content(&ch.to_string(), &mut |_| Ok(())).unwrap();
        }
        d.flush(&mut |_| Ok(())).unwrap();
        assert_eq!(d.text(), body);
        assert_eq!(
            String::from_utf16(d.reasoning_utf16()).unwrap(),
            format!("explicit:{reasoning}")
        );
    }
}

#[test]
fn storage_cap_does_not_truncate_callbacks_and_notice_emitted_once_even_when_full() {
    let mut d = Demux::new(3);
    let mut emitted = String::new();
    let mut callback = |event: Chunk<'_>| {
        if let Chunk::Reasoning(value) = event {
            emitted.push_str(value);
        }
        Ok(())
    };
    d.explicit("abcd", &mut callback).unwrap();
    d.explicit("ef", &mut callback).unwrap();
    assert_eq!(String::from_utf16(d.reasoning_utf16()).unwrap(), "abc");
    assert_eq!(emitted, "abcdef");
    for cap in [200, 1000] {
        let mut d = Demux::new(cap);
        let history = "x".repeat(199) + "!";
        d.explicit(&history, &mut |_| Ok(())).unwrap();
        let mut notices = 0;
        let mut callback = |event: Chunk<'_>| {
            if let Chunk::Reasoning(value) = event {
                assert_eq!(value, LOOP_NOTICE);
                notices += 1;
            }
            Ok(())
        };
        d.explicit(&"123456789abc".repeat(4), &mut callback)
            .unwrap();
        d.content("<think>muted</think>kept", &mut callback)
            .unwrap();
        d.explicit("muted", &mut callback).unwrap();
        assert_eq!(notices, 1);
        assert!(d.muted());
        assert_eq!(d.text(), "kept");
        assert_eq!(
            String::from_utf16(d.reasoning_utf16()).unwrap(),
            if cap == 200 {
                history
            } else {
                history + LOOP_NOTICE
            }
        );
    }
}

#[test]
fn local_sink_failures_stop_all_future_callbacks_and_cannot_become_network_retries() {
    for failure in [StreamFault::Cancelled, StreamFault::LocalHandling] {
        let mut d = Demux::default();
        assert_eq!(
            d.content("body<think>not emitted", &mut |_| Err(failure)),
            Err(failure)
        );
        assert_eq!(
            d.explicit("later", &mut |_| panic!("late callback")),
            Err(failure)
        );
        assert_eq!(d.flush(&mut |_| panic!("late flush")), Err(failure));
        assert_eq!(d.text(), "body");
        let mut round = Round::new(RetryPolicy::NETWORK_DEFAULT, 100, None);
        let action = round
            .fail(
                failure.into_failure(),
                Observed {
                    active: true,
                    has_body: true,
                    has_knowledge_sources: false,
                    image_count: 0,
                },
            )
            .unwrap();
        assert_eq!(
            action,
            if failure == StreamFault::Cancelled {
                Action::Exit {
                    reason: Exit::Cancelled,
                    partial: Partial::PersistCancelledOrRemove,
                }
            } else {
                Action::Exit {
                    reason: Exit::LocalStreamHandling,
                    partial: Partial::PersistPartial,
                }
            }
        );
        assert_eq!(round.intent(), None);
    }
}
