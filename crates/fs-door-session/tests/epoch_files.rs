//! Pattern: Test rows over the REAL key-file part of this machine (a private folder inside the build folder, never /tmp): the epoch
//! store is append-only, compare-and-swap by construction and never deletes.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::FolderOwner;
use fs_door_session::{EpochStore, Epochs, KeyFileEpochs};

fn folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

fn seat(text: &str) -> ParticipantName {
    ParticipantName::from_spelling(text).unwrap()
}

#[test]
fn a_new_seat_reads_zero_and_every_raise_is_one_higher_and_stored() {
    let dir = folder();
    let node = fs_os_unix_peer::this_node();
    let private = node
        .private_folder()
        .open_private(dir.path(), &FolderOwner::ThisUser)
        .expect("private folder");
    let store = KeyFileEpochs::new(node, &private);
    let epochs = Epochs::new(&store);
    let claude = seat("claude-strategy");
    assert_eq!(store.read(&claude), Ok(0));
    for expected in 1..=9_u64 {
        assert_eq!(epochs.raise(&claude), Ok(expected));
        assert_eq!(
            store.read(&claude),
            Ok(expected),
            "the end of the run is found at {expected}"
        );
    }
    // a second store over the same folder (a restart of the door) reads the same number
    let again = KeyFileEpochs::new(node, &private);
    assert_eq!(again.read(&claude), Ok(9));
    assert_eq!(
        again.read(&seat("other-seat")),
        Ok(0),
        "seats do not share a run"
    );
}

#[test]
fn only_the_next_number_is_accepted_and_a_taken_number_is_refused() {
    let dir = folder();
    let node = fs_os_unix_peer::this_node();
    let private = node
        .private_folder()
        .open_private(dir.path(), &FolderOwner::ThisUser)
        .expect("private folder");
    let store = KeyFileEpochs::new(node, &private);
    let claude = seat("claude-strategy");
    assert!(store.write(&claude, 0).is_err(), "zero is never written");
    assert!(
        store.write(&claude, 2).is_err(),
        "a skipped number would break the run"
    );
    assert!(store.write(&claude, 1).is_ok());
    assert!(
        store.write(&claude, 1).is_err(),
        "a number that is taken cannot be written again"
    );
    assert!(store.write(&claude, 3).is_err());
    assert!(store.write(&claude, 2).is_ok());
    assert_eq!(store.read(&claude), Ok(2));
}

#[test]
fn nothing_deletes_a_file_and_a_seat_that_registers_again_never_reads_a_lower_epoch() {
    let dir = folder();
    let node = fs_os_unix_peer::this_node();
    let private = node
        .private_folder()
        .open_private(dir.path(), &FolderOwner::ThisUser)
        .expect("private folder");
    let store = KeyFileEpochs::new(node, &private);
    let epochs = Epochs::new(&store);
    let claude = seat("claude-strategy");
    for _ in 0..5 {
        epochs.raise(&claude).unwrap();
    }
    // the seat is deleted and registered again: the store has no delete, the files are all still there
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "epoch.claude-strategy.1",
            "epoch.claude-strategy.2",
            "epoch.claude-strategy.3",
            "epoch.claude-strategy.4",
            "epoch.claude-strategy.5"
        ]
    );
    assert_eq!(store.read(&claude), Ok(5));
    assert_eq!(
        epochs.raise(&claude),
        Ok(6),
        "the next raise continues, an old epoch-0 session stays stale"
    );
}

#[test]
fn a_file_that_cannot_be_looked_at_is_a_failure_and_never_a_lower_epoch() {
    let dir = folder();
    let node = fs_os_unix_peer::this_node();
    let private = node
        .private_folder()
        .open_private(dir.path(), &FolderOwner::ThisUser)
        .expect("private folder");
    let store = KeyFileEpochs::new(node, &private);
    let claude = seat("claude-strategy");
    store.write(&claude, 1).unwrap();
    store.write(&claude, 2).unwrap();
    // epoch 2 becomes loose (mode 0644): the part refuses it, which is NOT "gone": the store fails instead of reading 1
    fs::set_permissions(
        dir.path().join("epoch.claude-strategy.2"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    assert!(store.read(&claude).is_err());
    assert!(store.write(&claude, 3).is_err());
}

#[test]
fn a_file_that_disappears_is_a_failure_and_never_a_lower_epoch() {
    let dir = folder();
    let node = fs_os_unix_peer::this_node();
    let private = node
        .private_folder()
        .open_private(dir.path(), &FolderOwner::ThisUser)
        .expect("private folder");
    let store = KeyFileEpochs::new(node, &private);
    let claude = seat("claude-strategy");
    for n in 1..=5 {
        store.write(&claude, n).unwrap();
    }
    assert_eq!(store.read(&claude), Ok(5));
    // the newest file is deleted behind the door's back: reading 4 would let a session of epoch 4 pass again
    fs::remove_file(dir.path().join("epoch.claude-strategy.5")).unwrap();
    assert!(store.read(&claude).is_err());
    assert!(
        store.write(&claude, 5).is_err(),
        "it cannot be written again either"
    );
    fs::write(dir.path().join("epoch.claude-strategy.5"), b"1").unwrap();
    fs::set_permissions(
        dir.path().join("epoch.claude-strategy.5"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    assert_eq!(
        store.read(&claude),
        Ok(5),
        "put back, it reads the same number"
    );
    // a file in the middle that disappears breaks the run: the search can only end lower, which is refused
    fs::remove_file(dir.path().join("epoch.claude-strategy.2")).unwrap();
    assert!(store.read(&claude).is_err());
}
