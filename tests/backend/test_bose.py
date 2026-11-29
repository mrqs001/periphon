"""Bose BMAP protocol and profile tests with simulated hardware."""

import unittest
from unittest.mock import Mock, patch

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "backend"))
from periphon_backend.providers.bose import modes as bose_modes, protocol as bose


PREF = {
    bose.BATTERY: bytes.fromhex("28ffff00"),
    bose.MODE: b"\x00",
    bose.AUDIO: bytes.fromhex("0000000001"),
    bose.MULTIPOINT: b"\x07",
    bose.AUTO_PAUSE: b"\x01",
    bose.AUTO_ANSWER: b"\x01",
    bose.PROMPTS: bytes.fromhex("41000081020000"),
    bose.SHORTCUT: bytes.fromhex("80090e0009400200000000"),
    bose.SIDETONE: bytes.fromhex("01020f"),
    bose.FAVORITES: bytes.fromhex("0b0003"),
}


def by_id(controls):
    return {c["id"]: c for c in controls}


def mode_record(slot, name, configured, sound=b"\0\0\0\0\1"):
    raw = bytearray(48)
    raw[:6] = bytes([slot, 0, 0, int(slot >= 4), int(configured), 0])
    raw[6:38] = name.encode().ljust(32, b"\0")
    raw[42:45] = sound[:3]
    raw[46:48] = sound[3:]
    return bytes(raw)


def catalogue():
    return {i: mode_record(i, bose.PRESETS.get(i, "None"), False) for i in range(11)}


class Reports(unittest.TestCase):
    def test_observed_gen_two_capabilities(self):
        controls = by_id(bose.settings(PREF, bose.PRESETS))
        self.assertEqual([1, 14, 16, 19], [x["value"] for x in controls["shortcut"]["options"]])
        self.assertEqual(2, controls["self_voice"]["value"])
        self.assertEqual(10, controls["noise_level"]["value"])
        self.assertTrue(controls["favorite_1"]["value"])
        self.assertFalse(controls["favorite_2"]["value"])
        self.assertNotIn("standby", controls)
        self.assertNotIn("remember_mode", controls)

    def test_unknown_layouts_and_overridden_controls(self):
        raw = dict(PREF)
        raw[bose.AUDIO] = bytes.fromhex("0000000101")
        raw[bose.SHORTCUT] = bytes.fromhex("80090e0009400200004000")
        raw[bose.SIDETONE] = b"\0"
        raw[bose.AUTO_PAUSE] = b"\xfe"
        raw[bose.FAVORITES] = b"\x05\x00\x03"
        raw[bose.MULTIPOINT] = b"\x00"
        controls = by_id(bose.settings(raw, bose.PRESETS))
        for key in ["noise_level", "shortcut", "self_voice", "auto_pause", "favorite_0", "multipoint"]:
            self.assertNotIn(key, controls)

    def test_compound_writes_preserve_other_values(self):
        self.assertEqual(bytes.fromhex("0400020101"),
                         bose.write_payload("noise_level", 6, bytes.fromhex("0900020101"))[1])
        self.assertEqual(bytes.fromhex("0b040b"),
                         bose.write_payload("favorite_3", True, bytes.fromhex("0b0403"))[1])
        self.assertEqual(bytes.fromhex("2101"),
                         bose.write_payload("voice_prompts", True, bytes.fromhex("41000081020001"))[1])
        self.assertEqual(bytes.fromhex("0101"),
                         bose.write_payload("battery_prompt", True, PREF[bose.PROMPTS])[1])
        self.assertEqual(bytes.fromhex("0b0002"),
                         bose.write_payload("favorite_0", False, PREF[bose.FAVORITES])[1])

    def test_source_name_read_is_bounded_and_checks_identity(self):
        addresses = [bytes([i]) * 6 for i in range(1, 4)]
        records = {
            addresses[0]: addresses[0] + b"\x03\x01\x01Laptop\0",
            addresses[1]: addresses[1] + b"\x01\x02\x03Phone\0",
            addresses[2]: addresses[0] + b"\x00\x01\x03Stale",
        }
        channel = Mock()
        channel.exchange.side_effect = lambda _, op, address: records[address]
        self.assertEqual(dict(zip(addresses[:2], ["Laptop", "Phone"])),
                         bose.source_names(channel, b"\x03" + b"".join(addresses)))
        self.assertEqual({}, bose.source_names(channel, bytes(43)))
        self.assertEqual(3, channel.exchange.call_count)


