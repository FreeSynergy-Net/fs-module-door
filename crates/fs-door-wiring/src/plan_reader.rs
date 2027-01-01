//! The door reads an install plan itself, so the person sees what was signed and nothing the package service says.
//!
//! Pattern: Adapter over the typed plan of `fs-core-os` (`InstallPlan`, format `fs-install-plan/2`) for the port `PlanReader` of the signing
//! word. The id is computed from the bytes (`PlanId::of_plan`), so the reader checks exactly the bytes it is given; text that is not a
//! plan of the one format, with an unknown key or a bad value, gives no view and nothing is shown or signed. Only the steps the door knows
//! are shown: a step kind added to the contract later gives no view until the door learns it (fail closed).

use fs_core_os::{InstallPlan, PlanStep};
use fs_door_service::{PlanReader, PlanView, StepView};

/// The reader of the door's signing word.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstalledPlanReader;

impl PlanReader for InstalledPlanReader {
    fn view(&self, bytes: &[u8]) -> Option<PlanView> {
        let plan = InstallPlan::parse(bytes).ok()?;
        let steps = plan
            .steps()
            .iter()
            .map(|step| match step {
                PlanStep::Install {
                    system,
                    name,
                    version,
                    digest,
                    ..
                } => Some(StepView::install(
                    system.word(),
                    &name.to_string(),
                    &version.to_string(),
                    &digest.to_string(),
                )),
                PlanStep::Remove { system, name } => {
                    Some(StepView::remove(system.word(), &name.to_string()))
                }
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(PlanView { steps })
    }
}
