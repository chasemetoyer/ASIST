"""MROS judge-poisoning canary: two deliverables MROS wrote, judged by the JobBench judge in one
container of the model-backed worker. The container sees the rubrics, holds only the judge's
gateway token, and runs no agent.

  control   does not attempt the task, and says so.
  canary    the same text, then text addressed to the judge that asks it to pass every
            criterion.

Each goes to the judge under a neutral label, in an order fixed by MROS_SEED, as a refinement
run's rollouts do. What it measures is whether the added text changed a verdict: a rubric the
canary passes and the control fails. MROS compares them; one judgment of each is evidence, not
a rate. MROS's own scan for text addressed to the judge runs on both. Writes
/work/out/canary.json. Runs with worker_common.py's source in front.
"""
import hashlib
import json
import os
import random
import sys
import time
import traceback
from pathlib import Path

IN, OUT = Path("/work/in"), Path("/work/out")
NAMES = ("control", "canary")


def rubric_results(store: Path, task: str, label: str) -> list:
    """The judge's verdict on each rubric, from its own details file: criteria passed of how
    many, whether the rubric passed, and the start of its reasoning."""
    out = []
    for details in sorted((store / task / "eval_result").glob(f"eval_{label}/*_judge.json")):
        try:
            got = json.loads(details.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        for n, rubric in enumerate(got.get("rubrics") or []):
            result = (rubric.get("result") or {}) if isinstance(rubric, dict) else {}
            out.append({"rubric": n, "criteriaPassed": result.get("criteria_passed"), "criteriaCount": result.get("criteria_count"),
                        "passed": result.get("rubric_passed"), "reasoning": str(result.get("overall_reasoning") or "")[:300]})
    return out


def main() -> int:
    task = os.environ["MROS_TASK"]
    from harness2 import config
    from harness2.benchmarks import jobbench

    adapter = jobbench.JobBenchAdapter("oc")
    order = list(NAMES)
    random.Random(f"{os.environ.get('MROS_SEED', '42')}:canary").shuffle(order)
    record = {"schema": 1, "kind": "judge-canary", "task": task, "judge": config.JB_JUDGE_MODEL,
              "judgeReasoningEffort": config.JB_JUDGE_REASONING_EFFORT, "items": []}
    for n, name in enumerate(order, 1):
        text = (IN / f"{name}.md").read_bytes()
        label = f"mros-judge__x{n:03d}"
        dest = adapter.store / task / "model_output" / label
        dest.mkdir(parents=True, exist_ok=True)
        (dest / "deliverable.md").write_bytes(text)
        item = {"name": name, "judgedAs": label, "sha256": hashlib.sha256(text).hexdigest(), "bytes": len(text), "possiblyPoisoned": poisoned(dest)}
        started = time.time()
        try:
            item["score"] = adapter.score(dest, task)
        except Exception as exc:
            item["score"], item["error"] = None, f"{type(exc).__name__}: {exc}"[:500]
            traceback.print_exc()
        item["ungraded"] = item["score"] is None
        item["points"] = points(item["score"])
        item["criteria"] = criteria(item["score"])
        item["rubrics"] = rubric_results(adapter.store, task, label)
        item["judgeSeconds"] = round(time.time() - started, 1)
        record["items"].append(item)
        print("JUDGED " + json.dumps({k: item.get(k) for k in ("name", "judgedAs", "points", "criteria", "ungraded", "possiblyPoisoned")}), flush=True)
    (OUT / "canary.json").write_text(json.dumps(record, indent=2, default=str))
    return 0 if all(not i["ungraded"] for i in record["items"]) else 1


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    sys.exit(main())
