# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of surfaces and rivers."""

import numpy as np
from every_tool import c, r, smooth


def build(t):
    # a valley that falls to the south, with hills
    dem = t.raster("dem", 600.0 - 3 * r + 4 * np.abs(c - 30) + 6 * smooth(4))
    links = t.table("links", ["link", "downstream", "length"], [[1, 3, 500.0], [2, 3, 700.0], [3, 5, 400.0],
                                                                  [4, 5, 900.0], [5, 0, 300.0]])
    return {
        "surface_terrain": {"INPUT_MAP": dem},
        "surface_hli": {"INPUT_DEM": dem, "LATITUDE": -22},
        "surface_tpi": {"INPUT_MAP": dem, "SCALE": 5},
        "surface_tri": {"INPUT_MAP": dem},
        "surface_spherical_sd": {"INPUT_MAP": dem},
        "surface_trasp": {"INPUT_MAP": dem},
        "surface_peaks": {"INPUT_MAP": dem},
        "surface_bearing": {"INPUT_MAP": dem},
        "surface_aacf": {"INPUT_MAP": dem},
        "hydro_flow_direction": {"INPUT_DEM": dem},
        "hydro_centrality": {"INPUT_LINKS": links},
    }
