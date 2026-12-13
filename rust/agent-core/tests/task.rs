use std::collections::HashSet;
use std::str::FromStr;
use tianxuan_agent_core::status::Status;
use tianxuan_agent_core::task::{
    active_for_session, Action, Checkpoint, NewTask, QueueError, Recovery, Task,
};

fn queued() -> Task {
    NewTask::new("t1", "s1", "Build", "build app")
        .queued(10)
        .unwrap()
}

fn synthetic(status: Status) -> Task {
    Task {
        id: "t1".into(),
        session_id: "s1".into(),
        title: "Test".encode_utf16().collect(),
        description: "synthetic".into(),
        status,
        created_at: 2,
        updated_at: 9,
        error_message: Some("old error".into()),
        progress: 0.25,
        operation_id: Some("old operation".into()),
        started_at: Some(3),
        completed_at: Some(8),
        next_run_at: Some(40),
        attempt_count: 1,
        max_attempts: 3,
        auto_resume: true,
        last_round: 1,
        max_rounds: 4,
        status_detail: Some("old detail".into()),
    }
}

fn optional<T: FromStr>(s: &str) -> Option<T> {
    (s != "<null>").then(|| s.parse().ok().expect("fixture type"))
}

fn compare_all_fields(task: &Task, fields: &[&str]) {
    assert_eq!(fields.len(), 19);
    assert_eq!(task.id, fields[0]);
    assert_eq!(task.session_id, fields[1]);
    assert_eq!(task.title, fields[2].encode_utf16().collect::<Vec<_>>());
    assert_eq!(task.description, fields[3]);
    assert_eq!(task.status.as_str(), fields[4]);
    assert_eq!(task.created_at, fields[5].parse::<i64>().unwrap());
    assert_eq!(task.updated_at, fields[6].parse::<i64>().unwrap());
    assert_eq!(task.error_message, optional(fields[7]));
    assert_eq!(task.progress, fields[8].parse::<f32>().unwrap());
    assert_eq!(task.operation_id, optional(fields[9]));
    assert_eq!(task.started_at, optional(fields[10]));
    assert_eq!(task.completed_at, optional(fields[11]));
    assert_eq!(task.next_run_at, optional(fields[12]));
    assert_eq!(task.attempt_count, fields[13].parse::<i32>().unwrap());
    assert_eq!(task.max_attempts, fields[14].parse::<i32>().unwrap());
    assert_eq!(task.auto_resume, fields[15] == "1");
    assert_eq!(task.last_round, fields[16].parse::<i32>().unwrap());
    assert_eq!(task.max_rounds, fields[17].parse::<i32>().unwrap());
    assert_eq!(task.status_detail, optional(fields[18]));
}

#[test]
fn seven_actions_and_checkpoint_agree_with_the_pinned_sql_for_all_eight_statuses() {
    let mut cases = HashSet::new();
    for line in include_str!("fixtures/task-rows.tsv").lines().skip(1) {
        let columns: Vec<_> = line.split('\t').collect();
        let mut row = synthetic(Status::from_persisted(columns[0]).unwrap());
        assert!(cases.insert((columns[0], columns[1])));
        let changed = if columns[1] == "Checkpoint" {
            Checkpoint::new("t1", None, 3, 4, "checkpoint", 20).apply(&mut row)
        } else {
            let action = match columns[1] {
                "Running" => Action::run(Some("new operation".into())),
                "WaitingApproval" => Action::WaitForApproval { detail: None },
                "Recovering" => Action::Recover {
                    detail: "Recovering".into(),
                },
                "Suspended" => Action::Suspend {
                    detail: "Suspended".into(),
                },
                "Completed" => Action::Complete,
                "Failed" => Action::Fail {
                    error: "failure".into(),
                },
                "Cancelled" => Action::Cancel { detail: None },
                other => panic!("unknown action: {other}"),
            };
            action.transition("t1", 20).apply(&mut row)
        };
        assert_eq!(changed, columns[2] == "1", "{}", columns[1]);
        compare_all_fields(&row, &columns[3..]);
    }
    assert_eq!(cases.len(), 64);
}

#[test]
fn queued_defaults_and_approval_resume_do_not_lose_operation_or_count_twice() {
    let mut task = queued();
    compare_all_fields(
        &task,
        &[
            "t1",
            "s1",
            "Build",
            "build app",
            "QUEUED",
            "10",
            "10",
            "<null>",
            "0",
            "<null>",
            "<null>",
            "<null>",
            "<null>",
            "0",
            "2",
            "1",
            "0",
            "0",
            "等待执行",
        ],
    );
    assert!(Action::run(Some("op1".into()))
        .transition("t1", 20)
        .apply(&mut task));
    assert!(Checkpoint::new("t1", Some("op1".into()), 4, 20, "tools", 30).apply(&mut task));
    assert!(Action::WaitForApproval { detail: None }
        .transition("t1", 40)
        .apply(&mut task));
    assert!(Action::Run {
        operation_id: None,
        detail: Some("续跑".into()),
        increment_attempt: false
    }
    .transition("t1", 50)
    .apply(&mut task));
    assert_eq!(task.status_detail.as_deref(), Some("续跑"));
    assert!(Action::Complete.transition("t1", 60).apply(&mut task));
    compare_all_fields(
        &task,
        &[
            "t1",
            "s1",
            "Build",
            "build app",
            "COMPLETED",
            "10",
            "60",
            "<null>",
            "0.2",
            "op1",
            "20",
            "60",
            "<null>",
            "1",
            "2",
            "1",
            "4",
            "20",
            "已完成",
        ],
    );
    let finished = task.clone();
    assert!(!Action::run(None).transition("t1", 70).apply(&mut task));
    assert!(task == finished);
}

