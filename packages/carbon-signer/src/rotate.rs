use crate::keypair::generate_keypair;
use crate::minisign;
use crate::manifest::KeyringEntry;
use anyhow::Result;
use std::path::{Path, PathBuf};

pub fn rotate_keypair(
    old_key: &Path,
    old_password: &str,
    out_dir: &Path,
    new_password: &str,
) -> Result<KeyringEntry> {
    let old_sk = minisign::read_secret_key(old_key, old_password)?;
    let old_vk = old_sk.verifying_key();

    let (new_sk, new_vk) = generate_keypair()?;

    let name = old_key
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("rotated");

    let (_pubkey_path, _seckey_path) = minisign::write_keypair(&new_sk, &new_vk, name, new_password, out_dir)?;

    let new_vk_b64 = base64::encode(&new_vk.to_bytes());
    let old_vk_b64 = base64::encode(&old_vk.to_bytes());

    let cross_sig_message = format!("{}{}", old_vk_b64, new_vk_b64);
    let cross_sig_bytes = old_sk.sign(cross_sig_message.as_bytes());
    let cross_sig_b64 = base64::encode(&cross_sig_bytes);

    Ok(KeyringEntry {
        primary: new_vk_b64,
        secondary: Some(old_vk_b64),
        secondary_signed_by_primary: Some(cross_sig_b64),
        validity_window_days: 90,
    })
}
