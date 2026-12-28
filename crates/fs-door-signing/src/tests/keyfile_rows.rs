//! Rows of the key file: the strict format, and the trust of the file itself (owner, mode, trusted path).
//!
//! Pattern: Test rows (the key file and its trust).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use fs_core_os::PathFloor;

use super::support::{key_line, print};
use crate::{Reason, TrustedKeys};

fn reason<T>(result: Result<T, crate::Refused>) -> Reason {
    result.err().expect("must be refused").audit_reason()
}

fn good_text() -> String {
    format!(
        "fs-signing-keys/1\nlatest-seen 5\n{}revoked {}\n",
        key_line("a", print("a"), "package", 0, None),
        print("b")
    )
}

#[test]
fn the_format_is_strict() {
    assert!(TrustedKeys::parse(&good_text()).is_ok());
    let line = key_line("a", print("a"), "package", 0, None);
    let bad = [
        String::new(),
        "other/1\n".to_owned(),
        format!("fs-signing-keys/1\n{line}{line}"),
        format!("fs-signing-keys/1\n{}", line.replace("package", "root")),
        format!("fs-signing-keys/1\n{}", line.replace(print("a"), "XYZ")),
        // 39 and 41 hex digits are no fingerprint (40 or 64 are)
        format!(
            "fs-signing-keys/1\n{}",
            line.replace(print("a"), &print("a")[1..])
        ),
        format!(
            "fs-signing-keys/1\n{}",
            line.replace(print("a"), &format!("{}0", print("a")))
        ),
        format!(
            "fs-signing-keys/1\n{}",
            line.trim_end()
                .trim_end_matches(char::is_alphanumeric)
                .to_owned()
                + "zz\n"
        ),
        "fs-signing-keys/1\nlatest-seen 1\nlatest-seen 2\n".to_owned(),
        "fs-signing-keys/1\nsurprise\n".to_owned(),
        format!("fs-signing-keys/1\n{}", "revoked abcd\n".repeat(300)),
    ];
    for text in bad {
        assert_eq!(
            reason(TrustedKeys::parse(&text)),
            Reason::KeyFile,
            "{text:.60}"
        );
    }
}

fn dir() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap()
}

#[test]
fn a_file_of_the_expected_owner_and_mode_loads() {
    let dir = dir();
    let path = dir.path().join("signing-keys");
    fs::write(&path, good_text()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(TrustedKeys::load(&path, &PathFloor::Person).is_ok());
}

#[test]
fn another_owner_a_writable_file_a_missing_file_and_a_link_give_no_keys() {
    let dir = dir();
    let path = dir.path().join("signing-keys");
    fs::write(&path, good_text()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    // the production owner is root: a file of this user is not root-owned (and its folder is no system anchor)
    assert_eq!(reason(TrustedKeys::load_system(&path)), Reason::NoKeys);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o664)).unwrap();
    assert_eq!(
        reason(TrustedKeys::load(&path, &PathFloor::Person)),
        Reason::NoKeys
    );
    assert_eq!(
        reason(TrustedKeys::load(
            &dir.path().join("none"),
            &PathFloor::Person
        )),
        Reason::NoKeys
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    assert_eq!(
        reason(TrustedKeys::load(&link, &PathFloor::Person)),
        Reason::NoKeys
    );
}

#[test]
fn a_file_over_the_bound_is_refused() {
    let dir = dir();
    let path = dir.path().join("signing-keys");
    fs::write(&path, "x".repeat(300 * 1024)).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        reason(TrustedKeys::load(&path, &PathFloor::Person)),
        Reason::KeyFile
    );
}

#[test]
fn load_system_takes_only_the_one_system_data_place_as_anchor() {
    // a folder beside or above the compiled place, an admin folder and a name that only starts like it are refused (no keys)
    for path in [
        "/etc/freesynergy/signing-keys",
        "/usr/share/freesynergyevil/signing-keys",
        "/usr/share/signing-keys",
        "/usr/share/freesynergy/../signing-keys",
    ] {
        assert_eq!(
            reason(TrustedKeys::load_system(Path::new(path))),
            Reason::NoKeys,
            "{path}"
        );
    }
}

#[test]
fn an_existing_root_owned_file_in_a_compiled_tool_folder_but_outside_system_data_gives_no_keys() {
    // /usr/bin/env exists and is root-owned on a way only root owns, inside a compiled system folder: with its own folder as the
    // anchor it would be judged fine and read (and fail as a key file); with SYSTEM_DATA as the only anchor it is refused before any
    // reading (skipped where the file is missing)
    let path = Path::new("/usr/bin/env");
    if path.is_file() {
        assert_eq!(reason(TrustedKeys::load_system(path)), Reason::NoKeys);
    }
}
