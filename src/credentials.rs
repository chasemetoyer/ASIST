//! I1.1a: credential-shaped values in what an agent sends MROS (`docs/I1-PLAN.md` § I1.1a).
//!
//! Every request carrying an agent's token is checked before its handler runs: its path and its
//! query, decoded, and its body, against MROS's built-in rules (`scan::scan`) and the
//! assignment's own secrets. A hit is refused, and the request is recorded only redacted: each
//! value replaced by `[redacted:credential:<rule>:<tag>]`, where the tag is 8 hex digits of a
//! keyed hash of the value (two refusals of one value can be told apart; the value can't be
//! recovered). The replay server applies the same check, in the same words.
use crate::scan;

/// What a request holds that MROS never sends or keeps: the rules its values matched, never the
/// values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    pub rules: Vec<String>,
}

impl Leak {
    pub fn rules(&self) -> String {
        self.rules.join(", ")
    }

    /// Why, in the words a refusal and its record use.
    pub fn reason(&self) -> String {
        format!("it looks like it holds a credential ({})", self.rules())
    }

    /// The refusal the agent reads.
    pub fn refusal(&self) -> String {
        format!("MROS takes no such request: {}. Nothing was sent or kept.", self.reason())
    }
}

/// The rule name for one of MROS's own secrets.
pub const MROS_SECRET: &str = "mros-secret";

/// The texts a credential could hide in: the path and query as sent, the path and each query
/// key and value decoded, and the body.
fn texts(path_and_query: &str, body: &[u8]) -> Vec<String> {
    let mut out = vec![path_and_query.to_string()];
    if let Ok(url) = reqwest::Url::parse(&format!("http://mros.invalid{path_and_query}")) {
        out.extend(url.path_segments().into_iter().flatten().map(decode));
        out.extend(url.query_pairs().flat_map(|(k, v)| [k.into_owned(), v.into_owned()]));
    }
    if !body.is_empty() {
        out.push(String::from_utf8_lossy(body).into_owned());
    }
    out
}

