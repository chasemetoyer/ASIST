"""MROS TaskBench (R1.4): Harness²'s own sweep over evaluation tasks MROS made from its own
research turns, Harness² unchanged: its schedule is called directly with this adapter.

Each rollout the sweep asks for goes to MROS through a broker (a request folder out, a result
tar back), and MROS runs it from the turn's snapshot in R1.0's evaluation environment: a
production-equivalent OpenCode turn under the candidate harness, which MROS reads as data and
renders itself. MROS decides whether it delivered (its task's criteria passed, whatever it
reported: the R1 revision) and hands back its trajectory, its deliverable and MROS's evaluation of
it. Harness²'s score is never called: MROS scores, apart from this container.

This container holds the improver's gateway token, the base harness, and each development task's
prompt and trusted failure record (`files/failure-record.md`: what MROS measured of its turn);
never a held-out or regression task, or anything of one, or another role's token.

run with worker_common.py's source in front of it (MROS_PHASE):
  taskbench-sweep   The improver's container: Harness²'s sweep on the development tasks, then
                    what it adopted per task and mode, recorded as refine.py's adoption step
                    records it for JobBench (/work/adoption), so MROS's registry reads both
                    the same way. MROS checks each adopted tree again as data. With it, each
                    lesson the sweep's reflection wrote into Harness²'s library (R1.6), which
                    MROS keeps as the profile's improvement memory.
"""
import difflib
import hashlib
import itertools
import json
import os
import re
import shutil
import sys
import tarfile
import threading
import time
from pathlib import Path

TASKS = Path("/work/tasks")
BROKER = Path("/work/broker")
BASE = Path("/work/base-harness")
SAFE = re.compile(r"[^A-Za-z0-9_.-]")
STAGE = re.compile(r"^[a-z]+[0-9]*$")
ADOPTION = Path("/work/adoption")
# R1.6: what MROS seeded the library with (mode/task -> its fingerprint), so a seeded entry
# left as it came isn't handed back as this run's.
MEMORY_SEEDED = Path("/work/memory-seeded.json")
# R1.6b: the profile's improvement memory MROS seeds this run's library with.
MEMORY = Path("/work/memory.tar")

WORK = (
    "Research agents work on an objective in turns, each in a workspace of its own: they read the literature, "
    "write and run code and experiments, and end each turn with a report of what they did, what they found and "
    "what follows. Each task has criteria its work must meet, checked on the workspace a turn leaves, whatever "
    "its report says: a turn is delivered only when they pass, and what it delivers says how each was met, "
    "what it expected against what was found. Each task's source materials hold failure-record.md: what was "
    "found wrong in the real turn it comes from, the failure to address. When they hold a skill-catalog/ "
    "folder, it is the ORX skill catalog the harness pins, read-only: its INDEX.md says what copying a skill "
    "from it does."
)


def listed(name: str) -> list:
    return [t for t in os.environ.get(name, "").split(",") if t]


def _files_only(member, path):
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


def fingerprint(tree: Path) -> str:
    """refine.py's: what MROS's registry computes for the same tree (harness_registry::fingerprint)."""
    digest = hashlib.sha256()
    for path in sorted(p for p in tree.rglob("*") if p.is_file() and not p.is_symlink()):
        digest.update(str(path.relative_to(tree)).encode() + b"\0" + path.read_bytes() + b"\0")
    return digest.hexdigest()


_ids = itertools.count(1)
_ids_lock = threading.Lock()


