//! Rows of the miniature door: a stamp of a person made by the real minter is accepted by the real client, a changed byte is refused.

#![cfg(unix)]

use fs_core_door_wiring_kit::TestDoor;

fn private() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(
        dir.path(),
        std::os::unix::fs::PermissionsExt::from_mode(0o700),
    )
    .unwrap();
    dir
}

#[test]
fn the_real_client_accepts_the_stamp_of_the_real_minter() {
    let dir = private();
    let door = TestDoor::new(dir.path(), "host-x").unwrap();
    let stamp = door.stamp_for("person:a").unwrap();
    let verified = door
        .client()
        .verify(&TestDoor::facts(), Some(&stamp))
        .unwrap();
    assert_eq!(verified.stamp().caller().canonical(), "person:a");
}

#[test]
fn a_changed_byte_is_refused_by_the_real_client() {
    let dir = private();
    let door = TestDoor::new(dir.path(), "host-x").unwrap();
    let mut stamp = door.stamp_for("person:a").unwrap();
    *stamp.bytes.last_mut().unwrap() ^= 1;
    assert!(
        door.client()
            .verify(&TestDoor::facts(), Some(&stamp))
            .is_err()
    );
}

#[test]
fn a_verified_stamp_may_write_only_after_the_door_epoch_was_heard() {
    let dir = private();
    let door = TestDoor::new(dir.path(), "host-x").unwrap();
    let stamp = door.stamp_for("person:a").unwrap();
    let before = door
        .client()
        .verify(&TestDoor::facts(), Some(&stamp))
        .unwrap();
    assert!(before.write().is_err());
    door.open_writes().unwrap();
    let after = door
        .client()
        .verify(&TestDoor::facts(), Some(&stamp))
        .unwrap();
    assert!(after.write().is_ok());
}

#[test]
fn a_stamp_made_before_an_epoch_raise_is_refused_afterwards() {
    let dir = private();
    let door = TestDoor::new(dir.path(), "host-x").unwrap();
    let old = door.stamp_for("person:a").unwrap();
    door.raise_epoch().unwrap();
    assert!(
        door.client()
            .verify(&TestDoor::facts(), Some(&old))
            .is_err()
    );
    let fresh = door.stamp_for("person:a").unwrap();
    assert!(
        door.client()
            .verify(&TestDoor::facts(), Some(&fresh))
            .is_ok()
    );
}

#[test]
fn the_golden_list_frame_verifies_and_its_command_has_the_list_in_order() {
    use fs_core_command::Param;
    let frame = fs_core_door_wiring_kit::golden_list_frame();
    let command = fs_core_door_wiring_kit::verify_golden_list_frame(&frame).unwrap();
    let Some((_, Param::List(tags))) = command.params().first() else {
        panic!("the list is the first parameter by name order");
    };
    assert_eq!(tags.items(), ["b", "a", "c d"]);
}
