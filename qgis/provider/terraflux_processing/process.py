# SPDX-License-Identifier: GPL-3.0-or-later
"""Runs terraflux in another process: its messages as they come, stopped when asked (no QGIS needed here)."""

import os
import queue
import re
import subprocess
import sys
import threading
from pathlib import Path

STEP = re.compile(r"^\s*(\S+): step (\d+)/(\d+)")
# QGIS's own libraries, data and Python: Terraflux brings its GDAL and PROJ, another version of them
_QGIS_VARIABLES = ("GDAL_", "PROJ_", "OSGEO4W_", "QGIS_", "QT_", "PYTHON", "GEOTIFF_CSV", "SSL_CERT_FILE", "O4W_QT_")
_QGIS_PATHS = ("qgis", "osgeo4w")


class Cancelled(Exception):
    pass


class Failed(Exception):
    pass


def environment():
    """The environment without what QGIS sets for itself."""
    keep = {k: v for k, v in os.environ.items() if not k.upper().startswith(_QGIS_VARIABLES)}
    if sys.platform == "win32":
        path = [p for p in os.environ.get("PATH", "").split(os.pathsep)
                if p and not any(q in p.lower() for q in _QGIS_PATHS)]
        keep = {k: v for k, v in keep.items() if k.upper() != "PATH"}
        keep["PATH"] = os.pathsep.join(path)
    return keep


def run(program, args, folder, cancelled, say):
    """`terraflux <args>` in `folder`. `cancelled()` is asked ten times a second; `say(kind, text, share)` gets every
    line: kind "warning", "step" (share: 0 to 1) or "info". Raises Cancelled, or Failed with what terraflux said."""
    p = subprocess.Popen([str(program), *map(str, args)], cwd=str(Path(folder)), env=environment(),
                         stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                         encoding="utf-8", errors="replace", creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    lines = queue.Queue()

    def read():
        for line in p.stdout:
            lines.put(line.rstrip())
        lines.put(None)

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    said = []
    try:
        while True:
            if cancelled():
                raise Cancelled
            try:
                line = lines.get(timeout=0.1)
            except queue.Empty:
                continue
            if line is None:
                break
            if not line:
                continue
            said.append(line)
            step = STEP.match(line)
            if step:
                say("step", line.strip(), int(step[2]) / max(int(step[3]), 1))
            elif line.lstrip().startswith("warning: "):
                say("warning", line.strip()[len("warning: "):], None)
            else:
                say("info", line, None)
        if p.wait() != 0:
            raise Failed("\n".join(said[-20:]) or f"terraflux ended with code {p.returncode}")
    finally:
        if p.poll() is None:    # only the process opened here
            p.kill()
            p.wait()
        reader.join(5)
        p.stdout.close()
