//! I1.1a: the read-only scan of what MROS stored before its request check (`docs/I1-PLAN.md`
//! § I1.1a). It reports counts, rules and row ids, and never a value: not on stdout, in an error,
//! or in any file. It opens your store read-only, each backup with `immutable=1`, and reads the
//! stored request and answer bodies as files. It writes nothing.
//!
//! It checks MROS's built-in credential rules only. MROS's own secrets aren't checked here: this
//! scan reads no Keychain item. The app's output redaction covers those.
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// How many row ids a surface lists, at most.
const IDS: usize = 50;

#[derive(Default)]
struct Count {
    rows: usize,
    by_rule: BTreeMap<String, usize>,
    ids: Vec<String>,
}

impl Count {
    /// Scans `text`, counting its row under `id` once if any rule matched.
    fn scan(&mut self, id: &str, text: &str) {
        let findings = crate::scan::scan(text, false);
        if findings.is_empty() {
            return;
        }
        self.rows += 1;
        for f in &findings {
            *self.by_rule.entry(f.rule.clone()).or_default() += 1;
        }
        if self.ids.len() < IDS {
            self.ids.push(id.to_string());
        }
    }

    fn view(&self) -> Value {
        json!({ "rows": self.rows, "byRule": self.by_rule, "ids": self.ids })
    }
}

/// A store opened read-only; a backup also `immutable=1`, since its write-ahead log isn't beside it.
fn open(path: &Path, backup: bool) -> Result<Connection> {
    let uri = format!("file:{}?mode=ro{}", path.display(), if backup { "&immutable=1" } else { "" });
    Connection::open_with_flags(&uri, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX).with_context(|| format!("opening {} read-only", path.display()))
}

fn has_table(c: &Connection, table: &str) -> bool {
    c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1", [table], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0
}

/// One store's surfaces: requests' paths, events, research records and reports. The bodies'
/// hashes are returned for the blob scan.
fn scan_store(c: &Connection) -> Result<(BTreeMap<&'static str, Count>, Vec<(String, String)>)> {
    let mut out: BTreeMap<&'static str, Count> = BTreeMap::new();
    let mut bodies = vec![];
    if has_table(c, "turn_observations") {
        let mut st = c.prepare("SELECT assignment_id, seq, path, request_sha256, answer_sha256 FROM turn_observations")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, String>(4)?)))?;
        let paths = out.entry("turn_observations.path").or_default();
        for row in rows {
            let (a, seq, path, request, answer) = row?;
            paths.scan(&format!("{a}#{seq}"), &path);
            if let Some(sha) = request {
                bodies.push(("request".to_string(), sha));
            }
            bodies.push(("answer".to_string(), answer));
        }
    }
    for (table, column, label) in [("events", "payload", "events.payload"), ("events", "error", "events.error"), ("research_records", "body", "research_records.body"), ("reports", "body", "reports.body")] {
        if !has_table(c, table) {
            continue;
        }
        let mut st = c.prepare(&format!("SELECT id, {column} FROM {table}"))?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?;
        let count = out.entry(label).or_default();
        for row in rows {
            let (id, text) = row?;
            count.scan(&id, text.as_deref().unwrap_or_default());
        }
    }
    Ok((out, bodies))
}

