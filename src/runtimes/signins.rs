//! Sign-ins MROS holds for runtimes.
//!
//! Claude Code's is a `claude setup-token` token you create (your decision, 2026-11-03),
//! so its sandbox needs neither your Keychain nor your home. MROS keeps it in its own
//! secret store under a reserved name: never listed with your variables, never given to
//! runs, and redacted from every log. It reaches Claude Code only on a file descriptor
//! (`CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR`), never in an environment the agent's own
//! commands would inherit.
use crate::secrets::SecretStore;
use anyhow::{bail, Result};
use serde_json::{json, Value};

/// The secret store's entry for Claude Code's setup token.
pub const CLAUDE_TOKEN: &str = "__mros_runtime_claude_setup_token";

/// The token as pasted, trimmed, if it looks like a whole setup token.
pub fn check_claude_token(value: &str) -> Result<String> {
    let v = value.trim();
    if !v.starts_with("sk-ant-oat01-") {
        bail!("a setup token starts with sk-ant-oat01-: run `claude setup-token` in Terminal and paste the token it prints");
    }
    if v.len() < 40 || v.len() > 400 || !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        bail!("that doesn't look like a whole setup token: paste the full line `claude setup-token` printed");
    }
    Ok(v.to_string())
}

/// Which sign-ins are stored (never their values). Codex's is a sign-in of its own in
/// MROS's Codex home, made with `codex login`; MROS reports only whether it exists.
pub fn view(secrets: &SecretStore) -> Value {
    let claude = match secrets.get(CLAUDE_TOKEN) {
        // Its length and the first 8 characters of its SHA-256, so you can check what was
        // stored against the token you have (`shasum -a 256`), without either being shown.
        Ok(Some(token)) => json!({ "method": "setup-token", "set": true, "length": token.chars().count(), "fingerprint": crate::gateway::sha256_hex(token.as_bytes())[..8].to_string() }),
        Ok(None) => json!({ "method": "setup-token", "set": false }),
        Err(e) => json!({ "method": "setup-token", "set": null, "error": format!("{e:#}") }),
    };
    let codex = json!({ "method": "own-login", "set": super::codex::master_home().join("auth.json").is_file(), "command": super::codex::login_command() });
    json!({ "claude": claude, "codex": codex })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_setup_token_is_accepted() {
        let good = format!("sk-ant-oat01-{}", "a1B2_c3-".repeat(10));
        assert_eq!(check_claude_token(&format!("  {good}\n")).unwrap(), good);
        for bad in ["", "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789", "sk-ant-oat01-short", &format!("{good} extra"), &format!("{good}\"")] {
            assert!(check_claude_token(bad).is_err(), "{bad:?} accepted");
        }
        assert!(crate::integrity::is_reserved(CLAUDE_TOKEN), "never listed with your variables");
    }
}
