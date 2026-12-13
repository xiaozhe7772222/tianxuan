use std::num::NonZeroU64;
use tianxuan_runtime_core::chroot_probe::{ObjectId, Registration, ReleaseSource};
use tianxuan_runtime_core::read_only_request::{
    check_request, Authority, Availability, Backend, Context, Coverage, Field, Legacy, Observed,
    Operation, Origin, Policy, Rejection, Request, Subject, Value, FIELD_POLICIES,
    LEGACY_GUEST_ENV, MAX_TIMEOUT_MS, REQUEST_CWD, REQUEST_ENV,
};

fn target() -> Subject<'static> {
    Subject {
        registration: Registration::new(
            "synthetic-ubuntu",
            "ubuntu",
            "ubuntu",
            ObjectId {
                device: 42,
                inode: NonZeroU64::MIN,
            },
            ReleaseSource::Etc,
            ObjectId {
                device: 42,
                inode: NonZeroU64::MAX,
            },
        )
        .unwrap(),
        request_id: NonZeroU64::MIN,
        epoch: NonZeroU64::MIN,
        origin: Origin::Synthetic,
    }
}

fn context() -> Context<'static> {
    Context {
        subject: target(),
        backend: Backend::RootChroot,
        authority: Authority::ActiveForNamedRead,
        availability: Availability::Ready,
    }
}

fn request() -> Request<'static> {
    Request::release_id(target())
}

fn complete() -> Observed<'static> {
    Observed {
        chroot_entered: Some(true),
        physical_cwd: Some("/tmp"),
        os_id: Some("ubuntu"),
        home: Value::Observed("/tmp"),
        path: Value::Observed("/usr/bin:/bin"),
        probe_marker: Value::Observed("controlled"),
        extra_environment: Some(false),
        interactive: Some(false),
        stdin_tty: Some(false),
        stdout_tty: Some(false),
        stderr_tty: Some(false),
        pty_allocated: Some(false),
        stdin_closed: Some(true),
        mounted: Some(false),
        wrote: Some(false),
        exit_code: Some(0),
        timed_out: Some(false),
        aborted: Some(false),
        duration_ms: Some(10),
    }
}

fn reject(r: Request, want: Rejection) {
    assert_eq!(check_request(r, context()).unwrap_err(), want);
}

#[test]
fn source_field_order_and_legacy_guest_values_are_explicit() {
    assert_eq!(
        FIELD_POLICIES.map(|x| x.0),
        [
            "commandLine",
            "workingDirectory",
            "environment",
            "timeoutMs",
            "onOutput",
            "useQemuCompatibility",
            "forcePty"
        ]
    );
    assert_eq!(
        FIELD_POLICIES.map(|x| x.1),
        [
            Legacy::LoginShellInput,
            Legacy::Ignored,
            Legacy::ReplacedByFixedGuestValues,
            Legacy::ForwardedToProcessExecutor,
            Legacy::ForwardedToProcessExecutor,
            Legacy::SelectsLayoutWithoutEmulatorArgument,
            Legacy::Ignored,
        ]
    );
    assert_eq!(
        FIELD_POLICIES.map(|x| x.2),
        [
            Policy::NamedReadOnlyOperation,
            Policy::ExactGuestDirectory,
            Policy::ExactCleanEnvironment,
            Policy::BoundedTimeout,
            Policy::NoOutputCallback,
            Policy::NoEmulation,
            Policy::NoPty,
        ]
    );
    assert_eq!(
        LEGACY_GUEST_ENV,
        [
            ("HOME", "/root"),
            (
                "PATH",
                "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
            ),
            ("TERM", "xterm-256color"),
            ("LANG", "C.UTF-8"),
        ]
    );
}

#[test]
fn canonical_plan_preserves_all_fields_without_a_command_string() {
    let plan = check_request(request(), context()).unwrap();
    let q = plan.requested();
    assert_eq!(q.subject, target());
    assert_eq!(q.operation, Operation::ReadRegisteredReleaseId);
    assert_eq!(q.working_directory, "/tmp");
    assert_eq!(
        q.environment,
        &[
            ("HOME", "/tmp"),
            ("PATH", "/usr/bin:/bin"),
            ("TIANXUAN_PROBE", "controlled")
        ]
    );
    assert!(q.clear_environment);
    assert_eq!(q.timeout_ms, 30_000);
    assert!(!q.output_callback && !q.use_qemu_compatibility && !q.force_pty);
    assert!(!q.interactive && !q.provide_stdin && !q.request_mounts && !q.request_writes);
}

#[test]
fn directory_must_match_exactly_and_cannot_be_a_legacy_default_or_alias() {
    assert_eq!(REQUEST_CWD, "/tmp");
    for working_directory in [
        "/root",
        "/",
        "tmp",
        "/tmp/",
        "/tmp/.",
        "/tmp/../tmp",
        "/tmp\0",
        "",
    ] {
        reject(
            Request {
                working_directory,
                ..request()
            },
            Rejection::WrongDirectory,
        );
    }
}

