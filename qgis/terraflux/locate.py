# SPDX-License-Identifier: GPL-3.0-or-later
"""Finds the Terraflux installed on this computer and the folder of its QGIS tools (no QGIS needed here)."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import NamedTuple

PACKAGE = "terraflux_processing"


class Found(NamedTuple):
    program: Path
    tools: "Path | None"    # the folder that holds the package of the tools; None: a Terraflux without them


def _places():
    """Where the installers put the program, the most likely first."""
    if sys.platform == "win32":
        for var, sub in (("LOCALAPPDATA", "Programs/Terraflux"), ("ProgramFiles", "Terraflux")):
            if os.environ.get(var):
                yield Path(os.environ[var]) / sub / "terraflux.exe"
    elif sys.platform == "darwin":
        for base in (Path("/Applications"), Path.home() / "Applications"):
            yield base / "Terraflux.app" / "Contents" / "MacOS" / "terraflux"
    else:
        for base in (Path.home() / ".local", Path("/usr/local"), Path("/usr"), Path("/opt/terraflux")):
            yield base / "bin" / "terraflux"


def _told():
    """The Terraflux that put this plugin here (`terraflux qgis install` writes its path beside this file)."""
    try:
        return (Path(__file__).parent / "program.txt").read_text(encoding="utf-8").strip()
    except OSError:
        return ""


def tools_of(program: Path):
    """The folder of the QGIS tools that come with a program, or None."""
    here = program.resolve().parent
    for folder in (here / "qgis", here.parent / "Resources" / "qgis", here.parent / "share" / "terraflux" / "qgis"):
        if (folder / PACKAGE / "__init__.py").is_file():
            return folder
    return None


def find(chosen: str = ""):
    """The Terraflux to use: the one chosen in the settings, TERRAFLUX_EXE, the one that put the plugin here, the
    installers' places, then the PATH.
    TERRAFLUX_QGIS_TOOLS names another folder of tools (for development). None without a Terraflux."""
    given = [Path(p) for p in (chosen, os.environ.get("TERRAFLUX_EXE", ""), _told()) if p]
    on_path = shutil.which("terraflux")
    program = next((p for p in [*given, *_places(), *([Path(on_path)] if on_path else [])] if p.is_file()), None)
    if program is None:
        return None
    other = os.environ.get("TERRAFLUX_QGIS_TOOLS")
    return Found(program, Path(other) if other else tools_of(program))


def repair(program: Path):
    """`terraflux qgis repair`: what it checked, a dict each (what, state, why). ValueError when the program does not
    know the command (an older Terraflux)."""
    r = subprocess.run([str(program), "qgis", "repair", "--json"], stdin=subprocess.DEVNULL, capture_output=True,
                       timeout=60, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0), check=False)
    try:
        return json.loads(r.stdout.decode("utf-8"))
    except ValueError:
        said = r.stderr.decode("utf-8", "replace").strip().splitlines()
        raise ValueError(said[0] if said else "it said nothing.") from None
