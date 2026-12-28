//! Fixtures of the plan placing rows: the fixture plan and signatures, a key that answers with a fixture signature, a plain reader, an
//! approval that says yes and an audit that remembers the refusals.

use std::sync::Mutex;

use fs_core_os::PlanId;
use fs_core_value::Reference;
use fs_door_service::{
    Approval, KeyUnavailable, PlanKey, PlanReader, PlanView, SignAudit, SignReason,
};

pub const PLAN: &[u8] = include_bytes!("../../../fs-door-signing/tests/data/plan-ok.bin");
pub const SIG: &str = include_str!("../../../fs-door-signing/tests/data/plan-ok.sig.hex");
pub const OTHER_SIG: &str = include_str!("../../../fs-door-signing/tests/data/plan-other.sig.hex");
pub const KEY_P: &str = include_str!("../../../fs-door-signing/tests/data/key-p.pub.hex");
pub const PRINT_P: &str = include_str!("../../../fs-door-signing/tests/data/plan-p.fingerprint");

fn unhex(text: &str) -> Vec<u8> {
    let text = text.trim();
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// The key that signs: a fixture signature (the key adapter is another crate).
pub struct Fixture(pub &'static str);
impl PlanKey for Fixture {
    fn sign(&self, _bytes: &[u8]) -> Result<Vec<u8>, KeyUnavailable> {
        Ok(unhex(self.0))
    }
}

/// The fixture plan is older than the plan format (it has no repository line), so the typed reader has its own rows elsewhere and this
/// file reads the one fixture plan with a plain view.
pub struct Reads;
impl PlanReader for Reads {
    fn view(&self, bytes: &[u8]) -> Option<PlanView> {
        (bytes == PLAN).then(|| PlanView {
            package: "tasks".to_owned(),
            version: "1.2.3".to_owned(),
            source: "repo-a".to_owned(),
            digest: "00".repeat(32),
        })
    }
}

pub struct Yes;
impl Approval for Yes {
    fn approves(&self, _: &Reference, _: &PlanId, _: &PlanView) -> bool {
        true
    }
}

#[derive(Default)]
pub struct Audit(pub Mutex<Vec<SignReason>>);
impl SignAudit for Audit {
    fn signed(&self, _: &Reference, _: &PlanId, _: &PlanView) {}
    fn refused(&self, _: &Reference, reason: SignReason) {
        self.0.lock().unwrap().push(reason);
    }
}
