"""The files of the getting-started tutorials in one zip, for the QGIS sections: the sample maps, the window and its
tiles, the forest share in degrees, and the reserves, road and plots drawn for the tutorial.

    python website/figures/getting-started/data.py
"""

from __future__ import annotations

import pathlib
import shutil
import tempfile
import zipfile

import _common as c
import geopandas as gpd
import numpy as np
import rasterio
from rasterio import features, warp, windows
from shapely.geometry import LineString, Point, Polygon, shape

OUT = c.figs.ROOT / "website" / "static" / "data" / "tutorials" / "getting-started" / "getting-started.zip"
X0, Y0, X1, Y1 = c.WINDOW
SIBUYAN = {1: ("Forest", "#3b8a5a"), 2: ("Coconut", "#d9a441"), 3: ("Grassland", "#a7c957"), 4: ("Rice", "#e8d36a"),
           5: ("Other", "#b4508a")}


def write(path, a, like, **more):
    with rasterio.open(path, "w", **{"driver": "GTiff", "height": a.shape[0], "width": a.shape[1], "count": 1,
                                         "dtype": a.dtype, "crs": like.crs, "compress": "deflate", **more}) as d:
        d.write(a, 1)


def main() -> None:
    with tempfile.TemporaryDirectory() as held:
        work = pathlib.Path(held)
        (work / "tiles").mkdir()
        for source, name in ((c.CLC, "clc.tif"), (c.ELEVATION, "elevation.tif"), (c.NDVI, "ndvi.tif"),
                             (c.SIBUYAN, "sibuyan_landuse.tif"), (c.SIBUYAN_DRIVERS, "sibuyan_drivers.tif")):
            shutil.copy(source, work / name)
        with rasterio.open(c.CLC) as clc:
            part = windows.from_bounds(*c.WINDOW, transform=clc.transform).round_offsets().round_lengths()
            window, place = clc.read(1, window=part), clc.window_transform(part)
            write(work / "window.tif", window, clc, transform=place)
            half = window.shape[0] // 2
            for name, (row, col) in {"nw": (0, 0), "ne": (0, half), "sw": (half, 0), "se": (half, half)}.items():
                tile = windows.Window(col, row, half, half)
                write(work / "tiles" / f"{name}.tif", window[tile.toslices()], clc,
                      transform=windows.transform(tile, place))
            forest = np.isin(window, [23, 24, 25])
            # the forest share in cells of 0.006 degrees, as a product in degrees would come
            to, width, height = warp.calculate_default_transform(clc.crs, "EPSG:4326", *window.shape[::-1], *c.WINDOW,
                                                                 resolution=0.006)
            share = np.full((height, width), np.nan, "float32")
            warp.reproject(forest.astype("float32"), share, src_transform=place, src_crs=clc.crs, dst_transform=to,
                           dst_crs="EPSG:4326", dst_nodata=np.nan, resampling=warp.Resampling.average)
            write(work / "forest_share_degrees.tif", share, clc, transform=to, crs="EPSG:4326", nodata=np.nan)
        # the layers of the part "Vector data": the three largest forests grown by 150 m, a road, twelve plots
        shapes = (shape(g) for g, _ in features.shapes(forest.astype("uint8"), mask=forest, transform=place))
        largest = sorted(shapes, key=lambda g: -g.area)[:3]
        reserves = [Polygon(g.buffer(150).buffer(-60).simplify(80).exterior) for g in largest]
        road = LineString([(X0 + 300, Y0 + 2600), (X0 + 4800, Y0 + 5200), (X0 + 8200, Y0 + 6100),
                           (X0 + 11000, Y0 + 9400), (X1 - 300, Y0 + 12800)])
        rng = np.random.default_rng(12)
        plots = [Point(X0 + 1000 + rng.random() * 13000, Y0 + 1000 + rng.random() * 13000) for _ in range(12)]
        for name, table, geometry in (
                ("reserves", {"id": [1, 2, 3], "name": ["South", "North", "West"], "year": [1984, 1998, 2011]}, reserves),
                ("road", {"name": ["planned road"], "lanes": [2]}, [road]),
                ("plots", {"plot": list(range(1, 13))}, plots)):
            gpd.GeoDataFrame(table, geometry=geometry, crs="EPSG:3035").to_file(work / f"{name}.gpkg")
        # the names and colours of two maps' classes, as the QGIS tool takes them: a table
        for name, classes in (("classes_sibuyan", SIBUYAN), ("classes_groups", c.BROAD)):
            rows = [f"{code},{label},{colour}" for code, (label, colour) in classes.items()]
            (work / f"{name}.csv").write_text("\n".join(["value,name,colour", *rows, ""]), encoding="utf-8")
        with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as z:
            for file in sorted(work.rglob("*.*")):
                z.write(file, file.relative_to(work).as_posix())
    print(OUT, OUT.stat().st_size)


if __name__ == "__main__":
    main()
