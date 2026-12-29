# SPDX-License-Identifier: GPL-3.0-or-later
"""Small data for every tool of the catalogue, each run with every output it can give: what one tool makes feeds the
next, as a person would use them. Read by run.py."""

import numpy as np

N = 60
r, c = np.mgrid[:N, :N]


def smooth(seed, size=7):
    """Noise averaged in a window: patches with a shape of their own, the same at every run."""
    a = np.pad(np.random.default_rng(seed).normal(size=(N, N)), size // 2, mode="wrap")
    s = np.zeros((N, N))
    for i in range(size):
        for j in range(size):
            s += a[i : i + N, j : j + N]
    return s / size


def build(t):
    """The layers and the parameters: `t` has raster(name, values, kind), layer(kind, features, fields), table(name,
    columns, rows), box, point, line. Gives {tool: parameters}, some of them functions of the results before."""
    forest = [smooth(1) + 0.5 * smooth(2) > cut for cut in (-0.5, -0.1, 0.3)]
    land = [np.where(f, 1, np.where(smooth(3) > 0.9, 3, 2)) for f in forest]
    lulc = [t.raster(f"land_{y}", v, "byte") for y, v in zip((2000, 2010, 2020), land)]
    habitat = t.raster("habitat", np.where(forest[1], 2, 1), "byte")
    # a valley that falls to the south, its river in the middle
    height = 600.0 - 3 * r + 4 * np.abs(c - 30) + 2 * smooth(4)
    dem = t.raster("dem", height)
    resistance = t.raster("resistance", np.where(forest[1], 2, 20 + 5 * np.round(smooth(5))).clip(2, 100))
    cores = np.zeros((N, N))
    for k, (i, j) in enumerate([(8, 8), (10, 48), (45, 12), (48, 50)]):
        cores[i - 4 : i + 5, j - 4 : j + 5] = k + 1
    core = t.raster("cores", cores, "byte")
    area_a, area_b = t.raster("a", cores == 1, "byte"), t.raster("b", cores == 4, "byte")
    ones = t.raster("ones", np.ones((N, N)))
    region = t.layer("Polygon", [(t.box(0, 0, N, N), [1])], "&field=ws_id:integer&field=subws_id:integer")
    protected = t.layer("Polygon", [(t.box(4, 4, 14, 14), []), (t.box(20, 5, 32, 15), []), (t.box(40, 40, 55, 55), [])])
    sites = t.layer("Point", [(t.point(30, 20), ["up"]), (t.point(31, 45), ["down"])], "&field=name:string")
    dams = t.layer("Point", [(t.point(30, 20), [2.0]), (t.point(30, 40), [3.0])], "&field=cost:double")
    distance = t.raster("distance", np.where(forest[1], 100.0 * (1 + np.abs(smooth(6))), 0))
    lost = t.raster("lost", forest[1] & ~forest[2], "byte")
    properties = t.raster("properties", r // 10 * 6 + c // 10 + 1, "byte")
    vegetation, before = t.raster("vegetation", forest[2], "byte"), t.raster("vegetation_2008", forest[1], "byte")
    months = [t.raster(f"{name}_{m:02}", np.full((N, N), v + 10.0 * m)) for name, v in (("rain", 80), ("et0", 40))
              for m in range(1, 13)]
    share = t.raster("share", (~forest[1]).astype(float))
    waves = [f"{f}{s}" for f in ("REI_PCT", "REI_V", "WavP_", "WavPPCT", "V10PCT_")
             for s in (0, 22, 45, 67, 90, 112, 135, 157, 180, 202, 225, 247, 270, 292, 315, 337)]
    series = {"INPUT_MAPS": lulc}
    maps = {"INPUT_MAP": lulc[1], "FOREGROUND": "1"}
    before_after = {"INPUT_BEFORE": lulc[0], "INPUT_AFTER": lulc[2], "FOREGROUND": "1"}
    metrics = {"INPUT_MAP": lulc[1], "METRICS": "area, shape", "SHOW": "area"}
    links = lambda done: done["linkage_pathways"]["OUTPUT_LINKS"]
    rivers = lambda done: done["hydro_streams"]["OUTPUT_MAP"]
    filled = lambda done: done["hydro_fill"]["OUTPUT_MAP"]
    relief = {"INPUT_MAP": dem}
    gauges = t.layer("Point", [(t.point(int(x), int(y)), [float(smooth(4)[int(y), int(x)])])
                               for x, y in np.random.default_rng(11).integers(2, 58, (60, 2))], "&field=rain:double")
    # two animals followed every half hour, each around a place of its own
    walk, fixes = np.random.default_rng(12), []
    for name, x0, y0 in (("ana", 20, 25), ("bia", 35, 32)):
        x, y = np.cumsum(walk.normal(size=(2, 150)), axis=1) * 0.6
        fixes += [(t.point(float(x0 + 8 * np.sin(x[k] / 8)), float(y0 + 8 * np.sin(y[k] / 8))),
                   [name, f"2024-05-{1 + k // 48:02}T{k // 2 % 24:02}:{k % 2 * 30:02}:00"]) for k in range(150)]
    tracks = {"INPUT_TRACKS": t.layer("Point", fixes, "&field=track:string&field=timestamp:datetime")}
    species = {"INPUT_FEATURES": [t.raster(f"species_{k}", (smooth(20 + k) + 1).clip(0)) for k in range(3)],
               "INPUT_COST": t.raster("cost", 1 + np.abs(smooth(30)))}
    # a species of the warm and wet places, and the image of three covers with a sample of each in many places
    warm, wet = smooth(40), smooth(41)
    rank = np.argsort((warm + wet + 0.3 * np.random.default_rng(13).normal(size=(N, N))).ravel())
    seen = np.random.default_rng(14).choice(rank[-900:], 80, replace=False)
    env = [t.raster("warm", warm), t.raster("wet", wet), t.raster("slope", smooth(42))]
    later = [t.raster("warm", warm + 0.5, folder="future"), t.raster("wet", wet, folder="future"),
             t.raster("slope", smooth(42), folder="future")]
    records = t.layer("Point", [(t.point(int(k % N), int(k // N)), []) for k in seen])
    image = t.raster("image", 50.0 * land[1] + 2 * smooth(43))
    picked = np.random.default_rng(15).integers(0, N, (90, 2))
    samples = t.layer("Point", [(t.point(int(x), int(y)), [["", "forest", "field", "town"][int(land[1][y, x])]])
                                for x, y in picked], "&field=cover:string")
    walkers = {"INPUT_RESISTANCE": resistance, "INPUT_GOALS": t.layer("Point", [(t.point(50, 50), [])])}
    focal = {"INPUT_HABITAT": resistance, "INPUT_POINTS": core}
    usle = t.table("biophysical", ["lucode", "usle_c", "usle_p", "load_n", "eff_n", "crit_len_n",
                                   "proportion_subsurface_n", "load_p", "eff_p", "crit_len_p", "lulc_veg", "root_depth",
                                   "kc", "cn_a", "cn_b", "cn_c", "cn_d", *[f"kc_{m}" for m in range(1, 13)],
                                   "nesting_soil_availability_index", "floral_resources_summer_index"],
                   [[1, 0.01, 1, 2, 0.8, 150, 0.1, 0.2, 0.8, 150, 1, 3000, 1, 30, 55, 70, 77, *[1.0] * 12, 0.9, 0.6],
                    [2, 0.2, 1, 40, 0.3, 150, 0.2, 5, 0.3, 150, 1, 500, 0.8, 65, 75, 82, 86, *[0.8] * 12, 0.3, 0.8],
                    [3, 0.1, 1, 10, 0.1, 150, 0.1, 2, 0.1, 150, 0, 100, 0.3, 80, 87, 91, 93, *[0.3] * 12, 0.1, 0.2]])
    water = {"INPUT_LULC": lulc[1], "INPUT_BIOPHYSICAL": usle, "INPUT_WATERSHEDS": region}
    return {
        "metrics_patch": metrics,
        "metrics_class": {"INPUT_MAP": lulc[1], "SHOW": "pland"},
        "metrics_landscape": {"INPUT_MAP": lulc[1]},
        "metrics_window": {"INPUT_MAP": lulc[1], "METRICS": "shdi, np", "WINDOW": 5},
        "metrics_sample": {"INPUT_MAP": lulc[1], "INPUT_PLOTS": sites, "METRICS": "shdi, np", "SIZE": "500"},
        "metrics_series": {**series, "METRICS": "pland, np", "LEVEL": "class"},
        "metrics_signatures": {"INPUT_MAPS": lulc[1], "LANDSCAPE_METRICS": "shdi, np", "GRID": 1500},
        "metrics_cluster": {"INPUT_TABLE": lambda done: done["metrics_signatures"]["OUTPUT_TABLE"], "K": 3},
        "landscape_mspa": maps, "landscape_spa": maps, "landscape_accounting": maps, "landscape_contortion": maps,
        "landscape_parcellation": {"INPUT_MAP": lulc[1]},
        "fragmentation_fad": maps, "fragmentation_fos": {**maps, "WINDOW": 9}, "fragmentation_clustering": maps,
        "fragmentation_contagion": maps, "fragmentation_entropy": maps,
        "fragmentation_fad_multiscale": {**maps, "WINDOWS": "7, 13, 27"},
        "fragmentation_entropy_map": {**maps, "WINDOW": 9},
        "fragmentation_landscape_mosaic": {"INPUT_MAP": lulc[1], "AGRICULTURE": "2", "NATURAL": "1", "DEVELOPED": "3",
                                           "WINDOW": 9},
        "conn_protconn": {"INPUT_REGION": region, "INPUT_PROTECTED": protected, "DISTANCE": "1000"},
        "linkage_pathways": {"INPUT_CORES": core, "INPUT_RESISTANCE": resistance},
        "linkage_barriers": {"INPUT_CORES": core, "INPUT_RESISTANCE": resistance, "INPUT_LINKS": links,
                             "MIN_RADIUS": 200},
        "linkage_pinchpoints": {"INPUT_CORES": core, "INPUT_RESISTANCE": resistance, "INPUT_LINKS": links,
                                "WIDTH": 20000},
        "circuit_pairwise": focal, "circuit_one_to_all": focal,
        "circuit_advanced": {"INPUT_CONDUCTANCE": resistance, "INPUT_SOURCE": area_a, "INPUT_GROUND": area_b},
        "circuit_omniscape": {"INPUT_RESISTANCE": resistance, "RADIUS": 6, "BLOCK_SIZE": 3},
        "distance_euclidean": maps, "distance_influence_zones": {**maps, "MIN_AREA": 20},
        "restoration_resistance": maps,
        "restoration_cost_distance": {"INPUT_RESISTANCE": resistance, "INPUT_SOURCES": area_a},
        "restoration_least_cost_path": {"INPUT_RESISTANCE": resistance, "INPUT_A": area_a, "INPUT_B": area_b},
        "restoration_corridor": {"INPUT_RESISTANCE": resistance, "INPUT_A": area_a, "INPUT_B": area_b,
                                 "INPUT_HABITAT": habitat},
        "restoration_isochrone": {"INPUT_RESISTANCE": resistance,
                                  "INPUT_MARKER": t.raster("marker", (cores == 1) + 2 * (cores == 4), "byte")},
        "restoration_intactness": {"INPUT_FOOTPRINT": t.raster("footprint", (4 + 2 * smooth(7)).clip(0, 50))},
        "restoration_plan": {"INPUT_RESTORABLE": share, "TARGET": "5", "INPUT_LINEAR": [
            t.raster("carbon", 10 + smooth(8)), t.raster("water", 5 + smooth(9))]},
        "restoration_conserve": {"INPUT_CONSERVABLE": share, "TARGET": "5", "INPUT_LINEAR": [t.raster("carbon", 10 + smooth(8))]},
        "restoration_convert": {"INPUT_CONVERTIBLE": share, "TARGET": "5", "SENSE": "=",
                                "INPUT_LINEAR": [t.raster("carbon", 10 + smooth(8))]},
        "change_simple": before_after, "change_fad": {**before_after, "WINDOWS": "7, 13"},
        "change_crosstab": {"INPUT_FROM": lulc[0], "INPUT_TO": lulc[2]},
        "change_components": {"INPUT_FROM": lulc[0], "INPUT_TO": lulc[2]},
        "change_transitions": series, "change_intensity": {**series, "GAIN": 2, "LOSS": 1},
        "change_mad": {"INPUT_GRID1": dem, "INPUT_GRID2": distance},
        "change_composite": {"INPUT_COMP": lulc[0], "INPUT_REF": lulc[2], "FACTOR": 4},
        "change_fos": {"INPUT_BEFORE": lambda done: done["fragmentation_fos"]["OUTPUT_MAP"],
                       "INPUT_AFTER": lambda done: done["fragmentation_fos"]["OUTPUT_MAP"]},
        "accuracy_sample_size": {"INPUT_MAP": lulc[1], "USER_ACCURACY": "1: 0.9, 2: 0.8", "STANDARD_ERROR": 0.02},
        "accuracy_sample": {"INPUT_MAP": lulc[1], "N": "1: 30, 2: 40, 3: 20"},
        "accuracy_assess": {"INPUT_MAP": lulc[1],
                            "INPUT_POINTS": lambda done: t.labelled(done["accuracy_sample"]["OUTPUT_POINTS"])},
        "carbon_release": {"INPUT_MAPS": lulc, "UNTIL": 2030, "STOCK": t.table(
            "stock", ["class", "pool", "stock"], [[k, pool, v / k] for k in (1, 2, 3)
                                                  for pool, v in (("above_ground", 120), ("below_ground", 30), ("soil", 60))])},
        "services_carbon": {"INPUT_LULC": lulc[0], "INPUT_FUTURE": lulc[2], "PRICE": 40, "DISCOUNT_RATE": 5,
                            "YEAR": 2000, "FUTURE_YEAR": 2020,
                            "INPUT_POOLS": t.table("pools", ["lucode", "c_above", "c_below", "c_soil", "c_dead"],
                                                   [[1, 120, 30, 60, 10], [2, 5, 2, 40, 0], [3, 1, 0, 20, 0]])},
        "services_habitat_quality": {
            "HALF_SATURATION": 0.05,
            "INPUT_LULC": lulc[1], "INPUT_FUTURE": lulc[2], "INPUT_BASE": lulc[0],
            "INPUT_THREAT_MAPS": [t.raster("urban", land[1] == 3), t.raster("farms", land[1] == 2)],
            "INPUT_FUTURE_THREAT_MAPS": [t.raster("urban", land[2] == 3, folder="future"),
                                         t.raster("farms", land[2] == 2, folder="future")],
            "INPUT_BASE_THREAT_MAPS": [t.raster("urban", land[0] == 3, folder="base"),
                                       t.raster("farms", land[0] == 2, folder="base")],
            "INPUT_SENSITIVITY": t.table("sensitivity", ["lucode", "habitat", "urban", "farms"],
                                         [[1, 1, 0.9, 0.6], [2, 0.3, 0.5, 0], [3, 0, 0, 0]]),
            "THREATS": t.table("threats", ["threat", "max_dist", "weight", "decay"],
                               [["urban", 1000, 1, "linear"], ["farms", 500, 0.6, "exponential"]])},
        "services_ndr": {**water, "INPUT_DEM": dem, "INPUT_RUNOFF_PROXY": ones, "THRESHOLD": 100,
                         "SUBSURFACE_CRITICAL_LENGTH": 200, "SUBSURFACE_EFFICIENCY": 0.8},
        "services_sdr": {**water, "INPUT_DEM": dem, "INPUT_EROSIVITY": t.raster("r", 6000 + 0 * r),
                         "INPUT_ERODIBILITY": t.raster("k", 0.03 + 0 * r), "THRESHOLD": 100},
        "services_pollination": {
            "INPUT_LULC": lulc[1], "INPUT_BIOPHYSICAL": usle,
            "INPUT_FARMS": t.layer("Polygon", [(t.box(5, 5, 25, 25), ["bean", 0.4, "summer", 0.5, 0.1, 0.5, 0.5])],
                                   "&field=crop_type:string&field=half_sat:double&field=season:string"
                                   "&field=p_dep:double&field=p_managed:double&field=fr_summer:double"
                                   "&field=n_soil:double"),
            "GUILDS": t.table("guilds", ["species", "alpha", "relative_abundance", "foraging_activity_summer_index",
                                         "nesting_suitability_soil_index"], [["bee", 500, 1, 1, 1]])},
        "services_water_yield": {
            "SEASONALITY": 5,
            **water, "INPUT_SUBWATERSHEDS": region, "INPUT_PRECIPITATION": t.raster("p", 1400.0 + r),
            "INPUT_ETO": t.raster("eto", 1100.0 + c), "INPUT_DEPTH": t.raster("depth", 2000.0 + 0 * r),
            "INPUT_PAWC": t.raster("pawc", 0.15 + 0 * r),
            "INPUT_DEMAND": t.table("demand", ["lucode", "demand"], [[1, 0], [2, 10], [3, 100]])},
        "services_seasonal_water_yield": {
            **water, "INPUT_DEM": dem, "INPUT_PRECIPITATION": months[:12], "INPUT_ET0": months[12:],
            "INPUT_SOIL_GROUP": t.raster("soil", 1 + (c > 30), "byte"), "THRESHOLD": 100,
            "RAIN_EVENTS": ", ".join(["8"] * 12)},
        "services_coastal_vulnerability": {
            "INPUT_AOI": t.layer("Polygon", [(t.box(5, 5, 55, 55), [])]),
            "INPUT_LANDMASS": t.layer("Polygon", [(t.box(-100, -100, 25, 160), [])]),
            "INPUT_WWIII": t.layer("Point", [(t.point(x, y), [0.0625 if "PCT" in w else 5.0 for w in waves])
                                             for x in (30, 58) for y in (2, 30, 58)],
                                   "".join(f"&field={w}:double" for w in waves)),
            "INPUT_BATHYMETRY": t.raster("bathymetry", np.where(c < 25, 5.0, -2.0 * (c - 24))),
            "INPUT_SHELF_CONTOUR": t.layer("LineString", [(t.line((70, 0), (70, 60)), [])]),
            "INPUT_DEM": t.raster("relief", np.where(c < 25, 26.0 - c, 0)), "INPUT_POPULATION": ones,
            "INPUT_HABITAT_POLYGONS": t.layer("Polygon", [(t.box(25, 10, 28, 30), ["reef"])], "&field=id:string"),
            "INPUT_GEOMORPHOLOGY": t.layer("LineString", [(t.line((25, 0), (25, 30)), [3])], "&field=RANK:integer"),
            "HABITATS": t.table("habitats", ["id", "path", "rank", "protection distance (m)"], [["reef", "", 1, 1000]]),
            "MODEL_RESOLUTION": 500, "MAX_FETCH_DISTANCE": 3000, "DEM_AVERAGING_RADIUS": 500, "POPULATION_RADIUS": 500,
            "GEOMORPHOLOGY_FILL_VALUE": 3},
        "carbon_emissions": {**series, "STOCK": "1: 220, 2: 40, 3: 15"},
        "redd_vulnerability": {"INPUT_DISTANCE": distance, "INPUT_NRT": 600, "CLASSES": 5},
        "redd_fit": {"INPUT_CLASSES": lambda done: done["redd_vulnerability"]["OUTPUT_CLASSES"],
                     "INPUT_DEFORESTATION": lost},
        "redd_allocate": {"INPUT_CLASSES": lambda done: done["redd_vulnerability"]["OUTPUT_CLASSES"],
                          "INPUT_TABLE": lambda done: done["redd_fit"]["OUTPUT_TABLE"], "INPUT_EXPECTED": 50},
        "redd_assess": {"INPUT_DENSITY": lambda done: done["redd_allocate"]["OUTPUT_DENSITY"],
                        "INPUT_DEFORESTATION": lost, "GRID_AREA": 100},
        "forest_code_app": {"INPUT_RIVERS": rivers, "INPUT_SPRINGS": sites, "INPUT_PROPERTIES": properties,
                            "INPUT_CONSOLIDATED": t.raster("used", ~forest[1], "byte"), "FISCAL_MODULE": 50,
                            "INPUT_LANDCOVER": lulc[1], "PROTECTED_CLASSES": "3"},
        "forest_code_reserve": {"INPUT_PROPERTIES": properties, "INPUT_VEGETATION": vegetation,
                                "INPUT_VEGETATION_2008": before, "INPUT_APP": lambda done: done["forest_code_app"]["OUTPUT_APP"],
                                "SHARE": 35},
        "forest_code_compensate": {"INPUT_PROPERTIES": properties,
                                   "INPUT_RESERVE": lambda done: done["forest_code_reserve"]["OUTPUT_TABLE"],
                                   "INPUT_STATE": t.raster("state", 1 + (c > 30), "byte")},
        "surface_hilltop": {"INPUT_DEM": t.raster("hill", np.maximum(0, 900 - 60.0 * np.hypot(r - 30, c - 30)))},
        "surface_tableland": {"INPUT_DEM": t.raster("mesa", np.where((np.abs(r - 30) < 15) & (np.abs(c - 30) < 15),
                                                                     700.0, 400.0))},
        "hydro_fill": {"INPUT_DEM": dem, "DRAIN_FLATS": True},
        "hydro_flow_accumulation": {"INPUT_DEM": filled},
        "hydro_streams": {"INPUT_ACCUMULATION": lambda done: done["hydro_flow_accumulation"]["OUTPUT_MAP"],
                          "THRESHOLD": 150},
        "hydro_stream_links": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers, "INPUT_OUTLETS": sites},
        "hydro_hand": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers},
        "hydro_snap": {"INPUT_POINTS": sites, "INPUT_STREAMS": rivers, "DISTANCE": 1000},
        "hydro_upstream_catchment": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers, "INPUT_POINTS": sites, "SNAP": 1000},
        "hydro_upstream": {"INPUT_DEM": filled, "INPUT_POINTS": sites, "INPUT_CLASSES": lulc[1], "INPUT_VALUES": dem,
                           "STATS": "mean, max"},
        "hydro_network_distance": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers, "INPUT_POINTS": sites, "SNAP": 1000},
        "hydro_dci": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers, "INPUT_BARRIERS": dams, "SNAP": 1000},
        "hydro_remove_barriers": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers, "INPUT_BARRIERS": dams, "SNAP": 1000,
                                  "BUDGET": 3},
        # version 2
        "surface_metrics": {"INPUT_MAP": dem, "METRICS": "sa, sq, sdr"},
        "surface_window": {"INPUT_MAP": dem, "METRICS": "sa, sq", "WINDOW": 7},
        "surface_geomorphons": {"INPUT_DEM": dem, "SEARCH": 5}, "surface_hsp": {"INPUT_MAP": dem, "MAX_SCALE": 11},
        "surface_vrm": relief, "surface_srr": relief, "surface_dissection": relief, "surface_curvature": relief,
        "surface_fit_plane": relief, "surface_gravity": {"INPUT_SOURCES": area_a, "INPUT_MASK": ones},
        "hydro_breach": {"INPUT_DEM": dem},
        "hydro_watersheds": {"INPUT_DEM": filled, "INPUT_SEEDS": lambda done: done["hydro_stream_links"]["OUTPUT_MAP"]},
        "hydro_twi": {"INPUT_DEM": filled}, "hydro_spi": {"INPUT_DEM": filled}, "hydro_sti": {"INPUT_DEM": filled},
        "hydro_connectivity_index": {"INPUT_DEM": filled, "INPUT_WEIGHT": share, "INPUT_STREAMS": rivers},
        "hydro_distance_to_channel": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers},
        "hydro_along_network": {"INPUT_DEM": filled, "INPUT_STREAMS": rivers, "INPUT_POINTS": sites, "SNAP": 1000, "UPSTREAM": 600,
                                "DOWNSTREAM": 600},
        "stats_getis_ord": relief, "stats_lisa": relief, "stats_moran": relief,
        "stats_trend": {"INPUT_MAPS": [t.raster(f"ndvi_{y}", smooth(y) + 0.1 * (y - 2010)) for y in range(2010, 2016)]},
        "stats_kriging": {"INPUT_POINTS": gauges, "INPUT_LIKE": dem, "SHAPE": "spherical", "PSILL": 50, "RANGE": 1000,
                          "NUGGET": 1},
        "stats_variogram": {"INPUT_POINTS": gauges},
        "nlm_fbm": {"INPUT_LIKE": dem, "DIMENSION": 1.2}, "nlm_random_cluster": {"ROWS": 40, "COLUMNS": 50, "P": 0.4},
        "nlm_classify": {"INPUT_MAP": dem, "WEIGHTS": "0.3, 0.7"},
        "validate_three_map": {"INPUT_T0": lulc[0], "INPUT_T1": lulc[1], "INPUT_SIMULATED": lulc[2]},
        "validate_similarity": {"INPUT_START": lulc[0], "INPUT_OBSERVED": lulc[1], "INPUT_SIMULATED": lulc[2]},
        "validate_kappa": {"INPUT_REFERENCE": lulc[1], "INPUT_SIMULATED": lulc[2]},
        "networks_gtn_components": {"INPUT_MAP": lambda done: done["landscape_mspa"]["OUTPUT_MAP"]},
        "networks_gtn_importance": {"INPUT_MAP": lambda done: done["landscape_mspa"]["OUTPUT_MAP"]},
        "conn_protconn_regions": {"INPUT_REGIONS": region, "INPUT_PROTECTED": protected, "DISTANCE": "1000"},
        "conn_connectivity_grid": {"INPUT_REGION": region, "INPUT_PROTECTED": protected, "DISTANCE": 1000,
                                   "CELL_AREA": 1e6},
        "move_home_range": {**tracks, "METHOD": "kde", "LEVELS": "0.5, 0.95"},
        "move_home_range_overlap": {"INPUT_POLYGONS": lambda done: done["move_home_range"]["OUTPUT_POLYGONS"]},
        "move_dbbmm_ud": {**tracks, "LOCATION_ERROR": "20", "DIM_SIZE": 40},
        "move_corridor": {**tracks, "SPEED_THRESHOLD": 0.001, "CIRCVAR_THRESHOLD": 1, "MIN_SEGMENTS": 1},
        "move_steps": tracks, "move_track_summary": tracks, "move_flag_speed": {**tracks, "V_MAX": 0.02},
        "move_thin_time": {**tracks, "INTERVAL": "2 hours"},
        "prioritize_optimize": {**species, "RELATIVE_TARGETS": "0.2, 0.3, 0.1"}, "prioritize_zonation": species,
        "prioritize_marxan": {**species, "PROP": "0.2", "NUM_REPS": 3, "NUM_ITERS": 20000},
        "prioritize_proxirr": {"INPUT_FEATURES": species["INPUT_FEATURES"], "PROP": "0.2"},
        # of several operators
        "habitat_network": {"INPUT_MAP": lulc[1], "HABITAT": "1", "DISPERSAL": 300, "INPUT_RESISTANCE": resistance,
                            "BETWEEN": "edge", "AREA_UNIT": "ha"},
        "habitat_network_polygons": {"INPUT_PATCHES": protected, "DISPERSAL": 1000, "AREA_UNIT": "ha"},
        "least_cost_paths": {**walkers, "INPUT_ORIGIN": t.layer("Point", [(t.point(5, 5), [])])},
        "random_walk_passages": {**walkers, "INPUT_ORIGINS": t.layer("Point", [(t.point(5, 5), [])]), "THETA": 0.01},
        "accumulated_cost": {"INPUT_RESISTANCE": resistance, "INPUT_ORIGINS": t.layer("Point", [(t.point(5, 5), [])])},
        "kriging_fitted": {"INPUT_POINTS": gauges, "INPUT_LIKE": dem, "FIELD": "rain"},
        "species_distribution": {"INPUT_OCCURRENCES": records, "INPUT_ENV": env, "INPUT_FUTURE": later,
                                 "BACKGROUND": 500},
        "image_objects": {"INPUT_IMAGE": image, "SCALE": 20},
        "classify_objects": {"INPUT_IMAGE": image, "INPUT_SAMPLES": samples, "CLASS": "cover", "SCALE": 20,
                             "TREES": 30, "CV": 3},
    }
