//! Pattern: Test rows (the closed table of seat profiles in the seat file).

use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::UserId;

use crate::{AiSeats, SeatFile};

const V: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";
const A: &str = "urn:uuid:00000000-0000-4000-8000-0000000000a1";

fn file(row: &str) -> String {
    format!(
        "format = \"fs-seats/1\"\n[[seat]]\nname = \"claude-reader\"\nuid = 1000\nimage = \"/usr/bin/fs-starter\"\nvoucher = \"{V}\"\nactor = \"{A}\"\n{row}\n"
    )
}

#[test]
fn a_profile_name_expands_to_the_words_of_the_table() {
    let seats = SeatFile::parse(&file("profile = \"seat.ai.reader\"")).unwrap();
    let name = ParticipantName::from_spelling("claude-reader").unwrap();
    let seat = seats
        .seat(&UserId::from_unix_uid(1000), &name)
        .unwrap()
        .unwrap();
    assert_eq!(seat.words, vec!["workflow/list".to_owned()]);
}

#[test]
fn an_unknown_profile_refuses_the_whole_file() {
    let refused = SeatFile::parse(&file("profile = \"seat.ai.admin\"")).unwrap_err();
    assert_eq!(refused.reason, "the profile is not in the closed table");
    assert_eq!(refused.line, 1);
}

#[test]
fn a_profile_together_with_words_is_refused() {
    let both = file("profile = \"seat.ai.reader\"\nwords = [\"workflow/run\"]");
    assert_eq!(
        SeatFile::parse(&both).unwrap_err().reason,
        "a seat names a profile or its own words, never both"
    );
}

#[test]
fn a_seat_with_neither_a_profile_nor_words_is_refused() {
    assert_eq!(
        SeatFile::parse(&file("")).unwrap_err().reason,
        "a seat names a profile or its own words, never neither"
    );
}
