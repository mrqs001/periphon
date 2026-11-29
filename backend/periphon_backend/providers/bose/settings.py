"""Serialize Bose settings transactions on one RFCOMM channel."""
import queue
import threading
import time

from gi.repository import GLib

from .protocol import BoseSession

EMPTY_VENDOR = dict(ready=False, controls=[], info={})

class SettingsWorker:
    """Serialize the Bose transport on one thread, clear stale values on loss."""
    def __init__(self, complete):
        self.complete = complete
        self.address = None
        self.generation = 0
        self.jobs = queue.Queue()
        self.pending = 0
        self.state = EMPTY_VENDOR.copy()
        self.next_read = 0
        threading.Thread(target=self.run, daemon=True).start()

    def target(self, address):
        if self.address != address:
            self.address = address
            self.generation += 1
            self.pending = 0
            self.state = EMPTY_VENDOR.copy()
            self.next_read = 0
            self.jobs.put((self.generation, address, None, None, None))

    def refresh(self):
        if self.address and not self.pending and time.monotonic() >= self.next_read:
            self.submit(None, None, None)

    def submit(self, key, value, request_id):
        if self.pending >= 12:
            raise ValueError("Headphone controls are busy. Try again in a moment.")
        if not self.address:
            raise ValueError("Connect the headphones first.")
        self.pending += 1
        self.jobs.put((self.generation, self.address, key, value, request_id, True))

    def run(self):
        session = None
        for job in iter(self.jobs.get, None):
            generation, address, key, value, request_id = job[:5]
            if len(job) == 5:
                if session:
                    try:
                        session.close()
                    except OSError:
                        pass
                session = None
                continue
            snapshot, error = EMPTY_VENDOR.copy(), None
            try:
                # A target can leave while a prior request is blocked in Bluetooth.
                if generation != self.generation:
                    raise ValueError("Headphone connection changed.")
                if session is None:
                    session = BoseSession(address)
                snapshot = session.snapshot() if key is None else session.set_control(key, value)
            except Exception as exc:
                error = str(exc) or type(exc).__name__
                snapshot["error"] = error
                if session and key is not None and generation == self.generation:
                    # A readback after rejection can retain the other working
                    # controls and remove a setting this firmware declined.
                    try:
                        snapshot = session.snapshot()
                    except Exception:
                        pass
            GLib.idle_add(self.finish, generation, request_id, snapshot, error)

    def finish(self, generation, request_id, snapshot, error):
        if generation == self.generation:
            self.state = snapshot
            self.pending -= 1
            self.next_read = time.monotonic() + (3 if snapshot.get("ready") else 20)
        else:
            error = "Headphone connection changed."
        if request_id is not None and not snapshot.get("ready") and not error:
            error = snapshot.get("error") or "The headphone settings channel is unavailable."
        self.complete(request_id, error)
        return False
