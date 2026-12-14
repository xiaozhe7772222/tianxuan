use std::num::NonZeroU64;
use tianxuan_runtime_core::preview_report::{
    Capability, Check, ReadEvent, Rejection, Retired, Route, Source, WriteEvent,
};
use tianxuan_runtime_core::preview_wire::{
    Callback, Channel, Error, Malformed, UntrustedFrame, LEN, VERSION,
};

const ROUTE: Route = Route::ConfirmedOrdinaryApplication;
const READ: ReadEvent = ReadEvent::FixtureDocumentOpened;
const WRITE: WriteEvent = WriteEvent::UserEditCommitted;
const NO_READ: ReadEvent = ReadEvent::Unobserved;
const NO_WRITE: WriteEvent = WriteEvent::Unobserved;
const BINDING: u64 = 0x0123_4567_89ab_cdef;
const DEADLINE: u64 = 0xfedc_ba98_7654_3210;
const GOLDEN: [u8; 32] = [
    0x54, 0x58, 0x52, 0x50, 1, 1, 0, 0, 0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 0x01, 1, 0, 0, 0,
    0, 0, 0, 0, 0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe,
];

fn channel(tag: u64) -> Channel {
    Channel::new(NonZeroU64::new(tag).unwrap())
}

fn publish(c: &mut Channel, read: ReadEvent, write: WriteEvent) -> (Callback, [u8; LEN]) {
    let observation = c.begin(0, DEADLINE).unwrap().observed(read, write);
    c.publish(observation, ROUTE, 0).unwrap()
}

fn offered() -> (Channel, Callback, [u8; LEN]) {
    let mut c = channel(BINDING);
    let (cb, bytes) = publish(&mut c, READ, NO_WRITE);
    (c, cb, bytes)
}

#[test]
fn canonical_envelope_and_unsigned_words_preserve_every_bit_above_javascript_integer_precision() {
    let (mut c, cb, bytes) = offered();
    assert_eq!(LEN, 32);
    assert_eq!(VERSION, 1);
    assert_eq!(bytes, GOLDEN);
    let words = [
        0x5052_5854,
        0x0000_0101,
        0x89ab_cdef,
        0x0123_4567,
        1,
        0,
        0x7654_3210,
        0xfedc_ba98,
    ];
    let frame = UntrustedFrame::decode(&bytes).unwrap();
    assert_eq!(frame.words(), words);
    let back = UntrustedFrame::from_words(words).unwrap();
    assert_eq!(back, frame);
    assert_eq!(back.encode(), bytes);
    assert_eq!(c.current(0), Ok(None));
    c.accept(cb, &back.encode(), 1).unwrap();
    let local = c.current(2).unwrap().unwrap();
    assert_eq!(local.check(Capability::ProjectRead), Check::Passed);
    assert_eq!(local.check(Capability::ProjectWrite), Check::NotChecked);
}

#[test]
fn four_flag_values_are_checked_against_the_local_round_not_trusted_as_authority() {
    for observed in 0..=3 {
        for claimed in 0..=3 {
            let mut c = channel(BINDING);
            let (cb, mut bytes) = publish(
                &mut c,
                if observed & 1 == 0 { NO_READ } else { READ },
                if observed & 2 == 0 { NO_WRITE } else { WRITE },
            );
            assert_eq!(bytes[5], observed);
            bytes[5] = claimed;
            assert!(UntrustedFrame::decode(&bytes).is_ok());
            let result = c.accept(cb, &bytes, 0);
            if observed != claimed {
                assert_eq!(result, Err(Error::EvidenceMismatch));
                assert_eq!(c.current(0), Ok(None));
                continue;
            }
            result.unwrap();
            let local = c.current(0).unwrap().unwrap();
            for cap in [
                Capability::Root,
                Capability::Shizuku,
                Capability::Chroot,
                Capability::Proot,
                Capability::Pty,
            ] {
                assert_eq!(local.check(cap), Check::NotChecked);
            }
            assert_eq!(
                local.check(Capability::ProjectRead) == Check::Passed,
                observed & 1 != 0
            );
            assert_eq!(
                local.check(Capability::ProjectWrite) == Check::Passed,
                observed & 2 != 0
            );
        }
    }
}

