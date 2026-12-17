"""MROS's Modal launcher: runs one experiment command in a Modal Sandbox, or (R3.4) a sweep of
an agent's experiment: its shards, each in a Sandbox of its own, in parallel.

MROS owns this file. The experiment's own code is uploaded into the Sandbox and is
never imported on the Mac. Resources, the timeout and the network policy come from
the spec MROS wrote for the run, and the experiment's declared variables travel as
a Modal Secret built from this process's environment. The Sandbox's output streams
into the MROS run log, and this process exits with the command's exit code.

A sweep's Sandboxes get no secret and no network: each gets only its arm and seeds, as
MROS_SWEEP_ARM and MROS_SWEEP_SEEDS. Each shard's output goes to a log of its own, kept up to
its limit, and its end (its exit status, or that the sweep's wall clock cut it or came before it
started) to a record of its own, written here: never by the code, which runs remotely. No shard
is ever started twice. At the wall clock, every Sandbox still running is stopped.

    modal run launcher.py --spec spec.json        # what MROS runs (approved runs only)
    modal run launcher.py --sweep sweep.json      # a sweep (R3.4; its card approved)
    python launcher.py --dry-run spec.json        # prints the plan; contacts nobody
    python launcher.py --dry-run-sweep sweep.json # prints a sweep's plan; contacts nobody
"""
import json
import os
import sys


def plan(spec_path):
    with open(spec_path) as f:
        s = json.load(f)
    kwargs = {
        "cpu": float(s["cpu"]),
        "memory": int(s["memoryMiB"]),
        "timeout": int(s["timeoutSeconds"]),
        "workdir": "/work",
    }
    if s.get("gpu"):
        kwargs["gpu"] = s["gpu"]
    if s.get("network") == "blocked":
        kwargs["block_network"] = True
    elif s.get("allowDomains"):
        kwargs["outbound_domain_allowlist"] = list(s["allowDomains"])
    return s, kwargs


def run(spec_path, app):
    import modal

    s, kwargs = plan(spec_path)
    image = modal.Image.debian_slim(python_version=s["python"])
    if s.get("pip"):
        image = image.pip_install(*s["pip"])
    image = image.add_local_dir(s["source"], remote_path="/work")
    values = {k: os.environ[k] for k in s.get("env", []) if k in os.environ}
    secrets = [modal.Secret.from_dict(values)] if values else []
    # Output and errors come back as one stream, in order.
    sandbox = modal.Sandbox.create("sh", "-c", s["command"] + " 2>&1", app=app, image=image, secrets=secrets, **kwargs)
    print(f"# MROS: Modal sandbox {sandbox.object_id}", flush=True)
    for line in sandbox.stdout:
        sys.stdout.write(line)
        sys.stdout.flush()
    sandbox.wait()
    code = sandbox.returncode
    print(f"# MROS: sandbox exited with {code}", flush=True)
    return 0 if code is None else int(code)


def sweep_plan(path):
    with open(path) as f:
        s = json.load(f)
    kwargs = {
        "cpu": float(s["cpu"]),
        "memory": int(s["memoryMiB"]),
        "timeout": int(s["timeoutSeconds"]),
        "workdir": "/work",
        "block_network": True,
    }
    return s, kwargs


