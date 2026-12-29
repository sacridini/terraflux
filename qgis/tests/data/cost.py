"""The data of the tools of qgis/tools/cost.toml: resistance and environmental maps of a few hundred cells and points on
them. Read by run.py."""

import numpy as np

N = 30
r, c = np.mgrid[:N, :N]


def build(t):
    # a wall of high resistance in the middle, open near the bottom
    wall = (np.abs(c - 14) <= 1) & (r < 24)
    resistance = t.raster("resistance", np.where(wall, 60.0, 2.0 + (r % 5) + (c % 3)))
    second = t.raster("second", 1.0 + 8 * (r > 15) + (c % 4))
    cover = t.raster("cover", np.where(wall, 2, np.where(r > 18, 3, 1)), "byte")
    origin = t.layer("Point", [(t.point(3, 4), [])])
    goals = t.layer("Point", [(t.point(25, 5), []), (t.point(24, 27), [])])
    places = t.layer("Point", [(t.point(25, 5), []), (t.point(24, 27), []), (t.point(5, 25), [])])
    climate = [t.raster("temperature", 20 + r / 3 + np.sin(c / 3)), t.raster("rain", 1000 + 20 * c + 5 * (r % 4))]
    dem = t.raster("elevation", 200 + 4 * r + 2 * c + 10 * np.sin(c / 3))
    base = {"INPUT_RESISTANCE": resistance}
    routes = {**base, "INPUT_ORIGIN": origin, "INPUT_FROM": places}
    return {
        "least_cost_distances": {**base, "INPUT_FROM": places, "INPUT_TO": goals},
        "commute_distances": {**base, "INPUT_POINTS": places},
        "randomised_path_distances": {**base, "INPUT_FROM": places, "INPUT_TO": goals, "THETA": 0.01},
        "path_overlap": routes,
        "path_overlap_barriers": {**routes, "INPUT_COVER": cover},
        "path_overlap_classes": {**routes, "INPUT_COVER": cover},
        "environmental_paths": {"INPUT_MAPS": climate, "INPUT_ORIGIN": origin, "INPUT_GOALS": goals},
        "series_resistance_paths": {**base, "INPUT_SECOND": second, "INPUT_ORIGIN": origin, "INPUT_GOALS": goals},
        "combined_conductance": {**base, "INPUT_SECOND": second, "OPERATION": "product"},
        "conductance_map": {**base, "FUNCTION_APPLIED": "sqrt"},
        "walk_probability_map": base,
        "cost_energy_landscape": {"INPUT_DEM": dem, "MASS": 30},
    }
