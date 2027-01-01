//! Rows of the real pin check: anything that is not a pinned plan key in a loadable system file answers false.
//!
//! Pattern: Test rows. The answer "pinned" needs the root-owned system file and is proven on the installed layout; here the fail-closed
//! side is proven: a missing file and a file outside the system place never pin a key.

#![cfg(unix)]

use fs_core_time::Utc;
use fs_door_wiring::{PinCheck, TrustedFilePin, WallClock};

struct Fixed;
impl WallClock for Fixed {
    fn now(&self) -> Utc {
        Utc::from_millis(1_800_000_000_000)
    }
}

#[test]
fn a_missing_file_or_a_file_outside_the_system_place_pins_nothing() {
    for file in [
        "/nonexistent/trusted-keys",
        "/tmp/trusted-keys",
        "relative/trusted-keys",
    ] {
        let pin = TrustedFilePin::new(file, "0".repeat(40), Fixed);
        assert!(!pin.plan_key_is_pinned(), "{file}");
    }
}
