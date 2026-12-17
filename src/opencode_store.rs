//! R1's session restore: an OpenCode 2.2.5 session store, read and rewritten as data, so that
//! evaluation can replay a turn that continues a session (every OpenCode turn of a ticket after
//! its first) as it ran.
//!
//! **What OpenCode keeps** (probed on 2.2.5; `docs/EVALUATION.md` § Session restore): one SQLite
//! database (`xdg/data/opencode/opencode.db` in the ticket's store) holding
//! - each session, with the folder its tools run in (`session_v2.directory`);
//! - its messages;
//! - its instruction state: the values its system prompt was built from (`initial_values`), and
//!   the latest it told the model (`current_values`). Each value is stored once in
//!   `instruction_blob`, keyed by the SHA-256 of its canonical JSON (keys sorted, compact).
//!
//! A turn that continues a session keeps its system prompt. Whatever changed since (the
//! instructions, the environment, the date) reaches the model as a `<system-update>` message
//! before the turn's own.
//!
//! **The rewrite** gives the container the store production's turn had, at the container's
//! folders:
//! - every text value with R1.0's folder substitutions for that turn (`evaluation::Folders`);
//! - each instruction value that changed, re-keyed by its new hash;
//! - the stored date set so that OpenCode announces a new day in the container exactly when it
//!   did in production (`date_rule`).
//!
//! Earlier assignments' own folders (their rendered harness, their temp folder) stay as
//! recorded. They are stale in production's store too, which is why every resumed production
//! turn is told its instructions and environment moved, and the container's is told the same.
//!
//! **As untrusted input:** an assignment's sandbox can write its store, so MROS never opens it in
//! its own process. A helper (`mros internal-opencode-store`, `examine`) does, inside MROS's
//! sandbox with no network, on a private copy, bounded in time, with SQLite's defenses for
//! untrusted databases: defensive mode, no triggers, views or virtual tables, no memory mapping,
//! cell size checks, and an integrity check first. It hands back a report, the store's text for
//! MROS's credential scan, and the rewritten database as bytes MROS never opens.
use anyhow::{bail, Context, Result};
use rusqlite::config::DbConfig;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;

/// The command MROS starts its helper with: `mros internal-opencode-store <folder>`.
pub const HELPER: &str = "internal-opencode-store";

/// The store's database, below the store's folder (`<state>/<ticket>/opencode`).
pub const DB: &str = "xdg/data/opencode/opencode.db";

/// What a restore reads and rewrites: a store without them isn't one it knows.
const REQUIRED: &[&str] = &["session_v2", "session_message", "instruction_blob", "instruction_state", "project"];
/// The instruction tables, whose hashes a rewrite keeps pointing at their values.
const REFERRING: &[&str] = &["instruction_state", "instruction_entry"];
/// What a helper reads at most: rows, and text.
const MAX_ROWS: usize = 2_000_000;
const MAX_TEXT: usize = 512 << 20;
/// How long a helper may take, and what it may hand back.
const HELPER_SECONDS: u64 = 120;
const MAX_REPORT: u64 = 1 << 20;
const MAX_DB: u64 = 512 << 20;

/// What a helper is asked.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Params {
    /// The session OpenCode continues under the ticket's id: whether the store holds it is
    /// reported.
    pub session: String,
    /// Rewrite the store for the container, or only read it.
    #[serde(default)]
    pub rewrite: bool,
    /// R1.0's folder substitutions for the turn, longest first.
    #[serde(default)]
    pub substitutions: Vec<(String, String)>,
    /// The day OpenCode called today in production's turn, and the day it will in the container.
    #[serde(default)]
    pub today: Option<Today>,
}

/// Days as OpenCode writes them (JavaScript's `toDateString()`: "Thu Nov 05 2026").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Today {
    pub production: String,
    pub container: String,
}

/// A day as JavaScript's `toDateString()` writes it, for a time (ms since the epoch) at an
/// offset from UTC (seconds east).
pub fn date_string(ms: i64, offset_seconds: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let days = (ms + offset_seconds * 1000).div_euclid(86_400_000);
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    // 1970-01-01, day 0, was a Thursday.
    format!("{} {} {day:02} {year}", DAYS[days.rem_euclid(7) as usize], MONTHS[(month - 1) as usize])
}

/// This Mac's offset from UTC (seconds east) at a time: production's OpenCode runs in its zone.
pub fn local_offset(ms: i64) -> i64 {
    let t: libc::time_t = (ms.div_euclid(1000)) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff
}

/// Whether `s` is a day as `toDateString()` writes it.
fn is_date_string(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 15 && s.is_ascii() && b[3] == b' ' && b[7] == b' ' && b[10] == b' ' && b[8..10].iter().all(u8::is_ascii_digit) && b[11..].iter().all(u8::is_ascii_digit)
}

/// Canonical JSON as OpenCode hashes its instruction values: object keys sorted (as
/// JavaScript sorts strings, by UTF-16 code units), nothing between tokens, strings escaped as
/// `JSON.stringify` escapes them. Written out here rather than left to `serde_json`'s map order.
pub fn canonical(v: &Value) -> String {
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String((*k).clone()).to_string());
                out.push(':');
                write_canonical(&o[k.as_str()], out);
            }
            out.push('}');
        }
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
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

/// The key OpenCode stores an instruction value under.
pub fn key_of(value_json: &str) -> Result<String> {
    let v: Value = serde_json::from_str(value_json).context("an instruction value is not JSON")?;
    Ok(crate::gateway::sha256_hex(canonical(&v).as_bytes()))
}

