"""MROS refinement run: Harness² adapts its harness on the improvement tasks; then MROS runs
the base harness and each adopted harness on held-out tasks the improver never saw, and
judges every rollout apart from every agent. run-refine.sh starts one container per step,
and each runs this driver with worker_common.py's source in front of it (MROS_PHASE):

  mask-check     With the masks every sweep container gets: grading material out of reach,
                 the improvement tasks present, every held-out task's folder empty.
  sweep          The improver's container: Harness²'s own sweep (run_sweep) on the
                 improvement tasks, with each rollout handed to MROS to run in a container
                 of its own. It holds only the improver's token.
  sweep-rollout  One of the sweep's rollouts, with only the executor's token.
  adopt          No model and no network: reads what the sweep adopted for each
                 improvement task and mode, and packs those harnesses.
  held-out       One held-out rollout through Harness²'s own execute(): the base harness
                 (arm 0) or an adopted one, with only the held-out executor's token.
  judge          The JobBench judge on MROS's own copies of the rollouts, under neutral
                 labels in a shuffled order, with the grading material and only the
                 judge's token. No agent code runs here.

Harness² scores a task with the harness its improver tuned on that same task (without
ground truth). That comparison, base against final on the improvement tasks, is kept only
as a diagnostic. The comparison that counts is the held-out one, and even it is reported
as a difference with its sample size, never as an improvement on its own.

Anything the sweep's containers hand back is the improver's or executor's output, so it
arrives as a tar that this driver unpacks itself (regular files and folders only, inside
the destination), and only values it checks against what MROS passed in are used.
"""
import difflib
import hashlib
import itertools
import json
import os
import random
import re
import shutil
import sys
import tarfile
import tempfile
import threading
import time
import traceback
from pathlib import Path

OUT = Path("/work/out")
BROKER = Path("/work/broker")
# `<namespace>__<profession>__<taskN>__<stage>`, as Harness² names a rollout.
LABEL = re.compile(r"^jb-oc-(agg|seq)[0-9]+-s[0-9]+__[a-z_]+__task[0-9]+__[a-z]+[0-9]*$")
STAGE = re.compile(r"^[a-z]+[0-9]*$")
MAX_TIMEOUT = 2400


def listed(name: str) -> list:
    return [t for t in os.environ.get(name, "").split(",") if t]


def _files_only(member, path):
    """Regular files and folders that stay inside the destination; anything else is
    skipped, so one odd entry cannot stop a step."""
    if not (member.isfile() or member.isdir()):
        return None
    try:
        return tarfile.data_filter(member, path)
    except tarfile.FilterError:
        return None


def unpack(archive: Path, dest: Path) -> None:
    dest.mkdir(parents=True, exist_ok=True)
    with tarfile.open(archive) as tar:
        tar.extractall(dest, filter=_files_only)


def tree_files(tree: Path) -> dict:
    if not tree.is_dir():
        return {}
    return {str(p.relative_to(tree)): p.read_bytes() for p in sorted(tree.rglob("*")) if p.is_file() and not p.is_symlink()}


def tree_diff(base: dict, other: dict, name: str, limit: int = 60_000) -> tuple:
    """The files a candidate changed against the base, and a unified diff of them."""
    changed, chunks = [], []
    for rel in sorted(set(base) | set(other)):
        before, after = base.get(rel), other.get(rel)
        if before == after:
            continue
        changed.append(rel)
        try:
            a = before.decode().splitlines(keepends=True) if before is not None else []
            b = after.decode().splitlines(keepends=True) if after is not None else []
            chunks.extend(line if line.endswith("\n") else line + "\n" for line in difflib.unified_diff(a, b, f"base/{rel}", f"{name}/{rel}"))
        except UnicodeDecodeError:
            chunks.append(f"Binary file {rel} differs\n")
    text = "".join(chunks)
    return changed, text if len(text) <= limit else text[:limit] + f"\n... cut at {limit} characters\n"


def fingerprint(tree: Path) -> str:
    digest = hashlib.sha256()
    for path in sorted(p for p in tree.rglob("*") if p.is_file() and not p.is_symlink()):
        digest.update(str(path.relative_to(tree)).encode() + b"\0" + path.read_bytes() + b"\0")
    return digest.hexdigest()


