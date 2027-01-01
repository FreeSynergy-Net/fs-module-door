//! The deny row: no crate of this repo but the two that own the stamp may read the `acting` of a stamp.
//!
//! Pattern: Architecture test - a scan of the sources of the sibling crates. A host that decides about an AI or a machine reads
//! `origin_acting()`; a run stamp says only "run", so `acting()` would let an AI-started run pass as a plain run.

use std::fs;
use std::path::{Path, PathBuf};

/// The crates allowed to call `.acting()`: the client (it checks the stamp itself and applies the owner-only and person rules) and the
/// service (it mints stamps).
const MAY_READ_ACTING: [&str; 2] = ["fs-door-client", "fs-door-service"];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a readable folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn only_the_client_and_the_service_read_the_acting_of_a_stamp() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut offenders = Vec::new();
    for entry in fs::read_dir(&crates).expect("the crates folder").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if MAY_READ_ACTING.contains(&name.as_str()) || !entry.path().join("src").is_dir() {
            continue;
        }
        let mut files = Vec::new();
        sources(&entry.path().join("src"), &mut files);
        for file in files {
            let text = fs::read_to_string(&file).expect("a readable source");
            if text.contains(".acting()") {
                offenders.push(file.display().to_string());
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these sources read `.acting()` and must read `.origin_acting()`: {offenders:?}"
    );
}
