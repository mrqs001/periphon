"""Device-independent contracts for HID++ capability discovery and confirmations."""

import sys
import unittest
from contextlib import contextmanager
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "backend"))
from periphon_backend.core.schema import valid_value
from periphon_backend.providers.logitech import LogitechProvider, models
from periphon_backend.providers.logitech.controls import setting_control
from periphon_backend.providers.logitech.hidpp import HidppTransport, LiveDevice, identity


class Number(int):
    def __new__(cls, number, label):
        instance = super().__new__(cls, number)
        instance.label = label
        return instance

    def __str__(self):
        return self.label


def setting(kind, value, **attributes):
    return SimpleNamespace(kind=SimpleNamespace(name=kind), read=Mock(return_value=value),
                           write=Mock(), **attributes)


class Capabilities(unittest.TestCase):
    def test_dpi_is_discrete_even_for_uniform_range(self):
        dpi = setting("CHOICE", 200, choices=[Number(v, str(v)) for v in [100, 150, 200, 250]])
        control = setting_control(dpi, "dpi", "Pointer", "DPI", numeric_choices=True, unit="DPI")
        self.assertEqual((control["min"], control["max"], control["step"]), (100, 250, 50))
        self.assertTrue(valid_value(control, 150))
        self.assertFalse(valid_value(control, 151))
        self.assertFalse(valid_value(control, False))
        dpi.read.assert_called_once_with(cached=False)

    def test_sparse_choices_and_invalid_live_reply(self):
        feature = setting("CHOICE", 2, choices=[Number(2, "First"), Number(7, "Second")])
        control = setting_control(feature, "option", "Settings", "Option")
        self.assertEqual(control["options"], [{"value": 2, "label": "First"}, {"value": 7, "label": "Second"}])
        self.assertFalse(valid_value(control, 3))
        feature.read.return_value = None
        self.assertIsNone(setting_control(feature, "option", "Settings", "Option"))

    def test_durations_respect_five_second_ticks(self):
        feature = setting("RANGE", 25, range=(1, 600))
        control = setting_control(feature, "backlight_duration_hands_in", "Backlight", "Hands near", step=5, unit="s")
        self.assertEqual((control["min"], control["step"], control["unit"]), (5, 5, "s"))
        self.assertFalse(valid_value(control, 7))
        self.assertFalse(valid_value(control, 605))
        self.assertTrue(valid_value(control, 10))

    def test_no_read_or_write_through_solaar_user_preferences(self):
        device = SimpleNamespace(persister={"user": "demo"})
        self.assertIsNone(LiveDevice(device).persister)

    def test_registry_matches_only_supported_model_families(self):
        self.assertIs(models.match("MX Keys S"), models.mx_keys)
        self.assertIs(models.match("MX MASTER 3S"), models.mx_master_3s)
        self.assertIsNone(models.match("Demo mouse"))

    def test_manual_brightness_requires_a_live_manual_mode(self):
        backlight = setting("CHOICE", 1, choices=[Number(1, "Automatic"), Number(3, "Manual")])
        brightness = setting("RANGE", 2, range=(0, 7))
        features = {"backlight": backlight, "backlight_level": brightness}
        templates = SimpleNamespace(check_feature_setting=lambda device, key: features.get(key))

        def available():
            return [ctl["id"] for ctl, _ in models.mx_keys.controls(object(), templates)]

        self.assertEqual(available(), ["backlight"])
        backlight.read.return_value = 3
        self.assertEqual(available(), ["backlight", "backlight_level"])


