//! Rows of the word `plan-key.create`: only a person alone with real input, only after confirming, only once; the answer is the public part.
//!
//! Pattern: Test rows with the REAL door stamp and the REAL key crate; the confirmation and the audit are fakes.

#![cfg(all(unix, fs_core_os_fake))]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use fs_core_value::Reference;
use fs_door_plan_key::PlanKeyFile;
use fs_door_service::SignAsk;
use fs_door_wiring::{ConfirmCreation, CreateAudit, CreateReason, PlanKeyCreate};
use fs_door_wiring_kit::TestDoor;

struct Says(bool);
impl ConfirmCreation for Says {
    fn confirms(&self, _: &Reference) -> bool {
        self.0
    }
}

#[derive(Default)]
struct Audit {
    created: Mutex<Vec<String>>,
    refused: Mutex<Vec<CreateReason>>,
}
impl CreateAudit for Audit {
    fn created(&self, _: &Reference, fingerprint: &str) {
        self.created.lock().unwrap().push(fingerprint.to_owned());
    }
    fn refused(&self, _: &Reference, reason: CreateReason) {
        self.refused.lock().unwrap().push(reason);
    }
}

fn private(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

/// An ask from a stamp the real door made and the real client checked; `input` says whether a person's real input is behind it.
fn ask(name: &str, input: bool) -> SignAsk {
    let door = TestDoor::new(&private(&format!("{name}-door")), "host-x").unwrap();
    door.open_writes().unwrap();
    let stamp = door.stamp_for("person:a").unwrap();
    let call = door
        .client()
        .verify(&TestDoor::facts(), Some(&stamp))
        .unwrap();
    SignAsk::from_verified(&call, input)
}

#[test]
fn a_person_who_confirms_makes_the_key_once_and_gets_the_public_part_and_the_fingerprint_is_audited()
 {
    let folder = private("key-word-ok");
    let audit = Audit::default();
    let word = PlanKeyCreate::new(&Says(true), &audit, &folder);
    let public = word.run(&ask("key-word-ok", true)).unwrap();
    assert_eq!(*audit.created.lock().unwrap(), [public.fingerprint.clone()]);
    assert!(folder.join("plan.key").exists());
    assert_eq!(
        PlanKeyFile::load(&folder, &[1; 32])
            .unwrap()
            .public()
            .unwrap(),
        public
    );
    // a second run never replaces the key
    assert!(word.run(&ask("key-word-ok-2", true)).is_err());
    assert_eq!(*audit.refused.lock().unwrap(), [CreateReason::Exists]);
    assert_eq!(
        PlanKeyFile::load(&folder, &[1; 32])
            .unwrap()
            .public()
            .unwrap(),
        public
    );
}

#[test]
fn an_ask_without_a_persons_input_or_without_confirmation_makes_no_key() {
    let folder = private("key-word-no");
    let audit = Audit::default();
    assert!(
        PlanKeyCreate::new(&Says(true), &audit, &folder)
            .run(&ask("key-word-no-a", false))
            .is_err()
    );
    assert!(
        PlanKeyCreate::new(&Says(false), &audit, &folder)
            .run(&ask("key-word-no-b", true))
            .is_err()
    );
    assert_eq!(
        *audit.refused.lock().unwrap(),
        [CreateReason::NotHuman, CreateReason::NotConfirmed]
    );
    assert!(!folder.join("plan.key").exists());
}
