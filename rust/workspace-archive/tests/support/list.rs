use super::{render, signature, Inputs, NAMES};
use tianxuan_workspace_archive::{
    list::{list_after_read, ListError},
    observe::{observe_batch, BatchError, Decision, Display, Initial, Outcome, Row},
    order::{KeyError, SortError},
    project::{Failure, Hidden, InitialNames},
    projection::{InvalidObservation, Observation, Pass, Visibility},
    size,
};

const SIGMA: [&str; 15] = [
    "A-Σ", "A1Σ", "A_Σ", "A.Σ", "A Σ", "Σ", "σ", "ς", "ΟΣ", "ος", "οσ", "Ος", "ΟΣΑ", "ΟσΑ", "𐐀Σ",
];
const WIDE: [&str; 15] = [
    "\u{e000}", "𐐀", "𐐨", "ｋ", "Ｋ", "K", "K", "k", "Å", "Å", "a\u{30a}", "10", "2", "ß", "SS",
];

fn rename(profile: &str, rows: &mut [Row<'_>]) {
    let names = match profile {
        "N" => NAMES,
        "S" => SIGMA,
        "W" => WIDE,
        _ => panic!("profile"),
    };
    for (row, name) in rows.iter_mut().zip(names) {
        row.entity.name = name;
    }
}

fn contexts(profile: &str, count: usize) -> Vec<Option<&'static [usize]>> {
    if profile != "S" {
        return Vec::new();
    }
    // Original ROOT word boundary observations for this fixed name vector.
    (0..count)
        .map(|row| match row {
            0..=3 | 12 | 14 => Some(&[0, 3][..]),
            4 => Some(&[0, 1, 2, 3][..]),
            5 => Some(&[0, 1][..]),
            8 => Some(&[0, 2][..]),
            _ => None,
        })
        .collect()
}

fn join(text: Vec<String>, delimiter: &str) -> String {
    if text.is_empty() {
        "-".into()
    } else {
        text.join(delimiter)
    }
}
fn calls(order: &[usize], decisions: &[Decision]) -> String {
    join(
        order
            .iter()
            .map(|&i| format!("{i}:{}", signature(decisions[i].outcome)))
            .collect(),
        ",",
    )
}
fn shown(views: &[Display<'_>]) -> String {
    join(views.iter().map(|v| v.row.to_string()).collect(), ",")
}
fn first_throw(order: &[usize], decisions: &[Decision]) -> Option<usize> {
    order
        .iter()
        .copied()
        .find(|&i| matches!(decisions[i].outcome, Outcome::Suppressed(_)))
}

#[test]
fn original_observe_and_list_suffixes_on_the_same_rows_and_observations() {
    let inputs = Inputs::new();
    let (mut batches, mut total, mut aborted) = (0, 0, 0);
    let (mut visits, mut displayed, mut null, mut suppressed) = (0, 0, 0, 0);
    let (mut order_diff, mut view_diff, mut throw_diff) = (0, 0, 0);
    for line in include_str!("../../evidence/list.tsv").lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        assert_eq!(c.len(), 8);
        let mut rows = inputs.rows(c[1]);
        rename(c[0], &mut rows);
        let boundaries = contexts(c[0], rows.len());
        batches += 1;
        total += rows.len();
        let (observed, listed) = match (observe_batch(&rows), list_after_read(&rows, &boundaries)) {
            (Ok(a), Ok(b)) => (a, b),
            (
                Err(BatchError::DirectoryThrew { row }),
                Err(ListError::Batch(BatchError::DirectoryThrew { row: second })),
            ) => {
                assert_eq!(row, second);
                assert_eq!(c[3], format!("!{row}"));
                assert_eq!(&c[4..], &["-", "-", "-", "-"]);
                aborted += 1;
                continue;
            }
            _ => panic!("unexpected failure: {line}"),
        };
        assert_eq!(c[3], "ok");
        assert_eq!(listed.decisions(), observed.decisions(), "{line}");
        let order: Vec<_> = observed
            .decisions()
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.visibility.retained().then_some(i))
            .collect();
        let sorted = listed.conversion_order();
        let mut ordinals = sorted.to_vec();
        ordinals.sort_unstable();
        assert_eq!(ordinals, order);
        assert_eq!(calls(&order, observed.decisions()), c[4], "{line}");
        assert_eq!(calls(sorted, listed.decisions()), c[5], "{line}");
        assert_eq!(shown(observed.displayed()), c[6], "{line}");
        assert_eq!(
            join(listed.displayed().iter().map(render).collect(), "|"),
            c[7],
            "{line}"
        );
        for display in listed.displayed() {
            let same = observed
                .displayed()
                .iter()
                .find(|view| view.row == display.row)
                .unwrap();
            assert_eq!(render(same), render(display));
            assert_eq!(same.review, display.review);
        }
        assert_eq!(observed.displayed().len(), listed.displayed().len());
        for &i in sorted {
            match listed.decisions()[i].outcome {
                Outcome::Filtered => panic!("filtered row reached conversion"),
                Outcome::Displayed => displayed += 1,
                Outcome::ReturnedNull(_) => null += 1,
                Outcome::Suppressed(_) => suppressed += 1,
            }
        }
        visits += sorted.len();
        order_diff += usize::from(order != sorted);
        view_diff += usize::from(shown(listed.displayed()) != c[6]);
        throw_diff += usize::from(
            first_throw(&order, observed.decisions()) != first_throw(sorted, listed.decisions()),
        );
    }
    assert_eq!((batches, total, aborted), (1776, 4477, 149));
    assert_eq!(
        (visits, displayed, null, suppressed),
        (3091, 979, 716, 1396)
    );
    assert_eq!((order_diff, view_diff, throw_diff), (908, 206, 279));
}