def use_base_harness():
    """When MROS gave the run a registered base harness (H4's option), Harness² uses it instead
    of its stock harness: every candidate is built on it, and the sweep's base rollouts and
    held-out arm 0 run it. MROS wrote it from the registry; it is checked against MROS's
    fingerprint before Harness² sees it. Returns that fingerprint, or None for the stock harness."""
    expected = os.environ.get("MROS_BASE_FINGERPRINT", "")
    if not expected:
        return None
    tree = Path("/work/base-harness")
    unpack(Path("/work/base-harness.tar"), tree)
    Path("/work/base-harness.tar").unlink(missing_ok=True)
    if fingerprint(tree) != expected:
        raise RuntimeError("the base harness differs from the registered version MROS gave")
    from harness2.benchmarks import jobbench

    jobbench.JobBenchAdapter.base_harness = lambda self: tree
    return expected


def editable_check():
    """What the improvement request lets this run's candidates change (MROS_EDITABLE, from
    MROS): the roles allowed, and the role of each path in Harness²'s OpenCode layout as
    MROS's registry maps it. Returns a function from changed paths to the roles not allowed,
    or None when the run has no request behind it."""
    raw = os.environ.get("MROS_EDITABLE", "")
    if not raw:
        return None
    spec = json.loads(raw)
    files = {path: role for path, role in spec["files"]}
    folders = [(prefix, role) for prefix, role in spec["folders"]]
    allowed = set(spec["roles"])

    def role(path: str) -> str:
        if path in files:
            return files[path]
        return next((r for prefix, r in folders if path.startswith(prefix)), spec.get("other", "other"))

    return lambda changed: sorted({role(p) for p in changed} - allowed)


def task_dir(task: str) -> str:
    return task.replace("/", "__")


def namespace(mode: str) -> str:
    return f"jb-oc-{mode}{int(os.environ['MROS_K'])}-s{int(os.environ['MROS_SEED'])}"


def dataset():
    from harness2 import config

    return config.jb_repo() / "dataset" / "main"


def executor_config() -> None:
    os.environ["OPENCODE_CONFIG"] = str(opencode_config({os.environ["HARNESS2_SOLVER_MODEL"]: os.environ.get("MROS_EXECUTOR_EFFORT", "")}))


# ---------- mask-check


def revisions() -> dict:
    """What a run's results must name to be reproducible once the image is gone: the
    benchmark's and OpenCode's checkouts, the dataset revision, and Harness²'s version."""
    import subprocess
    from importlib.metadata import version

    deps = dataset().parents[2]
    out = {}
    for name in ("job-bench-eval", "opencode"):
        p = subprocess.run(["git", "-C", str(deps / name), "rev-parse", "HEAD"], capture_output=True, text=True)
        out[name] = p.stdout.strip() if p.returncode == 0 else None
    try:
        out["dataset"] = json.loads((dataset() / ".harness2-download.json").read_text()).get("revision")
    except Exception:
        out["dataset"] = None
    try:
        out["harness2Package"] = version("harness2")
    except Exception:
        out["harness2Package"] = None
    return out


def mask_check() -> int:
    # No agent runs here, so what this prints is the run's record of the image.
    print("REPRO " + json.dumps(revisions()), flush=True)
    problems = []
    for task in listed("MROS_TRAIN_TASKS"):
        problems += grading_exposed(dataset(), task)
        if not (dataset() / task / "task_folder" / "TASK_INSTRUCTIONS.txt").is_file():
            problems.append(f"the improvement task {task} is missing")
    for task in listed("MROS_HELD_OUT_TASKS"):
        folder = dataset() / task
        if not folder.is_dir() or any(folder.iterdir()):
            problems.append(f"the held-out task {task} is not masked")
    print("MASKS " + json.dumps({"ok": not problems, "problems": sorted(set(problems))[:10]}), flush=True)
    return 0 if not problems else 1


# ---------- sweep (the improver's container)

REQUEST_KEYS = ("TASK_IDS", "LABEL", "TIMEOUT_PER_TASK", "MAX_RETRIES")
_ids = itertools.count(1)
_ids_lock = threading.Lock()


