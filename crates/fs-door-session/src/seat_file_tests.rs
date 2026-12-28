//! Pattern: Test rows (the seat file: strict reading and the judged read of a real file).

#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use fs_core_contract::names::ParticipantName;
#[cfg(unix)]
use fs_core_os::PathFloor;

use crate::{AiSeats, SeatFile};

const V: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";

/// A file with the given `[[seat]]` tables.
fn file_of(seats: &str) -> String {
    format!("format = \"fs-seats/1\"\n{seats}")
}

fn seat(name: &str, uid: &str, image: &str, voucher: &str, words: &str) -> String {
    format!(
        "\n[[seat]]\nname = \"{name}\"\nuid = {uid}\nimage = \"{image}\"\nvoucher = \"{voucher}\"\nwords = [{words}]\n"
    )
}

fn good() -> String {
    file_of(&format!(
        "{}{}",
        seat(
            "claude-strategy",
            "1000",
            "/usr/bin/fs-starter",
            V,
            "\"workflow.list\", \"workflow.run\""
        ),
        seat(
            "claude-reader",
            "1000",
            "/usr/bin/fs-starter",
            V,
            "\"workflow.list\""
        )
    ))
}

fn name(text: &str) -> ParticipantName {
    ParticipantName::from_spelling(text).unwrap()
}

#[test]
fn a_good_file_gives_the_seats_by_user_and_by_voucher() {
    let file = SeatFile::parse(&good()).unwrap();
    assert_eq!(file.len(), 2);
    let strategy = file.seat(1000, &name("claude-strategy")).unwrap().unwrap();
    assert_eq!(strategy.image_path, "/usr/bin/fs-starter");
    assert_eq!(strategy.words, ["workflow.list", "workflow.run"]);
    assert!(
        file.seat(1001, &name("claude-strategy")).unwrap().is_none(),
        "another user"
    );
    assert!(file.seat(1000, &name("unknown")).unwrap().is_none());
    assert_eq!(file.vouched_by(&strategy.voucher).unwrap().len(), 2);
    assert!(SeatFile::parse(&file_of("")).unwrap().is_empty());
}

#[test]
fn the_reading_is_strict_and_a_bad_row_refuses_the_whole_file() {
    let reason = |text: &str| SeatFile::parse(text).unwrap_err();
    let one = |image: &str, voucher: &str, words: &str, name: &str, uid: &str| {
        file_of(&seat(name, uid, image, voucher, words))
    };
    let w = "\"w.list\"";
    // the format key must be the first key, with the expected value
    assert_eq!(reason("name = \"x\"\n").line, 0);
    assert_eq!(reason("format = \"fs-seats/2\"\n").line, 0);
    assert_eq!(reason("[[seat]]\nformat = \"fs-seats/1\"\n").line, 0);
    // an unknown field, a missing field, a wrong type: the whole file
    assert_eq!(reason(&file_of("\nextra = 1\n")).line, 0);
    assert_eq!(reason(&file_of("\n[[seat]]\nname = \"claude\"\n")).line, 0);
    assert_eq!(
        reason(&one("/usr/bin/x", V, w, "claude", "\"root\"")).line,
        0
    );
    assert_eq!(reason(&one("/usr/bin/x", V, w, "claude", "-1")).line, 0);
    // a bad value in a row names the row
    assert_eq!(reason(&one("/usr/bin/x", V, w, "Bad Name", "1")).line, 1);
    assert_eq!(
        reason(&one("usr/bin/x", V, w, "claude", "1")).reason,
        "the program path is not an absolute canonical path"
    );
    assert_eq!(
        reason(&one("/usr/../bin/x", V, w, "claude", "1")).reason,
        "the program path is not an absolute canonical path"
    );
    assert_eq!(
        reason(&one("/usr/bin/x", "not a reference", w, "claude", "1")).line,
        1
    );
    assert_eq!(
        reason(&one("/usr/bin/x", V, "\"w.list\", \"\"", "claude", "1")).reason,
        "a granted word is empty or has a character outside a-z 0-9 . - _"
    );
    assert_eq!(
        reason(&one("/usr/bin/x", V, "\"W.LIST\"", "claude", "1")).line,
        1
    );
    let twice = file_of(&format!(
        "{}{}",
        seat("claude", "1", "/usr/bin/x", V, w),
        seat("claude", "1", "/usr/bin/y", V, w)
    ));
    assert_eq!(reason(&twice).line, 2);
    // the same name for another user is a different seat
    assert!(
        SeatFile::parse(&file_of(&format!(
            "{}{}",
            seat("claude", "1", "/usr/bin/x", V, w),
            seat("claude", "2", "/usr/bin/x", V, w)
        )))
        .is_ok()
    );
}

#[cfg(unix)]
#[test]
fn the_file_is_judged_by_handle_and_a_loose_or_linked_file_is_refused() {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.path().join("ai-seats");
    fs::write(&path, good()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let read = SeatFile::load(&path, &PathFloor::Person).unwrap();
    assert_eq!(read.len(), 2);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    assert!(
        SeatFile::load(&path, &PathFloor::Person).is_err(),
        "writable by others"
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert!(SeatFile::load(&link, &PathFloor::Person).is_err(), "a link");
    assert!(
        SeatFile::load(&dir.path().join("none"), &PathFloor::Person).is_err(),
        "missing"
    );
    // too long
    fs::write(
        &path,
        format!(
            "format = \"fs-seats/1\"\n#{}",
            "#".repeat(usize::try_from(crate::MAX_SEAT_FILE).unwrap())
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        SeatFile::load(&path, &PathFloor::Person)
            .unwrap_err()
            .reason,
        "the file is too long"
    );
}
