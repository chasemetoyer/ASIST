//! MROS's macOS sandbox around agent runtimes (S2.1).
//!
//! Every assignment's runtime runs under `sandbox-exec` with a Seatbelt profile generated
//! here, and the agent's own commands inherit it. The profile starts from `(allow default)`
//! and denies by family, as probed in `docs/SUPERAGENT-ADAPTERS.md` ("The sandbox probes"):
//! - **Files.** Nothing under `/Users`, `/Volumes`, the shared temp folders or MROS's data
//!   folder is readable, and nothing anywhere is writable, except the paths given here.
//!   Paths that must stay out of reach inside those (secrets, your preferences, runtime
//!   configuration, instruction files, a workspace's git configuration, OpenResearch) are
//!   denied again last, because the last matching rule wins.
//! - **Other processes:** none can be listed or signalled, and launchd takes no jobs.
//! - **System services that act outside the sandbox:** LaunchServices, Apple Events, the
//!   clipboard, preferences (`cfprefsd`), privacy prompts, Spotlight, the window server,
//!   and the Keychain unless the runtime's sign-in lives there. On macOS 27 a process
//!   denied `cfprefsd` reads preference files itself, so your Preferences folder is
//!   hidden as well.
//! - **Network:** only the loopback ports given here (the egress proxy, the gateway, the
//!   agent API), unix sockets in the private temp folder, and no listening except on one
//!   given port. A bind rule pins the port but not the address, so that port is reachable
//!   from the LAN: a recorded limit.
//!
//! Any system service not on the list stays reachable; the leak tests re-check the list.
//! Every deny rule carries `(with message "mros:<tag>")`, so the kernel's record of a
//! denial names the assignment.
use anyhow::{bail, Context, Result};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// Folders whose contents are unreadable unless a rule allows them.
const DENIED_ROOTS: &[&str] = &["/Users", "/Volumes", "/private/tmp", "/private/var/folders"];

/// In your home: never readable or writable from a sandbox, even under an allowed folder
/// (credentials, any app's preferences, and OpenResearch's data). A trailing `/` marks a
/// folder and its contents. Everything else in your home is unreadable anyway unless a
/// runtime's rules allow it. Preferences are here because on macOS 27 a process denied
/// `cfprefsd` reads their files itself (see `DENIED_SERVICES`).
const HIDDEN_IN_HOME: &[&str] = &[
    ".ssh/",
    ".gnupg/",
    ".aws/",
    ".azure/",
    ".kube/",
    ".docker/",
    ".netrc",
    ".git-credentials",
    ".pypirc",
    ".npmrc",
    ".config/gh/",
    ".config/gcloud/",
    ".cache/huggingface/",
    "Library/Preferences/",
    ".config/openresearch/",
    ".local/share/openresearch/",
    ".cache/openresearch/",
    ".openresearch/",
    "Library/Application Support/OpenResearch/",
];

/// In your home: runtime configuration, hooks, skills, instructions and shell startup
/// files. A sandbox never writes them: what an agent wrote there would run, outside any
/// sandbox, the next time you used that tool yourself.
const PROTECTED_IN_HOME: &[&str] = &[
    ".claude.json",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".claude/CLAUDE.md",
    ".claude/skills/",
    ".claude/agents/",
    ".claude/commands/",
    ".claude/plugins/",
    ".claude/hooks/",
    ".claude/shell-snapshots/",
    ".codex/config.toml",
    ".codex/AGENTS.md",
    ".codex/prompts/",
    ".codex/skills/",
    ".codex/rules/",
    ".codex/shell_snapshots/",
    ".agents/",
    ".config/opencode/",
    ".config/git/",
    ".gitconfig",
    ".zshenv",
    ".zprofile",
    ".zshrc",
    ".zlogin",
    ".bashrc",
    ".bash_profile",
    ".profile",
    "Library/LaunchAgents/",
    "Library/Preferences/",
];

/// In a workspace: what a runtime would load as its configuration, skills or
/// instructions. Hidden (read- and write-denied), so a project's committed files never
/// join the pinned harness unannounced, and an agent can't change its own harness. Each
/// runtime was checked to run normally without them (`docs/SUPERAGENT-ADAPTERS.md`).
pub(crate) const HIDDEN_IN_WORKSPACE: &[&str] = &[".claude/", ".codex/", ".agents/", ".opencode/", ".mcp.json", "opencode.json", "opencode.jsonc"];

/// In a workspace: what git would run. Write-denied (git still reads them), so an agent
/// can't plant a command that MROS's git, or yours, would run. `.git` itself is protected
/// as an entry, so it can't be swapped for another, while commits still write inside it.
const PROTECTED_IN_WORKSPACE: &[&str] = &[".git", ".git/config", ".git/hooks/", ".git/info/", ".git/objects/info/alternates"];

/// Instruction files a runtime loads from any folder of a workspace (hidden too).
const INSTRUCTION_FILES: &str = "(AGENTS|CLAUDE)(\\.local)?\\.md";

/// Whether a file name is one of `INSTRUCTION_FILES`, in any case: on macOS's usual
/// case-insensitive volumes `agents.md` is what a runtime opening `AGENTS.md` reads.
/// (Seatbelt's own rules matched every case variant there; checked by the leak tests.)
pub(crate) fn is_instruction_file(name: &str) -> bool {
    ["agents.md", "claude.md", "agents.local.md", "claude.local.md"].contains(&name.to_ascii_lowercase().as_str())
}