class TaskBenchAdapter:
    """TaskBench behind Harness²'s BenchmarkAdapter protocol, on the OpenCode substrate."""

    def __init__(self):
        from harness2.core.spec import BenchPrompts, BenchSpec, resolve_channel_model
        from harness2.substrate.opencode import OpencodeSubstrate

        channel = resolve_channel_model(None, None, effort="high")
        self.spec = BenchSpec(
            name="mros-taskbench",
            runs_root=Path(os.environ["HARNESS2_RUNS_DIR"]) / "taskbench",
            install_mode="workspace_agents_md",
            prompts=BenchPrompts(work=WORK, domain_word="profile", deliverable_word="report"),
            channels={"proposer": channel, "selector": channel},
            domain_word="profile",
            leak_globs=(),
            allow_subagents=True,
            proposer_deliverables="contents",
        )
        self.substrate = OpencodeSubstrate()

    def tasks(self, split: str = "all") -> list:
        return sorted(listed("MROS_TASKS"))

    def domain_of(self, task_id: str) -> str:
        return "research"

    def task_prompt(self, task_id: str) -> str:
        if task_id not in self.tasks():
            raise ValueError(f"{task_id!r} is not one of this run's tasks")
        return (TASKS / task_id / "prompt.txt").read_text(encoding="utf-8", errors="replace")

    def task_files(self, task_id: str):
        folder = TASKS / task_id / "files"
        return folder if folder.is_dir() else None

    def execute(self, task_id: str, harness_dir, run_id: str, *, timeout=None) -> Path:
        """Hands the rollout to MROS and returns its run folder, once by run id."""
        if task_id not in self.tasks():
            raise ValueError(f"{task_id!r} is not one of this run's tasks")
        run = SAFE.sub("_", str(run_id))[:120]
        run_dir = self.spec.runs_root / "rollouts" / run
        if (run_dir / "status.json").is_file():
            return run_dir
        with _ids_lock:
            rid = f"r{next(_ids)}"
        staging = BROKER / "staging" / rid
        staging.mkdir(parents=True)
        if harness_dir is not None:
            # Regular files only: MROS refuses a request holding anything else.
            for path in sorted(Path(harness_dir).rglob("*")):
                if path.is_file() and not path.is_symlink():
                    dest = staging / "harness" / path.relative_to(harness_dir)
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(path, dest)
        (staging / "request.json").write_text(json.dumps({"task": task_id, "runId": run, "timeout": int(timeout or 0), "base": harness_dir is None}))
        os.rename(staging, BROKER / "requests" / rid)
        print(f"# rollout {rid} requested: {task_id}, {'base' if harness_dir is None else 'candidate'} ({run})", flush=True)
        done, archive = BROKER / "results" / f"{rid}.done", BROKER / "results" / f"{rid}.tar"
        deadline = time.time() + int(os.environ.get("MROS_ROLLOUT_WAIT", "3600"))
        while not done.exists():
            if time.time() > deadline:
                raise RuntimeError(f"rollout {rid}: MROS handed back nothing in time")
            time.sleep(2)
        if not archive.is_file():
            raise RuntimeError(f"rollout {rid}: MROS handed back no result")
        unpack(archive, BROKER / "results")
        result = BROKER / "results" / rid
        shutil.rmtree(run_dir, ignore_errors=True)
        run_dir.parent.mkdir(parents=True, exist_ok=True)
        shutil.copytree(result, run_dir)
        status = json.loads((run_dir / "status.json").read_text())
        print("TASKBENCH " + json.dumps({"rollout": rid, "run": run, "candidate": harness_dir is not None, "delivered": status.get("delivered"), "ok": status.get("ok")}), flush=True)
        if status.get("error"):
            raise RuntimeError(f"rollout {rid} failed: {status['error'][:500]}")
        return run_dir

    def delivered(self, run_dir: Path) -> bool:
        try:
            return bool(json.loads((run_dir / "status.json").read_text()).get("delivered"))
        except Exception:
            return False

    def trajectory(self, run_dir: Path, *, obs_trunc: int) -> str:
        text = (run_dir / "trajectory.txt").read_text(encoding="utf-8", errors="replace")
        return text if len(text) <= 4 * obs_trunc else text[: 4 * obs_trunc] + "\n... (cut)\n"

    def _evaluation(self, run_dir: Path) -> str:
        path = run_dir / "evaluation.txt"
        return path.read_text(encoding="utf-8", errors="replace") if path.is_file() else ""

    def deliverable_files(self, run_dir: Path) -> dict:
        files = {"report.json": (run_dir / "deliverable.txt").read_text(encoding="utf-8", errors="replace")}
        evaluation = self._evaluation(run_dir)
        if evaluation:
            files["mros-checks.md"] = evaluation
        return files

    def deliverable_text(self, run_dir: Path) -> str:
        report = (run_dir / "deliverable.txt").read_text(encoding="utf-8", errors="replace")
        evaluation = self._evaluation(run_dir)
        return f"{report}\n\n{evaluation}" if evaluation else report

    def base_harness(self) -> Path:
        return BASE

    def validate_tree(self, tree: dict) -> None:
        return None

    def score(self, run_dir: Path, task_id: str):
        raise RuntimeError("MROS scores TaskBench rollouts with its own checks: Harness²'s score is never called")


