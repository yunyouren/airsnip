# SPDX-License-Identifier: GPL-3.0-only
"""Compatibility entry for shortcuts created by the earlier local build."""
from pathlib import Path
import subprocess


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1]
    subprocess.Popen([str(root / "AirSnip-OCR.exe"), "--history"], cwd=root)
