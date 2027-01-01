//! Rows of the seat record file: strict, whole-file refusal, no default seat.
//!
//! Pattern: Test rows.

use fs_core_os::UserId;
use std::fmt::Write as _;

use super::{MAX_RECORDS, RecordFile};
use crate::SeatClasses as _;
use crate::{ImageId, SeatRecords as _};
use fs_connection_local_contract::Acting;

const PERSON: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";
const AI: &str = "urn:uuid:00000000-0000-4000-8000-000000000002";

fn image(path: &str) -> ImageId {
    ImageId {
        path: path.to_owned(),
        device: 7,
        inode: 9,
    }
}

fn file_of(rows: &str) -> String {
    format!("format = \"fs-seat-records/1\"\n{rows}")
}

fn rec(fields: &str) -> String {
    format!("\n[[record]]\n{fields}")
}

fn good() -> String {
    file_of(&format!(
        "{}{}{}",
        rec(&format!(
            "acting = \"person\"\nuid = 1000\nimage = \"/usr/bin/fs-starter\"\ncaller = \"{PERSON}\"\nperson_input = true\n"
        )),
        rec(&format!(
            "acting = \"ai\"\nuid = 1000\nimage = \"/usr/bin/fs-agent\"\ncaller = \"{AI}\"\nseat = \"claude-reader\"\nprincipal = \"{PERSON}\"\naudiences = [\"fs-workflow\"]\n"
        )),
        rec(&format!(
            "acting = \"machine\"\nuid = 0\nimage = \"/usr/libexec/fs-host\"\ncaller = \"urn:uuid:00000000-0000-4000-8000-000000000003\"\nseat = \"fs-workflow\"\nprincipal = \"{PERSON}\"\n"
        ))
    ))
}

fn refused_line(text: &str) -> usize {
    RecordFile::parse(text).expect_err("must be refused").line
}

