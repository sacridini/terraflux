# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of neutral landscapes (those of every_tool.py aside)."""

import numpy as np
from every_tool import smooth


def build(t):
    # (from 0 to 1, as a neutral landscape: the cells below 0 are left without a value by nlm.binarize)
    values = t.raster("values", (smooth(1) - smooth(1).min()) / np.ptp(smooth(1)))
    noise = [t.raster(f"noise_{k}", smooth(k)) for k in (2, 3)]
    classes = t.raster("classes", 1 + (smooth(4) > 0) + (smooth(5) > 0.2) * 2, "byte")
    size = {"ROWS": 40, "COLUMNS": 50}
    return {
        "nlm_random": size, "nlm_percolation": {**size, "PROB": 0.3},
        "nlm_gaussian_field": {**size, "RANGE": 8}, "nlm_mpd": {**size, "ROUGHNESS": 0.6},
        "nlm_planar_gradient": {**size, "DIRECTION": 45}, "nlm_edge_gradient": {**size, "DIRECTION": 90},
        "nlm_distance_gradient": {**size, "ORIGIN": "10, 20, 10, 30"},
        "nlm_random_rectangular_cluster": {**size, "MINL": 4, "MAXL": 12}, "nlm_mosaic_tess": {**size, "GERMS": 15},
        "nlm_mosaic_gibbs": {**size, "GERMS": 15, "R": 4, "PATCH_CLASSES": 3}, "nlm_mosaic_field": {**size, "N": 5},
        "nlm_neigh": {**size, "P_NEIGH": 0.8, "P_EMPTY": 0.1},
        "nlm_curds": {"CURDS": "0.5, 0.3, 0.6", "STEPS": "8, 4, 2"},
        "nlm_binarize": {"INPUT_MAP": values, "BREAKS": "0.4"}, "nlm_rescale": {"INPUT_MAP": values},
        "nlm_merge": {"INPUT_PRIMARY": values, "INPUT_SECONDARY": noise, "SCALING": 0.3},
        "nlm_image": {"INPUT_CLASSES": classes},
    }
