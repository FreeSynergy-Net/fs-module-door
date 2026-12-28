//! The real measurement of the program a peer runs.
//!
//! Pattern: Adapter (the `PeerImages` port over the parts of the OS node). The question is asked of a handle of the PROCESS (a pidfd
//! proved by the start time of the facts), never of a path or a pid alone; the file the process runs is then judged again by the
//! trusted-path part under the floor of installed programs, and the judged file must be the very file the process runs (device and
//! inode equal). Anything else, an ended process, an image that is not a trusted installed file, a swap during the measurement, a part
//! the family does not answer, gives `None`: no image, so no seat.

use std::path::PathBuf;

use fs_core_contract::PeerFacts;
use fs_core_os::{OsNode, PathFloor, PathTarget};

use crate::image::{ImageId, PeerImages};

/// The images of the peers of the door, measured through the parts of one node.
pub struct NodePeerImages<'a> {
    node: &'a dyn OsNode,
    floor: PathFloor,
}

impl<'a> NodePeerImages<'a> {
    /// The measurement over `node`. `floor` is the rule an installed program must meet (data from the settings of the door:
    /// the system floor below the folders programs are installed in); a program outside it gets no seat.
    #[must_use]
    pub const fn new(node: &'a dyn OsNode, floor: PathFloor) -> Self {
        Self { node, floor }
    }
}

impl PeerImages for NodePeerImages<'_> {
    fn image_of(&self, peer: &PeerFacts) -> Option<ImageId> {
        let process = self.node.peer().peer_process(peer).ok()?;
        let image = self
            .node
            .process_image()
            .image_of(std::os::fd::AsFd::as_fd(&process))
            .ok()?;
        // The same process again: the handle must still name the process the facts name when the file has been judged.
        let judged = self
            .node
            .trusted_path()
            .judge(&image.path, &self.floor, PathTarget::File)
            .ok()?;
        if judged.device() != image.device || judged.inode() != image.inode {
            return None;
        }
        self.node.peer().peer_process(peer).ok()?;
        Some(ImageId {
            path: PathBuf::from(&image.path).to_str()?.to_owned(),
            device: image.device,
            inode: image.inode,
        })
    }
}