#[test]
fn truncation_extension_text_claims_and_empty_payloads_are_not_packets() {
    for n in 0..LEN {
        assert_eq!(UntrustedFrame::decode(&GOLDEN[..n]), Err(Malformed::Length));
    }
    let mut oversized = GOLDEN.to_vec();
    for _ in 0..=LEN {
        oversized.push(0);
        assert_eq!(UntrustedFrame::decode(&oversized), Err(Malformed::Length));
    }
    for text in [
        r#"{"root":"passed","chroot":"passed"}"#,
        r#"{"effectivePrivilege":"application","privilegeStatus":"active"}"#,
        "TXRP1:projectWrite=passed",
        include_str!("fixtures/preview-ordinary-ui8.ndjson")
            .lines()
            .next()
            .unwrap(),
    ] {
        let (mut c, cb, _) = offered();
        assert!(matches!(
            c.accept(cb, text.as_bytes(), 1),
            Err(Error::Malformed(_))
        ));
        assert_eq!(c.current(2), Ok(None));
    }
}

#[test]
fn syntax_errors_are_specific_and_reserved_space_is_not_silently_accepted() {
    for (index, value, why) in [
        (0, b'X', Malformed::Magic),
        (4, 0, Malformed::Version),
        (4, 2, Malformed::Version),
        (5, 4, Malformed::UnknownFlags),
        (5, 0x83, Malformed::UnknownFlags),
        (6, 1, Malformed::Reserved),
        (7, 255, Malformed::Reserved),
    ] {
        let mut bytes = GOLDEN;
        bytes[index] = value;
        assert_eq!(UntrustedFrame::decode(&bytes), Err(why));
    }
    for (offset, why) in [
        (8, Malformed::ZeroBinding),
        (16, Malformed::ZeroRound),
        (24, Malformed::ZeroDeadline),
    ] {
        let mut bytes = GOLDEN;
        bytes[offset..offset + 8].fill(0);
        assert_eq!(UntrustedFrame::decode(&bytes), Err(why));
    }
    let mut words = UntrustedFrame::decode(&GOLDEN).unwrap().words();
    words[1] |= 1 << 31;
    assert_eq!(UntrustedFrame::from_words(words), Err(Malformed::Reserved));
}

#[test]
fn all_8160_single_byte_substitutions_are_rejected_before_any_display() {
    let mut checked = 0;
    for i in 0..LEN {
        for b in u8::MIN..=u8::MAX {
            if GOLDEN[i] == b {
                continue;
            }
            let (mut c, cb, mut bytes) = offered();
            bytes[i] = b;
            assert!(c.accept(cb, &bytes, 1).is_err(), "substitution at {i}: {b}");
            assert_eq!(c.current(1), Ok(None));
            checked += 1;
        }
    }
    assert_eq!(checked, 8160);
}

#[test]
fn byte_identical_packets_cannot_transfer_the_local_callback_to_a_new_session() {
    // Deliberately repeat the numeric tag to prove it is not the local identity.
    let old = {
        let (_old, cb, bytes) = offered();
        (cb, bytes)
    };
    let (mut fresh, cb, bytes) = offered();
    assert_eq!(old.1, bytes);
    assert_eq!(
        fresh.accept(old.0, &old.1, u64::MAX),
        Err(Error::StaleCallback)
    );
    assert_eq!(fresh.current(1), Ok(None));
    fresh.accept(cb, &bytes, 2).unwrap();
    assert!(fresh.current(3).unwrap().is_some());
}

#[test]
fn correct_current_callback_rejects_other_binding_older_round_or_altered_expiry() {
    let (mut a, cb, _) = offered();
    let mut other = channel(BINDING + 1);
    let (_unused, foreign) = publish(&mut other, READ, NO_WRITE);
    assert_eq!(a.accept(cb, &foreign, 0), Err(Error::BindingMismatch));
    assert_eq!(a.current(0), Ok(None));

    let (mut b, old_cb, old) = offered();
    let (new_cb, _) = publish(&mut b, READ, NO_WRITE);
    assert_eq!(b.accept(old_cb, &old, 0), Err(Error::StaleCallback));
    assert_eq!(b.accept(new_cb, &old, 0), Err(Error::RoundMismatch));
    assert_eq!(b.current(0), Ok(None));

    for altered in [1, DEADLINE - 1, DEADLINE + 1, u64::MAX] {
        let (mut c, cb, mut bytes) = offered();
        bytes[24..32].copy_from_slice(&altered.to_le_bytes());
        assert_eq!(c.accept(cb, &bytes, 0), Err(Error::DeadlineMismatch));
        assert_eq!(c.current(0), Ok(None));
    }
}

