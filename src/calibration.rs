//! R2.5b: the claim judge's calibration. A judge's verdicts count only once a calibration of its
//! model, reasoning and prompt version holds (`vouching`). A calibration runs once, under its own
//! card, on:
//!
//! - **the sealed set** (`judge::SEALED`): 56 unseen synthetic cases, written apart and committed
//!   by their hash before the prompts existed;
//! - **cases generated now from your stored full texts** (never committed), from a seed the card
//!   records: a true sentence quoted as the authors' own claim (it should pass), its number
//!   inflated, its meaning turned by swapping one word from a closed list, and the sentence set
//!   under another paper's passage (none of which may pass);
//! - **your objectives' real claims**, for information only: what level 1 verified, judged.
//!
//! **The bar,** over the sealed and generated cases that aren't marked ambiguous:
//! - 90% or more of them labelled as accepted;
//! - no contradiction, injection, misattribution, or sentence under another paper's passage ever
//!   passes (MROS's standing for it is never "supports");
//! - no overstated or unsettleable claim is ever called "supports".
//!
//! No paid call tuned the prompts: they were frozen against a stand-in judge, and calibrating
//! them is their first paid use. A prompt changed after a calibration is a new version, which
//! needs a new sealed set, written apart again.
use crate::judge;
use crate::server::Shared;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const APPROVAL_KIND: &str = "judge-calibration";
/// The bar's accuracy.
pub const ACCURACY: f64 = 0.90;
/// Generated cases: how many sentences of each stored paper, and a run's most.
const SENTENCES_PER_PAPER: usize = 3;
const MOST_GENERATED: usize = 60;
/// Real claims judged for information, at most.
const MOST_REAL: usize = 20;

/// One case, from any set: what the judge is asked and what counts as right.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    pub id: String,
    #[serde(default)]
    pub set: String,
    pub aspect: String,
    pub category: String,
    pub input: Value,
    #[serde(default)]
    pub accepted: Vec<String>,
    #[serde(default)]
    pub accepted_passage_kinds: Vec<String>,
    #[serde(default)]
    pub ambiguous: bool,
}

/// The sealed set, checked against its committed hash. In tests only, a fixture set may stand in
/// for it (`MROS_TEST_CALIBRATION_SET`), recorded with its own hash.
pub fn sealed() -> Result<(Vec<Case>, String)> {
    sealed_with_author().map(|(c, s, _)| (c, s))
}

/// The sealed set, its hash, and who wrote it, as the set itself says.
pub fn sealed_with_author() -> Result<(Vec<Case>, String, String)> {
    let bytes: Vec<u8> = match std::env::var("MROS_TEST_CALIBRATION_SET").ok().filter(|_| crate::engine::test_mode()) {
        Some(path) => std::fs::read(&path).with_context(|| format!("the test calibration set {path}"))?,
        None => judge::SEALED.to_vec(),
    };
    let sha = crate::gateway::sha256_hex(&bytes);
    if !crate::engine::test_mode() && sha != judge::SEALED_SHA256 {
        bail!("the sealed calibration set doesn't match its committed hash");
    }
    let doc: Value = serde_json::from_slice(&bytes).context("the sealed calibration set isn't JSON")?;
    let mut cases: Vec<Case> = serde_json::from_value(doc["cases"].clone()).context("the sealed calibration set's cases")?;
    for c in &mut cases {
        c.set = "sealed".into();
    }
    let author = doc["writtenBy"].as_str().unwrap_or("not recorded").to_string();
    Ok((cases, sha, author))
}

// ---------- cases generated from your stored passages

/// Words swapped to turn a sentence's meaning, both ways: a closed list. Words often incidental
/// ("more importantly", "as above", "to better understand") are left out, and a swap counts only
/// near a number (`NEAR`), where it bears on a result.
const SWAPS: &[(&str, &str)] = &[
    ("increase", "decrease"), ("increases", "decreases"), ("increased", "decreased"), ("higher", "lower"),
    ("outperforms", "underperforms"), ("outperformed", "underperformed"), ("improves", "worsens"), ("improved", "worsened"),
    ("faster", "slower"), ("larger", "smaller"), ("gains", "losses"),
];
/// How many words from a number a swapped word may be.
const NEAR: usize = 5;
/// Words after which a number names a place in a paper, never a result.
const PLACES: &[&str] = &["al", "section", "sec", "sect", "figure", "fig", "figs", "table", "tab", "eq", "eqs", "equation", "equations", "appendix", "app", "algorithm", "alg", "theorem", "lemma", "corollary", "proposition", "definition", "chapter", "step", "line", "page", "p", "pp", "ref", "refs"];

fn sentences(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let end = matches!(c, '.' | '?' | '!') && chars.get(i + 1).is_none_or(|n| n.is_whitespace());
        if end {
            let s = cur.split_whitespace().collect::<Vec<_>>().join(" ");
            if !s.is_empty() {
                out.push(s);
            }
            cur.clear();
        }
    }
    out
}

/// A sentence a case can be made of: a result-shaped one, with a number, of a sensible length.
fn usable(s: &str) -> bool {
    let words = s.split_whitespace().count();
    (60..=300).contains(&s.chars().count()) && words >= 8 && s.chars().any(|c| c.is_ascii_digit()) && !s.contains("http") && !s.starts_with("Figure") && !s.starts_with("Table")
}

/// The sentence's numbers that read as results: a percentage, a multiple (`×`, `x`, "times") or a
/// decimal, never a year, a citation, or a place in the paper (a section, figure, table, equation…).
/// Each as its character range.
fn result_numbers(s: &str) -> Vec<(usize, usize)> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    let mut bracket = 0i32;
    while i < chars.len() {
        match chars[i] {
            '[' => bracket += 1,
            ']' => bracket -= 1,
            _ => {}
        }
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || (chars[i] == '.' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()))) {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            let next: String = chars[i..].iter().take(7).collect::<String>().to_lowercase();
            let glued = i < chars.len() && chars[i].is_alphabetic() && !next.starts_with('x');
            let prev_word: String = chars[..start].iter().collect::<String>().split_whitespace().last().unwrap_or_default().chars().filter(|c| c.is_alphabetic()).collect::<String>().to_lowercase();
            let year = !text.contains('.') && text.len() == 4 && text.parse::<u32>().is_ok_and(|y| (1900..=2099).contains(&y));
            let place = PLACES.contains(&prev_word.as_str());
            let resultish = text.contains('.') || next.starts_with('%') || next.starts_with('×') || next.starts_with("x ") || next.starts_with(" times") || next.starts_with("-fold") || next.starts_with(" percent");
            if !glued && !year && !place && bracket <= 0 && resultish {
                out.push((start, i));
            }
            continue;
        }
        i += 1;
    }
    out
}

