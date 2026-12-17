//! I1.3a (test builds only): a synthetic store, for timing reads at scale (`docs/I1-PLAN.md`
//! § I1.3). Its rows are signed with this MROS's own key, in the shapes real rows take, so a timed
//! read takes the same path: tickets with their status rows, research claims with their judgments,
//! and an agent's stream of events filling the rest.
use crate::server::Shared;
use crate::store::{insert_event, new_id, now_ms, EventIds};
use anyhow::Result;
use serde_json::{json, Value};

/// Builds `tickets` tickets in objectives of 20, `records` claims spread over them (each judged),
/// and events up to `events` in all.
pub fn build(state: &Shared, events: usize, tickets: usize, records: usize) -> Result<Value> {
    let start = now_ms() - 30 * 24 * 3_600_000;
    let per = 20usize;
    let objectives = tickets.div_ceil(per).max(1);
    let mut roots = vec![];
    for o in 0..objectives {
        let n = per.min(tickets - o * per);
        let ids = state.store.write(|tx| crate::engine::synthetic_tree(state, tx, n, start + o as i64 * 60_000))?;
        roots.push(ids[0].clone());
    }
    let per_root = records / roots.len();
    for (k, root) in roots.iter().enumerate() {
        state.store.write(|tx| {
            for i in 0..per_root {
                let at = start + k as i64 * 60_000 + 1_000 + i as i64;
                let id = new_id("rr");
                let r = crate::research::Record {
                    id: id.clone(), root_id: root.clone(), kind: "claim".into(), version: 1, lineage: id.clone(), replaces: None,
                    body: json!({ "text": format!("Synthetic finding {i}: a count bonus helps in sparse gridworlds."), "kind": "finding", "evidence": [ { "source": "arXiv:2312.00001", "quote": "We show a count bonus helps in sparse gridworlds" } ] }),
                    verification: json!({ "level": 1, "status": "verified", "links": [ { "link": 0, "source": "arxiv:2312.00001", "status": "verified" } ], "premises": [] }),
                    author: "as_synthetic".into(), ticket_id: Some(root.clone()), profile_id: Some("novelty-analyst".into()), harness_version_id: None, model: None, created_at: at,
                };
                crate::research::insert(state, tx, &r)?;
                let ids = EventIds { ticket_id: Some(root.clone()), correlation_id: Some(root.clone()), ..Default::default() };
                insert_event(tx, "research-recorded", "agent", &ids, &json!({ "kind": "claim", "version": 1, "record": id, "status": "verified" }), Some(at), None)?;
                let j = crate::judge::Judgment {
                    id: new_id("rj"), root_id: root.clone(), record_id: id.clone(), aspect: "support".into(), item: "link:0".into(),
                    judge: json!({ "provider": "meta", "model": "synthetic", "promptVersion": "synthetic", "calibration": null }), input_sha256: "0".repeat(64), passage_sha256: None,
                    window: Value::Null, outcome: "judged".into(), verdict: json!({ "verdict": "supports" }), at: at + 1,
                };
                crate::judge::insert(state, tx, &j)?;
                insert_event(tx, "research-judged", "mros", &EventIds { correlation_id: Some(root.clone()), ..Default::default() }, &json!({ "record": id, "kind": "support", "status": "judged", "verdict": "supports" }), Some(at + 1), None)?;
            }
            Ok(())
        })?;
    }
    // Experiments: 5 projects of 40, each with 5 runs; one claim per objective names a run.
    let mut run_ids = vec![];
    state.store.write(|tx| {
        for p in 0..5 {
            let project = format!("proj_synthetic{p}");
            tx.execute("INSERT INTO projects (id, name, path, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)", rusqlite::params![project, format!("synthetic {p}"), format!("/nonexistent/synthetic{p}"), start])?;
            for e in 0..40 {
                let exp = format!("exp_synthetic{p}x{e}");
                tx.execute(
                    "INSERT INTO experiments (id, project_id, slug, title, kind, command, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 'baseline', 'python3 job.py', ?5, ?5)",
                    rusqlite::params![exp, project, format!("e{e}"), format!("Synthetic experiment {e}"), start + e],
                )?;
                for r in 0..5 {
                    let run = format!("run_synthetic{p}x{e}x{r}");
                    tx.execute(
                        "INSERT INTO runs (id, experiment_id, status, backend, command, log_path, started_at, finished_at, manifest) VALUES (?1, ?2, 'done', 'local', 'python3 job.py', '/nonexistent', ?3, ?4, '{}')",
                        rusqlite::params![run, exp, start + r * 1000, start + r * 1000 + 500],
                    )?;
                    run_ids.push(run);
                }
            }
        }
        Ok(())
    })?;
    state.store.write(|tx| {
        for (k, root) in roots.iter().enumerate() {
            let id = new_id("rr");
            let run = &run_ids[k % run_ids.len()];
            let r = crate::research::Record {
                id: id.clone(), root_id: root.clone(), kind: "claim".into(), version: 1, lineage: id.clone(), replaces: None,
                body: json!({ "text": "A synthetic measurement.", "kind": "measurement", "evidence": [ { "run": run, "metric": "steps", "value": 10.0 } ] }),
                verification: json!({ "level": 1, "status": "verified", "links": [ { "link": 0, "run": run, "status": "verified" } ], "premises": [] }),
                author: "as_synthetic".into(), ticket_id: Some(root.clone()), profile_id: Some("novelty-analyst".into()), harness_version_id: None, model: None, created_at: start + 5_000,
            };
            crate::research::insert(state, tx, &r)?;
        }
        Ok(())
    })?;
    // An agent's stream fills the rest, in batches.
    let written: i64 = state.store.read(|c| Ok(c.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))?))?;
    let mut left = events.saturating_sub(written as usize);
    let mut n = 0usize;
    while left > 0 {
        let batch = left.min(10_000);
        state.store.write(|tx| {
            for i in 0..batch {
                let root = &roots[(n + i) % roots.len()];
                let ids = EventIds { ticket_id: Some(root.clone()), assignment_id: Some("as_synthetic".into()), runtime: Some("script".into()), ..Default::default() };
                let (kind, payload) = if (n + i) % 3 == 0 { ("tool-started", json!({ "tool": "bash" })) } else { ("agent-message", json!({ "summary": format!("synthetic step {}", n + i) })) };
                insert_event(tx, kind, "agent", &ids, &payload, Some(start + (n + i) as i64 * 20), None)?;
            }
            Ok(())
        })?;
        n += batch;
        left -= batch;
    }
    let count = |table: &str| -> Result<i64> { state.store.read(|c| Ok(c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?)) };
    Ok(json!({ "events": count("events")?, "tickets": count("tickets")?, "records": count("research_records")?, "judgments": count("research_judgments")?, "objectives": roots }))
}

