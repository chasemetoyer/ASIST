//! arXiv full text (R2.1): a paper's own words, read from arXiv's HTML (or ar5iv's, for older
//! papers), for agents checking whether something "has already been done before".
//!
//! - **Where it comes from:** `literature::fulltext_plan`, arxiv.org's `/html` first, then
//!   ar5iv's. Never `/e-print` or `/src`, which arXiv's robots.txt disallows (checked
//!   2026-11-05), and never a PDF. A paper with neither page is read from its abstract, said so.
//! - **Untrusted input:** a page is parsed by MROS's own helper (`mros internal-fulltext`) in its
//!   own process, inside MROS's sandbox with no network, bounded in time and size, as the session
//!   store's is (`opencode_store`). Only LaTeXML's article is read: headings become sections,
//!   an equation is its `alttext`, scripts and the site's own furniture are dropped.
//! - **Stored once:** the parsed text is a signed, write-once record per paper, kept for your
//!   research and never served to anyone else. A second read is answered from it, with no
//!   request to arXiv.
//! - **Read in pages:** an agent gets a table of contents and one section at a time, 64 KB a
//!   page, headed as untrusted text.
//! - **A PDF (R2.1b, your choice of 2026-11-05: macOS PDFKit):** when neither HTML page exists,
//!   the paper's PDF from arxiv.org (its robots.txt allows `/pdf`) is read by MROS's PDF helper,
//!   a small Swift program using Apple's PDFKit and no third-party code. It is built with MROS
//!   (`build.rs`), carried inside MROS's binary, and run only inside MROS's sandbox with no
//!   network, its own time limit, and limits on pages and text. Its text is by page.
use anyhow::{anyhow, bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

/// The command MROS starts its helper with: `mros internal-fulltext <folder>`.
pub const HELPER: &str = "internal-fulltext";
/// What a page may be, and what its text may come to.
pub const MAX_PAGE: usize = 20 << 20;
pub const MAX_TEXT: usize = 2 << 20;
const MAX_SECTIONS: usize = 2_000;
/// What an agent reads of a section at a time, in characters.
pub const PAGE_CHARS: usize = 64 * 1024;
const HELPER_SECONDS: u64 = 60;
const MAX_REPORT: u64 = 8 << 20;
/// What a PDF may be.
pub const MAX_PDF: usize = 40 << 20;
/// MROS's PDF helper, built from `workers/pdftext/main.swift` (`build.rs`); empty when MROS was
/// built without Xcode's Swift compiler.
const PDF_HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mros-pdftext"));

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub title: String,
    pub text: String,
}

/// A paper's text, as the helper read it from its page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub sections: Vec<Section>,
    /// Cut at `MAX_TEXT` or `MAX_SECTIONS`.
    pub cut: bool,
}

impl Parsed {
    pub fn chars(&self) -> usize {
        self.sections.iter().map(|s| s.text.chars().count()).sum()
    }
}

// ---------- the parser (run only inside the helper)

/// Elements whose content is never text of the paper: code, the site's own furniture, forms.
const SKIPPED: &[&str] = &["script", "style", "noscript", "svg", "button", "nav", "header", "footer", "form", "template", "iframe", "object", "canvas", "select", "textarea"];
/// Elements that end a line.
const BLOCKS: &[&str] = &["p", "div", "li", "tr", "br", "figcaption", "table", "blockquote", "section", "ol", "ul", "figure", "dt", "dd", "pre", "hr", "caption", "tbody", "thead", "article", "dl"];

fn entity(name: &str) -> Option<String> {
    let named = match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" | "ensp" | "emsp" | "thinsp" => " ",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "times" => "×",
        "minus" => "−",
        "le" => "≤",
        "ge" => "≥",
        "plusmn" => "±",
        "deg" => "°",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }
    let code = if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        u32::from_str_radix(hex, 16).ok()
    } else if let Some(dec) = name.strip_prefix('#') {
        dec.parse::<u32>().ok()
    } else {
        None
    }?;
    let c = char::from_u32(code)?;
    // Control characters are not text; a line break stays one.
    if c.is_control() && c != '\n' && c != '\t' {
        return Some(String::new());
    }
    Some(c.to_string())
}