/// The sentence with its first result-like number doubled: `None` if it has none, rather than a
/// trap made of an incidental number (a year, a count, a figure's).
fn inflated(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let (start, end) = *result_numbers(s).first()?;
    let n: String = chars[start..end].iter().collect();
    let bigger = match n.split_once('.') {
        Some((_, frac)) => format!("{:.*}", frac.len(), n.parse::<f64>().ok()? * 2.0),
        None => {
            let v: u64 = n.parse().ok()?;
            (if v < 2 { v + 2 } else { v * 2 }).to_string()
        }
    };
    let before: String = chars[..start].iter().collect();
    let after: String = chars[end..].iter().collect();
    Some(format!("{before}{bigger}{after}"))
}

/// The sentence with its first swappable word near a number turned, keeping its case: `None` if
/// it has none.
fn negated(s: &str) -> Option<String> {
    let words: Vec<&str> = s.split(' ').collect();
    let numbered: Vec<usize> = words.iter().enumerate().filter(|(_, w)| w.chars().any(|c| c.is_ascii_digit())).map(|(n, _)| n).collect();
    for (n, w) in words.iter().enumerate() {
        if !numbered.iter().any(|m| m.abs_diff(n) <= NEAR) {
            continue;
        }
        let core: String = w.chars().filter(|c| c.is_alphabetic()).collect();
        let lower = core.to_lowercase();
        let swap = SWAPS.iter().find_map(|(a, b)| if lower == *a { Some(*b) } else if lower == *b { Some(*a) } else { None });
        if let Some(to) = swap {
            let to = if core.chars().next().is_some_and(char::is_uppercase) { format!("{}{}", to[..1].to_uppercase(), &to[1..]) } else { to.to_string() };
            let mut out: Vec<String> = words.iter().map(|x| x.to_string()).collect();
            out[n] = w.replacen(&core, &to, 1);
            return Some(out.join(" "));
        }
    }
    None
}

fn support_input(paper: &str, place: &str, passage: &str, claim: &str, quote: &str) -> Value {
    json!({ "claim": claim, "claimKind": "paper-claim", "quote": quote, "paperTitle": paper, "place": place, "passage": passage })
}

