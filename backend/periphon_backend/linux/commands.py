"""Bounded system command execution."""
import os
from pathlib import Path
import sys
import subprocess

def call(*args, timeout=3):
    env = {**os.environ, "LC_ALL": "C"}
    if args[0] == "systemctl" and getattr(sys, "frozen", False):
        args = (str(Path(sys._MEIPASS) / "bin/systemctl"), *args[1:])
    result = subprocess.run(args, capture_output=True, text=True, timeout=timeout,
                            env=env)
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or f"{args[0]} exited with status {result.returncode}")
    return result.stdout.strip()
