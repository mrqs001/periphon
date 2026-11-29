"""Window-facing discovery, controls and targeted input reconnect requests."""
from gi.repository import Gio, GLib

from .core.registry import DeviceRegistry
from .core.worker import PeripheralWorker
from .linux.bluetooth_inputs import BluetoothInputs
from .linux.bluez import DEVICE


def paired_inventory(bluez):
    try:
        return bluez.objects()
    except (GLib.Error, OSError):
        return {}


def inspect_peripherals(prefs, bluez):
    try:
        settings = prefs.read()
    except (ValueError, OSError):
        settings = {}
    tracker = BluetoothInputs(settings.get("peripheralLinks"))
    registry = DeviceRegistry()
    try:
        registry.discover()
        tracker.update_records(paired_inventory(bluez))
        event, _, _ = tracker.present(registry.event())
        return event
    finally:
        registry.close()


class PeripheralController:
    def __init__(self, prefs, bluez, publish, reply, saved_links):
        self.prefs = prefs
        self.bluez = bluez
        self.publish = publish
        self.reply = reply
        self.tracker = BluetoothInputs(saved_links)
        self.worker = PeripheralWorker(GLib.idle_add, self.update)
        self.last_scan = None
        self.connect_requests = {}
        self.monitor = None
        self.closed = False

    def tick(self):
        self.tracker.update_records(self.bluez.latest)
        self.worker.poll()
        self.emit()

    def emit(self, force=False):
        if self.last_scan is None or self.closed:
            return {}
        event, targets, dirty = self.tracker.present(self.last_scan)
        if dirty:
            try:
                self.prefs.update(peripheralLinks=self.tracker.links)
            except (ValueError, OSError) as exc:
                event["error"] = f"Could not remember the Bluetooth device for the next session: {exc}"
        self.publish(event, force)
        return targets

    def request(self, request):
        request_id, action = request["id"], request["action"]
        if action == "connectPeripheral":
            device = request.get("device")
            if not isinstance(device, str) or device not in self.emit():
                raise ValueError("The selected Bluetooth input is unavailable or already connected.")
            self.worker.submit(request_id)
            self.connect_requests[request_id] = device
        elif action == "setPeripheral":
            self.worker.submit(request_id, (request.get("device"), request.get("key"), request.get("value")))
        else:
            self.worker.submit(request_id)

    def update(self, request_id, event, error):
        if self.closed:
            return
        self.last_scan = event
        if request_id in self.connect_requests:
            # An input may have just switched back to a working receiver.
            device = self.connect_requests.pop(request_id)
            self.tracker.update_records(paired_inventory(self.bluez))
            targets = self.emit(force=True)
            # The tracker already removed targets whose own provider had an
            # incomplete scan. An unrelated provider's warning is independent.
            if device in targets and (not error or error == event["error"]):
                try:
                    self.connect_input(targets[device], request_id)
                    return
                except GLib.Error as exc:
                    error = exc.message
            error = error or "The selected Bluetooth input is unavailable or already connected."
        else:
            self.emit(force=request_id is not None)
        self.reply(request_id, error)

    def connect_input(self, path, request_id):
        def completed(bus, result, _):
            error = None
            try:
                bus.call_finish(result)
            except GLib.Error as exc:
                if Gio.DBusError.get_remote_error(exc) != "org.bluez.Error.AlreadyConnected":
                    error = exc.message
            self.tracker.update_records(paired_inventory(self.bluez))
            if not error and not any(record and record[:2] == (path, True)
                                     for record in self.tracker.records.values()):
                error = "Bluetooth did not confirm the input connection."
            self.emit(force=True)
            self.worker.hotplug()
            self.reply(request_id, error)
        self.bluez.connection.call("org.bluez", path, DEVICE, "Connect", None, None,
                                   Gio.DBusCallFlags.NONE, 15000, None, completed, None)

    def watch(self):
        try:
            self.monitor = Gio.File.new_for_path("/dev").monitor_directory(Gio.FileMonitorFlags.NONE, None)
        except GLib.Error:
            return
        events = (Gio.FileMonitorEvent.CREATED, Gio.FileMonitorEvent.DELETED,
                  Gio.FileMonitorEvent.MOVED_IN, Gio.FileMonitorEvent.MOVED_OUT,
                  Gio.FileMonitorEvent.RENAMED)
        def changed(_monitor, file, other_file, event_type):
            if not self.closed and event_type in events and any(
                    item and (item.get_basename() or "").startswith("hidraw") for item in (file, other_file)):
                self.worker.hotplug()
        self.monitor.connect("changed", changed)

    def close(self):
        self.closed = True
        if self.monitor:
            self.monitor.cancel()
        self.worker.close()