def tree_files(tree: Path) -> dict:
    if not tree.is_dir():
        return {}
    return {str(p.relative_to(tree)): p.read_bytes() for p in sorted(tree.rglob("*")) if p.is_file() and not p.is_symlink()}


def tree_diff(base: dict, other: dict, name: str, limit: int = 60_000) -> tuple:
    """refine.py's: the files a candidate changed against the base, and a unified diff of them."""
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


def editable_check():
    """refine.py's: what the improvement request lets this run's candidates change (MROS_EDITABLE),
    as a function from changed paths to the roles not allowed."""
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


def namespace(mode: str) -> str:
    """Harness²'s namespace for this run's setting (core.schedule.Namespace)."""
    return f"mros-taskbench-oc-{mode}{int(os.environ['MROS_K'])}-s{int(os.environ['MROS_SEED'])}"


def adopt(runs: Path, tasks: list, modes: list) -> int:
    """What the sweep adopted, per task and mode, read from the improver's store as the sweep
    left it, as refine.py's adoption step records it (its adoption.json, each arm's tree, every
    candidate with its diff against the base). An arm is skipped, and no evaluation spent on it,
    when its selection failed, it kept the base harness, or its harness changes what the
    improvement request doesn't allow. Returns how many arms were adopted."""
    if ADOPTION.exists():
        shutil.rmtree(ADOPTION)
    ADOPTION.mkdir(parents=True)
    outside_of = editable_check()
    arms, records, candidates = [], [], []
    selections = {}
    for task in tasks:
        path = runs / namespace("agg") / task / "summary.json"
        summary = json.loads(path.read_text()) if path.is_file() else {}
        modes_seen = {}
        for mode in modes:
            record = (summary.get("modes") or {}).get(mode) or {}
            sel = (summary.get("selections") or {}).get(mode) or {}
            selections[(task, mode)] = sel
            stage = str(sel.get("chosen_label") or "")
            arm = {"arm": len(arms) + 1, "task": task, "mode": mode, "stage": stage if STAGE.match(stage) else None, "finalLabel": None, "skip": None, "fingerprint": None}
            run_id = str(sel.get("chosen_run_id") or "").replace("/", "__")
            if SAFE.sub("", run_id) == run_id and f"__{task}__" in run_id:
                arm["finalLabel"] = run_id
            harnesses = runs / namespace(mode) / task / "harnesses"
            tree = harnesses / stage
            stages = [st for st in (record.get("stages") or []) if isinstance(st, dict)]
            fell = [st for st in stages if st.get("fell_back")]
            if not summary:
                arm["skip"] = "the sweep ended before it selected a harness"
            elif not sel.get("ok"):
                arm["skip"] = "selection failed: " + str(sel.get("error") or "no detail")[:200]
            elif sel.get("chosen_tree_is_base") and fell:
                first = next((str(st["error"]) for st in fell if st.get("error")), "no detail")
                arm["skip"] = f"nothing adopted: {len(fell)} of {len(stages)} improvement stages fell back; the first: {first[:240]}"
            elif sel.get("chosen_tree_is_base"):
                arm["skip"] = "no change adopted: the improver kept the base harness"
            elif not arm["stage"] or not tree.is_dir():
                arm["skip"] = "the adopted harness is missing from the sweep's store"
            elif outside_of and (bad := outside_of(tree_diff(tree_files(harnesses / "base"), tree_files(tree), stage)[0])):
                arm["skip"] = f"{stage} changes {', '.join(bad)}, which this improvement request does not let its candidates change"
            else:
                dest = ADOPTION / "trees" / str(arm["arm"])
                shutil.copytree(tree, dest, symlinks=True)
                strip_links(dest)
                arm["fingerprint"] = fingerprint(dest)
            arms.append(arm)
            base_files = tree_files(harnesses / "base")
            accepted = {str(st.get("label")): not st.get("fell_back") for st in stages}
            for candidate in sorted(p for p in harnesses.iterdir() if p.is_dir() and STAGE.match(p.name)) if harnesses.is_dir() else []:
                dest = ADOPTION / "candidates" / task / mode / candidate.name
                shutil.copytree(candidate, dest, symlinks=True)
                strip_links(dest)
                if candidate.name == "base":
                    continue
                changed, diff = tree_diff(base_files, tree_files(dest), candidate.name)
                candidates.append({"task": task, "mode": mode, "stage": candidate.name, "accepted": accepted.get(candidate.name),
                                   "adopted": candidate.name == arm["stage"] and not arm["skip"], "changed": changed[:50],
                                   "outside": outside_of(changed) if outside_of else None, "fingerprint": fingerprint(dest), "diff": diff})
            modes_seen[mode] = {"stages": [{"label": str(st.get("label")), "fellBack": bool(st.get("fell_back")), "failed": bool(st.get("execution_failed")), "error": str(st.get("error") or "")[:300]} for st in stages][:20],
                                "selection": {"ok": bool(sel.get("ok")), "trivial": bool(sel.get("trivial")), "fallback": bool(sel.get("fallback")), "error": str(sel.get("error") or "")[:300]}}
        records.append({"task": task, "status": summary.get("status", "no summary"), "errors": [str(e)[:300] for e in (summary.get("errors") or [])][:10], "modes": modes_seen})
    library = export_library(Path(os.environ["HARNESS2_RUNS_DIR"]) / "library", selections)
    (ADOPTION / "adoption.json").write_text(json.dumps({"arms": arms, "tasks": records, "candidates": candidates, "library": library}, indent=2))
    adopted = sum(1 for a in arms if not a["skip"])
    print("TASKBENCH " + json.dumps({"adopted": adopted, "arms": len(arms), "lessons": len(library)}), flush=True)
    return adopted