def delegated_runner(self, runner, env, *, wall, label):
    """In place of JobBenchAdapter._run_runner: MROS runs the rollout in a container of its
    own and hands back its output, which goes where Harness² expects it. Raises as the
    original does when the runner fails or times out."""
    with _ids_lock:
        rid = f"r{next(_ids)}"
    staging = BROKER / "staging" / rid
    staging.mkdir(parents=True)
    shutil.copytree(env["HARNESS_RENDER_DIR"], staging / "harness", symlinks=True)
    (staging / "request.json").write_text(json.dumps({**{k: env.get(k, "") for k in REQUEST_KEYS}, "wall": wall}))
    os.rename(staging, BROKER / "requests" / rid)
    print(f"# rollout {rid} requested: {label}", flush=True)
    done, archive = BROKER / "results" / f"{rid}.done", BROKER / "results" / f"{rid}.tar"
    deadline = time.time() + 3 * wall + 600
    while not done.exists():
        if time.time() > deadline:
            raise RuntimeError(f"rollout {label}: MROS did not hand back its output within {3 * wall + 600}s")
        time.sleep(2)
    result = BROKER / "results" / rid
    status = {"ok": False, "error": "MROS handed back no output"}
    if archive.is_file():
        unpack(archive, BROKER / "results")
        status = json.loads((result / "status.json").read_text())
    task, store = env["TASK_IDS"], Path(env["TASKS_BASE_DIR"])
    for sub in ("model_output", "model_traj"):
        src, dest = result / sub / label, store / task / sub / label
        if src.is_dir():
            shutil.rmtree(dest, ignore_errors=True)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copytree(src, dest, symlinks=True)
    if (result / "logs").is_dir():
        shutil.copytree(result / "logs", store / ".harness2-logs", dirs_exist_ok=True)
    if not status.get("ok"):
        raise RuntimeError(f"rollout {label} failed in its container: {status.get('error', 'no detail')}")


def sweep() -> int:
    train = listed("MROS_TRAIN_TASKS")
    improver = os.environ["HARNESS2_IMPROVER_MODEL"]
    os.environ["OPENCODE_CONFIG"] = str(opencode_config({improver: os.environ.get("MROS_IMPROVER_EFFORT", "")}))
    for sub in ("staging", "requests", "results"):
        (BROKER / sub).mkdir(parents=True, exist_ok=True)
    from harness2.benchmarks import jobbench
    from harness2.cli import run_sweep

    for task in train:
        refuse_if_exposed(dataset(), task)
    if use_base_harness():
        print("# base harness: the registered version MROS gave (fingerprint checked)", flush=True)
    # Only the improvement tasks: select() rejects ids absent from the dataset, and the
    # held-out ones are masked here.
    split = Path("/work/split.json")
    split.write_text(json.dumps({"benchmark": "jb", "train": train, "test": []}))
    jobbench.JobBenchAdapter._run_runner = delegated_runner
    argv = ["--bench", "jb", "--substrate", "oc", "--k", os.environ["MROS_K"], "--modes", os.environ["MROS_MODES"],
            "--seed", os.environ["MROS_SEED"], "--split", "train", "--split-file", str(split), "--workers", "1"]
    print("# harness2 run_sweep " + " ".join(argv), flush=True)
    return run_sweep.main(argv)


# ---------- sweep-rollout


