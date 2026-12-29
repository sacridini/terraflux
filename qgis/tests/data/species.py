# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of species distribution: a species that likes warm and wet places."""

import numpy as np
from every_tool import N, c, r, smooth


def build(t):
    rng = np.random.default_rng(5)
    warm, wet, slope = smooth(1), smooth(2), smooth(3)
    (t.folder / "later").mkdir()
    (t.folder / "before").mkdir()
    # (a fourth map that repeats the first: what the choice of predictors leaves out)
    env = [t.raster("warm", warm), t.raster("wet", wet), t.raster("slope", slope),
           t.raster("warm_again", 2 * warm + 0.05 * smooth(4))]
    later = [t.raster("warm", warm + 1.5, folder="later"), t.raster("wet", wet, folder="later"),
             t.raster("slope", slope, folder="later"), t.raster("warm_again", 2 * warm + 3, folder="later")]
    suited = 1 / (1 + np.exp(-(2 * warm + 1.5 * wet)))
    suitability = t.raster("suitability", suited)
    rows, cols = np.nonzero(rng.random((N, N)) < suited**3 * 0.12)
    presences = t.layer("Point", [(t.point(int(x), int(y)), ["A b", int(k % 3 + 1)])
                                  for k, (y, x) in enumerate(zip(rows, cols))],
                        "&field=species:string&field=visits:integer")
    around = t.layer("Point", [(t.point(int(x), int(y)), []) for x, y in rng.integers(0, N, (300, 2))])
    both = t.layer("Point", [(t.point(int(x), int(y)), [1]) for y, x in zip(rows, cols)]
                   + [(t.point(int(x), int(y)), [0]) for x, y in rng.integers(0, N, (200, 2))], "&field=presence:integer")
    regions = t.layer("Polygon", [(t.box(0, 0, 30, N), []), (t.box(30, 0, N, N), [])])
    half = t.layer("Polygon", [(t.box(0, 0, 45, N), [])])
    records = {"INPUT_OCCURRENCES": presences}
    folds = {"INPUT_RECORDS": both, "PRESENCE": "presence"}
    shares = [t.raster(n, a) for n, a in (("forest", np.clip(suited, 0, 1)), ("grass", 0.5 * (1 - suited)))]
    before = [t.raster(n, a, folder="before") for n, a in (("forest", np.full((N, N), 0.8)), ("grass", np.full((N, N), 0.2)))]
    return {
        # (without the sea: Natural Earth's land is downloaded)
        "sdm_clean_occurrences": {**records, "SPECIES": "species", "SEAS": False, "DUPLICATES": True},
        "sdm_reference_data": {"NAME": "institutions"},
        "sdm_thin": {**records, "DISTANCE": 300},
        "sdm_one_per_cell": {**records, "INPUT_RASTER": env[0]},
        "sdm_accessible_area": {**records, "INPUT_REGIONS": regions, "INPUT_WITHIN": half, "DISTANCE": 500},
        "sdm_background": {"INPUT_ENV": env, **records, "INPUT_AREA": half, "N": 100,
                           "INPUT_BIAS": lambda done: done["sdm_bias_surface"]["OUTPUT_BIAS"]},
        "sdm_bias_surface": {**records, "INPUT_ENV": env[:1], "WEIGHTS": "visits", "RESCALE": "0.05, 0.95"},
        "sdm_vif": {"INPUT_ENV": env, "INPUT_AREA": half},
        "sdm_select_predictors": {"INPUT_ENV": env, "INPUT_AREA": half, "COR": 0.8},
        "sdm_autocorrelation_range": {"INPUT_ENV": env, "N": 400},
        "sdm_random_folds": folds,
        "sdm_spatial_blocks": {**folds, "SIZE": 1000},
        "sdm_buffer_folds": {**folds, "SIZE": 500},
        "sdm_quadrant_folds": folds,
        "sdm_checkerboard_folds": {**folds, "INPUT_ENV": env[0], "AGGREGATION": "4"},
        "sdm_spatial_clusters": {**folds, "INPUT_ENV": env},
        "sdm_jackknife_folds": folds,
        "maxnet_model": {"INPUT_PRESENCES": presences, "INPUT_BACKGROUND": around, "INPUT_ENV": env},
        "sdm_dataset": {"INPUT_PRESENCES": presences, "INPUT_BACKGROUND": around, "INPUT_ENV": env},
        "evaluate_suitability": {"INPUT_SUITABILITY": suitability, "INPUT_PRESENCES": presences,
                                 "INPUT_BACKGROUND": around},
        "omission_rate": {"INPUT_SUITABILITY": suitability, "INPUT_TRAIN": presences, "INPUT_TEST": around},
        "sdm_mess": {"INPUT_REFERENCE": env, "INPUT_ENV": later},
        "sdm_mop": {"INPUT_REFERENCE": env, "INPUT_ENV": later},
        "sdm_exdet": {"INPUT_REFERENCE": env[:3], "INPUT_ENV": later[:3]},
        "sdm_migrate": {"INPUT_INITIAL": t.raster("initial", (r < 10) & (c < 10), "byte"),
                        "INPUT_SUITABILITY": [t.raster(f"suited_{k}", np.where(c < 25 + 15 * k, 900, 0), "int16")
                                              for k in range(2)],
                        "INPUT_BARRIERS": t.raster("barriers", (r == 30) & (c > 5), "byte"), "STEPS": 5,
                        "THRESHOLD": 500},
        "sdm_area_of_habitat": {
            "INPUT_RANGES": [t.raster("bird", c < 40, "byte"), t.raster("frog", r > 20, "byte")],
            "INPUT_LAND_COVER": shares, "INPUT_ORIGINAL": before, "INPUT_RESTORE": before,
            "INPUT_ANTHROPIC": t.raster("anthropic", np.clip(0.5 * (1 - suited), 0, 1)),
            "INPUT_ELEVATION": t.raster("elevation", 100.0 * r), "NATURAL": "forest, grass",
            "SUITABILITY": t.table("suits", ["species", "class"], [["bird", "forest"], ["frog", "forest"], ["frog", "grass"]]),
            "ELEVATION_LIMITS": t.table("limits", ["species", "low", "high"], [["bird", 0, 3000], ["frog", 500, 9000]]),
        },
    }
