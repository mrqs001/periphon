"""Session access to the BlueZ object manager."""
from gi.repository import GLib, Gio

DEVICE = "org.bluez.Device1"
ADAPTER = "org.bluez.Adapter1"
BATTERY = "org.bluez.Battery1"
MANAGER = "org.freedesktop.DBus.ObjectManager"


class BlueZ:
    def __init__(self, changed=None):
        self.changed = changed
        self.connection = None
        self.latest = {}

    def objects(self):
        self.latest = {}
        if self.connection is None or self.connection.is_closed():
            self.connection = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)
            if self.changed:
                for interface, member, arg0 in (
                        (MANAGER, "InterfacesAdded", None), (MANAGER, "InterfacesRemoved", None),
                        ("org.freedesktop.DBus.Properties", "PropertiesChanged", DEVICE),
                        ("org.freedesktop.DBus.Properties", "PropertiesChanged", BATTERY),
                        ("org.freedesktop.DBus.Properties", "PropertiesChanged", ADAPTER)):
                    self.connection.signal_subscribe("org.bluez", interface, member, None, arg0,
                        Gio.DBusSignalFlags.NONE, self.changed, None)
        result = self.connection.call_sync("org.bluez", "/", MANAGER, "GetManagedObjects", None,
                                   None, Gio.DBusCallFlags.NONE, 2500, None)
        self.latest = result.unpack()[0]
        return self.latest