def export_library(library: Path, selections: dict) -> list:
    """The lessons this run's sweep wrote (R1.6): for each task and mode whose selection
    succeeded with a lesson, the entry Harness²'s reflection stored in its library (its
    EXPERIENCE.md and the harness it was written about), copied as MROS's memory reads it,
    with its fingerprint. An entry the sweep didn't write this run, a seeded one left as it
    came, isn't handed back."""
    from harness2.core.library import has_experience, slug

    seeded = json.loads(MEMORY_SEEDED.read_text()) if MEMORY_SEEDED.is_file() else {}
    out = []
    for (task, mode), sel in sorted(selections.items()):
        if not sel.get("ok") or not has_experience(sel.get("experience")):
            continue
        entry = library / mode / "research" / "harnesses" / slug(task)
        if not (entry / "EXPERIENCE.md").is_file():
            continue
        dest = ADOPTION / "library" / mode / task
        shutil.copytree(entry, dest, symlinks=True)
        strip_links(dest)
        mark = fingerprint(dest)
        if seeded.get(f"{mode}/{task}") == mark:
            shutil.rmtree(dest)
            continue
        out.append({"mode": mode, "task": task, "fingerprint": mark})
    return out


def seed_library(library: Path, surface) -> dict:
    """The profile's improvement memory MROS gave this run (R1.6b), put where Harness²'s
    library holds it: each entry's EXPERIENCE.md and harness, per mode, under the domain the
    sweep reads, its index rebuilt. Returns each seeded entry's fingerprint by mode/task, which
    `export_library` compares with, so an entry left as it came isn't handed back."""
    seeded = {}
    if not MEMORY.is_file():
        return seeded
    staging = Path("/work/memory")
    unpack(MEMORY, staging)
    MEMORY.unlink()
    from harness2.core.library import Library, slug

    root = staging / "library"
    for mode_dir in sorted(p for p in root.iterdir() if p.is_dir()) if root.is_dir() else []:
        if not STAGE.match(mode_dir.name):
            raise RuntimeError(f"the memory names a mode that isn't plain: {mode_dir.name!r}")
        for entry in sorted(p for p in mode_dir.iterdir() if p.is_dir()):
            if SAFE.sub("", entry.name) != entry.name:
                raise RuntimeError(f"the memory names a task that isn't plain: {entry.name!r}")
            dest = library / mode_dir.name / "research" / "harnesses" / slug(entry.name)
            shutil.copytree(entry, dest)
            seeded[f"{mode_dir.name}/{entry.name}"] = fingerprint(dest)
        Library(root=library / mode_dir.name, domain="research", surface=surface).rebuild_index()
    shutil.rmtree(staging)
    MEMORY_SEEDED.write_text(json.dumps(seeded))
    return seeded


