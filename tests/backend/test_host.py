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

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "backend"))
from periphon_backend.app import WorkerApp
from periphon_backend.linux import audio as pulse
from periphon_backend.linux import bluez, preferences, systemd
from periphon_backend.providers.bose import connection, settings

ADDR = "10:22:33:44:55:66"
OTHER = "22:22:33:44:55:66"
PATH = "/org/bluez/hci0/dev_" + ADDR.replace(":", "_")


def objects(connected=False):
    return {
        "/org/bluez/hci0": {bluez.ADAPTER: {"Powered": True}},
        PATH: {bluez.DEVICE: {"Address": ADDR, "Connected": connected, "Alias": "My Bose",
                             "Paired": True, "Adapter": "/org/bluez/hci0",
                             "Modalias": "bluetooth:v009Ep4082d0ACE"},
               bluez.BATTERY: {"Percentage": 73}},
        PATH + "other": {bluez.DEVICE: {"Address": OTHER, "Connected": True,
                                      "Alias": connection.NAME, "Name": connection.NAME,
                                      "Modalias": "bluetooth:v009Ep1234d0ACE"}}}


class HostTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.patch = mock.patch.object(preferences, "CONFIG_HOME", Path(self.dir.name))
        self.patch.start()
        self.addCleanup(self.patch.stop)
        audio = mock.patch.object(pulse, "audio_snapshot", return_value=(None, dict(pulse.EMPTY_AUDIO)))
        audio.start()
        self.addCleanup(audio.stop)
        self.app = WorkerApp("inspect")
        self.headset = self.app.headset
        self.conn = self.headset.connection
        self.inventory = objects()
        self.app.bluez.objects = lambda: self.inventory
        self.conn.read_host()

    def test_model_check_never_targets_other_model(self):
        self.assertEqual(connection.find_headset(self.inventory, None)[0], PATH)
        self.assertEqual(connection.find_headset(self.inventory, OTHER), (None, {}))
        self.assertEqual(connection.find_headset({}, None), (None, {}))
        self.assertEqual(self.headset.state["paired"], True)
        self.assertIsNone(self.headset.state["battery"])
        self.inventory = objects(True)
        self.conn.read_host()
        self.assertEqual(self.headset.state["battery"], 73)

    def test_ui_refresh_waits_for_vendor_report(self):
        self.inventory = objects(True)
        self.headset.audio.read = mock.Mock()
        complete = self.headset.completion = mock.Mock()
        vendor = self.headset.vendor = mock.Mock()
        vendor.state = settings.EMPTY_VENDOR.copy()
        self.app.request(json.dumps(dict(id=101, action="refresh")))
        complete.assert_not_called()
        vendor.refresh.assert_not_called()
        vendor.submit.assert_called_once_with(None, None, 101)
        # Failed readbacks are returned as failures even when snapshot() reports
        # a transport error in-band rather than raising an exception.
        vendor = settings.SettingsWorker.__new__(settings.SettingsWorker)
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
        self.conn.auto_tick()
        self.app.request(json.dumps(dict(id=7, action="connect")))
        self.assertIn(7, self.conn.joined)
        self.assertEqual(self.conn.start_connection.call_count, 1)
        self.conn.finish_attempt(self.conn.start_connection.call_args.args[-1], "Headphones off")
        with redirect_stdout(io.StringIO()) as out:
            self.app.tick()
        self.assertIn("Headphones off", out.getvalue())
        self.app.request(json.dumps(dict(id=8, action="connect")))
        self.conn.start_connection.assert_called_with(True, 8, mock.ANY)
        self.assertEqual(self.conn.start_connection.call_count, 2)

    def test_disable_cancels_only_pending_auto_attempt(self):
        self.prepare_auto()
        self.conn.auto_tick()
        self.conn.mode = "window"
        with mock.patch.object(systemd, "configure_service"):
            with redirect_stdout(io.StringIO()):
                self.app.request(json.dumps(dict(id=7, action="setAutoReconnect", value=False)))
        self.conn.start_connection.assert_called_with(False, None)
        self.assertFalse(self.conn.prefs.read()["autoReconnect"])
        self.assertNotIn("attempt", self.conn.peer_retry)

    def test_disable_leaves_established_connection_up(self):
        self.prepare_auto()
        self.conn.auto_tick()
        self.inventory = objects(True)
        with mock.patch.object(systemd, "configure_service"):
            with redirect_stdout(io.StringIO()):
                self.app.request(json.dumps(dict(id=7, action="setAutoReconnect", value=False)))
        self.assertEqual(self.conn.start_connection.call_count, 1)
        self.assertTrue(self.headset.state["connected"])
        self.assertFalse(self.conn.prefs.read()["autoReconnect"])

    def test_stale_completion_preserves_new_attempt(self):
        self.prepare_auto()
        self.conn.auto_tick()
        old = self.conn.start_connection.call_args.args[-1]
        with self.conn.prefs.retry_lock() as lock:
            self.conn.dispatch_connect(lock, 8, 6)
        self.conn.finish_attempt(old, "Cancelled")
        with self.conn.prefs.retry_lock() as lock:
            self.assertGreater(self.conn.retry_state(lock)["activeUntil"], time.monotonic())

    def test_disappearing_target_does_not_switch_to_another(self):
        del self.inventory[PATH]
        self.conn.read_host()
        self.assertIsNone(self.conn.path)
        self.assertEqual(self.conn.address, ADDR)
        self.assertFalse(self.headset.state["connected"])

    def test_targets_only_bose_audio(self):
        speakers = {"properties": {"device.string": "0"}, "name": "alsa_output.speakers"}
        headphone = {"name": "bluez_output." + ADDR.replace(":", "_") + ".1", "properties": {}}
        self.assertIs(pulse.target_sink([speakers, headphone], ADDR), headphone)
        self.assertIsNone(pulse.target_sink([speakers, headphone], OTHER))

    def prepare_auto(self):
        self.conn.prefs.update(autoReconnect=True, paused=False, address=ADDR)
        self.conn.read_prefs()
        self.conn.start_connection = mock.Mock()

    def test_retry_coalesces_across_workers_then_respects_pause(self):
        self.prepare_auto()
        other = WorkerApp("daemon").headset.connection
        other.bluez.objects = lambda: self.inventory
        other.read_host()
        other.start_connection = mock.Mock()
        self.conn.auto_tick()
        self.conn.start_connection.assert_called_once_with(True, None, mock.ANY)
        other.auto_tick()
        other.start_connection.assert_not_called()
        self.conn.reset_retry()
        other.prefs.update(paused=True)
        # A stale reader must honor a manual pause before launching Connect.
        self.conn.auto_tick()
        self.assertEqual(self.conn.start_connection.call_count, 1)
        other.prefs.update(paused=False)
        other.read_prefs()
        other.auto_tick()
        other.start_connection.assert_called_once_with(True, None, mock.ANY)

    def test_inspect_never_reconnects(self):
        self.prepare_auto()
        with redirect_stdout(io.StringIO()) as out:
            self.app.run()
        self.assertTrue(json.loads(out.getvalue())["autoReconnect"])
        self.conn.start_connection.assert_not_called()

    def test_failed_service_reports_foreground_fallback(self):
        self.headset.audio.read = mock.Mock()
        self.conn.start_connection = mock.Mock()
        self.conn.mode = "window"
        with mock.patch.object(systemd, "configure_service", side_effect=RuntimeError("No user manager")):
            with redirect_stdout(io.StringIO()) as out:
                self.app.request(json.dumps(dict(action="setAutoReconnect", value=True, id=1)))
        self.assertTrue(self.conn.prefs.read()["autoReconnect"])
        self.assertFalse(self.headset.state["backgroundReconnect"])
        self.assertEqual(self.headset.state["backgroundError"], "No user manager")
        self.assertTrue(json.loads(out.getvalue().splitlines()[-1])["ok"])

    def test_manual_disconnect_pauses_until_explicit_connect(self):
        self.prepare_auto()
        self.inventory = objects(True)
        self.conn.read_host()
        self.app.request(json.dumps(dict(action="disconnect", id=12)))
        self.assertTrue(preferences.Preferences().read()["paused"])
        self.inventory = objects()
        self.conn.read_host()
        self.app.request(json.dumps(dict(action="connect", id=13)))
        self.assertFalse(preferences.Preferences().read()["paused"])
        self.assertEqual(self.conn.start_connection.call_args_list,
                         [mock.call(False, 12), mock.call(True, 13, mock.ANY)])

    def test_make_and_disable_login_service(self):
        path = preferences.CONFIG_HOME / "systemd" / "user" / systemd.SERVICE
        with mock.patch.object(systemd, "call", return_value="") as cmd:
            with mock.patch.dict(os.environ, {"XDG_DATA_HOME": self.dir.name}):
                installed = Path(self.dir.name) / "rune-headset/current/runtime/periphon-worker"
                installed.parent.mkdir(parents=True)
                installed.touch()
                systemd.configure_service(True)
                unit = path.read_text()
                self.assertIn(f'"{installed}" --reconnect', unit)
                self.assertIn("WantedBy=default.target", unit)
            systemd.configure_service(False)
            self.assertIn(mock.call("systemctl","--user","disable","--now", systemd.SERVICE, timeout=12),
                          cmd.call_args_list)

    def test_upgrade_no_opt_in_does_nothing(self):
        with mock.patch.object(systemd, "call") as cmd:
            systemd.refresh_installed_service()
            cmd.assert_not_called()

    def test_output_not_default_or_other_device(self):
        self.inventory = objects(True)
        self.conn.read_host()
        with mock.patch.object(pulse, "audio_snapshot", return_value=(None, dict(pulse.EMPTY_AUDIO))):
            with mock.patch.object(pulse, "call") as cmd:
                with redirect_stdout(io.StringIO()) as out:
                    self.app.request(json.dumps(dict(action="setMute", value=True, id=20)))
        cmd.assert_not_called()
        self.assertFalse(json.loads(out.getvalue())["ok"])

    def test_invalid_volume_does_not_change_output(self):
        self.inventory = objects(True)
        self.conn.read_host()
        audio = dict(available=True, muted=False, volume=62, codec="aac", profile="a2dp", error=None)
        with mock.patch.object(pulse, "audio_snapshot", return_value=("bluez_output.test", audio)):
            with mock.patch.object(pulse, "call") as cmd:
                with redirect_stdout(io.StringIO()) as out:
                    self.app.request(json.dumps(dict(action="setVolume", value=101, id=20)))
        cmd.assert_not_called()
        self.assertFalse(json.loads(out.getvalue())["ok"])

    def test_volume_has_target_and_readback(self):
        self.inventory = objects(True)
        self.conn.read_host()
        audio = dict(available=True, muted=False, volume=62, codec="aac", profile="a2dp", error=None)
        with mock.patch.object(pulse, "audio_snapshot", side_effect=[
                ("bluez_output.test", audio), ("bluez_output.test", dict(audio, volume=55))]) as read:
            with mock.patch.object(pulse, "call") as cmd:
                with redirect_stdout(io.StringIO()) as out:
                    self.app.request(json.dumps(dict(action="setVolume", value=55, id=20)))
        cmd.assert_called_once_with("pactl", "set-sink-volume", "bluez_output.test", "55%")
        self.assertEqual(read.call_count, 2)
        self.assertEqual(self.headset.state["audio"]["volume"], 55)
        self.assertTrue(json.loads(out.getvalue())["ok"])

    def test_mode_writes_require_live_editor_capability(self):
        self.headset.vendor = mock.Mock()
        self.headset.vendor.state = dict(controls=[], info={})
        create = json.dumps(dict(id=3, action="setVendor", key="create_mode", value="Train"))
        with redirect_stdout(io.StringIO()) as out:
            self.app.request(create)
        self.assertFalse(json.loads(out.getvalue())["ok"])
        self.headset.vendor.submit.assert_not_called()
        self.headset.vendor.state["info"]["mode_editor"] = {"free_slots": 1, "profiles": []}
        self.app.request(create)
        self.headset.vendor.submit.assert_called_once_with("create_mode", "Train", 3)
        with redirect_stdout(io.StringIO()) as out:
            self.app.request(json.dumps(dict(id=4, action="setVendor", key="update_mode", value={})))
        self.assertFalse(json.loads(out.getvalue())["ok"])


if __name__ == "__main__":
    unittest.main()