#[test]
fn invalid_queue_input_and_jvm_compatible_utf16_title_edges() {
    for blank in ["", " \r\t\n", "\u{1c}", "\u{1f}", "\u{a0}", "\u{3000}"] {
        assert_eq!(
            NewTask::new("t", blank, "T", "ok").queued(0).err(),
            Some(QueueError::BlankSessionId)
        );
        assert_eq!(
            NewTask::new("t", "s", "T", blank).queued(0).err(),
            Some(QueueError::BlankDescription)
        );
    }
    for separator in ["\n", "\r", "\r\n"] {
        let row = NewTask::new("t", "\u{85}", " ", &format!("首行{separator}下一行"))
            .queued(3)
            .unwrap();
        assert_eq!(String::from_utf16(&row.title).unwrap(), "首行");
    }
    let boundary = format!("{}😀", "x".repeat(79));
    let row = NewTask::new("t", "s", &boundary, "ok").queued(0).unwrap();
    assert_eq!(row.title.len(), 80);
    assert_eq!(row.title[79], 0xd83d);
    for (requested, clamped) in [(i32::MIN, 1), (0, 1), (3, 3), (6, 5), (i32::MAX, 5)] {
        let mut request = NewTask::new("t", "s", "", "\r\nnext line");
        request.max_attempts = requested;
        request.auto_resume = false;
        let row = request.queued(i64::MAX).unwrap();
        assert!(row.title.is_empty());
        assert!(!row.auto_resume);
        assert_eq!(row.max_attempts, clamped);
        assert_eq!(row.created_at, i64::MAX);
    }
}

#[test]
fn recovery_respects_status_authority_attempts_and_schedule() {
    for status in Status::ALL {
        for owner in ["s1", "", "\u{3000}"] {
            for auto in [true, false] {
                for attempts in [0, 1, 2, 3] {
                    for due in [None, Some(99), Some(100), Some(101)] {
                        let mut task = queued();
                        task.status = status;
                        task.session_id = owner.into();
                        task.auto_resume = auto;
                        task.attempt_count = attempts;
                        task.next_run_at = due;
                        let expected = if !matches!(status, Status::Running | Status::Recovering) {
                            Recovery::NotCandidate
                        } else if owner != "s1" || !auto || attempts >= 2 {
                            Recovery::Exhausted
                        } else if due == Some(101) {
                            Recovery::Scheduled
                        } else {
                            Recovery::Ready
                        };
                        assert_eq!(task.recovery(100), expected);
                    }
                }
            }
        }
    }
}

#[test]
fn checkpoint_progress_is_not_a_completion_signal() {
    for (round, max, progress) in [
        (-5, 4, 0.0),
        (5, -2, 0.0),
        (5, 0, 0.0),
        (1, 4, 0.25),
        (4, 4, 0.99),
        (i32::MAX, 1, 0.99),
    ] {
        let mut task = synthetic(Status::Recovering);
        assert!(Checkpoint::new("t1", None, round, max, "test", 5).apply(&mut task));
        assert_eq!(task.last_round, round.max(0));
        assert_eq!(task.max_rounds, max.max(0));
        assert_eq!(task.progress, progress);
        assert_eq!(task.operation_id, None);
        assert_eq!(task.status, Status::Recovering);
    }
}

#[test]
fn failed_can_restart_without_clobbering_the_first_start_time() {
    let mut task = synthetic(Status::Failed);
    assert!(Action::run(Some("successor".into()))
        .transition("t1", 25)
        .apply(&mut task));
    assert_eq!(task.operation_id.as_deref(), Some("successor"));
    assert_eq!(task.started_at, Some(3));
    assert_eq!(task.completed_at, None);
    assert_eq!(task.error_message, None);
    assert_eq!(task.next_run_at, None);
    assert_eq!(task.attempt_count, 2);
}

#[test]
fn rejected_updates_do_not_mutate_the_row() {
    let mut task = synthetic(Status::Running);
    let baseline = task.clone();
    assert!(!Action::Complete.transition("wrong-id", 45).apply(&mut task));
    assert!(!Checkpoint::new("wrong-id", None, 1, 2, "test", 45).apply(&mut task));
    let mut invalid = Action::Complete.transition("t1", 45);
    invalid.expected_statuses = &[Status::Running, Status::Completed];
    assert!(!invalid.apply(&mut task));
    assert!(task == baseline);
    let mut malformed = synthetic(Status::Queued);
    malformed.attempt_count = i32::MAX;
    let before = malformed.clone();
    assert!(!Action::run(None).transition("t1", 46).apply(&mut malformed));
    assert!(malformed == before);
}

#[test]
fn session_priority_then_creation_time_ignore_other_sessions_and_terminal_rows() {
    let mut rows = Vec::new();
    for (i, status) in [
        Status::Queued,
        Status::WaitingApproval,
        Status::Recovering,
        Status::Running,
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = synthetic(status);
        row.created_at = i as i64;
        rows.push(row);
        assert_eq!(active_for_session(&rows, "s1").unwrap().status, status);
    }
    let mut older = synthetic(Status::Running);
    older.created_at = 1;
    older.id = "older".into();
    let mut other = synthetic(Status::Running);
    other.session_id = "other".into();
    other.created_at = 0;
    rows.extend([
        older,
        other,
        synthetic(Status::Completed),
        synthetic(Status::Suspended),
    ]);
    assert_eq!(active_for_session(&rows, "s1").unwrap().id, "older");
    assert!(active_for_session(&rows, "missing").is_none());
}