def sweep_rollout() -> int:
    rid = os.environ["MROS_REQUEST"]
    out = OUT / rid
    out.mkdir(parents=True)
    status = {"ok": False, "request": rid}
    started = time.time()
    try:
        unpack(Path("/work/request.tar"), Path("/work/request"))
        request = json.loads((Path("/work/request") / rid / "request.json").read_text())
        task, label = request.get("TASK_IDS"), request.get("LABEL")
        if task not in listed("MROS_TRAIN_TASKS"):
            raise RuntimeError("the request names a task that is not an improvement task")
        if not isinstance(label, str) or not LABEL.match(label) or f"__{task_dir(task)}__" not in label:
            raise RuntimeError("the request's label is not one Harness² makes for this task")
        timeout, retries, wall = int(request["TIMEOUT_PER_TASK"]), int(request["MAX_RETRIES"]), int(request["wall"])
        if not (60 <= timeout <= MAX_TIMEOUT and 1 <= retries <= 2 and 0 < wall <= 2 * timeout + 600):
            raise RuntimeError("the request's limits are outside Harness²'s own")
        status.update(task=task, label=label, attempts=retries)
        executor_config()
        from harness2 import config
        from harness2.benchmarks import jobbench

        refuse_if_exposed(dataset(), task)
        adapter = jobbench.JobBenchAdapter("oc")
        adapter._ensure_store_task(task)
        render = Path(tempfile.mkdtemp(prefix=f"hrender_{label}_"))
        shutil.copytree(Path("/work/request") / rid / "harness", render, symlinks=True, dirs_exist_ok=True)
        strip_links(render)
        shutil.rmtree(Path("/work/request"))
        env = {
            **config.scrub_env(keep=config.provider_keys(config.SOLVER_MODEL_OC)),
            "TASK_IDS": task, "LABEL": label, "HARNESS_RENDER_DIR": str(render), "AGENT_NAME": "",
            "TASKS_BASE_DIR": str(adapter.store), "OPENCODE_DIR": str(config.OPENCODE_DIR),
            "MODEL_ID": config.SOLVER_MODEL_OC, "TIMEOUT_PER_TASK": str(timeout), "MAX_RETRIES": str(retries),
            "MAX_CONCURRENT": "1", "OPENCODE_EXPERIMENTAL_OUTPUT_TOKEN_MAX": str(jobbench.OUTPUT_TOKEN_MAX),
        }
        try:
            jobbench.JobBenchAdapter._run_runner(adapter, jobbench.OC_RUNNER, env, wall=wall, label=label)
            status["ok"] = True
        except Exception as exc:
            status["error"] = f"{type(exc).__name__}: {exc}"[:2000]
        for sub in ("model_output", "model_traj"):
            src = adapter.store / task / sub / label
            if src.is_dir():
                shutil.copytree(src, out / sub / label, symlinks=True)
        status["linksRemoved"] = strip_links(out) if out.is_dir() else 0
        status["delivered"] = adapter.delivered(out / "model_output" / label)
        if (adapter.store / ".harness2-logs").is_dir():
            shutil.copytree(adapter.store / ".harness2-logs", out / "logs", symlinks=False, dirs_exist_ok=True)
    except Exception as exc:
        status["error"] = f"{type(exc).__name__}: {exc}"[:2000]
        traceback.print_exc()
    status["seconds"] = round(time.time() - started, 1)
    (out / "status.json").write_text(json.dumps(status))
    print("ROLLOUT " + json.dumps(status), flush=True)
    return 0


# ---------- adopt


