use sha2::{Sha256, Digest};

pub fn in_rollout(installation_id: &str, version: &str, rollout_pct: u8) -> bool {
    if rollout_pct >= 100 {
        return true;
    }

    if rollout_pct == 0 {
        return false;
    }

    let input = format!("{}{}", installation_id, version);
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let hash = hasher.finalize();

    let bucket = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]) % 100;
    bucket < rollout_pct as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rollout_100_percent() {
        assert!(in_rollout("install-123", "1.0.0", 100));
        assert!(in_rollout("install-456", "1.0.1", 100));
    }

    #[test]
    fn test_rollout_0_percent() {
        assert!(!in_rollout("install-123", "1.0.0", 0));
        assert!(!in_rollout("install-456", "1.0.1", 0));
    }

    #[test]
    fn test_rollout_consistency() {
        let result1 = in_rollout("install-123", "1.0.0", 50);
        let result2 = in_rollout("install-123", "1.0.0", 50);
        assert_eq!(result1, result2);
    }

    #[test]
    fn test_rollout_different_ids() {
        let in_1 = in_rollout("install-111", "1.0.0", 50);
        let in_2 = in_rollout("install-222", "1.0.0", 50);
        assert_ne!(in_1, in_2);
    }
}
