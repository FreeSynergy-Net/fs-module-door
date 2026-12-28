//! Rows of the door's plan placing: sign, prove with the helper's own verifier, place the pair; nothing stands unless all three held.
//!
//! Pattern: Test rows with the REAL door stamp, the REAL signing word, the REAL verifier and the REAL private folder; only the key
//! that signs is a fixture (a made-up key, signature made with `GnuPG` over the fixture plan), since the signing key adapter is its own crate.

#![cfg(all(unix, fs_core_os_fake))]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::Duration;

use fs_core_connector::{Answer, Handler as _};
use fs_core_door_service::{PlanSigner, SignAsk};
use fs_core_door_signing::{KeyPlanVerifier, TrustedKeys};
use fs_core_door_wiring::{Clocks, PersonInput, PlanPlacer, PlanWords, SignAndPlace};
use fs_core_door_wiring_kit::TestDoor;
use fs_core_os::PlanId;
use fs_core_time::Utc;
use fs_core_value::Reference;

mod plan_place_support;

use plan_place_support::{Audit, Fixture, KEY_P, OTHER_SIG, PLAN, PRINT_P, Reads, SIG, Yes};

fn private(name: &str) -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

fn verifier() -> KeyPlanVerifier {
    let text = format!(
        "fs-signing-keys/1\nkey plan {} 0 - {}\n",
        PRINT_P.trim(),
        KEY_P.trim()
    );
    KeyPlanVerifier::new(
        TrustedKeys::from_text_for_kit(&text).unwrap(),
        Duration::ZERO,
    )
}

fn now() -> Utc {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    Utc::from_millis(i64::try_from(ms).unwrap())
}

/// A person's ask from a stamp the real door made and the real client checked.
fn person_ask(name: &str, as_person: bool) -> SignAsk {
    let door = TestDoor::new(&private(&format!("{name}-door")), "host-x").unwrap();
    door.open_writes().unwrap();
    let stamp = door.stamp_for("person:a").unwrap();
    let call = door
        .client()
        .verify(&TestDoor::facts(), Some(&stamp))
        .unwrap();
    SignAsk::from_verified(&call, as_person)
}

fn run(name: &str, key: &Fixture, as_person: bool) -> (Result<PlanId, ()>, std::path::PathBuf) {
    let folder = private(name);
    let node = fs_core_os::this_node();
    let placer = PlanPlacer::open(node, &folder).unwrap();
    let (reader, audit, verify) = (Reads, Audit::default(), verifier());
    let signer = PlanSigner::new(&reader, &Yes, key, &audit, Duration::from_secs(60), 5);
    let result = SignAndPlace::new(&signer, &verify, &placer)
        .run(
            &person_ask(name, as_person),
            PLAN,
            Duration::from_secs(1),
            now(),
        )
        .map_err(|_| ());
    (result, folder)
}

