//! Rows of the door's plan reader: a plan of the one format gives its typed view, anything else gives none.
//!
//! Pattern: Test rows over plan text of `fs-install-plan/2` (the contract of `fs-core-os` reads it; the refusals change that text).

#![cfg(unix)]

use fs_door_service::{PlanReader, StepView};
use fs_door_wiring::InstalledPlanReader;

const DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";

const HEAD: &str = "format = \"fs-install-plan/2\"\nnonce = \"000102030405060708090a0b0c0d0e0f\"\nuser = \"unix:1000\"\nboot = \"boot1\"\nexpires = 600\n";

fn install() -> String {
    format!(
        "\n[[step]]\nkind = \"install\"\nsystem = \"rpm\"\nname = \"tasks\"\nversion = \"1.2.3\"\ndigest = \"{DIGEST}\"\nsize = 4096\nstaged = \"tasks-1.2.3.rpm\"\n"
    )
}

fn remove() -> String {
    "\n[[step]]\nkind = \"remove\"\nsystem = \"rpm\"\nname = \"notes\"\n".to_owned()
}

fn plan_text() -> String {
    format!("{HEAD}{}", install())
}

#[test]
fn a_plan_of_the_one_format_gives_the_typed_view() {
    let view = InstalledPlanReader.view(plan_text().as_bytes()).unwrap();
    assert_eq!(
        view.steps,
        vec![StepView::install("rpm", "tasks", "1.2.3", DIGEST)]
    );
}

#[test]
fn every_step_of_a_plan_is_shown_in_its_order() {
    let text = format!("{HEAD}{}{}", install(), remove());
    let view = InstalledPlanReader.view(text.as_bytes()).unwrap();
    assert_eq!(
        view.steps,
        vec![
            StepView::install("rpm", "tasks", "1.2.3", DIGEST),
            StepView::remove("rpm", "notes"),
        ]
    );
}

#[test]
fn text_that_is_not_a_plan_gives_no_view() {
    let reader = InstalledPlanReader;
    assert!(reader.view(b"junk").is_none());
    assert!(
        reader
            .view(
                &plan_text()
                    .replace("fs-install-plan/2", "other/1")
                    .into_bytes()
            )
            .is_none()
    );
    assert!(
        reader
            .view(
                &plan_text()
                    .replace("fs-install-plan/2", "fs-install-plan/1")
                    .into_bytes()
            )
            .is_none(),
        "the old format is not read"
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
    assert!(
        reader.view(HEAD.as_bytes()).is_none(),
        "a plan without a step"
    );
}
