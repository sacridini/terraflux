# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of maps, cell by cell and in windows."""

from every_tool import smooth


def build(t):
    a, b = t.raster("a", smooth(1)), t.raster("b", smooth(2))
    return {
        "raster_calc": {"INPUT_A": a, "INPUT_B": b, "EXPRESSION": "a * 2 if b > 0 else b"},
    }
