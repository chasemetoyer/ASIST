//! Secret values (API keys and tokens) live in the macOS login Keychain, never in the
//! store. One generic-password item per data directory holds them all as a JSON map,
//! so a rebuilt (re-signed) app asks for Keychain access once rather than once per
//! secret. The store keeps only names and metadata, and the API never returns a value.
//!
//! Values are cached in memory after the first read. The Keychain lets only the build
//! that created the item read it silently: after an update, macOS asks once (choose
//! Always Allow). A refusal is remembered until the user retries, so the dialog does
//! not return for every log view. The item is rewritten, never deleted, because a
//! later build is not its owner and may not delete it.
//!
//! Tests use an owner-only file instead (`MROS_SECRET_STORE=file`); a macOS release
//! build refuses that.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The Keychain item's service; its account names the data directory.
pub const KEYCHAIN_SERVICE: &str = "com.metoyer.mros";

enum Backend {
    #[cfg(target_os = "macos")]
    Keychain { account: String },
    File { path: PathBuf },
}

enum Cache {
    Empty,
    Loaded(BTreeMap<String, String>),
    /// The last read failed (e.g. the Keychain dialog was declined); kept until `retry`.
    Failed(String),
}

pub struct SecretStore {
    backend: Backend,
    cache: Mutex<Cache>,
}