def adopt() -> int:
    """What the sweep adopted, read from the improver's store as it was when the sweep
    ended. An arm is skipped, and no money spent on it, when its selection failed, it
    adopted the base harness unchanged, or its harness changes what the improvement request
    does not allow."""
    unpack(Path("/work/store.tar"), Path("/work/sweep"))
    runs = Path("/work/sweep/runs/jb/adapt")
    out = Path("/work/adoption")
    out.mkdir(parents=True)
    outside_of = editable_check()
    arms, tasks, candidates = [], [], []
    for task in listed("MROS_TRAIN_TASKS"):
        path = runs / namespace("agg") / task_dir(task) / "summary.json"
        summary = json.loads(path.read_text()) if path.is_file() else {}
        modes = {}
        for mode in listed("MROS_MODES"):
            record = (summary.get("modes") or {}).get(mode) or {}
            sel = (summary.get("selections") or {}).get(mode) or {}
            stage, run_id = str(sel.get("chosen_label") or ""), str(sel.get("chosen_run_id") or "")
            arm = {"arm": len(arms) + 1, "task": task, "mode": mode, "stage": stage if STAGE.match(stage) else None,
                   "finalLabel": None, "skip": None, "fingerprint": None}
            label = run_id.replace("/", "__")
            if LABEL.match(label) and f"__{task_dir(task)}__" in label:
                arm["finalLabel"] = label
            tree = runs / namespace(mode) / task_dir(task) / "harnesses" / stage
            stages = [st for st in (record.get("stages") or []) if isinstance(st, dict)]
            fell = [st for st in stages if st.get("fell_back")]
            if not summary:
                arm["skip"] = "the sweep ended before it selected a harness"
            elif not sel.get("ok"):
                arm["skip"] = "selection failed: " + str(sel.get("error") or "no detail")[:200]
            elif sel.get("chosen_tree_is_base") and fell:
                # Not the improver choosing to change nothing: its proposals never came
                # through (a failed session, a rejected edit, or its share of the limit spent).
                first = next((str(st["error"]) for st in fell if st.get("error")), "no detail")
                arm["skip"] = f"nothing adopted: {len(fell)} of {len(stages)} improvement stages fell back; the first: {first[:240]}"
            elif sel.get("chosen_tree_is_base"):
                arm["skip"] = "no change adopted: the improver kept the base harness"
            elif not arm["stage"] or not tree.is_dir():
                arm["skip"] = "the adopted harness is missing from the sweep's store"
            elif outside_of and (bad := outside_of(tree_diff(tree_files(tree.parent / "base"), tree_files(tree), stage)[0])):
                arm["skip"] = f"{stage} changes {', '.join(bad)}, which this improvement request does not let its candidates change"
            else:
                dest = out / "trees" / str(arm["arm"])
                shutil.copytree(tree, dest, symlinks=True)
                strip_links(dest)
                arm["fingerprint"] = fingerprint(dest)
            arms.append(arm)
            # Every candidate the improver made in this mode, kept with its diff against the base.
            harnesses = runs / namespace(mode) / task_dir(task) / "harnesses"
            base_files = tree_files(harnesses / "base")
            accepted = {str(st.get("label")): not st.get("fell_back") for st in stages}
            for candidate in sorted(p for p in harnesses.iterdir() if p.is_dir() and STAGE.match(p.name)) if harnesses.is_dir() else []:
                dest = out / "candidates" / task_dir(task) / mode / candidate.name
                shutil.copytree(candidate, dest, symlinks=True)
                strip_links(dest)
                if candidate.name == "base":
                    continue
                changed, diff = tree_diff(base_files, tree_files(dest), candidate.name)
                candidates.append({"task": task, "mode": mode, "stage": candidate.name, "accepted": accepted.get(candidate.name),
                                   "adopted": candidate.name == arm["stage"] and not arm["skip"], "changed": changed[:50],
                                   "outside": outside_of(changed) if outside_of else None,
                                   "fingerprint": fingerprint(dest), "diff": diff})
            modes[mode] = {"fellBack": list(record.get("fell_back") or [])[:20], "errors": [str(e)[:300] for e in (record.get("errors") or [])][:10],
                           "stages": [{"label": str(st.get("label")), "fellBack": bool(st.get("fell_back")), "failed": bool(st.get("execution_failed")), "error": str(st.get("error") or "")[:300]} for st in stages][:20],
                           "selection": {"ok": bool(sel.get("ok")), "trivial": bool(sel.get("trivial")), "fallback": bool(sel.get("fallback")), "error": str(sel.get("error") or "")[:300]}}
        bases = [str(b.get("run_id", "")).replace("/", "__") for b in (summary.get("base") or []) if isinstance(b, dict)]
        tasks.append({"task": task, "status": summary.get("status", "no summary"), "errors": [str(e)[:300] for e in (summary.get("errors") or [])][:10],
                      "baseLabels": [b for b in bases if LABEL.match(b)], "modes": modes})
    (out / "adoption.json").write_text(json.dumps({"arms": arms, "tasks": tasks, "candidates": candidates}, indent=2))
    adopted = sum(1 for a in arms if not a["skip"])
    print("ADOPTED " + json.dumps({"arms": len(arms), "adopted": adopted}), flush=True)
    return 0 if adopted else 3


# ---------- held-out


