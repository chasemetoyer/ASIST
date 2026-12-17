//! R2.10: what an assignment's agent did, as you read it in the window: each request it made of
//! MROS, in plain words, from MROS's own signed record of its turn (`turn_observations`).
//!
//! It reads only what MROS recorded: each request's path (what was asked), its status, and, for
//! one that didn't succeed, the start of MROS's answer (why). It shows a record's kind and id,
//! never its text: what the agent wrote is shown where it is kept, in the Research view, at its
//! three levels of evidence.

use crate::server::Shared;
use anyhow::Result;
use serde_json::{json, Value};

/// An assignment's requests, oldest first.
pub fn of(state: &Shared, assignment_id: &str) -> Result<Value> {
    let blobs = crate::snapshots::blobs();
    let answer = |sha: &str| blobs.get(sha).unwrap_or_default();
    let observations = crate::snapshots::observations_of(state, assignment_id, false)?;
    let items: Vec<Value> = observations.iter().map(|o| item(o, &answer)).collect();
    Ok(json!({ "assignment": assignment_id, "items": items, "lost": crate::snapshots::lost(assignment_id) }))
}

/// One request, in words: what it was, its detail, and why it didn't succeed.
pub fn item(o: &Value, answer: &dyn Fn(&str) -> Vec<u8>) -> Value {
    let status = o["status"].as_u64().unwrap_or(0);
    let ok = (200..300).contains(&status);
    let (what, detail) = describe(o, answer);
    let why = (!ok).then(|| first_words(&answer(o["answerSha256"].as_str().unwrap_or_default()), 300));
    json!({ "seq": o["seq"], "at": o["at"], "what": what, "detail": detail, "status": status, "ok": ok, "why": why })
}

/// The start of an answer, on one line.
fn first_words(body: &[u8], most: usize) -> String {
    let text = String::from_utf8_lossy(body);
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > most {
        format!("{}…", line.chars().take(most).collect::<String>())
    } else {
        line
    }
}

/// Where a search went, by its strategy.
fn searched(strategy: &str) -> &'static str {
    match strategy {
        "openalex" => "OpenAlex",
        "arxiv" => "arXiv's papers, through OpenAlex",
        "biorxiv" => "bioRxiv, through OpenAlex",
        "pubmed" => "PubMed",
        "keyword" => "alphaXiv, by keyword",
        "embedding" => "alphaXiv, by meaning",
        _ => "a service",
    }
}