#[test]
fn a_good_file_gives_the_record_of_the_program_of_the_user_and_nothing_else() {
    let file = RecordFile::parse(&good()).unwrap();
    assert_eq!(file.len(), 3);
    let starter = file
        .record_of(&UserId::from_unix_uid(1000), &image("/usr/bin/fs-starter"))
        .unwrap()
        .unwrap();
    assert_eq!(starter.acting, Acting::Person);
    assert!(starter.principal.is_none());
    assert!(
        file.takes_person_input(&image("/usr/bin/fs-starter"))
            .unwrap()
    );
    let agent = file
        .record_of(&UserId::from_unix_uid(1000), &image("/usr/bin/fs-agent"))
        .unwrap()
        .unwrap();
    assert_eq!(agent.acting, Acting::Ai);
    assert_eq!(agent.audiences.len(), 1);
    assert!(
        !file
            .takes_person_input(&image("/usr/bin/fs-agent"))
            .unwrap()
    );
    // another user, or another program: no record, never a default
    assert!(
        file.record_of(&UserId::from_unix_uid(1001), &image("/usr/bin/fs-starter"))
            .unwrap()
            .is_none()
    );
    assert!(
        file.record_of(&UserId::from_unix_uid(1000), &image("/usr/bin/other"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_rules_of_a_principal_hold_in_the_file() {
    let r = |fields: String| refused_line(&file_of(&rec(&fields)));
    assert_eq!(
        r(format!(
            "acting = \"person\"\nuid = 1000\nimage = \"/usr/bin/a\"\ncaller = \"{PERSON}\"\nprincipal = \"{PERSON}\"\nperson_input = true\n"
        )),
        1,
        "a person has no principal"
    );
    assert_eq!(
        r(format!(
            "acting = \"ai\"\nuid = 1000\nimage = \"/usr/bin/a\"\ncaller = \"{AI}\"\nseat = \"s\"\n"
        )),
        1,
        "an ai without a principal"
    );
    assert_eq!(
        r(format!(
            "acting = \"machine\"\nuid = 0\nimage = \"/usr/bin/a\"\ncaller = \"{AI}\"\nseat = \"s\"\nprincipal = \"{PERSON}\"\nperson_input = true\n"
        )),
        1,
        "only a person seat may take a person's input"
    );
}

#[test]
fn the_reading_is_strict_and_refuses_the_whole_file() {
    let ai = |image: &str, acting: &str| {
        file_of(&rec(&format!(
            "acting = \"{acting}\"\nuid = 1000\nimage = \"{image}\"\ncaller = \"{AI}\"\nseat = \"s\"\nprincipal = \"{PERSON}\"\n"
        )))
    };
    assert_eq!(
        refused_line(&ai("/usr/bin/a", "run")),
        1,
        "a run is never a record"
    );
    assert_eq!(refused_line(&ai("/usr/bin/a", "robot")), 1);
    assert_eq!(refused_line(&ai("/usr/../bin/a", "ai")), 1);
    assert_eq!(refused_line(&ai("bin/a", "ai")), 1);
    // a double row, an unknown field, a missing field, a wrong type, a missing or late format key: the whole file or the row
    let twice = format!(
        "{}{}",
        good(),
        rec(
            "acting = \"person\"\nuid = 1000\nimage = \"/usr/bin/fs-starter\"\ncaller = \"urn:uuid:00000000-0000-4000-8000-000000000009\"\nperson_input = true\n"
        )
    );
    assert_eq!(refused_line(&twice), 4);
    assert_eq!(refused_line(&file_of(&rec("acting = \"ai\"\n"))), 0);
    assert_eq!(refused_line(&file_of("\nextra = 1\n")), 0);
    assert_eq!(
        refused_line(&file_of(&rec(
            "acting = \"ai\"\nuid = \"1000\"\nimage = \"/a\"\ncaller = \"x\"\n"
        ))),
        0
    );
    assert_eq!(
        refused_line("[[record]]\nformat = \"fs-seat-records/1\"\n"),
        0
    );
    assert_eq!(refused_line("format = \"fs-seat-records/2\"\n"), 0);
}

#[test]
fn a_file_with_more_records_than_the_bound_is_refused() {
    let mut text = file_of("");
    for n in 0..=MAX_RECORDS {
        let _ = write!(
            text,
            "{}",
            rec(&format!(
                "acting = \"ai\"\nuid = 1000\nimage = \"/usr/bin/p{n}\"\ncaller = \"{AI}\"\nseat = \"s{n}\"\nprincipal = \"{PERSON}\"\n"
            ))
        );
    }
    assert_eq!(refused_line(&text), MAX_RECORDS + 1);
}

#[test]
fn a_file_outside_the_system_data_is_refused_whole() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let error = RecordFile::load_system(&dir).expect_err("not a trusted path");
    assert_eq!(error.line, 0);
}

fn raw_with(image: &str, caller: &str) -> super::Raw {
    super::Raw {
        format: "fs-seat-records/1".to_owned(),
        record: vec![super::RawRecord {
            acting: "person".to_owned(),
            uid: 1,
            image: image.to_owned(),
            caller: caller.to_owned(),
            seat: None,
            home: None,
            principal: None,
            audiences: Vec::new(),
            person_input: false,
        }],
    }
}

#[test]
fn a_separator_inside_a_field_cannot_make_two_contents_one_digest() {
    // With fields joined by `|` these two files wrote the same bytes; length-prefixed they differ.
    assert_ne!(
        super::digest_of(&raw_with("x|y", "z")),
        super::digest_of(&raw_with("x", "y|z"))
    );
}

#[test]
fn the_digest_of_the_same_content_is_the_same_whatever_reads_it() {
    let text = good();
    let loaded = RecordFile::parse(&text).unwrap();
    let again = RecordFile::parse(&text).unwrap();
    assert_eq!(loaded.digest(), again.digest());
}

#[test]
fn a_host_asks_in_which_way_a_seat_acts_by_its_actor_and_an_unknown_actor_has_no_answer() {
    let file = RecordFile::parse(&good()).unwrap();
    let ai = fs_core_value::Reference::parse(AI).unwrap();
    assert_eq!(file.acting_of(&ai), Ok(Some(Acting::Ai)));
    let person = fs_core_value::Reference::parse(PERSON).unwrap();
    assert_eq!(file.acting_of(&person), Ok(Some(Acting::Person)));
    let machine =
        fs_core_value::Reference::parse("urn:uuid:00000000-0000-4000-8000-000000000003").unwrap();
    assert_eq!(file.acting_of(&machine), Ok(Some(Acting::Machine)));
    let stranger =
        fs_core_value::Reference::parse("urn:uuid:00000000-0000-4000-8000-0000000000ff").unwrap();
    assert_eq!(file.acting_of(&stranger), Ok(None));
}
