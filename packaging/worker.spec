from importlib.metadata import distribution
from pathlib import Path
import shutil

root = Path(SPECPATH).parent
driver = distribution("solaar")
license_files = [(str(driver.locate_file(f)), "licenses/Solaar") for f in driver.files if "licenses" in f.parts]
if not license_files:
    raise RuntimeError("Driver license is missing")
clients = []
for name in ("pactl", "busctl", "systemctl"):
    path = shutil.which(name)
    if not path:
        raise RuntimeError(f"The bundle builder needs {name}")
    clients.append((path, "bin"))
a = Analysis([str(root / "backend/worker.py")], pathex=[str(root / "backend")],
             binaries=clients, datas=license_files + [(str(driver.locate_file("solaar/" + name)), "solaar")
                                               for name in ("commit", "version")],
             hiddenimports=["gi.repository.GLib", "gi.repository.Gio", "gi.repository.Gdk",
                            "gi.repository.GLibUnix", "hidapi.udev_impl", "ctypes.util"],
             excludes=["solaar.ui", "solaar.cli", "gi.repository.Gtk", "tkinter", "pytest"],
             hooksconfig={"gi":{"icons":[],"themes":[],"languages":[],"module-versions":{"Gdk":"3.0"}}})
# The service does not read desktop preferences. Do not distribute the
# builder's installed applications' schemas.
a.datas = [row for row in a.datas if not row[0].startswith(("share/glib-2.0/schemas/", "share/mime/"))]
pyz = PYZ(a.pure)
exe = EXE(pyz, a.scripts, [], exclude_binaries=True, name="periphon-worker", console=True)
bundle = COLLECT(exe, a.binaries, a.datas, name="runtime")
