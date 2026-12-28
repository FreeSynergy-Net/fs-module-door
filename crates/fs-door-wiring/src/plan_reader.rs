//! The door reads an install plan itself, so the person sees what was signed and nothing the package service says.
//!
//! Pattern: Adapter over the typed plan of `fs-core-install-plan` for the port `PlanReader` of the signing word. The id is computed from
//! the bytes (`PlanId::of_plan`), so the reader checks exactly the bytes it is given; text that is not a plan of the one format, with
//! an unknown key or a bad value, gives no view and nothing is shown or signed.

use fs_core_install_plan::InstallPlan;
use fs_core_os::PlanId;
use fs_door_service::{PlanReader, PlanView};

/// The reader of the door's signing word.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstalledPlanReader;

impl PlanReader for InstalledPlanReader {
    fn view(&self, bytes: &[u8]) -> Option<PlanView> {
        let plan = InstallPlan::read(PlanId::of_plan(bytes), bytes).ok()?;
        Some(PlanView {
            package: plan.package().to_string(),
            version: plan.version().to_string(),
            source: plan.source().as_str().to_owned(),
            digest: plan.digest().to_hex(),
        })
    }
}
