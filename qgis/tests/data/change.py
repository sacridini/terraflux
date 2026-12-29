# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of more change, metrics of tables and validation."""

import numpy as np
from every_tool import c, r, smooth


def build(t):
    forest = [smooth(1) + 0.5 * smooth(2) > cut for cut in (-0.5, -0.1, 0.3)]
    land = [np.where(f, 1, np.where(smooth(3) > 0.9, 3, 2)) for f in forest]
    lulc = [t.raster(f"land_{y}", v, "byte") for y, v in zip((2000, 2010, 2020), land)]
    regions = t.raster("regions", 1 + (r > 30) * 2 + (c > 30), "byte")
    matrix = t.table("matrix", ["class", "1", "2", "3"], [[1, 40, 5, 1], [2, 4, 30, 2], [3, 0, 3, 15]])
    population = t.table("population", ["category", "size"], [[1, 2000], [2, 1200], [3, 400]])
    # eight landscapes, their metrics related and not
    rng = np.random.default_rng(2)
    base = rng.uniform(1, 10, 8)
    metrics = t.table("metrics", ["zone", "pland", "np", "ed", "shape"],
                      [[k + 1, float(base[k] * 5), float(20 - base[k]), float(rng.uniform(1, 9)),
                        float(1 + base[k] / 10)] for k in range(8)])
    before_after = {"INPUT_BEFORE": lulc[0], "INPUT_AFTER": lulc[2]}
    # a patch lost and another gained, both wider than an edge
    old, new = land[0].copy(), land[0].copy()
    old[5:20, 5:20], new[5:20, 5:20] = 1, 2
    old[35:50, 35:50], new[35:50, 35:50] = 2, 1
    patches = {"INPUT_BEFORE": t.raster("patches_before", old, "byte"),
               "INPUT_AFTER": t.raster("patches_after", new, "byte")}
    pair = {"INPUT_REFERENCE": lulc[1], "INPUT_SIMULATED": lulc[2]}
    return {
        "change_count": {"INPUT_MAPS": lulc}, "change_suggest": {"INPUT_MAPS": lulc},
        "change_memberships": {"INPUT_MAP": lulc[1], "FACTOR": 5},
        "change_morphological": {**patches, "FOREGROUND": "1"},
        "change_mosaic": {**before_after, "AGRICULTURE": "2", "NATURAL": "1", "DEVELOPED": "3", "WINDOW": 9},
        "change_resolutions": {"INPUT_COMP": lulc[0], "INPUT_REF": lulc[2], "INPUT_POPULATION": population},
        "change_sample_to_population": {"INPUT_MATRIX": matrix, "INPUT_POPULATION": population},
        "metrics_correlation": {"INPUT_TABLE": metrics}, "metrics_pca": {"INPUT_TABLE": metrics, "COMPONENTS": 2},
        "metrics_nmf": {"INPUT_TABLE": metrics, "FACTORS": 2}, "metrics_clustergram": {"INPUT_TABLE": metrics, "K_MAX": 4},
        "validate_agreement": {"INPUT_START": lulc[0], "INPUT_OBSERVED": lulc[1], "INPUT_SIMULATED": lulc[2]},
        "validate_error_budget": pair, "validate_futures": {**pair, "INPUT_ORIGINAL": lulc[0]},
        "validate_futures_grid": {**pair, "INPUT_ORIGINAL": lulc[0], "SIZE": 20},
        "validate_futures_regions": {**pair, "INPUT_ORIGINAL": lulc[0], "INPUT_REGIONS": regions},
    }