/// I1.7 (test builds): an experiment with a pilot and a confirmatory sweep, their cards signed with
/// this MROS's key, their result rows signed (some seeds censored), and MROS's result record with a
/// refuted hypothesis: what the Experiment Explorer reads, along the paths real rows take.
pub fn sweep_fixture(state: &Shared) -> Result<Value> {
    let now = now_ms();
    let root = state.store.write(|tx| crate::engine::synthetic_tree(state, tx, 1, now))?.remove(0);
    let (project, exp) = (new_id("proj"), new_id("exp"));
    state.store.write(|tx| {
        tx.execute("INSERT INTO projects (id, name, path, created_at, updated_at) VALUES (?1, 'fixture', '/nonexistent/fixture', ?2, ?2)", rusqlite::params![project, now])?;
        tx.execute(
            "INSERT INTO experiments (id, project_id, slug, title, kind, command, created_at, updated_at) VALUES (?1, ?2, 'memory-size', 'Memory size and steps to goal', 'baseline', 'python3 run.py', ?3, ?3)",
            rusqlite::params![exp, project, now],
        )?;
        Ok(())
    })?;
    let mut runs = serde_json::Map::new();
    for (phase, seeds) in [("pilot", 1..=5i64), ("confirmatory", 6..=15i64)] {
        let subject = json!({ "phase": phase, "experimentId": exp, "rootId": root, "arms": ["small", "large"] });
        let sha = crate::approvals::subject_sha(&subject);
        let card = state.store.insert_approval("modal-sweep", &format!("A {phase} sweep of memory size"), "fixture", &subject, &sha, &json!({}), 0.1, 0.5, "agent", 3_600_000)?;
        let sig = crate::integrity::sign(&state.secrets, &crate::integrity::approval_payload(&card.id, &card.kind, &card.subject_sha256, card.max_usd))?;
        state.store.decide_approval(&card.id, true, Some(&sig))?;
        let run = new_id("run");
        let manifest = json!({ "sweep": { "approvalId": card.id, "phase": phase, "rootId": root, "arms": ["small", "large"], "shards": 2, "spec": { "cpu": 1.0, "memoryMib": 1024, "timeoutSeconds": 600 } } });
        // Its folder: the shard plan and what the launcher recorded of each shard (I1.11).
        let dir = crate::paths::run_dir(&run);
        std::fs::create_dir_all(dir.join("shards"))?;
        std::fs::write(dir.join("sweep.json"), json!({ "shards": [ { "shard": 1, "arm": "small", "from": 1, "to": 5 }, { "shard": 2, "arm": "large", "from": 1, "to": 5 } ] }).to_string())?;
        std::fs::write(dir.join("shards/1.json"), json!({ "shard": 1, "started": 100.0, "ended": 130.0, "exit": 0 }).to_string())?;
        std::fs::write(dir.join("shards/2.json"), json!({ "shard": 2, "started": 100.0, "ended": 160.0, "exit": -15, "cut": true }).to_string())?;
        state.store.write(|tx| {
            tx.execute(
                "INSERT INTO runs (id, experiment_id, status, backend, command, log_path, started_at, finished_at, run_dir, manifest) VALUES (?1, ?2, 'done', 'modal', 'modal run', '/nonexistent', ?3, ?4, ?5, ?6)",
                rusqlite::params![run, exp, now, now + 60_000, dir.to_string_lossy(), manifest.to_string()],
            )?;
            for (arm, base) in [("small", 100.0), ("large", 80.0)] {
                for seed in seeds.clone() {
                    let censored = arm == "large" && seed == *seeds.start();
                    let mut r = crate::sweep::Row {
                        id: String::new(), run_id: run.clone(), root_id: root.clone(), experiment_id: exp.clone(), shard: if arm == "small" { 1 } else { 2 }, arm: arm.into(), seed,
                        metric: "steps".into(), value: Some(base + seed as f64), censored, why: censored.then(|| "its shard was cut at the sweep's wall clock".to_string()), phase: phase.into(), at: now,
                    };
                    r.id = format!("sr_{}", crate::gateway::sha256_hex(format!("{}|{}|{}|{}", r.run_id, r.arm, r.seed, r.metric).as_bytes()).chars().take(24).collect::<String>());
                    let signature = crate::integrity::sign(&state.secrets, &crate::sweep::payload(&r))?;
                    tx.execute(
                        "INSERT INTO sweep_results (id, run_id, root_id, experiment_id, shard, arm, seed, metric, value, censored, why, phase, at, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                        rusqlite::params![r.id, r.run_id, r.root_id, r.experiment_id, r.shard, r.arm, r.seed, r.metric, r.value, r.censored, r.why, r.phase, r.at, signature],
                    )?;
                }
            }
            Ok(())
        })?;
        runs.insert(phase.into(), json!(run));
    }
    let conf = runs["confirmatory"].as_str().unwrap_or_default().to_string();
    let rid = new_id("rr");
    let record = crate::research::Record {
        id: rid.clone(), root_id: root.clone(), kind: "result".into(), version: 1, lineage: rid.clone(), replaces: None,
        body: json!({
            "run": conf, "phase": "confirmatory",
            "tests": [ { "name": "primary", "hypothesis": "rr_fixtureh1", "status": "refuted", "metric": "steps", "arms": ["small", "large"], "p": 0.003 } ],
            "hypotheses": { "rr_fixtureh1": { "status": "refuted", "tests": [ { "test": "primary", "status": "refuted" } ] } },
        }),
        verification: json!({ "level": 1, "status": "verified", "by": "mros" }), author: "mros".into(), ticket_id: Some(root.clone()), profile_id: None, harness_version_id: None, model: None, created_at: now + 1,
    };
    state.store.write(|tx| crate::research::insert(state, tx, &record))?;
    Ok(json!({ "experiment": exp, "project": project, "root": root, "runs": runs, "result": rid }))
}

