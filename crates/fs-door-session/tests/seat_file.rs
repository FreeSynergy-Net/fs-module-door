//! Pattern: Test rows over the REAL trusted-path part of this machine (a folder inside the build folder, never /tmp): the seat file is
//! judged by handle, parsed strictly, and a file that is not what it should be gives the door NO seat.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use fs_door_session::SeatFile;

const GOOD: &str = "# seats\nseat claude-strategy 1000 /usr/bin/fs-starter urn:uuid:00000000-0000-4000-8000-000000000001 workflow/list,workflow/run\nseat claude-reader 1000 /usr/bin/fs-starter urn:uuid:00000000-0000-4000-8000-000000000001 workflow/list\n";

#[test]
fn the_file_of_the_installation_is_refused_unless_it_lies_below_the_system_data_place() {
    // a file of this user in the build folder is not below SYSTEM_DATA and not root-owned: the door knows no seat
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("ai-seats");
    fs::write(&path, GOOD).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let refused = SeatFile::load_system(&path).unwrap_err();
    assert_eq!(refused.line, 0, "refused as a whole, not by a row");
    // an existing root-owned file of a compiled tool folder is refused too: only SYSTEM_DATA is the anchor
    assert!(SeatFile::load_system(std::path::Path::new("/usr/bin/env")).is_err());
}
