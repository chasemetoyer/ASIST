//! The credential scan (S2.1): what an agent hands MROS is checked for credentials before
//! MROS stores it or could send it anywhere.
//!
//! - **Built-in rules,** always: well-known formats matched by prefix, alphabet and length
//!   (cloud and model-provider keys, Git hosting tokens, chat tokens, private keys, JWTs and
//!   MROS's own tokens). Fast, so it also runs on every event an agent's runtime streams.
//! - **gitleaks,** when it is installed: its own rules, run on a report and on each kept
//!   artifact, with no configuration of a project's (it runs in an empty folder with a
//!   cleared environment). A failure or a missing gitleaks leaves the built-in rules.
//! - **What it does with a finding:** text MROS stores (a report, an event) has the value
//!   replaced by `[redacted:credential:<rule>]`; an artifact is kept as the agent wrote it
//!   but flagged, with its rules and lines, and nothing MROS does sends a flagged artifact
//!   anywhere. A finding's value is held in memory only, to redact it, and never recorded.
use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: String,
    pub line: usize,
    /// The matched text: only to redact it, never stored.
    secret: String,
}

struct Rule {
    id: &'static str,
    prefixes: &'static [&'static str],
    /// The alphabet after the prefix.
    chars: fn(u8) -> bool,
    /// Lengths of what follows the prefix.
    min: usize,
    max: usize,
}

fn alnum(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}
fn upper_alnum(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit()
}
fn token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}
fn slack(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-'
}
fn hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

const RULES: &[Rule] = &[
    Rule { id: "aws-access-key", prefixes: &["AKIA", "ASIA", "ABIA", "ACCA"], chars: upper_alnum, min: 16, max: 16 },
    Rule { id: "github-token", prefixes: &["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], chars: alnum, min: 36, max: 255 },
    Rule { id: "github-fine-grained-token", prefixes: &["github_pat_"], chars: token, min: 60, max: 255 },
    Rule { id: "gitlab-token", prefixes: &["glpat-"], chars: token, min: 20, max: 64 },
    Rule { id: "anthropic-key", prefixes: &["sk-ant-"], chars: token, min: 40, max: 400 },
    Rule { id: "openai-key", prefixes: &["sk-proj-", "sk-svcacct-", "sk-admin-"], chars: token, min: 40, max: 400 },
    Rule { id: "slack-token", prefixes: &["xoxb-", "xoxp-", "xoxa-", "xoxr-", "xoxs-", "xoxe-"], chars: slack, min: 20, max: 255 },
    Rule { id: "google-api-key", prefixes: &["AIza"], chars: token, min: 35, max: 35 },
    Rule { id: "stripe-key", prefixes: &["sk_live_", "rk_live_"], chars: alnum, min: 20, max: 255 },
    Rule { id: "huggingface-token", prefixes: &["hf_"], chars: alnum, min: 30, max: 64 },
    Rule { id: "mros-token", prefixes: &["mros_gw_", "mros_ag_", "mros_ev_"], chars: hex, min: 32, max: 128 },
];

/// Whether `text[i]` starts a word: a token isn't a match inside a longer word.
fn word_start(text: &[u8], i: usize) -> bool {
    i == 0 || !(text[i - 1].is_ascii_alphanumeric() || text[i - 1] == b'_' || text[i - 1] == b'-')
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at].bytes().filter(|b| *b == b'\n').count() + 1
}

/// The built-in rules' findings.
pub fn builtin(text: &str) -> Vec<Finding> {
    let bytes = text.as_bytes();
    let mut found = vec![];
    for rule in RULES {
        for prefix in rule.prefixes {
            let mut from = 0;
            while let Some(off) = text[from..].find(prefix) {
                let start = from + off;
                let body = start + prefix.len();
                let end = body + bytes[body..].iter().take_while(|b| (rule.chars)(**b)).count();
                let n = end - body;
                let ends_word = end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
                if word_start(bytes, start) && (rule.min..=rule.max).contains(&n) && ends_word {
                    found.push(Finding { rule: rule.id.into(), line: line_of(text, start), secret: text[start..end].to_string() });
                }
                from = body;
            }
        }
    }
    // Private keys: the whole block.
    let mut from = 0;
    while let Some(off) = text[from..].find("-----BEGIN ") {
        let start = from + off;
        let header_end = text[start..].find("-----\n").or_else(|| text[start..].find("-----\r\n")).map(|e| start + e);
        match header_end {
            Some(h) if text[start..h].ends_with("PRIVATE KEY") => {
                let end = text[h..].find("-----END ").and_then(|e| text[h + e..].find("PRIVATE KEY-----").map(|f| h + e + f + "PRIVATE KEY-----".len())).unwrap_or(text.len());
                found.push(Finding { rule: "private-key".into(), line: line_of(text, start), secret: text[start..end].to_string() });
                from = end;
            }
            _ => from = start + 11,
        }
    }
    // JWTs: three base64url segments, the first two starting as JSON objects do.
    let mut from = 0;
    while let Some(off) = text[from..].find("eyJ") {
        let start = from + off;
        let end = start + bytes[start..].iter().take_while(|b| token(**b) || **b == b'.').count();
        let candidate = &text[start..end];
        let parts: Vec<&str> = candidate.split('.').collect();
        if word_start(bytes, start) && parts.len() == 3 && parts[1].starts_with("eyJ") && parts.iter().all(|p| p.len() >= 8) && candidate.len() >= 40 {
            found.push(Finding { rule: "jwt".into(), line: line_of(text, start), secret: candidate.to_string() });
        }
        from = start + 3;
    }
    found
}

fn gitleaks_binary() -> Option<std::path::PathBuf> {
    ["/opt/homebrew/bin/gitleaks", "/usr/local/bin/gitleaks"].iter().map(std::path::PathBuf::from).find(|p| p.is_file()).or_else(|| {
        std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("gitleaks")).find(|c| c.is_file()))
    })
}

