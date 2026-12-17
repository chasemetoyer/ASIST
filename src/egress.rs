//! The egress proxy (S2.1): the only way out of an assignment's sandbox.
//!
//! The sandbox lets a runtime reach a few loopback ports and nothing else, and its
//! `HTTPS_PROXY` points at this proxy, one per assignment. It speaks HTTP CONNECT only and
//! opens a tunnel when the host is on the assignment's allow-list (the runtime's provider
//! hosts as S2.0 measured them, plus literature hosts its mandate allows) and the port is
//! listed for it. It refuses:
//! - anything that isn't CONNECT (plain HTTP would let it read and forward content);
//! - an address instead of a name;
//! - a host or port not on the list;
//! - a listed name that resolves to a loopback, private or link-local address, so the
//!   proxy can't be used to reach your own local services.
//!
//! Each connection is reported with its host, port, outcome and byte counts, never its
//! content: the tunnel carries TLS end to end.
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Semaphore};

const MAX_HEAD: usize = 8 * 1024;
const MAX_CONNECTIONS: usize = 64;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// One allowed destination: `api.anthropic.com`, or `*.example.org` for its subdomains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Allow {
    pub host: String,
    pub ports: Vec<u16>,
}

impl Allow {
    /// A host on port 443.
    #[allow(dead_code, reason = "the runtime adapters (S2.4) list their providers with it")]
    pub fn https(host: &str) -> Self {
        Allow { host: host.to_ascii_lowercase(), ports: vec![443] }
    }

    fn matches(&self, host: &str, port: u16) -> bool {
        let name = match self.host.strip_prefix("*.") {
            Some(base) => host.len() > base.len() + 1 && host.ends_with(base) && host.as_bytes()[host.len() - base.len() - 1] == b'.',
            None => host == self.host,
        };
        name && self.ports.contains(&port)
    }
}

/// What happened to one connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub host: String,
    pub port: u16,
    pub allowed: bool,
    pub reason: Option<String>,
    pub bytes_up: u64,
    pub bytes_down: u64,
    pub duration_ms: u64,
}

type Sink = Arc<dyn Fn(Record) + Send + Sync>;

/// A running proxy. Dropping it, or `stop`, closes the listener and every tunnel.
pub struct Egress {
    port: u16,
    stop: watch::Sender<bool>,
}

impl Egress {
    /// Starts a proxy on `127.0.0.1:port` (0 for any free port; a restarted MROS passes
    /// the port an adopted runtime still uses).
    pub async fn start(port: u16, allow: Vec<Allow>, sink: impl Fn(Record) + Send + Sync + 'static) -> Result<Self> {
        Self::start_inner(port, allow, Arc::new(sink), false).await
    }

    /// For tests: tunnels may reach loopback upstreams (a local stand-in for a provider).
    #[cfg(test)]
    pub async fn start_for_tests(allow: Vec<Allow>, sink: impl Fn(Record) + Send + Sync + 'static) -> Result<Self> {
        Self::start_inner(0, allow, Arc::new(sink), true).await
    }

    async fn start_inner(port: u16, allow: Vec<Allow>, sink: Sink, local_upstream: bool) -> Result<Self> {
        for a in &allow {
            check_host(a.host.strip_prefix("*.").unwrap_or(&a.host)).with_context(|| format!("allow-list entry {:?}", a.host))?;
            if a.ports.is_empty() || a.ports.contains(&0) {
                bail!("allow-list entry {:?} needs its ports", a.host);
            }
        }
        let listener = TcpListener::bind(("127.0.0.1", port)).await.with_context(|| format!("the egress proxy could not listen on 127.0.0.1:{port}"))?;
        let port = listener.local_addr()?.port();
        let (stop, stopped) = watch::channel(false);
        let allow = Arc::new(allow);
        let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
        tokio::spawn(async move {
            let mut stopped_accept = stopped.clone();
            loop {
                let conn = tokio::select! {
                    c = listener.accept() => c,
                    _ = stopped_accept.changed() => break,
                };
                let Ok((client, _)) = conn else { continue };
                let Ok(permit) = slots.clone().try_acquire_owned() else {
                    drop(client);
                    continue;
                };
                let (allow, sink, mut stopped) = (allow.clone(), sink.clone(), stopped.clone());
                tokio::spawn(async move {
                    tokio::select! {
                        _ = handle(client, &allow, &sink, local_upstream) => {}
                        _ = stopped.changed() => {}
                    }
                    drop(permit);
                });
            }
        });
        Ok(Egress { port, stop })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }
}