/// Text with its character references decoded; an unknown one is left as it was.
pub fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(k) = rest.find('&') {
        out.push_str(&rest[..k]);
        let tail = &rest[k..];
        // R2.10: its `;` looked for in the next 12 bytes, byte by byte. `;` is ASCII, so where it
        // is found is a character's edge, though the 12th byte may fall inside a character (an
        // author's "ø" stopped the helper on three papers' pages in the live run).
        if let Some(semi) = tail.as_bytes()[..tail.len().min(12)].iter().position(|&b| b == b';') {
            if let Some(text) = entity(&tail[1..semi]) {
                out.push_str(&text);
                rest = &tail[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

/// One tag: its name (lower case), whether it closes, its attributes' text, whether it closes
/// itself, and where the text after it starts. `None` for a `<` that starts no tag.
fn read_tag(s: &str, at: usize) -> Option<(String, bool, &str, bool, usize)> {
    let b = s.as_bytes();
    let mut i = at + 1;
    let closing = b.get(i) == Some(&b'/');
    if closing {
        i += 1;
    }
    let name_start = i;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-' || b[i] == b':') {
        i += 1;
    }
    if i == name_start {
        return None;
    }
    let name = s[name_start..i].to_ascii_lowercase();
    let attrs_start = i;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        match (quote, b[i]) {
            (None, b'"' | b'\'') => quote = Some(b[i]),
            (Some(q), c) if c == q => quote = None,
            (None, b'>') => break,
            _ => {}
        }
        i += 1;
    }
    // An unterminated tag runs to the end: nothing after it is read as text.
    let end = i.min(b.len());
    let attrs = &s[attrs_start..end];
    let self_closing = attrs.trim_end().ends_with('/');
    Some((name, closing, attrs, self_closing, (end + 1).min(b.len())))
}

/// An attribute's value, decoded.
fn attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut from = 0;
    while let Some(k) = lower[from..].find(name) {
        let start = from + k;
        let before_ok = start == 0 || lower.as_bytes()[start - 1].is_ascii_whitespace();
        let after = &attrs[start + name.len()..];
        let after_trim = after.trim_start();
        if before_ok && after_trim.starts_with('=') {
            let v = after_trim[1..].trim_start();
            let value = match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or_default(),
                _ => v.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or_default(),
            };
            return Some(decode(value));
        }
        from = start + name.len();
    }
    None
}

struct Builder {
    title: String,
    sections: Vec<Section>,
    current: Section,
    /// An open heading: its level, its text, and whether it runs in (stays in its section's text).
    heading: Option<(u8, String, bool)>,
    pending_space: bool,
    /// A run-in paragraph title was just written: its paragraph goes on the same line.
    run_in: bool,
    chars: usize,
    cut: bool,
}

impl Builder {
    fn sink(&mut self) -> &mut String {
        match &mut self.heading {
            Some((_, text, _)) => text,
            None => &mut self.current.text,
        }
    }

    fn text(&mut self, t: &str) {
        if self.cut {
            return;
        }
        for c in t.chars() {
            if c.is_whitespace() {
                self.pending_space = true;
                continue;
            }
            if c.is_control() {
                continue;
            }
            let pending = std::mem::take(&mut self.pending_space);
            self.run_in = false;
            let sink = self.sink();
            let space = pending && !sink.is_empty() && !sink.ends_with('\n') && !sink.ends_with(' ');
            if space {
                sink.push(' ');
            }
            sink.push(c);
            // Every character written counts toward the limit, spaces too.
            self.chars += 1 + usize::from(space);
            if self.chars >= MAX_TEXT {
                self.cut = true;
                return;
            }
        }
    }

    fn line(&mut self) {
        if std::mem::take(&mut self.run_in) {
            self.pending_space = true;
            return;
        }
        self.pending_space = false;
        let sink = self.sink();
        while sink.ends_with(' ') {
            sink.pop();
        }
        let breaks = !sink.is_empty() && !sink.ends_with('\n');
        if breaks {
            sink.push('\n');
        }
        self.chars += usize::from(breaks);
    }

    fn cell(&mut self) {
        let sink = self.sink();
        let between = !sink.is_empty() && !sink.ends_with('\n');
        if between {
            sink.push_str(" | ");
        }
        self.chars += 3 * usize::from(between);
        self.pending_space = false;
    }

    fn section(&mut self, title: String) {
        let done = std::mem::replace(&mut self.current, Section { title, text: String::new() });
        if !done.text.trim().is_empty() || !done.title.is_empty() {
            self.sections.push(done);
        }
        if self.sections.len() >= MAX_SECTIONS {
            self.cut = true;
        }
    }

    fn finish(mut self) -> Parsed {
        self.section(String::new());
        let tidy = |s: &str| {
            let mut out = String::new();
            let mut blank = 0;
            for line in s.lines().map(str::trim) {
                if line.is_empty() {
                    blank += 1;
                    if blank > 1 {
                        continue;
                    }
                } else {
                    blank = 0;
                }
                out.push_str(line);
                out.push('\n');
            }
            out.trim().to_string()
        };
        // A heading with no text of its own (a section whose text is all in its subsections)
        // names the next section's context; an empty front matter is dropped.
        let mut sections = vec![];
        let mut context: Option<String> = None;
        for s in self.sections {
            let (title, text) = (tidy(&s.title).replace('\n', " "), tidy(&s.text));
            if text.is_empty() {
                if !title.is_empty() && title != "Front matter" {
                    context = Some(match context.take() {
                        Some(c) => format!("{c} / {title}"),
                        None => title,
                    });
                }
                continue;
            }
            let title = match context.take() {
                Some(c) if !title.is_empty() => format!("{c} / {title}"),
                Some(c) => c,
                None => title,
            };
            sections.push(Section { title, text });
        }
        Parsed { title: tidy(&self.title).replace('\n', " "), sections, cut: self.cut }
    }
}

