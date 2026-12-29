# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of landscapes, restoration, carbon and statistics."""

import os

import numpy as np
from every_tool import N, c, r, smooth


def build(t):
    habitat = smooth(1) + 0.5 * smooth(2) > 0.1
    land = t.raster("land", np.where(habitat, 2, 1), "byte")
    cover = t.raster("cover", np.round(50 + 80 * smooth(3)).clip(0, 100))
    roads = t.raster("roads", np.where((c == 30) | (r == 45), 1, 0), "byte")
    gauges = t.layer("Point", [(t.point(int(x), int(y)), [float(smooth(4)[int(y), int(x)])])
                               for x, y in np.random.default_rng(11).integers(2, 58, (40, 2))], "&field=rain:double")
    like = t.raster("like", np.ones((N, N)))
    # the shares of three classes, which add up to 1
    forest = (0.5 + smooth(5)).clip(0, 1)
    savanna = (0.3 + smooth(6)).clip(0, 1) * (1 - forest)
    shares = [t.raster("forest", forest), t.raster("savanna", savanna), t.raster("farm", 1 - forest - savanna)]
    for folder in ("past", "regions"):
        os.makedirs(t.folder / folder)
    past = [t.raster("forest", (forest + 0.3).clip(0, 1), folder="past"),
            t.raster("savanna", savanna * 0.3, folder="past")]
    regions = t.raster("regions", 1 + (c > 30) + 2 * (r > 30), "byte")
    shares_of_regions = [t.raster("forest", np.where(c > 30, 0.7, 0.3), folder="regions"),
                         t.raster("savanna", np.where(c > 30, 0.3, 0.7), folder="regions")]
    footprint = t.raster("footprint", (6 + 8 * smooth(7)).clip(0, 50))
    reduction = t.raster("reduction", np.full((N, N), 3.0))
    distance = t.raster("distance", 100.0 * (c + 1))
    lost = t.raster("lost", (c < 12) & (smooth(8) > 0), "byte")
    return {
        "distance_proximity": {"INPUT_RASTER": roads, "VALUES": "1", "MAX_DISTANCE": 2500},
        "distance_objects_proximity": {"INPUT_MAP": land, "FOREGROUND": "2", "MIN_AREA": 10, "PROX_MAX": 6},
        "fragmentation_gray_convolution": {"INPUT_MAP": cover},
        "landscape_mspa_tiled": {"INPUT_MAP": land, "FOREGROUND": "2", "TILE_SIZE": 40, "OVERLAP": 10},
        "networks_conefor": {"INPUT_MAP": lambda done: done["landscape_mspa_tiled"]["OUTPUT_MAP"]},
        "stats_idw": {"INPUT_POINTS": gauges, "INPUT_LIKE": like, "FIELD": "rain", "NMAX": 8},
        "restoration_status": {"INPUT_MAP": land},
        "restoration_intactness_gradient": {"INPUT_FOOTPRINT": footprint, "INPUT_REDUCTION": reduction},
        "restoration_original_vegetation": {"INPUT_LAND_COVER": shares, "INPUT_PAST": past,
                                            "INPUT_ECOREGIONS": shares_of_regions, "NATURAL": "forest, savanna",
                                            "ANTHROPIC": "farm"},
        "restoration_ecosystem_areas": {"INPUT_LAND_COVER": shares, "INPUT_ECOREGIONS": regions,
                                        "NATURAL": "forest, savanna", "ANTHROPIC": "farm"},
        "restoration_ecosystem_targets": {
            "INPUT_TABLE": lambda done: done["restoration_ecosystem_areas"]["OUTPUT_TABLE"], "TARGET": 3},
        "redd_nrt": {"INPUT_DISTANCE": distance, "INPUT_DEFORESTATION": lost},
    }
