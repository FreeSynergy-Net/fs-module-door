//! The algorithm floor: what is refused whatever the key file says.
//!
//! Pattern: Policy (a code floor); the key file may only narrow it further.

use pgp::crypto::hash::HashAlgorithm;
use pgp::crypto::public_key::PublicKeyAlgorithm;
use pgp::types::{EcdsaPublicParams, KeyDetails, PublicParams};

/// The smallest RSA modulus accepted, in bits.
pub const MIN_RSA_BITS: u16 = 3072;

/// Whether a hash is above the floor: SHA-2 and SHA-3 of 256 bits and more; never MD5, SHA-1, RIPEMD or anything unknown.
#[must_use]
pub fn hash_ok(hash: HashAlgorithm) -> bool {
    matches!(
        hash,
        HashAlgorithm::Sha256
            | HashAlgorithm::Sha384
            | HashAlgorithm::Sha512
            | HashAlgorithm::Sha3_256
            | HashAlgorithm::Sha3_512
    )
}

/// The bits of an RSA modulus. The serialised public parameters of an RSA key are two multi-precision integers (the modulus `n`, then the
/// exponent `e`), each as a 2-byte big-endian bit length followed by the bytes (RFC 9580, section 3.2): the first two bytes are the bit
/// length of the modulus.
fn rsa_bits(params: &PublicParams) -> Option<u16> {
    use pgp::ser::Serialize;
    let mut bytes = Vec::new();
    params.to_writer(&mut bytes).ok()?;
    Some(u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]))
}

/// Whether a key is above the floor: Ed25519, `EdDSA` (legacy), ECDSA on the NIST curves P-256, P-384 and P-521 only, and RSA of at least
/// [`MIN_RSA_BITS`]; never DSA, another curve or anything else.
#[must_use]
pub fn key_ok(key: &impl KeyDetails) -> bool {
    match key.algorithm() {
        PublicKeyAlgorithm::Ed25519 | PublicKeyAlgorithm::EdDSALegacy => true,
        PublicKeyAlgorithm::ECDSA => matches!(
            key.public_params(),
            PublicParams::ECDSA(
                EcdsaPublicParams::P256 { .. }
                    | EcdsaPublicParams::P384 { .. }
                    | EcdsaPublicParams::P521 { .. }
            )
        ),
        PublicKeyAlgorithm::RSA | PublicKeyAlgorithm::RSASign => {
            rsa_bits(key.public_params()).is_some_and(|bits| bits >= MIN_RSA_BITS)
        }
        _ => false,
    }
}