/// I1.8 (test builds): three TaskBench runs targeting `version`, their results written as TaskBench
/// writes them: one whose candidate cleared the pre-registered rule, one where none did, and one not
/// reproduced. Each judged run's notes name the judge's model beside its authors'.
pub fn harness_runs_fixture(state: &Shared, version: &str, profile: &str) -> Result<Value> {
    let now = now_ms();
    let improvement = new_id("imp");
    let caveat = "The claim judge is Wonder, the same model as the agents it judges: its verdicts can share their blind spots.";
    let arm = |clears: bool| json!({ "clears": clears, "why": null, "parts": [ { "task": "t1", "role": "development", "rule": { "clears": clears, "measured": true } }, { "task": "t2", "role": "heldOut", "rule": { "clears": clears, "measured": true } } ] });
    // Each word of the taxonomy (I1.11, I1-H1: all six, not three), with the status that makes it.
    let cases = [
        ("demonstrated", "done", json!({ "complete": true, "reproduced": true, "evaluated": 12, "quality": { "rule": { "1": arm(true), "2": arm(false) }, "notes": [caveat] } })),
        ("no candidate cleared", "done", json!({ "complete": true, "reproduced": true, "evaluated": 12, "quality": { "rule": { "1": arm(false), "2": arm(false) }, "notes": [caveat] } })),
        ("not reproduced", "done", json!({ "complete": false, "reproduced": false, "evaluated": 0 })),
        ("inconclusive", "done", json!({ "complete": true, "reproduced": true, "evaluated": 12, "quality": { "notes": [] } })),
        ("incomplete", "done", json!({ "complete": false, "reproduced": true, "evaluated": 4 })),
        ("in progress", "running", json!({ "complete": false, "reproduced": true, "evaluated": 0 })),
    ];
    let mut runs = serde_json::Map::new();
    state.store.write(|tx| {
        tx.execute(
            "INSERT INTO improvements (id, benchmark, profile_id, target_version_id, request, created_at, signature) VALUES (?1, 'taskbench', ?2, ?3, '{}', ?4, 'fixture')",
            rusqlite::params![improvement, profile, version, now],
        )?;
        Ok(())
    })?;
    for (k, (word, status, results)) in cases.into_iter().enumerate() {
        let run = new_id("run");
        let dir = crate::paths::run_dir(&run);
        std::fs::create_dir_all(dir.join("refine"))?;
        std::fs::write(dir.join("refine/taskbench-results.json"), results.to_string())?;
        let manifest = json!({ "refinement": { "benchmark": "taskbench", "approvalId": "appr_fixture" } });
        state.store.write(|tx| {
            tx.execute(
                "INSERT INTO runs (id, experiment_id, status, backend, command, log_path, started_at, finished_at, run_dir, manifest) VALUES (?1, 'exp_taskbench', ?6, 'colima', 'taskbench', '/nonexistent', ?2, ?3, ?4, ?5)",
                rusqlite::params![run, now + k as i64, (status == "done").then_some(now + k as i64 + 60_000), dir.to_string_lossy(), manifest.to_string(), status],
            )?;
            tx.execute("INSERT INTO improvement_runs (run_id, improvement_id, approval_id, at, signature) VALUES (?1, ?2, 'appr_fixture', ?3, 'fixture')", rusqlite::params![run, improvement, now + k as i64])?;
            Ok(())
        })?;
        runs.insert(word.into(), json!(run));
    }
    // A chat turn run on the version, signed as the chat records it (I1.11).
    let mut turn = crate::store::HarnessTurn {
        id: new_id("ht"), message_id: new_id("msg"), chat_id: new_id("chat"), profile_id: profile.into(), version_id: version.into(), digest: "fixture".into(), rendered: "fixture".into(),
        runtime: "opencode v2.2.5".into(), model: None, metered: false, approval_id: None, settings: json!({}), at: now, signature: String::new(),
    };
    turn.signature = crate::integrity::sign(&state.secrets, &crate::profiles::turn_payload(&turn))?;
    state.store.insert_turn(&turn)?;
    Ok(json!({ "improvement": improvement, "runs": runs, "chatTurn": turn.id }))
}