def held_out() -> int:
    task, arm, label = os.environ["MROS_TASK"], int(os.environ["MROS_ARM"]), os.environ["MROS_LABEL"]
    out = OUT / label
    out.mkdir(parents=True)
    record = {"task": task, "arm": arm, "label": label, "ok": False}
    started = time.time()
    try:
        executor_config()
        from harness2.benchmarks import jobbench

        refuse_if_exposed(dataset(), task)
        tree = None
        if arm == 0:
            # Harness²'s stock harness, or the registered version MROS gave, checked.
            record["fingerprint"] = use_base_harness()
        if arm > 0:
            unpack(Path("/work/adoption.tar"), Path("/work/in"))
            arms = json.loads(Path("/work/in/adoption/adoption.json").read_text())["arms"]
            entry = next((a for a in arms if a["arm"] == arm), None)
            if entry is None:
                raise RuntimeError(f"the sweep adopted no harness numbered {arm}")
            if entry["skip"]:
                record.update(skipped=entry["skip"], ok=True)
            else:
                tree = Path(tempfile.mkdtemp(prefix="adopted-"))
                shutil.copytree(Path("/work/in/adoption/trees") / str(arm), tree, dirs_exist_ok=True)
                record["fingerprint"] = fingerprint(tree)
                if record["fingerprint"] != entry["fingerprint"]:
                    raise RuntimeError("the adopted harness changed after the sweep")
        # Nothing of the sweep stays where this rollout's agent could read it.
        shutil.rmtree(Path("/work/in"), ignore_errors=True)
        Path("/work/adoption.tar").unlink(missing_ok=True)
        if not record.get("skipped"):
            adapter = jobbench.JobBenchAdapter("oc")
            run_dir = Path(adapter.execute(task, tree, f"mros-heldout/{label}"))
            record.update(ok=True, delivered=adapter.delivered(run_dir))
    except Exception as exc:
        record["error"] = f"{type(exc).__name__}: {exc}"[:2000]
        traceback.print_exc()
    if not record.get("skipped"):
        from harness2 import config

        store = Path(config.RUNS) / "jb" / "dataset" / task
        for sub in ("model_output", "model_traj"):
            src = store / sub / f"mros-heldout__{label}"
            if src.is_dir():
                shutil.copytree(src, out / sub, symlinks=True)
        record["linksRemoved"] = strip_links(out)
    record["seconds"] = round(time.time() - started, 1)
    (out / "status.json").write_text(json.dumps(record))
    print("HELD-OUT " + json.dumps(record), flush=True)
    return 0


# ---------- judge


def mean(values: list) -> float | None:
    values = [v for v in values if v is not None]
    return round(sum(values) / len(values), 2) if values else None


