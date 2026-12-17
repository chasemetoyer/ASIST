//! Where MROS keeps its state. Deliberately disjoint from OpenResearch's
//! `~/.config/openresearch` and `~/.local/share/openresearch`.
use std::path::PathBuf;

/// `MROS_DATA_DIR`, else `~/Library/Application Support/MROS` on macOS and the XDG data dir elsewhere.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MROS_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MROS")
}

pub fn db_path() -> PathBuf {
    data_dir().join("mros.db")
}

/// Milestone-1 log location; older runs keep pointing here.
pub fn run_logs_dir() -> PathBuf {
    data_dir().join("run-logs")
}

/// One directory per run: `manifest.json`, `output.log`, `exit-code`, `result.json`, `source.patch`.
pub fn run_dir(run_id: &str) -> PathBuf {
    data_dir().join("runs").join(run_id)
}

/// The API token every `/api` request must carry (owner-only file).
pub fn token_path() -> PathBuf {
    data_dir().join("api-token")
}

pub fn artifacts_dir(project_id: &str) -> PathBuf {
    data_dir().join("artifacts").join(project_id)
}

/// Creates the data directory owner-only: the store holds API keys.
pub fn ensure_data_dir() -> std::io::Result<PathBuf> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    std::fs::create_dir_all(run_logs_dir())?;
    std::fs::create_dir_all(dir.join("runs"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}
