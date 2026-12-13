use tianxuan_agent_core::status::Status;

fn grid() -> Vec<Vec<&'static str>> {
    include_str!("fixtures/task-status.tsv")
        .lines()
        .map(|row| row.split('\t').collect())
        .collect()
}

#[test]
fn exact_status_codes_groups_and_all_64_transitions() {
    let rows = grid();
    assert_eq!(rows.len(), Status::ALL.len() + 1);
    for (i, from) in Status::ALL.into_iter().enumerate() {
        let row = &rows[i + 1];
        assert_eq!(row.len(), Status::ALL.len() + 4);
        assert_eq!(row[0], from.as_str());
        assert_eq!(Status::from_persisted(row[0]), Some(from));
        assert_eq!(row[1] == "1", from.is_active());
        assert_eq!(row[2] == "1", from.is_recoverable());
        assert_eq!(row[3] == "1", from.is_terminal());
        for (j, to) in Status::ALL.into_iter().enumerate() {
            assert_eq!(rows[0][j + 4], to.as_str());
            assert_eq!(row[j + 4] == "1", from.allows(to), "{from:?} -> {to:?}");
        }
    }
}

#[test]
fn all_2048_expected_sets_and_destinations_require_a_nonempty_unanimous_vote() {
    let rows = grid();
    for mask in 0..256 {
        let members: Vec<Status> = Status::ALL
            .into_iter()
            .enumerate()
            .filter_map(|(bit, status)| (mask & (1 << bit) != 0).then_some(status))
            .collect();
        for (j, to) in Status::ALL.into_iter().enumerate() {
            let blocked = (0..8).any(|i| mask & (1 << i) != 0 && rows[i + 1][j + 4] != "1");
            assert_eq!(Status::allows_all(&members, to), mask != 0 && !blocked);
        }
    }
}

#[test]
fn unrecognized_storage_values_are_never_defaulted() {
    for unknown in ["", "running", "RUNNING ", "CANCELED", "UNKNOWN", "QUEUED\0"] {
        assert_eq!(Status::from_persisted(unknown), None);
    }
}