/// The scan of `data_dir`: its store, the stored request and answer bodies, and its backups.
pub fn run(data_dir: &Path) -> Result<Value> {
    let store = data_dir.join("mros.db");
    let c = open(&store, false)?;
    let (surfaces, bodies) = scan_store(&c)?;
    drop(c);
    // Each stored body once, read as a file of the blob store.
    let blobs = data_dir.join("snapshot-blobs");
    let mut seen = std::collections::BTreeSet::new();
    let (mut requests, mut answers, mut missing) = (Count::default(), Count::default(), 0usize);
    for (kind, sha) in bodies {
        if !seen.insert((kind.clone(), sha.clone())) {
            continue;
        }
        let Ok(bytes) = std::fs::read(blobs.join(&sha)) else {
            missing += 1;
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        if kind == "request" { requests.scan(&sha, &text) } else { answers.scan(&sha, &text) }
    }
    let mut backups = serde_json::Map::new();
    let dir = data_dir.join("backups");
    let mut names: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "db")).collect();
    names.sort();
    for p in names {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let view = match open(&p, true).and_then(|c| scan_store(&c)) {
            Ok((surfaces, _)) => json!(surfaces.iter().map(|(k, v)| (k.to_string(), v.view())).collect::<serde_json::Map<_, _>>()),
            Err(e) => json!({ "error": format!("{e:#}") }),
        };
        backups.insert(name, view);
    }
    Ok(json!({
        "store": surfaces.iter().map(|(k, v)| (k.to_string(), v.view())).collect::<serde_json::Map<_, _>>(),
        "bodies": { "requests": requests.view(), "answers": answers.view(), "missing": missing },
        "backups": backups,
        "rules": "MROS's built-in credential rules. MROS's own secrets aren't checked here: this scan reads no Keychain item.",
        "values": "none: counts, rules and row ids only",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built at run time, so no credential-shaped literal sits in this file.
    fn token(seed: &str) -> String {
        format!("ghp_{}", seed.repeat(4).chars().take(36).collect::<String>())
    }

    fn sha_of(path: &Path) -> String {
        crate::gateway::sha256_hex(&std::fs::read(path).unwrap())
    }

    #[test]
    fn the_scan_counts_what_was_stored_and_shows_no_value_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let (t1, t2, t3, t4) = (token("Qa7Wd2Ef9Rg4"), token("Lk3Jh8Gf5Ds1"), token("Mn6Bv1Cx4Zl8"), token("Po2Iu7Yt5Re3"));
        let store = crate::store::Store::open(&data.join("mros.db")).unwrap();
        let blobs = data.join("snapshot-blobs");
        std::fs::create_dir_all(&blobs).unwrap();
        let answer = format!("an answer quoting {t2}");
        let answer_sha = crate::gateway::sha256_hex(answer.as_bytes());
        std::fs::write(blobs.join(&answer_sha), &answer).unwrap();
        let request = format!("{{\"claim\": \"{t3}\"}}");
        let request_sha = crate::gateway::sha256_hex(request.as_bytes());
        std::fs::write(blobs.join(&request_sha), &request).unwrap();
        store.write(|tx| {
            tx.execute("INSERT INTO turn_observations (assignment_id, seq, at, method, path, request_sha256, status, answer_sha256, signature) VALUES ('as_1', 1, 0, 'GET', ?1, ?2, 200, ?3, 'x')", rusqlite::params![format!("/agent/v1/literature/discover?q=x&field={t1}"), request_sha, answer_sha])?;
            tx.execute("INSERT INTO turn_observations (assignment_id, seq, at, method, path, request_sha256, status, answer_sha256, signature) VALUES ('as_1', 2, 0, 'GET', '/agent/v1/guide', NULL, 200, ?1, 'x')", [crate::gateway::sha256_hex(b"plain")])?;
            crate::store::insert_event(tx, "literature-query", "agent", &crate::store::EventIds::default(), &json!({ "query": "x", "field": t1 }), None, None)?;
            tx.execute("INSERT INTO reports (id, assignment_id, ticket_id, kind, body, source, at) VALUES ('rp_1', 'as_1', 'tk_1', 'final', ?1, 'agent', 0)", [format!("done; key {t4}")])?;
            Ok(())
        })
        .unwrap();
        drop(store);
        // A backup, as Phase 0 made them: one file, read with immutable=1.
        std::fs::create_dir_all(data.join("backups")).unwrap();
        rusqlite::Connection::open(data.join("mros.db")).unwrap().execute_batch(&format!("VACUUM INTO '{}'", data.join("backups/before.db").display())).unwrap();
        // In write-ahead-log mode with no log beside it, as your backups are: read-only, only
        // `immutable=1` opens it.
        rusqlite::Connection::open(data.join("backups/before.db")).unwrap().pragma_update(None, "journal_mode", "WAL").unwrap();
        let (db_before, backup_before) = (sha_of(&data.join("mros.db")), sha_of(&data.join("backups/before.db")));

        let report = run(data).unwrap();
        let shown = report.to_string();
        for t in [&t1, &t2, &t3, &t4] {
            assert!(!shown.contains(t.as_str()), "no value shown: {shown}");
        }
        assert_eq!(report["store"]["turn_observations.path"]["rows"], 1, "{report}");
        assert_eq!(report["store"]["turn_observations.path"]["ids"], json!(["as_1#1"]));
        assert_eq!(report["store"]["events.payload"]["rows"], 1);
        assert_eq!(report["store"]["reports.body"]["rows"], 1);
        assert_eq!(report["store"]["events.payload"]["byRule"]["github-token"], 1);
        assert_eq!((report["bodies"]["answers"]["rows"].clone(), report["bodies"]["requests"]["rows"].clone(), report["bodies"]["missing"].clone()), (json!(1), json!(1), json!(1)), "{report}");
        assert_eq!(report["backups"]["before.db"]["turn_observations.path"]["rows"], 1, "{report}");
        assert_eq!(report["backups"]["before.db"]["reports.body"]["rows"], 1);
        assert_eq!((sha_of(&data.join("mros.db")), sha_of(&data.join("backups/before.db"))), (db_before, backup_before), "nothing written");
        let beside: Vec<String> = std::fs::read_dir(data.join("backups")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(beside, vec!["before.db".to_string()], "nothing left beside a backup: no log, no shared memory");
    }

    #[test]
    fn the_scan_opens_stores_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("mros.db");
        drop(crate::store::Store::open(&db).unwrap());
        for backup in [false, true] {
            let c = open(&db, backup).unwrap();
            assert!(c.execute("CREATE TABLE written (x)", []).is_err(), "a write is refused (backup: {backup})");
        }
    }
}
