//! Rows of the door's plan reader: a plan of the one format gives its typed view, anything else gives none.
//!
//! Pattern: Test rows over a plan written by `PlanDraft` of the plan crate (the one writer); the refusals change that text.

#![cfg(unix)]

use fs_core_install_plan::{PlanDraft, StagedDigest, StagedName};
use fs_core_os::{PackageSystemName, RepoId};
use fs_core_value::{CheckedName as _, PackageName, Version};
use fs_door_service::PlanReader;
use fs_door_wiring::InstalledPlanReader;

const DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The plan as the one writer renders it (never hand text).
fn plan_text() -> String {
    let draft = PlanDraft::new(
        PackageName::parse("tasks").unwrap(),
        Version::parse("1.2.3").unwrap(),
        PackageSystemName::parse("rpm").unwrap(),
        RepoId::parse("repo-a").unwrap(),
        StagedDigest::from_hex(DIGEST).unwrap(),
        StagedName::parse("tasks-1.2.3.rpm").unwrap(),
    );
    String::from_utf8(draft.render().unwrap().bytes().to_vec()).unwrap()
}

#[test]
fn a_plan_of_the_one_format_gives_the_typed_view() {
    let view = InstalledPlanReader.view(plan_text().as_bytes()).unwrap();
    assert_eq!(view.package, "tasks");
    assert_eq!(view.version, "1.2.3");
    assert_eq!(view.source, "repo-a");
    assert_eq!(view.digest, DIGEST);
}

#[test]
fn text_that_is_not_a_plan_gives_no_view() {
    let reader = InstalledPlanReader;
    assert!(reader.view(b"junk").is_none());
    assert!(
        reader
            .view(
                &plan_text()
                    .replace("fs-install-plan/1", "other/1")
                    .into_bytes()
            )
            .is_none()
    );
    assert!(
        reader
            .view(format!("{}extra = 1\n", plan_text()).as_bytes())
            .is_none(),
        "an unknown key"
    );
    assert!(
        reader.view(&[0xff, 0xfe]).is_none(),
        "bytes that are not text"
    );
}