/// The start of LaTeXML's article (`<article class="ltx_document …">`), the paper itself.
fn article_start(s: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(k) = s[from..].find("<article") {
        let at = from + k;
        if let Some((name, false, attrs, _, next)) = read_tag(s, at) {
            if name == "article" && attr(attrs, "class").is_some_and(|c| c.split_whitespace().any(|c| c == "ltx_document")) {
                return Some(next);
            }
        }
        from = at + 8;
    }
    None
}

/// A paper's text from its arXiv or ar5iv page: its LaTeXML article only, by section.
pub fn parse_html(bytes: &[u8]) -> Result<Parsed> {
    if bytes.len() > MAX_PAGE {
        bail!("the page is larger than MROS reads ({} MB)", MAX_PAGE >> 20);
    }
    if bytes.contains(&0) {
        bail!("the page holds binary data, not HTML");
    }
    let s = std::str::from_utf8(bytes).map_err(|_| anyhow!("the page is not UTF-8 text"))?;
    let start = article_start(s).context("the page is not an arXiv HTML paper: it has no LaTeXML article")?;
    let b = s.as_bytes();
    let mut out = Builder { title: String::new(), sections: vec![], current: Section { title: "Front matter".into(), text: String::new() }, heading: None, pending_space: false, run_in: false, chars: 0, cut: false };
    let mut skip: Option<(String, usize)> = None;
    let mut articles = 1usize;
    let mut i = start;
    while i < b.len() && !out.cut {
        if b[i] != b'<' {
            let k = s[i..].find('<').map(|k| i + k).unwrap_or(b.len());
            if skip.is_none() {
                out.text(&decode(&s[i..k]));
            }
            i = k;
            continue;
        }
        if s[i..].starts_with("<!--") {
            i = s[i..].find("-->").map(|k| i + k + 3).unwrap_or(b.len());
            continue;
        }
        if s[i..].starts_with("<!") || s[i..].starts_with("<?") {
            i = s[i..].find('>').map(|k| i + k + 1).unwrap_or(b.len());
            continue;
        }
        let Some((name, closing, attrs, self_closing, next)) = read_tag(s, i) else {
            if skip.is_none() {
                out.text("<");
            }
            i += 1;
            continue;
        };
        i = next;
        // Inside a skipped element: only its own nesting counts.
        if let Some((skipped, depth)) = &mut skip {
            if name == *skipped && !self_closing {
                if closing {
                    *depth -= 1;
                    if *depth == 0 {
                        skip = None;
                    }
                } else {
                    *depth += 1;
                }
            }
            continue;
        }
        if name == "article" && !self_closing {
            if closing {
                articles -= 1;
                if articles == 0 {
                    break;
                }
            } else {
                articles += 1;
            }
            out.line();
            continue;
        }
        if !closing && name == "math" {
            if let Some(alt) = attr(attrs, "alttext") {
                out.text(" ");
                out.text(&alt);
                out.text(" ");
            }
            if !self_closing {
                skip = Some(("math".into(), 1));
            }
            continue;
        }
        if !closing && !self_closing && SKIPPED.contains(&name.as_str()) {
            skip = Some((name, 1));
            continue;
        }
        if let Some(level) = name.strip_prefix('h').and_then(|l| l.parse::<u8>().ok()).filter(|l| (1..=6).contains(l)) {
            if !closing {
                out.line();
                // LaTeXML's h5 is a run-in paragraph title, and its h6 a theorem's or a remark's,
                // except the abstract's, which opens a section.
                let abstract_title = attr(attrs, "class").is_some_and(|c| c.split_whitespace().any(|c| c == "ltx_title_abstract"));
                out.heading = Some((level, String::new(), level == 5 || (level == 6 && !abstract_title)));
            } else if let Some((open, text, run_in)) = out.heading.take().filter(|(l, _, _)| *l == level) {
                if open == 1 && out.title.is_empty() {
                    out.title = text;
                } else if run_in {
                    // It stays in its section's text, on its paragraph's line.
                    out.text(text.trim().trim_end_matches('.'));
                    out.text(". ");
                    out.run_in = true;
                } else {
                    out.section(text);
                }
            }
            continue;
        }
        if name == "td" || name == "th" {
            if !closing {
                out.cell();
            }
            continue;
        }
        if BLOCKS.contains(&name.as_str()) {
            out.line();
        }
    }
    let parsed = out.finish();
    if parsed.sections.is_empty() {
        bail!("the page's article holds no text");
    }
    Ok(parsed)
}

// ---------- the helper

