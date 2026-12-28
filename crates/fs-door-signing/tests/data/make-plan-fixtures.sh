#!/usr/bin/env bash
# Makes the fixtures of the plan rows with the real GnuPG: one made-up key (key-p), three plans of the plan format of
# fs-module-packages-plan (no id inside: the id is the digest of the bytes), their detached signatures and their ids.
# Usage: make-plan-fixtures.sh <scratch folder (not /tmp)> <output folder> [<plan file> ...]
# Output: key-p.pub.hex, plan-p.fingerprint, and for each plan `<name>.bin` the files `<name>.sig.hex` (detached signature as hex) and
# `<name>.id` (the plan id: SHA-256 over `fs-install-plan/1`, a zero byte and the exact bytes, 64 hex digits; the same as
# `fs_core_os::PlanId::of_plan`). The plans plan-ok, plan-other, plan-late are made here; every plan file given as an argument is signed
# the same way under its own file name (a plan of the module, so an end-to-end row can use a really signed plan).
set -euo pipefail
work=$1; out=$2; shift 2
rm -rf "$work"; mkdir -p "$work" "$out"; chmod 700 "$work"
export GNUPGHOME=$work
hex() { od -An -v -tx1 | tr -d ' \n'; }
id_of() { { printf 'fs-install-plan/1\0'; cat "$1"; } | sha256sum | cut -d' ' -f1; }
gpg --batch --pinentry-mode loopback --passphrase '' --quick-gen-key "key-p@example.invalid" ed25519 sign never 2>/dev/null
fp=$(gpg --list-keys --with-colons "key-p@example.invalid" | awk -F: '/^fpr/{print $10; exit}')
printf '%s\n' "${fp,,}" > "$out/plan-p.fingerprint"
gpg --export "$fp" | hex > "$out/key-p.pub.hex"
digest=0000000000000000000000000000000000000000000000000000000000000000
plan() { printf 'format = "fs-install-plan/1"\npackage = "%s"\nversion = "%s"\nsystem = "rpm"\ndigest = "%s"\nstaged = "%s"\n' "$1" "$2" "$digest" "$1-$2.rpm"; }
plan tasks 1.2.3 > "$out/plan-ok.bin"
plan people 2.0.0 > "$out/plan-other.bin"
plan notes 0.1.0 > "$out/plan-late.bin"
names="plan-ok plan-other plan-late"
for file in "$@"; do
  name=$(basename "$file" .bin); cp "$file" "$out/$name.bin"; names="$names $name"
done
for n in $names; do
  gpg --batch --pinentry-mode loopback --passphrase '' --detach-sign -u "$fp!" -o - "$out/$n.bin" 2>/dev/null | hex > "$out/$n.sig.hex"
  id_of "$out/$n.bin" > "$out/$n.id"
done