class Connections(unittest.TestCase):
    @staticmethod
    def device(bluetooth):
        return SimpleNamespace(name="MX Master 3S", number=1, unitId="demo-unit", serial="demo-slot",
                               hid_serial=None, bluetooth=bluetooth, ping=Mock(return_value=True), close=Mock())

    def test_transports_share_identity_without_exposing_hardware_token(self):
        mouse = self.device(False)
        local_id = identity(mouse)
        self.assertNotIn("demo", local_id)
        mouse.serial = ""
        self.assertEqual(local_id, identity(mouse))

    def test_direct_bluetooth_deduplicates_an_also_reachable_receiver_peer(self):
        mouse = self.device(True)
        peer = self.device(False)
        direct = SimpleNamespace(isDevice=True, path="demo-direct")
        receiver = SimpleNamespace(isDevice=False, path="demo-receiver")
        for endpoints in ([direct, receiver], [receiver, direct]):
            hardware = object.__new__(HidppTransport)
            hardware.roots = {}
            hardware.asleep = {}
            hardware.base = SimpleNamespace(receivers_and_devices=lambda: endpoints)
            hardware.open_device = lambda base, endpoint: mouse
            hardware.open_receiver = lambda base, endpoint: [peer]
            with hardware.devices() as active:
                self.assertEqual(list(active), [identity(mouse)])
                self.assertIs(active[identity(mouse)][0].device, mouse)

    def test_mixed_access_keeps_readable_controls_and_clears_warning_on_recovery(self):
        mouse = self.device(True)
        endpoints = [SimpleNamespace(isDevice=False, path="demo-receiver"),
                     SimpleNamespace(isDevice=True, path="demo-direct")]
        hardware = object.__new__(HidppTransport)
        hardware.roots = {}
        hardware.asleep = {}
        hardware.base = SimpleNamespace(receivers_and_devices=lambda: endpoints)
        hardware.open_device = Mock(return_value=mouse)
        hardware.open_receiver = Mock(side_effect=PermissionError("demo-receiver"))
        provider = object.__new__(LogitechProvider)
        provider.hardware = hardware
        provider.known = {}
        report = dict(id=identity(mouse), connected=True, controls=[{"id": "dpi"}])
        provider.sample = Mock(return_value=(report, {}))

        self.assertEqual(provider.discover(), [report])
        self.assertIn("udev", provider.discovery_warning)
        self.assertNotIn("demo-receiver", provider.discovery_warning)
        provider.sample.assert_called_once()
        self.assertEqual(provider.sample.call_args.args[0], identity(mouse))

        # Some Solaar versions return None after repeated permission denials.
        hardware.open_receiver = Mock(return_value=None)
        with patch("os.path.exists", return_value=True), patch("os.access", return_value=False):
            self.assertEqual(provider.discover(), [report])
            self.assertIn("udev", provider.discovery_warning)

        hardware.open_receiver = Mock(return_value=[])
        self.assertEqual(provider.discover(), [report])
        self.assertIsNone(provider.discovery_warning)

    def test_all_denied_returns_an_actionable_private_error(self):
        hardware = object.__new__(HidppTransport)
        hardware.roots = {}
        hardware.asleep = {}
        hardware.base = SimpleNamespace(receivers_and_devices=lambda: [
            SimpleNamespace(isDevice=False, path="demo-receiver")])
        hardware.open_receiver = Mock(side_effect=PermissionError("demo-receiver"))
        with self.assertRaisesRegex(PermissionError, "udev") as error:
            with hardware.devices():
                self.fail("Denied receiver must not be presented as an online device")
        self.assertNotIn("demo-receiver", str(error.exception))


class ControlFlow(unittest.TestCase):
    def setUp(self):
        self.provider = object.__new__(LogitechProvider)
        self.provider.known = {}
        self.current = 50
        self.writes = []
        self.scans = []
        self.connected = True
        self.ignore_write = False
        self.provider.hardware = SimpleNamespace(devices=self.devices)
        self.provider.sample = self.sample

    @contextmanager
    def devices(self, fresh=False):
        self.scans.append(fresh)
        yield {"demo-mouse": None} if self.connected else {}

    def sample(self, key, entry):
        control = dict(id="dpi", type="range", label="Pointer sensitivity", group="Pointer",
                       value=self.current, min=25, max=100, step=25, unit="DPI")
        report = dict(id=key, name="MX Master 3S", kind="mouse", transport="Bluetooth",
                      controls=[control], info={}, connected=True, battery=80)
        return report, {"dpi": self.write}

    def write(self, value):
        self.writes.append(value)
        if not self.ignore_write:
            self.current = value
        return value

    def test_confirm_on_separate_live_endpoint(self):
        updated = self.provider.set_control("demo-mouse", "dpi", 75)
        self.assertEqual(self.writes, [75])
        self.assertEqual(self.scans, [True, True])
        self.assertEqual(updated["controls"][0]["value"], 75)

    def test_stale_write_does_not_succeed_from_cached_value(self):
        self.ignore_write = True
        with self.assertRaisesRegex(OSError, "confirm"):
            self.provider.set_control("demo-mouse", "dpi", 75)

    def test_reject_invalid_or_offline_without_touching_input(self):
        for key, value in [("dpi", 33), ("unexpected", 100), ("dpi", True)]:
            with self.assertRaises(ValueError):
                self.provider.set_control("demo-mouse", key, value)
        self.connected = False
        with self.assertRaises(ValueError):
            self.provider.set_control("demo-mouse", "dpi", 75)
        self.assertEqual(self.writes, [])

    def test_idempotent_request_reads_and_skips_write(self):
        self.provider.set_control("demo-mouse", "dpi", 50)
        self.assertEqual(self.writes, [])
        self.assertEqual(self.scans, [True])

    def test_offline_record_has_no_stale_controls_or_battery(self):
        self.provider.discover()
        self.connected = False
        result = self.provider.discover()[0]
        self.assertFalse(result["connected"])
        self.assertEqual(result["controls"], [])
        self.assertIsNone(result["battery"])


if __name__ == "__main__":
    unittest.main()