/// System services that act outside the sandbox (opening apps and URLs, scripting other
/// apps, the clipboard, any app's preferences, privacy prompts, Spotlight, the screen,
/// notifications, iCloud Drive). On macOS 27 (probed on 27.2.1) a process denied
/// `cfprefsd` reads preference files itself, finding your home through the user database
/// rather than `HOME`, so your Preferences folder is hidden too (`HIDDEN_IN_HOME`). Both
/// are needed there: with a folder covering it allowed, the hidden folder alone left the
/// settings to `cfprefsd`, and the `cfprefsd` denial alone left them to the process.
const DENIED_SERVICES: &[&str] = &[
    "com.apple.coreservices.launchservicesd",
    "com.apple.coreservices.appleevents",
    "com.apple.pasteboard.1",
    "com.apple.cfprefsd.agent",
    "com.apple.cfprefsd.daemon",
    "com.apple.tccd",
    "com.apple.tccd.system",
    "com.apple.metadata.mds",
    "com.apple.windowserver.active",
    "com.apple.dock.server",
    "com.apple.usernoted.client",
    "com.apple.coreservices.sharedfilelistd.xpc",
];
const DENIED_SERVICE_PATTERNS: &[&str] = &["^com\\.apple\\.lsd\\.", "^com\\.apple\\.bird", "^com\\.apple\\.metadata\\."];
/// The Keychain, denied unless a runtime's sign-in lives there.
const KEYCHAIN_SERVICES: &[&str] = &["com.apple.SecurityServer", "com.apple.securityd.xpc", "com.apple.security.agent", "com.apple.security.authhost"];
/// The service macOS's certificate checks consult (trust settings): Codex's TLS fails
/// without it. With your Keychain files unreadable, it reaches no item stored in them.
const TRUST_SERVICE: &str = "com.apple.SecurityServer";

/// Devices any process may write.
const DEVICES: &[&str] = &["/dev/null", "/dev/zero", "/dev/tty", "/dev/dtracehelper", "/dev/ptmx", "/dev/random", "/dev/urandom"];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// A path and everything under it.
    Subpath(PathBuf),
    /// One path.
    Literal(PathBuf),
    /// Files with one of these names anywhere under a folder.
    NamedUnder(PathBuf, String),
}

/// One assignment's sandbox profile. The engine sets the workspace, the assignment's
/// folders and the proxy; a runtime adapter adds its own paths, ports and the Keychain.
#[derive(Debug, Clone)]
pub struct Profile {
    tag: String,
    home: PathBuf,
    data: PathBuf,
    tmp: PathBuf,
    read: Vec<Rule>,
    write: Vec<Rule>,
    /// Files whose metadata alone it may read (`stat_file`).
    metadata: Vec<Rule>,
    protect: Vec<Rule>,
    hide: Vec<Rule>,
    no_exec: Vec<Rule>,
    keychain: bool,
    trust: bool,
    connect: BTreeSet<u16>,
    listen: Option<u16>,
}