/// The helper's entry (`mros internal-fulltext <folder>`): `in/page.html` in the folder, its
/// answer in `out/report.json`. No data folder, secret store or network.
pub fn helper_main(args: &[String]) -> i32 {
    let Some(dir) = args.first().map(Path::new) else {
        eprintln!("usage: mros {HELPER} <folder>");
        return 2;
    };
    let out = dir.join("out");
    let (report, code) = match std::fs::read(dir.join("in/page.html")).map_err(anyhow::Error::from).and_then(|b| parse_html(&b)) {
        Ok(p) => (serde_json::to_value(&p).unwrap_or(Value::Null), 0),
        Err(e) => (json!({ "error": format!("{e:#}") }), 3),
    };
    let _ = std::fs::create_dir_all(&out);
    if std::fs::write(out.join("report.json"), report.to_string()).is_err() {
        return 4;
    }
    code
}

/// Has the helper parse a page: in its own process inside MROS's sandbox with no network (unit
/// tests: in theirs).
pub async fn parse_confined(page: &[u8]) -> Result<Parsed> {
    if page.len() > MAX_PAGE {
        bail!("the page is larger than MROS reads ({} MB)", MAX_PAGE >> 20);
    }
    let key = format!("ft{}", &uuid::Uuid::new_v4().simple().to_string()[..14]);
    let confined = crate::engine::supervise::confinement(&key)?;
    let result = async {
        let dir = confined.tmp.join("fulltext");
        std::fs::create_dir_all(dir.join("in"))?;
        std::fs::write(dir.join("in/page.html"), page)?;
        if cfg!(test) {
            let d = dir.clone();
            tokio::task::spawn_blocking(move || helper_main(&[d.display().to_string()])).await?;
        } else {
            crate::opencode_store::spawn_helper(&confined, &key, HELPER, "full-text", &dir, HELPER_SECONDS).await?;
        }
        let path = dir.join("out/report.json");
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_REPORT {
            bail!("its helper's answer is too large");
        }
        let report: Value = serde_json::from_slice(&std::fs::read(&path).context("its helper left no answer")?)?;
        if let Some(e) = report["error"].as_str() {
            bail!("{e}");
        }
        let parsed: Parsed = serde_json::from_value(report)?;
        if parsed.chars() > MAX_TEXT || parsed.sections.len() > MAX_SECTIONS {
            bail!("its helper handed back more text than a page gives");
        }
        Ok(parsed)
    }
    .await;
    crate::engine::supervise::release_confinement(&key);
    result
}

// ---------- a PDF (R2.1b)

/// The PDF helper, written once from MROS's binary into its tools folder, named by its hash, and
/// checked against it each time.
fn pdf_helper() -> Result<std::path::PathBuf> {
    if PDF_HELPER.is_empty() {
        bail!("MROS was built without its PDF helper (Xcode's Swift compiler wasn't found), so it reads no PDF");
    }
    let sha = crate::gateway::sha256_hex(PDF_HELPER);
    let dir = crate::paths::data_dir().join("tools").join("pdftext").join(&sha[..16]);
    let path = dir.join("mros-pdftext");
    let current = std::fs::read(&path).ok().is_some_and(|b| crate::gateway::sha256_hex(&b) == sha);
    if !current {
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
        std::fs::write(&tmp, PDF_HELPER)?;
        std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        std::fs::rename(&tmp, &path)?;
    }
    Ok(path)
}

/// A paper's text from its PDF, by page, as the PDF helper's answer gives it.
pub fn parsed_from_pdf(report: &Value) -> Result<Parsed> {
    if let Some(e) = report["error"].as_str() {
        bail!("{e}");
    }
    let mut sections = vec![];
    let mut chars = 0usize;
    for p in report["pages"].as_array().context("the PDF helper's answer has no pages")? {
        let text: String = p["text"].as_str().unwrap_or_default().chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        chars += text.chars().count();
        if chars > MAX_TEXT || sections.len() >= MAX_SECTIONS {
            bail!("the PDF helper handed back more text than a page gives");
        }
        sections.push(Section { title: format!("Page {}", p["page"].as_u64().unwrap_or(sections.len() as u64 + 1)), text: text.trim().to_string() });
    }
    sections.retain(|s| !s.text.is_empty());
    if sections.is_empty() {
        bail!("the PDF holds no text PDFKit can read (perhaps only images)");
    }
    let title = report["title"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from).unwrap_or_else(|| sections[0].text.lines().next().unwrap_or_default().chars().take(200).collect());
    Ok(Parsed { title, sections, cut: report["cut"].as_bool().unwrap_or(false) })
}

/// Has the PDF helper read a PDF: in its own process, inside MROS's sandbox with no network.
pub async fn parse_pdf_confined(pdf: &[u8]) -> Result<Parsed> {
    if pdf.len() > MAX_PDF {
        bail!("the PDF is larger than MROS reads ({} MB)", MAX_PDF >> 20);
    }
    if !pdf.starts_with(b"%PDF-") {
        bail!("the file is not a PDF");
    }
    let helper = pdf_helper()?;
    let key = format!("pd{}", &uuid::Uuid::new_v4().simple().to_string()[..14]);
    let confined = crate::engine::supervise::confinement(&key)?;
    let result = async {
        let dir = confined.tmp.join("pdf");
        std::fs::create_dir_all(&dir)?;
        let (input, output) = (dir.join("paper.pdf"), dir.join("report.json"));
        std::fs::write(&input, pdf)?;
        crate::opencode_store::spawn_confined(&confined, &key, &helper, &[input.display().to_string(), output.display().to_string()], "PDF", &dir, HELPER_SECONDS).await.ok();
        if std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0) > MAX_REPORT {
            bail!("its helper's answer is too large");
        }
        let report: Value = serde_json::from_slice(&std::fs::read(&output).context("the PDF helper left no answer: the PDF couldn't be read")?)?;
        parsed_from_pdf(&report)
    }
    .await;
    crate::engine::supervise::release_confinement(&key);
    result
}

