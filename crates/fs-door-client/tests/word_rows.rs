//! Conformance rows of the command a stamp is bound to: a stamp for `files/list` serves `files/list` and no other command.

mod support;

use fs_connection_local_contract::{StampParts, StampedWord};
use fs_core_value::{CheckedName as _, CommandWord, ModuleName};
use fs_door_client::Reason;
use support::{Counter, client, facts, key, parts, sign};

fn command(module: &str, word: &str) -> (ModuleName, CommandWord) {
    (
        ModuleName::parse(module).unwrap(),
        CommandWord::parse(word).unwrap(),
    )
}

fn bound(text: &str) -> StampParts {
    let mut stamp = parts();
    stamp.word = Some(StampedWord::parse(text).unwrap());
    stamp
}

#[test]
fn a_stamp_bound_to_one_command_serves_that_command_only() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let stamp = sign(&key(), bound("files/list"));
    let verified = door.verify(&facts(), Some(&stamp)).unwrap();
    let (module, word) = command("files", "list");
    assert!(verified.check_command(&module, &word).is_ok());
    for (module, word) in [
        ("groups", "list"),
        ("files", "delete"),
        ("groups", "delete"),
    ] {
        let (module, word) = command(module, word);
        assert_eq!(
            verified
                .check_command(&module, &word)
                .unwrap_err()
                .audit_reason(),
            Reason::Word
        );
    }
}

#[test]
fn a_stamp_bound_to_no_command_serves_any_command() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let stamp = sign(&key(), parts());
    let verified = door.verify(&facts(), Some(&stamp)).unwrap();
    assert!(verified.bound_command().is_none());
    let (module, word) = command("groups", "list");
    assert!(verified.check_command(&module, &word).is_ok());
}

fn ai_seat(text: &str) -> fs_connection_local_contract::names::ParticipantName {
    fs_connection_local_contract::names::ParticipantName::from_spelling(text).unwrap()
}

fn ai_parts(word: Option<&str>) -> StampParts {
    let mut stamp = parts();
    stamp.acting = fs_connection_local_contract::Acting::Ai;
    stamp.origin_acting = fs_connection_local_contract::Acting::Ai;
    stamp.seat = Some(ai_seat("claude-1"));
    stamp.origin_seat = Some(ai_seat("claude-1"));
    stamp.caller =
        fs_core_value::Reference::parse("urn:uuid:0192f5a0-7b1c-7cde-8f00-123456789abd").unwrap();
    stamp.principal = fs_core_value::Reference::parse("person:b").unwrap();
    stamp.word = word.map(|w| StampedWord::parse(w).unwrap());
    stamp
}

#[test]
fn a_stamp_of_an_ai_chain_that_names_no_command_serves_no_command() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let unbound = sign(&key(), ai_parts(None));
    let verified = door.verify(&facts(), Some(&unbound)).unwrap();
    let (module, word) = command("files", "list");
    assert_eq!(
        verified
            .check_command(&module, &word)
            .unwrap_err()
            .audit_reason(),
        Reason::Word
    );
    let bound = sign(&key(), ai_parts(Some("files/list")));
    let verified = door.verify(&facts(), Some(&bound)).unwrap();
    assert!(verified.check_command(&module, &word).is_ok());
    let (module, word) = command("files", "delete");
    assert!(verified.check_command(&module, &word).is_err());
}