/// Separate data directories (a test store, the real store) never share secrets.
fn account_for(data_dir: &Path) -> String {
    let canonical = data_dir.canonicalize().unwrap_or_else(|_| data_dir.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let short: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("secrets:{short}")
}

#[cfg(target_os = "macos")]
mod keychain {
    use anyhow::{anyhow, Result};
    #[cfg(test)]
    use security_framework::passwords::delete_generic_password;
    use security_framework::passwords::{get_generic_password, set_generic_password};

    const ITEM_NOT_FOUND: i32 = -25300;

    fn explain(code: i32) -> &'static str {
        match code {
            -128 => "access was denied in the Keychain dialog",
            -25293 => "Keychain authorization failed",
            -25308 => "the Keychain needs your confirmation, but MROS cannot show the dialog now",
            -25291 => "no Keychain is available",
            -25244 => "this MROS build is not the Keychain item's owner",
            _ => "Keychain error",
        }
    }

    pub fn read(service: &str, account: &str) -> Result<Option<Vec<u8>>> {
        match get_generic_password(service, account) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(anyhow!("{} ({})", explain(e.code()), e.code())),
        }
    }

    pub fn write(service: &str, account: &str, bytes: &[u8]) -> Result<()> {
        set_generic_password(service, account, bytes).map_err(|e| anyhow!("{} ({})", explain(e.code()), e.code()))
    }

    /// Only for the opt-in probe test: MROS itself rewrites its item and never deletes it.
    #[cfg(test)]
    pub fn delete(service: &str, account: &str) -> Result<()> {
        match delete_generic_password(service, account) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
            Err(e) => Err(anyhow!("{} ({})", explain(e.code()), e.code())),
        }
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp).with_context(|| format!("writing {}", tmp.display()))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl SecretStore {
    /// The Keychain, unless `MROS_SECRET_STORE=file` in a debug build (tests).
    pub fn for_data_dir(data_dir: &Path) -> Result<SecretStore> {
        let file = SecretStore::file(data_dir.join("secrets.json"));
        match std::env::var("MROS_SECRET_STORE").unwrap_or_default().as_str() {
            "file" if cfg!(debug_assertions) || !cfg!(target_os = "macos") => Ok(file),
            "file" => bail!("MROS_SECRET_STORE=file is only for tests; this build keeps secrets in the Keychain"),
            "" | "keychain" => {
                #[cfg(target_os = "macos")]
                return Ok(SecretStore { backend: Backend::Keychain { account: account_for(data_dir) }, cache: Mutex::new(Cache::Empty) });
                #[cfg(not(target_os = "macos"))]
                return Ok(file);
            }
            other => bail!("unknown MROS_SECRET_STORE {other:?}: use keychain or file"),
        }
    }

    pub fn file(path: PathBuf) -> SecretStore {
        SecretStore { backend: Backend::File { path }, cache: Mutex::new(Cache::Empty) }
    }

    /// `keychain` or `file`, recorded in run manifests and shown on the Environment page.
    pub fn kind(&self) -> &'static str {
        match self.backend {
            #[cfg(target_os = "macos")]
            Backend::Keychain { .. } => "keychain",
            Backend::File { .. } => "file",
        }
    }

    pub fn describe(&self) -> Value {
        match &self.backend {
            #[cfg(target_os = "macos")]
            Backend::Keychain { account } => json!({ "kind": "keychain", "service": KEYCHAIN_SERVICE, "account": account,
                "detail": "login Keychain, one item for this data directory" }),
            Backend::File { path } => json!({ "kind": "file", "path": path, "detail": "owner-only file (tests only)" }),
        }
    }

    fn load(&self) -> Result<BTreeMap<String, String>> {
        let bytes = match &self.backend {
            #[cfg(target_os = "macos")]
            Backend::Keychain { account } => keychain::read(KEYCHAIN_SERVICE, account)?,
            Backend::File { path } => match std::fs::read(path) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
            },
        };
        match bytes {
            None => Ok(BTreeMap::new()),
            Some(bytes) => serde_json::from_slice(&bytes).context("the secret store item is not valid JSON"),
        }
    }

    fn save(&self, map: &BTreeMap<String, String>) -> Result<()> {
        let bytes = serde_json::to_vec(map)?;
        match &self.backend {
            #[cfg(target_os = "macos")]
            Backend::Keychain { account } => keychain::write(KEYCHAIN_SERVICE, account, &bytes),
            Backend::File { path } => write_private(path, &bytes),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Cache> {
        self.cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Every stored value, from the cache after the first read.
    pub fn all(&self) -> Result<BTreeMap<String, String>> {
        self.cached(|map| map.clone())
    }

    /// Reads the cached values (loading them once), without copying them all: I1.3a found every
    /// signature check copying the whole map to read one key.
    fn cached<T>(&self, read: impl FnOnce(&BTreeMap<String, String>) -> T) -> Result<T> {
        let mut cache = self.lock();
        if matches!(*cache, Cache::Empty) {
            *cache = match self.load() {
                Ok(map) => Cache::Loaded(map),
                Err(e) => Cache::Failed(format!("{e:#}")),
            };
        }
        match &*cache {
            Cache::Loaded(map) => Ok(read(map)),
            Cache::Failed(e) => bail!("{e}; retry from the Environment page"),
            Cache::Empty => unreachable!(),
        }
    }

    /// Forgets a failed read so the next one asks the Keychain again.
    pub fn retry(&self) -> Result<usize> {
        *self.lock() = Cache::Empty;
        Ok(self.all()?.len())
    }

    /// `(name, value)` pairs for redacting output; values shorter than the redaction
    /// minimum are filtered by `procs::redact` itself.
    pub fn pairs(&self) -> Result<Vec<(String, String)>> {
        Ok(self.all()?.into_iter().collect())
    }

    /// The names of stored variables and credentials; MROS's own reserved entries
    /// (see `integrity`) are never listed.
    pub fn names(&self) -> Result<Vec<String>> {
        Ok(self.all()?.into_keys().filter(|k| !crate::integrity::is_reserved(k)).collect())
    }

    pub fn get(&self, name: &str) -> Result<Option<String>> {
        self.cached(|map| map.get(name).cloned())
    }

    /// Writes the changes, then reads the item back from the backend (not the cache)
    /// and checks every changed value before the cache is updated.
    fn update(&self, change: impl FnOnce(&mut BTreeMap<String, String>)) -> Result<()> {
        let mut cache = self.lock();
        let mut map = self.load()?;
        change(&mut map);
        self.save(&map)?;
        let stored = self.load()?;
        if stored != map {
            bail!("the secret store did not keep the values written to it");
        }
        *cache = Cache::Loaded(map);
        Ok(())
    }

    pub fn set(&self, name: &str, value: &str) -> Result<()> {
        self.set_many(&[(name.to_string(), value.to_string())])
    }

    pub fn set_many(&self, items: &[(String, String)]) -> Result<()> {
        if items.iter().any(|(_, v)| v.is_empty()) {
            bail!("a secret value cannot be empty");
        }
        self.update(|map| {
            for (k, v) in items {
                map.insert(k.clone(), v.clone());
            }
        })
    }

    pub fn remove(&self, name: &str) -> Result<bool> {
        let present = self.all()?.contains_key(name);
        if present {
            self.update(|map| {
                map.remove(name);
            })?;
        }
        Ok(present)
    }
}

/// Moves values a milestone-1 store kept in plaintext into the secret store, once.
/// Every value is written and read back before it is blanked in SQLite, and the
/// database is then rebuilt so the plaintext survives neither in freed pages nor in
/// the write-ahead log. If any step fails the plaintext stays put: nothing is lost.
pub fn migrate_plaintext(store: &crate::store::Store, secrets: &SecretStore, db: &Path) -> Result<Option<Value>> {
    let plain = store.plaintext_env()?;
    if plain.is_empty() {
        return Ok(None);
    }
    secrets.set_many(&plain).context("writing to the secret store")?;
    let keys: Vec<String> = plain.iter().map(|(k, _)| k.clone()).collect();
    store.blank_env_values(&keys, secrets.kind())?;
    let on_disk: Vec<u8> = ["", "-wal"]
        .iter()
        .filter_map(|suffix| std::fs::read(format!("{}{suffix}", db.display())).ok())
        .flatten()
        .collect();
    let still_on_disk: Vec<&String> = plain
        .iter()
        .filter(|(_, v)| v.len() >= 8 && on_disk.windows(v.len()).any(|w| w == v.as_bytes()))
        .map(|(k, _)| k)
        .collect();
    // Older copies of the database are reported, never deleted: that is the user's call.
    let backups: Vec<String> = std::fs::read_dir(db.parent().unwrap_or(Path::new(".")).join("backups"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| backup_has_plaintext(p))
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    Ok(Some(json!({
        "moved": keys, "to": secrets.kind(), "at": crate::store::now_ms(),
        "scrubbed": still_on_disk.is_empty(), "stillOnDisk": still_on_disk,
        "backupsWithPlaintext": backups,
    })))
}

fn backup_has_plaintext(path: &Path) -> bool {
    let Ok(conn) = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return false;
    };
    conn.query_row("SELECT COUNT(*) FROM env_vars WHERE value != ''", [], |r| r.get::<_, i64>(0)).map(|n| n > 0).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_store_round_trips_and_is_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secrets.json");
        let store = SecretStore::file(path.clone());
        assert!(store.all().unwrap().is_empty());
        store.set("MODEL_API_KEY", "fake-value-for-tests-1").unwrap();
        store.set_many(&[("A_KEY".into(), "fake-value-for-tests-2".into())]).unwrap();
        // A second instance reads what the first wrote.
        let other = SecretStore::file(path.clone());
        assert_eq!(other.get("MODEL_API_KEY").unwrap().as_deref(), Some("fake-value-for-tests-1"));
        assert_eq!(other.names().unwrap(), vec!["A_KEY".to_string(), "MODEL_API_KEY".to_string()]);
        assert!(store.remove("A_KEY").unwrap());
        assert!(!store.remove("A_KEY").unwrap());
        assert!(store.set("EMPTY", "").is_err());
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn migration_moves_plaintext_values_and_reports_backups() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("mros.db");
        let secret = "fake-value-for-tests-migrate-9z8y";
        let store = crate::store::Store::open(&db).unwrap();
        // milestone-1 shape: a plaintext value in env_vars, and a backup holding it too.
        std::fs::create_dir_all(dir.path().join("backups")).unwrap();
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute("INSERT INTO env_vars (key, value, updated_at) VALUES ('WANDB_API_KEY', ?1, 1)", [secret]).unwrap();
            // A consistent copy, as `sqlite3 .backup` made for milestone 1.1 (a plain file
            // copy would miss rows still in the write-ahead log).
            let backup = dir.path().join("backups").join("old.db");
            conn.execute("VACUUM INTO ?1", [backup.to_string_lossy()]).unwrap();
        }
        let secrets = SecretStore::file(dir.path().join("secrets.json"));
        let report = migrate_plaintext(&store, &secrets, &db).unwrap().unwrap();
        assert_eq!(report["moved"], json!(["WANDB_API_KEY"]));
        assert_eq!(report["scrubbed"], json!(true));
        assert_eq!(report["backupsWithPlaintext"].as_array().unwrap().len(), 1);
        assert_eq!(secrets.get("WANDB_API_KEY").unwrap().as_deref(), Some(secret));
        assert!(store.plaintext_env().unwrap().is_empty());
        assert!(migrate_plaintext(&store, &secrets, &db).unwrap().is_none(), "runs once");
    }

    #[test]
    fn data_directories_get_distinct_keychain_accounts() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        assert_ne!(account_for(a.path()), account_for(b.path()));
        assert_eq!(account_for(a.path()), account_for(a.path()));
        assert!(account_for(a.path()).starts_with("secrets:"));
    }

    /// Opt-in, touches the login Keychain with a throwaway item:
    /// `MROS_KEYCHAIN_PROBE=write|read|delete cargo test --lib keychain_probe -- --ignored --nocapture`.
    /// `read` runs with user interaction disabled, so instead of showing a dialog it
    /// reports whether macOS would ask (e.g. after a rebuild changed the binary).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn keychain_probe() {
        use security_framework::os::macos::keychain::SecKeychain;
        let (service, account) = ("com.metoyer.mros.probe", "probe");
        match std::env::var("MROS_KEYCHAIN_PROBE").unwrap_or_default().as_str() {
            "write" => {
                keychain::write(service, account, b"throwaway probe value").unwrap();
                println!("probe: written");
            }
            "read" => {
                let _no_dialogs = SecKeychain::disable_user_interaction().unwrap();
                match keychain::read(service, account) {
                    Ok(Some(_)) => println!("probe: readable without a dialog"),
                    Ok(None) => println!("probe: no item"),
                    Err(e) => println!("probe: {e}"),
                }
            }
            "delete" => {
                keychain::delete(service, account).unwrap();
                println!("probe: deleted");
            }
            other => panic!("set MROS_KEYCHAIN_PROBE to write, read or delete (got {other:?})"),
        }
    }
}
