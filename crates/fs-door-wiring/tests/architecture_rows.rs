//! The in-memory adapters (`fs-door-wiring-kit`) are test support: no crate of the workspace may name them in a section other
//! than `[dev-dependencies]`, so the door socket's tree never contains them.

use std::path::Path;

fn manifests(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            manifests(&path, found);
        } else if path.file_name().is_some_and(|name| name == "Cargo.toml") {
            found.push(path);
        }
    }
}

#[test]
fn the_kit_crate_is_named_only_in_dev_dependencies() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    manifests(&crates, &mut found);
    assert!(found.len() >= 6, "the workspace crates are found");
    for path in found {
        if path.to_string_lossy().contains("fs-door-wiring-kit") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line.to_owned();
            } else if line.starts_with("fs-door-wiring-kit") {
                assert_eq!(
                    section,
                    "[dev-dependencies]",
                    "{} names the kit outside [dev-dependencies]",
                    path.display()
                );
            }
        }
    }
}