#[test]
fn a_new_round_invalidates_the_previous_display_and_pending_callback_even_if_it_fails() {
    let (mut c, first, bytes) = offered();
    c.accept(first, &bytes, 0).unwrap();
    assert!(c.current(0).unwrap().is_some());
    let (second, _) = publish(&mut c, NO_READ, WRITE);
    assert_eq!(c.current(0), Ok(None));
    assert_eq!(
        c.begin(1, 1).unwrap_err(),
        Error::Lifecycle(Rejection::InvalidWindow)
    );
    assert_eq!(c.accept(second, &bytes, 1), Err(Error::StaleCallback));
    let attempt = c.begin(2, 4).unwrap().observed(READ, WRITE);
    assert_eq!(
        c.publish(attempt, Route::Unconfirmed, 3).unwrap_err(),
        Error::Lifecycle(Rejection::UnconfirmedRoute)
    );
    assert_eq!(c.current(3), Ok(None));
}

#[test]
fn stale_local_observation_cannot_displace_a_newer_verified_result() {
    let (mut c, cb, bytes) = offered();
    let mut external = Source::default();
    let stale = external.begin(1, 20).unwrap().observed(READ, WRITE);
    assert_eq!(
        c.publish(stale, ROUTE, u64::MAX).unwrap_err(),
        Error::Lifecycle(Rejection::StaleRound)
    );
    c.accept(cb, &bytes, 1).unwrap();
    assert!(c.current(1).unwrap().is_some());
    let stale = external.begin(2, 20).unwrap().observed(READ, WRITE);
    assert_eq!(
        c.publish(stale, ROUTE, 0).unwrap_err(),
        Error::Lifecycle(Rejection::StaleRound)
    );
    assert!(c.current(2).unwrap().is_some());
}

#[test]
fn expiration_is_checked_before_decoding_and_again_when_viewed() {
    let (mut a, cb, mut bytes) = offered();
    bytes[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(a.accept(cb, &bytes, DEADLINE), Err(Error::NoLiveReport));
    assert_eq!(a.current(DEADLINE), Ok(None));
    let (mut b, cb, bytes) = offered();
    b.accept(cb, &bytes, DEADLINE - 1).unwrap();
    assert!(b.current(DEADLINE - 1).unwrap().is_some());
    assert_eq!(b.current(DEADLINE), Ok(None));
    let (mut c, cb, bytes) = offered();
    assert_eq!(c.current(DEADLINE), Ok(None));
    assert_eq!(c.accept(cb, &bytes, DEADLINE), Err(Error::StaleCallback));
}

#[test]
fn retirement_and_monotonic_clock_rollback_do_not_restore_a_previous_report() {
    for why in [
        Retired::Restarted,
        Retired::ProjectChanged,
        Retired::AuthorityChanged,
        Retired::Revoked,
        Retired::Disposed,
        Retired::ClockRegressed,
    ] {
        let (mut c, cb, bytes) = offered();
        c.retire(why);
        assert_eq!(c.accept(cb, &bytes, 0), Err(Error::StaleCallback));
        assert_eq!(c.current(0), Err(Error::Lifecycle(Rejection::Retired(why))));
        let (mut d, cb, bytes) = offered();
        d.accept(cb, &bytes, 0).unwrap();
        d.retire(why);
        assert_eq!(d.current(0), Err(Error::Lifecycle(Rejection::Retired(why))));
    }
    let (mut c, cb, bytes) = offered();
    assert_eq!(c.current(3), Ok(None));
    let rollback = Error::Lifecycle(Rejection::Retired(Retired::ClockRegressed));
    assert_eq!(c.accept(cb, &bytes, 2), Err(rollback));
    assert_eq!(c.current(4), Err(rollback));
}

#[test]
fn a_malformed_matching_callback_can_only_be_recovered_with_fresh_local_evidence() {
    let (mut c, cb, bytes) = offered();
    assert_eq!(
        c.accept(cb, &bytes[..31], 0),
        Err(Error::Malformed(Malformed::Length))
    );
    assert_eq!(c.current(0), Ok(None));
    let (next, fresh) = publish(&mut c, NO_READ, WRITE);
    c.accept(next, &fresh, 0).unwrap();
    let clean = c.current(0).unwrap().unwrap();
    assert_eq!(clean.check(Capability::ProjectRead), Check::NotChecked);
    assert_eq!(clean.check(Capability::ProjectWrite), Check::Passed);
}