#[test]
fn all_six_clean_environment_orders_are_equivalent_but_no_overrides_are_allowed() {
    let [a, b, c] = REQUEST_ENV;
    for e in [
        [a, b, c],
        [a, c, b],
        [b, a, c],
        [b, c, a],
        [c, a, b],
        [c, b, a],
    ] {
        let p = check_request(
            Request {
                environment: &e,
                ..request()
            },
            context(),
        )
        .unwrap();
        assert_eq!(p.requested().environment, REQUEST_ENV);
    }
    for environment in [
        &[][..],
        &[a, b],
        &[a, a, c],
        &[a, b, c, c],
        &LEGACY_GUEST_ENV,
        &[a, b, ("OTHER", "controlled")],
    ] {
        reject(
            Request {
                environment,
                ..request()
            },
            Rejection::WrongEnvironment,
        );
    }
    for i in 0..3 {
        let mut wrong = REQUEST_ENV;
        wrong[i].1 = "not-the-authorized-value";
        reject(
            Request {
                environment: &wrong,
                ..request()
            },
            Rejection::WrongEnvironment,
        );
        wrong[i].0 = "UNRELATED";
        let err = check_request(
            Request {
                environment: &wrong,
                ..request()
            },
            context(),
        )
        .unwrap_err();
        assert_eq!(format!("{err:?}"), "WrongEnvironment");
    }
    reject(
        Request {
            clear_environment: false,
            ..request()
        },
        Rejection::EnvironmentInheritance,
    );
}

#[test]
fn legacy_timeouts_are_deliberately_narrowed_and_not_rounded_or_defaulted() {
    for timeout_ms in [i64::MIN, -1, 0, MAX_TIMEOUT_MS + 1, i64::MAX] {
        reject(
            Request {
                timeout_ms,
                ..request()
            },
            Rejection::TimeoutOutOfRange,
        );
    }
    for timeout_ms in [1, 2, MAX_TIMEOUT_MS - 1, MAX_TIMEOUT_MS] {
        let p = check_request(
            Request {
                timeout_ms,
                ..request()
            },
            context(),
        )
        .unwrap();
        assert_eq!(p.requested().timeout_ms, timeout_ms);
    }
}

#[test]
fn every_unapproved_switch_is_rejected_alone_or_in_combination() {
    for bits in 0u16..256 {
        let set = |i: u32| bits & (1u16 << i) != 0u16;
        let r = Request {
            operation: if set(0) {
                Operation::Unsupported
            } else {
                Operation::ReadRegisteredReleaseId
            },
            output_callback: set(1),
            use_qemu_compatibility: set(2),
            force_pty: set(3),
            interactive: set(4),
            provide_stdin: set(5),
            request_mounts: set(6),
            request_writes: set(7),
            ..request()
        };
        if bits == 0 {
            assert!(check_request(r, context()).is_ok());
            continue;
        }
        let errors = [
            Rejection::UnsupportedOperation,
            Rejection::OutputCallback,
            Rejection::Emulation,
            Rejection::Pty,
            Rejection::Interactive,
            Rejection::Stdin,
            Rejection::Mounts,
            Rejection::Writes,
        ];
        reject(r, errors[bits.trailing_zeros() as usize]);
    }
}

#[test]
fn planning_and_comparison_both_require_the_same_active_narrow_scope() {
    let mut contexts = Vec::new();
    for authority in [
        Authority::Checking,
        Authority::Denied,
        Authority::MetadataOnly,
        Authority::Revoked,
    ] {
        contexts.push((
            Context {
                authority,
                ..context()
            },
            Rejection::ScopeNotConfirmed,
        ));
    }
    for backend in [Backend::Unknown, Backend::Other] {
        contexts.push((
            Context {
                backend,
                ..context()
            },
            Rejection::BackendNotConfirmed,
        ));
    }
    contexts.push((
        Context {
            availability: Availability::NotReady,
            ..context()
        },
        Rejection::RuntimeNotReady,
    ));
    contexts.push((
        Context {
            availability: Availability::StorageCleanup,
            ..context()
        },
        Rejection::StorageCleanup,
    ));
    for (wrong, expected) in contexts {
        assert_eq!(check_request(request(), wrong).unwrap_err(), expected);
        let p = check_request(request(), context()).unwrap();
        assert_eq!(p.compare(wrong, target(), complete()).err(), Some(expected));
    }
}

