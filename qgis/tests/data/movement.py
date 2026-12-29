# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of animal movement that every_tool.py lacks."""

from every_tool import c, np, r, smooth

T = "&field=track:string&field=timestamp:datetime&field=gps_dop:double"


def when(k):
    return f"2024-05-{1 + k // 24:02}T{k % 24:02}:00:00"


def walk(seed, col, row, n=120):
    """A walk that keeps its heading and stays on the map, a location an hour (cells)."""
    g, out, heading = np.random.default_rng(seed), [], 0.0
    for _ in range(n):
        out.append((col, row))
        heading += g.normal(0, 0.8)
        step = g.gamma(2, 0.9)
        x, y = col + step * np.cos(heading), row + step * np.sin(heading)
        if not (8 < x < 52 and 8 < y < 52):
            heading += np.pi
            x, y = col + step * np.cos(heading), row + step * np.sin(heading)
        col, row = float(np.clip(x, 6, 54)), float(np.clip(y, 6, 54))
    return out


def build(t):
    animals = {"ana": walk(1, 20, 20), "bia": walk(2, 38, 36)}
    features = [(t.point(float(x), float(y)), [name, when(k), 2.0 + (k % 17)])
                for name, cells in animals.items() for k, (x, y) in enumerate(cells)]
    tracks = t.layer("Point", features, T)
    few = t.layer("Point", features[:20], T)
    # a gap of a day in the times, and a location without a position
    gappy = t.layer("Point", [(t.point(float(x), float(y)), ["ana", when(k + (24 if k > 60 else 0)), 1.0])
                              for k, (x, y) in enumerate(animals["ana"])], T)
    forest = t.raster("forest", (smooth(11) > 0).astype(float), "byte")
    height = t.raster("height", 100 + 3 * r + c + 20 * smooth(12))
    surface = t.raster("surface", np.exp(-((c - 30) ** 2 + (r - 30) ** 2) / 500.0))
    ud_a = t.raster("ud_a", np.exp(-((c - 20) ** 2 + (r - 20) ** 2) / 60.0))
    ud_b = t.raster("ud_b", np.exp(-((c - 35) ** 2 + (r - 30) ** 2) / 60.0))
    for_ud = t.layer("Point", features[::3], T)

    movebank = t.folder / "movebank.csv"
    lines = [("event-id,visible,timestamp,location-long,location-lat,individual-local-identifier,"
             "gps:satellite-count,gps:dop")]
    for k in range(12):
        lines.append(f"{k},{'false' if k == 3 else 'true'},2024-05-01 {k:02}:00:00.000,{10 + k / 100},"
                     f"{50 + k / 200},ana,{3 + k % 6},{2 + k % 12}")
    movebank.write_text("\n".join(lines) + "\n", encoding="utf-8")
    rows = [[name, when(k), 200000.0 + 100 * x, 7500000.0 - 100 * y]
            for name, cells in animals.items() for k, (x, y) in enumerate(cells[:30])]
    table = t.table("locations", ["animal", "when", "x", "y"], rows)

    keys = ("cov_forest", "cov_height", "sl_", "ta_")
    x1 = t.table("x1", list(keys), [[1.0, 150.0, 150.0, 0.0], [1.0, 300.0, 150.0, 0.0]])
    x2 = t.table("x2", list(keys), [[0.0, 150.0, 150.0, 0.0]])

    every = {"INPUT_TRACKS": tracks}
    return {
        "move_aeqd_crs": {"INPUT_TRACKS": few},
        "move_read_tracks": {"PATH": str(movebank)},
        "move_as_tracks": {"INPUT_TABLE": table, "X": "x", "Y": "y", "CRS": "EPSG:31983", "TIME": "when",
                           "TRACK": "animal"},
        "move_filter_movebank_visible": {"INPUT_TRACKS": lambda done: done["move_read_tracks"]["OUTPUT_TRACKS"]},
        "move_filter_unique": {**every, "CRITERION": "first"},
        "move_filter_gps_quality": {**every, "DOP_MAX": "10"},
        "move_filter_per_interval": {**every, "UNIT": "3 hours"},
        "move_thin_distance": {**every, "DISTANCE": 500},
        "move_resample": {"INPUT_TRACKS": gappy, "RATE": "2h", "TOLERANCE": "10min"},
        "move_filter_min_n_burst": {"INPUT_TRACKS": lambda done: done["move_resample"]["OUTPUT_TRACKS"],
                                    "MIN_N": 5},
        "move_interpolate": {"INPUT_TRACKS": gappy, "TIMES": "30 mins", "MAX_TIME_LAG": 7200},
        "move_distance": {**every, "UNITS": "km"},
        "move_speed": {**every, "UNITS": "km/h"},
        "move_time_lags": {**every, "UNITS": "h"},
        "move_azimuth": {**every, "UNITS": "deg"},
        "move_turn_angle": {**every, "UNITS": "deg"},
        "move_nsd": every,
        "move_time_of_day": {**every, "INCLUDE_CREPUSCULE": True},
        "move_track_data": every,
        "move_track_lines": every,
        "move_segments": every,
        "move_intensity_use": every,
        "move_surface_distance": {"INPUT_STEPS": lambda done: done["move_steps"]["OUTPUT_STEPS"],
                                  "INPUT_DEM": height},
        "move_max_speed": {"MASS": 30, "MODE": "running"},
        "move_simulate_brownian": {"TRACKS": "3", "T": "1, 2, 3, 4, 5, 6", "SIGMA": "2", "START": "10, 10"},
        "random_draws": {"DISTRIBUTION": "vonmises", "KAPPA": 2, "MU": 0, "N": 50},
        "move_fit_distribution": {"INPUT_VALUES": lambda done: done["move_steps"]["OUTPUT_STEPS"], "NAME": "gamma"},
        "move_random_steps": {"INPUT_STEPS": lambda done: done["move_steps"]["OUTPUT_STEPS"], "N_CONTROL": 5},
        "move_extract_covariates": {"INPUT_TRACKS": lambda done: done["move_random_steps"]["OUTPUT_STEPS"],
                                    "INPUT_COV": [forest, height], "WHERE": "along"},
        "move_fit_issf": {"INPUT_STEPS": lambda done: done["move_extract_covariates"]["OUTPUT_TRACKS"],
                          "FORMULA": "case_ ~ cov_forest_along_mean + log(sl_) + cos(ta_)"},
        "issf": {**every, "INPUT_COV": [forest, height], "INPUT_X1": x1, "INPUT_X2": x2, "INPUT_LIKE": height,
                 "TRACK": "track", "TIME": "timestamp", "N_CONTROL": 5, "CI": "se", "N_STEPS": 10,
                 "N_PATHS": 2, "N_CANDIDATES": 200, "TOLERANCE_OUTSIDE": 0.5},
        "issf_coefficients": {"INPUT_COV": [forest, height], "INPUT_START": few, "INPUT_LIKE": height,
                              "COEFFICIENTS": "cov_forest: 1.5, cov_height: -0.005, log_sl_: 0.2, cos_ta_: 0.5",
                              "SL_NAME": "gamma", "SL_SHAPE": 2, "SL_SCALE": 100, "TA_NAME": "vonmises",
                              "TA_KAPPA": 1, "N_STEPS": 20, "N_CANDIDATES": 200, "TOLERANCE_OUTSIDE": 0.5},
        "move_path_density": {"INPUT_PATHS": lambda done: done["issf_coefficients"]["OUTPUT_PATHS"],
                              "INPUT_LIKE": height, "BY": "track"},
        "move_suggest_window": {**every, "TARGET_HOURS": 12},
        "move_dbbmm_variance": {**every, "LOCATION_ERROR": "20"},
        "move_dbgb_variance": {**every, "LOCATION_ERROR": "20"},
        "move_dbgb_ud": {**every, "LOCATION_ERROR": "20", "RES": 200},
        "move_mask_segments": {"INPUT_TRACKS": lambda done: done["move_dbbmm_variance"]["OUTPUT_TRACKS"],
                               "SEGMENTS": "0, 1, 2"},
        "move_ud_volume": {"INPUT_UD": lambda done: [done["move_dbgb_ud"]["OUTPUT_UD"]], "LEVELS": "0.5, 0.95"},
        "move_ud_outer_probability": {"INPUT_POINTS": for_ud, "BAND": "1",
                                      "INPUT_UD": lambda done: [done["move_dbgb_ud"]["OUTPUT_UD"]]},
        "move_ud_distance": {"INPUT_UD": [ud_a], "INPUT_UD_B": ud_b},
        "move_validate": {"INPUT_USE": [ud_a], "INPUT_SURFACE": surface},
        "move_validate_tracks": {"INPUT_USE": tracks, "INPUT_SURFACE": surface, "TRACK": "track"},
    }
