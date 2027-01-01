//! The golden vector of a stamped call whose command carries a LIST: the frame (stamp, signature, command bytes) is fixed bytes, the
//! door client verifies the stamp, and the command reads back with its list in order. Another implementation of the connector layout or of
//! the command bytes must reproduce exactly these bytes.
//!
//! Pattern: Golden file test. The vector is made from the fixed key and fixed parts of `support`; when a byte of the stamp or command
//! format changes on purpose, the vector is made again on purpose (the test `print_the_vector` shows it) and the change is a wave.

mod support;

/// The golden frame of this family: the user inside the stamp is the family's own kind of value (a Unix number or a security identifier).
#[cfg(unix)]
const GOLDEN: &str = include_str!("data/golden-frame-list.unix.hex");
#[cfg(not(unix))]
const GOLDEN: &str = include_str!("data/golden-frame-list.windows.hex");

use fs_connection_local::Message;
use fs_core_command::{Command, Mode, Param, ParamList, ParamName, Target, decode, encode};
use fs_core_value::{CheckedName, CommandWord, ModuleName};
use support::{Counter, client, facts, key, parts, sign};

fn command() -> Command {
    Command::new(
        Mode::Act,
        Target::Word {
            module: ModuleName::parse("fs-module-note").unwrap(),
            word: CommandWord::parse("update").unwrap(),
        },
        vec![
            (
                ParamName::parse("tags").unwrap(),
                Param::List(
                    ParamList::new(vec!["b".to_owned(), "a".to_owned(), "c d".to_owned()]).unwrap(),
                ),
            ),
            (
                ParamName::parse("title").unwrap(),
                Param::Text("hello".to_owned()),
            ),
        ],
    )
    .unwrap()
}

fn frame() -> Vec<u8> {
    Message {
        stamp: Some(sign(&key(), parts())),
        body: encode(&command()).unwrap(),
    }
    .to_bytes()
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        write!(out, "{b:02x}").unwrap();
        out
    })
}

#[test]
#[ignore = "prints the vector for a deliberate change"]
fn print_the_vector() {
    println!("{}", hex(&frame()));
}

#[test]
fn the_frame_is_the_golden_bytes() {
    assert_eq!(hex(&frame()), GOLDEN.trim());
}

#[test]
fn the_golden_frame_verifies_and_its_command_reads_back_with_the_list_in_order() {
    let bytes: Vec<u8> = GOLDEN
        .trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    let message = Message::from_bytes(&bytes).unwrap();
    let counter = Counter::at(200);
    let verified = client(&counter)
        .verify(&facts(), message.stamp.as_ref())
        .unwrap();
    assert_eq!(verified.stamp().caller().canonical(), "person:a");
    let read = decode(&message.body).unwrap();
    assert_eq!(read, command());
    let Some((_, Param::List(tags))) = read.params().first() else {
        panic!("the list is the first parameter by name order");
    };
    assert_eq!(
        tags.items(),
        ["b", "a", "c d"],
        "the order of a list is kept"
    );
}