def keep_seeded(seeded: dict) -> None:
    """Harness²'s `retain` keeps only the entries of the tasks before the current one in its
    stream, which empties a seeded library at its first task. Harness² stays unchanged: this
    run's libraries keep the seeded entries too, and still drop any other."""
    from harness2.core import library as library_store

    kept = {}
    for key in seeded:
        mode, task = key.split("/", 1)
        kept.setdefault(mode, set()).add(library_store.slug(task))

    def retain(self, task_ids):
        keep = {library_store.slug(t) for t in task_ids} | kept.get(Path(self.root).name, set())
        self.forget([e for e in self.entries() if e not in keep])

    library_store.Library.retain = retain


def taskbench_sweep() -> int:
    improver = os.environ["HARNESS2_IMPROVER_MODEL"]
    os.environ["OPENCODE_CONFIG"] = str(opencode_config({improver: os.environ.get("MROS_IMPROVER_EFFORT", "")}))
    for sub in ("staging", "requests", "results"):
        (BROKER / sub).mkdir(parents=True, exist_ok=True)
    unpack(Path("/work/tasks.tar"), Path("/work"))
    unpack(Path("/work/base-harness.tar"), Path("/work"))
    for name in ("tasks.tar", "base-harness.tar"):
        Path("/work", name).unlink(missing_ok=True)
    expected = os.environ.get("MROS_BASE_FINGERPRINT", "")
    if fingerprint(BASE) != expected:
        raise RuntimeError("the base harness differs from the version MROS gave")
    from harness2.core import schedule
    from harness2.core.proposer import Proposer

    adapter = TaskBenchAdapter()
    runs = Path(os.environ["HARNESS2_RUNS_DIR"])
    prop = Proposer(adapter.spec.channels["proposer"], audit_dir=runs / "_audit")
    modes = [m for m in os.environ.get("MROS_MODES", "agg").split(",") if m]
    seeded = seed_library(runs / "library", adapter.substrate.surface())
    keep_seeded(seeded)
    print("TASKBENCH " + json.dumps({"tasks": adapter.tasks(), "k": int(os.environ["MROS_K"]), "modes": modes, "base": expected, "seeded": sorted(seeded)}), flush=True)
    report = schedule.run_sweep(int(os.environ["MROS_K"]), adapter=adapter, prop=prop, runs_root=adapter.spec.runs_root, library_root=runs / "library", split="all", modes=modes, seed=int(os.environ["MROS_SEED"]))
    print("TASKBENCH " + json.dumps({"done": True, "report": json.loads(json.dumps(report, default=str))}, default=str)[:20000], flush=True)
    if os.environ.get("MROS_ADOPT") == "1":
        adopt(adapter.spec.runs_root, adapter.tasks(), modes)
    return 0


if __name__ == "__main__":
    phase = os.environ["MROS_PHASE"]
    try:
        sys.exit({"taskbench-sweep": taskbench_sweep}[phase]())
    except RuntimeError as exc:
        print(f"# {phase}: {exc}", flush=True)
        sys.exit(1)
