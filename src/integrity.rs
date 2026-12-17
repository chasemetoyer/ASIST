//! Signatures on the records that carry authority.
//!
//! The presence secret guards the API, but the store itself is a file any process
//! running as the user can edit, the agents MROS starts included. So the records that
//! grant something are signed with a key that lives only in the secret store (the
//! Keychain): approval decisions, the variables an experiment or agent may receive, and
//! provider endpoint overrides. A record changed outside MROS no longer verifies and is
//! treated as not granted. Revoked approvals are listed in the secret store too, so
//! revocation cannot be undone by editing the database.
//!
//! What this does not cover: deleting ledger rows to free budget after an MROS restart
//! (while MROS runs, the gateway keeps an in-memory floor), and anything an agent with
//! access to this user's GUI session could click. Sandboxing runs and agents remains on
//! the audit's list.
use crate::secrets::SecretStore;
use crate::store::Approval;
use anyhow::{Context, Result};
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// Reserved secret-store entries: never listed, never valid variable names.
pub const KEY_NAME: &str = "__mros_integrity_key";
pub const REVOKED_NAME: &str = "__mros_revoked_approvals";
/// Approvals already used: kept here so a `consumed` row set back to `approved` in the
/// database cannot be used again.
pub const USED_NAME: &str = "__mros_used_approvals";

pub fn is_reserved(name: &str) -> bool {
    name.starts_with("__mros_")
}

/// Creates the signing key on first use.
pub fn ensure_key(secrets: &SecretStore) -> Result<()> {
    if secrets.get(KEY_NAME)?.is_none() {
        let key = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        secrets.set(KEY_NAME, &key)?;
    }
    Ok(())
}

fn mac(secrets: &SecretStore, payload: &str) -> Result<Hmac<Sha256>> {
    let key = secrets.get(KEY_NAME)?.context("the integrity key is missing from the secret store")?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).context("integrity key")?;
    mac.update(payload.as_bytes());
    Ok(mac)
}

pub fn sign(secrets: &SecretStore, payload: &str) -> Result<String> {
    Ok(mac(secrets, payload)?.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect())
}

/// Constant-time; false for a missing key, a malformed signature or any change.
pub fn verify(secrets: &SecretStore, payload: &str, signature: Option<&str>) -> bool {
    let Some(sig) = signature else { return false };
    let Some(bytes) = (0..sig.len()).step_by(2).map(|i| sig.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect::<Option<Vec<u8>>>() else {
        return false;
    };
    mac(secrets, payload).map(|m| m.verify_slice(&bytes).is_ok()).unwrap_or(false)
}

/// What an approval decision covers: which approval, for what, up to how much.
pub fn approval_payload(id: &str, kind: &str, subject_sha256: &str, max_usd: f64) -> String {
    format!("approval/1|{id}|{kind}|{subject_sha256}|{max_usd:.6}")
}

pub fn env_keys_payload(experiment_id: &str, keys: &[String]) -> String {
    format!("env-keys/1|{experiment_id}|{}", keys.join(","))
}

pub fn agent_env_payload(value: &serde_json::Value) -> String {
    format!("agent-env/1|{}", crate::approvals::canonical(value))
}

pub fn endpoint_payload(provider: &str, url: &str) -> String {
    format!("endpoint/1|{provider}|{url}")
}

fn list(secrets: &SecretStore, name: &str) -> Vec<String> {
    secrets.get(name).ok().flatten().and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
}

/// Adds `id`; false if it was already there.
fn add(secrets: &SecretStore, name: &str, id: &str) -> Result<bool> {
    let mut items = list(secrets, name);
    if items.iter().any(|r| r == id) {
        return Ok(false);
    }
    items.push(id.to_string());
    secrets.set(name, &serde_json::to_string(&items)?)?;
    Ok(true)
}

pub fn revoked(secrets: &SecretStore) -> Vec<String> {
    list(secrets, REVOKED_NAME)
}

pub fn add_revoked(secrets: &SecretStore, id: &str) -> Result<()> {
    add(secrets, REVOKED_NAME, id).map(|_| ())
}

pub fn was_used(secrets: &SecretStore, id: &str) -> bool {
    list(secrets, USED_NAME).iter().any(|u| u == id)
}

/// Records the use before the action starts; false if it was already used.
pub fn mark_used(secrets: &SecretStore, id: &str) -> Result<bool> {
    add(secrets, USED_NAME, id)
}

/// Approved by the user in the MROS window, unchanged since, and not revoked.
pub fn approval_valid(secrets: &SecretStore, a: &Approval) -> bool {
    matches!(a.status.as_str(), "approved" | "consumed")
        && verify(secrets, &approval_payload(&a.id, &a.kind, &a.subject_sha256, a.max_usd), a.signature.as_deref())
        && !revoked(secrets).iter().any(|r| r == &a.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_bind_every_field_and_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let secrets = SecretStore::file(dir.path().join("s.json"));
        assert!(!verify(&secrets, "x", Some("00")), "no key, nothing verifies");
        ensure_key(&secrets).unwrap();
        let payload = approval_payload("appr_1", "compat-test", "abc", 0.01);
        let sig = sign(&secrets, &payload).unwrap();
        assert!(verify(&secrets, &payload, Some(&sig)));
        assert!(!verify(&secrets, &approval_payload("appr_1", "compat-test", "abc", 0.02), Some(&sig)), "a raised ceiling");
        assert!(!verify(&secrets, &approval_payload("appr_2", "compat-test", "abc", 0.01), Some(&sig)), "another approval");
        assert!(!verify(&secrets, &payload, Some("zz")) && !verify(&secrets, &payload, None));
        // Reserved names never look like variables, so they cannot be declared or listed.
        assert!(is_reserved(KEY_NAME) && is_reserved(REVOKED_NAME) && !crate::api::valid_env_key(KEY_NAME));
        add_revoked(&secrets, "appr_1").unwrap();
        assert_eq!(revoked(&secrets), vec!["appr_1".to_string()]);
        assert!(!was_used(&secrets, "appr_1"));
        assert!(mark_used(&secrets, "appr_1").unwrap());
        assert!(!mark_used(&secrets, "appr_1").unwrap(), "a second use is refused");
        assert!(was_used(&secrets, "appr_1") && is_reserved(USED_NAME));
    }
}
