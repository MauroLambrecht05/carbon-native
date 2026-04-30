use crate::keypair::{SigningKey, VerifyingKey};
use anyhow::{anyhow, Result};
use argon2::{Argon2, ParamsString, Params};
use chacha20poly1305::{Chacha20Poly1305, Key, Nonce, aead::Aead};
use rand::RngCore;
use sha2::{Sha256, Digest};
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use ed25519_dalek;

#[derive(Clone)]
pub struct SecretKeyFile {
    pub algorithm: [u8; 2],
    pub kdf: [u8; 2],
    pub cksum: [u8; 2],
    pub kdf_salt: [u8; 32],
    pub kdf_opslimit: u64,
    pub kdf_memlimit: u64,
    pub key_id: [u8; 8],
    pub encrypted_key: Vec<u8>,
}

#[derive(Clone)]
pub struct PublicKeyFile {
    pub algorithm: [u8; 2],
    pub key_id: [u8; 8],
    pub public_key: [u8; 32],
}

#[derive(Clone)]
pub struct SigFile {
    pub algorithm: [u8; 2],
    pub key_id: [u8; 8],
    pub global_signature: [u8; 64],
    pub trusted_comment: String,
    pub comment_signature: [u8; 64],
}

pub fn write_keypair(
    sk: &SigningKey,
    vk: &VerifyingKey,
    name: &str,
    password: &str,
    out_dir: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let mut rng = rand::thread_rng();
    let mut kdf_salt = [0u8; 32];
    rng.fill_bytes(&mut kdf_salt);

    let argon_params = ParamsString::from_str("m=65540,t=3,p=4")
        .map_err(|e| anyhow!("Invalid argon2 params: {}", e))?;
    let argon2 = Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon_params,
    );

    let mut password_hash = [0u8; 32];
    argon2.hash_password_into(password.as_bytes(), &kdf_salt, &mut password_hash)
        .map_err(|e| anyhow!("Argon2 hashing failed: {}", e))?;

    let key = Key::from(password_hash);
    let cipher = Chacha20Poly1305::new(&key);

    let mut nonce_bytes = [0u8; 12];
    rng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let mut plaintext = Vec::new();
    plaintext.extend_from_slice(&sk.to_bytes());
    plaintext.extend_from_slice(&vk.to_bytes());

    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_ref())
        .map_err(|e| anyhow!("Encryption failed: {}", e))?;

    let mut encrypted_key = Vec::new();
    encrypted_key.extend_from_slice(&nonce_bytes);
    encrypted_key.extend_from_slice(&ciphertext);

    let sec_file = SecretKeyFile {
        algorithm: [0x45, 0x64],
        kdf: [0x41, 0x72],
        cksum: [0x50, 0x57],
        kdf_salt,
        kdf_opslimit: 3,
        kdf_memlimit: 65540,
        key_id: sk.key_id,
        encrypted_key,
    };

    let pub_file = PublicKeyFile {
        algorithm: [0x45, 0x64],
        key_id: vk.key_id,
        public_key: vk.to_bytes(),
    };

    let pubkey_path = out_dir.join(format!("{}.pub", name));
    let seckey_path = out_dir.join(format!("{}.key", name));

    write_public_key(&pub_file, &pubkey_path)?;
    write_secret_key(&sec_file, &seckey_path)?;

    Ok((pubkey_path, seckey_path))
}

fn write_public_key(file: &PublicKeyFile, path: &Path) -> Result<()> {
    let mut content = String::new();
    content.push_str("untrusted comment: minisign public key\n");

    let mut data = Vec::new();
    data.extend_from_slice(&file.algorithm);
    data.extend_from_slice(&file.key_id);
    data.extend_from_slice(&file.public_key);

    content.push_str(&base64::encode(&data));
    content.push('\n');

    fs::write(path, content)?;
    Ok(())
}

