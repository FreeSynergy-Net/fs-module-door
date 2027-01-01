//! Pattern: Test rows (epochs, switches, replacing a login, the ceiling of the book, public words).

use super::*;
use fs_core_os::UserId;

#[test]
fn a_raised_epoch_makes_the_old_session_stale_on_the_next_call() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    book.login(&ask(1, "claude-strategy"), &w.parts(&epochs))
        .unwrap();
    book.login(&ask(2, "claude-reader"), &w.parts(&epochs))
        .unwrap();
    assert_eq!(epochs.raise(&name("claude-strategy")), Ok(1));
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err()
    );
    assert!(
        book.check(&connection(2), &peer(4242), &w.parts(&epochs))
            .is_ok(),
        "only that seat"
    );
    // a new login after the raise works at the new epoch
    book.login(&ask(1, "claude-strategy"), &w.parts(&epochs))
        .unwrap();
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_ok()
    );
    assert_eq!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .unwrap()
            .epoch(),
        1
    );
}

#[test]
fn a_change_of_the_voucher_raises_every_seat_it_vouches_for_and_no_other() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    for (n, who) in [
        (1, "claude-strategy"),
        (2, "claude-reader"),
        (3, "other-seat"),
    ] {
        book.login(&ask(n, who), &w.parts(&epochs)).unwrap();
    }
    assert_eq!(epochs.raise_vouched(&w.seats, &person(1)), Ok(2));
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err()
    );
    assert!(
        book.check(&connection(2), &peer(4242), &w.parts(&epochs))
            .is_err()
    );
    assert!(
        book.check(&connection(3), &peer(4242), &w.parts(&epochs))
            .is_ok(),
        "the seat of another person stays"
    );
}

#[test]
fn epochs_only_rise_and_a_failed_write_changes_nothing() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let seat = name("claude-strategy");
    assert_eq!(epochs.raise(&seat), Ok(1));
    assert_eq!(epochs.raise(&seat), Ok(2));
    assert_eq!(epochs.current(&seat), Ok(2));
    w.store.broken.set(true);
    assert_eq!(epochs.raise(&seat), Err(StoreFailure));
    w.store.broken.set(false);
    assert_eq!(epochs.current(&seat), Ok(2), "nothing was written");
    // the top of the number cannot wrap to zero
    w.store
        .map
        .borrow_mut()
        .insert(format!("{seat:?}"), u64::MAX);
    assert_eq!(epochs.raise(&seat), Err(StoreFailure));
    assert_eq!(epochs.current(&seat), Ok(u64::MAX));
}

#[test]
fn the_switches_are_read_live_and_a_switch_that_cannot_be_read_is_closed() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    book.login(&ask(1, "claude-strategy"), &w.parts(&epochs))
        .unwrap();
    *w.stop_state.lock().unwrap() = Stop::Pulled;
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err(),
        "STOP AI pulled"
    );
    assert_eq!(
        book.login(&ask(2, "claude-strategy"), &w.parts(&epochs)),
        Err(LoginNeeded)
    );
    *w.stop_state.lock().unwrap() = Stop::Open;
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_ok(),
        "read live: it opens again, the session was never cached closed"
    );
    w.switches.mcp.set(Ok(false));
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err(),
        "fs.mcp.enabled off"
    );
    w.switches.mcp.set(Err(SwitchesFailure));
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err(),
        "unreadable"
    );
    w.switches.mcp.set(Ok(true));
    *w.stop_state.lock().unwrap() = Stop::Unreadable;
    assert_eq!(
        book.login(&ask(3, "claude-strategy"), &w.parts(&epochs)),
        Err(LoginNeeded)
    );
}

#[test]
fn a_new_login_on_a_connection_replaces_the_session_and_a_failed_one_leaves_none() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    book.login(&ask(1, "claude-strategy"), &w.parts(&epochs))
        .unwrap();
    book.login(&ask(1, "claude-reader"), &w.parts(&epochs))
        .unwrap();
    let s = book
        .check(&connection(1), &peer(4242), &w.parts(&epochs))
        .unwrap();
    assert_eq!(s.name(), &name("claude-reader"));
    assert_eq!(book.len(), 1);
    assert_eq!(
        book.login(&ask(1, "unknown-seat"), &w.parts(&epochs)),
        Err(LoginNeeded)
    );
    assert!(
        book.is_empty(),
        "a failed login does not keep the old session"
    );
}