class Session(unittest.TestCase):
    def setUp(self):
        self.raw = dict(PREF)
        self.raw[bose.ACTIVE_SOURCE] = bytes.fromhex("000f02")
        self.session = bose.BoseSession("11:22:33:44:55:66")
        self.channel = self.session.channel = Mock()
        self.channel.modes.return_value = catalogue()
        self.writes = []
        self.channel.exchange.side_effect = self.exchange
        self.apply = True

    def exchange(self, addr, op=bose.GET, payload=b""):
        if addr not in self.raw:
            raise bose.Rejected(4)
        if op == bose.GET:
            return self.raw[addr]
        self.writes.append((addr, op, bytes(payload)))
        if self.apply:
            self.raw[addr] = bytes(payload)
        return bytes(payload)

    def test_fresh_compound_write_and_independent_readback(self):
        original = self.session.snapshot()
        self.assertEqual(original["info"]["source"], "AUX")
        self.assertEqual(original["info"]["active_sense"], "Off")
        self.raw[bose.AUDIO] = bytes.fromhex("0600000001")  # external edit
        result = self.session.set_control("spatial", 2)
        self.assertEqual((bose.AUDIO, bose.SETGET, bytes.fromhex("0600020001")), self.writes[0])
        self.assertEqual(2, by_id(result["controls"])["spatial"]["value"])

    def test_refused_and_mismatched_writes_are_not_successful(self):
        self.session.snapshot()
        self.apply = False
        with self.assertRaisesRegex(OSError, "did not confirm"):
            self.session.set_control("spatial", 2)
        with self.assertRaisesRegex(ValueError, "Choose a value"):
            self.session.set_control("shortcut", 3)
        with self.assertRaisesRegex(ValueError, "Choose a value"):
            self.session.set_control("auto_pause", 1)
        self.assertEqual(len(self.writes), 1)

    def test_rejection_is_final_and_suppressed(self):
        self.session.snapshot()
        original = self.channel.exchange.side_effect
        def refuse(addr, op=bose.GET, payload=b""):
            if op != bose.GET:
                self.writes.append((addr, op, bytes(payload)))
                raise bose.Rejected(5)
            return original(addr)
        self.channel.exchange.side_effect = refuse
        with self.assertRaises(bose.Rejected):
            self.session.set_control("multipoint", False)
        self.assertEqual(1, len(self.writes))
        self.assertNotIn("multipoint", by_id(self.session.snapshot()["controls"]))

    def test_add_then_update_only_selected_custom_slot(self):
        records = self.channel.modes.return_value
        def accept(addr, op, payload):
            self.assertEqual((bose.MODE_DETAIL, bose.SETGET), (addr, op))
            slot = payload[0]
            report = bytearray(mode_record(slot, payload[3:35].strip(b"\0").decode(), True, payload[35:]))
            report[:3] = payload[:3]
            records[slot] = bytes(report)
            yield addr, bose.STATUS, records[slot]
        self.channel.frames.side_effect = accept
        created = self.session.set_control("create_mode", "Commute")
        edit = created["info"]["mode_editor"]
        self.assertEqual(6, edit["free_slots"])
        profile = edit["profiles"][0]
        self.assertEqual((4, "Commute"), (profile["slot"], profile["name"]))
        self.assertNotIn("Commute", edit["suggested_names"])
        self.raw[bose.AUDIO] = bytes.fromhex("0500020001")
        saved = self.session.set_control("update_mode", profile)
        self.assertEqual(self.raw[bose.AUDIO], bose_modes.saved_sound(records[4]))
        self.assertNotEqual(profile["revision"], saved["info"]["mode_editor"]["profiles"][0]["revision"])
        with self.assertRaisesRegex(ValueError, "changed"):
            self.session.set_control("update_mode", profile)
        with self.assertRaisesRegex(ValueError, "already has"):
            self.session.set_control("create_mode", "Commute")
        self.assertEqual(2, self.channel.frames.call_count)

    def test_invalid_or_uncertain_profile_never_rewrites_a_preset(self):
        records = self.channel.modes.return_value
        with self.assertRaises(ValueError):
            self.session.set_control("update_mode", dict(slot=1, name="Aware", revision=""))
        for blocked in ("None", "", "A" * 32):
            with self.assertRaises(ValueError):
                self.session.set_control("create_mode", blocked)
        del records[10]
        self.assertNotIn("mode_editor", self.session.snapshot()["info"])
        with self.assertRaisesRegex(ValueError, "catalogue"):
            self.session.set_control("create_mode", "Gym")
        self.channel.frames.assert_not_called()

    def test_echo_cannot_confirm_unchanged_catalogue(self):
        self.channel.frames.return_value = iter([(bose.MODE_DETAIL, bose.STATUS, b"\x04")])
        with self.assertRaisesRegex(OSError, "did not confirm"):
            self.session.set_control("create_mode", "Gym")


class Transport(unittest.TestCase):
    def test_split_frame_and_unrelated_notification(self):
        channel = object.__new__(bose.Channel)
        channel.stream, channel.buffer = Mock(), bytearray()
        channel.stream.recv.side_effect = [bytes.fromhex("0109030180000503"),
                                           bytes.fromhex("03313032")]
        with patch("periphon_backend.providers.bose.protocol.select.select", return_value=([], [], [])):
            self.assertEqual(b"102", channel.exchange(bose.FIRMWARE))
        channel.stream.sendall.assert_called_once_with(bytes.fromhex("00050100"))


if __name__ == "__main__":
    unittest.main()
