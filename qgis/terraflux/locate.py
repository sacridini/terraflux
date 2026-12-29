# SPDX-License-Identifier: GPL-3.0-or-later
"""Finds the Terraflux installed on this computer and the folder of its QGIS tools (no QGIS needed here)."""

import os
import shutil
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


def tools_of(program: Path):
    """The folder of the QGIS tools that come with a program, or None."""
    here = program.resolve().parent
    for folder in (here / "qgis", here.parent / "Resources" / "qgis", here.parent / "share" / "terraflux" / "qgis"):
        if (folder / PACKAGE / "__init__.py").is_file():
            return folder
    return None


def find(chosen: str = ""):
    """The Terraflux to use: the one chosen in the settings, TERRAFLUX_EXE, the installers' places, then the PATH.
    TERRAFLUX_QGIS_TOOLS names another folder of tools (for development). None without a Terraflux."""
    given = [Path(p) for p in (chosen, os.environ.get("TERRAFLUX_EXE", "")) if p]
    on_path = shutil.which("terraflux")
    program = next((p for p in [*given, *_places(), *([Path(on_path)] if on_path else [])] if p.is_file()), None)
    if program is None:
        return None
    other = os.environ.get("TERRAFLUX_QGIS_TOOLS")
    return Found(program, Path(other) if other else tools_of(program))
