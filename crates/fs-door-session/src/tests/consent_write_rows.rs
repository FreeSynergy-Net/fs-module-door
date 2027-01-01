//! Pattern: Test rows (the consent file and the writer: grant, extend, withdraw).

use super::*;
use crate::{
    CONSENT_CEILING, ConsentAudit, ConsentBook, ConsentEvent, ConsentFile, ConsentSink, SinkFailure,
};

const OWNER: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";

#[derive(Default)]
struct Sink {
    written: RefCell<Vec<Vec<Consent>>>,
    broken: Cell<bool>,
}

impl ConsentSink for Sink {
    fn replace(&self, rows: &[Consent]) -> Result<(), SinkFailure> {
        if self.broken.get() {
            return Err(SinkFailure);
        }
        self.written.borrow_mut().push(rows.to_vec());
        Ok(())
    }
}

#[derive(Default)]
struct Audit {
    events: RefCell<Vec<ConsentEvent>>,
    broken: Cell<bool>,
}

impl ConsentAudit for Audit {
    fn record(&self, event: &ConsentEvent) -> bool {
        if self.broken.get() {
            return false;
        }
        self.events.borrow_mut().push(event.clone());
        true
    }
}

fn seat_of(w: &World, who: &str) -> AiSeat {
    w.seats
        .list
        .iter()
        .find(|s| s.name == name(who))
        .unwrap()
        .clone()
}

fn at(ms: i64) -> Utc {
    Utc::from_millis(ms)
}

fn keep_all(_: &Consent) -> bool {
    true
}

#[test]
fn the_file_reads_strictly_and_a_bad_row_refuses_the_whole_file() {
    let good = format!(
        "format = \"fs-consents/1\"\n[[consent]]\nseat = \"claude-reader\"\nowner = \"{OWNER}\"\nuntil_ms = 5\n"
    );
    let file = ConsentFile::parse(&good).unwrap();
    assert_eq!(file.len(), 1);
    assert_eq!(file.rows()[0].until, at(5));
    let two =
        format!("{good}[[consent]]\nseat = \"claude-reader\"\nowner = \"{OWNER}\"\nuntil_ms = 6\n");
    assert_eq!(
        ConsentFile::parse(&two).unwrap_err().reason,
        "the seat has two consents"
    );
    let unknown = format!("{good}extra = 1\n");
    assert!(ConsentFile::parse(&unknown).is_err());
    let bad_owner = good.replace(OWNER, "not a reference");
    assert!(ConsentFile::parse(&bad_owner).is_err());
}

#[test]
fn grant_writes_one_row_for_the_voucher_and_the_audit_names_it() {
    let w = world();
    let (sink, audit) = (Sink::default(), Audit::default());
    let book = ConsentBook::new(Vec::new(), &sink, &audit, CONSENT_CEILING);
    let seat = seat_of(&w, "claude-reader");
    book.grant(
        &person(1),
        &seat,
        at(WALL_NOW + 1000),
        at(WALL_NOW),
        &keep_all,
    )
    .unwrap();
    assert_eq!(sink.written.borrow().len(), 1);
    assert_eq!(book.rows()[0].owner, person(1));
    assert_eq!(audit.events.borrow()[0].word, "grant");
    assert_eq!(audit.events.borrow()[0].until, Some(at(WALL_NOW + 1000)));
}

#[test]
fn only_the_current_voucher_may_consent_and_the_owner_is_never_the_callers_word() {
    let w = world();
    let (sink, audit) = (Sink::default(), Audit::default());
    let book = ConsentBook::new(Vec::new(), &sink, &audit, CONSENT_CEILING);
    // `claude-reader` is vouched for by person 1; person 2 asks
    let refused = book
        .grant(
            &person(2),
            &seat_of(&w, "claude-reader"),
            at(WALL_NOW + 1000),
            at(WALL_NOW),
            &keep_all,
        )
        .unwrap_err();
    assert_eq!(refused.reason, "the caller is not the voucher of the seat");
    assert_eq!(*sink.written.borrow(), Vec::<Vec<Consent>>::new());
    assert_eq!(*audit.events.borrow(), Vec::<ConsentEvent>::new());
}

