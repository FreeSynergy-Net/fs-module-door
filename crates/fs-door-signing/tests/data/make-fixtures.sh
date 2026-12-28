#!/usr/bin/env bash
# Makes the fixtures of the rows with the real GnuPG (the release signs with GnuPG): a made-up keyring in a scratch folder, never a real key.
# Usage: make-fixtures.sh <scratch folder (not /tmp)> <output folder>. Output: <name>.pub.hex (binary public key as hex), <name>.sig.hex
# (binary detached signature as hex; sig-a-text is the TEXT type 0x01, sig-a-expired expires one second after its creation), content.bin; fingerprints in fingerprints.txt.
set -euo pipefail
work=$1; out=$2
rm -rf "$work"; mkdir -p "$work" "$out"; chmod 700 "$work"
export GNUPGHOME=$work
printf 'the staged file of the signing rows\n' > "$out/content.bin"
gen() { gpg --batch --pinentry-mode loopback --passphrase '' --quick-gen-key "$1" "$2" sign never 2>/dev/null; gpg --list-keys --with-colons "$1" | awk -F: '/^fpr/{print $10; exit}'; }
fa=$(gen "key-a@example.invalid" ed25519)
fb=$(gen "key-b@example.invalid" ed25519)
fc=$(gen "key-c@example.invalid" rsa2048)
fd=$(gen "key-d@example.invalid" secp256k1)
fe=$(gen "key-e@example.invalid" nistp256)
gpg --batch --pinentry-mode loopback --passphrase '' --quick-add-key "$fa" ed25519 sign never 2>/dev/null
sub=$(gpg --list-keys --with-colons "$fa" | awk -F: '/^sub/{s=1} s&&/^fpr/{print $10; exit}')
hex() { od -An -v -tx1 | tr -d ' \n'; }
keys=("$fa" "$fb" "$fc" "$fd" "$fe")
names=(a b c d e)
for i in 0 1 2 3 4; do gpg --export "${keys[$i]}" | hex > "$out/key-${names[$i]}.pub.hex"; done
sign() { gpg --batch --pinentry-mode loopback --passphrase '' --detach-sign "${@:3}" -o - "$out/content.bin" 2>/dev/null | hex > "$out/$1.sig.hex"; }
sign sig-a - -u "$fa!"
sign sig-sub - -u "$sub!"
sign sig-b - -u "$fb!"
sign sig-c - -u "$fc!"
sign sig-d - -u "$fd!"
sign sig-e - -u "$fe!"
sign sig-a-sha1 - -u "$fa!" --digest-algo SHA1
sign sig-a-text - -u "$fa!" --textmode
sign sig-a-expired - -u "$fa!" --default-sig-expire seconds=1
printf 'a %s\nsub %s\nb %s\nc %s\nd %s\ne %s\n' "$fa" "$sub" "$fb" "$fc" "$fd" "$fe" | tr 'A-F' 'a-f' > "$out/fingerprints.txt"
