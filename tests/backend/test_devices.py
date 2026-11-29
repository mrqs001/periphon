"""Peripheral registry, queue and direct-Bluetooth routing tests using simulated inputs."""

import copy
import json
import queue
import sys
import threading
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "backend"))
from periphon_backend.app import WorkerApp
from periphon_backend.core.registry import DeviceRegistry
from periphon_backend.core.worker import PeripheralWorker
from periphon_backend.linux.bluetooth_inputs import BluetoothInputs
from periphon_backend.peripherals import PeripheralController


def fixture(id="unit", name="Example mouse"):
    return dict(id=id, name=name, kind="mouse", connected=True, controls=[
        dict(id="scroll", group="Wheel", label="Reverse scrolling", type="toggle", value=False)])


class InputProvider:
    def __init__(self, *args):
        self.items = [fixture(*args)]
        self.closed = threading.Event()
        self.writes = []

    def discover(self):
        return copy.deepcopy(self.items)

    def set_control(self, device_id, key, value):
        self.writes.append((device_id, key, value))
        device = next(d for d in self.items if d["id"] == device_id)
        device["controls"][0]["value"] = value
        return copy.deepcopy(device)

    def close(self):
        self.closed.set()


class RegistryTests(unittest.TestCase):
    def test_local_ids_are_namespaced_and_set_is_confirmed(self):
        first, second = InputProvider(), InputProvider()
        r = DeviceRegistry({"one": lambda: first, "two": lambda: second})
        r.discover()
        self.assertEqual([x["id"] for x in r.event()["devices"]], ["one:unit", "two:unit"])
        r.set_control("two:unit", "scroll", True)
        self.assertEqual(first.writes, [])
        self.assertEqual(second.writes, [("unit","scroll",True)])
        self.assertTrue(r.event()["devices"][1]["controls"][0]["value"])
        r.close()
        self.assertTrue(first.closed.is_set() and second.closed.is_set())

    def test_rejected_and_disappeared_targets_cannot_reach_another_device(self):
        p = InputProvider()
        r = DeviceRegistry({"one": lambda: p})
        r.discover()
        with self.assertRaisesRegex(ValueError, "does not offer"):
            r.set_control("one:unit", "unknown", True)
        p.items[0]["id"] = "different"
        r.discover()
        with self.assertRaisesRegex(ValueError, "unavailable"):
            r.set_control("one:unit", "scroll", True)
        p.items[0]["connected"] = False
        r.discover()
        with self.assertRaisesRegex(ValueError, "unavailable"):
            r.set_control("one:different", "scroll", True)
        self.assertFalse(p.writes)

    def test_registry_rejects_invalid_values_before_invoking_writer(self):
        provider = InputProvider()
        registry = DeviceRegistry({"test": lambda: provider})
        base = fixture()["controls"][0]
        scenarios = (
            (dict(base, type="toggle", value=False), (0, 1, "true", None)),
            (dict(base, type="choice", value=1, options=[{"value": 1, "label": "One"},
                  {"value": 3, "label": "Three"}]), (True, 2, "3", 1.0)),
            (dict(base, type="range", min=10, max=40, step=5, value=20), (9, 41, 12, 15.0, True)),
        )
        for control, invalid_values in scenarios:
            provider.items[0]["controls"] = [control]
            registry.discover()
            for value in invalid_values:
                with self.subTest(kind=control["type"], value=value):
                    with self.assertRaisesRegex(ValueError, "currently offered"):
                        registry.set_control("test:unit", "scroll", value)
        self.assertFalse(provider.writes)

    def test_mismatch_refreshes_actual_state_without_false_ack(self):
        p = InputProvider()
        r = DeviceRegistry({"one": lambda: p})
        r.discover()
        p.set_control = lambda *_: fixture()
        with self.assertRaisesRegex(ValueError, "confirm"):
            r.set_control("one:unit", "scroll", True)
        self.assertFalse(r.event()["devices"][0]["controls"][0]["value"])

    def test_bad_provider_does_not_break_another_provider(self):
        healthy, broken = InputProvider(), InputProvider()
        r = DeviceRegistry({"ok": lambda: healthy, "bad": lambda: broken})
        for override in ({"controls":[{"id":"scroll","type":"choice","value":True}]},
                         {"controls":[dict(fixture()["controls"][0], group=None)]},
                         {"battery": "full"}, {"info": {"reason": float("nan")}}):
            with self.subTest(override=override):
                broken.items = [dict(fixture(), **override)]
                r.discover()
                event = r.event()
                self.assertTrue(event["error"].startswith("bad:"))
                self.assertEqual([d["id"] for d in event["devices"]], ["ok:unit"])
                json.dumps(event, allow_nan=False)
        broken.items = [fixture(), fixture()]
        r.discover()
        self.assertIn("ambiguous", r.event()["error"])
        broken.items.pop()
        r.discover()
        self.assertIsNone(r.event()["error"])

    def test_absent_optional_dependency_is_retried(self):
        r = DeviceRegistry({"adapter":mock.Mock(side_effect=[ImportError("unavailable"), InputProvider()])})
        r.discover()
        self.assertEqual(r.event()["devices"],[])
        self.assertIn("unavailable",r.event()["error"])
        r.discover()
        self.assertEqual(len(r.event()["devices"]),1)

    def test_queue_orders_events_and_acknowledgements_off_main_thread(self):
        calls, updates = queue.Queue(), []
        p = InputProvider()
        def schedule(*args):
            calls.put(args)
        worker = PeripheralWorker(schedule, lambda *args: updates.append(args), {"f":lambda:p})
        try:
            worker.poll()
            worker.submit(1, ("f:unit", "scroll", True))
            for _ in range(2):
                finish, *args = calls.get(timeout=2)
                finish(*args)
            self.assertEqual([u[0] for u in updates],[None,1])
            self.assertFalse(updates[0][1]["devices"][0]["controls"][0]["value"])
            self.assertTrue(updates[1][1]["devices"][0]["controls"][0]["value"])
            self.assertIsNone(updates[1][2])
            self.assertEqual(worker.pending,0)
        finally:
            worker.close()
        self.assertTrue(p.closed.wait(timeout=2))

    def test_reconnect_and_inspector_do_not_start_hid_threads(self):
        with mock.patch("periphon_backend.app.PeripheralController") as worker:
            WorkerApp("daemon")
            WorkerApp("inspect")
            worker.assert_not_called()


