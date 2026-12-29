# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the SWAT+ tools: a valley of 3 km by 3 km with two years of weather made up."""

import json
from pathlib import Path

from every_tool import np, smooth


def build(t):
    r, c = np.mgrid[:60, :60]
    draw = np.random.default_rng(7)
    dem = t.raster("valley", 900.0 - 3 * r + 4 * np.abs(c - 30) + 2 * smooth(4))
    cover = t.raster("cover", np.where(smooth(1) > 0, 1, 2), "byte")
    soils = t.raster("soils", np.where(np.abs(c - 30) > 12, 10, 20), "byte")
    layer = ["name", "hyd_grp", "dp_tot", "anion_excl", "perc_crk", "texture", "dp", "bd", "awc", "soil_k", "carbon", "clay",
             "silt", "sand", "rock", "alb", "usle_k", "ec", "caco3", "ph"]
    profile = [["UPLAND", "B", 1500, 0.5, 0.5, "L", 200, 1.35, 0.15, 20.0, 2.5, 18, 42, 40, 5, 0.12, 0.28, 0, 0, 6.0],
               ["UPLAND", "B", 1500, 0.5, 0.5, "L", 1500, 1.55, 0.11, 6.0, 0.4, 25, 38, 37, 5, 0.12, 0.28, 0, 0, 6.0],
               ["VALLEY", "C", 1500, 0.5, 0.5, "CL", 250, 1.30, 0.17, 6.0, 2.0, 32, 36, 32, 5, 0.12, 0.30, 0, 0, 6.0],
               ["VALLEY", "C", 1500, 0.5, 0.5, "CL", 1500, 1.50, 0.13, 1.5, 0.3, 38, 34, 28, 5, 0.12, 0.30, 0, 0, 6.0]]
    days = [(y, d, np.cos(2 * np.pi * (d - 15) / 365)) for y in (2001, 2002) for d in range(1, 366)]
    rain = [round(float(-9 * np.log(draw.random())), 1) if draw.random() < 0.4 + 0.28 * s else 0.0 for _, _, s in days]
    hot = [round(float(27 + 3 * s + draw.random()), 1) for _, _, s in days]

    def series(name, values):
        return t.table(name, ["year", "day", "gauge"], [[y, d, v] for (y, d, _), v in zip(days, values)])

    weather = {"INPUT_PCP": series("pcp", rain), "INPUT_TMAX": series("tmax", hot),
               "INPUT_TMIN": series("tmin", [round(v - 11, 1) for v in hot])}
    land = {"INPUT_DEM": dem, "INPUT_LANDUSE": cover, "INPUT_SOILS": soils, "STREAM_THRESHOLD": 1,
            "INPUT_LANDUSE_LOOKUP": t.table("uses", ["code", "name"], [[1, "FRSD"], [2, "PAST"]]),
            "INPUT_SOIL_LOOKUP": t.table("soil_codes", ["code", "name"], [[10, "UPLAND"], [20, "VALLEY"]]),
            "INPUT_SOIL_TABLE": t.table("soil_table", layer, profile)}
    monthly = {"pcp_hhr": 8, "slr_ave": [4, 7, 11, 16, 20, 23, 25, 21, 15, 9, 5, 3], "dew_ave": 4, "wnd_ave": 2.5}
    brook = str(Path(__file__).parents[3] / "extern/terraflux-py/src/terraflux/hydro/swat/data/hubbard_brook.zip")
    return {
        "swat_watershed": land,
        "swat_wgn": {**weather, "MONTHLY": t.file("monthly.json", json.dumps(monthly))},
        "swat_from_maps": {**land, **weather, "INPUT_WGN": lambda d: d["swat_wgn"]["OUTPUT_WGN"], "PARAMETER": "cn2",
                           "VARIABLE": "sedyld", "COLUMN": "flo_out",
                           "CHANGE": "pctchg", "VALUE": 10,
                           "INPUT_STATIONS": t.table("stations", ["name", "lat", "lon", "elev"], [["gauge", -15, -47, 850]])},
        "swat_project": {"ZIP": brook, "PARAMETER": "awc", "CHANGE": "pctchg", "VALUE": -10, "PARAMETER_2": "cn2",
                         "CHANGE_2": "abschg", "VALUE_2": 2},
    }
