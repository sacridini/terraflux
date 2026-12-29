# SPDX-License-Identifier: GPL-3.0-or-later
"""The data of the tools of maps, cell by cell and in windows."""

import os

import numpy as np
from every_tool import c, r, smooth
from osgeo import gdal


def build(t):
    a, b = t.raster("a", smooth(1)), t.raster("b", smooth(2))
    classes = t.raster("classes", np.where(smooth(3) > 0.3, 1, np.where(smooth(4) > 0.2, 2, 3)), "byte")
    zones = t.raster("zones", 1 + (c >= 30) + 2 * (r >= 30), "byte")
    height = t.raster("height", 500.0 - 2 * r + 3 * np.abs(c - 30) + 8 * smooth(5))
    holes = 100 * smooth(6)
    holes[20:26, 20:26] = np.nan
    gappy = t.raster("gappy", holes)
    nodata = gdal.Open(gappy, gdal.GA_Update)
    nodata.GetRasterBand(1).SetNoDataValue(float("nan"))
    nodata = None
    series = [t.raster(f"ndvi_2023-{m:02}-15", 0.5 + 0.3 * np.sin((m - 3) / 12 * 2 * np.pi) + 0.02 * smooth(10 + m))
              for m in range(1, 13)]
    # tiles that lie side by side, for the mosaic
    tiles = t.folder / "tiles"
    os.makedirs(tiles)
    for k, shift in enumerate((0, 20)):
        d = gdal.Translate(str(tiles / f"tile_{k}.tif"), a, srcWin=[shift, 0, 20, 30])
        del d
    observers = t.layer("Point", [(t.point(10, 10), []), (t.point(45, 40), [])])
    names = t.table("names", ["value", "name", "colour"],
                    [[1, "forest", "#117733"], [2, "pasture", "#eecc66"], [3, "water", "#3366cc"]])
    (t.folder / "many").mkdir()
    (t.folder / "many_out").mkdir()
    for k in range(2):
        t.raster(f"part_{k}", 1 + (smooth(3 + k) > 0), "byte", folder="many")
    return {
        "raster_legend": {"INPUT_MAP": classes, "CLASSES": names},
        "batch_run": {"OPERATOR": "metrics.landscape", "INPUTS": str(t.folder / "many"),
                      "OUTPUT_DIR": str(t.folder / "many_out"), "PARAMS": '{"directions": 4}', "WORKERS": 1},
        "raster_calc": {"INPUT_A": a, "INPUT_B": b, "EXPRESSION": "a * 2 if b > 0 else b"},
        "stack_rename": {"INPUT_STACK": [a, b], "NAMES": "red, nir", "SCALE": 0.5, "OFFSET": 1},
        "stack_extract_layer": {"INPUT_STACK": lambda done: done["stack_rename"]["OUTPUT_STACK"], "LAYER": "nir"},
        "stack_set": {"INPUT_STACK": lambda done: done["stack_rename"]["OUTPUT_STACK"], "INPUT_MAP": a, "NAME": "swir"},
        "stack_reduce": {"INPUT_MAPS": [a, b], "STAT": "max"},
        "raster_phenology": {"INPUT_SERIES": series, "GROUPS": "phenology, harmonics"},
        "raster_reclassify": {"INPUT_MAP": classes, "RULES": "1 2 -> 10; * -> nan"},
        "raster_classify": {"INPUT_MAP": height, "N": 4},
        "raster_standardize": {"INPUT_MAP": [a, b]},
        "raster_match_histogram": {"INPUT_RASTER": [a], "INPUT_REFERENCE": [height]},
        "raster_focal": {"INPUT_MAP": a, "STAT": "median", "RADIUS": 2},
        "raster_local_correlation": {"INPUT_X": a, "INPUT_Y": b},
        "raster_majority": {"INPUT_MAP": classes},
        "raster_expand": {"INPUT_MAP": classes, "CLASSES": "2", "CELLS": 2},
        "raster_shrink": {"INPUT_MAP": classes, "CLASSES": "2"},
        "raster_sieve": {"INPUT_MAP": classes, "THRESHOLD": 8},
        "raster_label": {"INPUT_MAP": classes},
        "raster_zonal": {"INPUT_MAP": [height], "INPUT_ZONES": zones},
        "raster_tabulate": {"INPUT_ZONES": zones, "INPUT_CLASSES": classes, "UNITS": "hectares"},
        "raster_stats": {"INPUT_MAP": [a, b]},
        "raster_correlation": {"INPUT_X": [a, b], "INPUT_Y": [height]},
        "raster_match": {"INPUT_RASTER": lambda done: done["raster_resample"]["OUTPUT_RASTER"], "INPUT_LIKE": a},
        "raster_reproject": {"INPUT_RASTER": height, "CRS": "EPSG:4326"},
        "raster_resample": {"INPUT_RASTER": height, "RESOLUTION": "300"},
        "raster_clip": {"INPUT_RASTER": height, "EXTENT": "201000, 7496000, 204000, 7499000"},
        "raster_convert": {"INPUT_RASTER": height, "TYPE": "Int16"},
        "raster_fill": {"INPUT_RASTER": gappy},
        "raster_mosaic": {"FOLDER": str(tiles).replace("\\", "/")},
        "raster_terrain": {"INPUT_RASTER": height, "MEASURE": "hillshade"},
        "raster_viewshed": {"INPUT_MAP": height, "INPUT_POINTS": observers},
        "raster_contour": {"INPUT_MAP": height, "INTERVAL": 20},
        "raster_cell_area": {"INPUT_MAP": a, "UNITS": "hectares"},
    }
