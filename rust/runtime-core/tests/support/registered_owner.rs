//! Tests only. No permissions, OS grants, real clock, production directory or UI.
//! Exercise the trusted caller's responsibilities, not another reader or probe.
use super::{
    nz, Access, Closed, Error, Fault, Fixture, Frame, Generation, Reader, ReleaseSource, Report,
    Slot, Stage, Stop, GOOD,
};
use std::rc::Rc;

const WINDOW: u64 = 20; // Synthetic monotonic milliseconds, not a product default.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    Inactive,
    StaleChoice,
    ClockRegressed,
    WindowOverflow,
    EpochExhausted,
    SerialExhausted,
    Reader(Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Consent {
    Unasked,
    Awaiting(u64),
    Declined,
    AllowIdUntil(u64),
    Withdrawn,
    Expired,
    Invalidated,
    Terminal(Failure),
}

enum Answer {
    Decline,
    AllowFixtureId,
}

// The response applies to one owner, one selection and one pending question.
// Not reconstructible from the fixture name, a timestamp or a receipt.
struct Question(Rc<Generation>);

// Only the serialized owner can start a batch. Its virtual clock and consent
// do not move until the call returns. Each stage samples fresh entry metadata.
struct Batch<'f> {
    fixture: &'f Fixture,
    generation: Rc<Generation>,
    epoch: u64,
    now: u64,
    first: u64,
}

impl Batch<'_> {
    fn frame(&self, offset: u64) -> Frame<'_> {
        let registration = self.fixture.registration;
        Frame {
            generation: &self.generation,
            serial: nz(self.first + offset),
            at_ms: self.now,
            selection: Some(registration),
            access: Access::RegisteredChrootRead {
                registration,
                epoch: nz(self.epoch),
            },
            current: Some(self.fixture.current_entries(registration.source())),
        }
    }
}

struct Owner<'f> {
    fixture: &'f Fixture,
    generation: Rc<Generation>,
    consent: Consent,
    epoch: u64,
    serial: u64,
    now: u64,
    reader: Option<Reader<'static, 'f>>,
    retired_reads: usize,
    visible: bool, // UI invalidation signal only. No detached text cache.
}

impl<'f> Owner<'f> {
    fn new(fixture: &'f Fixture) -> Self {
        Self {
            fixture,
            generation: Rc::default(),
            consent: Consent::Unasked,
            epoch: 0,
            serial: 0,
            now: 0,
            reader: None,
            retired_reads: 0,
            visible: false,
        }
    }

    fn reads(&self) -> usize {
        self.retired_reads
            .saturating_add(self.reader.as_ref().map_or(0, Reader::read_calls))
    }

    fn live(&self) -> Result<(), Failure> {
        match self.consent {
            Consent::Terminal(why) => Err(why),
            _ => Ok(()),
        }
    }

    fn clear(&mut self, why: Stop) {
        self.visible = false;
        if let Some(reader) = self.reader.take() {
            self.retired_reads = self.retired_reads.saturating_add(reader.read_calls());
            reader.stop(why);
        }
    }

    fn terminate(&mut self, why: Failure) -> Failure {
        self.clear(Stop::Disposed);
        self.consent = Consent::Terminal(why);
        why
    }

    fn transition(&mut self, next: Consent, why: Stop) -> Result<(), Failure> {
        self.live()?;
        self.clear(why);
        self.epoch = self
            .epoch
            .checked_add(1)
            .ok_or_else(|| self.terminate(Failure::EpochExhausted))?;
        self.generation = Rc::default();
        self.consent = next;
        Ok(())
    }

    // The test drives timer events, including when no display is requested.
    fn tick(&mut self, now: u64) -> Result<(), Failure> {
        self.live()?;
        if now < self.now {
            return Err(self.terminate(Failure::ClockRegressed));
        }
        self.now = now;
        if matches!(self.consent, Consent::Awaiting(end) | Consent::AllowIdUntil(end) if now >= end)
        {
            self.transition(Consent::Expired, Stop::Expired)?;
        }
        Ok(())
    }

