"""The files of the large-data tutorials in one zip, for the QGIS sections: the map of 64 million cells and the 16 tiles.

    python website/figures/large-data/data.py
"""

from __future__ import annotations

import pathlib
import sys
import tempfile
import zipfile

import rasterio
from rasterio.windows import Window

ROOT = pathlib.Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "website" / "figures" / "getting-started"))
from _common import CLC

OUT = ROOT / "website" / "static" / "data" / "tutorials" / "large-data" / "large-data.zip"

with tempfile.TemporaryDirectory() as held:
    work = pathlib.Path(held)
    (work / "tiles").mkdir()
    with rasterio.open(CLC) as clc:
        a, n = clc.read(1), clc.width
        profile = {**clc.profile, "driver": "GTiff", "compress": "deflate", "zlevel": 9}
        for i in range(4):
            for j in range(4):
                part = Window(j * 500, i * 500, 500, 500)
                with rasterio.open(work / "tiles" / f"clc_r{i}c{j}.tif", "w",
                                   **{**profile, "width": 500, "height": 500, "tiled": False, "blockxsize": None,
                                      "blockysize": None, "transform": clc.window_transform(part)}) as d:
                    d.write(a[part.toslices()], 1)
        # the excerpt 4 x 4 times, mirrored every other time
        with rasterio.open(work / "big.tif", "w", **{**profile, "width": 4 * n, "height": 4 * n, "tiled": True,
                                                     "blockxsize": 256, "blockysize": 256}) as d:
            for i in range(4):
                for j in range(4):
                    d.write(a if (i + j) % 2 == 0 else a[:, ::-1], 1, window=Window(j * n, i * n, n, n))
    with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as z:
        z.write(CLC, "clc.tif")
        for file in sorted(work.rglob("*.tif")):
            z.write(file, file.relative_to(work).as_posix())
print(OUT, OUT.stat().st_size)