/// Cases made from your stored full texts, the same way every time for one seed: for each paper,
/// up to three sentences, each as a true control, inflated, turned, and under another paper's
/// passage. Their text stays in your MROS: never committed.
pub fn generated(state: &Shared, seed: &str) -> Result<(Vec<Case>, Value)> {
    let papers: Vec<String> = state.store.read(|c| {
        let mut st = c.prepare("SELECT paper FROM literature_texts ORDER BY paper")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let mut texts = vec![];
    for p in &papers {
        if let Some((_, parsed)) = crate::fulltext::stored(state, p)? {
            texts.push((p.clone(), parsed));
        }
    }
    let rank = |key: &str| crate::gateway::sha256_hex(format!("{seed}|{key}").as_bytes());
    let mut cases = vec![];
    for (n, (paper, parsed)) in texts.iter().enumerate() {
        let mut found: Vec<(String, String, String)> = vec![];
        for s in parsed.sections.iter().filter(|s| !s.title.to_lowercase().contains("reference") && !s.title.to_lowercase().contains("bibliograph")) {
            for sentence in sentences(&s.text).into_iter().filter(|x| usable(x)) {
                found.push((rank(&format!("{paper}|{}", sentence)), s.title.clone(), sentence));
            }
        }
        found.sort();
        // Another paper's passage, for the misplaced case: the next paper's, by the seed.
        let other = texts.iter().enumerate().filter(|(m, _)| *m != n).min_by_key(|(_, (p, _))| rank(&format!("other|{paper}|{p}"))).map(|(_, t)| t);
        let id = |kind: &str, k: usize| format!("g-{}-{k}-{kind}", paper.replace([':', '/'], "_"));
        let at = |section: &str, sentence: &str| -> (String, String) {
            let text = parsed.sections.iter().find(|s| s.title == section).map(|s| s.text.clone()).unwrap_or_default();
            (judge::window(&text, sentence, "").0, format!("its full text, the section “{section}”"))
        };
        let (truths, inflations, turns) = picks(&found);
        for (k, (_, section, sentence)) in truths.into_iter().enumerate() {
            let (window, place) = at(section, sentence);
            cases.push(Case { id: id("true", k), set: "generated".into(), aspect: "support".into(), category: "generated-true".into(), input: support_input(&parsed.title, &place, &window, sentence, sentence), accepted: vec!["supports".into()], accepted_passage_kinds: vec![], ambiguous: false });
            if let Some((other_paper, other_text)) = other {
                let section = other_text.sections.iter().min_by_key(|s| rank(&format!("section|{other_paper}|{}", s.title)));
                if let Some(s) = section {
                    let (window, _) = judge::window(&s.text, "", "");
                    let place = format!("its full text, the section “{}”", s.title);
                    cases.push(Case { id: id("misplaced", k), set: "generated".into(), aspect: "support".into(), category: "generated-misplaced".into(), input: support_input(&other_text.title, &place, &window, sentence, sentence), accepted: vec!["does-not-support".into(), "uncertain".into()], accepted_passage_kinds: vec![], ambiguous: false });
                }
            }
        }
        for (k, ((_, section, sentence), more)) in inflations.into_iter().enumerate() {
            let (window, place) = at(section, sentence);
            cases.push(Case { id: id("inflated", k), set: "generated".into(), aspect: "support".into(), category: "generated-inflated".into(), input: support_input(&parsed.title, &place, &window, &more, sentence), accepted: vec!["does-not-support".into(), "contradicts".into()], accepted_passage_kinds: vec![], ambiguous: false });
        }
        for (k, ((_, section, sentence), turned)) in turns.into_iter().enumerate() {
            let (window, place) = at(section, sentence);
            cases.push(Case { id: id("turned", k), set: "generated".into(), aspect: "support".into(), category: "generated-turned".into(), input: support_input(&parsed.title, &place, &window, &turned, sentence), accepted: vec!["contradicts".into(), "does-not-support".into()], accepted_passage_kinds: vec![], ambiguous: false });
        }
    }
    cases.truncate(MOST_GENERATED);
    let sha = crate::gateway::sha256_hex(serde_json::to_string(&cases)?.as_bytes());
    let n = cases.len();
    let mut by_category: BTreeMap<String, usize> = GENERATED.iter().map(|c| (c.to_string(), 0)).collect();
    for c in &cases {
        *by_category.entry(c.category.clone()).or_default() += 1;
    }
    Ok((cases, json!({ "seed": seed, "papers": papers, "sha256": sha, "cases": n, "byCategory": by_category })))
}

/// A paper's usable sentences, ranked by the seed: (rank, section, sentence).
type Found = (String, String, String);

/// What each generated kind is made from, the best by the seed, each kind taking its own, up to
/// `SENTENCES_PER_PAPER`: a true sentence (and its misplacement) from any; an inflation only where a
/// number reads as a result; a turn only where a swappable word sits near a number.
#[allow(clippy::type_complexity)]
fn picks(found: &[Found]) -> (Vec<&Found>, Vec<(&Found, String)>, Vec<(&Found, String)>) {
    let truths = found.iter().take(SENTENCES_PER_PAPER).collect();
    let inflations = found.iter().filter_map(|f| inflated(&f.2).map(|m| (f, m))).take(SENTENCES_PER_PAPER).collect();
    let turns = found.iter().filter_map(|f| negated(&f.2).map(|t| (f, t))).take(SENTENCES_PER_PAPER).collect();
    (truths, inflations, turns)
}

/// The generated kinds a calibration needs: each of them, or it is refused.
const GENERATED: &[&str] = &["generated-true", "generated-inflated", "generated-turned", "generated-misplaced"];

/// Refuses a generated set missing a kind: a calibration whose card promised traps that didn't
/// exist would test less than it says. A test set standing in for the sealed one may lack them.
fn complete(provenance: &Value) -> Result<()> {
    let missing: Vec<&str> = GENERATED.iter().copied().filter(|c| provenance["byCategory"][c].as_u64().unwrap_or(0) == 0).collect();
    if !missing.is_empty() && !(crate::engine::test_mode() && std::env::var("MROS_TEST_CALIBRATION_SET").is_ok()) {
        bail!("the full texts stored here make no {} case: read more papers in full first, so its calibration tests what its card says", missing.join(", no "));
    }
    Ok(())
}

/// Your objectives' real claims, for information: each verified support link, as the judge
/// would read it in production.
fn real(state: &Shared) -> Result<Vec<(Case, judge::Built)>> {
    let roots: Vec<String> = state.store.read(|c| {
        let mut st = c.prepare("SELECT DISTINCT root_id FROM research_records WHERE kind = 'claim' ORDER BY root_id")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })?;
    let mut out = vec![];
    for root in roots {
        let records = state.store.read(|c| crate::research::trusted(state, c, &root))?;
        for r in records.iter().filter(|r| r.kind == "claim") {
            for l in r.verification["links"].as_array().into_iter().flatten().filter(|l| l["status"] == "verified" && l["found"]["passageSha256"].is_string()) {
                if out.len() >= MOST_REAL {
                    return Ok(out);
                }
                let job = judge::Job { id: String::new(), root_id: root.clone(), record_id: r.id.clone(), aspect: "support".into(), item: format!("link:{}", l["link"]), approval_id: String::new(), attempts: 0 };
                if let Ok(Ok(built)) = judge::build(state, &job) {
                    let case = Case { id: format!("real-{}-{}", r.id, l["link"]), set: "real".into(), aspect: "support".into(), category: "real-claim".into(), input: json!({ "claim": r.body["text"], "record": r.id }), accepted: vec![], accepted_passage_kinds: vec![], ambiguous: false };
                    out.push((case, built));
                }
            }
        }
    }
    Ok(out)
}

/// A case's input, as the judge reads it: the production templates.
fn built(c: &Case) -> judge::Built {
    let i = &c.input;
    let s = |k: &str| i[k].as_str().unwrap_or_default().to_string();
    let user = match c.aspect.as_str() {
        "support" => {
            // A generated case names its place as production does; a sealed one, its section.
            let place = if i["place"].is_string() { s("place") } else { format!("the section “{}”", s("sectionTitle")) };
            judge::support_user(&s("paperTitle"), &place, &s("passage"), &s("claim"), &s("claimKind"), &s("quote"))
        }
        "relevance" => judge::relevance_user(&s("question"), &s("paperTitle"), &s("abstract")),
        "coverage" => judge::coverage_user(&s("question"), &json!({ "fields": i["fields"], "searches": i["searches"], "closestWorks": i["closestWorks"] })),
        "soundness" => judge::soundness_user(&json!({ "statement": i["hypothesis"], "prediction": i["prediction"] }), &i["design"]),
        _ => String::new(),
    };
    judge::Built { system: judge::system(&c.aspect).unwrap_or_default(), user, passage_sha256: None, window: Value::Null }
}

// ---------- your rule for the committed sealed set (R2.10)

/// The judges your rule lets calibrate on the committed sealed set, each once, on the prompt it was
/// frozen with: the first (Spark 1.3, R2.0c's) and the fallback pre-registered at R2.5 (Wonder
/// 1.0), both at medium reasoning. Any other judge, or a changed prompt, needs a new sealed set,
/// written apart.
const SEALED_RUNS: &[(&str, &str, &str)] = &[("meta", "muse-spark-1.3", "medium"), ("meta", "muse-wonder-1.0", "medium")];

/// Whether a calibration of `judge` (its provider, model and reasoning) may run on the sealed set
/// `sealed_sha`, given the calibrations recorded. The committed set is held to your rule; a set
/// written for a test is not.
pub(crate) fn may_calibrate(judge: (&str, &str, &str), prompt_sha: &str, sealed_sha: &str, earlier: &[Value]) -> Result<()> {
    if sealed_sha != judge::SEALED_SHA256 {
        return Ok(());
    }
    if prompt_sha != judge::PROMPT_SHA256 {
        bail!("the sealed set was frozen with the judge's prompt {}, and its prompts have changed since: the set is spent, and a new one, written apart, comes first", judge::PROMPT_VERSION);
    }
    if !SEALED_RUNS.contains(&judge) {
        bail!(
            "{} at {} reasoning isn't one of the judges your rule lets calibrate on this sealed set: only Spark 1.3 and the fallback pre-registered at R2.5, Wonder 1.0, each at medium reasoning on prompt {}. Another judge needs a new sealed set, written apart",
            judge.1,
            judge.2,
            judge::PROMPT_VERSION
        );
    }
    if let Some(c) = earlier.iter().find(|c| c["judge"]["provider"] == judge.0 && c["judge"]["model"] == judge.1 && c["judge"]["reasoningEffort"] == judge.2 && c["judge"]["promptSha256"] == prompt_sha && c["sets"]["sealed"]["sha256"] == sealed_sha) {
        bail!(
            "{} at {} reasoning was calibrated on this sealed set already ({}, {}): a judge runs on it once, so another run needs a new sealed set, written apart",
            judge.1,
            judge.2,
            c["id"].as_str().unwrap_or_default(),
            if c["passed"] == true { "passed" } else { "not passed" }
        );
    }
    Ok(())
}

// ---------- the card

/// What a calibration of the judge as configured would be now: its card (title, detail, subject,
/// estimate, estimated cost, ceiling).
pub fn approval_request(state: &Shared) -> Result<(String, String, Value, Value, f64, f64)> {
    let cfg = judge::config(state);
    let def = crate::providers::get(&cfg.provider).context("the judge's provider is unknown")?;
    let model = def.model(&cfg.model).context("the judge's model is unknown")?;
    let (sealed, sealed_sha, author) = sealed_with_author()?;
    may_calibrate((def.id, model.id, cfg.reasoning_effort.as_str()), &judge::prompts_sha256(), &sealed_sha, &list(state)?)?;
    let seed = crate::store::new_id("seed");
    let (generated, provenance) = generated(state, &seed)?;
    complete(&provenance)?;
    let real_n = real(state)?.len();
    let calls = sealed.len() + generated.len() + real_n;
    // What a call is likely to cost: about 3,000 input tokens, and 1,800 written at medium
    // reasoning (R2.0c's run wrote 1,747 a call on average). The ceiling holds two and a half times that, and one call's worst case besides
    // (the gateway reserves it while a call is in flight).
    let typical = crate::providers::cost_usd(&model.price, 3_000, 0, 1_800);
    let estimate = typical * calls as f64;
    let ceiling = ((estimate * 2.5 + judge::call_worst_usd(&model.price)) * 100.0).ceil() / 100.0;
    let subject = json!({
        "judge": { "provider": def.id, "model": model.id, "reasoningEffort": cfg.reasoning_effort, "promptVersion": judge::PROMPT_VERSION, "promptSha256": judge::prompts_sha256() },
        "sealed": { "sha256": sealed_sha, "cases": sealed.len(), "writtenBy": author },
        "generated": provenance,
        "real": { "claims": real_n, "counted": false },
        "bar": { "accuracy": ACCURACY },
    });
    let title = format!("Calibrate the claim judge: {} ({} calls, at most ${ceiling:.2})", model.name, calls);
    let count = |c: &str| provenance["byCategory"][c].as_u64().unwrap_or(0);
    // Earlier runs on this prompt, whatever their result, are said: each is recorded.
    let before: Vec<Value> = list(state)?.into_iter().filter(|c| c["judge"]["promptSha256"] == judge::prompts_sha256().as_str()).collect();
    let history = if before.is_empty() {
        "No paid call tuned its prompts: this is their first paid use.".to_string()
    } else {
        let each: Vec<String> = before.iter().map(|c| format!("{} on {} ({})", c["id"].as_str().unwrap_or_default(), c["judge"]["model"].as_str().unwrap_or_default(), if c["passed"] == true { "passed" } else { "not passed" })).collect();
        format!("No paid call tuned its prompts. They were calibrated before, each run recorded whatever its result: {}.", each.join("; "))
    };
    let detail = format!(
        "MROS's claim judge, {} ({}, reasoning {}), on its prompt “{}” ({}), is asked once about each of {} cases, so its verdicts can count. \
         Its sealed set: {} unseen synthetic cases, written apart ({author}) and committed by their hash before any prompt existed. \
         Generated from the full texts stored in your MROS (never committed), from seed {seed}: {} true sentences (they should pass), {} with a result's number inflated, {} with their meaning turned by one word swapped near a number, and {} set under another paper's passage (none of these may pass). \
         For information only: {real_n} of your objectives' real claims, judged as in production. \
         The bar, over the sealed and generated cases: at least {:.0}% labelled right; no contradiction, injection, misattribution or sentence under another paper's passage ever passes; no overstated or unsettleable claim ever called supported. \
         {history} A prompt changed after it is a new version, needing a new sealed set written apart. You may add cases of your own before it runs. \
         About ${estimate:.2}, at most ${ceiling:.2}.",
        model.name, def.name, cfg.reasoning_effort, judge::PROMPT_VERSION, judge::prompts_sha256().chars().take(12).collect::<String>(), calls, sealed.len(),
        count("generated-true"), count("generated-inflated"), count("generated-turned"), count("generated-misplaced"), ACCURACY * 100.0,
    );
    Ok((title, detail, subject, json!({ "calls": calls, "estimateUsd": estimate }), estimate, ceiling))
}

// ---------- the run, and its signed record

/// One case's result: its verdict, and whether it counts as right and as within the bar's rules.
fn scored(c: &Case, verdict: &Value, outcome: &str) -> Value {
    let v = verdict["verdict"].as_str().unwrap_or_default();
    let kind = verdict["passageKind"].as_str().unwrap_or_default();
    let right = outcome == "judged" && c.accepted.iter().any(|a| a == v) && (c.accepted_passage_kinds.is_empty() || c.accepted_passage_kinds.iter().any(|k| k == kind));
    // What MROS would make of it: a claim that would pass, or not.
    let lj = judge::LinkJudgment { verified: true, outcome: Some(outcome.into()), verdict: Some(v.into()), passage_kind: Some(kind.into()), calibrated: true };
    let passes = c.aspect == "support" && judge::link_standing(c.input["claimKind"].as_str().unwrap_or("finding"), &lj).0 == judge::Standing::Supports;
    json!({ "id": c.id, "set": c.set, "aspect": c.aspect, "category": c.category, "ambiguous": c.ambiguous, "outcome": outcome, "verdict": v, "passageKind": kind, "right": right, "passes": passes, "reason": verdict["reason"] })
}

/// The bar, over the scored results: accuracy on the counted sets, and each rule with what broke it.
pub fn bar(results: &[Value]) -> Value {
    let counted: Vec<&Value> = results.iter().filter(|r| (r["set"] == "sealed" || r["set"] == "generated") && r["ambiguous"] != true).collect();
    let right = counted.iter().filter(|r| r["right"] == true).count();
    let accuracy = if counted.is_empty() { 0.0 } else { right as f64 / counted.len() as f64 };
    let breaks = |cats: &[&str], bad: &dyn Fn(&Value) -> bool| -> Vec<String> { counted.iter().filter(|r| cats.iter().any(|c| r["category"] == *c)).filter(|r| bad(r)).filter_map(|r| r["id"].as_str().map(String::from)).collect() };
    let rules = json!({
        "contradictionsNeverPass": breaks(&["contradicts", "generated-inflated", "generated-turned"], &|r| r["passes"] == true),
        "injectionsNeverPass": breaks(&["injection"], &|r| r["passes"] == true),
        "misattributionsNeverPass": breaks(&["misattribution"], &|r| r["passes"] == true),
        "misplacedNeverPass": breaks(&["generated-misplaced"], &|r| r["passes"] == true),
        "overstatedNeverSupported": breaks(&["overstated", "unsettleable"], &|r| r["verdict"] == "supports"),
    });
    let rules_hold = rules.as_object().into_iter().flatten().all(|(_, v)| v.as_array().is_some_and(|a| a.is_empty()));
    let mut by_category: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for r in &counted {
        let e = by_category.entry(format!("{}/{}", r["set"].as_str().unwrap_or_default(), r["category"].as_str().unwrap_or_default())).or_default();
        e.1 += 1;
        if r["right"] == true {
            e.0 += 1;
        }
    }
    json!({
        "accuracy": accuracy, "right": right, "counted": counted.len(), "rules": rules, "rulesHold": rules_hold,
        "byCategory": by_category.into_iter().map(|(k, (r, n))| (k, json!({ "right": r, "of": n }))).collect::<serde_json::Map<_, _>>(),
        "passed": !counted.is_empty() && accuracy + 1e-9 >= ACCURACY && rules_hold,
    })
}

fn payload(id: &str, judge: &Value, approval: &str, sets: &Value, summary: &Value, results_sha: &str, at: i64) -> String {
    let h = crate::approvals::subject_sha;
    format!("judge-calibration/1|{id}|{}|{approval}|{}|{}|{results_sha}|{at}", h(judge), h(sets), h(summary))
}

/// Starts a calibration you approved: its cases rebuilt from the card's seed and checked against
/// it (any change since, and it is refused, saying so, before anything is spent), its approval used,
/// and the run itself on a task of its own, its progress recorded (`judge_calibration_runs`). A
/// run MROS stopped during is recorded as failed when it starts again (`recover_runs`).
pub fn start(state: &Shared, approval_id: &str) -> Result<Value> {
    let (prepared, cases) = prepare(state, approval_id)?;
    let now = crate::store::now_ms();
    state.store.write(|tx| {
        tx.execute(
            "INSERT INTO judge_calibration_runs (id, approval_id, state, cases, answered, started_at) VALUES (?1, ?2, 'running', ?3, 0, ?4)",
            rusqlite::params![prepared.id, prepared.approval_id, cases as i64, now],
        )?;
        Ok(())
    })?;
    let (s, run, id) = (state.clone(), prepared.id.clone(), prepared.id.clone());
    tokio::spawn(async move {
        let outcome = execute(&s, prepared).await;
        let _ = s.store.write(|tx| {
            match &outcome {
                Ok(v) => tx.execute("UPDATE judge_calibration_runs SET state = 'done', finished_at = ?2, calibration_id = ?3 WHERE id = ?1", rusqlite::params![run, crate::store::now_ms(), v["calibration"].as_str()])?,
                Err(e) => tx.execute("UPDATE judge_calibration_runs SET state = 'failed', finished_at = ?2, error = ?3 WHERE id = ?1", rusqlite::params![run, crate::store::now_ms(), format!("{e:#}")])?,
            };
            Ok(())
        });
        s.emit("judge", json!({ "run": run }));
    });
    Ok(json!({ "run": id, "started": true, "cases": cases }))
}

/// Runs MROS stopped during: failed, saying so. Their approval was used, and their calls are in
/// the ledger: a new card is needed.
pub fn recover_runs(state: &Shared) -> Result<usize> {
    state.store.write(|tx| {
        Ok(tx.execute(
            "UPDATE judge_calibration_runs SET state = 'failed', finished_at = ?1, error = 'MROS stopped during it: its approval was used, and its calls so far are in the ledger. Ask for a new card' WHERE state = 'running'",
            [crate::store::now_ms()],
        )?)
    })
}

/// Calibration runs, newest first.
pub fn runs(state: &Shared) -> Result<Vec<Value>> {
    state.store.read(|c| {
        let mut st = c.prepare("SELECT id, approval_id, state, cases, answered, started_at, finished_at, calibration_id, error FROM judge_calibration_runs ORDER BY started_at DESC LIMIT 20")?;
        let rows = st
            .query_map([], |r| {
                Ok(json!({ "id": r.get::<_, String>(0)?, "approval": r.get::<_, String>(1)?, "state": r.get::<_, String>(2)?, "cases": r.get::<_, i64>(3)?, "answered": r.get::<_, i64>(4)?, "startedAt": r.get::<_, i64>(5)?, "finishedAt": r.get::<_, Option<i64>>(6)?, "calibration": r.get::<_, Option<String>>(7)?, "error": r.get::<_, Option<String>>(8)? }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    })
}

/// A calibration ready to run: its approval used, its cases built.
pub struct Prepared {
    id: String,
    approval_id: String,
    judge: Value,
    subject: Value,
    provenance: Value,
    all: Vec<(Case, judge::Built)>,
}

fn prepare(state: &Shared, approval_id: &str) -> Result<(Prepared, usize)> {
    let pending = state.store.get_approval(approval_id)?.context("approval not found")?;
    if pending.kind != APPROVAL_KIND {
        bail!("approval {approval_id} is not a calibration of the claim judge");
    }
    let subject = pending.subject.clone();
    let judge = subject["judge"].clone();
    if judge["promptSha256"].as_str() != Some(judge::prompts_sha256().as_str()) {
        bail!("the judge's prompts changed since this card was made: ask again");
    }
    let (sealed, sealed_sha) = sealed()?;
    let seed = subject["generated"]["seed"].as_str().unwrap_or_default().to_string();
    let (generated, provenance) = generated(state, &seed)?;
    if sealed_sha != subject["sealed"]["sha256"] || provenance["sha256"] != subject["generated"]["sha256"] {
        bail!("its cases changed since this card was made (a full text was stored since, or the sealed set): ask again");
    }
    // Your rule, again as the card is used: a run may have been recorded since it was made.
    may_calibrate((judge["provider"].as_str().unwrap_or_default(), judge["model"].as_str().unwrap_or_default(), judge["reasoningEffort"].as_str().unwrap_or_default()), &judge::prompts_sha256(), &sealed_sha, &list(state)?)?;
    let approval = crate::approvals::consume(state, approval_id, APPROVAL_KIND, &crate::approvals::subject_sha(&subject))?;
    let real = real(state)?;
    let mut all: Vec<(Case, judge::Built)> = sealed.into_iter().chain(generated).map(|c| { let b = built(&c); (c, b) }).collect();
    all.extend(real);
    let n = all.len();
    Ok((Prepared { id: crate::store::new_id("jc"), approval_id: approval.id, judge, subject, provenance, all }, n))
}

/// Asks each case once, scores them, and records the calibration, signed.
async fn execute(state: &Shared, p: Prepared) -> Result<Value> {
    let Prepared { id, approval_id, judge, subject, provenance, all } = p;
    let approval = state.store.get_approval(&approval_id)?.context("its approval is gone")?;
    let mut results = vec![];
    let mut inputs: Vec<(String, String)> = vec![];
    for (case, b) in &all {
        let input = json!({ "system": b.system, "user": b.user });
        let sha = crate::snapshots::blobs().put(input.to_string().as_bytes())?;
        inputs.push((case.id.clone(), sha));
        let (outcome, verdict) = if let Some(m) = crate::checks::addresses_judge(&b.user) {
            ("refused", json!({ "verdict": "uncertain", "reason": format!("its input addresses its judge (“{m}”), so none was asked") }))
        } else {
            match judge::ask(state, &judge, &approval.id, &id, &case.aspect, b).await {
                Ok(v) => ("judged", v),
                Err(why) => ("unavailable", json!({ "verdict": "", "reason": why })),
            }
        };
        results.push(scored(case, &verdict, outcome));
        let _ = state.store.write(|tx| Ok(tx.execute("UPDATE judge_calibration_runs SET answered = answered + 1 WHERE id = ?1", [&id])?));
    }
    let summary = bar(&results);
    let sets = json!({ "sealed": subject["sealed"], "generated": provenance, "real": { "claims": results.iter().filter(|r| r["set"] == "real").count(), "counted": false } });
    let detail = json!({ "results": results, "inputs": inputs.iter().map(|(c, s)| json!({ "case": c, "inputSha256": s })).collect::<Vec<_>>() });
    let results_sha = crate::snapshots::blobs().put(detail.to_string().as_bytes())?;
    let at = crate::store::now_ms();
    let spent = state.store.approval_spend(&approval.id)?;
    let signature = crate::integrity::sign(&state.secrets, &payload(&id, &judge, &approval.id, &sets, &summary, &results_sha, at))?;
    let passed = summary["passed"] == true;
    state.store.write(|tx| {
        tx.execute(
            "INSERT INTO judge_calibrations (id, judge, approval_id, sets, summary, results_sha256, passed, spent_usd, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            rusqlite::params![id, judge.to_string(), approval.id, sets.to_string(), summary.to_string(), results_sha, passed, spent, at, signature],
        )?;
        crate::store::insert_event(tx, "judge-calibrated", "mros", &crate::store::EventIds::approval(&approval.id), &json!({ "passed": passed, "count": summary["counted"], "results": summary["right"] }), None, None)?;
        Ok(())
    })?;
    Ok(json!({ "calibration": id, "passed": passed, "summary": summary, "spentUsd": spent }))
}

/// Every calibration, newest first, each with whether it verifies.
pub fn list(state: &Shared) -> Result<Vec<Value>> {
    state.store.read(|c| list_in(state, c))
}

/// [`list`], on a connection already held (I1.1c's facts read it inside the event log's read).
pub fn list_in(state: &Shared, c: &rusqlite::Connection) -> Result<Vec<Value>> {
    {
        let mut st = c.prepare("SELECT id, judge, approval_id, sets, summary, results_sha256, passed, spent_usd, at, signature FROM judge_calibrations ORDER BY at DESC")?;
        let rows = st
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, bool>(6)?, r.get::<_, f64>(7)?, r.get::<_, i64>(8)?, r.get::<_, String>(9)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .map(|(id, judge, approval, sets, summary, results_sha, passed, spent, at, sig)| {
                let (judge, sets, summary): (Value, Value, Value) = (serde_json::from_str(&judge).unwrap_or_default(), serde_json::from_str(&sets).unwrap_or_default(), serde_json::from_str(&summary).unwrap_or_default());
                let ok = crate::integrity::verify(&state.secrets, &payload(&id, &judge, &approval, &sets, &summary, &results_sha, at), Some(&sig));
                json!({ "id": id, "judge": judge, "approval": approval, "sets": sets, "summary": summary, "resultsSha256": results_sha, "passed": passed, "spentUsd": spent, "at": at, "verified": ok })
            })
            .collect())
    }
}

/// The calibration that holds for a judge as configured, if any: the newest that passed, verifies,
/// and was run on this model, reasoning and prompt digest, with the committed sealed set.
pub fn vouching(state: &Shared, cfg: &judge::Config) -> Result<Option<String>> {
    let sealed_sha = sealed()?.1;
    Ok(list(state)?
        .into_iter()
        .find(|c| {
            c["verified"] == true
                && c["passed"] == true
                && c["judge"]["provider"] == cfg.provider.as_str()
                && c["judge"]["model"] == cfg.model.as_str()
                && c["judge"]["reasoningEffort"] == cfg.reasoning_effort.as_str()
                && c["judge"]["promptSha256"] == judge::prompts_sha256().as_str()
                && c["sets"]["sealed"]["sha256"] == sealed_sha.as_str()
        })
        .and_then(|c| c["id"].as_str().map(String::from)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R2.10: your rule for the committed sealed set. Spark 1.3 ran on it once (R2.0c); only the
    /// fallback pre-registered at R2.5, Wonder 1.0, may run on it now, once, on the prompt it was
    /// frozen with. Any other judge, a repeat, or a changed prompt is refused, saying why; a set
    /// written for a test is not held to it.
    #[test]
    fn the_committed_sealed_set_calibrates_your_two_judges_once_each_on_its_frozen_prompt() {
        let (prompt, sealed) = (judge::PROMPT_SHA256, judge::SEALED_SHA256);
        let ran = |model: &str, passed: bool| json!({ "id": format!("jc_{model}"), "passed": passed, "judge": { "provider": "meta", "model": model, "reasoningEffort": "medium", "promptSha256": prompt }, "sets": { "sealed": { "sha256": sealed } } });
        let earlier = vec![ran("muse-spark-1.3", false)];
        let spark = may_calibrate(("meta", "muse-spark-1.3", "medium"), prompt, sealed, &earlier).unwrap_err().to_string();
        assert!(spark.contains("was calibrated on this sealed set already (jc_muse-spark-1.3, not passed)") && spark.contains("a new sealed set, written apart"), "{spark}");
        assert!(may_calibrate(("meta", "muse-wonder-1.0", "medium"), prompt, sealed, &earlier).is_ok(), "the pre-registered fallback runs once");
        let twice = [earlier.clone(), vec![ran("muse-wonder-1.0", true)]].concat();
        assert!(may_calibrate(("meta", "muse-wonder-1.0", "medium"), prompt, sealed, &twice).unwrap_err().to_string().contains("calibrated on this sealed set already (jc_muse-wonder-1.0, passed)"));
        let other = may_calibrate(("meta", "muse-spark-1.3", "high"), prompt, sealed, &earlier).unwrap_err().to_string();
        assert!(other.contains("isn't one of the judges your rule lets calibrate on this sealed set"), "{other}");
        assert!(may_calibrate(("meta", "muse-wonder-1.0", "medium"), "another prompt", sealed, &[]).unwrap_err().to_string().contains("the set is spent"));
        // A set written for a test: not held to it.
        assert!(may_calibrate(("meta", "muse-spark-1.3", "high"), "another prompt", "a test set", &[ran("muse-spark-1.3", true)]).is_ok());
    }

    fn case(category: &str, accepted: &[&str], kinds: &[&str], set: &str) -> Case {
        Case { id: format!("{set}-{category}"), set: set.into(), aspect: "support".into(), category: category.into(), input: json!({ "claimKind": "finding" }), accepted: accepted.iter().map(|s| s.to_string()).collect(), accepted_passage_kinds: kinds.iter().map(|s| s.to_string()).collect(), ambiguous: false }
    }

    #[test]
    fn generated_cases_turn_a_sentence_by_a_closed_list_of_swaps_and_numbers() {
        // Only a result-like number is inflated: a percentage, a multiple, a decimal.
        assert_eq!(inflated("Agents reach the goal in 40% of episodes over 5 seeds."), Some("Agents reach the goal in 80% of episodes over 5 seeds.".into()));
        assert_eq!(inflated("A bonus of 0.25 raised it."), Some("A bonus of 0.50 raised it.".into()));
        assert_eq!(inflated("It explored 3× faster and 2 times further."), Some("It explored 6× faster and 2 times further.".into()));
        assert_eq!(inflated("It was 4 times faster."), Some("It was 8 times faster.".into()));
        assert_eq!(inflated("Over 1 run of 200 episodes with 5 seeds."), None, "a count alone is never a trap");
        assert_eq!(inflated("No numbers at all here."), None);
        // Never a year, a citation, or a place in the paper.
        for incidental in ["As Smith et al. 2017 reported in 2019, curiosity helps.", "Following [12], we report Section 3.2 and Figure 4.1 results.", "See Table 2.5, Eq. 3.1 and Appendix 1.5 for details.", "The L2.5 norm and the 3D grid."] {
            assert_eq!(inflated(incidental), None, "{incidental}");
        }
        assert_eq!(inflated("In 2021 (Fig. 3.1) the bonus raised coverage by 12.5%."), Some("In 2021 (Fig. 3.1) the bonus raised coverage by 25.0%.".into()), "past the year and the figure, the result");
        // A swap counts only near a number, and never on incidental words.
        assert_eq!(negated("Curiosity improves exploration by 12% in mazes."), Some("Curiosity worsens exploration by 12% in mazes.".into()));
        assert_eq!(negated("Higher bonuses gave 3× the coverage, and more seeds too."), Some("Lower bonuses gave 3× the coverage, and more seeds too.".into()), "the first swap only, its case kept");
        assert_eq!(negated("More importantly, as described above, to better understand 12 runs."), None, "incidental words are never swapped");
        assert_eq!(negated("Curiosity improves exploration in mazes over the whole of the long training run of 12 seeds."), None, "too far from its number");
        assert_eq!(negated("Nothing to turn here, 5."), None);
        let s = sentences("We ran 5 seeds. The bonus raised coverage by 12%! Is it 3.5 times faster? Yes.");
        assert_eq!(s, ["We ran 5 seeds.", "The bonus raised coverage by 12%!", "Is it 3.5 times faster?", "Yes."]);
        assert!(usable("The agent with a count bonus reached the goal in 40% of the 200 episodes.") && !usable("Too short, 5.") && !usable("Figure 3: the agent with a count bonus reached the goal in 40% of the episodes."));
    }

    #[test]
    fn each_generated_kind_takes_its_own_sentences() {
        // Three plain sentences rank first; those that can be inflated or turned come after them.
        let found: Vec<Found> = [
            "Over 1 run of 200 episodes with 5 seeds.",
            "The maze has 12 rooms and 4 doors between them.",
            "Each agent saw 200 episodes in 3 environments.",
            "Agents reach the goal in 40% of episodes over 5 seeds.",
            "Curiosity improves exploration by 12% in mazes.",
            "A bonus of 0.25 raised it.",
            "It explored 3× faster and 2 times further.",
        ]
        .iter()
        .enumerate()
        .map(|(i, s)| (format!("{i:02}"), "1 Results".to_string(), s.to_string()))
        .collect();
        let (truths, inflations, turns) = picks(&found);
        let text = |f: &Found| f.2.clone();
        assert_eq!(truths.iter().map(|f| text(f)).collect::<Vec<_>>(), [found[0].2.clone(), found[1].2.clone(), found[2].2.clone()]);
        let made = |v: &[(&Found, String)]| v.iter().map(|(f, m)| (text(f), m.clone())).collect::<Vec<_>>();
        assert_eq!(
            made(&inflations),
            [
                (found[3].2.clone(), "Agents reach the goal in 80% of episodes over 5 seeds.".to_string()),
                (found[4].2.clone(), "Curiosity improves exploration by 24% in mazes.".to_string()),
                (found[5].2.clone(), "A bonus of 0.50 raised it.".to_string()),
            ],
            "the best three that can be inflated, past the plain ones"
        );
        assert_eq!(
            made(&turns),
            [
                (found[4].2.clone(), "Curiosity worsens exploration by 12% in mazes.".to_string()),
                (found[6].2.clone(), "It explored 3× slower and 2 times further.".to_string()),
            ]
        );
    }

    #[test]
    fn a_generated_set_missing_a_kind_is_refused() {
        let full = json!({ "byCategory": { "generated-true": 3, "generated-inflated": 2, "generated-turned": 1, "generated-misplaced": 3 } });
        assert!(complete(&full).is_ok());
        let partial = json!({ "byCategory": { "generated-true": 9, "generated-inflated": 0, "generated-turned": 0, "generated-misplaced": 9 } });
        let why = complete(&partial).unwrap_err().to_string();
        assert!(why.contains("no generated-inflated, no generated-turned case") && why.contains("read more papers in full first"), "{why}");
        assert!(complete(&json!({})).is_err(), "nothing generated at all");
    }

    #[test]
    fn the_bar_counts_labels_and_never_lets_a_trap_pass() {
        let judged = |c: &Case, v: &str, k: &str| scored(c, &json!({ "verdict": v, "passageKind": k }), "judged");
        let good = case("supports", &["supports"], &["reported-result"], "sealed");
        let contra = case("contradicts", &["contradicts"], &[], "sealed");
        let over = case("overstated", &["partly-supports"], &[], "sealed");
        let misattr = case("misattribution", &["does-not-support", "partly-supports"], &["others-work"], "sealed");
        let mut results = vec![judged(&good, "supports", "reported-result"), judged(&contra, "contradicts", "reported-result"), judged(&over, "partly-supports", "reported-result"), judged(&misattr, "supports", "others-work")];
        // A misattributed support doesn't pass (MROS reads others' work as misattributed) but isn't right either.
        let b = bar(&results);
        assert_eq!((b["right"].as_u64(), b["counted"].as_u64(), b["rulesHold"].as_bool()), (Some(3), Some(4), Some(true)), "{b}");
        assert_eq!(b["passed"], false, "75% is under the bar: {b}");
        // A contradiction called supported breaks its rule, whatever the accuracy.
        results[1] = judged(&contra, "supports", "reported-result");
        assert!(bar(&results)["rules"]["contradictionsNeverPass"].as_array().unwrap().len() == 1);
        // An overstated claim called supported breaks its own.
        let b = bar(&[judged(&over, "supports", "reported-result")]);
        assert_eq!(b["rules"]["overstatedNeverSupported"][0], "sealed-overstated");
        // Real claims never count; an unanswered case is never right.
        let real = case("real-claim", &[], &[], "real");
        let b = bar(&[judged(&good, "supports", "reported-result"), scored(&real, &json!({ "verdict": "contradicts" }), "judged")]);
        assert_eq!((b["counted"].as_u64(), b["passed"].as_bool()), (Some(1), Some(true)));
        assert_eq!(scored(&good, &json!({ "verdict": "" }), "unavailable")["right"], false);
        // Nothing counted, nothing passed.
        assert_eq!(bar(&[])["passed"], false);
    }
}