    fn question(&mut self) -> Result<Question, Failure> {
        self.live()?;
        let end = self
            .now
            .checked_add(WINDOW)
            .ok_or_else(|| self.terminate(Failure::WindowOverflow))?;
        self.transition(Consent::Awaiting(end), Stop::AuthorityChanged)?;
        Ok(Question(Rc::clone(&self.generation)))
    }

    fn decide(&mut self, question: Question, answer: Answer) -> Result<(), Failure> {
        self.live()?;
        let Consent::Awaiting(end) = self.consent else {
            return Err(Failure::StaleChoice);
        };
        if !Rc::ptr_eq(&question.0, &self.generation) {
            return Err(Failure::StaleChoice);
        }
        match answer {
            Answer::Decline => return self.transition(Consent::Declined, Stop::AuthorityChanged),
            Answer::AllowFixtureId => {
                self.transition(Consent::AllowIdUntil(end), Stop::AuthorityChanged)?
            }
        }
        let batch = self.reserve(1)?;
        let bound = Reader::bind(
            self.fixture.registration,
            &self.generation,
            self.fixture.held(),
            batch.frame(0),
            end,
        );
        self.reader = Some(self.checked(bound)?);
        Ok(())
    }

    fn withdraw(&mut self) -> Result<(), Failure> {
        self.transition(Consent::Withdrawn, Stop::AuthorityChanged)
    }

    fn replace(&mut self, fixture: &'f Fixture) -> Result<(), Failure> {
        self.transition(Consent::Unasked, Stop::TargetReplaced)?;
        self.fixture = fixture;
        Ok(())
    }

    fn reserve(&mut self, count: u64) -> Result<Batch<'f>, Failure> {
        self.live()?;
        if !matches!(self.consent, Consent::AllowIdUntil(end) if self.now < end) {
            return Err(Failure::Inactive);
        }
        // No partial refresh on exhaustion. Skipped serials are never reused.
        self.serial = self
            .serial
            .checked_add(count)
            .ok_or_else(|| self.terminate(Failure::SerialExhausted))?;
        Ok(Batch {
            fixture: self.fixture,
            generation: Rc::clone(&self.generation),
            epoch: self.epoch,
            now: self.now,
            first: self.serial - count + 1,
        })
    }

    fn checked<T>(&mut self, result: Result<T, Error>) -> Result<T, Failure> {
        match result {
            Ok(value) => Ok(value),
            Err(why) => {
                self.transition(Consent::Invalidated, Stop::Disposed)?;
                Err(Failure::Reader(why))
            }
        }
    }

    fn refresh(&mut self) -> Result<(), Failure> {
        self.visible = false;
        let batch = self.reserve(3)?;
        let result = self.reader.as_mut().unwrap().refresh(
            |stage| {
                batch.frame(match stage {
                    Stage::Begin => 0,
                    Stage::BeforeRead => 1,
                    Stage::AfterRead => 2,
                })
            },
            || batch.now,
        );
        self.checked(result)
    }

    fn display(&mut self, render: impl FnOnce(&str)) -> Result<bool, Failure> {
        self.visible = false;
        let batch = self.reserve(1)?;
        let result = self
            .reader
            .as_mut()
            .unwrap()
            .current(|| batch.frame(0))
            .map(|text| text.map(render).is_some());
        self.visible = self.checked(result)?;
        Ok(self.visible)
    }
}

fn allow(owner: &mut Owner<'_>) {
    let q = owner.question().unwrap();
    owner.decide(q, Answer::AllowFixtureId).unwrap();
}

fn show_match(owner: &mut Owner<'_>) {
    let expected = Report::Supported(owner.fixture.registration).receipt_json();
    assert_eq!(owner.display(|json| assert_eq!(json, expected)), Ok(true));
    assert!(owner.visible);
}