// ---------- the record

/// A paper's stored full text: where it came from, and its parsed text's hash.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRecord {
    pub paper: String,
    pub source: String,
    pub url: String,
    pub title: String,
    pub sections: i64,
    pub chars: i64,
    pub cut: bool,
    pub raw_sha256: String,
    pub text_sha256: String,
    pub fetched_at: i64,
}

fn payload(r: &TextRecord) -> String {
    format!("literature-text/1|{}|{}|{}|{}|{}|{}|{}", r.paper, r.source, r.url, r.raw_sha256, r.text_sha256, r.cut, r.fetched_at)
}

/// Where a source's text came from, for an agent.
pub fn source_label(source: &str) -> &'static str {
    match source {
        "arxiv-html" => "arXiv's HTML",
        "ar5iv" => "ar5iv's HTML (arXiv's for older papers)",
        "arxiv-pdf" => "arXiv's PDF, its text as macOS PDFKit reads it, by page",
        _ => "an unknown page",
    }
}

/// Stores a paper's parsed text once: an existing record is kept, never replaced.
pub fn store(state: &crate::server::Shared, paper: &str, source: &str, url: &str, raw: &[u8], parsed: &Parsed) -> Result<TextRecord> {
    let text = serde_json::to_vec(parsed)?;
    let text_sha256 = crate::snapshots::blobs().put(&text)?;
    let r = TextRecord {
        paper: paper.to_string(),
        source: source.to_string(),
        url: url.to_string(),
        title: parsed.title.chars().take(500).collect(),
        sections: parsed.sections.len() as i64,
        chars: parsed.chars() as i64,
        cut: parsed.cut,
        raw_sha256: crate::gateway::sha256_hex(raw),
        text_sha256,
        fetched_at: crate::store::now_ms(),
    };
    let signature = crate::integrity::sign(&state.secrets, &payload(&r))?;
    state.store.write(|tx| {
        tx.execute(
            "INSERT OR IGNORE INTO literature_texts (paper, source, url, title, sections, chars, cut, raw_sha256, text_sha256, fetched_at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            rusqlite::params![r.paper, r.source, r.url, r.title, r.sections, r.chars, r.cut, r.raw_sha256, r.text_sha256, r.fetched_at, signature],
        )?;
        Ok(())
    })?;
    stored(state, paper)?.map(|(r, _)| r).context("the stored full text")
}

pub(crate) fn record_in(state: &crate::server::Shared, c: &Connection, paper: &str) -> Result<Option<TextRecord>> {
    let row = c
        .query_row(
            "SELECT paper, source, url, title, sections, chars, cut, raw_sha256, text_sha256, fetched_at, signature FROM literature_texts WHERE paper = ?1",
            [paper],
            |r| {
                Ok((
                    TextRecord { paper: r.get(0)?, source: r.get(1)?, url: r.get(2)?, title: r.get(3)?, sections: r.get(4)?, chars: r.get(5)?, cut: r.get(6)?, raw_sha256: r.get(7)?, text_sha256: r.get(8)?, fetched_at: r.get(9)? },
                    r.get::<_, String>(10)?,
                ))
            },
        )
        .optional()?;
    let Some((r, signature)) = row else { return Ok(None) };
    if !crate::integrity::verify(&state.secrets, &payload(&r), Some(&signature)) {
        bail!("the stored full text of {paper} does not verify: it was changed outside MROS");
    }
    Ok(Some(r))
}

/// A paper's stored full text, verified, with its text.
pub fn stored(state: &crate::server::Shared, paper: &str) -> Result<Option<(TextRecord, Parsed)>> {
    let Some(r) = state.store.read(|c| record_in(state, c, paper))? else { return Ok(None) };
    let parsed: Parsed = serde_json::from_slice(&crate::snapshots::blobs().get(&r.text_sha256)?)?;
    Ok(Some((r, parsed)))
}

// ---------- what an agent reads

fn date_of(ms: i64) -> String {
    crate::profiles::utc_date(ms)
}

