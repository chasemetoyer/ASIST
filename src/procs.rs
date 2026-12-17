//! Process groups and secret redaction shared by runs, agent turns and the API.
//!
//! Every run and agent turn is the leader of its own process group, so stopping it
//! stops everything it started (a `python3` under `sh`, an agent's tool processes).
use std::time::{Duration, Instant};

/// True if `pid` exists (it may belong to another user; callers check identity).
pub fn alive(pid: i64) -> bool {
    let Ok(pid) = i32::try_from(pid) else { return false };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 only checks for existence and permission.
    let ret = unsafe { libc::kill(pid, 0) };
    ret == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// True if any process in the group `pgid` exists.
pub fn group_alive(pgid: i64) -> bool {
    let Ok(pgid) = i32::try_from(pgid) else { return false };
    // SAFETY: as above, for the whole group.
    pgid > 0 && unsafe { libc::kill(-pgid, 0) } == 0
}

/// The process start time as `ps` reports it. Stored at spawn, it lets a later
/// MROS tell its run from an unrelated process that reused the PID.
pub fn start_signature(pid: i64) -> Option<String> {
    let out = std::process::Command::new("/bin/ps").args(["-o", "lstart=", "-p", &pid.to_string()]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// The recorded process is still running and is the same process (not a reused PID).
pub fn is_same_process(pid: Option<i64>, signature: Option<&str>) -> bool {
    match (pid, signature) {
        (Some(pid), Some(signature)) => alive(pid) && start_signature(pid).as_deref() == Some(signature),
        _ => false,
    }
}

fn signal_group(pgid: i64, signal: i32) {
    if let Ok(pgid) = i32::try_from(pgid) {
        if pgid > 0 {
            // SAFETY: a negative pid addresses the process group led by `pgid`.
            unsafe { libc::kill(-pgid, signal) };
        }
    }
}

/// SIGTERM the group, then SIGKILL whatever is left after `grace`.
pub async fn stop_group(pgid: i64, grace: Duration) {
    signal_group(pgid, libc::SIGTERM);
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline && group_alive(pgid) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if group_alive(pgid) {
        signal_group(pgid, libc::SIGKILL);
    }
}

/// Blocking form for shutdown paths that run outside the async runtime.
pub fn stop_group_blocking(pgid: i64, grace: Duration) {
    signal_group(pgid, libc::SIGTERM);
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline && group_alive(pgid) {
        std::thread::sleep(Duration::from_millis(50));
    }
    if group_alive(pgid) {
        signal_group(pgid, libc::SIGKILL);
    }
}

/// Values shorter than this are not redacted: they would match ordinary text.
const MIN_SECRET_LEN: usize = 8;

/// Replaces every stored secret value in `text` with `[redacted:KEY]`.
pub fn redact(text: &str, secrets: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (key, value) in secrets {
        if value.len() >= MIN_SECRET_LEN && out.contains(value.as_str()) {
            out = out.replace(value.as_str(), &format!("[redacted:{key}]"));
        }
    }
    out
}

/// The same in every string of a JSON value.
pub fn redact_value(v: &mut serde_json::Value, secrets: &[(String, String)]) {
    match v {
        serde_json::Value::String(s) => *s = redact(s, secrets),
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| redact_value(x, secrets)),
        serde_json::Value::Object(o) => o.values_mut().for_each(|x| redact_value(x, secrets)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_is_redacted_string_by_string() {
        let secrets = vec![("MROS_AGENT_TOKEN".to_string(), "mros_ag_0123456789abcdef".to_string())];
        let mut r = serde_json::json!({ "summary": "it is mros_ag_0123456789abcdef", "followUps": [ { "title": "x mros_ag_0123456789abcdef" } ], "n": 3 });
        redact_value(&mut r, &secrets);
        assert_eq!(r, serde_json::json!({ "summary": "it is [redacted:MROS_AGENT_TOKEN]", "followUps": [ { "title": "x [redacted:MROS_AGENT_TOKEN]" } ], "n": 3 }));
    }

    #[test]
    fn redaction_replaces_long_values_only() {
        let secrets = vec![("API_KEY".to_string(), "fake-value-for-tests".to_string()), ("PIN".to_string(), "1234".to_string())];
        assert_eq!(redact("got fake-value-for-tests and 1234", &secrets), "got [redacted:API_KEY] and 1234");
    }

    #[test]
    fn a_dead_or_reused_pid_is_not_our_process() {
        let me = std::process::id() as i64;
        let signature = start_signature(me);
        assert!(signature.is_some());
        assert!(is_same_process(Some(me), signature.as_deref()));
        assert!(!is_same_process(Some(me), Some("Thu Jan  1 00:00:00 1970")), "a different start time means a reused PID");
        assert!(!is_same_process(None, signature.as_deref()));
        assert!(!alive(-1) && !alive(0));
    }
}
