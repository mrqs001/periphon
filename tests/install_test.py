"""Exercise the release installer without changing the user's installation."""
import os
from pathlib import Path
import runpy
import shutil
import subprocess
from tempfile import TemporaryDirectory
import time
import unittest

from gi.repository import GioUnix

PROJECT = Path(__file__).resolve().parents[1]


class InstallTest(unittest.TestCase):
    def test_launch_and_repeat_upgrade(self):
        with TemporaryDirectory() as tmp:
            test = Path(tmp)
            src = test / "source"
            (src / "workers").mkdir(parents=True)
            app_started = test / "started"
            bundle = runpy.run_path(str(PROJECT / "install"))["BUNDLE"]
            for item in bundle:
                if item != "quietcoil":
                    (src / item).write_text("test fixture")
            executable = src / "target/release/quietcoil"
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
                source = executable if item == "quietcoil" else src / item
                self.assertEqual((old / item).read_bytes(), source.read_bytes())
            self.assertEqual((old / "headset").resolve(), old / "quietcoil")
            self.assertEqual((old / "headset.svg").resolve(), old / "quietcoil.svg")
            external_target = test / "external target"
            executable.parent.parent.rename(external_target)
            env["CARGO_TARGET_DIR"] = str(external_target)
            (src / "workers/bose_modes.py").write_text("next version")
            install()
            current = (root / "current").resolve()
            self.assertNotEqual(current, old)
            self.assertEqual((old / "workers/bose_modes.py").read_text(), "test fixture")
            self.assertEqual((current / "workers/bose_modes.py").read_text(), "next version")
            self.assertFalse(config.exists())

            entry = data / "applications/io.github.headset.Control.desktop"
            def launch(desktop, arguments):
                app_started.unlink(missing_ok=True)
                subprocess.run(["desktop-file-validate", desktop], check=True)
                app = GioUnix.DesktopAppInfo.new_from_filename(str(desktop))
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