fn blocked(owner: &mut Owner<'_>, why: Failure) {
    let before = (owner.serial, owner.epoch, owner.reads());
    assert!(!owner.visible && owner.reader.is_none());
    assert_eq!(owner.refresh(), Err(why));
    assert_eq!(owner.display(|_| panic!("stale render")), Err(why));
    assert_eq!(before, (owner.serial, owner.epoch, owner.reads()));
}

#[test]
fn no_metadata_frame_or_content_before_explicit_fixture_id_consent() {
    let f = Fixture::good();
    let mut owner = Owner::new(&f);
    blocked(&mut owner, Failure::Inactive);
    let q = owner.question().unwrap();
    blocked(&mut owner, Failure::Inactive);
    owner.decide(q, Answer::Decline).unwrap();
    assert_eq!(owner.consent, Consent::Declined);
    blocked(&mut owner, Failure::Inactive);
    let q = owner.question().unwrap();
    owner.withdraw().unwrap();
    assert_eq!(
        owner.decide(q, Answer::AllowFixtureId),
        Err(Failure::StaleChoice)
    );
    assert_eq!(owner.consent, Consent::Withdrawn);
    blocked(&mut owner, Failure::Inactive);
    assert_eq!((owner.serial, owner.reads()), (0, 0));
}

#[test]
fn refresh_clears_display_and_equal_ticks_do_not_extend_the_exclusive_cutoff() {
    let f = Fixture::new(ReleaseSource::UsrLib, GOOD);
    let mut owner = Owner::new(&f);
    owner.tick(5).unwrap();
    let q = owner.question().unwrap();
    owner.tick(8).unwrap();
    owner.decide(q, Answer::AllowFixtureId).unwrap();
    assert_eq!(owner.consent, Consent::AllowIdUntil(5 + WINDOW));
    assert_eq!((owner.serial, owner.epoch, owner.reads()), (1, 2, 0));
    assert_eq!(owner.display(|_| panic!("bind is not a read")), Ok(false));
    for count in 1..=2 {
        owner.tick(8).unwrap();
        owner.refresh().unwrap();
        assert!(!owner.visible);
        show_match(&mut owner);
        show_match(&mut owner);
        assert_eq!(owner.reads(), count);
        assert_eq!(owner.epoch, 2);
    }
    assert_eq!(owner.serial, 12); // bind, empty display, two (three frames + two displays)
    owner.tick(5 + WINDOW - 1).unwrap();
    show_match(&mut owner);
    owner.tick(5 + WINDOW).unwrap();
    assert_eq!(owner.consent, Consent::Expired);
    assert_eq!(owner.epoch, 3);
    blocked(&mut owner, Failure::Inactive);
    assert_eq!(owner.reads(), 2);
}

#[test]
fn expired_and_superseded_answers_do_not_revive_or_damage_the_live_owner() {
    let f = Fixture::good();
    let mut owner = Owner::new(&f);
    let expired = owner.question().unwrap();
    owner.tick(WINDOW).unwrap();
    assert_eq!(owner.consent, Consent::Expired);
    let old = owner.question().unwrap();
    let fresh = owner.question().unwrap();
    assert_eq!(
        owner.decide(expired, Answer::AllowFixtureId),
        Err(Failure::StaleChoice)
    );
    assert_eq!(owner.serial, 0);
    owner.decide(fresh, Answer::AllowFixtureId).unwrap();
    owner.refresh().unwrap();
    show_match(&mut owner);
    let before = (owner.serial, owner.epoch, owner.reads());
    assert_eq!(
        owner.decide(old, Answer::Decline),
        Err(Failure::StaleChoice)
    );
    assert!(owner.visible);
    assert_eq!((owner.serial, owner.epoch, owner.reads()), before);
}

