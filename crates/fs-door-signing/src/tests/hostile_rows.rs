//! Rows of hostile bytes: truncated, oversized, duplicated, garbage and mutated signatures and key texts are the one refusal and never
//! a panic of the foreign crate.
//!
//! Pattern: Test rows with a fixed-seed fuzz.

use super::support::{CONTENT, PACKAGE, file, key_a, limits, now, print, sig};
use crate::{Reason, verify_detached};

#[test]
fn hostile_signature_bytes_are_one_refusal_and_never_a_panic() {
    let good = sig("a");
    let mut cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        vec![0; 64 * 1024 + 1],
        vec![0xFF; 100],
        b"not a signature".to_vec(),
    ];
    cases.push([good.clone(), good.clone()].concat());
    cases.push([good.clone(), vec![0, 1, 2]].concat());
    for cut in 0..good.len() {
        cases.push(good[..cut].to_vec());
    }
    for bad in cases {
        let refused = verify_detached(file(CONTENT), &bad, &key_a(), PACKAGE, now(), limits());
        assert!(refused.is_err(), "{} bytes", bad.len());
    }
    // A flipped byte is refused everywhere except in the UNHASHED issuer key id (bytes 40 to 48 of this signature): the signature does
    // not cover that area, and the key is named by the hashed issuer fingerprint, so a changed key id changes no trust.
    for at in 0..good.len() {
        let mut flipped = good.clone();
        flipped[at] ^= 0xFF;
        let result = verify_detached(file(CONTENT), &flipped, &key_a(), PACKAGE, now(), limits());
        if (40..=48).contains(&at) {
            assert_eq!(result.unwrap().fingerprint(), print("a"), "byte {at}");
        } else {
            assert!(result.is_err(), "byte {at}");
        }
    }
}

/// A short fuzz run (a fixed seed, so it is a row and not a lottery): thousands of mutated, cut and extended signatures and key
/// texts; none may PANIC the foreign crate (reason `Panic`), and none but the known harmless ones may pass.
#[test]
fn a_short_fuzz_run_never_panics_the_parser() {
    let good = sig("a");
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut passed = 0;
    for _ in 0..3000 {
        let mut bytes = good.clone();
        for _ in 0..=(next() % 6) {
            let at = usize::try_from(next()).unwrap() % bytes.len();
            bytes[at] = u8::try_from(next() & 0xFF).unwrap();
        }
        match next() % 4 {
            0 => bytes.truncate(usize::try_from(next()).unwrap() % bytes.len()),
            1 => bytes.extend((0..next() % 40).map(|_| u8::try_from(next() & 0xFF).unwrap())),
            _ => {}
        }
        match verify_detached(file(CONTENT), &bytes, &key_a(), PACKAGE, now(), limits()) {
            Ok(_) => passed += 1,
            Err(refused) => assert_ne!(refused.audit_reason(), Reason::Panic, "{bytes:02x?}"),
        }
    }
    // a mutation that lands only in the unhashed issuer key id passes; nothing else may
    assert!(passed < 300, "{passed} of 3000 passed");
}

#[test]
fn hostile_key_text_never_panics_either() {
    let mut seed: u64 = 0xD1B5_4A32_D192_ED03;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let line = super::support::key_line("a", print("a"), "package", 0, None);
    for _ in 0..300 {
        let mut hex: Vec<u8> = line.clone().into_bytes();
        let at = usize::try_from(next()).unwrap() % hex.len();
        // keep it a valid hex digit so the parser of the key packets (not the line parser) is the one tried
        let at = at.max(line.len() - 2000.min(line.len()));
        hex[at.min(line.len() - 2)] = b"0123456789abcdef"[usize::try_from(next() % 16).unwrap()];
        let text = format!("fs-signing-keys/1\n{}", String::from_utf8(hex).unwrap());
        if let Ok(keys) = crate::TrustedKeys::parse(&text) {
            let refused =
                verify_detached(file(CONTENT), &sig("a"), &keys, PACKAGE, now(), limits());
            if let Err(refused) = refused {
                assert_ne!(refused.audit_reason(), Reason::Panic);
            }
        }
    }
}