fn describe(o: &Value, answer: &dyn Fn(&str) -> Vec<u8>) -> (&'static str, String) {
    let path = o["path"].as_str().unwrap_or_default();
    let method = o["method"].as_str().unwrap_or_default();
    let url = reqwest::Url::parse(&format!("http://mros.invalid{path}")).ok();
    let param = |k: &str| url.as_ref().and_then(|u| u.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.to_string()));
    let route = url.as_ref().map(|u| u.path().to_string()).unwrap_or_default();
    if let Some(c) = crate::research_check::call_of(o, None, answer) {
        let paper = || c.paper.clone().or_else(|| param("id")).unwrap_or_default();
        return match c.what {
            "search" => {
                let mut d = format!("{}: “{}”", searched(c.strategy.as_deref().unwrap_or_default()), c.query.clone().unwrap_or_default());
                if let Some(f) = &c.field {
                    d.push_str(&format!(" · field {f}"));
                }
                if let Some(v) = &c.venue {
                    d.push_str(&format!(" · venue {v}"));
                }
                if c.answered {
                    d.push_str(&format!(" · {} found", c.hits));
                }
                ("search", d)
            }
            "chase" => {
                let kind = match c.chase.as_deref() {
                    Some("refs") => "the references of",
                    Some("cited-by") => "the works citing",
                    Some("related") => "the works related to",
                    _ => "the citations of",
                };
                ("citations", format!("{kind} {}", paper()))
            }
            _ => {
                let how = match (c.full, c.got_full, param("section")) {
                    (true, true, Some(n)) => format!(" · in full, section {n}"),
                    (true, true, None) => " · in full".to_string(),
                    (true, false, _) if c.answered => " · its full text asked for; not given in full".to_string(),
                    (true, false, _) => " · its full text".to_string(),
                    _ => " · its abstract".to_string(),
                };
                ("read", format!("{}{how}", paper()))
            }
        };
    }
    let written = || serde_json::from_slice::<Value>(&answer(o["answerSha256"].as_str().unwrap_or_default())).ok().and_then(|a| a["id"].as_str().or(a["record"]["id"].as_str()).map(String::from));
    match (method, route.as_str()) {
        ("POST", "/agent/v1/research/records") => ("record", format!("wrote a research record{}", written().map(|i| format!(" ({i})")).unwrap_or_default())),
        ("POST", r) if r.starts_with("/agent/v1/research/records/") && r.ends_with("/revise") => ("record", format!("revised {}", r.trim_start_matches("/agent/v1/research/records/").trim_end_matches("/revise"))),
        ("POST", r) if r.starts_with("/agent/v1/research/records/") && r.ends_with("/withdraw") => ("record", format!("withdrew {}", r.trim_start_matches("/agent/v1/research/records/").trim_end_matches("/withdraw"))),
        ("GET", "/agent/v1/research/records") => ("records", "read the objective's research records".to_string()),
        ("GET", "/agent/v1/guide") => ("guide", "read MROS's guide".to_string()),
        ("GET", r) if r.starts_with("/agent/v1/skills") => ("skills", "read its skills".to_string()),
        (_, r) if r.starts_with("/agent/v1/experiments") || r == "/agent/v1/wait" || r == "/agent/v1/runs" || r.starts_with("/agent/v1/runs/") || r == "/agent/v1/metrics" => ("experiment", format!("{method} {r}")),
        (_, r) => ("other", format!("{method} {r}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each request in words, with why one failed, from MROS's record of it alone.
    #[test]
    fn an_agents_requests_read_as_what_it_did() {
        let answers = |sha: &str| -> Vec<u8> {
            match sha {
                "hits" => br#"{"results": [ { "id": "W1" }, { "id": "W2" } ]}"#.to_vec(),
                "spent" => b"OpenAlex's allowance for MROS is spent for today: it resets at 00:00 UTC.".to_vec(),
                "full" => b"Untrusted text from arXiv full text of arXiv:1810.02274".to_vec(),
                "record" => br#"{"id": "rr_7"}"#.to_vec(),
                _ => vec![],
            }
        };
        let o = |method: &str, path: &str, status: u64, sha: &str| json!({ "seq": 1, "at": 5, "method": method, "path": path, "status": status, "answerSha256": sha });
        let search = item(&o("GET", "/agent/v1/literature/discover?strategy=arxiv&q=noisy+TV&field=reinforcement+learning&venue=NeurIPS", 200, "hits"), &answers);
        assert_eq!((search["what"].as_str(), search["ok"].as_bool()), (Some("search"), Some(true)));
        assert_eq!(search["detail"], "arXiv's papers, through OpenAlex: “noisy TV” · field reinforcement learning · venue NeurIPS · 2 found");
        let spent = item(&o("GET", "/agent/v1/literature/graph?id=arxiv%3A1808.04355&kind=cited-by", 503, "spent"), &answers);
        assert_eq!((spent["what"].as_str(), spent["detail"].as_str(), spent["ok"].as_bool()), (Some("citations"), Some("the works citing arxiv:1808.04355"), Some(false)));
        assert!(spent["why"].as_str().unwrap().starts_with("OpenAlex's allowance for MROS is spent"), "{spent}");
        let read = item(&o("GET", "/agent/v1/literature/paper?id=1810.02274&full=1&section=3", 200, "full"), &answers);
        assert_eq!(read["detail"], "arxiv:1810.02274 · in full, section 3");
        assert!(read["why"].is_null());
        let wrote = item(&o("POST", "/agent/v1/research/records", 200, "record"), &answers);
        assert_eq!((wrote["what"].as_str(), wrote["detail"].as_str()), (Some("record"), Some("wrote a research record (rr_7)")));
        assert_eq!(item(&o("POST", "/agent/v1/research/records/rr_7/revise", 200, ""), &answers)["detail"], "revised rr_7");
        assert_eq!(item(&o("GET", "/agent/v1/guide", 200, ""), &answers)["detail"], "read MROS's guide");
        assert_eq!(first_words(&"word ".repeat(100).into_bytes(), 20).chars().count(), 21, "cut, with its ellipsis");
    }
}