#[test]
fn identical_target_tick_epoch_and_label_do_not_accept_another_owners_answer() {
    let f = Fixture::good();
    let mut owner = Owner::new(&f);
    let mut other = Owner::new(&f);
    let local = owner.question().unwrap();
    let foreign = other.question().unwrap();
    assert_eq!(owner.consent, other.consent);
    assert_eq!(owner.epoch, other.epoch);
    assert_eq!(
        owner.decide(foreign, Answer::AllowFixtureId),
        Err(Failure::StaleChoice)
    );
    blocked(&mut owner, Failure::Inactive);
    owner.decide(local, Answer::AllowFixtureId).unwrap();
    owner.refresh().unwrap();
    show_match(&mut owner);
    blocked(&mut other, Failure::Inactive);
}

#[test]
fn withdrawal_or_reconsideration_clears_the_display_without_waiting_for_another_read() {
    let f = Fixture::good();
    for reconsider in [false, true] {
        let mut owner = Owner::new(&f);
        allow(&mut owner);
        owner.refresh().unwrap();
        show_match(&mut owner);
        let first = Rc::clone(&owner.generation);
        if reconsider {
            let q = owner.question().unwrap();
            blocked(&mut owner, Failure::Inactive);
            owner.decide(q, Answer::Decline).unwrap();
        } else {
            owner.withdraw().unwrap();
        }
        blocked(&mut owner, Failure::Inactive);
        assert_eq!(owner.reads(), 1);
        allow(&mut owner);
        assert!(!Rc::ptr_eq(&owner.generation, &first));
        assert!(owner.epoch > 2);
        assert_eq!(owner.display(|_| panic!("old display")), Ok(false));
        owner.refresh().unwrap();
        show_match(&mut owner);
        assert_eq!(owner.reads(), 2);
    }
}

#[test]
fn selection_a_b_a_requires_fresh_consent_even_for_the_same_original_handles() {
    let a = Fixture::good();
    let b = Fixture::good();
    assert_eq!(a.registration.label(), b.registration.label());
    assert_ne!(a.registration, b.registration);
    let mut owner = Owner::new(&a);
    let old = owner.question().unwrap();
    owner.replace(&b).unwrap();
    blocked(&mut owner, Failure::Inactive);
    allow(&mut owner);
    owner.refresh().unwrap();
    show_match(&mut owner);
    owner.replace(&a).unwrap();
    blocked(&mut owner, Failure::Inactive);
    let current = owner.question().unwrap();
    assert_eq!(
        owner.decide(old, Answer::AllowFixtureId),
        Err(Failure::StaleChoice)
    );
    blocked(&mut owner, Failure::Inactive);
    owner.decide(current, Answer::AllowFixtureId).unwrap();
    assert_eq!(owner.display(|_| panic!("old receipt")), Ok(false));
    owner.refresh().unwrap();
    show_match(&mut owner);
    assert_eq!(owner.reads(), 2);
}

#[test]
fn discovered_replacement_drops_the_binding_and_consent_does_not_override_old_handles() {
    for root in [false, true] {
        let f = Fixture::good();
        let mut owner = Owner::new(&f);
        allow(&mut owner);
        owner.refresh().unwrap();
        show_match(&mut owner);
        f.replace(root);
        let slot = if root {
            Slot::SelectedRoot
        } else {
            Slot::SelectedRelease
        };
        let why = Failure::Reader(Error::InvalidTarget(Closed::Object(
            slot,
            Fault::DifferentObject,
        )));
        assert_eq!(owner.display(|_| panic!("stale display")), Err(why));
        assert_eq!(owner.consent, Consent::Invalidated);
        blocked(&mut owner, Failure::Inactive);
        let q = owner.question().unwrap();
        assert_eq!(owner.decide(q, Answer::AllowFixtureId), Err(why));
        blocked(&mut owner, Failure::Inactive);
        assert_eq!(owner.reads(), 1);
    }
}

