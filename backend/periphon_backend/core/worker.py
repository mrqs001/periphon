"""Serialize HID I/O off the UI event loop."""
import queue
import threading
import time

from .registry import DeviceRegistry

class PeripheralWorker:
    """Main-loop methods enqueue; one worker owns hardware handles and snapshots."""

    def __init__(self, schedule, publish, factories=None):
        self.schedule = schedule
        self.publish = publish
        self.registry = DeviceRegistry(factories)
        self.jobs = queue.Queue()
        self.pending = 0
        self.next_poll = 0
        self.invalidated = False
        self.stopping = threading.Event()
        threading.Thread(target=self.run, name="peripheral-io", daemon=True).start()

    def submit(self, request_id, change=None):
        if self.stopping.is_set() or self.pending >= 8:
            raise ValueError("Device controls are busy. Try again in a moment.")
        self.pending += 1
        self.jobs.put((request_id, change))

    def poll(self):
        if not self.pending and not self.stopping.is_set() and time.monotonic() >= self.next_poll:
            self.submit(None)

    def hotplug(self):
        if self.pending:
            self.invalidated = True
        else:
            self.next_poll = 0
            self.poll()

    def run(self):
        try:
            while not self.stopping.is_set():
                job = self.jobs.get()
                if job is None or self.stopping.is_set():
                    break
                request_id, change = job
                error = None
                try:
                    if change is None:
                        self.registry.discover()
                    else:
                        self.registry.set_control(*change)
                except Exception as exc:
                    error = str(exc) or type(exc).__name__
                event = self.registry.event()
                if change is None:
                    error = error or event["error"]
                self.schedule(self.finish, request_id, event, error)
        finally:
            self.registry.close()

    def finish(self, request_id, event, error):
        self.pending -= 1
        if not self.stopping.is_set():
            self.publish(request_id, event, error)
            self.next_poll = time.monotonic() + (15 if event["error"] else 5)
            if self.invalidated and not self.pending:
                self.invalidated = False
                self.next_poll = 0
                self.poll()
        return False

    def close(self):
        self.stopping.set()
        self.jobs.put(None)