#[test]
fn a_different_rootfs_origin_request_or_epoch_cannot_substitute_for_the_selected_subject() {
    let s = target();
    let changed = Registration::new(
        "synthetic-ubuntu",
        "ubuntu",
        "ubuntu",
        ObjectId {
            device: 43,
            inode: NonZeroU64::MIN,
        },
        s.registration.source(),
        s.registration.release(),
    )
    .unwrap();
    for (subject, expected) in [
        (
            Subject {
                registration: changed,
                ..s
            },
            Rejection::RegistrationMismatch,
        ),
        (
            Subject {
                origin: Origin::DirectDevice,
                ..s
            },
            Rejection::OriginMismatch,
        ),
        (
            Subject {
                origin: Origin::Application,
                ..s
            },
            Rejection::OriginMismatch,
        ),
        (
            Subject {
                request_id: NonZeroU64::MAX,
                ..s
            },
            Rejection::RequestMismatch,
        ),
        (
            Subject {
                epoch: NonZeroU64::MAX,
                ..s
            },
            Rejection::EpochMismatch,
        ),
    ] {
        let current = Context {
            subject,
            ..context()
        };
        assert_eq!(check_request(request(), current).unwrap_err(), expected);
        let p = check_request(request(), context()).unwrap();
        assert_eq!(p.compare(current, s, complete()).err(), Some(expected));
        let p = check_request(request(), context()).unwrap();
        assert_eq!(
            p.compare(context(), subject, complete()).err(),
            Some(expected)
        );
    }
}

#[test]
fn direct_device_evidence_does_not_certify_an_application_call() {
    let app = Subject {
        origin: Origin::Application,
        ..target()
    };
    let device = Subject {
        origin: Origin::DirectDevice,
        ..app
    };
    let c = Context {
        subject: app,
        ..context()
    };
    let p = check_request(Request::release_id(app), c).unwrap();
    assert_eq!(
        p.compare(c, device, complete()).err(),
        Some(Rejection::OriginMismatch)
    );
}

#[test]
fn requested_values_are_never_used_to_fill_missing_observations() {
    // Synthetic approximation of the limited *shape* of a direct baseline.
    // No actual tablet IDs, session identifiers, or authorization evidence.
    let partial = Observed {
        chroot_entered: Some(true),
        physical_cwd: Some("/tmp"),
        os_id: Some("ubuntu"),
        interactive: Some(false),
        stdin_tty: Some(false),
        ..Observed::default()
    };
    for facts in [partial, Observed::default()] {
        let p = check_request(request(), context()).unwrap();
        let result = p.compare(context(), target(), facts).unwrap();
        assert_eq!(result.subject(), target());
        assert_eq!(result.coverage(), Coverage::Incomplete);
        let o = result.observed();
        assert!(o == &facts);
        assert!(
            o.home == Value::Unknown
                && o.path == Value::Unknown
                && o.probe_marker == Value::Unknown
        );
        assert_eq!(o.extra_environment, None);
        assert_eq!(
            (o.stdout_tty, o.stderr_tty, o.pty_allocated, o.stdin_closed),
            (None, None, None, None)
        );
        assert_eq!((o.timed_out, o.aborted, o.duration_ms), (None, None, None));
    }
}

#[test]
fn removing_or_mismatching_each_of_nineteen_measurements_is_detected() {
    macro_rules! check_field {
        ($key:ident,$label:ident,$bad:expr,$unknown:expr) => {{
            let p = check_request(request(), context()).unwrap();
            let wrong = Observed {
                $key: $bad,
                ..complete()
            };
            assert_eq!(
                p.compare(context(), target(), wrong).err(),
                Some(Rejection::ObservationMismatch(Field::$label))
            );
            let p = check_request(request(), context()).unwrap();
            let partial = Observed {
                $key: $unknown,
                ..complete()
            };
            assert_eq!(
                p.compare(context(), target(), partial).unwrap().coverage(),
                Coverage::Incomplete
            );
        }};
    }
    check_field!(chroot_entered, ChrootEntered, Some(false), None);
    check_field!(physical_cwd, PhysicalCwd, Some("/root"), None);
    check_field!(os_id, OsId, Some("alpine"), None);
    check_field!(home, Home, Value::Observed("/root"), Value::Unknown);
    check_field!(path, Path, Value::Observed("/bin"), Value::Unknown);
    check_field!(probe_marker, ProbeMarker, Value::Absent, Value::Unknown);
    check_field!(extra_environment, ExtraEnvironment, Some(true), None);
    check_field!(interactive, Interactive, Some(true), None);
    check_field!(stdin_tty, StdinTty, Some(true), None);
    check_field!(stdout_tty, StdoutTty, Some(true), None);
    check_field!(stderr_tty, StderrTty, Some(true), None);
    check_field!(pty_allocated, PtyAllocated, Some(true), None);
    check_field!(stdin_closed, StdinClosed, Some(false), None);
    check_field!(mounted, Mounted, Some(true), None);
    check_field!(wrote, Wrote, Some(true), None);
    check_field!(exit_code, ExitCode, Some(124), None);
    check_field!(timed_out, TimedOut, Some(true), None);
    check_field!(aborted, Aborted, Some(true), None);
    check_field!(duration_ms, DurationMs, Some(-1), None);
}

#[test]
fn synthetic_complete_coverage_does_not_infer_timeout_from_draining_duration() {
    let p = check_request(request(), context()).unwrap();
    let facts = Observed {
        duration_ms: Some(MAX_TIMEOUT_MS + 1),
        ..complete()
    };
    let result = p.compare(context(), target(), facts).unwrap();
    assert_eq!(result.coverage(), Coverage::AllNamedFields);
    assert_eq!(result.observed().timed_out, Some(false));
}