impl Drop for Egress {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn handle(mut client: TcpStream, allow: &[Allow], sink: &Sink, local_upstream: bool) {
    let started = Instant::now();
    let head = match tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut client)).await {
        Ok(Ok(head)) => head,
        _ => return,
    };
    let refuse = |host: String, port: u16, reason: &str| Record { host, port, allowed: false, reason: Some(reason.into()), bytes_up: 0, bytes_down: 0, duration_ms: started.elapsed().as_millis() as u64 };
    let (host, port, rest) = match parse_connect(&head) {
        Ok(target) => target,
        Err(Refusal { host, port, reason }) => {
            let _ = client.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            sink(refuse(host, port, &reason));
            return;
        }
    };
    if !allow.iter().any(|a| a.matches(&host, port)) {
        let _ = client.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        sink(refuse(host, port, "not on this assignment's allow-list"));
        return;
    }
    let upstream = match connect(&host, port, local_upstream).await {
        Ok(s) => s,
        Err(e) => {
            let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            sink(refuse(host, port, &format!("{e:#}")));
            return;
        }
    };
    let mut upstream = upstream;
    if client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() {
        return;
    }
    let mut early = 0u64;
    if !rest.is_empty() {
        if upstream.write_all(&rest).await.is_err() {
            return;
        }
        early = rest.len() as u64;
    }
    let (up, down, ended) = pump(client, upstream).await;
    sink(Record { host, port, allowed: true, reason: ended, bytes_up: up + early, bytes_down: down, duration_ms: started.elapsed().as_millis() as u64 });
}

/// Copies both ways until both sides are done, counting what each carried even when one
/// side fails; returns the bytes up, the bytes down, and how it ended if not cleanly.
async fn pump(client: TcpStream, upstream: TcpStream) -> (u64, u64, Option<String>) {
    let (mut cr, mut cw) = client.into_split();
    let (mut ur, mut uw) = upstream.into_split();
    let up = async {
        let mut n = 0u64;
        let mut buf = vec![0u8; 16 * 1024];
        let result = loop {
            match cr.read(&mut buf).await {
                Ok(0) => break Ok(()),
                Ok(k) => {
                    n += k as u64;
                    if let Err(e) = uw.write_all(&buf[..k]).await {
                        break Err(format!("writing upstream: {e}"));
                    }
                }
                Err(e) => break Err(format!("reading from the runtime: {e}")),
            }
        };
        let _ = uw.shutdown().await;
        (n, result)
    };
    let down = async {
        let mut n = 0u64;
        let mut buf = vec![0u8; 16 * 1024];
        let result = loop {
            match ur.read(&mut buf).await {
                Ok(0) => break Ok(()),
                Ok(k) => {
                    n += k as u64;
                    if let Err(e) = cw.write_all(&buf[..k]).await {
                        break Err(format!("writing to the runtime: {e}"));
                    }
                }
                Err(e) => break Err(format!("reading upstream: {e}")),
            }
        };
        let _ = cw.shutdown().await;
        (n, result)
    };
    let ((up, a), (down, b)) = tokio::join!(up, down);
    let ended = match (a, b) {
        (Ok(()), Ok(())) => None,
        (Err(e), _) | (_, Err(e)) => Some(e),
    };
    (up, down, ended)
}

async fn read_head(client: &mut TcpStream) -> Result<Vec<u8>> {
    let mut head = Vec::with_capacity(1024);
    let mut buf = [0u8; 2048];
    loop {
        let n = client.read(&mut buf).await?;
        if n == 0 {
            bail!("closed before its request");
        }
        head.extend_from_slice(&buf[..n]);
        if head.windows(4).any(|w| w == b"\r\n\r\n") {
            return Ok(head);
        }
        if head.len() > MAX_HEAD {
            bail!("request head too long");
        }
    }
}

struct Refusal {
    host: String,
    port: u16,
    reason: String,
}

/// The CONNECT target and any bytes the client sent after its request head.
fn parse_connect(head: &[u8]) -> std::result::Result<(String, u16, Vec<u8>), Refusal> {
    let end = head.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4).unwrap_or(head.len());
    let line = String::from_utf8_lossy(&head[..head.iter().position(|b| *b == b'\r').unwrap_or(head.len())]).into_owned();
    let mut parts = line.split(' ');
    let (method, target) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let clip = |s: &str| s.chars().take(200).collect::<String>();
    if method != "CONNECT" {
        // Name the host of a plain-HTTP request, for the record, without its path.
        let host = target.split("://").nth(1).unwrap_or(target).split(['/', '?']).next().unwrap_or_default();
        return Err(Refusal { host: clip(host), port: 0, reason: format!("{} is refused: only CONNECT tunnels", clip(method)) });
    }
    let (host, port) = match target.rsplit_once(':') {
        Some((h, p)) => (h.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase(), p.parse::<u16>().unwrap_or(0)),
        None => (target.to_ascii_lowercase(), 0),
    };
    if port == 0 {
        return Err(Refusal { host: clip(&host), port, reason: "no port".into() });
    }
    if host.parse::<IpAddr>().is_ok() {
        return Err(Refusal { host: clip(&host), port, reason: "an address, not a name".into() });
    }
    if let Err(e) = check_host(&host) {
        return Err(Refusal { host: clip(&host), port, reason: e.to_string() });
    }
    Ok((host, port, head[end..].to_vec()))
}