#[test]
fn sort_before_null_and_caught_failure_preserves_the_tie_and_later_success() {
    let inputs = Inputs::new();
    let rows = inputs.rows("AgAdAnAf");
    let observed = observe_batch(&rows).unwrap();
    let listed = list_after_read(&rows, &[]).unwrap();
    assert_eq!(listed.conversion_order(), [3, 1, 2, 0]);
    assert_eq!(shown(observed.displayed()), "0,3");
    assert_eq!(shown(listed.displayed()), "3,0");
    assert_eq!(
        listed.decisions()[1].outcome,
        Outcome::Suppressed(Failure::DirectoryThrew)
    );
    assert_eq!(
        listed.decisions()[2].outcome,
        Outcome::ReturnedNull(Hidden::ListingUnavailable)
    );
    assert_eq!(listed.displayed()[0].fields.name, " 四 ");
    assert_eq!(listed.displayed()[1].fields.name, "Zulu");
    assert_eq!(rows[0].entity.name, "Zulu");
}

#[test]
fn missing_context_on_a_would_be_null_or_throw_row_is_not_suppressed() {
    let inputs = Inputs::new();
    for code in ["AgAe", "AgAn", "AgAt", "AgAd", "AgAz"] {
        let mut rows = inputs.rows(code);
        rows[1].entity.name = "A-Σ";
        let observed = observe_batch(&rows).unwrap();
        assert_eq!(shown(observed.displayed()), "0");
        assert_eq!(
            list_after_read(&rows, &[]).err(),
            Some(ListError::Order(SortError::Key {
                row: 1,
                reason: KeyError::WordBoundariesRequired
            }))
        );
        let listed = list_after_read(&rows, &[None, Some(&[0, 3])]).unwrap();
        assert_eq!(listed.conversion_order(), [1, 0]);
        assert_eq!(listed.decisions(), observed.decisions());
        assert_eq!(shown(listed.displayed()), "0");
    }
}

#[test]
fn initial_filter_error_precedes_context_then_conversion_validation() {
    let inputs = Inputs::new();
    let mut rows = inputs.rows("AgAa!z");
    rows[0].entity.name = "AΣ";
    rows[0].conversion.size_nodes = &[];
    rows[1].initial = Initial::Observed(Observation::Directory {
        collecting: Some("bad"),
        filtering: None,
    });
    assert_eq!(
        list_after_read(&rows, &[None]).err(),
        Some(ListError::Batch(BatchError::DirectoryThrew { row: 2 }))
    );
    assert_eq!(
        list_after_read(&rows[..2], &[None]).err(),
        Some(ListError::Batch(BatchError::InvalidProjection(
            InvalidObservation {
                row: 1,
                pass: Pass::Collecting
            }
        )))
    );
    rows[1].initial = rows[0].initial;
    assert_eq!(
        list_after_read(&rows[..2], &[None]).err(),
        Some(ListError::ContextCount {
            rows: 2,
            contexts: 1
        })
    );
    assert_eq!(
        list_after_read(&rows[..2], &[Some(&[1, 2]), None]).err(),
        Some(ListError::Order(SortError::Key {
            row: 0,
            reason: KeyError::InvalidWordBoundaries
        }))
    );
    assert_eq!(
        list_after_read(&rows[..2], &[Some(&[0, 2]), None]).err(),
        Some(ListError::Batch(BatchError::InvalidConversion {
            row: 0,
            reason: Failure::Size(size::Error::EmptySnapshot)
        }))
    );
}