#[test]
fn a_public_word_needs_the_sheet_and_the_door_list_and_a_module_cannot_make_its_own_word_public() {
    let list = PublicWords::standard();
    assert!(list.answers_without_session("help", true));
    assert!(list.answers_without_session("version", true));
    assert!(
        !list.answers_without_session("help", false),
        "the sheet says not public"
    );
    assert!(
        !list.answers_without_session("workflow.run", true),
        "not on the door list"
    );
    assert!(list.check_declared("help", true).is_ok());
    assert!(list.check_declared("workflow.run", false).is_ok());
    let refused = list.check_declared("workflow.run", true).unwrap_err();
    assert_eq!(refused.word, "workflow.run");
    assert!(!list.answers_without_session("workflow.list", true));
}

#[test]
fn the_public_list_parses_strictly_enough() {
    let list = PublicWords::parse("# c\n\n help \nwith space\nversion\n");
    assert!(
        list.answers_without_session("help", true) && list.answers_without_session("version", true)
    );
    assert!(!list.answers_without_session("with space", true));
}

fn on(n: usize, seat: &str) -> Login {
    let mut login = ask(1, seat);
    let bytes = u16::try_from(n).unwrap().to_be_bytes();
    let mut id = [0_u8; 16];
    id[..2].copy_from_slice(&bytes);
    login.connection = ConnectionId::from_bytes(id);
    login
}

/// A world with `count` more seats of the same user and program.
fn world_with_seats(count: usize) -> super::World {
    let mut w = world();
    for n in 0..count {
        let mut seat = w.seats.list[1].clone();
        seat.name = name(&format!("extra-{n}"));
        w.consents.list.borrow_mut().push(Consent {
            seat: seat.name.clone(),
            owner: seat.voucher.clone(),
            until: Utc::from_millis(CONSENT_END),
        });
        w.seats.list.push(seat);
    }
    w
}

#[test]
fn one_seat_cannot_fill_the_book_for_the_others() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    for n in 0..MAX_SESSIONS_PER_SEAT {
        book.login(&on(n, "claude-reader"), &w.parts(&epochs))
            .unwrap();
    }
    assert_eq!(
        book.login(
            &on(MAX_SESSIONS_PER_SEAT, "claude-reader"),
            &w.parts(&epochs)
        ),
        Err(LoginNeeded),
        "past the cap of one seat a login is refused"
    );
    assert_eq!(
        book.login(&on(0, "claude-reader"), &w.parts(&epochs)),
        Ok(()),
        "a new login on a held connection replaces its session"
    );
    book.login(&on(1000, "claude-strategy"), &w.parts(&epochs))
        .unwrap();
}

#[test]
fn the_cap_of_a_seat_counts_one_user_only() {
    let mut w = world();
    let mut other_user = w.seats.list[1].clone();
    other_user.uid = 1001;
    w.seats.list.push(other_user);
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    for n in 0..MAX_SESSIONS_PER_SEAT {
        book.login(&on(n, "claude-reader"), &w.parts(&epochs))
            .unwrap();
    }
    let mut other = on(2000, "claude-reader");
    other.peer.user = UserId::from_unix_uid(1001);
    book.login(&other, &w.parts(&epochs))
        .expect("the same seat name of another user has its own count");
}

#[test]
fn the_book_has_a_ceiling_and_a_login_sweeps_the_ended_sessions() {
    let w = world_with_seats(MAX_SESSIONS / MAX_SESSIONS_PER_SEAT);
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    let mut next = 0;
    for seat in 0..MAX_SESSIONS / MAX_SESSIONS_PER_SEAT {
        for _ in 0..MAX_SESSIONS_PER_SEAT {
            book.login(&on(next, &format!("extra-{seat}")), &w.parts(&epochs))
                .unwrap();
            next += 1;
        }
    }
    assert_eq!(book.len(), MAX_SESSIONS);
    assert_eq!(
        book.login(&on(next, "claude-reader"), &w.parts(&epochs)),
        Err(LoginNeeded),
        "past the ceiling a login is refused"
    );
    assert_eq!(
        book.login(&on(0, "extra-0"), &w.parts(&epochs)),
        Ok(()),
        "a new login on a held connection replaces its session and needs no room"
    );
    w.clock.set_ticks(Duration::from_secs(100 + 2 * 3600));
    book.login(&on(next, "claude-reader"), &w.parts(&epochs))
        .unwrap();
    assert_eq!(book.len(), 1, "the ended sessions were swept");
}