fn check_host(host: &str) -> Result<()> {
    let ok = !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-') && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    if !ok || host.parse::<IpAddr>().is_ok() {
        bail!("{host:?} is not a host name");
    }
    Ok(())
}

/// Connects to a public address of `host`. A name that resolves only to local addresses
/// (loopback, private, link-local, ...) is refused.
async fn connect(host: &str, port: u16, local_upstream: bool) -> Result<TcpStream> {
    let addrs: Vec<SocketAddr> = tokio::time::timeout(CONNECT_TIMEOUT, tokio::net::lookup_host((host, port))).await.context("name lookup timed out")?.context("name lookup failed")?.collect();
    let usable: Vec<SocketAddr> = addrs.into_iter().filter(|a| local_upstream || public(a.ip())).collect();
    if usable.is_empty() {
        bail!("it resolves to no public address");
    }
    let mut last = None;
    for addr in usable {
        match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => return Ok(s),
            Ok(Err(e)) => last = Some(anyhow::Error::from(e)),
            Err(_) => last = Some(anyhow::anyhow!("connection timed out")),
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("could not connect")))
}

/// Whether an address is on the public internet.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified() || v4.is_broadcast() || v4.is_multicast() || v4.is_documentation() || a == 0 || (a == 100 && (64..=127).contains(&b)) || (a == 198 && (b == 18 || b == 19)) || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80 || first == 0x2001 && v6.segments()[1] == 0x0db8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn collect() -> (Arc<Mutex<Vec<Record>>>, impl Fn(Record) + Send + Sync + 'static) {
        let seen = Arc::new(Mutex::new(vec![]));
        let s = seen.clone();
        (seen, move |r| s.lock().unwrap().push(r))
    }

    async fn ask(port: u16, request: &str) -> (String, TcpStream) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(request.as_bytes()).await.unwrap();
        let mut buf = vec![0u8; 256];
        let n = s.read(&mut buf).await.unwrap();
        (String::from_utf8_lossy(&buf[..n]).into_owned(), s)
    }

    async fn settle<T>(seen: &Arc<Mutex<Vec<T>>>, n: usize) {
        for _ in 0..100 {
            if seen.lock().unwrap().len() >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    #[test]
    fn allow_entries_match_names_and_ports_exactly() {
        let a = Allow::https("api.anthropic.com");
        assert!(a.matches("api.anthropic.com", 443));
        assert!(!a.matches("api.anthropic.com", 80));
        assert!(!a.matches("evil-api.anthropic.com", 443));
        assert!(!a.matches("api.anthropic.com.evil.com", 443));
        let w = Allow { host: "*.arxiv.org".into(), ports: vec![443] };
        assert!(w.matches("export.arxiv.org", 443));
        assert!(!w.matches("arxiv.org", 443));
        assert!(!w.matches("evilarxiv.org", 443));
    }

    #[test]
    fn local_addresses_are_not_public() {
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.1.1", "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fd00::1", "::ffff:127.0.0.1"] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["93.184.216.34", "2606:4700::1111"] {
            assert!(public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn refusals_are_recorded_without_content() {
        let (seen, sink) = collect();
        let proxy = Egress::start(0, vec![Allow::https("api.anthropic.com")], sink).await.unwrap();
        let p = proxy.port();
        for (request, status) in [
            ("CONNECT example.com:443 HTTP/1.1\r\nHost: example.com\r\n\r\n", "403"),
            ("CONNECT api.anthropic.com:80 HTTP/1.1\r\n\r\n", "403"),
            ("CONNECT 1.1.1.1:443 HTTP/1.1\r\n\r\n", "405"),
            ("CONNECT [::1]:443 HTTP/1.1\r\n\r\n", "405"),
            ("GET http://example.com/secret?q=1 HTTP/1.1\r\nHost: example.com\r\n\r\n", "405"),
            ("CONNECT bad_host!:443 HTTP/1.1\r\n\r\n", "405"),
        ] {
            let (reply, _) = ask(p, request).await;
            assert!(reply.starts_with(&format!("HTTP/1.1 {status}")), "{request:?} got {reply:?}");
        }
        settle(&seen, 6).await;
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 6);
        assert!(seen.iter().all(|r| !r.allowed && r.bytes_up == 0 && r.reason.is_some()));
        assert_eq!(seen[4].host, "example.com", "a plain request is named by its host only");
        assert!(!format!("{seen:?}").contains("secret"), "no path or content is recorded");
    }

    #[tokio::test]
    async fn a_listed_name_that_resolves_locally_is_refused() {
        let (seen, sink) = collect();
        let proxy = Egress::start(0, vec![Allow::https("localhost")], sink).await.unwrap();
        let (reply, _) = ask(proxy.port(), "CONNECT localhost:443 HTTP/1.1\r\n\r\n").await;
        assert!(reply.starts_with("HTTP/1.1 502"), "{reply}");
        settle(&seen, 1).await;
        assert!(seen.lock().unwrap()[0].reason.as_deref().unwrap_or_default().contains("no public address"));
    }

    #[tokio::test]
    async fn an_allowed_tunnel_carries_bytes_both_ways_and_is_counted() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_port = upstream.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = upstream.accept().await.unwrap();
            let mut buf = [0u8; 5];
            s.read_exact(&mut buf).await.unwrap();
            s.write_all(b"world!").await.unwrap();
        });
        let (seen, sink) = collect();
        let proxy = Egress::start_for_tests(vec![Allow { host: "localhost".into(), ports: vec![up_port] }], sink).await.unwrap();
        let (reply, mut s) = ask(proxy.port(), &format!("CONNECT localhost:{up_port} HTTP/1.1\r\n\r\n")).await;
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        s.write_all(b"hello").await.unwrap();
        let mut back = [0u8; 6];
        s.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"world!");
        drop(s);
        settle(&seen, 1).await;
        let r = seen.lock().unwrap()[0].clone();
        assert!(r.allowed);
        assert_eq!((r.bytes_up, r.bytes_down), (5, 6));
    }

    #[tokio::test]
    async fn stopping_closes_the_listener() {
        let (_, sink) = collect();
        let proxy = Egress::start(0, vec![], sink).await.unwrap();
        let port = proxy.port();
        proxy.stop();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    }
}