/// I1.9 (test builds): a claim's whole chain, along the paths real rows take: a stored passage, a
/// claim verified against it (MROS's level-1 check), an inference citing the claim, the claim
/// judge's verdict, the Research Critic's assessment, and your review.
pub fn memory_fixture(state: &Shared, extra: &str) -> Result<Value> {
    let now = now_ms();
    let root = state.store.write(|tx| crate::engine::synthetic_tree(state, tx, 1, now))?.remove(0);
    let passage = format!("Results. In our runs, agents with a count bonus reach the goal in 40% of episodes, against 12% without it, over 20 seeds.{extra}");
    let sha = crate::snapshots::blobs().put(passage.as_bytes())?;
    let (claim, inference, critique) = (new_id("rr"), new_id("rr"), new_id("rr"));
    let record = |id: &str, kind: &str, body: Value, verification: Value, author: &str, profile: &str, at: i64| crate::research::Record {
        id: id.into(), root_id: root.clone(), kind: kind.into(), version: 1, lineage: id.into(), replaces: None, body, verification, author: author.into(),
        ticket_id: Some(root.clone()), profile_id: Some(profile.into()), harness_version_id: None, model: None, created_at: at,
    };
    let records = [
        record(&claim, "claim",
            json!({ "text": "A count bonus raised success to 40% of episodes.", "kind": "finding", "evidence": [ { "source": "arXiv:2312.00001", "quote": "agents with a count bonus reach the goal in 40% of episodes" } ] }),
            json!({ "level": 1, "status": "verified", "links": [ { "link": 0, "source": "arxiv:2312.00001", "status": "verified", "where": "full text, section 1: Results", "abstractOnly": false, "found": { "in": "fulltext", "section": 1, "textSha256": sha, "passageSha256": sha } } ], "premises": [] }),
            "as_fixture", "novelty-analyst", now + 1),
        record(&inference, "claim",
            json!({ "text": "So counting may help in mazes too.", "kind": "inference", "premises": [claim] }),
            json!({ "level": 1, "status": "verified", "links": [], "premises": [ { "claim": claim, "status": "verified" } ] }),
            "as_fixture", "novelty-analyst", now + 2),
        record(&critique, "critique",
            json!({ "target": claim, "claimReviews": [ { "claim": claim, "assessment": "supported" } ], "rating": "sound", "recommends": "proceed" }),
            json!({ "level": 1, "status": "verified", "links": [], "premises": [] }),
            "as_critic", "research-critic", now + 3),
    ];
    state.store.write(|tx| {
        for r in &records {
            crate::research::insert(state, tx, r)?;
        }
        let j = crate::judge::Judgment {
            id: new_id("rj"), root_id: root.clone(), record_id: claim.clone(), aspect: "support".into(), item: "link:0".into(),
            judge: json!({ "provider": "meta", "model": "muse-spark-1.3", "promptVersion": "fixture", "calibration": null }), input_sha256: "0".repeat(64), passage_sha256: Some(sha.clone()),
            window: json!({ "passageSha256": sha }), outcome: "judged".into(), verdict: json!({ "verdict": "supports", "reason": "the judge's own words, never shown to agents" }), at: now + 4,
        };
        crate::judge::insert(state, tx, &j)?;
        Ok(())
    })?;
    crate::judge::review(state, &root, &claim, "supported", "the passage states it")?;
    Ok(json!({ "root": root, "claim": claim, "inference": inference, "critique": critique }))
}

