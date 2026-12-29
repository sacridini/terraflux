# SPDX-License-Identifier: GPL-3.0-or-later
"""The references of Terraflux's coastal vulnerability tests: the library's three InVEST cases
(extern/terraflux-py/tests/data/reference/invest/coastal_{full,required,lonlat}: inputs and InVEST's outputs),
with what the library itself gives for the fetch and the waves added (lib/...: where its test compares InVEST
with a tolerance, Terraflux is compared with the library's own values too), written to
tests/data/reference/coastal_<case>.npz and .json:

    python tools/make_coastal_reference.py

Run with the library the submodule points at installed.
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

import numpy as np

import terraflux as tf
from terraflux.services._coastal import SECTORS

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "tests" / "data" / "reference"
sys.path.insert(0, str(ROOT / "extern" / "terraflux-py" / "tests"))

import test_services_coastal as T  # noqa: E402


def main() -> None:
    import shapely

    for case in T.CASES:
        r = tf.services.coastal_vulnerability(**T._inputs(case), n_threads=4)
        arrays = dict(np.load(T.REF / f"{case}.npz"))
        for name in ("fdist", "fdepth"):
            arrays[f"lib/{name}"] = np.c_[[r.fetch[f"{name}_{d}"].to_numpy(np.float64) for d in SECTORS]].T
        arrays["lib/rei"] = r.fetch["REI"].to_numpy(np.float64)
        arrays["lib/ray_ends"] = shapely.get_coordinates(r.fetch_rays.geometry.values).reshape(-1, 4)
        for name in ("E_ocean", "E_local", "Eo_El_diff", "maxH_local", "minH_local", "maxT_local", "minT_local"):
            arrays[f"lib/{name}"] = r.wave_energies[name].to_numpy(np.float64)
        np.savez_compressed(OUT / f"{case}.npz", **arrays)
        shutil.copyfile(T.REF / f"{case}.json", OUT / f"{case}.json")
        print(case, len(r.exposure), "shore points")


if __name__ == "__main__":
    main()