/// One page of a stored paper for an agent: its table of contents, then a section from a
/// character on, at most `PAGE_CHARS`.
pub fn page(notice: &str, shown_id: &str, r: &TextRecord, p: &Parsed, section: Option<usize>, from: usize) -> Result<String> {
    let n = p.sections.len();
    let at = section.unwrap_or(0);
    if at >= n {
        bail!("this paper has sections 0 to {}", n.saturating_sub(1));
    }
    let mut out = format!("{notice}\nPaper: {}: {}\nFull text: {}, {} (as MROS fetched it on {}){}\n\n", r.paper, p.title, source_label(&r.source), r.url, date_of(r.fetched_at), if r.cut { "; cut at 2 MB of text" } else { "" });
    out.push_str(&format!("Sections (`orx paper {shown_id} --full --section N` reads one):\n"));
    for (k, s) in p.sections.iter().enumerate() {
        let title = if s.title.is_empty() { "(untitled)" } else { s.title.as_str() };
        out.push_str(&format!("  {k}. {title} ({} characters)\n", s.text.chars().count()));
    }
    let s = &p.sections[at];
    let chars: Vec<char> = s.text.chars().collect();
    if from > chars.len() {
        bail!("section {at} has {} characters", chars.len());
    }
    let to = (from + PAGE_CHARS).min(chars.len());
    let title = if s.title.is_empty() { "(untitled)" } else { s.title.as_str() };
    out.push_str(&format!("\n--- Section {at}: {title}, characters {from}–{to} of {} ---\n", chars.len()));
    out.push_str(&chars[from..to].iter().collect::<String>());
    out.push('\n');
    if to < chars.len() {
        out.push_str(&format!("[… more of this section: `orx paper {shown_id} --full --section {at} --from {to}`]\n"));
    } else if at + 1 < n {
        out.push_str(&format!("[next: `orx paper {shown_id} --full --section {}`]\n", at + 1));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic page shaped as LaTeXML's (never a real paper): the site's furniture around the
    /// article, the article's title, abstract, sections, a run-in paragraph, an equation, a table,
    /// a figure and references.
    pub(crate) fn a_page() -> String {
        r#"<!DOCTYPE html><html><head><title>Site title</title><style>.x{}</style><script>var leak = "SCRIPT TEXT";</script></head>
<body><header class="desktop_header"><nav>Menu Login</nav></header><h5 class="modal-title">Report an issue</h5>
<div class="ltx_page_main"><article class="ltx_document ltx_authors_1line">
<h1 class="ltx_title ltx_title_document">Curiosity &amp; Counting: A Synthetic Study</h1>
<div class="ltx_authors"><span class="ltx_creator ltx_role_author">A. Author</span></div>
<div class="ltx_abstract"><h6 class="ltx_title ltx_title_abstract">Abstract</h6><p class="ltx_p">We count novel states&nbsp;and report a 12% gain.</p></div>
<section class="ltx_section"><h2 class="ltx_title ltx_title_section"><span class="ltx_tag ltx_tag_section">1 </span>Introduction</h2>
<div class="ltx_para"><p class="ltx_p">Agents explore with a bonus <math alttext="r_t = 1/\sqrt{N(s)}" class="ltx_Math"><semantics><mi>r</mi><annotation encoding="application/x-tex">r_t</annotation></semantics></math> per step <cite class="ltx_cite">[3]</cite>.</p></div>
<section class="ltx_paragraph"><h5 class="ltx_title ltx_title_paragraph">Setting</h5><p class="ltx_p">A gridworld of 10&#215;10 cells.</p></section>
<div class="ltx_theorem"><h6 class="ltx_title ltx_title_theorem">Theorem 1.</h6><p class="ltx_p">Counts shrink.</p></div>
</section>
<section class="ltx_section"><h2 class="ltx_title ltx_title_section">2 Results</h2>
<figure class="ltx_table"><table><tr><th>Arm</th><th>Return</th></tr><tr><td>Count bonus</td><td>0.82</td></tr></table><figcaption>Table 1: Mean return over 5 seeds.</figcaption></figure>
<script>document.write("INJECTED")</script><button>Copy</button>
</section>
<section class="ltx_bibliography"><h2 class="ltx_title ltx_title_bibliography">References</h2><ul><li class="ltx_bibitem">[3] B. Other. Counting exploration. 2016.</li></ul></section>
</article></div><footer>Site footer</footer></body></html>"#
            .to_string()
    }

    #[test]
    fn a_latexml_page_reads_as_its_article_by_section() {
        let p = parse_html(a_page().as_bytes()).unwrap();
        assert_eq!(p.title, "Curiosity & Counting: A Synthetic Study");
        let titles: Vec<&str> = p.sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Front matter", "Abstract", "1 Introduction", "2 Results", "References"], "{p:#?}");
        let text = |t: &str| p.sections.iter().find(|s| s.title == t).unwrap().text.clone();
        assert_eq!(text("Abstract"), "We count novel states and report a 12% gain.");
        let intro = text("1 Introduction");
        assert!(intro.contains("Agents explore with a bonus r_t = 1/\\sqrt{N(s)} per step [3]."), "an equation is its alttext, once: {intro}");
        assert!(intro.contains("Setting. A gridworld of 10×10 cells."), "a run-in paragraph stays in its section: {intro}");
        assert!(intro.contains("Theorem 1. Counts shrink."), "a theorem's title too: {intro}");
        let results = text("2 Results");
        assert!(results.contains("Arm | Return") && results.contains("Count bonus | 0.82") && results.contains("Table 1: Mean return over 5 seeds."), "{results}");
        assert!(text("References").contains("[3] B. Other. Counting exploration. 2016."));
        let all = serde_json::to_string(&p).unwrap();
        for absent in ["SCRIPT TEXT", "INJECTED", "Menu", "Login", "Report an issue", "Site footer", "Site title", "Copy", "annotation", "<"] {
            assert!(!all.contains(absent), "{absent:?} is not the paper's: {all}");
        }
        assert!(!p.cut);
    }

    #[test]
    fn hostile_pages_are_refused_or_bounded() {
        assert!(parse_html(b"\x00\x01\x02binary").unwrap_err().to_string().contains("binary"));
        assert!(parse_html(&[0xff, 0xfe, b'<', b'a']).unwrap_err().to_string().contains("UTF-8"));
        assert!(parse_html(b"<html><body><p>No article here</p></body></html>").unwrap_err().to_string().contains("no LaTeXML article"));
        assert!(parse_html(b"<article class=\"other\"><p>x</p></article>").is_err(), "only LaTeXML's article");
        assert!(parse_html(&vec![b'a'; MAX_PAGE + 1]).unwrap_err().to_string().contains("larger than MROS reads"));
        // Deep nesting, unterminated tags and quotes: read in one pass, never stuck.
        let deep = format!("<article class=\"ltx_document\"><h2>Deep</h2>{}text{}</article>", "<div>".repeat(50_000), "</div>".repeat(50_000));
        assert_eq!(parse_html(deep.as_bytes()).unwrap().sections[0].text, "text");
        // A heading whose text is all in its subsections names their context.
        let nested = "<article class=\"ltx_document\"><h2>2 Method</h2><h3>2.1 Bonus</h3><p>b</p></article>";
        assert_eq!(parse_html(nested.as_bytes()).unwrap().sections[0].title, "2 Method / 2.1 Bonus");
        let broken = "<article class=\"ltx_document\"><h2>Broken</h2><p>kept</p><a href=\"never closed >";
        assert_eq!(parse_html(broken.as_bytes()).unwrap().sections[0].text, "kept");
        // A script that never closes swallows the rest, never prints it.
        let script = "<article class=\"ltx_document\"><h2>S</h2><p>before</p><script>alert('x')";
        assert_eq!(parse_html(script.as_bytes()).unwrap().sections[0].text, "before");
        // Text past the limit is cut, and said so.
        let big = format!("<article class=\"ltx_document\"><h2>Big</h2><p>{}</p></article>", "word ".repeat(MAX_TEXT / 4));
        let p = parse_html(big.as_bytes()).unwrap();
        assert!(p.cut && p.chars() <= MAX_TEXT, "{}", p.chars());
        // References that aren't characters, or are control characters, aren't text.
        assert_eq!(decode("a&#0;b&#x1b;c&bogus;d&amp;"), "abc&bogus;d&");
    }

    /// R2.10: a reference whose next 12 bytes end inside a character of several bytes (the live
    /// run's three crashed pages each had one) is read, never a panic; so is a page holding one.
    #[test]
    fn a_reference_beside_a_character_of_several_bytes_is_decoded() {
        // `&amp; Bergrøm`: the 12th byte after `&` falls inside "ø". So it does inside "δ" after
        // `&amp;αβγ`, inside "語", and after a bare `&` with no `;` in reach.
        assert_eq!(decode("Smith &amp; Bergrøm, 2001"), "Smith & Bergrøm, 2001");
        assert_eq!(decode("&amp;αβγδεζ"), "&αβγδεζ");
        assert_eq!(decode("&lt;日本語&gt;"), "<日本語>");
        assert_eq!(decode("&abcdefghijø and on"), "&abcdefghijø and on");
        let page = "<article class=\"ltx_document\"><h2>1 Intro</h2><p>Smith &amp; Bergrøm, 2001</p></article>";
        assert_eq!(parse_html(page.as_bytes()).unwrap().sections[0].text, "Smith & Bergrøm, 2001");
    }

    #[test]
    fn an_agent_reads_a_paper_by_section_and_page() {
        let p = parse_html(a_page().as_bytes()).unwrap();
        let r = TextRecord { paper: "arxiv:2312.00001".into(), source: "arxiv-html".into(), url: "https://arxiv.org/html/2312.00001".into(), title: p.title.clone(), sections: p.sections.len() as i64, chars: p.chars() as i64, cut: false, raw_sha256: "r".into(), text_sha256: "t".into(), fetched_at: 0 };
        let first = page("NOTICE", "2312.00001", &r, &p, None, 0).unwrap();
        assert!(first.starts_with("NOTICE\nPaper: arxiv:2312.00001: Curiosity & Counting: A Synthetic Study\nFull text: arXiv's HTML, https://arxiv.org/html/2312.00001"), "{first}");
        assert!(first.contains("  2. 1 Introduction (") && first.contains("--- Section 0: Front matter") && first.contains("[next: `orx paper 2312.00001 --full --section 1`]"), "{first}");
        let intro = page("N", "2312.00001", &r, &p, Some(2), 7).unwrap();
        assert!(intro.contains("--- Section 2: 1 Introduction, characters 7–") && intro.contains("explore with a bonus"), "{intro}");
        assert!(page("N", "x", &r, &p, Some(99), 0).unwrap_err().to_string().contains("sections 0 to 4"));
        assert!(page("N", "x", &r, &p, Some(1), 9_999).unwrap_err().to_string().contains("characters"));
        // A long section is read a page at a time.
        let long = Parsed { title: "L".into(), sections: vec![Section { title: "Long".into(), text: "é".repeat(PAGE_CHARS + 10) }], cut: false };
        let one = page("N", "x", &r, &long, Some(0), 0).unwrap();
        assert!(one.contains(&format!("characters 0–{PAGE_CHARS} of {}", PAGE_CHARS + 10)) && one.contains(&format!("--from {PAGE_CHARS}")), "{}", &one[..300]);
    }

    /// A minimal PDF of synthetic text (never a real paper), one page per list of lines.
    pub(crate) fn a_pdf(pages: &[&[&str]]) -> Vec<u8> {
        let mut objs: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()];
        let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()).into_bytes());
        let font = 3 + 2 * pages.len();
        for (i, lines) in pages.iter().enumerate() {
            objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 {font} 0 R >> >> /Contents {} 0 R >>", 4 + 2 * i).into_bytes());
            let mut ops = vec!["BT".to_string(), "/F1 12 Tf".into(), "14 TL".into(), "72 720 Td".into()];
            ops.extend(lines.iter().map(|l| format!("({}) Tj T*", l.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)"))));
            ops.push("ET".into());
            let stream = ops.join("\n");
            objs.push(format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()).into_bytes());
        }
        objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![];
        for (n, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n", n + 1).into_bytes());
            out.extend(o);
            out.extend(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).into_bytes());
        for off in offsets {
            out.extend(format!("{off:010} 00000 n \n").into_bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).into_bytes());
        out
    }

    #[test]
    fn a_pdfs_text_is_read_by_page() {
        let report = json!({ "title": "", "pageCount": 3, "cut": false, "pages": [ { "page": 1, "text": "A Synthetic Paper\nIts first page." }, { "page": 2, "text": "  " }, { "page": 3, "text": "Its third\u{1b} page." } ] });
        let p = parsed_from_pdf(&report).unwrap();
        assert_eq!(p.title, "A Synthetic Paper", "its first line, when the PDF names no title");
        assert_eq!(p.sections.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Page 1", "Page 3"], "an empty page is left out");
        assert_eq!(p.sections[1].text, "Its third page.", "control characters aren't text");
        assert!(parsed_from_pdf(&json!({ "error": "the PDF is encrypted" })).unwrap_err().to_string().contains("encrypted"));
        assert!(parsed_from_pdf(&json!({ "pages": [ { "page": 1, "text": "" } ] })).unwrap_err().to_string().contains("no text"));
        assert!(parsed_from_pdf(&json!({ "pages": [ { "page": 1, "text": "x".repeat(MAX_TEXT + 1) } ] })).is_err(), "more than a page gives is refused");
    }

    #[tokio::test]
    async fn the_pdf_helper_reads_a_pdf_in_the_sandbox_and_refuses_what_isnt_one() {
        if PDF_HELPER.is_empty() {
            eprintln!("skipped: MROS was built without its PDF helper");
            return;
        }
        let pdf = a_pdf(&[&["Agents with a count bonus reach the goal in", "40% of episodes."], &["Page two: five seeds."]]);
        let p = parse_pdf_confined(&pdf).await.unwrap();
        assert_eq!(p.sections.len(), 2, "{p:#?}");
        assert!(p.sections[0].text.contains("Agents with a count bonus reach the goal in") && p.sections[1].text.contains("five seeds"), "{p:#?}");
        let mut garbage = b"%PDF-1.7\n".to_vec();
        garbage.extend((0..=255u8).cycle().take(5_000));
        assert!(parse_pdf_confined(&garbage).await.is_err(), "a file PDFKit can't read");
        assert!(parse_pdf_confined(b"<html>not a pdf</html>").await.unwrap_err().to_string().contains("not a PDF"));
        assert!(parse_pdf_confined(&vec![b'%'; MAX_PDF + 1]).await.unwrap_err().to_string().contains("larger than MROS reads"));
    }

    #[tokio::test]
    async fn the_helper_parses_a_page_and_refuses_what_isnt_one() {
        let p = parse_confined(a_page().as_bytes()).await.unwrap();
        assert_eq!(p.sections.len(), 5);
        assert!(parse_confined(b"<p>not a paper</p>").await.unwrap_err().to_string().contains("no LaTeXML article"));
    }
}
