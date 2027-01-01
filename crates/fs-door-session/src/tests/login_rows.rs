//! Pattern: Test rows (login, the check on every call, lifetime, reboot).

use super::*;
use fs_core_os::ProcessStart;
use fs_core_os::UserId;

#[test]
fn a_registered_seat_logs_in_and_every_check_finds_the_session() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let parts = w.parts(&epochs);
    let mut book = SessionBook::new();
    book.login(&ask(1, "claude-strategy"), &parts).unwrap();
    let session = book.check(&connection(1), &peer(4242), &parts).unwrap();
    assert_eq!(session.name(), &name("claude-strategy"));
    assert_eq!(session.voucher(), &person(1));
    assert!(session.allows("workflow/run") && !session.allows("workflow.delete"));
}

#[test]
fn without_a_session_every_cause_is_the_same_login_needed() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let parts = w.parts(&epochs);
    let mut book = SessionBook::new();
    // no login at all
    let none = book.check(&connection(1), &peer(4242), &parts).map(|_| ());
    assert_eq!(none, Err(LoginNeeded));
    assert_eq!(LoginNeeded.to_string(), LOGIN_NEEDED);
    // an unknown name, a person's name, a wrong program, a wrong user all fail with the same value
    assert_eq!(
        book.login(&ask(2, "unknown-seat"), &parts),
        Err(LoginNeeded)
    );
    let mut other_image = ask(3, "claude-strategy");
    other_image.image_path = "/home/me/evil".to_owned();
    assert_eq!(book.login(&other_image, &parts), Err(LoginNeeded));
    let mut other_user = ask(4, "claude-strategy");
    other_user.peer.user = UserId::from_unix_uid(1001);
    assert_eq!(book.login(&other_user, &parts), Err(LoginNeeded));
    assert!(book.is_empty());
}

#[test]
fn a_session_used_from_another_connection_or_another_process_is_refused() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let parts = w.parts(&epochs);
    let mut book = SessionBook::new();
    book.login(&ask(1, "claude-strategy"), &parts).unwrap();
    assert!(book.check(&connection(2), &peer(4242), &parts).is_err());
    assert!(
        book.check(&connection(1), &peer(4243), &parts).is_err(),
        "another process id"
    );
    let mut reused = peer(4242);
    reused.started = ProcessStart::from_raw(60);
    assert!(
        book.check(&connection(1), &reused, &parts).is_err(),
        "a reused process id"
    );
    book.end(&connection(1));
    assert!(book.check(&connection(1), &peer(4242), &parts).is_err());
}

#[test]
fn the_session_ends_at_its_deadline_and_never_after_the_ceiling() {
    let mut w = world();
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    w.lifetime = Lifetime::new(Duration::from_hours(5));
    {
        let parts = w.parts(&epochs);
        book.login(&ask(1, "claude-strategy"), &parts).unwrap();
        let session = book.check(&connection(1), &peer(4242), &parts).unwrap();
        assert_eq!(
            session.ends(),
            Ticks::since_boot(Duration::from_secs(100) + AI_CEILING),
            "the setting is capped at one hour"
        );
    }
    w.clock.set_ticks(
        (Duration::from_secs(100) + AI_CEILING)
            .checked_sub(Duration::from_millis(1))
            .unwrap(),
    );
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_ok()
    );
    w.clock.set_ticks(Duration::from_secs(100) + AI_CEILING);
    assert_eq!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .map(|_| ()),
        Err(LoginNeeded)
    );
}

#[test]
fn a_shorter_setting_gives_a_shorter_session() {
    let mut w = world();
    w.lifetime = Lifetime::new(Duration::from_secs(60));
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    book.login(&ask(1, "claude-strategy"), &w.parts(&epochs))
        .unwrap();
    w.clock.set_ticks(Duration::from_secs(160));
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err()
    );
}

#[test]
fn a_reboot_a_missing_clock_and_an_unreadable_store_close_the_session() {
    let w = world();
    let epochs = Epochs::new(&w.store);
    let mut book = SessionBook::new();
    book.login(&ask(1, "claude-strategy"), &w.parts(&epochs))
        .unwrap();
    w.clock.set_boot(BootId::parse("boot-2").unwrap());
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err(),
        "another boot"
    );
    w.clock.set_boot(BootId::parse("boot-1").unwrap());
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_ok()
    );
    w.clock.set_away(true);
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err(),
        "no clock"
    );
    w.clock.set_away(false);
    w.store.broken.set(true);
    assert!(
        book.check(&connection(1), &peer(4242), &w.parts(&epochs))
            .is_err(),
        "store unreadable"
    );
    w.store.broken.set(false);
    w.seats.broken.set(true);
    assert_eq!(
        book.login(&ask(2, "claude-strategy"), &w.parts(&epochs)),
        Err(LoginNeeded),
        "seat store unreadable at login"
    );
}