/// Opt-in (`cargo test --bin mros -- --ignored real_tls`): real clients through the proxy to
/// a real HTTPS host (example.com, a plain GET or a refused POST: nothing of yours is sent).
#[cfg(test)]
mod real {
    use super::*;
    use std::sync::Mutex;

    fn records() -> (Arc<Mutex<Vec<Record>>>, impl Fn(Record) + Send + Sync + 'static) {
        let seen = Arc::new(Mutex::new(vec![]));
        let s = seen.clone();
        (seen, move |r| s.lock().unwrap().push(r))
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn real_tls_reaches_example_com_through_the_proxy() {
        let (seen, sink) = records();
        let proxy = Egress::start(0, vec![Allow::https("example.com")], sink).await.unwrap();
        let url = format!("http://127.0.0.1:{}", proxy.port());
        // curl (SecureTransport).
        let curl = tokio::process::Command::new("/usr/bin/curl").args(["-sS", "-o", "/dev/null", "-w", "%{http_code}", "--proxy", &url, "https://example.com/"]).output().await.unwrap();
        eprintln!("curl: {}", String::from_utf8_lossy(&curl.stdout));
        // Codex's own client, with a throwaway home and a provider at example.com.
        let codex = dirs::home_dir().unwrap().join(".local/bin/codex");
        if codex.exists() {
            let dir = tempfile::tempdir().unwrap();
            let out = tokio::process::Command::new(&codex)
                .args(["exec", "--json", "--skip-git-repo-check", "--ignore-user-config", "--ignore-rules", "-c", "model_provider=probe", "-c", r#"model_providers.probe={name="probe",base_url="https://example.com/v1",env_key="PROBE_KEY",wire_api="responses",request_max_retries=0,stream_max_retries=0}"#, "-m", "probe-model", "say ok"])
                .current_dir(dir.path())
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .env("HOME", dir.path())
                .env("CODEX_HOME", dir.path())
                .env("HTTPS_PROXY", &url)
                .env("PROBE_KEY", "test-key")
                .stdin(std::process::Stdio::null())
                .output();
            let _ = tokio::time::timeout(Duration::from_secs(90), out).await;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        let seen = seen.lock().unwrap();
        for r in seen.iter() {
            eprintln!("{} allowed={} up={} down={} {}ms {:?}", r.host, r.allowed, r.bytes_up, r.bytes_down, r.duration_ms, r.reason);
        }
        assert!(seen.iter().filter(|r| r.allowed).all(|r| r.bytes_up > 0 && r.bytes_down > 0), "an allowed tunnel carried nothing");
    }
}
