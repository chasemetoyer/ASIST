//! The test harness shared by the end-to-end test files: the real `mros up` binary on a
//! temp data directory and an ephemeral port, driven over its API as a client or as you.
#![allow(dead_code)]
pub mod models;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct Server {
    pub child: Child,
    pub port: u16,
    pub token: String,
    /// The in-memory secret only the person at the window (or the `mros up` URL) has.
    pub presence: String,
    pub data: PathBuf,
    /// Every request this test made, as `METHOD /path`.
    pub asked: Mutex<Vec<String>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // A test that fails while an assignment runs would leave its process running: the
        // assignment outlives its server by design (a restarted MROS adopts it), and no
        // server comes back for a test's temporary folder.
        if std::thread::panicking() {
            stop_assignments_of(&self.data);
        }
    }
}

/// Kills the process group of every process whose command line names `data` (each
/// assignment's outer shell does, and leads its own group), then any straggler.
fn stop_assignments_of(data: &Path) {
    let data = data.to_string_lossy().to_string();
    let group_of = |pid: &str| {
        Command::new("/bin/ps").args(["-o", "pgid=", "-p", pid]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|g| !g.is_empty())
    };
    let own = group_of(&std::process::id().to_string());
    let found = Command::new("/usr/bin/pgrep").args(["-f", &data]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    for pid in found.split_whitespace() {
        if let Some(group) = group_of(pid).filter(|g| Some(g) != own.as_ref() && g.parse::<u32>().map_or(false, |g| g > 1)) {
            let _ = Command::new("/bin/kill").args(["-KILL", &format!("-{group}")]).stderr(Stdio::null()).status();
        }
    }
    let _ = Command::new("/usr/bin/pkill").args(["-KILL", "-f", &data]).status();
    // No server is left to release the assignments' private temporary folders, and none
    // will sweep them at its next start.
    if let Some(root) = tmp_root_of(Path::new(&data)) {
        let _ = std::fs::remove_dir_all(root);
    }
}

/// MROS's private temporary folder for a data dir: `/private/tmp/mros-<uid>/<sha8>`.
pub fn tmp_root_of(data: &Path) -> Option<PathBuf> {
    let uid = Command::new("/usr/bin/id").arg("-u").output().ok()?;
    let uid: u32 = String::from_utf8_lossy(&uid.stdout).trim().parse().ok()?;
    let data = std::fs::canonicalize(data).unwrap_or_else(|_| data.to_path_buf());
    let digest = Sha256::digest(data.to_string_lossy().as_bytes());
    let short: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    Some(PathBuf::from(format!("/private/tmp/mros-{uid}")).join(short))
}

/// Every file under `dir`, recursively.
pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(e.path());
            } else {
                out.push(e.path());
            }
        }
    }
    out
}

/// A small stand-in for OpenResearch's `agent-skills`: two packages (one with a script) and
/// the overview `SKILL.md` beside them. Returns the skills folder.
pub fn skill_fixture(dir: &Path) -> PathBuf {
    let skills = dir.join("agent-skills");
    std::fs::create_dir_all(skills.join("orx-alpha/scripts")).unwrap();
    std::fs::create_dir_all(skills.join("orx-beta")).unwrap();
    std::fs::write(skills.join("orx-alpha/SKILL.md"), "---\nname: orx-alpha\ndescription: MROS-SKILL-CANARY alpha lists runs\n---\n# Alpha\nMROS-SKILL-BODY-ALPHA\nRun `orx runs --experiment e1`, then:\n```bash\norx logs r1 | tail\norx frobnicate --now\n```\nThe orx can also wait.\n").unwrap();
    std::fs::write(skills.join("orx-alpha/scripts/plot.py"), "print('alpha')\n").unwrap();
    std::fs::write(skills.join("orx-beta/SKILL.md"), "---\nname: orx-beta\ndescription: beta reads logs\n---\nUse `orx logs <run>`.\n").unwrap();
    std::fs::write(dir.join("SKILL.md"), "---\nname: orx\ndescription: the overview\n---\nLoad `orx skill` first.\n").unwrap();
    skills
}

/// R1.7: the same, each skill package with a file Harness² doesn't carry (a reference file).
pub fn skill_fixture_with_references(dir: &Path) -> PathBuf {
    let skills = skill_fixture(dir);
    std::fs::create_dir_all(skills.join("orx-alpha/references")).unwrap();
    std::fs::create_dir_all(skills.join("orx-beta/references")).unwrap();
    std::fs::write(skills.join("orx-alpha/references/guide.md"), "# How alpha lists runs\n").unwrap();
    std::fs::write(skills.join("orx-beta/references/notes.md"), "# How beta reads logs\n").unwrap();
    skills
}

/// Whether `bin` is on PATH, found without running it: some CLIs write into your home even
/// for `--version` (OpenCode rewrites its log in `~/.local/share/opencode`).
pub fn on_path(bin: &str) -> bool {
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file())).unwrap_or(false)
}

