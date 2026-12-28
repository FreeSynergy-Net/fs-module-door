//! Test support of the door wiring: in-memory seat records, a fixed image measurement and a door in miniature (`TestDoor`: the real minter and the real client).
//!
//! NEVER a dependency of the door socket's tree: it would let a wiring mistake ship an allow-list from code. The wiring crate names
//! it only under `[dev-dependencies]`, and an architecture row of that crate checks it.

#[cfg(unix)]
mod door;
mod golden;
mod images;
#[cfg(all(unix, fs_core_os_fake))]
mod plan_pair;
mod records;
mod registry;
mod rights;
mod stop;

#[cfg(unix)]
pub use door::TestDoor;
pub use golden::{golden_list_frame, verify_golden_list_frame};
pub use images::FixedImage;
#[cfg(all(unix, fs_core_os_fake))]
pub use plan_pair::{SignedPair, signed_pair};
pub use records::InMemoryRecords;
pub use registry::TestRegistry;
pub use rights::InMemoryRights;
pub use stop::{FixedStop, open_stop_guard};
