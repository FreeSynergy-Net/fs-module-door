//! Fixtures made with the real `GnuPG` (see tests/data/make-fixtures.sh): made-up keys, never a real one.
//!
//! Pattern: Object mother (test support) for the rows of this crate.

use std::io::Cursor;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{Limits, Role, TrustedKeys};
use fs_core_time::Utc;

pub const CONTENT: &[u8] = include_bytes!("../../tests/data/content.bin");

pub fn hex_of(text: &str) -> Vec<u8> {
    let text = text.trim();
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

pub fn sig(name: &str) -> Vec<u8> {
    hex_of(match name {
        "a" => include_str!("../../tests/data/sig-a.sig.hex"),
        "sub" => include_str!("../../tests/data/sig-sub.sig.hex"),
        "b" => include_str!("../../tests/data/sig-b.sig.hex"),
        "c" => include_str!("../../tests/data/sig-c.sig.hex"),
        "a-sha1" => include_str!("../../tests/data/sig-a-sha1.sig.hex"),
        "a-text" => include_str!("../../tests/data/sig-a-text.sig.hex"),
        "a-expired" => include_str!("../../tests/data/sig-a-expired.sig.hex"),
        "d" => include_str!("../../tests/data/sig-d.sig.hex"),
        "e" => include_str!("../../tests/data/sig-e.sig.hex"),
        other => panic!("no fixture {other}"),
    })
}

pub fn key_hex(name: &str) -> &'static str {
    match name {
        "a" => include_str!("../../tests/data/key-a.pub.hex").trim(),
        "b" => include_str!("../../tests/data/key-b.pub.hex").trim(),
        "c" => include_str!("../../tests/data/key-c.pub.hex").trim(),
        "d" => include_str!("../../tests/data/key-d.pub.hex").trim(),
        "e" => include_str!("../../tests/data/key-e.pub.hex").trim(),
        other => panic!("no fixture {other}"),
    }
}

pub fn print(name: &str) -> &'static str {
    include_str!("../../tests/data/fingerprints.txt")
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name} ")))
        .unwrap()
}

/// One `key` line: the key `name` pinned under `pinned` (a fingerprint), for `role`, with the window.
pub fn key_line(name: &str, pinned: &str, role: &str, before: i64, after: Option<i64>) -> String {
    let after = after.map_or("-".to_owned(), |ms| ms.to_string());
    format!("key {role} {pinned} {before} {after} {}\n", key_hex(name))
}

pub fn keys(lines: &str) -> TrustedKeys {
    TrustedKeys::parse(&format!("fs-signing-keys/1\n{lines}")).unwrap()
}

/// The ordinary file: key a, pinned by its primary fingerprint, for packages, no window limit.
pub fn key_a() -> TrustedKeys {
    keys(&key_line("a", print("a"), "package", 0, None))
}

pub fn now() -> Utc {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    Utc::from_millis(i64::try_from(ms).unwrap())
}

pub fn limits() -> Limits {
    Limits {
        content: 1024 * 1024,
        read_time: Duration::from_secs(10),
        grace_after_end: Duration::ZERO,
    }
}

pub fn file(bytes: &[u8]) -> Cursor<Vec<u8>> {
    Cursor::new(bytes.to_vec())
}

pub const PACKAGE: Role = Role::Package;
