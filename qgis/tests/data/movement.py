# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of animal movement that every_tool.py lacks."""

from every_tool import np


def build(t):
    tracks = t.layer("Point", [(t.point(float(10 + k / 5), float(20 + np.sin(k))), ["ana", f"2024-05-01T{k:02}:00:00"])
                               for k in range(20)], "&field=track:string&field=timestamp:datetime")
    return {
        "move_aeqd_crs": {"INPUT_TRACKS": tracks},
    }