/// gitleaks' findings, or `None` when it isn't installed or didn't answer within its time.
pub fn gitleaks(text: &str) -> Option<Vec<Finding>> {
    let bin = gitleaks_binary()?;
    let quiet = std::env::temp_dir();
    let mut child = Command::new(bin)
        .args(["stdin", "--report-format", "json", "--report-path", "-", "--no-banner", "--log-level", "error", "--exit-code", "0"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .current_dir(&quiet)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    {
        let mut stdin = child.stdin.take()?;
        let _ = stdin.write_all(text.as_bytes());
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    let report: Value = serde_json::from_str(out.trim()).ok()?;
    Some(
        report
            .as_array()?
            .iter()
            .filter_map(|f| {
                let secret = f["Secret"].as_str().filter(|s| s.len() >= 8)?.to_string();
                Some(Finding { rule: format!("gitleaks:{}", f["RuleID"].as_str().unwrap_or("unknown")), line: f["StartLine"].as_u64().unwrap_or(0) as usize, secret })
            })
            .collect(),
    )
}

/// Both scans' findings (gitleaks only when `deep`), each value once, longest first.
pub fn scan(text: &str, deep: bool) -> Vec<Finding> {
    let mut all = builtin(text);
    if deep {
        all.extend(gitleaks(text).unwrap_or_default());
    }
    all.sort_by(|a, b| b.secret.len().cmp(&a.secret.len()).then(a.line.cmp(&b.line)));
    let mut seen = std::collections::BTreeSet::new();
    all.retain(|f| seen.insert(f.secret.clone()));
    all
}

/// `text` with every finding's value replaced by `[redacted:credential:<rule>]`.
pub fn redact(text: &str, findings: &[Finding]) -> String {
    let mut out = text.to_string();
    for f in findings {
        out = out.replace(&f.secret, &format!("[redacted:credential:{}]", f.rule));
    }
    out
}

/// `text` with every finding's value replaced by `[redacted:credential:<rule>:<tag>]`, the tag a
/// keyed hash of the value (I1.1a): two values told apart, neither kept.
pub fn redact_tagged(text: &str, findings: &[Finding], tag: &dyn Fn(&str) -> String) -> String {
    let mut out = text.to_string();
    for f in findings {
        out = out.replace(&f.secret, &format!("[redacted:credential:{}:{}]", f.rule, tag(&f.secret)));
    }
    out
}

/// Scans every string in `v`, redacting in place; returns each finding's rule and line.
pub fn scan_value(v: &mut Value, deep: bool) -> Vec<(String, usize)> {
    let mut texts = vec![];
    collect(v, &mut texts);
    let findings = scan(&texts.join("\n"), deep);
    if !findings.is_empty() {
        redact_in(v, &findings);
    }
    findings.into_iter().map(|f| (f.rule, f.line)).collect()
}

fn collect(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| collect(x, out)),
        Value::Object(o) => o.values().for_each(|x| collect(x, out)),
        _ => {}
    }
}

fn redact_in(v: &mut Value, findings: &[Finding]) {
    match v {
        Value::String(s) => *s = redact(s, findings),
        Value::Array(a) => a.iter_mut().for_each(|x| redact_in(x, findings)),
        Value::Object(o) => o.values_mut().for_each(|x| redact_in(x, findings)),
        _ => {}
    }
}

/// A kept artifact's findings: its rules and lines (never its values). Binary files and
/// files over 2 MB are not read.
pub fn scan_file(path: &std::path::Path) -> Vec<(String, usize)> {
    let Ok(meta) = std::fs::metadata(path) else { return vec![] };
    if meta.len() > 2 * 1024 * 1024 {
        return vec![];
    }
    let Ok(bytes) = std::fs::read(path) else { return vec![] };
    if bytes.iter().take(8_000).any(|b| *b == 0) {
        return vec![];
    }
    scan(&String::from_utf8_lossy(&bytes), true).into_iter().map(|f| (f.rule, f.line)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built from parts, so this file holds no credential-shaped literal.
    fn fake(prefix: &str, body: &str, n: usize) -> String {
        format!("{prefix}{}", body.repeat(n / body.len() + 1).chars().take(n).collect::<String>())
    }

    #[test]
    fn well_known_formats_are_found_and_redacted() {
        let aws = fake("AKIA", "Q7W3E5R2T6Y8U1I4", 16);
        let gh = fake("ghp_", "aB3dE5gH7jK9mN1pQ3sT5vX7z", 36);
        let ant = fake("sk-ant-", "api03_aB3-dE5gH7", 60);
        let slack = fake("xoxb-", "1234-abcd-", 30);
        let key = format!("-----BEGIN {}PRIVATE KEY-----\nMIIEvQ\n-----END {}PRIVATE KEY-----", "RSA ", "RSA ");
        let jwt = format!("{}.{}.{}", fake("eyJ", "hbGciOiJIUzI1NiJ9", 20), fake("eyJ", "zdWIiOiIxMjM0In0", 24), "dBjftJeZ4CVPmB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        let text = format!("aws {aws}\ngithub {gh}\nclaude {ant}\nslack {slack}\n{key}\ntoken {jwt}\n");
        let found = builtin(&text);
        let rules: Vec<&str> = found.iter().map(|f| f.rule.as_str()).collect();
        for r in ["aws-access-key", "github-token", "anthropic-key", "slack-token", "private-key", "jwt"] {
            assert!(rules.contains(&r), "{r} not found in {rules:?}");
        }
        assert_eq!(found.iter().find(|f| f.rule == "github-token").unwrap().line, 2);
        let clean = redact(&text, &found);
        for secret in [&aws, &gh, &ant, &slack, &jwt] {
            assert!(!clean.contains(secret.as_str()), "{clean}");
        }
        assert!(clean.contains("[redacted:credential:aws-access-key]") && !clean.contains("MIIEvQ"));
    }

    #[test]
    fn ordinary_text_is_not_a_credential() {
        let text = "sha256 3c4303323d26dbced8821cf07cb3aac435c1bc80377e7e45a49195d18ea03ee1, run ASIA-pacific, the risk-assessment, AKIA, ghp_short, sk-ant-short, mros_gw_ and xoxb- alone; MASKIAQ7W3E5R2T6Y8U1I4X";
        assert!(builtin(text).is_empty(), "{:?}", builtin(text));
    }

    #[test]
    fn a_report_is_scanned_and_redacted_in_place() {
        let gh = fake("ghp_", "aB3dE5gH7jK9mN1pQ3sT5vX7z", 36);
        let mut r = serde_json::json!({ "summary": format!("found {gh} in config"), "followUps": [ { "title": "ok" } ] });
        let found = scan_value(&mut r, false);
        assert_eq!(found.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>(), ["github-token"]);
        assert_eq!(r["summary"], "found [redacted:credential:github-token] in config");
    }

    #[test]
    fn gitleaks_finds_what_it_knows_when_installed() {
        if gitleaks_binary().is_none() {
            return;
        }
        let gh = fake("ghp_", "aB3dE5gH7jK9mN1pQ3sT5vX7z", 36);
        let found = gitleaks(&format!("export GITHUB_TOKEN={gh}\n")).expect("gitleaks answered");
        assert!(found.iter().any(|f| f.rule.starts_with("gitleaks:") && f.secret.contains(&gh[4..20])), "{found:?}");
        assert!(gitleaks("nothing to see here\n").unwrap().is_empty());
    }
}