#[test]
fn different_visit_order_rejects_the_first_reached_malformed_snapshot_in_each_path() {
    let inputs = Inputs::new();
    let mut rows = inputs.rows("AgAgAf");
    rows[0].conversion.initial_names = InitialNames::Returned(&["bad/name"]);
    rows[1].conversion.size_nodes = &[];
    assert_eq!(
        observe_batch(&rows).err(),
        Some(BatchError::InvalidConversion {
            row: 0,
            reason: Failure::InvalidDirectName { index: 0 }
        })
    );
    assert_eq!(
        list_after_read(&rows, &[]).err(),
        Some(ListError::Batch(BatchError::InvalidConversion {
            row: 1,
            reason: Failure::Size(size::Error::EmptySnapshot)
        }))
    );
}

#[test]
fn a_filtered_sigma_parent_is_not_resurrected_after_the_child_throws() {
    let inputs = Inputs::new();
    let mut rows = inputs.rows("AgBzPg0a");
    rows[0].entity.name = "Σ";
    rows[0].conversion.size_nodes = &[];
    rows[3].entity.name = "AΣ";
    let listed = list_after_read(&rows, &[]).unwrap();
    assert_eq!(listed.conversion_order(), [1, 2]);
    assert_eq!(listed.decisions()[0].visibility, Visibility::Ancestor);
    assert_eq!(listed.decisions()[3].visibility, Visibility::NotDirectory);
    assert!(matches!(
        listed.decisions()[1].outcome,
        Outcome::Suppressed(Failure::Size(_))
    ));
    assert_eq!(shown(listed.displayed()), "2");
}

#[test]
fn sole_survivor_needs_no_comparison_or_earlier_registration_snapshot() {
    let inputs = Inputs::new();
    let mut rows = inputs.rows("AgBa");
    rows[1].entity.name = "AΣ";
    rows[1].entity.created_at_ms = i64::MIN;
    rows[1].entity.path = "/synthetic/unrelated-spelling";
    rows[1].entity.owns_directory = false;
    let listed = list_after_read(&rows, &[]).unwrap();
    assert_eq!(listed.conversion_order(), [1]);
    let view = &listed.displayed()[0];
    assert_eq!(view.fields.name, "AΣ");
    assert_eq!(view.fields.path, "/synthetic/unrelated-spelling");
    assert!(!view.fields.owns_directory);
    assert!(view.review.unlink_observed && view.review.stored_spelling_differs);
    assert!(list_after_read(&[], &[]).unwrap().displayed().is_empty());
}

#[test]
fn sorted_ordinals_keep_the_original_ownership_label_and_partial_wrapped_sum() {
    let inputs = Inputs::new();
    let rows = inputs.rows("AgAaAfAr");
    let listed = list_after_read(&rows, &[]).unwrap();
    let views = listed.displayed();
    assert_eq!(listed.conversion_order(), [3, 1, 2, 0]);
    assert_eq!(views[0].row, 3);
    assert!(!views[0].fields.owns_directory);
    assert_eq!(views[0].fields.package_name.last(), Some(&0xd800));
    assert_eq!(views[0].fields.size_bytes, i64::MIN);
    assert!(views[0].review.estimate.wrapped());
    assert_eq!(views[0].review.estimate.unavailable_listings, 1);
    assert_eq!(views[1].fields.name, "alpha");
    assert_eq!(views[2].fields.name, "Alpha");
    assert!(views[1].review.unlink_observed);
    assert!(!views[1].fields.owns_directory && views[2].fields.owns_directory);
}
