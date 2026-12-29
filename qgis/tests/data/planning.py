"""The data of the planning tools added to qgis/tools/planning.toml: planning units of a few hundred cells, their
features, threats and a Zonation project. Read by run.py."""

import numpy as np

N = 12
r, c = np.mgrid[:N, :N]


def build(t):
    cost = 1.0 + (r + c) % 4
    cost_map = t.raster("cost", cost)
    features = [t.raster("orchid", ((r < 6) & (c < 8)).astype(float)),
                t.raster("frog", (np.abs(r - c) <= 2).astype(float)),
                t.raster("tree", 1.0 + (c > 5) * 2.0)]
    threats = [t.raster("roads", (c < 6).astype(float)), t.raster("cattle", (r > 4).astype(float))]
    resistance = t.raster("resistance", 1.0 + 4 * (c == 6) + (r % 3))
    units = {"INPUT_UNITS": cost_map}
    problem = {"INPUT_FEATURES": features, "INPUT_COST": cost_map}
    zones = t.raster("zones", np.where(r < 4, 1, np.where(c < 5, 2, 0)), "byte")
    hexes = lambda done: done["prioritize_h3_units"]["OUTPUT_UNITS"]
    coarse = lambda done: done["prioritize_coarsen"]["OUTPUT_COST"]
    chosen = lambda done: done["prioritize_calibrate"]["OUTPUT_BEST"]

    # the tables of a plan of actions: four units, two features, two threats
    pu = t.table("pu", ["id", "monitoring_cost", "status"], [[1, 2, 0], [2, 3, 0], [3, 1, 2], [4, 4, 0]])
    spec = t.table("spec", ["id", "target_recovery"], [[1, 1], [2, 1]])
    amounts = t.table("amounts", ["pu", "feature", "amount"], [[1, 1, 1], [2, 1, 1], [2, 2, 1], [3, 2, 1], [4, 1, 1]])
    kinds = t.table("threats", ["id", "blm_actions"], [[1, 0], [2, 0]])
    in_units = t.table("dist_threats", ["pu", "threat", "amount", "action_cost", "status"],
                       [[1, 1, 1, 2, 0], [2, 1, 1, 3, 0], [2, 2, 1, 1, 0], [3, 2, 1, 2, 0], [4, 1, 1, 5, 0]])
    touching = t.table("touching", ["id1", "id2", "boundary"], [[1, 2, 1], [2, 3, 1], [3, 4, 1]])

    project = t.folder / "project"
    project.mkdir()
    for k in range(3):
        t.raster(f"sp{k}", (np.roll((r < 7).astype(float) * (1 + c), 3 * k, axis=0)), folder="project")
    (project / "features.txt").write_text("weight filename\n1.0 sp0.tif\n2.0 sp1.tif\n1.0 sp2.tif\n", encoding="utf-8")
    (project / "settings.z5").write_text("feature list file = features.txt\n", encoding="utf-8")

    return {
        "prioritize_boundary_matrix": units,
        "prioritize_adjacency_matrix": {**units, "DIRECTIONS": 8},
        "prioritize_proximity_matrix": {**units, "DISTANCE": 200},
        "prioritize_connectivity_matrix": {**units, "INPUT_Y": features[2]},
        "dispersal_connectivity": {"INPUT_UNITS": cost_map, "INPUT_RESISTANCE": resistance, "MEDIAN": 300},
        "prioritize_decay_connectivity": {"INPUT_DISTANCES": t.table(
            "distances", ["point", "d1", "d2", "d3"], [[1, 0, 200, 900], [2, 200, 0, 500], [3, 900, 500, 0]]),
            "MEDIAN": 300},
        "prioritize_unit_points": units,
        "prioritize_h3_units": {"INPUT_COST": cost_map, "RESOLUTION": 9},
        "prioritize_optimize_polygons": {"INPUT_POLYGONS": hexes, "INPUT_FEATURES": features,
                                         "RELATIVE_TARGETS": "0.2"},
        "prioritize_binary_stack": {"INPUT_ZONES": zones, "NAMES": "park, farm"},
        "prioritize_coarsen": {"INPUT_COST": cost_map, "INPUT_FEATURES": features, "FACTOR": 3},
        "prioritize_refine": {"INPUT_SELECTION": coarse, "INPUT_LIKE": cost_map},
        "prioritize_protected_cells": {"INPUT_SOLUTION": chosen},
        "prioritize_calibrate": {**problem, "RELATIVE_TARGETS": "0.2", "VALUES": "0.01, 0.1, 1"},
        "prioritize_evaluate": {**problem, "INPUT_SOLUTION": chosen, "RELATIVE_TARGETS": "0.2", "REPLACEMENT": True,
                                "RANK": 3, "EXTINCTION_Z": "0.25"},
        "prioritize_actions": {"INPUT_PU": pu, "INPUT_FEATURES": spec, "INPUT_DIST_FEATURES": amounts,
                               "INPUT_THREATS": kinds, "INPUT_DIST_THREATS": in_units, "INPUT_BOUNDARY": touching,
                               "BLM": 0.1},
        "prioritize_actions_raster": {"INPUT_MONITORING_COST": cost_map, "INPUT_FEATURES": features,
                                      "INPUT_THREATS": threats, "TARGET_RECOVERY": "0.3", "GAP": 0.1},
        "prioritize_zonation_project": {"PATH": str(project / "settings.z5")},
    }