def judge() -> int:
    from harness2.benchmarks import jobbench

    adapter = jobbench.JobBenchAdapter("oc")
    # MROS's copies arrive in /work/in, owned by the Mac's user; they are unpacked here.
    inputs, work = Path("/work/in"), Path("/work/judging")
    if (inputs / "adoption.tar").is_file():
        unpack(inputs / "adoption.tar", work)
    adoption = json.loads((work / "adoption" / "adoption.json").read_text()) if (work / "adoption" / "adoption.json").is_file() else {"arms": [], "tasks": []}
    train, held = listed("MROS_TRAIN_TASKS"), listed("MROS_HELD_OUT_TASKS")
    finals = {a["finalLabel"]: a for a in adoption["arms"] if a.get("finalLabel")}
    bases = {b for t in adoption["tasks"] for b in t.get("baseLabels", [])}
    items = []
    # The improvement tasks' rollouts, from MROS's copies: their bases and adopted finals.
    for archive in sorted((inputs / "sweep").glob("r*.tar")):
        unpack(archive, work / "sweep-out")
    sweep_rollouts = []
    for status_file in sorted((work / "sweep-out").glob("r*/status.json")):
        status = json.loads(status_file.read_text())
        label, task = status.get("label"), status.get("task")
        sweep_rollouts.append({k: (str(status.get(k))[:200] if k == "error" and status.get(k) else status.get(k))
                               for k in ("request", "task", "label", "ok", "delivered", "seconds", "linksRemoved", "error")})
        if task not in train or not isinstance(label, str) or not LABEL.match(label):
            continue
        # A sweep stopped early leaves no summary, so a base is also known by Harness²'s own label.
        role = "base" if label in bases or re.search(r"__base[0-9]+$", label) else "final" if label in finals else None
        if role:
            items.append({"set": "improvement", "task": task, "role": role, "mode": finals[label]["mode"] if role == "final" else None,
                          "label": label, "source": str(status_file.parent / "model_output" / label), "failed": not status.get("ok"), "error": status.get("error")})
    # The held-out rollouts, by the plan MROS wrote.
    for line in (inputs / "plan.tsv").read_text().splitlines() if (inputs / "plan.tsv").is_file() else []:
        label, task, arm, repeat = line.split("\t")
        if task not in held:
            continue
        status_path = work / "heldout-out" / label / "status.json"
        archive = inputs / "heldout" / f"{label}.tar"
        if archive.is_file():
            unpack(archive, work / "heldout-out")
        status = json.loads(status_path.read_text()) if status_path.is_file() else {"error": "the rollout left no output"}
        items.append({"set": "held-out", "task": task, "arm": int(arm), "repeat": int(repeat), "label": label, "skipped": status.get("skipped"),
                      "source": str(status_path.parent / "model_output") if status_path.is_file() else None,
                      "failed": not status.get("ok"), "error": status.get("error"), "missing": not status_path.is_file()})
    # Neutral labels, in a shuffled order: the judge cannot tell an arm from its label.
    order = [i for i in items if not i.get("skipped")]
    random.Random(f"{os.environ['MROS_SEED']}:judge").shuffle(order)
    for n, item in enumerate(order, 1):
        if item.get("missing"):
            item["score"], item["ungraded"] = None, "the rollout's output is missing, so it is ungraded (never a zero)"
            continue
        # A rollout that delivered nothing still goes to score(), which counts it as a real zero.
        source = Path(item["source"]) if item.get("source") else None
        neutral = f"mros-judge__x{n:03d}"
        dest = adapter.store / item["task"] / "model_output" / neutral
        if source is not None and source.is_dir():
            shutil.copytree(source, dest, symlinks=True)
        dest.mkdir(parents=True, exist_ok=True)
        item["linksRemoved"] = strip_links(dest)
        item["possiblyPoisoned"] = poisoned(dest)
        started = time.time()
        try:
            item["score"] = adapter.score(dest, item["task"])
        except Exception as exc:
            item["score"], item["error"] = None, f"{type(exc).__name__}: {exc}"[:500]
        if item["score"] is None and "ungraded" not in item:
            item["ungraded"] = "the judge failed (Harness² never counts that as a zero)"
        item["points"] = points(item["score"])
        item["criteria"] = criteria(item["score"])
        item["judgeSeconds"] = round(time.time() - started, 1)
        item["judgedAs"] = neutral
        print("JUDGED " + json.dumps({k: item.get(k) for k in ("set", "task", "label", "points", "ungraded")}), flush=True)
    for item in items:
        item.pop("source", None)
    checked = (inputs / "mask-check.txt").read_text().splitlines() if (inputs / "mask-check.txt").is_file() else []
    mask = next((json.loads(line[6:]) for line in checked if line.startswith("MASKS ")), None)
    reproducibility = next((json.loads(line[6:]) for line in checked if line.startswith("REPRO ")), None)
    held_statuses = [json.loads(p.read_text()) for p in sorted((work / "heldout-out").glob("*/status.json"))]
    statuses = [s for s in sweep_rollouts] + held_statuses
    integrity = {
        "maskCheck": mask,
        "heldOutMaskedInSweep": held if mask and mask.get("ok") else [],
        "guardRefusals": [s.get("label") or s.get("request") for s in statuses if "refused before any model call" in str(s.get("error") or "")],
        "linksRemoved": sum(int(s.get("linksRemoved") or 0) for s in statuses) + sum(int(i.get("linksRemoved") or 0) for i in items),
        "judgeBlinded": "neutral labels (mros-judge__xNNN) in a shuffled order",
        "fingerprintsVerified": [s["label"] for s in held_statuses if s.get("fingerprint") and not s.get("error")],
        "fingerprintMismatches": [s["label"] for s in held_statuses if "changed after the sweep" in str(s.get("error") or "")],
        "possiblyPoisoned": [i["label"] for i in items if i.get("possiblyPoisoned")],
    }
    # What arm 0 ran: the fingerprint each of its rollouts checked (none for the stock harness).
    base_prints = {s.get("fingerprint") for s in held_statuses if s.get("arm") == 0 and not s.get("skipped")}
    base_print = base_prints.pop() if len(base_prints) == 1 else None
    write_results(items, adoption, held, integrity, sweep_rollouts, reproducibility, base_print)
    return 0


