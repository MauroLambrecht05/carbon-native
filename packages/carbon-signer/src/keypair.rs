use ed25519_dalek::{SigningKey as DalekSigningKey, VerifyingKey as DalekVerifyingKey};
use anyhow::Result;
use rand::Rng;
use sha2::{Sha256, Digest};

#[derive(Clone)]
pub struct SigningKey {
    inner: DalekSigningKey,
    pub key_id: [u8; 8],
}

#[derive(Clone)]
pub struct VerifyingKey {
    inner: DalekVerifyingKey,
    pub key_id: [u8; 8],
}

impl SigningKey {
    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        use ed25519::signature::Signer;
        let sig = self.inner.sign(message);
        let mut arr = [0u8; 64];
        arr.copy_from_slice(&sig.to_bytes());
        arr
    }

    pub fn verifying_key(&self) -> VerifyingKey {
        VerifyingKey {
            inner: self.inner.verifying_key(),
            key_id: self.key_id,
        }
    }

    pub fn to_bytes(&self) -> [u8; 32] {
        self.inner.to_bytes()
    }

    pub fn from_dalek_key(inner: DalekSigningKey, key_id: [u8; 8]) -> Self {
        SigningKey { inner, key_id }
    }
}

impl VerifyingKey {
    pub fn verify(&self, message: &[u8], signature: &[u8; 64]) -> Result<()> {
        use ed25519::signature::Verifier;
        let sig = ed25519::Signature::from_bytes(signature);
        self.inner.verify(message, &sig)?;
        Ok(())
    }

    pub fn to_bytes(&self) -> [u8; 32] {
        self.inner.to_bytes()
    }

    pub fn to_base64(&self) -> String {
        base64::encode(self.to_bytes())
    }

    pub fn from_dalek_key(inner: DalekVerifyingKey, key_id: [u8; 8]) -> Self {
        VerifyingKey { inner, key_id }
    }
}

pub fn generate_keypair() -> Result<(SigningKey, VerifyingKey)> {
    let mut rng = rand::thread_rng();
    let mut seed = [0u8; 32];
    rng.fill(&mut seed);

    let sk = DalekSigningKey::from_bytes(&seed);
    let vk = sk.verifying_key();

    let mut key_id = [0u8; 8];
    let hash = Sha256::digest(&vk.to_bytes());
    key_id.copy_from_slice(&hash[..8]);

    let signing_key = SigningKey {
        inner: sk,
        key_id,
    };

    let verifying_key = VerifyingKey {
        inner: vk,
        key_id,
    };

    Ok((signing_key, verifying_key))
}
