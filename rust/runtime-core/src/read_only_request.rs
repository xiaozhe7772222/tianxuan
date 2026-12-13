//! Side-effect-free request compatibility check for one registered, read-only,
//! noninteractive release-ID observation. This module never produces argv,
//! executes code, reads files, grants authority, or promotes a metadata receipt.

use crate::chroot_probe::Registration;
use std::num::NonZeroU64;

pub const MAX_TIMEOUT_MS: i64 = 30_000;
pub const REQUEST_CWD: &str = "/tmp";
pub const REQUEST_ENV: [(&str, &str); 3] = [
    ("HOME", "/tmp"),
    ("PATH", "/usr/bin:/bin"),
    ("TIANXUAN_PROBE", "controlled"),
];

/// Exact guest environment supplied by the v0.46.0 rooted builder before
/// login-shell startup. Not the host environment, nor an observed guest snapshot.
pub const LEGACY_GUEST_ENV: [(&str, &str); 4] = [
    ("HOME", "/root"),
    (
        "PATH",
        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
    ),
    ("TERM", "xterm-256color"),
    ("LANG", "C.UTF-8"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Legacy {
    LoginShellInput,
    Ignored,
    ReplacedByFixedGuestValues,
    ForwardedToProcessExecutor,
    SelectsLayoutWithoutEmulatorArgument,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    NamedReadOnlyOperation,
    ExactGuestDirectory,
    ExactCleanEnvironment,
    BoundedTimeout,
    NoOutputCallback,
    NoEmulation,
    NoPty,
}

/// Field order and spelling match ShellCommand.kt. This is descriptive, not
/// a function that reconstructs or invokes the older privileged command.
pub const FIELD_POLICIES: [(&str, Legacy, Policy); 7] = [
    (
        "commandLine",
        Legacy::LoginShellInput,
        Policy::NamedReadOnlyOperation,
    ),
    (
        "workingDirectory",
        Legacy::Ignored,
        Policy::ExactGuestDirectory,
    ),
    (
        "environment",
        Legacy::ReplacedByFixedGuestValues,
        Policy::ExactCleanEnvironment,
    ),
    (
        "timeoutMs",
        Legacy::ForwardedToProcessExecutor,
        Policy::BoundedTimeout,
    ),
    (
        "onOutput",
        Legacy::ForwardedToProcessExecutor,
        Policy::NoOutputCallback,
    ),
    (
        "useQemuCompatibility",
        Legacy::SelectsLayoutWithoutEmulatorArgument,
        Policy::NoEmulation,
    ),
    ("forcePty", Legacy::Ignored, Policy::NoPty),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Synthetic,
    DirectDevice,
    Application,
}

/// Trusted host correlation only. An origin label is not evidence of its truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject<'a> {
    pub registration: Registration<'a>,
    pub origin: Origin,
    pub request_id: NonZeroU64,
    pub epoch: NonZeroU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    RootChroot,
    Other,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authority {
    Checking,
    ActiveForNamedRead,
    MetadataOnly,
    Denied,
    Revoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Ready,
    NotReady,
    StorageCleanup,
}

/// A snapshot supplied by the trusted host, not a credential. The host must
/// independently enforce authorization, the activity lock and provenance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context<'a> {
    pub subject: Subject<'a>,
    pub backend: Backend,
    pub authority: Authority,
    pub availability: Availability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    ReadRegisteredReleaseId,
    Unsupported,
}

/// No string command, interpreter choice, raw output sink, host path or argv.
/// Unknown input must be represented as unsupported rather than coerced to a
/// default. Rejected values are not echoed in diagnostics or copied to a plan.
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub subject: Subject<'a>,
    pub operation: Operation,
    pub working_directory: &'a str,
    pub clear_environment: bool,
    pub environment: &'a [(&'a str, &'a str)],
    pub timeout_ms: i64,
    pub output_callback: bool,
    pub use_qemu_compatibility: bool,
    pub force_pty: bool,
    pub interactive: bool,
    pub provide_stdin: bool,
    pub request_mounts: bool,
    pub request_writes: bool,
}

