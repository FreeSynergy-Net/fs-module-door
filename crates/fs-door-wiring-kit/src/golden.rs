//! The golden frame of a stamped call whose command carries a LIST, and its check with the real client.
//!
//! Pattern: Golden file (the file of the door client's rows stays the ONE source; this reads it) over the real `DoorClient`. Test
//! support only (see the crate header): the key is the made-up key of the rows, never a door's.

use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use std::sync::Arc;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use fs_connection_local::{ConnectionFacts, Message};
use fs_connection_local_contract::ConnectionId;
use fs_core_command::{Command, decode};
use fs_core_os::PeerFacts;
use fs_core_time::{BootId, Ticks, TicksSource};
use fs_door_client::DoorClient;

#[cfg(unix)]
const FRAME_HEX: &str = include_str!("../../fs-door-client/tests/data/golden-frame-list.unix.hex");
#[cfg(not(unix))]
const FRAME_HEX: &str =
    include_str!("../../fs-door-client/tests/data/golden-frame-list.windows.hex");

/// The user of the golden stamp, of this family's own kind (a Unix number, or on Windows the security identifier `S-1-5-1000`).
fn golden_user() -> UserId {
    #[cfg(unix)]
    {
        UserId::from_unix_uid(1000)
    }
    #[cfg(not(unix))]
    {
        let mut sid = vec![1_u8, 1, 0, 0, 0, 0, 0, 5];
        sid.extend_from_slice(&1000_u32.to_le_bytes());
        UserId::from_sid(&sid).unwrap()
    }
}

/// The clock of the golden frame: boot `boot-1`, 200 seconds.
struct GoldenClock;

impl TicksSource for GoldenClock {
    fn read(&self) -> Option<(BootId, Ticks)> {
        Some((
            BootId::parse("boot-1").ok()?,
            Ticks::since_boot(Duration::from_secs(200)),
        ))
    }
}

/// The bytes of the golden frame (the hex of the file, decoded).
///
/// # Panics
/// Never for the file of this repository: it is hex.
#[must_use]
pub fn golden_list_frame() -> Vec<u8> {
    FRAME_HEX
        .trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).expect("ascii"), 16).expect("hex"))
        .collect()
}

/// Verifies the stamp of `frame` with the real client (the fixed test key, the clock and the connection of the golden frame) and reads
/// the command back.
///
/// # Errors
/// A text naming what failed: the layout of the frame, the stamp, or the command bytes.
pub fn verify_golden_list_frame(frame: &[u8]) -> Result<Command, String> {
    let message = Message::from_bytes(frame).ok_or("the frame is not a call layout")?;
    let key = SigningKey::from_bytes(&[7; 32]).verifying_key();
    let client = DoorClient::new(key, "host-x", Arc::new(GoldenClock));
    let facts = ConnectionFacts {
        connection: ConnectionId::from_bytes([9; 16]),
        peer: PeerFacts {
            user: golden_user(),
            pid: 42,
            started: ProcessStart::from_raw(5),
        },
    };
    client
        .verify(&facts, message.stamp.as_ref())
        .map_err(|why| format!("stamp: {:?}", why.audit_reason()))?;
    decode(&message.body).map_err(|why| format!("command: {why:?}"))
}
