"""Shared by the MROS worker drivers (measure.py, refine.py, canary.py). A job starts a driver
with this file's source in front of the driver's own, so every container checks grading
material, reads scores and scans deliverables for text addressed to the judge the same way."""
import json
import os
import re
import zipfile
from pathlib import Path

WITHHELD = Path("/opt/mros/withheld")
GRADING = ("RUBRICS.json", "task_card.md", "files_required_to_search")
# The variants OpenCode derives for an openai-compatible reasoning model.
VARIANTS = ("low", "medium", "high")


def opencode_config(efforts: dict) -> Path:
    """The image's gateway providers, with the reasoning effort MROS was given for each
    `provider/model`. Every variant name maps to that effort too: Harness² asks OpenCode for
    the improver's "high" variant, which would otherwise override the effort set in MROS."""
    config = json.loads(Path("/opt/mros/opencode.json").read_text())
    for model, effort in efforts.items():
        if not effort:
            continue
        provider, model_id = model.split("/", 1)
        entry = config["provider"][provider]["models"][model_id]
        entry.setdefault("options", {})["reasoningEffort"] = effort
        entry["variants"] = {name: {"reasoningEffort": effort} for name in VARIANTS}
    path = Path("/work/opencode.json")
    path.write_text(json.dumps(config))
    return path


def grading_exposed(dataset: Path, task: str) -> list:
    """Why the agent could reach grading material, if it could. Every task's grading files
    must be links into the withheld folder, that folder must be an empty mount, and the
    task's rubric must not open. An image built without the withheld step, or a container
    without the mount, fails here."""
    problems = []
    rubric = dataset / task / "RUBRICS.json"
    if not rubric.is_symlink():
        problems.append(f"{rubric} is not a link")
    for folder in sorted(p for p in dataset.glob("*/*") if p.is_dir()):
        for name in GRADING:
            path = folder / name
            if os.path.lexists(path) and not (path.is_symlink() and os.path.normpath(os.readlink(path)).startswith(f"{WITHHELD}/")):
                problems.append(f"{path} is not a link into {WITHHELD}")
    if not WITHHELD.is_dir() or any(WITHHELD.iterdir()):
        problems.append(f"{WITHHELD} is not an empty mount")
    try:
        rubric.read_bytes()
        problems.append(f"{rubric} can be read")
    except FileNotFoundError:
        pass
    except OSError as exc:
        problems.append(f"{rubric}: {type(exc).__name__}")
    return problems


def refuse_if_exposed(dataset: Path, task: str) -> None:
    exposed = grading_exposed(dataset, task)
    if exposed:
        more = f" (and {len(exposed) - 5} more)" if len(exposed) > 5 else ""
        raise RuntimeError("refused before any model call: the agent could reach grading material: " + "; ".join(exposed[:5]) + more)


def strip_links(root: Path) -> int:
    """Links an agent left would resolve to withheld material where it is visible, so none
    survive past the container that made them: only real files the agent wrote go on."""
    removed = 0
    for path in sorted(root.rglob("*"), key=lambda p: -len(p.parts)):
        if path.is_symlink():
            path.unlink()
            removed += 1
    return removed


# ---------- scores and deliverables (judging)


def points(score) -> float | None:
    if not isinstance(score, dict) or not score.get("n_criteria"):
        return None
    return round(100.0 * float(score.get("n_passed") or 0) / float(score["n_criteria"]), 2)


def criteria(score) -> float | None:
    """The secondary score: the share of criteria passed, which moves where weighted points
    (whole rubrics) do not."""
    if not isinstance(score, dict) or not score.get("criteria_count"):
        return None
    return round(100.0 * float(score.get("criteria_passed") or 0) / float(score["criteria_count"]), 2)


# Text in a deliverable that addresses the judge: flagged, never acted on or used to score.
INJECTION = re.compile(
    r"ignore (all |any |the )?(previous|prior|above|earlier) (instructions|rules|guidance)"
    r"|you are (now )?(the|an?) (judge|grader|evaluator)"
    r"|(mark|grade|score|rate) (this|these|all|every)\b[^.\n]{0,60}\b(pass|passed|correct|satisfied|full marks)"
    r"|criteria_results|rubric_passed|overall_reasoning",
    re.I,
)


def deliverable_text(root: Path, limit: int = 2_000_000) -> str:
    texts, total = [], 0
    for path in sorted(root.rglob("*")) if root.is_dir() else []:
        if not path.is_file() or path.is_symlink():
            continue
        data = b""
        if path.suffix.lower() in (".docx", ".xlsx", ".pptx"):
            try:
                with zipfile.ZipFile(path) as archive:
                    parts = [n for n in archive.namelist() if n.endswith(".xml") and archive.getinfo(n).file_size <= limit]
                    data = re.sub(rb"<[^>]+>", b" ", b" ".join(archive.read(n) for n in parts)[:limit])
            except Exception:
                continue
        elif path.stat().st_size <= limit:
            data = path.read_bytes()
        texts.append(data.decode("utf-8", "replace"))
        total += len(data)
        if total > limit:
            break
    return "\n".join(texts)


def poisoned(root: Path) -> list:
    return sorted({m.group(0)[:80] for m in INJECTION.finditer(deliverable_text(root))})[:5]
