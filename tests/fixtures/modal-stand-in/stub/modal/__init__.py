"""A stand-in for the Modal SDK, 1.6.2 (the client installed when R3.4 was built), in MROS's
tests. It has the names and keywords MROS's launcher uses, as that SDK has them, and refuses any
other. Its Sandboxes are local processes, each in a temporary folder of its own outside the run's
folder, with only the variables given it: never the launcher's own, so never a Modal token. A
Sandbox is its process group, killed whole at its timeout or when terminated, as a Sandbox ends
whole. It contacts nobody.

`MODAL_STAND_IN_RECORD` names a file where it writes the most Sandboxes it ran at once.
"""
import itertools
import json
import os
import shutil
import signal
import subprocess
import tempfile
import threading

_ids = itertools.count(1)
_lock = threading.Lock()
_live = [0]
_most = [0]


def _note(change):
    with _lock:
        _live[0] += change
        _most[0] = max(_most[0], _live[0])
        path = os.environ.get("MODAL_STAND_IN_RECORD")
        if path:
            with open(path, "w") as f:
                json.dump({"most": _most[0]}, f)


class App:
    entrypoints = []

    def __init__(self, name=None):
        self.name = name

    def local_entrypoint(self, *, name=None):
        def wrap(f):
            App.entrypoints.append(f)
            return f

        return wrap


class _Image:
    def __init__(self, python_version):
        self.python_version = python_version
        self.local_dir = None

    def add_local_dir(self, local_path, remote_path, *, copy=False, ignore=[]):
        self.local_dir = str(local_path)
        self.remote_path = remote_path
        return self

    def pip_install(self, *packages):
        raise TypeError("the stand-in has no packages to install: MROS's sweeps use the standard library only")


class Image:
    @staticmethod
    def debian_slim(python_version=None, force_build=False):
        return _Image(python_version)


class Secret:
    @staticmethod
    def from_dict(env_dict={}):
        raise TypeError("the stand-in refuses secrets: MROS's sweeps pass none")


class Sandbox:
    @staticmethod
    def create(*args, app=None, name=None, image=None, env=None, secrets=None, timeout=300, workdir=None, gpu=None, cpu=None, memory=None, block_network=False, outbound_domain_allowlist=None):
        if secrets:
            raise TypeError("the stand-in refuses secrets: MROS's sweeps pass none")
        if gpu is not None:
            raise TypeError("the stand-in has no GPU: MROS's sweeps run on CPU")
        work = tempfile.mkdtemp(prefix="modal-stand-in-")
        if image is not None and image.local_dir:
            shutil.copytree(image.local_dir, work, dirs_exist_ok=True)
        variables = {"PATH": "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin", "HOME": work}
        variables.update({k: v for k, v in (env or {}).items() if v is not None})
        sandbox = Sandbox()
        sandbox.object_id = f"sb-stand-in-{next(_ids)}"
        sandbox.returncode = None
        sandbox._work = work
        sandbox._terminated = False
        sandbox._ended = False
        sandbox._process = subprocess.Popen(list(args), cwd=work, env=variables, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
        _note(+1)
        sandbox._timer = threading.Timer(timeout, sandbox._kill)
        sandbox._timer.daemon = True
        sandbox._timer.start()
        return sandbox

    def _kill(self):
        try:
            os.killpg(self._process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass

    @property
    def stdout(self):
        return iter(self._process.stdout.readline, "")

    def poll(self):
        return self._process.poll()

    def terminate(self, *, wait=False):
        self._terminated = True
        self._kill()
        if wait:
            self.wait(raise_on_termination=False)
        return self.returncode

    def wait(self, raise_on_termination=True):
        code = self._process.wait()
        self._timer.cancel()
        if not self._ended:
            self._ended = True
            _note(-1)
            shutil.rmtree(self._work, ignore_errors=True)
        self.returncode = code
        if self._terminated and raise_on_termination:
            raise RuntimeError("the sandbox was terminated")
