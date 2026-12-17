//! The API token. 127.0.0.1 is reachable by every process and every user account on
//! the Mac, so loopback alone is not an authorization boundary: every `/api` request
//! must carry this token, which lives in an owner-only file in the data directory.
//! The desktop window receives it through an initialization script; `mros up` prints
//! it in a URL fragment, which browsers never send to a server.
//!
//! The file token is readable by anything running as the user, including the agents
//! MROS starts. So actions that spend money, change where a key is sent, or hand a
//! secret to a job also need the *presence* secret: random per server start, kept only
//! in memory, and given only to the desktop window and to the `mros up` URL.
use std::io::Write;

/// A fresh presence secret; never written to disk.
pub fn new_presence_secret() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// Reads the data directory's token, creating it (mode 0600) on first use.
pub fn load_or_create_token() -> std::io::Result<String> {
    let path = crate::paths::token_path();
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let existing = existing.trim();
        if existing.len() >= 32 && existing.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(existing.to_string());
        }
    }
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    file.write_all(token.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(token)
}

/// Compares in time independent of where the inputs first differ.
pub fn tokens_match(given: &str, expected: &str) -> bool {
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    #[test]
    fn token_comparison() {
        assert!(super::tokens_match("abc123", "abc123"));
        assert!(!super::tokens_match("abc124", "abc123"));
        assert!(!super::tokens_match("abc", "abc123"));
    }
}