impl<'a> Request<'a> {
    /// Explicit probe template, NOT Kotlin ShellCommand's general defaults.
    pub fn release_id(subject: Subject<'a>) -> Self {
        Self {
            subject,
            operation: Operation::ReadRegisteredReleaseId,
            working_directory: REQUEST_CWD,
            clear_environment: true,
            environment: &REQUEST_ENV,
            timeout_ms: MAX_TIMEOUT_MS,
            output_callback: false,
            use_qemu_compatibility: false,
            force_pty: false,
            interactive: false,
            provide_stdin: false,
            request_mounts: false,
            request_writes: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    RegistrationMismatch,
    OriginMismatch,
    RequestMismatch,
    EpochMismatch,
    BackendNotConfirmed,
    ScopeNotConfirmed,
    RuntimeNotReady,
    StorageCleanup,
    UnsupportedOperation,
    WrongDirectory,
    EnvironmentInheritance,
    WrongEnvironment,
    TimeoutOutOfRange,
    OutputCallback,
    Emulation,
    Pty,
    Interactive,
    Stdin,
    Mounts,
    Writes,
    ObservationMismatch(Field),
}

fn same_subject(expected: Subject, actual: Subject) -> Result<(), Rejection> {
    if actual.registration != expected.registration {
        return Err(Rejection::RegistrationMismatch);
    }
    if actual.origin != expected.origin {
        return Err(Rejection::OriginMismatch);
    }
    if actual.request_id != expected.request_id {
        return Err(Rejection::RequestMismatch);
    }
    if actual.epoch != expected.epoch {
        return Err(Rejection::EpochMismatch);
    }
    Ok(())
}

fn check_context(expected: Subject, current: Context) -> Result<(), Rejection> {
    same_subject(expected, current.subject)?;
    if current.backend != Backend::RootChroot {
        return Err(Rejection::BackendNotConfirmed);
    }
    if current.authority != Authority::ActiveForNamedRead {
        return Err(Rejection::ScopeNotConfirmed);
    }
    match current.availability {
        Availability::Ready => Ok(()),
        Availability::NotReady => Err(Rejection::RuntimeNotReady),
        Availability::StorageCleanup => Err(Rejection::StorageCleanup),
    }
}

/// Only the validated identity and time budget are stored. Every other
/// accepted parameter is fixed. A plan cannot be converted into a grant.
#[derive(Debug)]
pub struct Plan<'a> {
    subject: Subject<'a>,
    timeout_ms: i64,
}

pub fn check_request<'a>(
    request: Request<'a>,
    context: Context<'_>,
) -> Result<Plan<'a>, Rejection> {
    check_context(request.subject, context)?;
    if request.operation != Operation::ReadRegisteredReleaseId {
        return Err(Rejection::UnsupportedOperation);
    }
    if request.working_directory != REQUEST_CWD {
        return Err(Rejection::WrongDirectory);
    }
    if !request.clear_environment {
        return Err(Rejection::EnvironmentInheritance);
    }
    // Exact cardinality plus each distinct expected pair excludes duplicates,
    // extra variables and silent overrides, without retaining rejected values.
    if request.environment.len() != REQUEST_ENV.len()
        || !REQUEST_ENV
            .iter()
            .all(|pair| request.environment.contains(pair))
    {
        return Err(Rejection::WrongEnvironment);
    }
    if !(1..=MAX_TIMEOUT_MS).contains(&request.timeout_ms) {
        return Err(Rejection::TimeoutOutOfRange);
    }
    if request.output_callback {
        return Err(Rejection::OutputCallback);
    }
    if request.use_qemu_compatibility {
        return Err(Rejection::Emulation);
    }
    if request.force_pty {
        return Err(Rejection::Pty);
    }
    if request.interactive {
        return Err(Rejection::Interactive);
    }
    if request.provide_stdin {
        return Err(Rejection::Stdin);
    }
    if request.request_mounts {
        return Err(Rejection::Mounts);
    }
    if request.request_writes {
        return Err(Rejection::Writes);
    }
    Ok(Plan {
        subject: request.subject,
        timeout_ms: request.timeout_ms,
    })
}

/// Unknown is distinct from an observed missing environment key.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Value<'a> {
    #[default]
    Unknown,
    Absent,
    Observed(&'a str),
}