fn write_secret_key(file: &SecretKeyFile, path: &Path) -> Result<()> {
    let mut content = String::new();
    content.push_str("untrusted comment: minisign secret key\n");

    let mut data = Vec::new();
    data.extend_from_slice(&file.algorithm);
    data.extend_from_slice(&file.kdf);
    data.extend_from_slice(&file.cksum);
    data.extend_from_slice(&file.kdf_salt);
    data.extend_from_slice(&file.kdf_opslimit.to_le_bytes());
    data.extend_from_slice(&file.kdf_memlimit.to_le_bytes());
    data.extend_from_slice(&file.key_id);
    data.extend_from_slice(&file.encrypted_key);

    content.push_str(&base64::encode(&data));
    content.push('\n');

    fs::write(path, content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn write_sig_file(file: &SigFile, path: &Path) -> Result<()> {
    let mut content = String::new();
    content.push_str("untrusted comment: signature\n");

    let mut data = Vec::new();
    data.extend_from_slice(&file.algorithm);
    data.extend_from_slice(&file.key_id);
    data.extend_from_slice(&file.global_signature);

    content.push_str(&base64::encode(&data));
    content.push('\n');

    if !file.trusted_comment.is_empty() {
        content.push_str("trusted comment: ");
        content.push_str(&file.trusted_comment);
        content.push('\n');

        let mut comment_data = Vec::new();
        comment_data.extend_from_slice(&file.trusted_comment.as_bytes());
        comment_data.extend_from_slice(&file.global_signature);

        let mut sig_data = Vec::new();
        sig_data.extend_from_slice(&file.algorithm);
        sig_data.extend_from_slice(&file.key_id);
        sig_data.extend_from_slice(&file.comment_signature);

        content.push_str(&base64::encode(&sig_data));
        content.push('\n');
    }

    fs::write(path, content)?;
    Ok(())
}

pub fn read_secret_key(path: &Path, password: &str) -> Result<SigningKey> {
    let content = fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();

    if lines.len() < 2 {
        return Err(anyhow!("Invalid secret key file"));
    }

    let encoded = lines[1];
    let decoded = base64::decode(encoded)?;

    if decoded.len() < 72 {
        return Err(anyhow!("Secret key file too short"));
    }

    let mut offset = 0;
    let algorithm = [decoded[offset], decoded[offset + 1]];
    offset += 2;

    let kdf = [decoded[offset], decoded[offset + 1]];
    offset += 2;

    let _cksum = [decoded[offset], decoded[offset + 1]];
    offset += 2;

    let mut kdf_salt = [0u8; 32];
    kdf_salt.copy_from_slice(&decoded[offset..offset + 32]);
    offset += 32;

    let kdf_opslimit = u64::from_le_bytes([
        decoded[offset],
        decoded[offset + 1],
        decoded[offset + 2],
        decoded[offset + 3],
        decoded[offset + 4],
        decoded[offset + 5],
        decoded[offset + 6],
        decoded[offset + 7],
    ]);
    offset += 8;

    let kdf_memlimit = u64::from_le_bytes([
        decoded[offset],
        decoded[offset + 1],
        decoded[offset + 2],
        decoded[offset + 3],
        decoded[offset + 4],
        decoded[offset + 5],
        decoded[offset + 6],
        decoded[offset + 7],
    ]);
    offset += 8;

    let mut key_id = [0u8; 8];
    key_id.copy_from_slice(&decoded[offset..offset + 8]);
    offset += 8;

    let encrypted_key = &decoded[offset..];

    let argon_params = ParamsString::from_str(&format!("m={},t={},p=4", kdf_memlimit, kdf_opslimit))
        .map_err(|e| anyhow!("Invalid argon2 params: {}", e))?;
    let argon2 = Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon_params,
    );

    let mut password_hash = [0u8; 32];
    argon2.hash_password_into(password.as_bytes(), &kdf_salt, &mut password_hash)
        .map_err(|e| anyhow!("Argon2 hashing failed: {}", e))?;

    let key = Key::from(password_hash);
    let cipher = Chacha20Poly1305::new(&key);

    if encrypted_key.len() < 12 {
        return Err(anyhow!("Encrypted key too short"));
    }

    let nonce_bytes = &encrypted_key[..12];
    let nonce = Nonce::from_slice(nonce_bytes);
    let ciphertext = &encrypted_key[12..];

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| anyhow!("Decryption failed: {}", e))?;

    if plaintext.len() != 64 {
        return Err(anyhow!("Invalid plaintext length"));
    }

    let mut sk_bytes = [0u8; 32];
    sk_bytes.copy_from_slice(&plaintext[..32]);

    let sk = ed25519_dalek::SigningKey::from_bytes(&sk_bytes);

    Ok(SigningKey {
        inner: sk,
        key_id,
    })
}

pub fn read_sig_file(path: &Path) -> Result<SigFile> {
    let content = fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();

    if lines.len() < 2 {
        return Err(anyhow!("Invalid signature file"));
    }

    let encoded = lines[1];
    let decoded = base64::decode(encoded)?;

    if decoded.len() < 72 {
        return Err(anyhow!("Signature file too short"));
    }

    let mut algorithm = [0u8; 2];
    algorithm.copy_from_slice(&decoded[..2]);

    let mut key_id = [0u8; 8];
    key_id.copy_from_slice(&decoded[2..10]);

    let mut global_signature = [0u8; 64];
    global_signature.copy_from_slice(&decoded[10..74]);

    Ok(SigFile {
        algorithm,
        key_id,
        global_signature,
        trusted_comment: String::new(),
        comment_signature: [0; 64],
    })
}

pub fn read_public_key(path: &Path) -> Result<crate::keypair::VerifyingKey> {
    let content = fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();

    if lines.len() < 2 {
        return Err(anyhow!("Invalid public key file"));
    }

    let encoded = lines[1];
    let decoded = base64::decode(encoded)?;

    if decoded.len() < 42 {
        return Err(anyhow!("Public key too short"));
    }

    let mut key_id = [0u8; 8];
    key_id.copy_from_slice(&decoded[2..10]);

    let mut key_bytes = [0u8; 32];
    key_bytes.copy_from_slice(&decoded[10..42]);

    Ok(crate::keypair::VerifyingKey {
        inner: ed25519_dalek::VerifyingKey::from_bytes(&key_bytes)?,
        key_id,
    })
}
