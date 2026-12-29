# SPDX-License-Identifier: GPL-3.0-or-later
"""What the library's tf.services.carbon_release gives, for Terraflux's test of carbon.release: a series of random
maps (some cells missing) under several schedules, to tests/data/reference/carbon_release.json.

    python tools/make_carbon_release_reference.py
"""

import json
from pathlib import Path

import numpy as np

import terraflux as tf

OUT = Path(__file__).resolve().parents[1] / "tests" / "data" / "reference" / "carbon_release.json"
rng = np.random.default_rng(11)
NY, NX, TIMES = 12, 15, [1990, 2000, 2003, 2004]
maps = [rng.integers(1, 5, (NY, NX)).astype(float)]
for _ in TIMES[1:]:
    maps.append(np.where(rng.random((NY, NX)) < 0.3, rng.integers(1, 5, (NY, NX)), maps[-1]).astype(float))
maps[2][rng.random((NY, NX)) < 0.05] = np.nan
POOLS = ["above_ground", "below_ground", "dead_wood", "litter", "soil", "wood_products"]
stock = {c: {p: round(float(v), 2) for p, v in zip(POOLS, rng.uniform(0, 100, 6))} for c in range(1, 5)}
mixed = {
    "above_ground": [{"share": 0.5}, {"share": 0.35, "rate": 0.4}, {"share": 0.13, "rate": 0.1},
                     {"share": 0.02, "rate": 0}],
    "below_ground": {"rate": 0.7}, "dead_wood": {"years": 7}, "litter": "immediate", "soil": {"rate": 0.03},
    "wood_products": [{"share": 0.6, "years": 3}, {"share": 0.4, "years": 30}],
}
cases = []
for release, kw in (("vmd0055", {}), ("vmd0055", {"until": 2050, "timing": "end", "co2": False}),
                    (mixed, {"until": 2030}), (mixed, {"until": 2005, "timing": "end"})):
    r = tf.services.carbon_release(maps, stock, release, times=TIMES, cell_area=900.0, **kw)
    cases.append({
        "params": {"release": release, "stock": stock, "times": TIMES, "cell_area": 900.0, **kw},
        "years": r.years.to_numpy(float).tolist(),
        "pools": r.pools.drop(columns="pool").to_numpy(float).tolist(),
        "names": r.pools["pool"].tolist()[:len(POOLS)],
        "committed": [None if np.isnan(v) else v for v in r.committed.values.ravel()],
    })
OUT.write_text(json.dumps({"shape": [NY, NX], "maps": [[None if np.isnan(v) else v for v in m.ravel()] for m in maps],
                           "cases": cases}), encoding="utf-8")
print(OUT, len(cases), "cases")
