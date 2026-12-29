# SPDX-License-Identifier: GPL-3.0-or-later
"""What the library's tf.surface.tableland and tf.forest_code.compensate give, for Terraflux's tests of
surface.tableland and forest_code.compensate, to tests/data/reference/forest_code.json.

    python tools/make_forest_code_reference.py
"""

import json
import warnings
from pathlib import Path

import numpy as np
import terraflux as tf
import xarray as xr
from scipy import ndimage

OUT = Path(__file__).resolve().parents[1] / "tests" / "data" / "reference" / "forest_code.json"
warnings.simplefilter("ignore")
rng = np.random.default_rng(41)


def nums(a):
    return [None if np.isnan(v) else float(v) for v in np.asarray(a, float).ravel()]


# a chapada with a wavy edge and a small mesa, cells of 20 m
N = 70
y, x = np.mgrid[:N, :N]
brink = 32 + 6 * np.sin(y / 7.0)
z = np.maximum(800 - 30.0 * np.maximum(x - brink, 0), 640.0) + ndimage.gaussian_filter(rng.normal(0, 1, (N, N)), 3) * 6
z[20:44, 50:66] += 90
z[5, 5] = np.nan
z = np.round(z, 2)
extent = (0, N * 20, 0, N * 20)
land = []
for params in [{}, {"width": 160, "min_area": 5}, {"scarp": 30, "flat": 15, "gap": 60}, {"min_area": 1000}]:
    r = tf.surface.tableland(z, extent=extent, **params)
    print(params, int(np.nansum(r.app.values)), "cells of APP,", len(r.table), "tablelands")
    land.append({"params": params, "app": nums(r.app), "tableland": nums(r.tableland), "table": nums(r.table)})

# 144 properties of 5 x 5 cells of 1 ha, some without an id, over two biomes and three states
M = 60
ids = np.kron(rng.permutation(np.arange(1.0, 145)).reshape(12, 12), np.ones((5, 5)))
ids[rng.random((M, M)) < 0.03] = 0
c = {"y": (M - 0.5 - np.arange(M)) * 100.0, "x": (np.arange(M) + 0.5) * 100.0}


def grid(v):
    return xr.DataArray(np.asarray(v, float), dims=("y", "x"), coords=c)


smooth = ndimage.gaussian_filter(rng.normal(0, 1, (M, M)), 3)
old = (smooth + rng.normal(0, 0.12, (M, M)) > 0.05).astype(float)
now = old * (rng.random((M, M)) > 0.15)
xx, yy = np.meshgrid(np.arange(M), np.arange(M))
maps = {"properties": ids, "vegetation": now, "vegetation_2008": old,
        "biome": np.where(xx + yy < 62, 1.0, 5.0), "state": 1.0 + (yy > 21) + (yy > 41),
        "priority": (np.hypot(xx - 40, yy - 30) < 16).astype(float)}
maps["biome"][:3, :] = np.nan
pairs = []
for reserve, params, names in [
    ({}, {}, ["biome", "state", "priority"]),
    ({}, {"max_distance": 1800}, ["biome", "state"]),
    ({"fiscal_module": 6}, {"small_quotas": True}, ["biome"]),
    ({"without_2008": True}, {}, []),
]:
    s = dict(reserve)
    veg08 = None if s.pop("without_2008", False) else grid(old)
    r = tf.forest_code.reserve(grid(ids), grid(now), vegetation_2008=veg08, share=50, **s)
    t = tf.forest_code.compensate(grid(ids), r, **{k: grid(maps[k]) for k in names}, **params)
    print(params, names, len(t.pairs), "pairs", t.biomes.round(1).to_numpy().tolist())
    pairs.append({"reserve": reserve, "params": params, "maps": names, "balance_table": nums(r.table),
                  "pairs": nums(t.pairs), "properties": nums(t.properties), "biomes": nums(t.biomes),
                  "balance": nums(t.balance)})
OUT.write_text(json.dumps({"tableland": {"n": N, "cell": 20, "dem": nums(z), "cases": land},
                           "compensate": {"n": M, "cell": 100, "maps": {k: nums(v) for k, v in maps.items()},
                                          "cases": pairs}}), encoding="utf-8")
