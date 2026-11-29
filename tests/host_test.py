"""Exercises the host bridge without opening sockets or changing host settings."""
import io
import json
import os
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "workers"))
import host

ADDR = "10:22:33:44:55:66"
OTHER = "22:22:33:44:55:66"
PATH = "/org/bluez/hci0/dev_" + ADDR.replace(":", "_")


def objects(connected=False):
    return {
        "/org/bluez/hci0": {host.ADAPTER: {"Powered": True}},
        PATH: {host.DEVICE: {"Address": ADDR, "Connected": connected, "Alias": "My Bose",
                             "Paired": True, "Adapter": "/org/bluez/hci0",
                             "Modalias": "bluetooth:v009Ep4082d0ACE"},
               host.BATTERY: {"Percentage": 73}},
        PATH + "other": {host.DEVICE: {"Address": OTHER, "Connected": True,
                                      "Alias": host.NAME, "Name": host.NAME,
                                      "Modalias": "bluetooth:v009Ep1234d0ACE"}}}


class HostTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.patch = mock.patch.object(host, "CONFIG_HOME", Path(self.dir.name))
        self.patch.start()
        self.addCleanup(self.patch.stop)
        audio = mock.patch.object(host, "audio_snapshot", return_value=(None, dict(host.EMPTY_AUDIO)))
        audio.start()
        self.addCleanup(audio.stop)
        self.host = host.Host("inspect")
        self.inventory = objects()
        self.host.bluez = lambda: self.inventory
        self.host.read_host()

    def test_model_check_never_targets_other_model(self):
        self.assertEqual(host.find_headset(self.inventory, None)[0], PATH)
        self.assertEqual(host.find_headset(self.inventory, OTHER), (None, {}))
        self.assertEqual(host.find_headset({}, None), (None, {}))
        self.assertEqual(self.host.state["paired"], True)
        self.assertIsNone(self.host.state["battery"])
        self.inventory = objects(True)
        self.host.read_host()
        self.assertEqual(self.host.state["battery"], 73)

    def test_ui_refresh_waits_for_vendor_report(self):
        self.inventory = objects(True)
        self.host.read_audio = mock.Mock()
        complete = self.host.completion = mock.Mock()
        vendor = self.host.vendor = mock.Mock()
        vendor.state = host.EMPTY_VENDOR.copy()
        self.host.request(json.dumps(dict(id=101, action="refresh")))
        complete.assert_not_called()
        vendor.refresh.assert_not_called()
        vendor.submit.assert_called_once_with(None, None, 101)
        # Failed readbacks are returned as failures even when snapshot() reports
        # a transport error in-band rather than raising an exception.
        vendor = host.Vendor.__new__(host.Vendor)
        vendor.generation, vendor.pending, vendor.complete = 1, 1, complete
        failure = dict(ready=False, controls=[], info={}, error="Connection timed out")
        vendor.finish(1, 101, failure, None)
        complete.assert_called_once_with(101, "Connection timed out")
        complete.reset_mock()
        vendor.pending = 1
        fresh = dict(ready=True, controls=[], info={"battery": 50})
        vendor.finish(1, 102, fresh, None)
        self.assertIs(vendor.state, fresh)
        complete.assert_called_once_with(102, None)

    def test_manual_connect_joins_live_attempt_and_bypasses_old_backoff(self):
        self.prepare_auto()
        self.host.auto_tick()
        self.host.request(json.dumps(dict(id=7, action="connect")))
        self.assertIn(7, self.host.joined)
        self.assertEqual(self.host.start_connection.call_count, 1)
        self.host.finish_attempt(self.host.start_connection.call_args.args[-1], "Headphones off")
        with redirect_stdout(io.StringIO()) as out:
            self.host.tick()
        self.assertIn("Headphones off", out.getvalue())
        self.host.request(json.dumps(dict(id=8, action="connect")))
        self.host.start_connection.assert_called_with(True, 8, mock.ANY)
        self.assertEqual(self.host.start_connection.call_count, 2)

    def test_disable_cancels_only_pending_auto_attempt(self):
        self.prepare_auto()
        self.host.auto_tick()
        self.host.mode = "window"
        with mock.patch.object(host, "configure_service"):
            with redirect_stdout(io.StringIO()):
                self.host.request(json.dumps(dict(id=7, action="setAutoReconnect", value=False)))
        self.host.start_connection.assert_called_with(False, None)
        self.assertFalse(self.host.prefs.read()["autoReconnect"])
        self.assertNotIn("attempt", self.host.peer_retry)

    def test_disable_leaves_established_connection_up(self):
        self.prepare_auto()
        self.host.auto_tick()
        self.inventory = objects(True)
        with mock.patch.object(host, "configure_service"):
            with redirect_stdout(io.StringIO()):
                self.host.request(json.dumps(dict(id=7, action="setAutoReconnect", value=False)))
        self.assertEqual(self.host.start_connection.call_count, 1)
        self.assertTrue(self.host.state["connected"])
        self.assertFalse(self.host.prefs.read()["autoReconnect"])

    def test_stale_completion_preserves_new_attempt(self):
        self.prepare_auto()
        self.host.auto_tick()
        old = self.host.start_connection.call_args.args[-1]
        with self.host.prefs.retry_lock() as lock:
            self.host.dispatch_connect(lock, 8, 6)
        self.host.finish_attempt(old, "Cancelled")
        with self.host.prefs.retry_lock() as lock:
            self.assertGreater(self.host.retry_state(lock)["activeUntil"], time.monotonic())

    def test_disappearing_target_does_not_switch_to_another(self):
        del self.inventory[PATH]
        self.host.read_host()
        self.assertIsNone(self.host.path)
        self.assertEqual(self.host.address, ADDR)
        self.assertFalse(self.host.state["connected"])

    def test_targets_only_bose_audio(self):
        speakers = {"properties": {"device.string": "0"}, "name": "alsa_output.speakers"}
        headphone = {"name": "bluez_output." + ADDR.replace(":", "_") + ".1", "properties": {}}
        self.assertIs(host.target_sink([speakers, headphone], ADDR), headphone)
        self.assertIsNone(host.target_sink([speakers, headphone], OTHER))

    def prepare_auto(self):
        self.host.prefs.update(autoReconnect=True, paused=False, address=ADDR)
        self.host.read_prefs()
        self.host.start_connection = mock.Mock()

    def test_retry_coalesces_across_workers_then_respects_pause(self):
        self.prepare_auto()
        other = host.Host("daemon")
        other.bluez = lambda: self.inventory
        other.read_host()
        other.start_connection = mock.Mock()
        self.host.auto_tick()
        self.host.start_connection.assert_called_once_with(True, None, mock.ANY)
        other.auto_tick()
        other.start_connection.assert_not_called()
        self.host.reset_retry()
        other.prefs.update(paused=True)
        # A stale reader must honor a manual pause before launching Connect.
        self.host.auto_tick()
        self.assertEqual(self.host.start_connection.call_count, 1)
        other.prefs.update(paused=False)
        other.read_prefs()
        other.auto_tick()
        other.start_connection.assert_called_once_with(True, None, mock.ANY)

    def test_inspect_never_reconnects(self):
        self.prepare_auto()
        with redirect_stdout(io.StringIO()) as out:
            self.host.run()
        self.assertTrue(json.loads(out.getvalue())["autoReconnect"])
        self.host.start_connection.assert_not_called()

    def test_failed_service_reports_foreground_fallback(self):
        self.host.read_audio = mock.Mock()
        self.host.start_connection = mock.Mock()
        self.host.mode = "window"
        with mock.patch.object(host, "configure_service", side_effect=RuntimeError("No user manager")):
            with redirect_stdout(io.StringIO()) as out:
                self.host.request(json.dumps(dict(action="setAutoReconnect", value=True, id=1)))
        self.assertTrue(self.host.prefs.read()["autoReconnect"])
        self.assertFalse(self.host.state["backgroundReconnect"])
        self.assertEqual(self.host.state["backgroundError"], "No user manager")
        self.assertTrue(json.loads(out.getvalue().splitlines()[-1])["ok"])

    def test_manual_disconnect_pauses_until_explicit_connect(self):
        self.prepare_auto()
        self.inventory = objects(True)
        self.host.read_host()
        self.host.request(json.dumps(dict(action="disconnect", id=12)))
        self.assertTrue(host.Preferences().read()["paused"])
        self.inventory = objects()
        self.host.read_host()
        self.host.request(json.dumps(dict(action="connect", id=13)))
        self.assertFalse(host.Preferences().read()["paused"])
        self.assertEqual(self.host.start_connection.call_args_list,
                         [mock.call(False, 12), mock.call(True, 13, mock.ANY)])

    def test_make_and_disable_login_service(self):
        path = host.CONFIG_HOME / "systemd" / "user" / host.SERVICE
        with mock.patch.object(host, "call", return_value="") as cmd:
            with mock.patch.dict(os.environ, {"XDG_DATA_HOME": self.dir.name}):
                installed = Path(self.dir.name) / "rune-headset/current/workers/host.py"
                installed.parent.mkdir(parents=True)
                installed.touch()
                host.configure_service(True)
                unit = path.read_text()
                self.assertIn(f'"{installed}" --reconnect', unit)
                self.assertIn("WantedBy=default.target", unit)
            host.configure_service(False)
            self.assertIn(mock.call("systemctl","--user","disable","--now", host.SERVICE, timeout=12),
                          cmd.call_args_list)

    def test_upgrade_no_opt_in_does_nothing(self):
        with mock.patch.object(host, "call") as cmd:
            host.refresh_installed_service()
            cmd.assert_not_called()

    def test_output_not_default_or_other_device(self):
        self.inventory = objects(True)
        self.host.read_host()
        with mock.patch.object(host, "audio_snapshot", return_value=(None, dict(host.EMPTY_AUDIO))):
            with mock.patch.object(host, "call") as cmd:
                with redirect_stdout(io.StringIO()) as out:
                    self.host.request(json.dumps(dict(action="setMute", value=True, id=20)))
        cmd.assert_not_called()
        self.assertFalse(json.loads(out.getvalue())["ok"])

    def test_invalid_volume_does_not_change_output(self):
        self.inventory = objects(True)
        self.host.read_host()
        audio = dict(available=True, muted=False, volume=62, codec="aac", profile="a2dp", error=None)
        with mock.patch.object(host, "audio_snapshot", return_value=("bluez_output.test", audio)):
            with mock.patch.object(host, "call") as cmd:
                with redirect_stdout(io.StringIO()) as out:
                    self.host.request(json.dumps(dict(action="setVolume", value=101, id=20)))
        cmd.assert_not_called()
        self.assertFalse(json.loads(out.getvalue())["ok"])

    def test_volume_has_target_and_readback(self):
        self.inventory = objects(True)
        self.host.read_host()
        audio = dict(available=True, muted=False, volume=62, codec="aac", profile="a2dp", error=None)
        with mock.patch.object(host, "audio_snapshot", side_effect=[
                ("bluez_output.test", audio), ("bluez_output.test", dict(audio, volume=55))]) as read:
            with mock.patch.object(host, "call") as cmd:
                with redirect_stdout(io.StringIO()) as out:
                    self.host.request(json.dumps(dict(action="setVolume", value=55, id=20)))
        cmd.assert_called_once_with("pactl", "set-sink-volume", "bluez_output.test", "55%")
        self.assertEqual(read.call_count, 2)
        self.assertEqual(self.host.state["audio"]["volume"], 55)
        self.assertTrue(json.loads(out.getvalue())["ok"])

    def test_mode_writes_require_live_editor_capability(self):
        self.host.vendor = mock.Mock()
        self.host.vendor.state = dict(controls=[], info={})
        create = json.dumps(dict(id=3, action="setVendor", key="create_mode", value="Train"))
        with redirect_stdout(io.StringIO()) as out:
            self.host.request(create)
        self.assertFalse(json.loads(out.getvalue())["ok"])
        self.host.vendor.submit.assert_not_called()
        self.host.vendor.state["info"]["mode_editor"] = {"free_slots": 1, "profiles": []}
        self.host.request(create)
        self.host.vendor.submit.assert_called_once_with("create_mode", "Train", 3)
        with redirect_stdout(io.StringIO()) as out:
            self.host.request(json.dumps(dict(id=4, action="setVendor", key="update_mode", value={})))
        self.assertFalse(json.loads(out.getvalue())["ok"])


if __name__ == "__main__":
    unittest.main()