/// Observations are supplied independently of the request. Unknown is never
/// filled from a requested value. Do not collect raw stdout or arbitrary env.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct Observed<'a> {
    pub chroot_entered: Option<bool>,
    pub physical_cwd: Option<&'a str>,
    pub os_id: Option<&'a str>,
    pub home: Value<'a>,
    pub path: Value<'a>,
    pub probe_marker: Value<'a>,
    pub extra_environment: Option<bool>,
    pub interactive: Option<bool>,
    pub stdin_tty: Option<bool>,
    pub stdout_tty: Option<bool>,
    pub stderr_tty: Option<bool>,
    pub pty_allocated: Option<bool>,
    pub stdin_closed: Option<bool>,
    pub mounted: Option<bool>,
    pub wrote: Option<bool>,
    pub exit_code: Option<i32>,
    pub timed_out: Option<bool>,
    pub aborted: Option<bool>,
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    ChrootEntered,
    PhysicalCwd,
    OsId,
    Home,
    Path,
    ProbeMarker,
    ExtraEnvironment,
    Interactive,
    StdinTty,
    StdoutTty,
    StderrTty,
    PtyAllocated,
    StdinClosed,
    Mounted,
    Wrote,
    ExitCode,
    TimedOut,
    Aborted,
    DurationMs,
}

/// No success flag: comparing fields does not certify device access. The
/// result only describes which named observations were present and matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    Incomplete,
    AllNamedFields,
}

pub struct Comparison<'a> {
    subject: Subject<'a>,
    observed: Observed<'a>,
    coverage: Coverage,
}

impl<'a> Comparison<'a> {
    pub fn subject(&self) -> Subject<'a> {
        self.subject
    }
    pub fn observed(&self) -> &Observed<'a> {
        &self.observed
    }
    pub fn coverage(&self) -> Coverage {
        self.coverage
    }
}

impl<'a> Plan<'a> {
    pub fn requested(&self) -> Request<'a> {
        Request {
            timeout_ms: self.timeout_ms,
            ..Request::release_id(self.subject)
        }
    }

    /// Consume the plan. Recheck the current host context before examining
    /// evidence, and keep direct-device observations separate from app evidence.
    pub fn compare(
        self,
        current: Context<'_>,
        source: Subject<'_>,
        facts: Observed<'a>,
    ) -> Result<Comparison<'a>, Rejection> {
        check_context(self.subject, current)?;
        same_subject(self.subject, source)?;
        let mut coverage = Coverage::AllNamedFields;
        let mut check = |field, matches: Option<bool>| -> Result<(), Rejection> {
            match matches {
                Some(false) => return Err(Rejection::ObservationMismatch(field)),
                Some(true) => (),
                None => coverage = Coverage::Incomplete,
            }
            Ok(())
        };
        let env_matches = |actual: Value, expected: &str| match actual {
            Value::Unknown => None,
            Value::Absent => Some(false),
            Value::Observed(v) => Some(v == expected),
        };
        check(Field::ChrootEntered, facts.chroot_entered)?;
        check(
            Field::PhysicalCwd,
            facts.physical_cwd.map(|s| s == REQUEST_CWD),
        )?;
        check(
            Field::OsId,
            facts
                .os_id
                .map(|s| s == self.subject.registration.expected_os_id()),
        )?;
        check(Field::Home, env_matches(facts.home, REQUEST_ENV[0].1))?;
        check(Field::Path, env_matches(facts.path, REQUEST_ENV[1].1))?;
        check(
            Field::ProbeMarker,
            env_matches(facts.probe_marker, REQUEST_ENV[2].1),
        )?;
        check(Field::ExtraEnvironment, facts.extra_environment.map(|v| !v))?;
        check(Field::Interactive, facts.interactive.map(|v| !v))?;
        check(Field::StdinTty, facts.stdin_tty.map(|v| !v))?;
        check(Field::StdoutTty, facts.stdout_tty.map(|v| !v))?;
        check(Field::StderrTty, facts.stderr_tty.map(|v| !v))?;
        check(Field::PtyAllocated, facts.pty_allocated.map(|v| !v))?;
        check(Field::StdinClosed, facts.stdin_closed)?;
        check(Field::Mounted, facts.mounted.map(|v| !v))?;
        check(Field::Wrote, facts.wrote.map(|v| !v))?;
        check(Field::ExitCode, facts.exit_code.map(|v| v == 0))?;
        check(Field::TimedOut, facts.timed_out.map(|v| !v))?;
        check(Field::Aborted, facts.aborted.map(|v| !v))?;
        // Legacy duration includes setup/draining. Do not infer a timeout from elapsed time.
        check(Field::DurationMs, facts.duration_ms.map(|v| v >= 0))?;
        Ok(Comparison {
            subject: self.subject,
            observed: facts,
            coverage,
        })
    }
}
