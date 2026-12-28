//! A fixed image measurement.
//!
//! Pattern: Fake (a test double of the `PeerImages` port). Deviation: none.

use fs_core_contract::PeerFacts;
use fs_door_wiring::{ImageId, PeerImages};

/// An image measurement that answers one fixed image (or none).
#[derive(Clone, Debug)]
pub struct FixedImage(pub Option<ImageId>);

impl PeerImages for FixedImage {
    fn image_of(&self, _peer: &PeerFacts) -> Option<ImageId> {
        self.0.clone()
    }
}
