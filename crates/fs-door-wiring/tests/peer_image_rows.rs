//! Pattern: Test rows (the real measurement of a peer's program, on the node of this build).
#![cfg(target_os = "linux")]

use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use fs_core_os::PathFloor;
use fs_door_wiring::{NodePeerImages, PeerImages};
use fs_os_unix_peer::this_node;

fn own_facts() -> fs_core_os::PeerFacts {
    let (one, _other) = UnixStream::pair().unwrap();
    this_node()
        .peer()
        .peer_of(std::os::fd::AsFd::as_fd(&one))
        .unwrap()
}

#[test]
fn the_program_of_a_process_is_measured_through_its_handle() {
    let images = NodePeerImages::new(this_node(), PathFloor::Person);
    let image = images
        .image_of(&own_facts())
        .expect("the test binary is a file of this person");
    let exe = std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
    assert_eq!(PathBuf::from(&image.path), exe);
}

#[test]
fn a_program_outside_the_system_floor_gets_no_image() {
    let floor = PathFloor::System {
        anchors: vec![PathBuf::from(fs_core_os::SYSTEM_DATA)],
    };
    let images = NodePeerImages::new(this_node(), floor);
    assert!(
        images.image_of(&own_facts()).is_none(),
        "a test binary in a build folder is not an installed program"
    );
}

#[test]
fn a_peer_that_is_not_a_process_gets_no_image() {
    let mut facts = own_facts();
    facts.pid = u32::MAX - 1;
    let images = NodePeerImages::new(this_node(), PathFloor::Person);
    assert!(images.image_of(&facts).is_none());
}
