"""The maps and tables the QGIS sections of the land change tutorials read, in one zip: what the graphs write as settings
(a demand, a conversion matrix, coefficients...) as the tables the tools take.

    python website/figures/land-change/qgis_data.py
"""

from __future__ import annotations

import json
import pathlib
import tempfile
import zipfile

import numpy as np
import rasterio
import tomllib

DATA = pathlib.Path(__file__).resolve().parents[2] / "static" / "data" / "tutorials" / "land-change"
OUT = DATA / "land-change-tables.zip"


def node(model: str, name: str) -> dict:
    """The settings of a node of a tutorial's model."""
    nodes = tomllib.loads((DATA / model).read_text(encoding="utf-8"))["nodes"]
    return next(n for n in nodes if n["id"] == name)["params"]


def table(work: pathlib.Path, name: str, columns: list, rows: list) -> None:
    text = "\n".join(",".join(f"{v:g}" if isinstance(v, float) else str(v) for v in row) for row in [columns, *rows])
    (work / name).write_text(text + "\n", encoding="utf-8")


def like(work: pathlib.Path, name: str, source: pathlib.Path, make) -> None:
    """A map of regions on the grid of another: `make(valid)` gives the regions, 0 is no data."""
    with rasterio.open(source) as d:
        valid = d.read_masks(1) > 0
        profile = {**d.profile, "driver": "GTiff", "count": 1, "dtype": "uint8", "nodata": 0, "compress": "deflate"}
    with rasterio.open(work / name, "w", **profile) as d:
        d.write(np.where(valid, make(valid), 0).astype("uint8"), 1)


def halves(valid):
    """1 west, 2 east."""
    return np.broadcast_to(1 + (np.arange(valid.shape[1]) >= valid.shape[1] // 2), valid.shape)


def sectors(valid):
    """1 north, 2 south-east, 3 south-west: by the angle around the island's centre."""
    y, x = np.indices(valid.shape)
    angle = np.degrees(np.arctan2(-(y - y[valid].mean()), x - x[valid].mean())) % 360
    return np.select([angle < 30, angle < 150, angle < 270], [2, 1, 3], 2)


with tempfile.TemporaryDirectory() as held:
    work = pathlib.Path(held)
    like(work, "subregions.tif", DATA / "clue-s-ideas" / "pie_landuse.tif", halves)
    like(work, "sectors.tif", DATA / "what-land-change-models-are" / "sibuyan_landuse.tif", sectors)

    # the demand that keeps the forest: built land as observed, other land the rest
    cells, built = (49013, 37122, 27428), {1985: 37122, 1991: 40350, 1999: 43455}
    years = range(1985, 2000)
    grown = np.rint(np.interp(years, list(built), list(built.values()))).astype(int)
    table(work, "protection.csv", ["year", 1, 2, 3], [[y, cells[0], b, sum(cells) - cells[0] - b] for y, b in zip(years, grown)])

    table(work, "built_stays.csv", [1, 2, 3], [[1, 1, 1], [0, 1, 0], [1, 1, 1]])
    table(work, "lulcc_matrix.csv", [1, 2, 3], [[1, 1008, 105], [0, 1, 0], [-1, -2, 1]])

    regional = node("regional-demand/model.toml", "demand")
    table(work, "sectors_demand.csv", ["region", "year", 1, 2, 3, 4, 5],
          [[i, 1997 + k, *(int(v) for v in row)] for i, d in zip(regional["ids"], regional["demands"])
           for k, row in enumerate(d["table"]["rows"])])

    table(work, "potential.csv", ["subregion", "intercept", "devpressure", "slope", "elevation"],
          [[1, "-3.234651", "0.06569", "-0.035282", "0.000257"], [2, "-4.223066", "0.132427", "-0.028677", "0.004273"]])
    table(work, "development.csv", ["year", 1, 2], [[y, 281, 257] for y in range(1992, 2000)])

    weights = node("molusce/model.toml", "weights")
    (work / "molusce_weights.json").write_text(json.dumps(weights), encoding="utf-8")

    systems = {
        "systems": [1, 2, 3, 4, 5],
        "services": ["food", "wood"],
        "supply": [{"step": 1, "rows": [[0.0, 1.0], [0.2, 0.3], [1.0, 0.0], [2.0, 0.0], [0.0, 0.0]]}],
        "demand": [[round(1518.6 * 1.03**t, 2), 5070.4] for t in range(11)],
        "order": [[0, 2], [1, 1], [2, 0], [3, 0], [-1, -1]],
        "weights": [1.0, 1.0],
        "resistance": [0.8, 0.5, 0.3, 0.6, 1.0],
        "allowed": [[1, 1, 1, 1, 0], [1, 1, 1, 1, 0], [110, 1, 1, 1, 0], [110, 1, 1, 1, 0], [0, 0, 0, 0, 1]],
        "deviation": "percent", "mean_deviation": 0.5, "max_deviation": 1.0, "speed": 0.05, "max_loops": 20000,
    }
    lines = ",\n".join(f"  {json.dumps(k)}: {json.dumps(v)}" for k, v in systems.items())
    (work / "clumondo_settings.json").write_text("{\n" + lines + "\n}\n", encoding="utf-8")

    table(work, "managers.csv", ["name", "class", "giving_up", "giving_in", "production_food", "production_timber",
                                 "sensitivity_fertility", "sensitivity_wood"],
          [["farmer", 1, 0.05, 0.1, 1, 0, 2, 0], ["forester", 2, 0.05, 0.1, 0, 1, 0, 1]])
    table(work, "food_timber.csv", ["food", "timber"], [[1500 + 100 * k, 1500] for k in range(20)])

    with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as z:
        for file in sorted(work.iterdir()):
            z.write(file, file.name)
            print(file.name, file.stat().st_size)
print(OUT, OUT.stat().st_size)