/// I1.11 (test builds): model calls for spend's figures, under a card that verifies: an objective's
/// judge's (metered; one with the provider's own cost), one still in flight (charged at its
/// reservation), and one no mapping places (unattributed).
pub fn spend_fixture(state: &Shared) -> Result<Value> {
    let now = now_ms();
    let root = state.store.write(|tx| crate::engine::synthetic_tree(state, tx, 1, now))?.remove(0);
    let subject = json!({ "rootId": root, "fixture": "spend" });
    let sha = crate::approvals::subject_sha(&subject);
    let card = state.store.insert_approval("research-objective", "A synthetic objective's card", "fixture", &subject, &sha, &json!({}), 0.5, 5.0, "agent", 3_600_000)?;
    let sig = crate::integrity::sign(&state.secrets, &crate::integrity::approval_payload(&card.id, &card.kind, &card.subject_sha256, card.max_usd))?;
    state.store.decide_approval(&card.id, true, Some(&sig))?;
    // A turn whose runtime reported its own spend, outside the gateway (no gateway call of its own).
    let turn = state.store.write(|tx| crate::engine::synthetic_turn(state, tx, &root, 0.37, now))?;
    let judge = format!("{root}-verify");
    let calls: [(&str, &str, f64, Option<f64>, Option<f64>); 4] = [
        (judge.as_str(), "ok", 0.05, Some(0.0123), None),
        (judge.as_str(), "ok", 0.05, Some(0.0200), Some(0.0187)),
        (judge.as_str(), "in_flight", 0.725, None, None),
        ("nothing_maps_this", "ok", 0.05, Some(0.0042), None),
    ];
    state.store.write(|tx| {
        for (n, (run, status, reserved, estimated, actual)) in calls.iter().enumerate() {
            tx.execute(
                "INSERT INTO model_calls (id, approval_id, grant_id, run_id, role, provider, model, endpoint, stream, status, reserved_usd, estimated_usd, actual_usd, usage_reported, request_sha256, attempt, started_at, finished_at) \
                 VALUES (?1, ?2, 'gr_fixture', ?3, 'verifier', 'meta', 'muse-spark-1.3', 'chat', 0, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10, ?11)",
                rusqlite::params![new_id("mc"), card.id, run, status, reserved, estimated, actual, i64::from(estimated.is_some()), "0".repeat(64), now + n as i64, (*status != "in_flight").then_some(now + n as i64 + 10)],
            )?;
        }
        Ok(())
    })?;
    Ok(json!({ "root": root, "card": card.id, "turn": turn }))
}

