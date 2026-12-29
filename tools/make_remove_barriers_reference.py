# SPDX-License-Identifier: GPL-3.0-or-later
"""What the library's tf.hydro.remove_barriers gives, for Terraflux's test of hydro.remove_barriers: the barriers of a
river network on a random relief, under several budgets, objectives and directions, to
tests/data/reference/remove_barriers.json.

    python tools/make_remove_barriers_reference.py
"""

import json
import warnings
from pathlib import Path

import geopandas as gpd
import numpy as np

import terraflux as tf

OUT = Path(__file__).resolve().parents[1] / "tests" / "data" / "reference" / "remove_barriers.json"
rng = np.random.default_rng(23)
N, B = 40, 16
y, x = np.mgrid[:N, :N]
dem = np.round(200 - 3.0 * y + 1.5 * np.abs(x - N / 2) + rng.random((N, N)) * 12, 3)
dem = np.round(np.asarray(tf.hydro.fill(dem), float), 6)
streams = np.asarray(tf.hydro.streams(tf.hydro.flow_accumulation(dem), 12), float)
rows, cols = np.nonzero(streams == 1)
pick = rng.choice(len(rows), B - 1, replace=False)
pick = np.append(pick, pick[0])    # two barriers on one cell
px, py = cols[pick] + 0.5, N - rows[pick] - 0.5
columns = {
    "pass_u": np.where(rng.random(B) < 0.5, 0.0, rng.random(B)).round(3),
    "pass_d": rng.random(B).round(3),
    "cost": rng.integers(1, 9, B).astype(float),
    "price": np.where(rng.random(B) < 0.2, np.nan, (rng.random(B) * 5).round(3)),
    "pass_after": np.where(rng.random(B) < 0.3, 0.6, 1.0),
    "ladder": np.full(B, 0.8),
}
dams = gpd.GeoDataFrame(columns, geometry=gpd.points_from_xy(px, py))
weights = rng.random((N, N)).round(3)


def nums(a):
    return [None if np.isnan(v) else float(v) for v in np.asarray(a, float).ravel()]


cases = []
for params, weighted in [
    ({"budget": 12}, False),
    ({"budget": 12, "direction": "asymmetric"}, False),
    ({"budget": 20, "objective": "diadromous"}, True),
    ({"budget": 20, "objective": "diadromous", "direction": "asymmetric"}, False),
    ({"budget": 6.5, "cost": "price", "after": "ladder"}, True),
    ({"budget": 6.5, "cost": "price", "after": "ladder", "direction": "asymmetric"}, True),
    ({"budget": 0}, False),
    ({"budget": 1000, "max_sets": 100000}, False),
]:
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        r = tf.hydro.remove_barriers(dem, streams, dams, weights=weights if weighted else None, **params)
    assert r.gap == 0
    print(params, len(r.curve), r.curve["dci"].iloc[[0, -1]].round(2).tolist(), int(r.barriers["removed"].sum()))
    cases.append({"params": params, "weighted": weighted, "curve": nums(r.curve), "table": nums(r.table),
                  "removed": nums(r.barriers["removed"]), "first_cost": nums(r.barriers["first_cost"])})
OUT.write_text(json.dumps({
    "n": N, "dem": nums(dem), "streams": nums(streams), "weights": nums(weights), "x": nums(px), "y": nums(py),
    "columns": {k: nums(v) for k, v in columns.items()}, "cases": cases}), encoding="utf-8")