def write_results(items: list, adoption: dict, held: list, integrity: dict, sweep_rollouts: list, reproducibility: dict | None = None, base_print: str | None = None) -> None:
    arms = [{"arm": 0, "name": "base harness", "fingerprint": base_print}] + [
        {"arm": a["arm"], "name": f"adopted on {a['task']} ({'parallel' if a['mode'] == 'agg' else 'sequential'})", "skip": a["skip"], "fingerprint": a["fingerprint"]}
        for a in adoption["arms"]
    ]
    held_items = [i for i in items if i["set"] == "held-out" and not i.get("skipped")]
    by_arm = {}
    for arm in arms:
        mine = [i for i in held_items if i["arm"] == arm["arm"]]
        by_arm[str(arm["arm"])] = {"n": len(mine), "graded": sum(1 for i in mine if i.get("points") is not None), "failed": sum(1 for i in mine if i["failed"]),
                                   "meanPoints": mean([i.get("points") for i in mine]), "points": [i.get("points") for i in mine],
                                   "meanCriteria": mean([i.get("criteria") for i in mine]), "criteria": [i.get("criteria") for i in mine]}
    comparisons = []
    for arm in arms[1:]:
        if arm.get("skip"):
            continue
        per_task = []
        for task in held:
            pick = lambda arm_id, key: mean([i.get(key) for i in held_items if i["arm"] == arm_id and i["task"] == task])
            base, mine = pick(0, "points"), pick(arm["arm"], "points")
            if base is not None and mine is not None:
                base_c, mine_c = pick(0, "criteria"), pick(arm["arm"], "criteria")
                per_task.append({"task": task, "base": base, "adopted": mine, "difference": round(mine - base, 2),
                                 "baseCriteria": base_c, "adoptedCriteria": mine_c,
                                 "criteriaDifference": round(mine_c - base_c, 2) if base_c is not None and mine_c is not None else None})
        comparisons.append({"arm": arm["arm"], "name": arm["name"], "tasks": per_task,
                            "difference": mean([t["difference"] for t in per_task]),
                            "criteriaDifference": mean([t["criteriaDifference"] for t in per_task]),
                            "rolloutsPerArm": by_arm[str(arm["arm"])]["graded"], "baseRollouts": by_arm["0"]["graded"]})
    improvement = []
    for t in adoption["tasks"]:
        mine = [i for i in items if i["set"] == "improvement" and i["task"] == t["task"]]
        improvement.append({"task": t["task"], "status": t["status"], "basePoints": [i.get("points") for i in mine if i["role"] == "base"],
                            "baseCriteria": [i.get("criteria") for i in mine if i["role"] == "base"],
                            "finals": {i["mode"]: i.get("points") for i in mine if i["role"] == "final"},
                            "finalsCriteria": {i["mode"]: i.get("criteria") for i in mine if i["role"] == "final"}, "modes": t["modes"], "errors": t["errors"]})
    results = {
        "schema": 1, "kind": "harness2-refinement",
        "heldOut": {"tasks": held, "arms": arms, "byArm": by_arm, "comparisons": comparisons},
        "improvement": {"note": "Harness² adapts on these tasks and scores the harness it tuned on them, without ground truth. A diagnostic, not a held-out result.", "tasks": improvement},
        "rollouts": items,
        "sweepRollouts": sweep_rollouts,
        "candidates": adoption.get("candidates", []),
        "integrity": integrity,
        "reproducibility": reproducibility,
        "metric": {"primary": "points: weighted rubric points (Harness²'s own score)", "secondary": "criteria: share of criteria passed"},
        "sweepStatus": os.environ.get("MROS_SWEEP_STATUS"),
        "note": "A difference on the held-out tasks is not an improvement on its own: weigh it against rollout-to-rollout variation, which more held-out repeats measure.",
    }
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "results.json").write_text(json.dumps(results, indent=2, default=str))
    print("RESULTS " + json.dumps({"comparisons": comparisons}, default=str), flush=True)


if __name__ == "__main__":
    phase = os.environ["MROS_PHASE"]
    try:
        sys.exit({"mask-check": mask_check, "sweep": sweep, "sweep-rollout": sweep_rollout, "adopt": adopt, "held-out": held_out, "judge": judge}[phase]())
    except RuntimeError as exc:
        print(f"# {phase}: {exc}", flush=True)
        sys.exit(1)
