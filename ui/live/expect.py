"""I1.11, Part 3 (I1-G1, I1-R4): what the packaged UI must show, read from your store by SQL
(`mode=ro`): for each view's kind, the five newest rows by rowid, with the fields the gate compares;
and the Research Critic's baseline version's evidence. Ids, names and counts only: no body, no text.

  python3 -I live/expect.py OUT.json    (OUT.json outside the repository: it holds your ids and names)
  MROS_LIVE_EXPECT=OUT.json npm run e2e:live
"""
import json, os, sqlite3, sys

DB = os.path.expanduser("~/Library/Application Support/MROS/mros.db")
SPEND = "CASE WHEN status = 'in_flight' THEN reserved_usd ELSE COALESCE(estimated_usd, reserved_usd) END"
c = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
q = lambda sql, *a: c.execute(sql, a).fetchall()
out = {}
out["events"] = [{"id": i, "kind": k, "at": at, "ticketId": t, "seq": s} for i, k, at, t, s in q("SELECT id, kind, at, ticket_id, seq FROM events ORDER BY rowid DESC LIMIT 5")]
out["tickets"] = [
    {"id": i, "title": title, "status": (q("SELECT status FROM ticket_status WHERE ticket_id = ? ORDER BY at DESC, rowid DESC LIMIT 1", i) or [[None]])[0][0]}
    for i, title in q("SELECT id, title FROM tickets ORDER BY rowid DESC LIMIT 5")
]
# Tickets whose latest status row (by time, then rowid, as the Tasks list orders it) is "blocked".
out["blockedTickets"] = q(
    "SELECT COUNT(*) FROM tickets t WHERE (SELECT s.status FROM ticket_status s WHERE s.ticket_id = t.id"
    " ORDER BY s.at DESC, s.rowid DESC LIMIT 1) = 'blocked'"
)[0][0]
out["cards"] = [
    {"id": i, "cents": round(usd * 100)}
    for i, usd in q(f"SELECT a.id, (SELECT SUM({SPEND}) FROM model_calls m WHERE m.approval_id = a.id) FROM approvals a WHERE EXISTS (SELECT 1 FROM model_calls m WHERE m.approval_id = a.id) ORDER BY a.rowid DESC LIMIT 5")
]
out["experiments"] = [
    {"id": i, "title": title, "projectId": p, "runs": [{"id": r, "status": st} for r, st in q("SELECT id, status FROM runs WHERE experiment_id = ? ORDER BY rowid DESC LIMIT 3", i)]}
    for i, title, p in q("SELECT id, title, project_id FROM experiments ORDER BY rowid DESC LIMIT 5")
]
out["versions"] = [{"id": i, "name": n} for i, n in q("SELECT id, name FROM harness_versions ORDER BY rowid DESC LIMIT 5")]
out["harnessRuns"] = [
    {"run": r, "version": v}
    for r, v in q("SELECT ir.run_id, i.target_version_id FROM improvement_runs ir JOIN improvements i ON i.id = ir.improvement_id ORDER BY ir.rowid DESC LIMIT 5")
]
out["records"] = [{"id": i, "kind": k, "version": v, "objective": r, "author": a} for i, k, v, r, a in q("SELECT id, kind, version, root_id, author FROM research_records ORDER BY rowid DESC LIMIT 5")]
# I1-R4: the Research Critic's baseline (its first adoption), and what its evidence must hold.
base = q("SELECT version_id FROM harness_adoptions WHERE profile_id = 'research-critic' ORDER BY at, rowid LIMIT 1")
if base:
    v = base[0][0]
    turns = [r[0] for r in q("SELECT id FROM assignments WHERE harness_version_id = ?", v)]
    spend = sum((q(f"SELECT COALESCE(SUM({SPEND}), 0) FROM model_calls WHERE run_id = ? OR run_id = ? || '-judge'", t, t)[0][0] or 0.0) for t in turns)
    runs = {r[0] for r in q("SELECT run_id FROM harness_origins WHERE version_id = ?", v)}
    runs |= {r[0] for r in q("SELECT run_id FROM harness_evaluations WHERE version_id = ? OR baseline_version_id = ?", v, v)}
    runs |= {r[0] for r in q("SELECT ir.run_id FROM improvements i JOIN improvement_runs ir ON ir.improvement_id = i.id WHERE i.target_version_id = ?", v)}
    out["criticBaseline"] = {
        "version": v, "turns": len(turns), "turnIds": sorted(turns), "quality": q("SELECT COUNT(*) FROM quality_records WHERE harness_version_id = ?", v)[0][0],
        "runs": sorted(runs), "adoptions": q("SELECT COUNT(*) FROM harness_adoptions WHERE version_id = ? OR previous_version_id = ?", v, v)[0][0], "spendCents": round(spend * 100),
    }
json.dump(out, open(sys.argv[1], "w"), indent=1)
print({k: (len(v) if isinstance(v, list) else "set") for k, v in out.items()})
