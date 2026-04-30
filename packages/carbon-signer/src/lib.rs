pub mod keypair;
pub mod minisign;
pub mod manifest;
pub mod rotate;

pub use keypair::{SigningKey, VerifyingKey, generate_keypair};
pub use manifest::{UpdaterManifest, PlatformEntry, KeyringEntry, sign_manifest, verify_manifest};

use anyhow::Result;
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub enum Purpose {
    App,
    Plugin,
}

impl Purpose {
    pub fn as_str(&self) -> &'static str {
        match self {
            Purpose::App => "app",
            Purpose::Plugin => "plugin",
        }
    }
}

pub fn generate(
    name: &str,
    password: &str,
    out_dir: &Path,
) -> Result<(VerifyingKey, std::path::PathBuf, std::path::PathBuf)> {
    let (sk, vk) = generate_keypair()?;
    let (pubkey_path, seckey_path) = minisign::write_keypair(&sk, &vk, name, password, out_dir)?;
    Ok((vk, pubkey_path, seckey_path))
}

pub fn sign_file(
    file: &Path,
    key_file: &Path,
    password: &str,
    _purpose: Purpose,
) -> Result<std::path::PathBuf> {
    let bytes = std::fs::read(file)?;
    let sk = minisign::read_secret_key(key_file, password)?;
    let sig_bytes = sk.sign(&bytes);

    let sig_path = format!("{}.sig", file.display());
    let sig_path = std::path::PathBuf::from(&sig_path);

    let sig_file = minisign::SigFile {
        algorithm: [0x45, 0x64],
        key_id: sk.key_id,
        global_signature: sig_bytes,
        trusted_comment: String::new(),
        comment_signature: [0; 64],
    };

    minisign::write_sig_file(&sig_file, &sig_path)?;
    Ok(sig_path)
}

pub fn verify_file(
    file: &Path,
    sig_file: &Path,
    pubkey_file: &Path,
) -> Result<()> {
    let bytes = std::fs::read(file)?;
    let sig_data = minisign::read_sig_file(sig_file)?;
    let pubkey = minisign::read_public_key(pubkey_file)?;

    pubkey.verify(&bytes, &sig_data.global_signature)?;
    Ok(())
}

pub fn rotate(
    old_key: &Path,
    old_password: &str,
    out_dir: &Path,
    new_password: &str,
) -> Result<KeyringEntry> {
    rotate::rotate_keypair(old_key, old_password, out_dir, new_password)
}
