//! Pattern: Test rows (the owner's consent: a registered seat is enrolled only while its voucher's consent is live).

use super::*;

fn logged_in(w: &World) -> (SessionBook, Result<(), LoginNeeded>) {
    let epochs = Epochs::new(&w.store);
    let parts = w.parts(&epochs);
    let mut book = SessionBook::new();
    let result = book.login(&ask(1, "claude-strategy"), &parts);
    (book, result)
}

fn checked(w: &World, book: &SessionBook) -> Result<(), LoginNeeded> {
    let epochs = Epochs::new(&w.store);
    let parts = w.parts(&epochs);
    book.check(&connection(1), &peer(4242), &parts).map(|_| ())
}

#[test]
fn a_seat_with_the_consent_of_its_voucher_logs_in() {
    let w = world();
    let (book, login) = logged_in(&w);
    assert_eq!(login, Ok(()));
    assert_eq!(checked(&w, &book), Ok(()));
}

#[test]
fn no_consent_means_no_login() {
    let w = world();
    w.consents.list.borrow_mut().clear();
    let (book, login) = logged_in(&w);
    assert_eq!(login, Err(LoginNeeded));
    assert!(book.is_empty());
}

#[test]
fn an_expired_consent_is_refused_at_login_and_at_the_next_check() {
    let w = world();
    let (book, login) = logged_in(&w);
    assert_eq!(login, Ok(()));
    w.wall.0.set(Some(CONSENT_END));
    assert_eq!(checked(&w, &book), Err(LoginNeeded));
    let (_, again) = logged_in(&w);
    assert_eq!(again, Err(LoginNeeded));
}

#[test]
fn a_withdrawn_consent_ends_an_open_session_on_the_next_call() {
    let w = world();
    let (book, _) = logged_in(&w);
    w.consents
        .list
        .borrow_mut()
        .retain(|c| c.seat != name("claude-strategy"));
    assert_eq!(checked(&w, &book), Err(LoginNeeded));
}

#[test]
fn the_consent_of_another_seat_does_not_count() {
    let w = world();
    // the only record for the seat names ANOTHER seat: the store returns it for this name, the row must still refuse
    w.consents.list.borrow_mut()[0].seat = name("claude-reader");
    let epochs = Epochs::new(&w.store);
    let parts = w.parts(&epochs);
    let mut book = SessionBook::new();
    // `claude-strategy` has no consent of its own now; `claude-reader` still has its own
    assert_eq!(
        book.login(&ask(1, "claude-strategy"), &parts),
        Err(LoginNeeded)
    );
    assert_eq!(book.login(&ask(2, "claude-reader"), &parts), Ok(()));
}

#[test]
fn a_consent_given_by_someone_else_than_the_voucher_does_not_count() {
    let w = world();
    w.consents.list.borrow_mut()[0].owner = person(2);
    let (_, login) = logged_in(&w);
    assert_eq!(login, Err(LoginNeeded));
}

#[test]
fn an_unreadable_store_or_clock_fails_closed() {
    let w = world();
    w.consents.broken.set(true);
    assert_eq!(logged_in(&w).1, Err(LoginNeeded));
    w.consents.broken.set(false);
    w.wall.0.set(None);
    assert_eq!(logged_in(&w).1, Err(LoginNeeded));
}

#[test]
fn a_vouch_changed_under_an_open_session_ends_it_even_before_the_epoch_is_raised() {
    let mut w = world();
    let (book, _) = logged_in(&w);
    w.seats.list[0].voucher = person(2);
    assert_eq!(checked(&w, &book), Err(LoginNeeded));
}

#[test]
fn a_program_re_registered_under_an_open_session_ends_it_before_the_epoch_is_raised() {
    let mut w = world();
    let (book, _) = logged_in(&w);
    w.seats.list[0].image_path = "/usr/bin/other".to_owned();
    assert_eq!(checked(&w, &book), Err(LoginNeeded));
}

#[test]
fn a_narrowed_or_widened_word_set_ends_an_open_session_at_the_next_check() {
    let mut w = world();
    let (book, _) = logged_in(&w);
    w.seats.list[0].words = vec!["workflow/list".to_owned()];
    assert_eq!(checked(&w, &book), Err(LoginNeeded));
}