pub fn start_server(data: &Path, env: &[(&str, &str)]) -> Server {
    std::fs::create_dir_all(data).unwrap();
    let stderr = std::fs::OpenOptions::new().create(true).append(true).open(data.join("server-stderr.log")).unwrap();
    // `MROS_TEST_BIN`: another MROS build to start instead (R1.0a's refactor guard compares two).
    let mut command = Command::new(std::env::var("MROS_TEST_BIN").unwrap_or_else(|_| env!("CARGO_BIN_EXE_mros").to_string()));
    command
        .args(["up", "--port", "0", "--no-browser"])
        .env("MROS_DATA_DIR", data)
        .env("MROS_NO_DEMO", "1")
        // Tests never touch the login Keychain.
        .env("MROS_SECRET_STORE", "file")
        // Debug builds only: print the presence secret so tests can act as the user.
        .env("MROS_TEST_SHOW_PRESENCE", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr));
    for (k, v) in env {
        command.env(k, v);
    }
    let mut child = command.spawn().unwrap();
    // Read both startup lines: dropping the pipe early would make the second write fail.
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let (mut first, mut second) = (String::new(), String::new());
    reader.read_line(&mut first).unwrap();
    reader.read_line(&mut second).unwrap();
    std::thread::spawn(move || {
        let mut sink = String::new();
        let _ = reader.read_to_string(&mut sink);
    });
    let port = first.split("127.0.0.1:").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|p| p.parse().ok()).expect(&first);
    let token = std::fs::read_to_string(data.join("api-token")).unwrap().trim().to_string();
    let presence = second.split("presence=").nth(1).map(|p| p.trim().to_string()).expect(&second);
    Server { child, port, token, presence, data: data.to_path_buf(), asked: Mutex::new(vec![]) }
}

impl Server {
    pub fn kill9(&mut self) {
        let _ = self.child.kill(); // SIGKILL: no shutdown code runs
        let _ = self.child.wait();
    }

    pub fn terminate(&mut self) {
        let _ = Command::new("kill").args(["-TERM", &self.child.id().to_string()]).status();
        let _ = self.child.wait();
    }

    pub fn raw(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&str>) -> (u16, String) {
        self.asked.lock().unwrap().push(format!("{method} {path}"));
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut request = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
            request.push_str(&format!("Host: 127.0.0.1:{}\r\n", self.port));
        }
        for (k, v) in headers {
            request.push_str(&format!("{k}: {v}\r\n"));
        }
        if let Some(b) = body {
            request.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", b.len()));
        }
        request.push_str("\r\n");
        request.push_str(body.unwrap_or(""));
        stream.write_all(request.as_bytes()).unwrap();
        let mut raw = String::new();
        let _ = stream.read_to_string(&mut raw);
        let status = raw.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        (status, raw.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default())
    }

    pub fn call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let body = body.map(|b| b.to_string());
        let (status, text) = self.raw(method, path, &[("x-mros-token", &self.token)], body.as_deref());
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    pub fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, value) = self.call(method, path, body);
        assert!(status < 400, "{method} {path} -> {status}: {value}");
        value
    }

    /// As the person at the window: the API token and the presence secret.
    pub fn user_call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let body = body.map(|b| b.to_string());
        let (status, text) = self.raw(method, path, &[("x-mros-token", &self.token), ("x-mros-presence", &self.presence)], body.as_deref());
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    pub fn user(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, value) = self.user_call(method, path, body);
        assert!(status < 400, "{method} {path} (with presence) -> {status}: {value}");
        value
    }

    pub fn db_bytes(&self) -> Vec<u8> {
        ["mros.db", "mros.db-wal"].iter().filter_map(|f| std::fs::read(self.data.join(f)).ok()).flatten().collect()
    }

    pub fn project(&self, name: &str) -> (String, PathBuf) {
        let p = self.ok("POST", "/api/projects", Some(json!({ "name": name })))["project"].clone();
        (p["id"].as_str().unwrap().to_string(), PathBuf::from(p["path"].as_str().unwrap()))
    }

    pub fn experiment(&self, project: &str, title: &str, command: &str, config: Value, seed: Option<i64>) -> String {
        let body = json!({ "title": title, "command": command, "config": config, "seed": seed });
        self.ok("POST", &format!("/api/projects/{project}/experiments"), Some(body))["experiment"]["id"].as_str().unwrap().to_string()
    }

    pub fn start_run(&self, experiment: &str) -> String {
        self.ok("POST", &format!("/api/experiments/{experiment}/runs"), None)["run"]["id"].as_str().unwrap().to_string()
    }

    pub fn run(&self, id: &str) -> Value {
        self.ok("GET", &format!("/api/runs/{id}"), None)["run"].clone()
    }

    pub fn wait_run(&self, id: &str, what: &str, until: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let run = self.run(id);
            if until(&run) {
                return run;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}: {run}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn log(&self, id: &str) -> String {
        self.ok("GET", &format!("/api/runs/{id}/log"), None)["text"].as_str().unwrap().to_string()
    }
}

pub fn finished(run: &Value) -> bool {
    !matches!(run["status"].as_str(), Some("queued") | Some("running"))
}

pub fn pid_alive(pid: i64) -> bool {
    Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

pub fn sha256_file(path: &Path) -> String {
    Sha256::digest(std::fs::read(path).unwrap()).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@localhost"]).args(args).current_dir(dir).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}


pub fn sql(s: &Server, statement: &str, params: &[&dyn rusqlite::ToSql]) {
    let conn = rusqlite::Connection::open(s.data.join("mros.db")).unwrap();
    conn.busy_timeout(Duration::from_secs(5)).unwrap();
    conn.execute(statement, params).unwrap();
}