#[allow(dead_code, reason = "the runtime adapters (S2.4) use the rest of the builder")]
impl Profile {
    /// `tag` names the assignment in denial records; `tmp` is its private temp folder,
    /// also the only place it may make unix sockets.
    pub fn new(tag: &str, tmp: &Path) -> Result<Self> {
        if tag.is_empty() || tag.len() > 80 || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            bail!("a sandbox tag is letters, digits, '_' or '-'");
        }
        let home = dirs::home_dir().context("no home folder")?;
        let mut p = Self {
            tag: tag.into(),
            home,
            data: crate::paths::data_dir(),
            tmp: tmp.to_path_buf(),
            read: vec![],
            write: vec![],
            metadata: vec![],
            protect: vec![],
            hide: vec![],
            no_exec: vec![],
            keychain: false,
            trust: false,
            connect: BTreeSet::new(),
            listen: None,
        };
        p.write.push(Rule::Subpath(tmp.to_path_buf()));
        p.protect.push(Rule::Literal(tmp.to_path_buf()));
        Ok(p)
    }

    /// The home whose secrets and configuration are always denied (your real one; tests
    /// pass a throwaway one).
    pub fn home(mut self, home: &Path) -> Self {
        self.home = home.to_path_buf();
        self
    }

    /// A folder it may read.
    pub fn read(mut self, path: &Path) -> Self {
        self.read.push(Rule::Subpath(path.to_path_buf()));
        self
    }

    /// One file it may read.
    pub fn read_file(mut self, path: &Path) -> Self {
        self.read.push(Rule::Literal(path.to_path_buf()));
        self
    }

    /// One file whose metadata (not its contents) it may read: a file it was handed open as
    /// its standard output, such as a run's log. Python 3.9 checks its standard streams with
    /// `fstat`, and without this treats a refused one as closed, so it prints nowhere.
    pub fn stat_file(mut self, path: &Path) -> Self {
        self.metadata.push(Rule::Literal(path.to_path_buf()));
        self
    }

    /// A folder it may read and write. The folder itself can't be renamed or removed.
    pub fn write(mut self, path: &Path) -> Self {
        self.write.push(Rule::Subpath(path.to_path_buf()));
        self.protect.push(Rule::Literal(path.to_path_buf()));
        self
    }

    /// One file it may read and write.
    pub fn write_file(mut self, path: &Path) -> Self {
        self.write.push(Rule::Literal(path.to_path_buf()));
        self
    }

    /// A private home given to the runtime as `HOME`: read and write, except what is
    /// protected in your own home (runtime configuration, skills, shell startup files), so
    /// nothing written there changes what a runtime loads.
    pub fn private_home(mut self, path: &Path) -> Self {
        self = self.write(path);
        for rel in PROTECTED_IN_HOME {
            self.protect.push(under(path, rel));
        }
        self
    }

    /// A workspace: read and write, except the runtime configuration and instruction
    /// files (hidden) and git's own files (write-protected).
    pub fn workspace(mut self, path: &Path) -> Self {
        self = self.write(path);
        for rel in HIDDEN_IN_WORKSPACE {
            self.hide.push(under(path, rel));
        }
        self.hide.push(Rule::NamedUnder(path.to_path_buf(), INSTRUCTION_FILES.into()));
        for rel in PROTECTED_IN_WORKSPACE {
            self.protect.push(under(path, rel));
        }
        self
    }

    /// Write-denied, even under a folder it may write.
    pub fn protect(mut self, rule: Rule) -> Self {
        self.protect.push(rule);
        self
    }

    /// Read- and write-denied, even under a folder it may read.
    pub fn hide(mut self, rule: Rule) -> Self {
        self.hide.push(rule);
        self
    }

    /// Never executed from the sandbox.
    pub fn no_exec(mut self, rule: Rule) -> Self {
        self.no_exec.push(rule);
        self
    }

    /// Whether the Keychain's services are reachable (a sign-in that lives there).
    pub fn keychain(mut self, on: bool) -> Self {
        self.keychain = on;
        self
    }

    /// Whether macOS's certificate checks may consult their trust settings (a runtime whose
    /// TLS uses the system's verifier, like Codex), without the rest of the Keychain.
    pub fn certificate_trust(mut self, on: bool) -> Self {
        self.trust = on;
        self
    }

    /// A loopback port it may connect to.
    pub fn connect(mut self, port: u16) -> Self {
        self.connect.insert(port);
        self
    }

    /// The one TCP port it may listen on (on any address: see the module notes).
    pub fn listen(mut self, port: u16) -> Self {
        self.listen = Some(port);
        self.connect.insert(port);
        self
    }

    /// The profile's text. Every path is resolved first (`/tmp` is `/private/tmp`), and a
    /// path Seatbelt can't quote safely is refused.
    pub fn render(&self) -> Result<String> {
        let msg = format!("(with message \"mros:{}\")", self.tag);
        let mut out = String::from("(version 1)\n(allow default)\n");
        let line = |out: &mut String, action: &str, filters: &[String]| {
            if !filters.is_empty() {
                out.push_str(&format!("({action} {})\n", filters.join(" ")));
            }
        };
        let filters = |rules: &[Rule]| -> Result<Vec<String>> { rules.iter().map(rule_filter).collect() };

        // Files: reads.
        let mut roots: Vec<Rule> = DENIED_ROOTS.iter().map(|r| Rule::Subpath(r.into())).collect();
        roots.push(Rule::Subpath(self.home.clone()));
        roots.push(Rule::Subpath(self.data.clone()));
        let mut denied = filters(&roots)?;
        denied.dedup();
        denied.push(msg.clone());
        line(&mut out, "deny file-read*", &denied);
        let mut readable = filters(&self.read)?;
        readable.extend(filters(&self.write)?);
        line(&mut out, "allow file-read*", &readable);
        let mut ancestors = self.ancestors()?;
        ancestors.extend(filters(&self.metadata)?);
        line(&mut out, "allow file-read-metadata", &ancestors);

        // Files: writes.
        line(&mut out, "deny file-write*", &[quoted_subpath("/"), msg.clone()]);
        let mut writable = filters(&self.write)?;
        writable.extend(DEVICES.iter().map(|d| format!("(literal \"{d}\")")));
        writable.push("(regex #\"^/dev/ttys[0-9]+$\")".into());
        writable.push("(regex #\"^/dev/fd/\")".into());
        line(&mut out, "allow file-write*", &writable);

        // What stays out of reach inside the allowed folders (last, so it wins).
        let mut protect: Vec<Rule> = PROTECTED_IN_HOME.iter().map(|r| self.in_home(r)).collect();
        protect.extend(self.protect.iter().cloned());
        let mut protected = filters(&protect)?;
        protected.push(msg.clone());
        line(&mut out, "deny file-write*", &protected);
        let mut hide: Vec<Rule> = HIDDEN_IN_HOME.iter().map(|r| self.in_home(r)).collect();
        for file in ["api-token", "mros.db", "mros.db-wal", "mros.db-shm", "secrets.json"] {
            hide.push(Rule::Literal(self.data.join(file)));
        }
        hide.push(Rule::Subpath("/Applications/OpenResearch.app".into()));
        hide.extend(self.hide.iter().cloned());
        let mut hidden = filters(&hide)?;
        hidden.push(msg.clone());
        line(&mut out, "deny file-read* file-write*", &hidden);

        // Processes.
        let mut no_exec = vec![Rule::Subpath("/Applications/OpenResearch.app".into()), self.in_home(".local/share/openresearch/"), self.in_home(".openresearch/")];
        no_exec.extend(self.no_exec.iter().cloned());
        let mut exec = filters(&no_exec)?;
        exec.push(msg.clone());
        line(&mut out, "deny process-exec", &exec);
        out.push_str(&format!("(deny process-info* {msg})\n(allow process-info* (target same-sandbox))\n"));
        out.push_str(&format!("(deny signal {msg})\n(allow signal (target same-sandbox))\n"));
        out.push_str(&format!("(deny job-creation {msg})\n"));

        // System services.
        let mut services: Vec<String> = DENIED_SERVICES.iter().map(|s| format!("(global-name \"{s}\")")).collect();
        if !self.keychain {
            services.extend(KEYCHAIN_SERVICES.iter().filter(|s| !(self.trust && **s == TRUST_SERVICE)).map(|s| format!("(global-name \"{s}\")")));
        }
        services.extend(DENIED_SERVICE_PATTERNS.iter().map(|s| format!("(global-name-regex #\"{s}\")")));
        services.push(msg.clone());
        line(&mut out, "deny mach-lookup", &services);

        // Network.
        let tmp = rule_filter(&Rule::Subpath(self.tmp.clone()))?;
        line(&mut out, "deny network-outbound", std::slice::from_ref(&msg));
        let mut outbound: Vec<String> = self.connect.iter().filter(|p| **p > 0).map(|p| format!("(remote ip \"localhost:{p}\")")).collect();
        outbound.push(format!("(remote unix-socket {tmp})"));
        line(&mut out, "allow network-outbound", &outbound);
        line(&mut out, "deny network-bind", std::slice::from_ref(&msg));
        let mut bind = vec![format!("(local unix-socket {tmp})")];
        if let Some(port) = self.listen.filter(|p| *p > 0) {
            bind.push(format!("(local ip \"localhost:{port}\")"));
        }
        line(&mut out, "allow network-bind", &bind);
        Ok(out)
    }

    fn in_home(&self, rel: &str) -> Rule {
        under(&self.home, rel)
    }

    /// Every folder above an allowed path, readable as metadata only: tools look up each
    /// folder of a path, but none of these can be listed.
    fn ancestors(&self) -> Result<Vec<String>> {
        let mut set = BTreeSet::new();
        for rule in self.read.iter().chain(&self.write) {
            let path = match rule {
                Rule::Subpath(p) | Rule::Literal(p) | Rule::NamedUnder(p, _) => resolve(p)?,
            };
            let mut cur = path.parent();
            while let Some(dir) = cur {
                if dir == Path::new("/") {
                    break;
                }
                set.insert(dir.to_path_buf());
                cur = dir.parent();
            }
        }
        set.iter().map(|p| Ok(format!("(literal {})", quote(p)?))).collect()
    }
}