/// The stored day, rewritten so that the container's OpenCode announces a new day exactly when
/// production's did: a store that already said production's today says the container's (no
/// announcement in either); one that says the container's today though production's announced
/// a new day says production's (an announcement in both); any other day stays (an announcement
/// in both).
pub fn date_rule(value_json: &str, today: &Today) -> (String, &'static str) {
    let (p, c) = (json!(today.production).to_string(), json!(today.container).to_string());
    if p == c {
        (value_json.to_string(), "kept")
    } else if value_json == p {
        (c, "container's")
    } else if value_json == c {
        (p, "production's")
    } else {
        (value_json.to_string(), "kept")
    }
}

/// `text` with each substitution made in turn, longest first as given.
pub fn substitute(text: &str, subs: &[(String, String)]) -> String {
    let mut s = text.to_string();
    for (from, to) in subs {
        if s.contains(from.as_str()) {
            s = s.replace(from.as_str(), to);
        }
    }
    s
}

/// `text` with every 64-hex-digit word that `remap` names replaced, all at once (a value moved
/// onto another's old key never moves twice).
fn remap_keys(text: &str, remap: &BTreeMap<String, String>) -> String {
    if remap.is_empty() {
        return text.to_string();
    }
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut from) = (0usize, 0usize);
    while i < b.len() {
        if b[i].is_ascii_hexdigit() && (i == 0 || !b[i - 1].is_ascii_hexdigit()) {
            let end = i + b[i..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
            if end - i == 64 {
                if let Some(to) = remap.get(&text[i..end]) {
                    out.push_str(&text[from..i]);
                    out.push_str(to);
                    from = end;
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    out.push_str(&text[from..]);
    out
}

/// Whether `text` holds any of `keys` as a 64-hex-digit word.
fn names_any(text: &str, keys: &BTreeSet<&str>) -> bool {
    let b = text.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        if b[i].is_ascii_hexdigit() && (i == 0 || !b[i - 1].is_ascii_hexdigit()) {
            let end = i + b[i..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
            if end - i == 64 && keys.contains(&text[i..end]) {
                return true;
            }
            i = end;
        } else {
            i += 1;
        }
    }
    false
}

/// The store's database opened with SQLite's defenses for a database from outside: defensive
/// mode, no triggers, the schema untrusted, no memory mapping, cells checked.
fn open(path: &Path, flags: OpenFlags) -> Result<Connection> {
    let c = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    c.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    c.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
    c.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA mmap_size = 0; PRAGMA cell_size_check = ON;")?;
    Ok(c)
}

/// One of its tables: its name, its columns, and whether rows have ids to rewrite them by.
struct Table {
    name: String,
    columns: Vec<String>,
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Its integrity, and a schema a restore knows: only tables (no triggers, views or virtual
/// tables), each with row ids, `REQUIRED` among them, and `instruction_blob` exactly its key and
/// value.
fn checked_schema(c: &Connection) -> Result<Vec<Table>> {
    let ok: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if ok != "ok" {
        bail!("its database fails SQLite's integrity check ({})", crate::harness_registry::shown(&ok));
    }
    let objects: Vec<(String, String, Option<String>)> = c.prepare("SELECT type, name, sql FROM sqlite_master")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut tables = vec![];
    for (kind, name, sql) in objects {
        let sql = sql.unwrap_or_default().to_ascii_uppercase();
        match kind.as_str() {
            "table" if name.starts_with("sqlite_") => {}
            "table" => {
                if sql.contains("VIRTUAL TABLE") {
                    bail!("its database has a virtual table ({}), which OpenCode's stores don't", crate::harness_registry::shown(&name));
                }
                if sql.contains("WITHOUT ROWID") {
                    bail!("its table {} has no row ids, which OpenCode's stores' tables have", crate::harness_registry::shown(&name));
                }
                let columns: Vec<String> = c.prepare(&format!("PRAGMA table_info({})", quoted(&name)))?.query_map([], |r| r.get(1))?.collect::<rusqlite::Result<_>>()?;
                tables.push(Table { name, columns });
            }
            "index" => {}
            other => bail!("its database has a {other} ({}), which OpenCode's stores don't", crate::harness_registry::shown(&name)),
        }
    }
    for r in REQUIRED {
        if !tables.iter().any(|t| t.name == *r) {
            bail!("its database has no {r} table: it isn't an OpenCode 2.2.5 store");
        }
    }
    let blob = tables.iter().find(|t| t.name == "instruction_blob").map(|t| t.columns.clone()).unwrap_or_default();
    if blob != ["hash", "value"] {
        bail!("its instruction_blob table has columns {blob:?}, not OpenCode 2.2.5's (hash, value)");
    }
    Ok(tables)
}

/// Every instruction value, with its key, each checked to be keyed as OpenCode keys it (so a
/// rewritten one is keyed as OpenCode would key it).
fn blobs(c: &Connection) -> Result<Vec<(String, Option<String>)>> {
    let rows: Vec<(String, Option<String>)> = c.prepare("SELECT hash, value FROM instruction_blob")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (hash, value) in &rows {
        if let Some(v) = value {
            if key_of(v)? != *hash {
                bail!("its instruction value {} isn't keyed as OpenCode 2.2.5 keys one (the SHA-256 of its canonical JSON), so a rewrite couldn't key one as OpenCode would", crate::harness_registry::shown(&hash.chars().take(12).collect::<String>()));
            }
        }
    }
    Ok(rows)
}

/// Each session's instruction state: the keys of its values, as first and as last told.
fn states(c: &Connection) -> Result<Vec<(String, BTreeMap<String, String>, BTreeMap<String, String>)>> {
    let rows: Vec<(String, String, String)> = c.prepare("SELECT session_id, initial_values, current_values FROM instruction_state")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut out = vec![];
    for (session, initial, current) in rows {
        let parse = |t: &str| -> Result<BTreeMap<String, String>> { serde_json::from_str(t).with_context(|| format!("session {}'s instruction state is not a map of keys", crate::harness_registry::shown(&session))) };
        out.push((session.clone(), parse(&initial)?, parse(&current)?));
    }
    Ok(out)
}

/// Every row's text values, by table: (row id, column, text).
fn texts_of(c: &Connection, t: &Table, rows: &mut usize, bytes: &mut usize) -> Result<Vec<(i64, usize, String)>> {
    let mut st = c.prepare(&format!("SELECT rowid, * FROM {}", quoted(&t.name)))?;
    let mut q = st.query([])?;
    let mut out = vec![];
    while let Some(r) = q.next()? {
        *rows += 1;
        if *rows > MAX_ROWS {
            bail!("its database has more than {MAX_ROWS} rows");
        }
        let id: i64 = r.get(0)?;
        for i in 0..t.columns.len() {
            if let ValueRef::Text(b) = r.get_ref(i + 1)? {
                *bytes += b.len();
                if *bytes > MAX_TEXT {
                    bail!("its database holds more than {} of text", crate::snapshots::size(MAX_TEXT as u64));
                }
                out.push((id, i, String::from_utf8_lossy(b).into_owned()));
            }
        }
    }
    Ok(out)
}

/// What the helper does, on the store's database in `input` (with its write-ahead log beside it,
/// if it had one), writing into `output`:
/// - `report.json`: its sessions, whether it holds `params.session`, and what it rewrote;
/// - `texts.jsonl`: every text value it holds, for MROS's credential scan;
/// - `opencode.db`: when asked, the store rewritten for the container, its log folded in.
pub fn run(input: &Path, output: &Path, params: &Params) -> Result<Value> {
    for (from, to) in &params.substitutions {
        if from.is_empty() || [from, to].iter().any(|s| s.chars().any(|ch| ch == '"' || ch == '\\' || ch.is_control())) {
            bail!("a substitution of quotes, backslashes or control characters can't be made in JSON text as written");
        }
    }
    if let Some(t) = &params.today {
        if !is_date_string(&t.production) || !is_date_string(&t.container) {
            bail!("a day is given as OpenCode writes one (\"Thu Nov 05 2026\")");
        }
    }
    std::fs::create_dir_all(output)?;
    let db = input.join("opencode.db");
    let mut c = open(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let tables = checked_schema(&c)?;
    let sessions: Vec<String> = c.prepare("SELECT id FROM session_v2 ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let holds = sessions.iter().any(|s| *s == params.session);
    let blobs = blobs(&c)?;
    let states = states(&c)?;
    let known: BTreeSet<&str> = blobs.iter().map(|(h, _)| h.as_str()).collect();
    for (session, initial, current) in &states {
        if let Some(missing) = initial.values().chain(current.values()).find(|h| !known.contains(h.as_str())) {
            bail!("session {}'s instruction state names a value its store doesn't hold ({})", crate::harness_registry::shown(session), crate::harness_registry::shown(&missing.chars().take(12).collect::<String>()));
        }
    }
    // Its text, for the credential scan.
    let (mut rows, mut bytes) = (0usize, 0usize);
    let mut all: Vec<(usize, Vec<(i64, usize, String)>)> = vec![];
    let mut file = std::io::BufWriter::new(std::fs::File::create(output.join("texts.jsonl"))?);
    for (ti, t) in tables.iter().enumerate() {
        let texts = texts_of(&c, t, &mut rows, &mut bytes)?;
        for (_, col, text) in &texts {
            serde_json::to_writer(&mut file, &json!({ "place": format!("{}.{}", t.name, t.columns[*col]), "text": text }))?;
            file.write_all(b"\n")?;
        }
        all.push((ti, texts));
    }
    file.flush()?;
    drop(file);
    let messages: i64 = c.query_row("SELECT count(*) FROM session_message", [], |r| r.get(0))?;
    let mut report = json!({ "sessions": sessions.len(), "holds": holds, "messages": messages, "instructionValues": blobs.len(), "rows": rows, "textBytes": bytes });
    if !params.rewrite {
        return Ok(report);
    }

    // The rewrite: instruction values first (their new keys), then every other text value.
    let date_keys: BTreeSet<&str> = states.iter().filter_map(|(_, _, current)| current.get("core/date").map(String::as_str)).collect();
    let mut remap: BTreeMap<String, String> = BTreeMap::new();
    let mut values: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut date = "none";
    for (hash, value) in &blobs {
        let Some(v) = value else {
            values.insert(hash.clone(), None);
            continue;
        };
        let mut nv = substitute(v, &params.substitutions);
        if date_keys.contains(hash.as_str()) {
            if let Some(today) = &params.today {
                let (moved, how) = date_rule(&nv, today);
                nv = moved;
                date = how;
            }
        }
        let key = if nv == *v { hash.clone() } else { key_of(&nv)? };
        if let Some(Some(other)) = values.get(&key) {
            if *other != nv {
                bail!("two instruction values would share key {}", &key[..12]);
            }
        }
        if key != *hash {
            remap.insert(hash.clone(), key.clone());
        }
        values.insert(key, Some(nv));
    }
    let tx = c.transaction()?;
    tx.execute("DELETE FROM instruction_blob", [])?;
    for (key, value) in &values {
        tx.execute("INSERT INTO instruction_blob (hash, value) VALUES (?1, ?2)", rusqlite::params![key, value])?;
    }
    let old: BTreeSet<&str> = remap.keys().map(String::as_str).collect();
    let (mut changed_rows, mut changed_values) = (0usize, 0usize);
    for (ti, texts) in &all {
        let t = &tables[*ti];
        if t.name == "instruction_blob" {
            continue;
        }
        let refers = REFERRING.contains(&t.name.as_str());
        let mut by_row: BTreeMap<i64, Vec<(usize, String)>> = BTreeMap::new();
        for (id, col, text) in texts {
            let mut s = substitute(text, &params.substitutions);
            if refers {
                s = remap_keys(&s, &remap);
            } else if names_any(&s, &old) {
                bail!("its {} table names an instruction value's key, which a restore doesn't rewrite there", crate::harness_registry::shown(&t.name));
            }
            if s != *text {
                by_row.entry(*id).or_default().push((*col, s));
            }
        }
        for (id, cols) in by_row {
            let set: Vec<String> = cols.iter().enumerate().map(|(i, (col, _))| format!("{} = ?{}", quoted(&t.columns[*col]), i + 1)).collect();
            let sql = format!("UPDATE {} SET {} WHERE rowid = ?{}", quoted(&t.name), set.join(", "), cols.len() + 1);
            let mut args: Vec<&dyn rusqlite::ToSql> = cols.iter().map(|(_, s)| s as &dyn rusqlite::ToSql).collect();
            args.push(&id);
            tx.execute(&sql, args.as_slice())?;
            changed_rows += 1;
            changed_values += cols.len();
        }
    }
    tx.commit()?;
    // One file, its log folded in and nothing deleted left in it.
    let out_db = output.join("opencode.db");
    let _ = std::fs::remove_file(&out_db);
    c.execute("VACUUM INTO ?1", [out_db.display().to_string()])?;
    drop(c);
    // What it wrote is a store a restore knows, holding what it held.
    let w = open(&out_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    checked_schema(&w)?;
    let after = self::blobs(&w)?;
    let after_states = self::states(&w)?;
    let known: BTreeSet<&str> = after.iter().map(|(h, _)| h.as_str()).collect();
    if after_states.iter().any(|(_, i, cur)| i.values().chain(cur.values()).any(|h| !known.contains(h.as_str()))) {
        bail!("the rewritten store's instruction state names a value it doesn't hold");
    }
    let still: Vec<String> = w.prepare("SELECT id FROM session_v2 ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    if still != sessions {
        bail!("the rewritten store's sessions are not the store's");
    }
    report["rewritten"] = json!({ "rows": changed_rows, "values": changed_values, "instructionValuesMoved": remap.len(), "date": date });
    Ok(report)
}

/// The helper's entry (`mros internal-opencode-store <folder>`): `params.json` and `in/` in the
/// folder, its answers in `out/` (`run`). No data folder, secret store or network.
pub fn helper_main(args: &[String]) -> i32 {
    let Some(dir) = args.first().map(Path::new) else {
        eprintln!("usage: mros {HELPER} <folder>");
        return 2;
    };
    let out = dir.join("out");
    let result = (|| -> Result<Value> {
        let params: Params = serde_json::from_slice(&std::fs::read(dir.join("params.json"))?)?;
        run(&dir.join("in"), &out, &params)
    })();
    let (report, code) = match result {
        Ok(r) => (r, 0),
        Err(e) => (json!({ "error": format!("{e:#}") }), 3),
    };
    let _ = std::fs::create_dir_all(&out);
    if std::fs::write(out.join("report.json"), report.to_string()).is_err() {
        return 4;
    }
    code
}

/// What a helper found: its report, the store's text (place, text), and the rewritten
/// database's bytes when it was asked for one.
pub struct Examined {
    pub report: Value,
    pub texts: Vec<(String, String)>,
    pub db: Option<Vec<u8>>,
}

/// Has a helper read (and, when asked, rewrite) a store's database, `db` with its write-ahead
/// log `wal`: in its own process, in MROS's sandbox with no network (`helper_main`). Unit tests
/// run it in theirs.
pub async fn examine(db: &[u8], wal: Option<&[u8]>, params: &Params) -> Result<Examined> {
    let key = format!("os{}", &uuid::Uuid::new_v4().simple().to_string()[..14]);
    let confined = crate::engine::supervise::confinement(&key)?;
    let result = examine_in(&confined, &key, db, wal, params).await;
    crate::engine::supervise::release_confinement(&key);
    result
}

async fn examine_in(confined: &crate::engine::supervise::Confinement, key: &str, db: &[u8], wal: Option<&[u8]>, params: &Params) -> Result<Examined> {
    let dir = confined.tmp.join("store");
    std::fs::create_dir_all(dir.join("in"))?;
    std::fs::write(dir.join("in/opencode.db"), db)?;
    if let Some(wal) = wal {
        std::fs::write(dir.join("in/opencode.db-wal"), wal)?;
    }
    std::fs::write(dir.join("params.json"), serde_json::to_vec(params)?)?;
    if cfg!(test) {
        let (d, p) = (dir.clone(), params.clone());
        if let Err(e) = tokio::task::spawn_blocking(move || helper_in_process(&d, &p)).await? {
            bail!("{e:#}");
        }
    } else {
        spawn_helper(confined, key, HELPER, "session store", &dir, HELPER_SECONDS).await?;
    }
    let out = dir.join("out");
    let report_path = out.join("report.json");
    if std::fs::metadata(&report_path).map(|m| m.len()).unwrap_or(0) > MAX_REPORT {
        bail!("its helper's report is too large");
    }
    let report: Value = serde_json::from_slice(&std::fs::read(&report_path).context("its helper left no report")?)?;
    if let Some(e) = report["error"].as_str() {
        bail!("{e}");
    }
    let mut texts = vec![];
    if let Ok(f) = std::fs::File::open(out.join("texts.jsonl")) {
        let mut total = 0u64;
        for line in std::io::BufRead::lines(std::io::BufReader::new(f)) {
            let line = line?;
            total += line.len() as u64;
            if total > MAX_TEXT as u64 * 2 {
                bail!("its helper handed back more text than a store holds");
            }
            let v: Value = serde_json::from_str(&line)?;
            texts.push((v["place"].as_str().unwrap_or_default().to_string(), v["text"].as_str().unwrap_or_default().to_string()));
        }
    }
    let db = if params.rewrite {
        let path = out.join("opencode.db");
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(u64::MAX) > MAX_DB {
            bail!("its helper's rewritten store is missing or too large");
        }
        Some(std::fs::read(path)?)
    } else {
        None
    };
    Ok(Examined { report, texts, db })
}

/// Unit tests: the helper's work in this process.
fn helper_in_process(dir: &Path, params: &Params) -> Result<()> {
    let out = dir.join("out");
    std::fs::create_dir_all(&out)?;
    let report = match run(&dir.join("in"), &out, params) {
        Ok(r) => r,
        Err(e) => json!({ "error": format!("{e:#}") }),
    };
    std::fs::write(out.join("report.json"), report.to_string())?;
    Ok(())
}

/// A helper (`helper`, what it reads `what`), as MROS's own binary in MROS's sandbox: no network,
/// reading only itself and its folder, writing only its temp folder; ended at its time limit.
/// The session store's and the full text's (R2.1, `fulltext`) both run so.
pub(crate) async fn spawn_helper(confined: &crate::engine::supervise::Confinement, key: &str, helper: &str, what: &str, dir: &Path, seconds: u64) -> Result<()> {
    let exe = std::fs::canonicalize(std::env::current_exe()?)?;
    spawn_confined(confined, key, &exe, &[helper.to_string(), dir.display().to_string()], what, dir, seconds).await
}

/// A program MROS carries (its own binary, or R2.1b's PDF helper), run in MROS's sandbox with no
/// network, reading only itself and its folder, writing only its temp folder; ended at its time
/// limit.
pub(crate) async fn spawn_confined(confined: &crate::engine::supervise::Confinement, key: &str, exe: &Path, argv: &[String], what: &str, dir: &Path, seconds: u64) -> Result<()> {
    if !crate::sandbox::available() {
        bail!("MROS's sandbox is not available on this Mac, and MROS reads a {what} only inside it");
    }
    let profile = confined.complete_offline(crate::sandbox::Profile::new(key, &confined.tmp)?.read_file(exe));
    let file = confined.tmp.join("profile.sb");
    std::fs::write(&file, profile.render()?)?;
    let (program, args) = crate::sandbox::wrap(&file, &exe.display().to_string(), argv);
    let log = std::fs::File::create(confined.tmp.join("helper.log"))?;
    let mut child = tokio::process::Command::new(program)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .envs(confined.env_offline())
        .process_group(0)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("could not start MROS's {what} helper"))?;
    let pid = child.id().map(i64::from).unwrap_or_default();
    match tokio::time::timeout(std::time::Duration::from_secs(seconds), child.wait()).await {
        Ok(status) => {
            let status = status?;
            // 3: it refused, and its report says why.
            if !status.success() && status.code() != Some(3) {
                let said = std::fs::read_to_string(confined.tmp.join("helper.log")).unwrap_or_default();
                bail!("MROS's {what} helper ended with {status}: {}", crate::harness_registry::shown(&helper_said(&said)));
            }
            Ok(())
        }
        Err(_) => {
            crate::procs::stop_group(pid, std::time::Duration::from_secs(2)).await;
            let _ = child.wait().await;
            bail!("MROS's {what} helper took longer than {seconds} seconds")
        }
    }
}

/// Why a helper ended, from its log: where it panicked and why, when it did (its last line is
/// then only Rust's note about backtraces, which was all the live run kept, R2.10), else its last
/// line.
pub(crate) fn helper_said(log: &str) -> String {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if let Some(i) = lines.iter().position(|l| l.contains(" panicked at ")) {
        let at = lines[i].split_once(" panicked at ").map_or(lines[i], |(_, p)| p).trim_end_matches(':');
        let why = lines.get(i + 1).copied().filter(|l| !l.starts_with("note:") && !l.starts_with("stack backtrace:")).unwrap_or_default();
        return if why.is_empty() { format!("it panicked at {at}") } else { format!("it panicked at {at}: {why}") };
    }
    lines.last().copied().unwrap_or_default().to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// R2.10: a helper that panicked is said to have, where and why, not by Rust's last note.
    #[test]
    fn a_helper_that_panicked_says_where_and_why() {
        let log = "thread 'main' (4242) panicked at src/fulltext.rs:122:27:\nbyte index 12 is not a char boundary; it is inside 'ø' (bytes 11..13) of `&amp; Bergrøm`\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n";
        assert_eq!(helper_said(log), "it panicked at src/fulltext.rs:122:27: byte index 12 is not a char boundary; it is inside 'ø' (bytes 11..13) of `&amp; Bergrøm`");
        assert_eq!(helper_said("thread 'main' panicked at src/x.rs:1:2:\nstack backtrace:\n   0: x\n"), "it panicked at src/x.rs:1:2");
        assert_eq!(helper_said("reading the store\n  the store is locked  \n\n"), "the store is locked");
        assert_eq!(helper_said(""), "");
    }

    /// A store shaped as OpenCode 2.2.5's, with the tables a restore reads (their columns as
    /// OpenCode's), one session and its instruction state.
    pub(crate) fn a_store(dir: &Path, workspace: &str, config: &str, tmp: &str, date: &str) -> std::path::PathBuf {
        let path = dir.join("opencode.db");
        let c = Connection::open(&path).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE project (id text PRIMARY KEY, worktree text NOT NULL, vcs text, name text, time_created integer NOT NULL, time_updated integer NOT NULL, sandboxes text NOT NULL);
             CREATE TABLE session_v2 (id text PRIMARY KEY, project_id text NOT NULL, slug text NOT NULL, directory text NOT NULL, title text, version text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL);
             CREATE TABLE session_message (id text PRIMARY KEY, session_id text NOT NULL, type text NOT NULL, seq integer NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
             CREATE INDEX session_message_seq ON session_message (session_id, seq);
             CREATE TABLE instruction_blob (hash text PRIMARY KEY, value text);
             CREATE TABLE instruction_state (session_id text PRIMARY KEY, epoch_start integer NOT NULL, through_seq integer NOT NULL, initial_values text NOT NULL, current_values text NOT NULL);
             CREATE TABLE instruction_entry (session_id text NOT NULL, key text NOT NULL, value text, removed integer DEFAULT false NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, CONSTRAINT pk PRIMARY KEY(session_id, key));",
        )
        .unwrap();
        c.execute("INSERT INTO project VALUES ('d1caee66', ?1, 'git', NULL, 1, 1, '[]')", [workspace]).unwrap();
        c.execute("INSERT INTO session_v2 VALUES ('ses_mros1', 'd1caee66', 'slug', ?1, 'title', '2.2.5', 1, 1)", [workspace]).unwrap();
        c.execute("INSERT INTO session_message VALUES ('msg_1', 'ses_mros1', 'user', 1, 1, 1, ?1)", [json!({ "text": "Look around." }).to_string()]).unwrap();
        let tool = json!({ "content": [{ "type": "tool", "name": "shell", "state": { "input": { "command": "pwd" }, "output": format!("{workspace}\n") } }] });
        c.execute("INSERT INTO session_message VALUES ('msg_2', 'ses_mros1', 'assistant', 2, 1, 1, ?1)", [tool.to_string()]).unwrap();
        let values = [
            ("core/environment", json!(format!("<env>\n  Working directory: {workspace}\n  Platform: darwin\n  Prefer {tmp}/opencode over generic system temporary directories.\n</env>"))),
            ("core/instructions", json!([{ "path": format!("{config}/AGENTS.md"), "content": "Be careful — and say “why”.\n" }])),
            ("core/date", json!(date)),
            ("core/skill-guidance", json!([{ "id": "orx-alpha", "name": "orx-alpha", "description": "A skill." }])),
        ];
        let mut keys = serde_json::Map::new();
        for (k, v) in values {
            let text = v.to_string();
            let key = key_of(&text).unwrap();
            c.execute("INSERT OR IGNORE INTO instruction_blob VALUES (?1, ?2)", [&key, &text]).unwrap();
            keys.insert(k.to_string(), json!(key));
        }
        let keys = Value::Object(keys).to_string();
        c.execute("INSERT INTO instruction_state VALUES ('ses_mros1', 3, 3, ?1, ?1)", [&keys]).unwrap();
        drop(c);
        path
    }

    fn read(path: &Path, sql: &str) -> Vec<String> {
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let mut st = c.prepare(sql).unwrap();
        st.query_map([], |r| r.get::<_, String>(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }

    const WS: &str = "/Users/x/Library/Application Support/MROS/engine/workspaces/tk_1";
    const CONFIG_2: &str = "/Users/x/Library/Application Support/MROS/engine/assignments/as_2/harness/opencode";
    const CONFIG_1: &str = "/Users/x/Library/Application Support/MROS/engine/assignments/as_1/harness/opencode";

    fn subs() -> Vec<(String, String)> {
        vec![(WS.into(), "/work/workspace".into()), ("/Users/x/Library/Application Support/MROS/engine/assignments/as_2".into(), "/work/assignment".into())]
    }

    #[test]
    fn opencodes_keys_are_the_sha256_of_its_canonical_json() {
        // Keys sorted, nothing between tokens, non-ASCII written as it is: as OpenCode keyed the
        // values the probe recorded ("Thu Nov 05 2026" and a map).
        assert_eq!(canonical(&json!({ "b": 1, "a": [{ "path": "/x", "content": "é — “q”\n" }] })), "{\"a\":[{\"content\":\"é — “q”\\n\",\"path\":\"/x\"}],\"b\":1}");
        // The key OpenCode 2.2.5 stored for this day in a probe's store.
        assert_eq!(key_of("\"Thu Nov 05 2026\"").unwrap(), "c519a6b0406690edfccbd7dddfabab6bcd61a7aba5e54a9243326fcf8b322070");
        // A value stored with its keys in another order is keyed by the sorted form.
        assert_eq!(key_of("[{\"path\":\"/x\",\"content\":\"y\"}]").unwrap(), crate::gateway::sha256_hex(b"[{\"content\":\"y\",\"path\":\"/x\"}]"));
        assert_eq!(canonical(&json!({ "Z": 1, "a": 2, "é": 3 })), "{\"Z\":1,\"a\":2,\"é\":3}", "sorted by UTF-16 code units, as JavaScript sorts");
    }

    #[test]
    fn days_are_written_as_javascripts_to_date_string_in_each_sides_zone() {
        // 2026-11-05 04:30 UTC is still the 4th in New York (UTC-5) and already the 5th in UTC.
        let ms = 1_793_853_000_000;
        assert_eq!(date_string(ms, 0), "Thu Nov 05 2026");
        assert_eq!(date_string(ms, -5 * 3600), "Wed Nov 04 2026");
        assert_eq!(date_string(0, 0), "Thu Jan 01 1970");
        assert_eq!(date_string(951_782_400_000, 0), "Tue Feb 29 2000");
        assert!(is_date_string(&date_string(ms, 0)));
        assert!(!is_date_string("2026-11-05"));
    }

    #[test]
    fn the_stored_day_is_announced_in_the_container_exactly_when_it_was_in_production() {
        let t = Today { production: "Thu Nov 05 2026".into(), container: "Fri Nov 06 2026".into() };
        // Production's turn saw no new day: the container's sees none either.
        assert_eq!(date_rule("\"Thu Nov 05 2026\"", &t), ("\"Fri Nov 06 2026\"".into(), "container's"));
        // Production's saw one (the store said an earlier day): so does the container's.
        assert_eq!(date_rule("\"Wed Nov 04 2026\"", &t), ("\"Wed Nov 04 2026\"".into(), "kept"));
        // The store happens to say the container's today, though production's saw a new day.
        assert_eq!(date_rule("\"Fri Nov 06 2026\"", &t), ("\"Thu Nov 05 2026\"".into(), "production's"));
        let same = Today { production: "Thu Nov 05 2026".into(), container: "Thu Nov 05 2026".into() };
        assert_eq!(date_rule("\"Thu Nov 05 2026\"", &same).1, "kept");
    }

    #[test]
    fn a_store_is_rewritten_to_the_containers_folders_its_values_rekeyed() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in");
        std::fs::create_dir_all(&input).unwrap();
        a_store(&input, WS, CONFIG_1, "/private/tmp/mros-501/d/as_1", "Thu Nov 05 2026");
        let out = dir.path().join("out");
        let params = Params { session: "ses_mros1".into(), rewrite: true, substitutions: subs(), today: Some(Today { production: "Thu Nov 05 2026".into(), container: "Fri Nov 06 2026".into() }) };
        let report = run(&input, &out, &params).unwrap();
        assert_eq!(report["holds"], true);
        assert_eq!(report["rewritten"]["date"], "container's");
        let db = out.join("opencode.db");
        assert_eq!(read(&db, "SELECT directory FROM session_v2"), ["/work/workspace"]);
        assert_eq!(read(&db, "SELECT worktree FROM project"), ["/work/workspace"]);
        assert!(read(&db, "SELECT data FROM session_message WHERE id = 'msg_2'")[0].contains("\"output\":\"/work/workspace\\n\""));
        // Every value keyed as OpenCode keys it, and the state pointing at the new keys.
        let c = open(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let after = blobs(&c).unwrap();
        let (_, initial, current) = states(&c).unwrap().remove(0);
        assert_eq!(initial, current);
        let value = |k: &str| after.iter().find(|(h, _)| *h == current[k]).and_then(|(_, v)| v.clone()).unwrap();
        assert!(value("core/environment").contains("Working directory: /work/workspace"));
        assert!(value("core/environment").contains("Platform: darwin"), "the platform stays as production's store said it");
        assert!(value("core/environment").contains("/private/tmp/mros-501/d/as_1/opencode"), "an earlier assignment's own folders stay as recorded");
        assert!(value("core/instructions").contains(CONFIG_1), "so do its rendered harness's");
        assert_eq!(value("core/date"), "\"Fri Nov 06 2026\"");
        assert_eq!(value("core/skill-guidance"), json!([{ "id": "orx-alpha", "name": "orx-alpha", "description": "A skill." }]).to_string(), "a value nothing changed keeps its key");
        assert_eq!(after.len(), 4, "the old keys are gone");
        // No write-ahead log in what goes to the container: one file.
        assert!(!out.join("opencode.db-wal").exists());
        // Its text, for the scan.
        let texts = std::fs::read_to_string(out.join("texts.jsonl")).unwrap();
        assert!(texts.contains("Look around.") && texts.contains("session_message.data"));
    }

    #[test]
    fn the_turns_own_rendered_harness_is_substituted_but_an_earlier_ones_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in");
        std::fs::create_dir_all(&input).unwrap();
        // A store whose last instructions came from this very assignment's folder (as a restore
        // of the same assignment's own start would see) moves with it.
        a_store(&input, WS, CONFIG_2, "/t", "Thu Nov 05 2026");
        let out = dir.path().join("out");
        run(&input, &out, &Params { session: "ses_mros1".into(), rewrite: true, substitutions: subs(), today: None }).unwrap();
        let all = read(&out.join("opencode.db"), "SELECT value FROM instruction_blob").join("\n");
        assert!(all.contains("/work/assignment/harness/opencode/AGENTS.md") && !all.contains(CONFIG_2));
    }

    #[test]
    fn a_store_a_restore_doesnt_know_is_refused() {
        let cases: [(&str, &str); 5] = [
            ("CREATE TRIGGER t AFTER UPDATE ON project BEGIN DELETE FROM session_v2; END;", "trigger"),
            ("CREATE VIEW v AS SELECT * FROM project;", "view"),
            ("CREATE TABLE w (a text PRIMARY KEY, b text) WITHOUT ROWID;", "no row ids"),
            ("UPDATE instruction_blob SET value = '\"Wed Nov 04 2026\"' WHERE value = '\"Thu Nov 05 2026\"';", "isn't keyed"),
            ("DROP TABLE instruction_state;", "no instruction_state"),
        ];
        for (sql, why) in cases {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join("in");
            std::fs::create_dir_all(&input).unwrap();
            let db = a_store(&input, WS, CONFIG_1, "/t", "Thu Nov 05 2026");
            Connection::open(&db).unwrap().execute_batch(sql).unwrap();
            let e = run(&input, &dir.path().join("out"), &Params { session: "ses_mros1".into(), rewrite: true, substitutions: subs(), today: None }).unwrap_err();
            assert!(format!("{e:#}").contains(why), "{sql}: {e:#}");
        }
        // A key another table names, which a restore wouldn't rewrite there.
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in");
        std::fs::create_dir_all(&input).unwrap();
        let db = a_store(&input, WS, CONFIG_1, "/t", "Thu Nov 05 2026");
        let env_key: String = Connection::open(&db).unwrap().query_row("SELECT hash FROM instruction_blob WHERE value LIKE '%Working directory%'", [], |r| r.get(0)).unwrap();
        Connection::open(&db).unwrap().execute("INSERT INTO session_message VALUES ('msg_3', 'ses_mros1', 'x', 3, 1, 1, ?1)", [format!("{{\"ref\":\"{env_key}\"}}")]).unwrap();
        let e = run(&input, &dir.path().join("out"), &Params { session: "ses_mros1".into(), rewrite: true, substitutions: subs(), today: None }).unwrap_err();
        assert!(format!("{e:#}").contains("names an instruction value's key"), "{e:#}");
        // A substitution that JSON text would hold escaped.
        let e = run(&input, &dir.path().join("out2"), &Params { session: "s".into(), rewrite: true, substitutions: vec![("/a\"b".into(), "/c".into())], today: None }).unwrap_err();
        assert!(format!("{e:#}").contains("quotes"));
        // Not a database at all.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("in")).unwrap();
        std::fs::write(dir.path().join("in/opencode.db"), b"not sqlite at all, but long enough to have a header of sorts.................................................................").unwrap();
        assert!(run(&dir.path().join("in"), &dir.path().join("out"), &Params::default()).is_err());
    }

    #[test]
    fn reading_a_store_reports_whether_it_holds_the_session_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in");
        std::fs::create_dir_all(&input).unwrap();
        let db = a_store(&input, WS, CONFIG_1, "/t", "Thu Nov 05 2026");
        let before = std::fs::read(&db).unwrap();
        let report = run(&input, &dir.path().join("out"), &Params { session: "ses_other".into(), ..Default::default() }).unwrap();
        assert_eq!(report["holds"], false);
        assert_eq!(report["sessions"], 1);
        assert!(report.get("rewritten").is_none() && !dir.path().join("out/opencode.db").exists());
        assert_eq!(read(&db, "SELECT directory FROM session_v2"), [WS]);
        let _ = before;
    }

    #[test]
    fn keys_moved_onto_each_others_old_keys_move_once() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let remap: BTreeMap<String, String> = [(a.clone(), b.clone()), (b.clone(), a.clone())].into_iter().collect();
        assert_eq!(remap_keys(&format!("{{\"x\":\"{a}\",\"y\":\"{b}\"}}"), &remap), format!("{{\"x\":\"{b}\",\"y\":\"{a}\"}}"));
        assert_eq!(remap_keys(&format!("{a}0"), &remap), format!("{a}0"), "a longer run of hex digits is not a key");
        assert!(names_any(&format!("ref {a}."), &[a.as_str()].into_iter().collect()));
        assert!(!names_any(&format!("ref {a}f."), &[a.as_str()].into_iter().collect()));
    }

    /// A real OpenCode store, read and rewritten by this SQLite: `MROS_TEST_OPENCODE_STORE` names a
    /// folder holding `in/` (its database and log) and `params.json`; the answers go in `out/`.
    #[test]
    #[ignore = "reads a store a real OpenCode wrote, named by MROS_TEST_OPENCODE_STORE"]
    fn a_real_opencode_store_reads_and_rewrites_as_opencode_keys_it() {
        let dir = std::path::PathBuf::from(std::env::var("MROS_TEST_OPENCODE_STORE").expect("MROS_TEST_OPENCODE_STORE"));
        let params: Params = serde_json::from_slice(&std::fs::read(dir.join("params.json")).unwrap()).unwrap();
        let report = run(&dir.join("in"), &dir.join("out"), &params).unwrap();
        println!("{report}");
        assert_eq!(report["holds"], true);
    }

    #[tokio::test]
    async fn examine_hands_back_the_report_the_text_and_the_rewritten_store() {
        let dir = tempfile::tempdir().unwrap();
        let db = a_store(dir.path(), WS, CONFIG_1, "/t", "Thu Nov 05 2026");
        let bytes = std::fs::read(&db).unwrap();
        let wal = std::fs::read(dir.path().join("opencode.db-wal")).ok();
        let x = examine(&bytes, wal.as_deref(), &Params { session: "ses_mros1".into(), rewrite: true, substitutions: subs(), today: None }).await.unwrap();
        assert_eq!(x.report["holds"], true);
        assert!(x.texts.iter().any(|(p, t)| p == "session_v2.directory" && t == WS));
        assert!(x.db.as_ref().is_some_and(|d| d.starts_with(b"SQLite format 3\0")));
        let refused = examine(b"not a database", None, &Params::default()).await;
        assert!(refused.is_err());
    }
}