# Documentation-only, locally administered address; no real device IDs.
ADDRESS = "02:00:00:00:00:01"
ADAPTER = "/org/bluez/hci0"
PATH = ADAPTER + "/paired_input"


def objects(connected=False, paired=True, powered=True):
    return {ADAPTER: {"org.bluez.Adapter1":{"Powered":powered}},
            PATH: {"org.bluez.Device1":{"Address":ADDRESS, "Paired":paired,
                                        "Connected":connected, "Adapter":ADAPTER}}}


def event(*devices, error=None):
    return {"event":"peripherals","devices":list(devices),"error":error}


class BluetoothTests(unittest.TestCase):
    def setUp(self):
        self.tracker = BluetoothInputs()
        self.device = dict(fixture("f:unit"), bluetooth_address=ADDRESS, transport="Bluetooth")
        self.tracker.update_records(objects(connected=True))
        public, allowed, dirty = self.tracker.present(event(self.device))
        self.assertTrue(dirty)
        self.assertFalse(allowed)
        self.assertNotIn(ADDRESS,json.dumps(public))

    def test_offline_connect_needs_a_unique_paired_powered_record(self):
        restored = BluetoothInputs(self.tracker.links)
        for inventory in ({}, objects(paired=False), objects(powered=False), objects(connected=True)):
            restored.update_records(inventory)
            self.assertEqual(restored.present(event())[1],{})
        inv = objects()
        inv["/other"] = inv[PATH]
        restored.update_records(inv)
        self.assertEqual(restored.present(event())[1],{})
        restored.update_records(objects())
        offline, allowed, dirty = restored.present(event())
        self.assertEqual(allowed,{"f:unit":PATH})
        self.assertTrue(offline["devices"][0]["canConnect"])
        self.assertFalse(offline["devices"][0]["connected"] or dirty)

    def test_active_receiver_or_uncertain_identity_blocks_bluetooth_connect(self):
        self.tracker.update_records(objects())
        for other in (dict(self.device, transport="Logi Bolt", bluetooth_address=None),
                      dict(self.device, id="another", transport="Logi Bolt", bluetooth_address=None)):
            self.assertEqual(self.tracker.present(event(other))[1],{})
        self.assertEqual(self.tracker.present(event(error="hid unavailable"))[1],{})
        self.tracker.links["f:ambiguous"] = self.tracker.links["f:unit"]
        self.assertEqual(self.tracker.present(event())[1],{})

    def test_optional_provider_failure_preserves_unrelated_reconnect(self):
        self.tracker.update_records(objects())
        healthy, partial = InputProvider(), InputProvider("desk", "Example keyboard")
        healthy.items = []
        partial.discovery_warning = "A receiver is unreadable."
        broken = mock.Mock(side_effect=PermissionError("HID access unavailable"))
        registry = DeviceRegistry({"f": lambda: healthy, "partial": lambda: partial, "broken": broken})
        registry.discover()
        public, allowed, _ = self.tracker.present(registry.event())
        self.assertEqual(allowed, {"f:unit": PATH})
        self.assertEqual({d["id"] for d in public["devices"]}, {"partial:desk", "f:unit"})
        self.assertIn("partial: A receiver is unreadable.", public["error"])
        self.assertIn("broken: HID access unavailable", public["error"])
        self.assertNotIn("_uncertainProviders", public)
        bluez = mock.Mock()
        bluez.objects.return_value = objects()
        with mock.patch("periphon_backend.peripherals.PeripheralWorker"):
            controller = PeripheralController(mock.Mock(), bluez, mock.Mock(), mock.Mock(), self.tracker.links)
        controller.tracker.update_records(objects())
        controller.last_scan = registry.event()
        controller.connect_input = mock.Mock()
        controller.request({"action": "connectPeripheral", "device": "f:unit", "id": 9})
        controller.update(9, registry.event(), public["error"])
        controller.connect_input.assert_called_once_with(PATH, 9)

        healthy.discovery_warning = "An interface is unreadable."
        registry.discover()
        self.assertEqual(self.tracker.present(registry.event())[1], {})

    def test_host_refreshes_presence_before_manual_connect(self):
        bluez = mock.Mock()
        bluez.objects.return_value = objects()
        reply = mock.Mock()
        with mock.patch("periphon_backend.peripherals.PeripheralWorker") as worker:
            controller = PeripheralController(mock.Mock(), bluez, mock.Mock(), reply, self.tracker.links)
        controller.tracker.update_records(objects())
        controller.last_scan = event()
        controller.connect_input = mock.Mock()
        # The UI saw an offline mouse before it switched to the receiver.
        controller.request({"id": 6, "action": "connectPeripheral", "device": "f:unit"})
        worker.return_value.submit.assert_called_once_with(6)
        receiver = dict(self.device, transport="Logi Bolt", bluetooth_address=None)
        controller.update(6, event(receiver), None)
        bluez.objects.assert_called_once()
        controller.connect_input.assert_not_called()
        self.assertIn("already connected", reply.call_args.args[1])


if __name__ == "__main__":
    unittest.main()
