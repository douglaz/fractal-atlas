use argon2::{Algorithm, Argon2, Params, Version};
use bip39::{Language, Mnemonic};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::error::AtlasError;
use crate::world::World;

pub const VERSION: &str = "fractal-atlas:v2";
pub const BITS_PER_STOP: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteStop {
    pub r_idx: u8,
    pub d_idx: u8,
    pub b_idx: u8,
    pub o_idx: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct DeriveInfo<'a> {
    pub route: &'a [RouteStop],
    pub extra_passphrase: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DerivedKeySet {
    pub canonical: String,
    pub spatial_bits: usize,
    pub ikm_hex: String,
    pub raw_entropy_hex: String,
    pub bip39_passphrase: String,
    pub memory_test_key_hex: String,
}

/// Encodes the normalized world seed and ordered route without delimiter ambiguity.
pub fn canonical_route(world: &World, route: &[RouteStop]) -> Result<String, AtlasError> {
    if route.is_empty() {
        return Err(AtlasError::EmptyRoute);
    }
    let mut encoded_stops = Vec::with_capacity(route.len());
    for &RouteStop {
        r_idx,
        d_idx,
        b_idx,
        o_idx,
    } in route
    {
        world.validate_stop([r_idx, d_idx, b_idx, o_idx])?;
        encoded_stops.push(format!("{r_idx:02}.{d_idx:02}.{b_idx:02}.{o_idx:02}"));
    }
    Ok(format!(
        "{VERSION}|u={}|r={}",
        hex::encode(world.salt().as_bytes()),
        encoded_stops.join(">")
    ))
}

pub fn derive_keys(world: &World, info: DeriveInfo<'_>) -> Result<DerivedKeySet, AtlasError> {
    let canonical = canonical_route(world, info.route)?;
    let extra: String = info.extra_passphrase.nfc().collect();
    let mut password = Vec::with_capacity(canonical.len() + 1 + extra.len());
    password.extend_from_slice(canonical.as_bytes());
    password.push(0);
    password.extend_from_slice(extra.as_bytes());

    let mut hash = Sha256::new();
    hash.update(b"fractal-atlas:v2:salt|");
    hash.update(world.salt().as_bytes());
    let salt = hash.finalize();
    let params =
        Params::new(65_536, 3, 1, Some(32)).map_err(|e| AtlasError::KdfFailed(e.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut ikm = [0; 32];
    argon2
        .hash_password_into(&password, &salt, &mut ikm)
        .map_err(|e| AtlasError::KdfFailed(e.to_string()))?;

    let hk = Hkdf::<Sha256>::new(None, &ikm);
    let mut entropy = [0; 32];
    hk.expand(b"fractal-atlas:v2:raw-entropy-256", &mut entropy)
        .map_err(|_| AtlasError::HkdfFailed)?;

    let mut memory_test_key = [0; 32];
    hk.expand(b"fractal-atlas:v2:memory-test", &mut memory_test_key)
        .map_err(|_| AtlasError::HkdfFailed)?;

    let mnemonic = Mnemonic::from_entropy_in(Language::English, &entropy)
        .map_err(|e| AtlasError::MnemonicFailed(e.to_string()))?;
    Ok(DerivedKeySet {
        canonical,
        spatial_bits: info.route.len() * BITS_PER_STOP,
        ikm_hex: hex::encode(ikm),
        raw_entropy_hex: hex::encode(entropy),
        bip39_passphrase: mnemonic.to_string(),
        memory_test_key_hex: hex::encode(memory_test_key),
    })
}