/// Percent-decoded (lossily), as a path segment is.
fn decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encoded only as far as a path or query needs, so a redaction's marker stays readable.
fn encode(text: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'[' | b']' | b':' | b'!' | b'$' | b'\'' | b'(' | b')' | b'*' | b',' | b';' | b'@' => out.push(b as char),
            b'/' if keep_slash => out.push('/'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Whether `secrets` (MROS's own, as `procs::redact` takes them) appear in `text`.
fn holds_secret(text: &str, secrets: &[(String, String)]) -> bool {
    !secrets.is_empty() && crate::procs::redact(text, secrets) != text
}

/// What `path_and_query` and `body` hold that MROS never sends or keeps, if anything.
pub fn leaks(path_and_query: &str, body: &[u8], secrets: &[(String, String)]) -> Option<Leak> {
    let mut rules: Vec<String> = vec![];
    for text in texts(path_and_query, body) {
        for f in scan::scan(&text, false) {
            if !rules.contains(&f.rule) {
                rules.push(f.rule);
            }
        }
        if holds_secret(&text, secrets) && !rules.iter().any(|r| r == MROS_SECRET) {
            rules.push(MROS_SECRET.into());
        }
    }
    (!rules.is_empty()).then_some(Leak { rules })
}

/// `text` with each credential-shaped value and each of MROS's secrets replaced by
/// `[redacted:credential:<rule>:<tag>]`.
fn redact_text(text: &str, secrets: &[(String, String)], tag: &dyn Fn(&str) -> String) -> String {
    let mut out = scan::redact_tagged(text, &scan::scan(text, false), tag);
    for (_, value) in secrets {
        if value.len() >= 8 && out.contains(value.as_str()) {
            out = out.replace(value.as_str(), &format!("[redacted:credential:{MROS_SECRET}:{}]", tag(value)));
        }
    }
    out
}

/// The request as MROS keeps it: its path segments and its query's keys and values, each decoded,
/// redacted and encoded again, and its body redacted. Nothing of a value survives but its tag.
pub fn redact_request(path_and_query: &str, body: &[u8], secrets: &[(String, String)], tag: &dyn Fn(&str) -> String) -> (String, Vec<u8>) {
    let path = match reqwest::Url::parse(&format!("http://mros.invalid{path_and_query}")) {
        Ok(url) => {
            let segments: Vec<String> = url.path_segments().into_iter().flatten().map(|s| encode(&redact_text(&decode(s), secrets, tag), false)).collect();
            let mut out = format!("/{}", segments.join("/"));
            if url.query().is_some() {
                let pairs: Vec<String> = url
                    .query_pairs()
                    .map(|(k, v)| format!("{}={}", encode(&redact_text(&k, secrets, tag), true), encode(&redact_text(&v, secrets, tag), true)))
                    .collect();
                out.push('?');
                out.push_str(&pairs.join("&"));
            }
            out
        }
        Err(_) => redact_text(path_and_query, secrets, tag),
    };
    // Whatever survived as it was sent (never expected): redacted too.
    let path = redact_text(&path, secrets, tag);
    let body = if body.is_empty() { vec![] } else { redact_text(&String::from_utf8_lossy(body), secrets, tag).into_bytes() };
    (path, body)
}

/// Every string in `v` redacted for output: credential-shaped values and MROS's own secrets
/// replaced by their rule and tag. Rows stored before I1.1a (and any agent text) are shown this
/// way; what is stored is never rewritten.
pub fn redact_out(state: &crate::server::Shared, v: &mut serde_json::Value) {
    let secrets = state.redaction();
    let tag = |x: &str| tag(&state.secrets, x);
    redact_strings(v, &secrets, &tag);
}

fn redact_strings(v: &mut serde_json::Value, secrets: &[(String, String)], tag: &dyn Fn(&str) -> String) {
    match v {
        serde_json::Value::String(s) => {
            let kept = redact_text(s, secrets, tag);
            if kept != *s {
                *s = kept;
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| redact_strings(x, secrets, tag)),
        serde_json::Value::Object(o) => o.values_mut().for_each(|x| redact_strings(x, secrets, tag)),
        _ => {}
    }
}

/// A value's tag: 8 hex digits of MROS's keyed hash of it, or "unkeyed" when MROS has no key.
pub fn tag(secrets: &crate::secrets::SecretStore, value: &str) -> String {
    crate::integrity::sign(secrets, &format!("redacted-value/1|{value}")).map(|s| s[..8].to_string()).unwrap_or_else(|_| "unkeyed".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built at run time, so no credential-shaped literal sits in this file.
    fn token() -> String {
        format!("ghp_{}", "Zq8Wn4Lp2Xr6Ty1Vb5Hc9Jm3".repeat(2).chars().take(36).collect::<String>())
    }
    // A stand-in for MROS's keyed hash: FNV-1a, so two values get two tags.
    fn tag_of(v: &str) -> String {
        format!("{:08x}", v.bytes().fold(2_166_136_261u32, |h, b| (h ^ b as u32).wrapping_mul(16_777_619)))
    }

    #[test]
    fn a_request_holds_a_credential_in_its_path_query_or_body() {
        let t = token();
        assert_eq!(leaks(&format!("/agent/v1/literature/discover?q=memory&field={t}"), b"", &[]).map(|l| l.rules), Some(vec!["github-token".to_string()]));
        assert!(leaks(&format!("/agent/v1/skills/{t}"), b"", &[]).is_some(), "a path segment");
        assert!(leaks(&format!("/agent/v1/literature/discover?q=see%20{}", t.replace('_', "%5F")), b"", &[]).is_some(), "an encoded value, decoded");
        assert!(leaks("/agent/v1/research/records", format!("{{\"claim\": \"x {t}\"}}").as_bytes(), &[]).is_some(), "the body");
        assert_eq!(leaks("/agent/v1/literature/discover?q=intrinsic%20motivation&field=reinforcement%20learning", b"{}", &[]), None);
        let mine = vec![("OPENALEX_KEY".to_string(), "abcdefghijkl0123".to_string())];
        assert_eq!(leaks("/agent/v1/literature/discover?q=abcdefghijkl0123", b"", &mine).map(|l| l.rules), Some(vec![MROS_SECRET.to_string()]));
        assert_eq!(leaks("/agent/v1/literature/discover?q=abcdefghijkl0123", b"", &[]), None, "not a credential's shape, and not MROS's");
    }

    #[test]
    fn output_redaction_reaches_every_string_and_keeps_the_rest() {
        let t = token();
        let mine = vec![("OPENALEX_KEY".to_string(), "abcdefghijkl0123".to_string())];
        let mut v = serde_json::json!({ "path": format!("/x?field={t}"), "nested": [ { "answer": format!("see {t}") }, "key abcdefghijkl0123" ], "n": 3, "plain": "ordinary words" });
        redact_strings(&mut v, &mine, &tag_of);
        let out = v.to_string();
        assert!(!out.contains(&t) && !out.contains("abcdefghijkl0123"), "{out}");
        assert!(out.contains("[redacted:credential:github-token:") && out.contains("[redacted:credential:mros-secret:"), "{out}");
        assert_eq!((v["n"].clone(), v["plain"].clone()), (serde_json::json!(3), serde_json::json!("ordinary words")));
    }

    #[test]
    fn a_tag_is_keyed_stable_and_tells_values_apart() {
        let dir = tempfile::tempdir().unwrap();
        let secrets = crate::secrets::SecretStore::file(dir.path().join("s.json"));
        assert_eq!(tag(&secrets, &token()), "unkeyed", "no key, no keyed tag");
        crate::integrity::ensure_key(&secrets).unwrap();
        let (a, b) = (tag(&secrets, &token()), tag(&secrets, &token().replace('Z', "Y")));
        assert!(a.len() == 8 && a.chars().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert_eq!(a, tag(&secrets, &token()), "one value, one tag");
        assert_ne!(a, b, "two values, two tags");
        let other = crate::secrets::SecretStore::file(dir.path().join("t.json"));
        crate::integrity::ensure_key(&other).unwrap();
        assert_ne!(a, tag(&other, &token()), "keyed: another key, another tag");
    }

    #[test]
    fn a_kept_request_holds_no_value_and_tells_two_values_apart() {
        let (t, u) = (token(), token().replace('Z', "Y"));
        let (path, body) = redact_request(&format!("/agent/v1/skills/{t}?file={u}&q=ok%20words"), format!("a {t} b").as_bytes(), &[], &tag_of);
        for kept in [path.as_str(), std::str::from_utf8(&body).unwrap()] {
            assert!(!kept.contains(&t) && !kept.contains(&u), "{kept}");
            assert!(kept.contains("redacted:credential:github-token:"), "{kept}");
        }
        assert!(path.contains(&tag_of(&t)) && path.contains(&tag_of(&u)) && tag_of(&t) != tag_of(&u), "{path}");
        assert!(path.contains("q=ok%20words") && path.starts_with("/agent/v1/skills/[redacted:credential:github-token:"), "the rest kept: {path}");
        let mine = vec![("OPENALEX_KEY".to_string(), "abcdefghijkl0123".to_string())];
        let (p, b) = redact_request("/x?q=abcdefghijkl0123", b"key abcdefghijkl0123", &mine, &tag_of);
        assert!(!p.contains("abcdefghijkl0123") && p.contains("[redacted:credential:mros-secret:"), "{p}");
        assert!(!String::from_utf8_lossy(&b).contains("abcdefghijkl0123"), "MROS's own secret, in the body too");
        let leak = leaks(&format!("/x?f={t}"), b"", &[]).unwrap();
        assert_eq!(leak.refusal(), "MROS takes no such request: it looks like it holds a credential (github-token). Nothing was sent or kept.");
        assert!(!leak.refusal().contains(&t));
    }
}
