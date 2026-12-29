# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the simulations of land change."""

import json
from pathlib import Path

from every_tool import np, smooth


def build(t):
    forest = [smooth(1) + 0.5 * smooth(2) > cut for cut in (-0.5, -0.1, 0.3)]
    land = [np.where(f, 1, np.where(smooth(3) > 0.9, 3, 2)) for f in forest]
    lulc = [t.raster(f"land_{y}", v, "byte") for y, v in zip((2000, 2010, 2020), land)]
    drivers = [t.raster("slope", smooth(1)), t.raster("roads", smooth(2) + 2 * smooth(9))]
    period = {"INPUT_T0": lulc[0], "INPUT_T1": lulc[1], "INPUT_DRIVERS": drivers}
    lulc3 = {"INPUT_LANDSCAPE": lulc[2], "INPUT_DRIVERS": drivers}
    observed = {"INPUT_START": lulc[2], "INPUT_DRIVERS": drivers, "INPUT_OBSERVED": lulc, "OUT_TIMES": "2020, 2025, 2030"}
    suited = lambda d: [d["suitability_logistic"]["OUTPUT_SUITABILITY"]]
    region = t.raster("region", np.where(np.arange(60) < 30, 1, 2) * np.ones((60, 60)), "byte")
    cells = [int((land[2] == k).sum()) for k in (1, 2, 3)]
    wanted = [(cells[0] - 60 * i, cells[1] + 50 * i, cells[2] + 10 * i) for i in range(3)]
    demand = t.table("demand", ["year", "class_1", "class_2", "class_3"], [[2020 + 10 * i, *w] for i, w in enumerate(wanted)])
    by_region = t.table("by_region", ["region", "year", "class_1", "class_2", "class_3"],
                        [[k, 2020 + 10 * i, *(int((land[2][part] == j).sum()) + d * i for j, d in ((1, -30), (2, 25), (3, 5)))]
                         for k, part in ((1, np.s_[:, :30]), (2, np.s_[:, 30:])) for i in range(3)])
    # MOLUSCE: the changes observed between two of the maps
    changes = t.table("changes", ["from", "to", "cells"],
                      [[a, b, int(((land[0] == a) & (land[1] == b)).sum())] for a in (1, 2, 3) for b in (1, 2, 3)])
    evidence = t.file("molusce.json", json.dumps({"classes": [1, 2, 3], "drivers": ["slope"], "bins": {"slope": [0.0]}, "weights": [
        {"from": a, "to": b, "driver": "slope", "categories": [1, 2], "weights": [0.5 * (a == b), 0.2 * b]}
        for a in (1, 2, 3) for b in (1, 2, 3)]}))
    # the models the Python library saved, with their data
    bridge = Path(__file__).parents[3] / "tests" / "data" / "bridge"
    calibration = bridge.parent / "reference" / "futures_calib"
    island = t.bands(bridge.parent / "inputs" / "sibuyan_drivers.tif")
    clumondo = str(bridge / "clumondo" / "model.json")
    futures = bridge / "futures" / "model_data"
    potential = t.table("potential", ["subregion", "intercept", "devpressure", "slope", "elevation"],
                        [[1, -3.0, 0.05, -0.02, -0.001], [2, -2.5, 0.08, -0.03, -0.002]])
    develop = t.table("develop", ["year", "1", "2"], [[0, 30, 20], [1, 25, 35], [2, 40, 15]])
    pressed = calibration / "model_data"
    calibrated = t.table("calibrated", ["subregion", "intercept", "devpressure", "slope", "road", "forest"],
                         [[30, -2.6, 0.08, -0.06, -0.0011, -0.8], [10, -2.2, 0.11, -0.05, -0.0009, -1.1],
                          [20, -2.9, 0.06, -0.07, -0.0013, -0.5], [1, -2.5, 0.09, -0.06, -0.001, -0.9]])
    built = [t.raster(f"built_{k}", smooth(8) > cut, "byte") for k, cut in enumerate((1.2, 0.7))]
    # CRAFTY and agents
    unit = lambda seed: (smooth(seed) - smooth(seed).min()) / np.ptp(smooth(seed))
    capitals = [t.raster("fertility", unit(1)), t.raster("wood", unit(2))]
    managers = t.table("managers", ["name", "class", "production_food", "production_timber", "sensitivity_fertility",
                                    "sensitivity_wood", "giving_up", "giving_in"],
                       [["farmer", 1, 1.0, None, 2.0, None, 0.05, 0.1], ["forester", 2, None, 1.0, None, 1.0, 0.05, 0.1]])
    wants = t.table("wants", ["food", "timber"], [[500 + 100 * i, 500] for i in range(4)])
    r, c = np.mgrid[:60, :60]
    # roads
    trunk = t.raster("trunk", c == 30, "byte")
    effort = t.raster("effort", 1 + 5 * unit(3))
    pull = t.raster("pull", unit(4))
    ways = {"INPUT_NETWORK": trunk, "INPUT_FRICTION": effort, "INPUT_ATTRACTION": pull}
    drawn = lambda d: d["dinamica_destinations"]["OUTPUT_MAP"]
    return {
        "simulate_dinamica": {**period, "INPUT_START": lulc[1], "TIMES": 3, "INPUT_STEPS": 2},
        "transition_rates": {"INPUT_T0": lulc[0], "INPUT_T1": lulc[1], "INPUT_STEPS": 10},
        "weights_of_evidence": {**period, "RATES": lambda d: d["transition_rates"]["OUTPUT_MARKOV"]},
        "change_probability": {**lulc3, "WEIGHTS": lambda d: d["weights_of_evidence"]["OUTPUT_MODEL"]},
        "patch_sizes_observed": {"INPUT_T0": lulc[0], "INPUT_T1": lulc[1]},
        "change_step": {"INPUT_LANDSCAPE": lulc[2], "INPUT_STEP": 2,
                        "INPUT_PROBABILITY": lambda d: [d["change_probability"]["OUTPUT_PROBABILITY"]],
                        "RATES": lambda d: d["transition_rates"]["OUTPUT_MARKOV"],
                        "SIZES": lambda d: d["patch_sizes_observed"]["OUTPUT_PATCHES"]},
        "suitability_logistic": lulc3,
        "suitability_from_regressions": {**lulc3, "REGRESSIONS": lambda d: d["suitability_logistic"]["OUTPUT_MODEL"]},
        "demand_from_maps": {"INPUT_MAPS": lulc, "OUT_TIMES": "2020, 2030, 2040"},
        "simulate_clue_s": {**observed, "SCALE": 0.0001, "ELASTICITY": "1: 0.8, 2: 0.3, 3: 0.5", "NEIGHBOURHOOD": "3: 0.2"},
        "simulate_ordered": {"INPUT_START": lulc[2], "INPUT_SUITABILITY": suited, "INPUT_REGIONS": region,
                             "REGIONAL_TABLE": by_region, "ORDER": "3, 1, 2"},
        "simulate_plus": {**period, "INPUT_START": lulc[2], "DEMAND_TABLE": demand, "CLASSES": "2, 3", "STEP_SIZE": 20, "N_ESTIMATORS": 10},
        "simulate_molusce": {"INPUT_START": lulc[0], "INPUT_POTENTIAL": suited, "COUNTS": changes, "TIMES": 2},
        "molusce_total": {"INPUT_DRIVERS": drivers, "WEIGHTS": evidence},
        "simulate_clumondo": {"INPUT_START": str(bridge / "clumondo" / "model_data" / "start.tif"), "INPUT_DRIVERS": island,
                              "SETTINGS": clumondo, "REGRESSIONS": clumondo, "TIMES": 2, "MAX_AGE": 5, "INPUT_SEED": 18},
        "simulate_futures": {"INPUT_LANDSCAPE": str(futures / "start.tif"), "INPUT_PRESSURE": str(futures / "pressure.tif"),
                             "INPUT_SUBREGIONS": str(futures / "subregions.tif"), "INPUT_DRIVERS": island,
                             "INPUT_SEED": 19, "POTENTIAL": potential, "DEMAND": develop, "NEIGHBORHOOD": 6,
                             "COMPACTNESS_MEAN": 0.5, "COMPACTNESS_RANGE": 0.2,
                             "PATCH_SIZES": lambda d: d["futures_patch_library"]["OUTPUT_TABLE"]},
        "futures_calibrate": {"INPUT_LANDSCAPE": str(pressed / "start.tif"), "INPUT_DRIVERS": [str(pressed / "drivers.tif")],
                              "INPUT_SUBREGIONS": str(pressed / "subregions.tif"), "INPUT_END": str(calibration / "end.tif"),
                              "POTENTIAL": calibrated, "DEMAND": t.table("few", ["1"], [[95], [87]]), "NEIGHBORHOOD": 8,
                              "COMPACTNESS_MEANS": "0.2, 0.5", "REPEAT": 2},
        "futures_devpressure": {"INPUT_DEVELOPED": built[0], "SIZE": 5},
        "futures_patch_library": {"INPUT_START": built[0], "INPUT_END": built[1]},
        "simulate_crafty": {"INPUT_START": t.raster("held", 1 + (c // 10 + r // 10) % 2, "byte"), "INPUT_CAPITALS": capitals,
                            "INPUT_DEMAND": wants, "AFTS": managers, "TIMES": 4, "SEARCH": 0.2, "GIVING_UP_RATE": 0.2},
        "simulate_agents": {"INPUT_PARCELS": t.raster("parcels", r // 10 * 6 + c // 10 + 1, "byte"), "INPUT_MAPS": capitals,
                            "BEGIN": "wealth = 20\nfarming = 1", "COLUMN": "farming", "TIMES": 5,
                            "RULES": "wealth = wealth + fertility * (10 - step) - 9\nfarming = 1 if wealth > 0 else 0"},
        "simulate_roads": {**ways, "TIMES": 3, "DISTANCE": "150, 900", "SPACING": 100, "QUADRANTS": "2, 3"},
        "dinamica_cost_map": {"INPUT_SOURCES": trunk, "INPUT_FRICTION": effort},
        "dinamica_destinations": {"INPUT_ATTRACTION": pull, "PER_QUADRANT": 3, "QUADRANTS": "2, 2"},
        "dinamica_pathways": {"INPUT_NETWORK": trunk, "INPUT_SOURCES": drawn,
                              "INPUT_COST": lambda d: d["dinamica_cost_map"]["OUTPUT_COST"]},
        "dinamica_continuous_patcher": {"INPUT_STOCK": t.raster("timber", 100 * unit(5)), "INPUT_PROBABILITY": pull,
                                        "INPUT_QUOTA": 2000, "MEAN": 5, "VARIANCE": 2},
        "dynamic_distance_to": {"INPUT_LANDSCAPE": lulc[2], "CLASSES": "3"},
        "dynamic_share_of": {"INPUT_LANDSCAPE": lulc[2], "CLASSES": "1, 3", "WINDOW": 5},
    }
