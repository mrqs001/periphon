"""Exercise the release installer without changing the user's installation."""
import os
from pathlib import Path
import runpy
import shutil
import subprocess
from tempfile import TemporaryDirectory
import time
import unittest

try:
    from gi.repository.GioUnix import DesktopAppInfo
except ImportError:
    from gi.repository.Gio import DesktopAppInfo

PROJECT = Path(__file__).resolve().parents[2]


class InstallTest(unittest.TestCase):
    def test_launch_and_repeat_upgrade(self):
        with TemporaryDirectory() as tmp:
            test = Path(tmp)
            src = test / "source"
            src.mkdir()
            app_started = test / "started"
            bundle = runpy.run_path(str(PROJECT / "install"))["runtime_files"](PROJECT)
            for item in bundle:
                if item != "periphon":
                    (src / item).parent.mkdir(parents=True, exist_ok=True)
                    (src / item).write_text("test fixture")
            executable = src / "target/release/periphon"
            executable.parent.mkdir(parents=True)
            executable.write_text(
                '#!/usr/bin/python3\nfrom pathlib import Path\nimport sys\n'
                f'Path({str(app_started)!r}).write_text(repr(sys.argv[1:]))\n'
            )
            executable.chmod(0o755)
            shutil.copy2(PROJECT / "install", src / "install")

            data = test / 'Data "with" $shell = \\characters and 100% `ticks`'
            config = test / "config"
            env = {**os.environ, "XDG_DATA_HOME": str(data), "XDG_CONFIG_HOME": str(config)}
            env.pop("CARGO_TARGET_DIR", None)
            def install(*args):
                subprocess.run([src / "install", *args], env=env, capture_output=True, check=True)

            install()
            install()
            root = data / "rune-headset"
            old = (root / "current").resolve()
            self.assertEqual([old], list((root / "versions").iterdir()))
            for item in bundle:
                source = executable if item == "periphon" else src / item
                self.assertEqual((old / item).read_bytes(), source.read_bytes())
            self.assertEqual((old / "quietcoil").resolve(), old / "periphon")
            self.assertEqual((old / "headset").resolve(), old / "periphon")
            self.assertEqual((old / "headset.svg").resolve(), old / "assets/periphon.svg")
            external_target = test / "external target"
            executable.parent.parent.rename(external_target)
            env["CARGO_TARGET_DIR"] = str(external_target)
            (src / "backend/worker.py").write_text("next version")
            install()
            current = (root / "current").resolve()
            self.assertNotEqual(current, old)
            self.assertEqual((old / "backend/worker.py").read_text(), "test fixture")
            self.assertEqual((current / "backend/worker.py").read_text(), "next version")
            self.assertFalse(config.exists())
            # A new provider module is picked up without editing the installer.
            example = Path("backend/periphon_backend/providers/example/driver.py")
            (src / example).parent.mkdir(parents=True)
            (src / example).write_text("fixture provider")
            install()
            self.assertEqual((root / "current" / example).read_text(), "fixture provider")

            entry = data / "applications/io.github.headset.Control.desktop"
            def launch(desktop, arguments):
                app_started.unlink(missing_ok=True)
                subprocess.run(["desktop-file-validate", desktop], check=True)
                app = DesktopAppInfo.new_from_filename(str(desktop))
                self.assertTrue(app.launch([], None))
                for _ in range(40):
                    if app_started.exists() and app_started.read_text() == repr(arguments):
                        return
                    time.sleep(0.025)
                self.fail(f"Launcher {desktop.name} did not pass {arguments}")

            install("--autostart")
            auto = config / "autostart" / entry.name
            install("--autostart")
            launch(entry, [])
            launch(auto, ["--tray"])
            auto.write_text(auto.read_text() + "Hidden=true\n")
            install()
            self.assertTrue(auto.read_text().endswith("Hidden=true\n"))


if __name__ == "__main__":
    unittest.main()
