//! Rows of the one TOML reader: the `format` key first, typed and strict, bounded, and read from a judged handle.
//!
//! Pattern: Test rows.

use serde::Deserialize;

use fs_core_format_toml::parse_toml;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Typed {
    #[allow(dead_code, reason = "checked by the reader")]
    format: String,
    count: u32,
}

#[test]
fn a_file_with_its_format_first_and_exact_fields_reads() {
    let typed: Typed = parse_toml("# a comment\nformat = \"x/1\"\ncount = 3\n", "x/1").unwrap();
    assert_eq!(typed.count, 3);
}

#[test]
fn the_format_must_be_the_first_key_and_the_expected_one() {
    let refused = |text: &str, format: &str| parse_toml::<Typed>(text, format).is_err();
    assert!(
        refused("count = 3\nformat = \"x/1\"\n", "x/1"),
        "format late"
    );
    assert!(
        refused("format = \"x/2\"\ncount = 3\n", "x/1"),
        "another format"
    );
    assert!(refused("count = 3\n", "x/1"), "no format");
    assert!(refused("", "x/1"), "empty");
}

#[test]
fn an_unknown_field_a_missing_field_a_wrong_type_and_a_duplicate_key_refuse_the_whole_file() {
    let refused = |text: &str| parse_toml::<Typed>(text, "x/1").is_err();
    assert!(refused("format = \"x/1\"\ncount = 3\nextra = 1\n"));
    assert!(refused("format = \"x/1\"\n"));
    assert!(refused("format = \"x/1\"\ncount = \"3\"\n"));
    assert!(refused("format = \"x/1\"\ncount = -1\n"));
    assert!(refused("format = \"x/1\"\ncount = 1\ncount = 2\n"));
}

#[cfg(unix)]
#[test]
fn the_file_is_judged_by_handle_bounded_and_a_loose_or_missing_file_is_refused() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt as _;

    use fs_core_os::PathFloor;

    use crate::read_trusted_toml;

    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.path().join("file");
    fs::write(&path, "format = \"x/1\"\ncount = 3\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let read: Typed = read_trusted_toml(&path, &PathFloor::Person, "x/1", 1024).unwrap();
    assert_eq!(read.count, 3);
    assert_eq!(
        read_trusted_toml::<Typed>(&path, &PathFloor::Person, "x/1", 10)
            .unwrap_err()
            .reason,
        "the file is too long"
    );
    assert!(
        read_trusted_toml::<Typed>(&dir.path().join("none"), &PathFloor::Person, "x/1", 1024)
            .is_err()
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    assert!(
        read_trusted_toml::<Typed>(&path, &PathFloor::Person, "x/1", 1024).is_err(),
        "writable by others"
    );
}
