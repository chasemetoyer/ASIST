"""MROS measured rollout: one Harness² JobBench rollout with the base harness, then its
judging, as two phases in two containers of the model-backed worker.

  MROS_PHASE=rollout   Runs the executor. Its container has an empty mount over the
                       withheld rubrics, task cards and search files, and only the
                       executor's gateway token. It refuses to start, before any model
                       call, unless the grading material is out of the agent's reach.
  MROS_PHASE=judging   Runs the JobBench judge on what the rollout delivered, in a fresh
                       container started after the rollout's container is gone. It sees
                       the rubrics, holds only the judge's token, and runs no agent code.

Every model call goes through the MROS gateway, which meters it per role under one
approval. This measures what a rollout and its judging cost. It is not an improvement
experiment, and its score is not reported as one.

The rollout gets one attempt: Harness² gives a rollout up to two, which could double the
cost of a measurement. Writes /work/out/measurement.json. Runs with worker_common.py's
source in front of its own.
"""
import json
import os
import shutil
import sys
import time
import traceback
from pathlib import Path

OUT = Path("/work/out")
STAGE = Path("/work/stage")
RUN_ID = "mros-measure/base1"
LABEL = RUN_ID.replace("/", "__")


def keep_logs(store: Path, task: str) -> None:
    """The runner's logs and the trajectory, kept whatever happened; on failure their
    tails also go to the MROS run log."""
    for src, dest in ((store / ".harness2-logs", "runner-logs"), (store / task / "model_traj", "model_traj")):
        if src.is_dir():
            shutil.copytree(src, OUT / dest, symlinks=True, dirs_exist_ok=True)
    for log in sorted((OUT / "runner-logs").rglob("*.log"))[-3:]:
        lines = log.read_text(errors="replace").splitlines()
        print(f"--- {log.relative_to(OUT)} (last {min(len(lines), 40)} lines)", flush=True)
        for line in lines[-40:]:
            print("    " + line[:400], flush=True)


def write(record: dict) -> None:
    (OUT / "measurement.json").write_text(json.dumps(record, indent=2, default=str))


def rollout() -> int:
    task = os.environ["MROS_TASK"]
    model = os.environ["HARNESS2_SOLVER_MODEL"]
    effort = os.environ.get("MROS_EXECUTOR_EFFORT", "")
    timeout = int(os.environ.get("MROS_TIMEOUT", "1800"))
    os.environ["OPENCODE_CONFIG"] = str(opencode_config({model: effort}))

    from harness2 import config
    from harness2.benchmarks import jobbench

    adapter = jobbench.JobBenchAdapter("oc", timeout=timeout)
    launch = adapter._run_runner

    # The JobBench runner's MAX_RETRIES counts attempts (Harness² passes 2).
    def one_attempt(runner, env, *, wall, label):
        return launch(runner, {**env, "MAX_RETRIES": "1"}, wall=wall, label=label)

    adapter._run_runner = one_attempt
    revision = json.loads((config.jb_repo() / "dataset" / "main" / ".harness2-download.json").read_text())["revision"]
    record = {
        "schema": 2, "kind": "harness2-measured-rollout", "task": task, "harness": "base",
        "executor": model, "executorEffort": effort or None, "judge": config.JB_JUDGE_MODEL,
        "judgeReasoningEffort": config.JB_JUDGE_REASONING_EFFORT, "timeoutSeconds": timeout,
        "attempts": 1, "datasetRevision": revision,
        "isolation": "rollout and judging in separate containers; grading material withheld from the rollout",
        "note": "A cost measurement, not an improvement experiment.",
    }
    store = Path(config.RUNS) / "jb" / "dataset"
    started = time.time()
    ok = False
    try:
        refuse_if_exposed(config.jb_repo() / "dataset" / "main", task)
        adapter.preflight()
        run_dir = Path(adapter.execute(task, None, RUN_ID))
        files = sorted(str(p.relative_to(run_dir)) for p in run_dir.rglob("*") if p.is_file() and not p.is_symlink())
        record["rollout"] = {"ok": True, "seconds": round(time.time() - started, 1), "delivered": adapter.delivered(run_dir), "files": files[:100]}
        shutil.copytree(run_dir, OUT / "deliverables", symlinks=True, dirs_exist_ok=True)
        ok = True
    except Exception as exc:
        record["rollout"] = {"ok": False, "seconds": round(time.time() - started, 1), "error": f"{type(exc).__name__}: {exc}"[:4000]}
        traceback.print_exc()
    keep_logs(store, task)
    write(record)
    if ok:
        # What the judging container receives: the rollout's output and trajectory, with
        # any links kept as links (the judging phase removes them).
        for sub in ("model_output", "model_traj"):
            if (store / task / sub).is_dir():
                shutil.copytree(store / task / sub, OUT / "stage" / "runs" / task / sub, symlinks=True, dirs_exist_ok=True)
        (OUT / "stage" / "rollout.json").write_text(json.dumps(record, default=str))
    print("ROLLOUT " + json.dumps({"task": task, "rollout": record["rollout"]}, default=str), flush=True)
    return 0 if ok else 1


def judging() -> int:
    record = json.loads((STAGE / "rollout.json").read_text())
    task = record["task"]

    from harness2 import config
    from harness2.benchmarks import jobbench

    store = Path(config.RUNS) / "jb" / "dataset"
    shutil.copytree(STAGE / "runs" / task, store / task, symlinks=True, dirs_exist_ok=True)
    removed = strip_links(store / task)
    adapter = jobbench.JobBenchAdapter("oc", timeout=record.get("timeoutSeconds") or 1800)
    started = time.time()
    try:
        score = adapter.score(store / task / "model_output" / LABEL, task)
        # None means the judge failed, which Harness² never counts as a zero.
        record["judging"] = {"ok": score is not None, "seconds": round(time.time() - started, 1), "score": score, "linksRemoved": removed}
    except Exception as exc:
        record["judging"] = {"ok": False, "seconds": round(time.time() - started, 1), "error": f"{type(exc).__name__}: {exc}"[:4000], "linksRemoved": removed}
        traceback.print_exc()
    if (store / task / "eval_result").is_dir():
        shutil.copytree(store / task / "eval_result", OUT / "eval_result", symlinks=True, dirs_exist_ok=True)
    write(record)
    print("JUDGING " + json.dumps({"task": task, "judging": record["judging"]}, default=str), flush=True)
    return 0 if record["judging"]["ok"] else 1


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    sys.exit({"rollout": rollout, "judging": judging}[os.environ["MROS_PHASE"]]())
