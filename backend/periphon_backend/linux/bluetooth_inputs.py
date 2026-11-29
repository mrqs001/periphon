"""Resolve previously verified Bluetooth inputs to their current paired BlueZ records."""
import re

class BluetoothInputs:
    """Recognize inputs seen on a direct HID link, then recheck the live BlueZ record."""

    def __init__(self, saved=None):
        self.links = saved.copy() if isinstance(saved, dict) else {}
        self.records = {}

    def update_records(self, objects):
        records = {}
        for path, interfaces in objects.items():
            peer = interfaces.get("org.bluez.Device1", {})
            address = peer.get("Address", "").upper()
            if not address or not peer.get("Paired"):
                continue
            powered = objects.get(peer.get("Adapter"), {}).get("org.bluez.Adapter1", {}).get("Powered")
            record = (path, bool(peer.get("Connected")), bool(powered and not peer.get("Blocked")))
            # The same address on separate adapters cannot identify the intended link.
            records[address] = None if address in records else record
        self.records = records

    def present(self, event):
        # Registry-only metadata never leaves this process. Older snapshots with
        # an unscoped error cannot rule out a working receiver for any device.
        event = dict(event)
        uncertain = event.pop("_uncertainProviders", None)
        devices = {}
        dirty = False
        for raw in event["devices"]:
            item = dict(raw)
            address = (item.pop("bluetooth_address", None) or "").upper()
            devices[item["id"]] = item
            record = self.records.get(address)
            if (record and record[1] and item["connected"] and
                    re.fullmatch(r"(?:[0-9A-F]{2}:){5}[0-9A-F]{2}", address)):
                direct = {"address": address, "kind": item["kind"], "name": item["name"]}
                if self.links.get(item["id"]) != direct:
                    self.links[item["id"]] = direct
                    dirty = True

        targets = {}
        seen_addresses = {}
        for link in self.links.values():
            if isinstance(link, dict) and isinstance(link.get("address"), str):
                address = link["address"]
                seen_addresses[address] = seen_addresses.get(address, 0) + 1
        for device_id, link in self.links.items():
            if not isinstance(link, dict) or not all(isinstance(link.get(k), str) for k in ("address","name","kind")):
                continue
            record = self.records.get(link["address"])
            # A discovery error could hide a connected receiver copy.
            if event["error"] and (uncertain is None or device_id.partition(":")[0] in uncertain):
                continue
            if not record or seen_addresses[link["address"]] != 1:
                continue
            item = devices.get(device_id)
            if item and item["connected"]:
                continue
            if any(d["connected"] and d["kind"] == link["kind"] and d["name"] == link["name"]
                   for d in devices.values()):
                continue
            if item is None:
                item = dict(id=device_id, name=link["name"], kind=link["kind"], connected=False,
                            battery=None, transport="Bluetooth", controls=[], info={}, error=None)
                devices[device_id] = item
            if not record[1] and record[2]:
                item["transport"] = "Bluetooth"
                item["canConnect"] = True
                targets[device_id] = record[0]
        public = sorted(devices.values(), key=lambda d: (d["name"].casefold(), d["id"]))
        return dict(event, devices=public), targets, dirty