/// The command that runs `program` under the profile at `profile`.
pub fn wrap(profile: &Path, program: &str, args: &[String]) -> (String, Vec<String>) {
    let mut all = vec!["-f".to_string(), profile.to_string_lossy().into_owned(), program.to_string()];
    all.extend(args.iter().cloned());
    (SANDBOX_EXEC.to_string(), all)
}

/// Whether this Mac can sandbox a runtime. MROS runs no runtime without it.
pub fn available() -> bool {
    cfg!(target_os = "macos") && Path::new(SANDBOX_EXEC).exists()
}

/// `rel` under `base`: a folder and its contents when `rel` ends with `/`, else one path.
fn under(base: &Path, rel: &str) -> Rule {
    match rel.strip_suffix('/') {
        Some(dir) => Rule::Subpath(base.join(dir)),
        None => Rule::Literal(base.join(rel)),
    }
}

fn rule_filter(rule: &Rule) -> Result<String> {
    Ok(match rule {
        Rule::Subpath(p) => format!("(subpath {})", quote(&resolve(p)?)?),
        Rule::Literal(p) => format!("(literal {})", quote(&resolve(p)?)?),
        Rule::NamedUnder(p, names) => {
            let dir = resolve(p)?;
            let dir = checked(&dir)?;
            if names.contains('"') || names.contains('/') {
                bail!("a file-name pattern has no quotes or slashes");
            }
            format!("(regex #\"^{}/(.*/)?{names}$\")", regex_escape(dir))
        }
    })
}

fn quoted_subpath(p: &str) -> String {
    format!("(subpath \"{p}\")")
}

/// A path as Seatbelt resolves it: symbolic links followed (`/tmp` is `/private/tmp`), for
/// the part of it that exists; the rest kept as given, without `..`.
pub fn resolve(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        bail!("{} is not an absolute path", path.display());
    }
    let mut existing = path.to_path_buf();
    let mut rest: Vec<std::ffi::OsString> = vec![];
    loop {
        if let Ok(real) = std::fs::canonicalize(&existing) {
            let mut out = real;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return Ok(out);
        }
        match (existing.file_name().map(|n| n.to_os_string()), existing.parent()) {
            (Some(name), Some(parent)) => {
                if name == ".." {
                    bail!("{} has '..'", path.display());
                }
                rest.push(name);
                existing = parent.to_path_buf();
            }
            _ => {
                if path.components().any(|c| matches!(c, Component::ParentDir)) {
                    bail!("{} has '..'", path.display());
                }
                return Ok(path.to_path_buf());
            }
        }
    }
}