fn names(folder: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

#[test]
fn a_person_approves_and_the_pair_stands_with_the_exact_bytes_under_the_content_address() {
    let (result, folder) = run("place-ok", &Fixture(SIG), true);
    let id = result.unwrap();
    assert_eq!(id, PlanId::of_plan(PLAN));
    let stem = id.to_hex();
    assert_eq!(
        names(&folder),
        [format!("{stem}.sig"), format!("{stem}.toml")]
    );
    assert_eq!(
        std::fs::read(folder.join(format!("{stem}.toml"))).unwrap(),
        PLAN
    );
    assert_eq!(
        std::fs::read(folder.join(format!("{stem}.sig"))).unwrap(),
        unhex(SIG)
    );
}

#[test]
fn a_signature_the_helpers_verifier_would_refuse_places_nothing() {
    let (result, folder) = run("place-wrong-sig", &Fixture(OTHER_SIG), true);
    assert!(result.is_err());
    assert!(names(&folder).is_empty());
}

#[test]
fn an_ask_without_person_input_places_nothing() {
    let (result, folder) = run("place-no-input", &Fixture(SIG), false);
    assert!(result.is_err());
    assert!(names(&folder).is_empty());
}

#[test]
fn the_same_plan_placed_twice_is_the_same_two_files_and_a_different_file_under_the_name_is_refused()
{
    let folder = private("place-twice");
    let node = fs_core_os::this_node();
    let placer = PlanPlacer::open(node, &folder).unwrap();
    let id = PlanId::of_plan(PLAN);
    placer.place(&id, PLAN, &unhex(SIG)).unwrap();
    placer.place(&id, PLAN, &unhex(SIG)).unwrap();
    assert!(placer.place(&id, PLAN, &unhex(OTHER_SIG)).is_err());
    assert!(placer.place(&id, b"other", &unhex(SIG)).is_err());
}

#[test]
fn a_folder_that_is_not_private_is_refused() {
    let folder = private("place-open");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(PlanPlacer::open(fs_core_os::this_node(), &folder).is_err());
}

struct Input(bool);
impl PersonInput for Input {
    fn behind(&self, _: &fs_core_door_client::Verified) -> bool {
        self.0
    }
}

struct Now;
impl Clocks for Now {
    fn monotonic(&self) -> Duration {
        Duration::from_secs(1)
    }
    fn wall(&self) -> Utc {
        now()
    }
}

fn verified_call(name: &str) -> fs_core_door_client::Verified {
    let door = TestDoor::new(&private(&format!("{name}-door")), "host-x").unwrap();
    door.open_writes().unwrap();
    let stamp = door.stamp_for("person:a").unwrap();
    door.client()
        .verify(&TestDoor::facts(), Some(&stamp))
        .unwrap()
}

#[test]
fn the_plan_word_entry_signs_and_places_for_tag_one_and_refuses_everything_else_equally() {
    let folder = private("place-entry");
    let placer = PlanPlacer::open(fs_core_os::this_node(), &folder).unwrap();
    let (reader, audit, verify) = (Reads, Audit::default(), verifier());
    let key = Fixture(SIG);
    let signer = PlanSigner::new(&reader, &Yes, &key, &audit, Duration::from_secs(60), 5);
    let chain = SignAndPlace::new(&signer, &verify, &placer);
    let create_folder = private("place-entry-key");
    let created =
        fs_core_door_wiring::PlanKeyCreate::new(&NoCreate, &NoCreateAudit, &create_folder);
    let words = PlanWords::new(&chain, &created, Input(true), Now);
    let call = verified_call("place-entry");
    let mut body = vec![fs_core_door_wiring::SIGN_PLAN];
    body.extend_from_slice(PLAN);
    let Answer::Body(id) = words.handle(&call, &body) else {
        panic!("not signed");
    };
    assert_eq!(id, PlanId::of_plan(PLAN).to_hex().into_bytes());
    assert_eq!(names(&folder).len(), 2);
    for bad in [&[][..], &[9][..], &[fs_core_door_wiring::CREATE_KEY, 1][..]] {
        assert_eq!(
            words.handle(&call, bad),
            Answer::Refused("plan-word-refused")
        );
    }
    // without a person's real input behind the call nothing is signed
    let other = private("place-entry-2");
    let placer2 = PlanPlacer::open(fs_core_os::this_node(), &other).unwrap();
    let chain2 = SignAndPlace::new(&signer, &verify, &placer2);
    let words2 = PlanWords::new(&chain2, &created, Input(false), Now);
    assert_eq!(
        words2.handle(&call, &body),
        Answer::Refused("plan-word-refused")
    );
    assert!(names(&other).is_empty());
}

struct NoCreate;
impl fs_core_door_wiring::ConfirmCreation for NoCreate {
    fn confirms(&self, _: &Reference) -> bool {
        false
    }
}

struct NoCreateAudit;
impl fs_core_door_wiring::CreateAudit for NoCreateAudit {
    fn created(&self, _: &Reference, _: &str) {}
    fn refused(&self, _: &Reference, _: fs_core_door_wiring::CreateReason) {}
}

#[test]
fn the_kit_makes_a_signed_pair_that_the_helpers_verifier_accepts_and_a_flipped_byte_it_refuses() {
    use std::io::Cursor;
    // a plan of the one format, as the one writer renders it
    let draft = fs_core_install_plan::PlanDraft::new(
        <fs_core_value::PackageName as fs_core_value::CheckedName>::parse("tasks").unwrap(),
        <fs_core_value::Version as fs_core_value::CheckedName>::parse("1.2.3").unwrap(),
        <fs_core_os::PackageSystemName as fs_core_value::CheckedName>::parse("rpm").unwrap(),
        <fs_core_os::RepoId as fs_core_value::CheckedName>::parse("repo-a").unwrap(),
        fs_core_install_plan::StagedDigest::from_hex(&"00".repeat(32)).unwrap(),
        fs_core_install_plan::StagedName::parse("tasks-1.2.3.rpm").unwrap(),
    );
    let rendered = draft.render().unwrap();
    let pair = fs_core_door_wiring_kit::signed_pair(rendered.bytes()).unwrap();
    let keys = TrustedKeys::from_text_for_kit(&pair.trusted_keys_text).unwrap();
    let verifier = KeyPlanVerifier::new(keys, Duration::ZERO);
    let verified = verifier
        .verify(
            &pair.id,
            Cursor::new(pair.plan_file.clone()),
            &pair.signature,
            now(),
        )
        .unwrap();
    assert_eq!(verified.bytes(), rendered.bytes());
    let mut flipped = pair.plan_file.clone();
    flipped[20] ^= 1;
    assert!(
        verifier
            .verify(&pair.id, Cursor::new(flipped), &pair.signature, now())
            .is_err()
    );
}
