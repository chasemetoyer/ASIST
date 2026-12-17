//! Approvals: the user's explicit yes, with a dollar ceiling, before anything costs money.
//!
//! Anyone holding the API token may *request* an approval: an agent, a script, the
//! page. Granting needs presence (see `auth`), and the decision is signed (see
//! `integrity`), so an approval made by editing the database does not verify. Each
//! approval names exactly what it covers (its subject, hashed canonically), is used
//! once, and its ceiling is enforced by the gateway for every call made under it.
use serde_json::Value;

/// A pending approval lapses after a day.
pub const PENDING_TTL_MS: i64 = 24 * 60 * 60 * 1000;

/// JSON with object keys sorted at every level, so equal subjects hash equally
/// whatever order their fields were written in.
pub fn canonical(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

/// [`canonical`] into one buffer (I1.3a: every judgment's signature check hashes three values
/// this way). Byte for byte the form it always had: stored signatures depend on it.
fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String((*k).clone()).to_string());
                out.push(':');
                write_canonical(&map[*k], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(x, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

#[cfg(test)]
mod canonical_tests {
    use super::*;
    use serde_json::json;

    /// The form before I1.3a's rewrite, kept to prove the new one is byte for byte the same.
    fn before(value: &Value) -> String {
        match value {
            Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                let fields: Vec<String> = keys.iter().map(|k| format!("{}:{}", Value::String((*k).clone()), before(&map[*k]))).collect();
                format!("{{{}}}", fields.join(","))
            }
            Value::Array(items) => format!("[{}]", items.iter().map(before).collect::<Vec<_>>().join(",")),
            other => other.to_string(),
        }
    }

    #[test]
    fn the_canonical_form_is_unchanged() {
        let cases = [
            json!(null), json!(true), json!(1.5), json!(-3), json!("a \"quoted\" \\ value\n"), json!([]), json!({}),
            json!({ "z": 1, "a": [1, { "b": null, "a": "x" }], "m": { "é": "ü", "": [] } }),
            json!([{ "k": [[], {}, [{ "q": 1e-7 }]] }, "tab\t", 12345678901234567u64]),
        ];
        for v in &cases {
            assert_eq!(canonical(v), before(v), "{v}");
        }
    }
}

pub fn subject_sha(subject: &Value) -> String {
    crate::gateway::sha256_hex(canonical(subject).as_bytes())
}

/// Uses an approval once, for exactly this action, and only if its decision verifies:
/// an approval flipped to `approved` in the database, or with a raised ceiling, is refused.
/// The use is recorded in the secret store before the action starts (and the action is
/// refused if that fails), so a used approval reset to `approved` in the database cannot
/// run a second time.
pub fn consume(state: &crate::server::Shared, id: &str, kind: &str, subject_sha256: &str) -> anyhow::Result<crate::store::Approval> {
    let approval = state.store.get_approval(id)?.ok_or_else(|| anyhow::anyhow!("approval {id} not found"))?;
    let usable = approval.status == "approved" && approval.kind == kind && approval.subject_sha256 == subject_sha256;
    if !usable {
        // Not usable for this action: the store explains why, and nothing changes.
        return state.store.consume_approval(id, kind, subject_sha256);
    }
    if !crate::integrity::approval_valid(&state.secrets, &approval) {
        anyhow::bail!("approval {id} does not verify: it was changed outside MROS or revoked; request a new one");
    }
    if crate::integrity::was_used(&state.secrets, id) || !crate::integrity::mark_used(&state.secrets, id)? {
        anyhow::bail!("approval {id} was already used; request a new one");
    }
    state.store.consume_approval(id, kind, subject_sha256)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A signed record's hash must survive the store: its JSON written as text, read back and
    /// hashed again. A float's shortest text reads back to the very same number only when parsing is
    /// exact (`serde_json`'s `float_roundtrip`); R2.0c's sibling, Wonder's calibration (an accuracy
    /// of 83/92), read back one unit off in its last digit and failed its signature.
    #[test]
    fn a_hash_survives_its_json_written_and_read_back_floats_included() {
        let v = json!({ "accuracy": 83.0_f64 / 92.0, "d": 0.37_f64 / 0.0225_f64.sqrt(), "perRunUsd": 1.1_f64 * 3.0, "small": 0.04, "whole": 2.0, "count": 9 });
        let back: serde_json::Value = serde_json::from_str(&v.to_string()).unwrap();
        assert_eq!(back["accuracy"].as_f64(), Some(83.0 / 92.0), "{back}");
        assert_eq!(subject_sha(&back), subject_sha(&v), "{v} read back as {back}");
    }

    #[test]
    fn subjects_hash_independently_of_field_order() {
        let a: Value = serde_json::from_str(r#"{"b":1,"a":{"y":[1,2],"x":"q"}}"#).unwrap();
        let b = json!({ "a": { "x": "q", "y": [1, 2] }, "b": 1 });
        assert_eq!(subject_sha(&a), subject_sha(&b));
        assert_ne!(subject_sha(&a), subject_sha(&json!({ "a": { "x": "q", "y": [2, 1] }, "b": 1 })));
    }
}