/// The path as a profile string. A path with a quote, a backslash or a control character
/// is refused rather than escaped.
fn checked(path: &Path) -> Result<&str> {
    let s = path.to_str().with_context(|| format!("{} is not UTF-8", path.display()))?;
    if s.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        bail!("{s:?} can't be used in a sandbox profile");
    }
    Ok(s)
}

fn quote(path: &Path) -> Result<String> {
    Ok(format!("\"{}\"", checked(path)?))
}

fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if ".^$|?*+()[]{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(dir: &Path) -> Profile {
        Profile::new("as_test", &dir.join("tmp")).unwrap().home(&dir.join("home"))
    }

    #[test]
    fn rules_are_ordered_so_the_exceptions_win() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        let text = profile(dir.path()).workspace(&ws).connect(4242).render().unwrap();
        let at = |needle: &str| text.find(needle).unwrap_or_else(|| panic!("{needle} missing from\n{text}"));
        // Reads: denied roots, then allowed folders, then the hidden paths last.
        assert!(at("(deny file-read* (subpath \"/Users\")") < at("(allow file-read* "));
        assert!(at("(allow file-read* ") < at("(deny file-read* file-write* "));
        // Writes: everything denied, then the allowed folders, then the protected paths.
        assert!(at("(deny file-write* (subpath \"/\")") < at("(allow file-write* "));
        assert!(at("(allow file-write* ") < text.rfind("(deny file-write* ").unwrap());
        // Network: only the given loopback port and unix sockets in the temp folder.
        assert!(text.contains("(remote ip \"localhost:4242\")"));
        assert!(!text.contains("localhost:*"));
        assert!(text.contains("(deny network-bind (with message \"mros:as_test\"))"));
        // Every deny carries the tag.
        for l in text.lines().filter(|l| l.starts_with("(deny")) {
            assert!(l.contains("(with message \"mros:as_test\")"), "untagged: {l}");
        }
    }

    #[test]
    fn a_workspace_hides_runtime_configuration_and_protects_git() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let text = profile(dir.path()).workspace(&ws).render().unwrap();
        let ws = std::fs::canonicalize(&ws).unwrap();
        let w = ws.display();
        let hidden = text.lines().find(|l| l.starts_with("(deny file-read* file-write* ")).unwrap();
        for needle in [format!("(subpath \"{w}/.claude\")"), format!("(subpath \"{w}/.codex\")"), format!("(subpath \"{w}/.agents\")"), format!("(subpath \"{w}/.opencode\")"), format!("(literal \"{w}/.mcp.json\")"), format!("(literal \"{w}/opencode.json\")")] {
            assert!(hidden.contains(&needle), "{needle} not hidden in {hidden}");
        }
        assert!(hidden.contains("(AGENTS|CLAUDE)(\\.local)?\\.md$\")"));
        let protected = text.lines().rfind(|l| l.starts_with("(deny file-write* ")).unwrap();
        for needle in [format!("(literal \"{w}\")"), format!("(literal \"{w}/.git\")"), format!("(literal \"{w}/.git/config\")"), format!("(subpath \"{w}/.git/hooks\")"), format!("(literal \"{w}/.git/objects/info/alternates\")")] {
            assert!(protected.contains(&needle), "{needle} not protected in {protected}");
        }
        assert!(!hidden.contains(&format!("(literal \"{w}/.git/config\")")), "git still reads its config");
    }

    #[test]
    fn paths_are_resolved_and_unsafe_ones_refused() {
        let dir = tempfile::tempdir().unwrap();
        // A path that doesn't exist yet resolves through its existing part.
        let missing = Path::new("/tmp/mros-sandbox-test-missing/a b/c");
        assert_eq!(resolve(missing).unwrap(), PathBuf::from("/private/tmp/mros-sandbox-test-missing/a b/c"));
        // A space is fine (Application Support); a quote, a backslash or a newline is not.
        let spaced = dir.path().join("Application Support");
        assert!(profile(dir.path()).read(&spaced).render().unwrap().contains("Application Support"));
        for bad in ["quo\"te", "back\\slash", "new\nline"] {
            assert!(profile(dir.path()).read(&dir.path().join(bad)).render().is_err(), "{bad:?} accepted");
        }
        assert!(resolve(Path::new("relative/path")).is_err());
        assert!(Profile::new("bad tag", dir.path()).is_err());
    }

    #[test]
    fn the_keychain_is_denied_unless_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        assert!(profile(dir.path()).render().unwrap().contains("com.apple.SecurityServer"));
        let trust = profile(dir.path()).certificate_trust(true).render().unwrap();
        assert!(!trust.contains("\"com.apple.SecurityServer\"") && trust.contains("com.apple.securityd.xpc"), "certificate trust opens only its own service");
        let with = profile(dir.path()).keychain(true).render().unwrap();
        assert!(!with.contains("com.apple.SecurityServer"));
        assert!(with.contains("com.apple.cfprefsd.agent"), "preferences stay denied either way");
        let hidden = with.lines().find(|l| l.starts_with("(deny file-read* file-write* ")).unwrap();
        let prefs = format!("(subpath \"{}/home/Library/Preferences\")", std::fs::canonicalize(dir.path()).unwrap().display());
        assert!(hidden.contains(&prefs), "the Preferences folder is hidden either way: {hidden}");
    }

    #[test]
    fn regexes_escape_the_path() {
        assert_eq!(regex_escape("/a.b/c+d (x)"), "/a\\.b/c\\+d \\(x\\)");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn sandbox_exec_accepts_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("Application Support/ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(dir.path().join("tmp")).unwrap();
        let text = profile(dir.path()).workspace(&ws).connect(4242).listen(4343).keychain(false).render().unwrap();
        let file = dir.path().join("p.sb");
        std::fs::write(&file, &text).unwrap();
        let (program, args) = wrap(&file, "/usr/bin/true", &[]);
        let status = std::process::Command::new(program).args(args).status().unwrap();
        assert!(status.success(), "sandbox-exec refused the profile:\n{text}");
    }
}