#[test]
fn the_end_is_after_now_and_never_past_the_ceiling() {
    let w = world();
    let (sink, audit) = (Sink::default(), Audit::default());
    let book = ConsentBook::new(Vec::new(), &sink, &audit, CONSENT_CEILING);
    let seat = seat_of(&w, "claude-reader");
    let ceiling_ms = i64::try_from(CONSENT_CEILING.as_millis()).unwrap();
    for bad in [WALL_NOW, WALL_NOW - 1, WALL_NOW + ceiling_ms + 1] {
        assert!(
            book.grant(&person(1), &seat, at(bad), at(WALL_NOW), &keep_all)
                .is_err()
        );
    }
    book.grant(
        &person(1),
        &seat,
        at(WALL_NOW + ceiling_ms),
        at(WALL_NOW),
        &keep_all,
    )
    .unwrap();
    // a setting may only LOWER the ceiling
    let low = ConsentBook::new(Vec::new(), &sink, &audit, Duration::from_secs(1));
    assert!(
        low.grant(
            &person(1),
            &seat,
            at(WALL_NOW + 2000),
            at(WALL_NOW),
            &keep_all
        )
        .is_err()
    );
    let above = ConsentBook::new(Vec::new(), &sink, &audit, CONSENT_CEILING * 2);
    assert!(
        above
            .grant(
                &person(1),
                &seat,
                at(WALL_NOW + ceiling_ms + 1),
                at(WALL_NOW),
                &keep_all
            )
            .is_err()
    );
}

#[test]
fn extend_sets_the_end_it_never_adds_and_needs_a_live_consent() {
    let w = world();
    let (sink, audit) = (Sink::default(), Audit::default());
    let book = ConsentBook::new(Vec::new(), &sink, &audit, CONSENT_CEILING);
    let seat = seat_of(&w, "claude-reader");
    assert_eq!(
        book.extend(
            &person(1),
            &seat,
            at(WALL_NOW + 10),
            at(WALL_NOW),
            &keep_all
        )
        .unwrap_err()
        .reason,
        "there is no live consent to extend"
    );
    book.grant(
        &person(1),
        &seat,
        at(WALL_NOW + 1000),
        at(WALL_NOW),
        &keep_all,
    )
    .unwrap();
    book.extend(
        &person(1),
        &seat,
        at(WALL_NOW + 5000),
        at(WALL_NOW + 10),
        &keep_all,
    )
    .unwrap();
    assert_eq!(book.rows().len(), 1);
    assert_eq!(book.rows()[0].until, at(WALL_NOW + 5000));
}

#[test]
fn rows_of_a_former_voucher_are_dropped_at_the_next_write() {
    let w = world();
    let (sink, audit) = (Sink::default(), Audit::default());
    let stale = Consent {
        seat: name("other-seat"),
        owner: person(9),
        until: at(WALL_NOW + 99),
    };
    let book = ConsentBook::new(vec![stale], &sink, &audit, CONSENT_CEILING);
    let keep = |c: &Consent| c.owner == person(2) || c.seat != name("other-seat");
    book.grant(
        &person(1),
        &seat_of(&w, "claude-reader"),
        at(WALL_NOW + 1000),
        at(WALL_NOW),
        &keep,
    )
    .unwrap();
    assert!(book.rows().iter().all(|c| c.seat != name("other-seat")));
}

#[test]
fn withdraw_removes_the_row_and_raises_the_epoch_so_a_session_ends() {
    let w = world();
    let (sink, audit) = (Sink::default(), Audit::default());
    let epochs = Epochs::new(&w.store);
    let parts = w.parts(&epochs);
    let mut sessions = SessionBook::new();
    sessions.login(&ask(1, "claude-reader"), &parts).unwrap();
    let seat = seat_of(&w, "claude-reader");
    let rows = w.consents.list.borrow().clone();
    let book = ConsentBook::new(rows, &sink, &audit, CONSENT_CEILING);
    book.withdraw(&person(1), &seat, at(WALL_NOW), &epochs, &keep_all)
        .unwrap();
    assert!(book.rows().iter().all(|c| c.seat != seat.name));
    assert_eq!(audit.events.borrow()[0].word, "withdraw");
    w.consents.list.borrow_mut().retain(|c| c.seat != seat.name);
    assert_eq!(
        sessions
            .check(&connection(1), &peer(4242), &parts)
            .map(|_| ()),
        Err(LoginNeeded)
    );
}

#[test]
fn a_file_or_audit_that_cannot_be_written_changes_nothing() {
    let w = world();
    let (sink, audit) = (Sink::default(), Audit::default());
    let book = ConsentBook::new(Vec::new(), &sink, &audit, CONSENT_CEILING);
    let seat = seat_of(&w, "claude-reader");
    sink.broken.set(true);
    assert!(
        book.grant(
            &person(1),
            &seat,
            at(WALL_NOW + 1000),
            at(WALL_NOW),
            &keep_all
        )
        .is_err()
    );
    assert_eq!(book.rows(), Vec::new());
    sink.broken.set(false);
    audit.broken.set(true);
    assert!(
        book.grant(
            &person(1),
            &seat,
            at(WALL_NOW + 1000),
            at(WALL_NOW),
            &keep_all
        )
        .is_err()
    );
    assert_eq!(book.rows(), Vec::new());
    assert_eq!(*sink.written.borrow(), Vec::<Vec<Consent>>::new());
}