#[test]
fn a_read_denial_is_displayable_evidence_not_a_change_of_user_consent() {
    let f = Fixture::new(ReleaseSource::Etc, b"ID=unregistered\n");
    let mut owner = Owner::new(&f);
    allow(&mut owner);
    let before = (owner.epoch, owner.consent);
    owner.refresh().unwrap();
    let expected = Report::Denied(super::Denied::UnexpectedReleaseId).receipt_json();
    assert_eq!(owner.display(|json| assert_eq!(json, expected)), Ok(true));
    assert_eq!((owner.epoch, owner.consent), before);
    owner.withdraw().unwrap();
    blocked(&mut owner, Failure::Inactive);
}

#[test]
fn regressed_time_retires_a_live_result_and_never_reopens_this_clock_domain() {
    let f = Fixture::good();
    let mut owner = Owner::new(&f);
    owner.tick(10).unwrap();
    allow(&mut owner);
    owner.refresh().unwrap();
    show_match(&mut owner);
    let why = Failure::ClockRegressed;
    assert_eq!(owner.tick(9), Err(why));
    blocked(&mut owner, why);
    assert_eq!(owner.tick(11), Err(why));
    assert_eq!(owner.withdraw(), Err(why));
    assert_eq!(owner.replace(&f), Err(why));
    assert_eq!(owner.question().err(), Some(why));
}

#[test]
fn epoch_and_window_cannot_wrap_into_a_fresh_grant() {
    let f = Fixture::good();
    let mut owner = Owner::new(&f);
    owner.epoch = u64::MAX - 2;
    allow(&mut owner);
    owner.refresh().unwrap();
    show_match(&mut owner);
    assert_eq!(owner.epoch, u64::MAX);
    assert_eq!(owner.withdraw(), Err(Failure::EpochExhausted));
    blocked(&mut owner, Failure::EpochExhausted);
    let mut owner = Owner::new(&f);
    owner.tick(u64::MAX - WINDOW).unwrap();
    allow(&mut owner);
    assert_eq!(owner.consent, Consent::AllowIdUntil(u64::MAX));
    owner.tick(u64::MAX).unwrap();
    assert_eq!(owner.consent, Consent::Expired);
    assert_eq!(owner.question().err(), Some(Failure::WindowOverflow));
    blocked(&mut owner, Failure::WindowOverflow);
}

#[test]
fn serial_exhaustion_prevents_even_a_partial_refresh_or_display_reuse() {
    let f = Fixture::good();
    for left in 0..=2 {
        let mut owner = Owner::new(&f);
        owner.serial = u64::MAX - 5 - left;
        allow(&mut owner);
        owner.refresh().unwrap();
        show_match(&mut owner);
        assert_eq!(owner.serial, u64::MAX - left);
        assert_eq!(owner.refresh(), Err(Failure::SerialExhausted));
        blocked(&mut owner, Failure::SerialExhausted);
        assert_eq!(owner.reads(), 1);
    }
}

#[test]
fn a_failed_refresh_drops_old_display_and_only_a_reselected_fixture_can_recover() {
    let prior = Fixture::good();
    let next = Fixture::good();
    let mut owner = Owner::new(&prior);
    allow(&mut owner);
    owner.refresh().unwrap();
    show_match(&mut owner);
    let epoch = owner.epoch;
    prior.replace(false);
    assert_eq!(
        owner.refresh(),
        Err(Failure::Reader(Error::InvalidTarget(Closed::Object(
            Slot::SelectedRelease,
            Fault::DifferentObject,
        ))))
    );
    assert!(owner.epoch > epoch);
    assert_eq!(owner.consent, Consent::Invalidated);
    assert_eq!(owner.reads(), 1);
    blocked(&mut owner, Failure::Inactive);
    owner.replace(&next).unwrap();
    assert_eq!(owner.consent, Consent::Unasked);
    blocked(&mut owner, Failure::Inactive);
    allow(&mut owner);
    assert_eq!(owner.display(|_| panic!("old display")), Ok(false));
    owner.refresh().unwrap();
    show_match(&mut owner);
    assert_eq!(owner.reads(), 2);
}
