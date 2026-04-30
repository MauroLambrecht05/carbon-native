use crate::keypair::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use anyhow::{anyhow, Result};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyringEntry {
    pub primary: String,
    pub secondary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_signed_by_primary: Option<String>,
    pub validity_window_days: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformEntry {
    pub signature: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdaterManifest {
    pub version: String,
    pub pub_date: String,
    pub notes: String,
    pub channel: String,
    pub min_version: Option<String>,
    pub rollout: u8,
    pub keyring: KeyringEntry,
    pub platforms: HashMap<String, PlatformEntry>,
}

pub fn sign_manifest(
    manifest: &UpdaterManifest,
    key_file: &std::path::Path,
    password: &str,
) -> Result<String> {
    let sk = crate::minisign::read_secret_key(key_file, password)?;

    let manifest_json = serde_json::to_string(manifest)?;
    let sig_bytes = sk.sign(manifest_json.as_bytes());

    let sig_b64 = base64::encode(&sig_bytes);
    Ok(sig_b64)
}

pub fn verify_manifest(
    manifest_json: &str,
    sig: &str,
    pubkey: &VerifyingKey,
) -> Result<UpdaterManifest> {
    let sig_bytes = base64::decode(sig)
        .map_err(|e| anyhow!("Invalid signature encoding: {}", e))?;

    if sig_bytes.len() != 64 {
        return Err(anyhow!("Invalid signature length"));
    }

    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);

    pubkey.verify(manifest_json.as_bytes(), &sig_arr)?;

    let manifest: UpdaterManifest = serde_json::from_str(manifest_json)?;
    Ok(manifest)
}