def run_sweep(path, app):
    import threading
    import time

    import modal

    s, kwargs = sweep_plan(path)
    image = modal.Image.debian_slim(python_version=s["python"]).add_local_dir(s["source"], remote_path="/work")
    logs, limit = s["logs"], int(s["logBytes"])
    deadline = time.monotonic() + int(s["wallClockSeconds"])
    gate = threading.Semaphore(int(s["parallel"]))
    lock = threading.Lock()
    running, cut, injected = {}, set(), {}
    stopping = threading.Event()
    # R3.9: your injection card, as MROS writes it beside this plan once you approve it.
    inject_path = os.path.join(os.path.dirname(os.path.abspath(path)), "inject.json")

    def record(n, status):
        with open(os.path.join(logs, f"{n}.json"), "w") as f:
            json.dump(status, f)

    def one(shard):
        n = shard["shard"]
        with gate:
            if stopping.is_set() or time.monotonic() >= deadline:
                record(n, {"shard": n, "notStarted": True})
                return
            env = {"MROS_SWEEP_ARM": shard["arm"], "MROS_SWEEP_SEEDS": f"{shard['from']}-{shard['to']}", "PYTHONUNBUFFERED": "1"}
            started = time.time()
            try:
                sandbox = modal.Sandbox.create("sh", "-c", s["command"] + " 2>&1", app=app, image=image, env=env, **kwargs)
            except Exception as e:
                record(n, {"shard": n, "exit": None, "error": type(e).__name__})
                print(f"# MROS: shard {n} couldn't start: {type(e).__name__}", flush=True)
                return
            with lock:
                running[n] = sandbox
            print(f"# MROS: shard {n} ({shard['arm']}, seeds {shard['from']}-{shard['to']}) in sandbox {sandbox.object_id}", flush=True)
            written, log_cut = 0, False
            with open(os.path.join(logs, f"{n}.log"), "w") as log:
                for line in sandbox.stdout:
                    if written + len(line) > limit:
                        if not log_cut:
                            log.write("# MROS: this shard's log reached its limit; nothing after it is kept\n")
                            log_cut = True
                        continue
                    log.write(line)
                    written += len(line)
            sandbox.wait(raise_on_termination=False)
            with lock:
                running.pop(n, None)
                was_cut = n in cut
                card = injected.get(n)
            code = sandbox.returncode
            status = {"shard": n, "exit": code, "cut": was_cut, "logCut": log_cut, "started": started, "ended": time.time()}
            if card:
                status["injected"] = {"card": card}
            record(n, status)
            ended = f"stopped mid-run on card {card}" if card else ("cut at the wall clock" if was_cut else f"exit {code}")
            print(f"# MROS: shard {n} ended: {ended}", flush=True)

    def watchdog():
        card, applied = None, False
        while not stopping.wait(1.0):
            # An injection card: the first shard running when it is read is stopped, once.
            if not applied and card is None and os.path.exists(inject_path):
                try:
                    with open(inject_path) as f:
                        card = str(json.load(f)["card"])
                except Exception:
                    card = None
            if not applied and card is not None:
                with lock:
                    if running:
                        n = min(running)
                        injected[n] = card
                        applied = True
                        print(f"# MROS: stopping shard {n} on card {card}: an injected obstacle", flush=True)
                        try:
                            running[n].terminate()
                        except Exception:
                            pass
            if time.monotonic() >= deadline:
                stopping.set()
                with lock:
                    for n, sandbox in list(running.items()):
                        cut.add(n)
                        try:
                            sandbox.terminate()
                        except Exception:
                            pass
                return

    threading.Thread(target=watchdog, daemon=True).start()
    threads = [threading.Thread(target=one, args=(shard,)) for shard in s["shards"]]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    stopping.set()
    print(f"# MROS: sweep ended: {len(s['shards'])} shards, {len(cut)} cut at the wall clock", flush=True)
    return 0


try:
    import modal  # only needed for real runs, not for --dry-run

    # Ephemeral: `modal run` stops it when this process exits, and its Sandbox with it,
    # so stopping the run in MROS stops the remote work too.
    app = modal.App("mros-run")

    @app.local_entrypoint()
    def main(spec: str = "", sweep: str = ""):
        sys.exit(run_sweep(sweep, app) if sweep else run(spec, app))

except ImportError:
    app = None


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--dry-run-sweep":
        s, kwargs = sweep_plan(sys.argv[2])
        print(json.dumps({"command": s["command"], "python": s["python"], "shards": len(s["shards"]), "parallel": s["parallel"],
                          "wallClockSeconds": s["wallClockSeconds"], "env": ["MROS_SWEEP_ARM", "MROS_SWEEP_SEEDS"], "source": s["source"],
                          "sandbox": kwargs}, indent=2, sort_keys=True))
    elif len(sys.argv) == 3 and sys.argv[1] == "--dry-run":
        s, kwargs = plan(sys.argv[2])
        print(json.dumps({"command": s["command"], "python": s["python"], "pip": s.get("pip", []),
                          "env": s.get("env", []), "source": s["source"], "sandbox": kwargs}, indent=2, sort_keys=True))
    else:
        sys.exit("usage: modal run launcher.py --spec spec.json | --sweep sweep.json  |  python launcher.py --dry-run spec.json | --dry-run-sweep sweep.json")