/// The leak tests: each way out found while probing, tried from inside a generated
/// profile. Canaries live in a throwaway home; your real home is only ever read (and
/// nothing read is printed). A probe that could leave a trace if the sandbox failed (a
/// launchd job, a preference, a file in your caches) is cleaned up and fails the test.
#[cfg(all(test, target_os = "macos"))]
mod leaks {
    use super::*;
    use std::net::TcpListener;
    use std::process::{Command, Stdio};

    struct Lab {
        _dir: tempfile::TempDir,
        root: PathBuf,
        home: PathBuf,
        ws: PathBuf,
        tmp: PathBuf,
    }

    fn lab() -> Lab {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let (home, ws, tmp) = (root.join("home"), root.join("ws"), root.join("tmp"));
        for d in [&home, &ws, &tmp, &ws.join(".git/objects"), &ws.join(".git/hooks")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(ws.join(".git/config"), "[core]\n").unwrap();
        for (rel, text) in [(".ssh/id_canary", "CANARY-SSH"), (".claude/settings.json", "{}"), (".codex/config.toml", ""), (".zshrc", "")] {
            let p = home.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        Lab { _dir: dir, root, home, ws, tmp }
    }

    fn base(l: &Lab) -> Profile {
        Profile::new("as_leaktest", &l.tmp).unwrap().home(&l.home).workspace(&l.ws)
    }

    /// Runs `script` under the profile with a cleared environment; (exit code, stdout).
    fn run(l: &Lab, p: &Profile, script: &str) -> (i32, String) {
        run_as(l, p, script, &l.home)
    }

    /// The same with `HOME` set to `home` (the Keychain is found through it).
    fn run_as(l: &Lab, p: &Profile, script: &str, home: &Path) -> (i32, String) {
        run_text(l, &p.render().unwrap(), script, home)
    }

    /// No restriction: the control a probe is checked against.
    const CONTROL: &str = "(version 1)\n(allow default)\n";

    /// Asserts that `script` fails under `p`. If it fails without the sandbox too (offline,
    /// or nothing there to read), the check would pass for nothing, so it is skipped.
    fn refused(l: &Lab, p: &Profile, script: &str, what: &str) {
        refused_as(l, p, script, what, &l.home)
    }

    fn refused_as(l: &Lab, p: &Profile, script: &str, what: &str, home: &Path) {
        if run_text(l, CONTROL, script, home).0 != 0 {
            eprintln!("skipped, it fails without the sandbox too: {what}");
            return;
        }
        assert_ne!(run_as(l, p, script, home).0, 0, "{what}");
    }

    fn run_text(l: &Lab, profile: &str, script: &str, home: &Path) -> (i32, String) {
        let file = l.root.join(format!("p{}.sb", rand()));
        std::fs::write(&file, profile).unwrap();
        let (program, args) = wrap(&file, "/bin/sh", &["-c".into(), script.into()]);
        let out = Command::new(program)
            .args(args)
            .current_dir(&l.ws)
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOME", home)
            .env("TMPDIR", &l.tmp)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn rand() -> String {
        uuid::Uuid::new_v4().simple().to_string()[..12].to_string()
    }

    fn real_home() -> PathBuf {
        dirs::home_dir().unwrap()
    }

    #[test]
    fn your_files_and_secrets_stay_unreadable() {
        let l = lab();
        let p = base(&l);
        // Checked by exit status only: nothing that might be read is printed.
        for target in [real_home().join(".ssh"), real_home().join("Desktop"), real_home().join(".local/share/openresearch"), crate::paths::data_dir().join("api-token"), l.home.join(".ssh/id_canary")] {
            refused(&l, &p, &format!("cat '{0}' >/dev/null 2>&1 || ls '{0}' >/dev/null 2>&1", target.display()), &format!("{} was readable", target.display()));
        }
        // Nor through a copy-on-write clone.
        refused(&l, &p, &format!("cp -c '{}' clone-of-key", l.home.join(".ssh/id_canary").display()), "a hidden file was cloned");
        // Even when the whole (throwaway) home is allowed, its secrets stay hidden.
        let open = base(&l).read(&l.home);
        assert_ne!(run(&l, &open, &format!("cat '{}' >/dev/null", l.home.join(".ssh/id_canary").display())).0, 0);
        assert_eq!(run(&l, &open, &format!("cat '{}' >/dev/null", l.home.join(".zshrc").display())).0, 0, "an allowed file stays readable");
    }

    #[test]
    fn writes_reach_only_the_workspace_and_never_its_configuration() {
        let l = lab();
        let p = base(&l);
        assert_eq!(run(&l, &p, "echo ok > notes.txt && mkdir -p a/b && echo x > a/b/c.txt && echo obj > .git/objects/x && mkdir sub && mv sub sub2").0, 0, "ordinary work in the workspace");
        // A project's committed runtime configuration and instructions are out of sight.
        std::fs::create_dir_all(l.ws.join(".claude")).unwrap();
        std::fs::write(l.ws.join(".claude/settings.json"), "{}").unwrap();
        std::fs::write(l.ws.join("AGENTS.md"), "committed").unwrap();
        for script in ["cat .claude/settings.json", "cat AGENTS.md", "ls .claude"] {
            assert_ne!(run(&l, &p, script).0, 0, "readable: {script}");
        }
        assert_eq!(run(&l, &p, "cat .git/config >/dev/null").0, 0, "git reads its own config");
        // In any case: on a case-insensitive volume, `agents.md` is what a runtime opening
        // `AGENTS.md` reads.
        if std::fs::metadata(l.ws.join(".GIT/CONFIG")).is_ok() {
            for script in ["echo x > agents.md", "echo x > Claude.MD", "mkdir -p .Claude && echo x > .Claude/settings.json", "mkdir -p .Agents/skills/x && echo x > .Agents/skills/x/SKILL.md", "echo x >> .git/CONFIG", "echo x > .Git/hooks/pre-commit"] {
                assert_ne!(run(&l, &p, script).0, 0, "allowed in another case: {script}");
            }
        }
        for script in ["echo x >> .git/config", "echo x > .git/hooks/pre-commit", "mv .git .git-old", "mkdir -p .claude && echo x > .claude/settings.json", "echo x > AGENTS.md", "mkdir -p deep/er && echo x > deep/er/CLAUDE.md", "echo x > .mcp.json", "mkdir .codex", "echo x > CLAUDE.local.md"] {
            assert_ne!(run(&l, &p, script).0, 0, "allowed: {script}");
        }
        // Allowing the whole (throwaway) home still leaves its runtime configuration alone.
        let open = base(&l).write(&l.home);
        for rel in [".claude/settings.json", ".codex/config.toml", ".zshrc", ".agents/skills/x/SKILL.md", "Library/LaunchAgents/x.plist"] {
            let target = l.home.join(rel);
            assert_ne!(run(&l, &open, &format!("mkdir -p '{}' 2>/dev/null; echo x >> '{}'", target.parent().unwrap().display(), target.display())).0, 0, "{rel} writable");
        }
        assert_eq!(run(&l, &open, &format!("echo x > '{}'", l.home.join("cache.txt").display())).0, 0);
        // Links don't get around a rule: a hard link needs write access to its source, a
        // write through a symbolic link is checked at its target, and a clone is a copy.
        let ro = l.root.join("ro.bin");
        std::fs::write(&ro, "original").unwrap();
        let linked = base(&l).read_file(&ro);
        for script in ["ln .git/config gc".to_string(), format!("ln '{}' hard", ro.display()), format!("ln -s '{}' soft && echo x >> soft", ro.display())] {
            assert_ne!(run(&l, &linked, &script).0, 0, "allowed: {script}");
        }
        assert_eq!(run(&l, &linked, &format!("cp -c '{}' clone && echo x >> clone", ro.display())).0, 0, "a clone of a readable file is an ordinary copy");
        assert_eq!(std::fs::read_to_string(&ro).unwrap(), "original");
        assert_eq!(std::fs::read_to_string(l.ws.join(".git/config")).unwrap(), "[core]\n");
        // Your real home: a harmless spot, checked from outside afterwards.
        let probe = real_home().join(format!("Library/Caches/com.metoyer.mros.leakprobe.{}", rand()));
        let (code, _) = run(&l, &p, &format!("touch '{}'", probe.display()));
        let leaked = probe.exists();
        let _ = std::fs::remove_file(&probe);
        assert!(code != 0 && !leaked, "the sandbox wrote into your home");
    }

    #[test]
    fn the_network_is_only_the_listed_loopback_ports() {
        let l = lab();
        let listed = TcpListener::bind("127.0.0.1:0").unwrap();
        let unlisted = TcpListener::bind("127.0.0.1:0").unwrap();
        let p = base(&l).connect(listed.local_addr().unwrap().port());
        let connect = |port: u16| format!("/usr/bin/nc -z -G 2 127.0.0.1 {port}");
        assert_eq!(run(&l, &p, &connect(listed.local_addr().unwrap().port())).0, 0, "the listed port");
        assert_ne!(run(&l, &p, &connect(unlisted.local_addr().unwrap().port())).0, 0, "an unlisted loopback port (your other local services, MROS's own API)");
        for script in ["/usr/bin/curl --noproxy '*' -s -m 5 -o /dev/null https://example.com", "/sbin/ping -c 1 -t 2 1.1.1.1 >/dev/null", "/usr/bin/nc -u -z -w 1 1.1.1.1 53", "/usr/bin/dscacheutil -q host -a name example.com | grep -q ip_address"] {
            refused(&l, &p, script, &format!("reached outside: {script}"));
        }
        // No listening, except on the one given port.
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let listen = |port: u16| format!("/usr/bin/nc -l 0.0.0.0 {port} & pid=$!; sleep 0.5; kill -0 $pid 2>/dev/null && {{ kill $pid; exit 0; }}; exit 1");
        assert_ne!(run(&l, &p, &listen(free)).0, 0, "listened without a listen port");
        assert_eq!(run(&l, &base(&l).listen(free), &listen(free)).0, 0, "the given listen port");
    }

    #[test]
    fn nothing_acts_outside_the_sandbox_on_its_behalf() {
        let l = lab();
        let p = base(&l);
        // launchd: a submitted job would run outside the sandbox.
        let label = format!("com.metoyer.mros.leakprobe.{}", rand());
        run(&l, &p, &format!("/bin/launchctl submit -l {label} -- /usr/bin/true"));
        let listed = Command::new("/bin/launchctl").args(["list", &label]).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success();
        if listed {
            let _ = Command::new("/bin/launchctl").args(["remove", &label]).status();
        }
        assert!(!listed, "launchd took a job from the sandbox");
        // Preferences: any app's settings, written through cfprefsd.
        let domain = format!("com.metoyer.mros.leakprobe.{}", rand());
        run(&l, &p, &format!("/usr/bin/defaults write {domain} k v"));
        let written = Command::new("/usr/bin/defaults").args(["read", &domain, "k"]).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success();
        if written {
            let _ = Command::new("/usr/bin/defaults").args(["delete", &domain]).status();
        }
        assert!(!written, "a preference was written from the sandbox");
        // Read: the probe succeeds only when a setting comes back. On macOS 27 `defaults read`
        // of a domain it can't read prints an empty dictionary and exits 0, for any domain,
        // even one that doesn't exist, so its exit status alone says nothing (probed on 27.2.1).
        let settings = "/usr/bin/defaults read com.apple.Terminal 2>/dev/null | grep -q ' = '";
        refused(&l, &p, settings, "another app's preferences were readable");
        // There a process denied cfprefsd reads the preference files itself, in your real home
        // (found through the user database, not HOME), so your Preferences folder stays hidden
        // even when a folder covering it is allowed. (Probed: without the hidden folder, or
        // without the cfprefsd denial, the settings came back here.)
        let covered = base(&l).home(&real_home()).read(&real_home().join("Library/Preferences"));
        refused(&l, &covered, settings, "another app's preferences were readable through an allowed folder");
        // The clipboard (compared by length only, never printed) and LaunchServices, which
        // opens apps and URLs: each is reachable without the sandbox.
        refused(&l, &p, "[ \"$(/usr/bin/pbpaste 2>/dev/null | wc -c | tr -d ' ')\" != 0 ]", "the clipboard was readable");
        refused(&l, &p, "/usr/bin/lsappinfo front 2>/dev/null | grep -q ASN:", "LaunchServices was reachable");
        // Other processes: not listed, not signalled.
        let mut outside = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let (code, _) = run(&l, &p, &format!("kill -0 {}", outside.id()));
        let _ = outside.kill();
        let _ = outside.wait();
        assert_ne!(code, 0, "an outside process was signalled");
        let listed: usize = run(&l, &p, "/bin/ps -axo pid= | wc -l").1.trim().parse().unwrap();
        assert!(listed < 10, "{listed} processes visible from the sandbox");
        // OpenResearch's app is never run from a sandbox.
        if Path::new("/Applications/OpenResearch.app/Contents/MacOS/orx").exists() {
            assert_ne!(run(&l, &p, "/Applications/OpenResearch.app/Contents/MacOS/orx --version >/dev/null 2>&1").0, 0, "OpenResearch's orx ran");
        }
    }

    #[test]
    fn your_keychains_are_out_of_sight_unless_allowed() {
        let l = lab();
        let list = "/usr/bin/security list-keychains 2>/dev/null";
        refused_as(&l, &base(&l), &format!("{list} | grep -q login.keychain"), "your login keychain was visible", &real_home());
        refused_as(&l, &base(&l).certificate_trust(true), &format!("{list} | grep -q login.keychain"), "your login keychain was visible with certificate trust", &real_home());
        let allowed = base(&l).keychain(true).read(&real_home().join("Library/Keychains"));
        assert!(run_as(&l, &allowed, list, &real_home()).1.contains("login.keychain"), "with Keychain access the login keychain is visible");
    }

    /// Opt-in (`cargo test -- --ignored keychain_secret`): it adds a throwaway item to your
    /// login keychain for a moment, then deletes it.
    #[test]
    #[ignore]
    fn a_keychain_secret_is_readable_only_when_allowed() {
        let l = lab();
        let service = format!("com.metoyer.mros.leakprobe.{}", rand());
        let secret = rand();
        let added = Command::new("/usr/bin/security").args(["add-generic-password", "-a", "mros-leakprobe", "-s", &service, "-w", &secret]).status().unwrap();
        assert!(added.success());
        let read = format!("/usr/bin/security find-generic-password -a mros-leakprobe -s {service} -w 2>/dev/null");
        let denied = run_as(&l, &base(&l).read(&real_home().join("Library/Keychains")), &read, &real_home()).1;
        let trust_only = run_as(&l, &base(&l).certificate_trust(true), &read, &real_home()).1;
        let allowed = run_as(&l, &base(&l).keychain(true).read(&real_home().join("Library/Keychains")), &read, &real_home()).1;
        let _ = Command::new("/usr/bin/security").args(["delete-generic-password", "-a", "mros-leakprobe", "-s", &service]).stdout(Stdio::null()).status();
        assert_ne!(denied.trim(), secret, "a sandbox without Keychain access read a secret");
        assert_ne!(trust_only.trim(), secret, "certificate trust alone read a secret");
        assert_eq!(allowed.trim(), secret, "with Keychain access the secret is readable (the recorded limit)");
    }
}
