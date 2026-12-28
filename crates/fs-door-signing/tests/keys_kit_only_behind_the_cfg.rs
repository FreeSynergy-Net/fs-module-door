//! The seam that makes trusted keys from a text is reachable only behind the cfg `fs_core_os_fake`.
//!
//! Pattern: Source guard - the grep of the rule, as a row. Rule: `from_text_for_kit` is defined once, in keys.rs, on a line right
//! below the cfg, and is named in no other file of `src/`.

use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn from_text_for_kit_is_defined_once_behind_the_cfg_and_named_nowhere_else() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut defined = 0;
    for file in files {
        let text = fs::read_to_string(&file).expect("a source file");
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            if line.contains("fn from_text_for_kit") {
                defined += 1;
                assert!(file.ends_with("keys.rs"), "defined outside keys.rs");
                assert_eq!(lines[n - 1].trim(), "#[cfg(fs_core_os_fake)]");
            } else if line.contains("from_text_for_kit") && !line.trim_start().starts_with("//") {
                assert!(
                    file.ends_with("keys.rs"),
                    "named outside keys.rs: {}",
                    file.display()
                );
            }
        }
    }
    assert_eq!(defined, 1);
}

#[cfg(fs_core_os_fake)]
#[test]
fn under_the_cfg_the_seam_reads_a_key_text_and_refuses_what_is_not_the_format() {
    use fs_door_signing::TrustedKeys;
    assert!(TrustedKeys::from_text_for_kit("not a key file\n").is_err());
}
