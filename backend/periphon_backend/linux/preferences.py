"""Atomic user preferences and locks shared with the optional reconnect service."""
import fcntl
import json
import os
import tempfile
from contextlib import contextmanager
from pathlib import Path

CONFIG_HOME = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")

def atomic_write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as temp:
        try:
            temp.write(content)
            temp.flush()
            os.fsync(temp.fileno())
            os.replace(temp.name, path)
        finally:
            Path(temp.name).unlink(missing_ok=True)

class Preferences:
    def __init__(self):
        self.directory = CONFIG_HOME / "rune-headset"
        self.path = self.directory / "preferences.json"

    def read(self):
        try:
            value = json.loads(self.path.read_text())
        except FileNotFoundError:
            return {}
        if not isinstance(value, dict):
            raise ValueError("Invalid headphone preferences")
        return value

    def update(self, **updates):
        self.directory.mkdir(parents=True, exist_ok=True)
        with (self.directory / "preferences.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            merged = {**self.read(), **updates}
            atomic_write(self.path, json.dumps(merged) + "\n")
            return merged

    @contextmanager
    def service_lock(self):
        self.directory.mkdir(parents=True, exist_ok=True)
        with (self.directory / "service.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            yield

    @contextmanager
    def retry_lock(self, blocking=False):
        # Serialize the decision and D-Bus dispatch against manual changes.
        # The schedule in the file outlives the short critical section.
        self.directory.mkdir(parents=True, exist_ok=True)
        with (self.directory / "reconnect.lock").open("a+") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | (0 if blocking else fcntl.LOCK_NB))
            except BlockingIOError:
                yield None
                return
            yield lock
