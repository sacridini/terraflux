# SPDX-License-Identifier: GPL-3.0-or-later
"""The QGIS plugin tested in a QGIS without a window, with the terraflux installed (or TERRAFLUX_EXE).

    python-qgis-ltr.bat qgis\\tests\\run.py        (Windows, from QGIS's bin folder)
    python3 qgis/tests/run.py                     (Linux, with python3-qgis)

TERRAFLUX_QGIS_DATA=vector,raster: only the tools whose data are in tests/data/vector.py and raster.py (every_tool: those
of every_tool.py), and no other test; TERRAFLUX_QGIS_ONLY=buffer: of them, those with this in their names and what they
need. For running the suite in parts at the same time, and while writing a tool.
"""

import gc
import importlib
import json
import os
import sys
import tempfile
import time
import unittest
import zipfile
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
os.environ.setdefault("TERRAFLUX_QGIS_TOOLS", str(HERE.parent / "provider"))

import every_tool
import numpy as np
from osgeo import gdal, osr
from qgis.core import (
    Qgis,
    QgsApplication,
    QgsFeature,
    QgsGeometry,
    QgsProcessingContext,
    QgsProcessingException,
    QgsProcessingFeatureSourceDefinition,
    QgsProcessingFeedback,
    QgsProcessingOutputLayerDefinition,
    QgsProject,
    QgsRasterLayer,
    QgsRectangle,
    QgsVectorLayer,
    QgsWkbTypes,
)

gdal.UseExceptions()
CELL, ORIGIN = 100.0, (200000.0, 7500000.0)


EXTENSIONS = {"raster": "tif", "vector": "gpkg", "table": "csv", "model": "json"}    # (the others are values)


def raster(path, values, kind=gdal.GDT_Float32, bands=1):
    ny, nx = values.shape[-2:]
    d = gdal.GetDriverByName("GTiff").Create(str(path), nx, ny, bands, kind)
    d.SetGeoTransform((ORIGIN[0], CELL, 0, ORIGIN[1], 0, -CELL))
    crs = osr.SpatialReference()
    crs.ImportFromEPSG(31983)
    d.SetProjection(crs.ExportToWkt())
    for b in range(bands):
        d.GetRasterBand(b + 1).WriteArray(values if values.ndim == 2 else values[b])
    d = None
    return str(path)


def read(path):
    return gdal.Open(str(path)).ReadAsArray()


def seen(result):
    """What a result is, in a line: a map's bands, a table's or a layer's first rows (TERRAFLUX_QGIS_SEE)."""
    path = Path(str(result))
    if path.suffix == ".tif" and path.is_file():    # (a text may be a file's name)
        d = gdal.Open(str(path))
        bands = []
        for b in range(1, min(d.RasterCount, 4) + 1):
            of = d.GetRasterBand(b)
            v, none = of.ReadAsArray().astype(float), of.GetNoDataValue()
            v = v[~np.isnan(v) & (v != (np.nan if none is None else none))]
            some = np.unique(v)
            told = (dict(zip(*(x.tolist() for x in np.unique(v, return_counts=True)))) if len(some) < 8 else
                    f"{v.min():.4g} to {v.max():.4g}, mean {v.mean():.4g}")
            bands.append(f"{of.GetDescription() or b}: {told}, {len(v)} cells")
        return f"{d.RasterCount} bands; " + "; ".join(bands)
    if path.suffix == ".csv":
        lines = path.read_text(encoding="utf-8").splitlines()
        return f"{len(lines) - 1} rows; " + " / ".join(lines[:4])[:400]
    if path.suffix == ".gpkg":
        v = QgsVectorLayer(str(path), "v", "ogr")
        first = next(v.getFeatures(), None)
        return f"{v.featureCount()} features; " + (str(first.attributeMap())[:300] if first else "")
    return str(result)[:200]


def same(a, b):
    """Whether two results are the same: a map's cells, a layer's features, a table's text."""
    a, b = Path(a), Path(b)
    if a.suffix == ".tif":
        return np.array_equal(read(a), read(b), equal_nan=True)
    if a.suffix in (".csv", ".json"):
        return a.read_bytes() == b.read_bytes()

    def features(path):
        return [(f.attributes(), f.geometry().asWkt()) for f in QgsVectorLayer(str(path), "v", "ogr").getFeatures()]

    return features(a) == features(b)


def layer(kind, features, fields=""):
    """A layer in memory: (WKT, attributes) for each feature, in cells from the upper left corner."""
    v = QgsVectorLayer(f"{kind}?crs=EPSG:31983{fields}", "in memory", "memory")
    for geometry, attributes in features:
        f = QgsFeature(v.fields())
        f.setGeometry(geometry)
        f.setAttributes(attributes)
        assert v.dataProvider().addFeatures([f])[0]
    v.updateExtents()
    return v


def box(c0, r0, c1, r1):
    x, y = ORIGIN
    return QgsGeometry.fromRect(QgsRectangle(x + c0 * CELL, y - r1 * CELL, x + c1 * CELL, y - r0 * CELL))


def point(c, r):
    return QgsGeometry.fromWkt(f"POINT ({ORIGIN[0] + (c + 0.5) * CELL} {ORIGIN[1] - (r + 0.5) * CELL})")


# the tools the suite does not run, and why; after a change of one, run it by hand
NOT_RUN = {
    **dict.fromkeys(("data_download", "data_download_file", "data_stac", "data_environment90m", "sdm_download_gbif"),
                    "it downloads from the internet"),
    "segment_sam": "it needs ONNX Runtime and a model of 75 MB",
    "objects_embed": "it needs ONNX Runtime and the encoder of a foundation model",
}


def data_files():
    """The files that hold the tools' data: every_tool.py and those of data/, or the ones asked for."""
    among = ["every_tool", *sorted(p.stem for p in (HERE / "data").glob("*.py"))]
    asked = [n for n in os.environ.get("TERRAFLUX_QGIS_DATA", "").split(",") if n]
    lost = set(asked) - set(among)
    if lost:
        raise SystemExit(f"no data file named {sorted(lost)}")
    return asked or among


class Maker:
    """What every_tool.py makes its data with."""

    def __init__(self, folder):
        self.folder = folder
        self.box, self.point, self.layer = box, point, layer

    def raster(self, name, values, kind="float", folder=""):
        return raster(self.folder / folder / f"{name}.tif", np.asarray(values, dtype=float),
                      gdal.GDT_Byte if kind == "byte" else gdal.GDT_Float32)

    def bands(self, path):
        """A file for each band, by its name. (QGIS 4.4 cannot open some rasters of several bands: QgsRasterLayer itself
        raises "unknown", as with inputs/sibuyan_drivers.tif.)"""
        d, folder = gdal.Open(str(path)), self.folder / Path(path).stem
        folder.mkdir(exist_ok=True)
        made = [folder / f"{d.GetRasterBand(b + 1).GetDescription()}.tif" for b in range(d.RasterCount)]
        for b, file in enumerate(made):
            gdal.Translate(str(file), d, bandList=[b + 1])
        return [str(file) for file in made]

    def line(self, *cells):
        points = ", ".join(f"{ORIGIN[0] + c * CELL} {ORIGIN[1] - r * CELL}" for c, r in cells)
        return QgsGeometry.fromWkt(f"LINESTRING ({points})")

    def file(self, name, text):
        path = self.folder / name
        path.write_text(text, encoding="utf-8")
        return str(path)

    def table(self, name, columns, rows):
        """A table in memory, without geometry."""
        kinds = ["string" if isinstance(v, str) else "double" for v in rows[0]]
        v = QgsVectorLayer("None?" + "&".join(f"field={c}:{k}" for c, k in zip(columns, kinds)), name, "memory")
        features = []
        for row in rows:
            f = QgsFeature(v.fields())
            f.setAttributes(row)
            features.append(f)
        assert v.dataProvider().addFeatures(features)[0]
        return v

    def labelled(self, path):
        """The sample's points with the class seen at each: the map's, but for one in seven."""
        v = QgsVectorLayer(path, "points", "ogr")
        names = [f.name() for f in v.fields()]
        rows = [dict(zip(names, f.attributes())) | {"at": f.geometry()} for f in v.getFeatures()]
        return layer("Point", [(QgsGeometry(w["at"]), [w["stratum"], w["stratum"] if k % 7 else 1])
                               for k, w in enumerate(rows)], "&field=stratum:integer&field=reference:integer")


class Panel(QgsProcessingFeedback):
    """The panel's messages, kept; `stop` cancels at the first of them."""

    def __init__(self, stop=False):
        super().__init__(False)
        self.said, self.warned, self.stop, self.steps = [], [], stop, []
        self.progressChanged.connect(self.steps.append)

    def pushInfo(self, text):
        self.said.append(text)
        if self.stop:
            self.cancel()

    def pushWarning(self, text):
        self.warned.append(text)


class Tools(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import processing
        import terraflux
        from processing.core.Processing import Processing

        Processing.initialize()
        cls.processing = processing
        cls.plugin = terraflux.classFactory(None)
        cls.plugin.initProcessing()
        cls.held = tempfile.TemporaryDirectory(prefix="terraflux qgis ação ", ignore_cleanup_errors=True)    # a space and accents in the paths
        cls.dir = Path(cls.held.name)

    @classmethod
    def tearDownClass(cls):
        cls.plugin.unload()
        cls.held.cleanup()

    def run_tool(self, name, parameters, feedback=None):
        self.panel, context = feedback or Panel(), QgsProcessingContext()
        context.setProject(QgsProject.instance())
        return self.processing.run(f"terraflux:{name}", parameters, feedback=self.panel, context=context)

    def rows(self, path):
        v = QgsVectorLayer(str(path), "t", "ogr")
        self.assertTrue(v.isValid(), path)
        names = [f.name() for f in v.fields()]
        return [dict(zip(names, f.attributes())) for f in v.getFeatures()]

    def test_the_provider(self):
        provider = QgsApplication.processingRegistry().providerById("terraflux")
        self.assertIsNotNone(provider)
        self.assertGreaterEqual(len(provider.algorithms()), 5)
        for a in provider.algorithms():
            self.assertTrue(a.canExecute()[0])
            self.assertTrue(a.displayName() and a.shortHelpString())
            self.assertTrue(a.create({}).parameterDefinitions())

    def test_the_repair(self):
        """The plugin's own Repair: Terraflux checks and repairs the profiles (some made here), the tools loaded
        again."""
        home = self.dir / "QGIS profiles"
        (home / "QGIS3" / "profiles" / "default").mkdir(parents=True)
        os.environ["TERRAFLUX_QGIS_PROFILES"] = str(home)
        self.addCleanup(os.environ.pop, "TERRAFLUX_QGIS_PROFILES")
        rows = self.plugin.checks()
        self.assertEqual([what for what, _, _ in rows],
                         ["Terraflux", "QGIS tools", "QGIS 3, profile default", "Processing toolbox"])
        self.assertNotIn("wrong", [state for _, state, _ in rows], rows)
        put = home / "QGIS3" / "profiles" / "default" / "python" / "plugins" / "terraflux"
        self.assertEqual(Path((put / "program.txt").read_text(encoding="utf-8")), Path(self.plugin.provider.program))
        self.assertIsNotNone(QgsApplication.processingRegistry().algorithmById("terraflux:landscape_mspa"))

    def test_a_map(self):
        habitat = np.ones((40, 40))
        habitat[5:15, 5:15] = habitat[5:15, 25:35] = 3
        habitat[9, 15:25] = 3    # a bridge between two cores
        habitat[30, 30] = 3    # an islet
        lulc = raster(self.dir / "uso da terra.tif", habitat, gdal.GDT_Byte)
        out = str(self.dir / "mspa.tif")
        r = self.run_tool("landscape_mspa", {"INPUT_MAP": lulc, "FOREGROUND": "3", "OUTPUT_MAP": out})
        self.assertEqual(r["OUTPUT_MAP"], out)
        self.assertTrue(self.panel.steps == sorted(self.panel.steps) and self.panel.steps[-1] == 100, self.panel.steps)
        got = read(out)
        self.assertEqual(len(np.unique(got[habitat == 1])), 1)
        self.assertEqual((got[10, 10], got[10, 30]), (17, 17))    # core, by GuidosToolbox's codes
        self.assertEqual(got[9, 20], 33)    # bridge
        self.assertEqual(got[30, 30], 9)    # islet

    def test_files_named_from_the_folder_of_the_session(self):
        """`"map.tif"`, as in the Python console: a raster, a vector and the results."""
        raster(self.dir / "near.tif", np.ones((8, 8)), gdal.GDT_Byte)
        before = os.getcwd()
        os.chdir(self.dir)
        try:
            r = self.run_tool("distance_euclidean", {"INPUT_MAP": "near.tif", "OUTPUT_MAP": "far.tif"})
            self.assertTrue((self.dir / "far.tif").exists(), r)
        finally:
            os.chdir(before)

    def test_the_colours_of_a_map(self):
        """A map loaded in the project is in the application's colours, its classes named; the Python object that
        paints it lives until then."""
        habitat = np.ones((40, 40))
        habitat[5:15, 5:15] = 3
        lulc, out = raster(self.dir / "c.tif", habitat, gdal.GDT_Byte), str(self.dir / "painted.tif")
        context = QgsProcessingContext()
        context.setProject(QgsProject.instance())
        context.addLayerToLoadOnCompletion(
            out, QgsProcessingContext.LayerDetails("MSPA", context.project(), "OUTPUT_MAP"))
        self.processing.run("terraflux:landscape_mspa", {"INPUT_MAP": lulc, "FOREGROUND": "3", "OUTPUT_MAP": out},
                            context=context, feedback=Panel())
        gc.collect()
        details = context.layersToLoadOnCompletion()[out]
        layer = QgsRasterLayer(out, "MSPA")
        self.assertIsNotNone(details.postProcessor())
        details.postProcessor().postProcessLayer(layer, context, Panel())
        self.assertEqual(layer.renderer().type(), "paletted")
        self.assertIn("Core", " ".join(c.label for c in layer.renderer().classes()))
        self.assertFalse(Path(out).with_suffix(".qml").exists())    # (a style of the user's could be there)

    def test_lines_are_over_the_maps(self):
        cores, cost = np.zeros((30, 30)), np.ones((30, 30)) + np.arange(30)
        cores[2:6, 2:6], cores[22:27, 22:27] = 1, 2
        asked = {"OUTPUT_PATHS": str(self.dir / "paths.gpkg"), "OUTPUT_CORRIDORS": str(self.dir / "corridors.tif")}
        context = QgsProcessingContext()
        context.setProject(QgsProject.instance())
        for name, out in asked.items():
            context.addLayerToLoadOnCompletion(out, QgsProcessingContext.LayerDetails(name, context.project(), name))
        self.processing.run("terraflux:linkage_pathways", {
            "INPUT_CORES": raster(self.dir / "cores.tif", cores, gdal.GDT_Byte),
            "INPUT_RESISTANCE": raster(self.dir / "cost.tif", cost, gdal.GDT_Float32),
            "WIDTH": 20, "OUTPUT_LINKS": str(self.dir / "links.csv"), **asked}, context=context, feedback=Panel())
        keys = {n: context.layersToLoadOnCompletion()[p].layerSortKey for n, p in asked.items()}
        self.assertGreater(keys["OUTPUT_PATHS"], keys["OUTPUT_CORRIDORS"])

    def test_the_cost_of_another_process(self):
        path = raster(self.dir / "tiny.tif", np.ones((5, 5)), gdal.GDT_Byte)
        t = time.time()
        for _ in range(3):
            self.run_tool("metrics_class", {"INPUT_MAP": path, "METRICS": "ca",
                                            "OUTPUT_TABLE": str(self.dir / "tiny.csv")})
        each = (time.time() - t) / 3
        print(f"[{each:.2f} s for a tool on 25 cells] ", end="", file=sys.stderr)
        self.assertLess(each, 3)

    def test_layers_of_the_same_name_are_numbered(self):
        from terraflux_processing import model

        self.assertEqual(model.layer_names("names", ["Result", "dem", "Result", "Result"]),
                         ["Result", "dem", "Result 2", "Result 3"])
        self.assertEqual(model.layer_names("names", ["Result", "Result", "Result 2"]), ["Result", "Result 3", "Result 2"])
        self.assertEqual(model.layer_names("dates", ["cover_1990", "cover_2010"]), ["1990", "2010"])

    def test_tables_with_numbers_for_names(self):
        """GDAL takes a first line with a number for a row of values: the tables of classes have their names back."""
        from terraflux_processing import model
        from terraflux_processing.algorithm import _plain

        def read(text, matrix=False):
            file = self.dir / f"numbers{len(list(self.dir.glob('numbers*')))}.csv"
            file.write_text(text, encoding="utf-8")
            v = QgsVectorLayer(str(file), "numbers", "ogr")
            rows = [dict(zip([f.name() for f in v.fields()], map(_plain, f.attributes()))) for f in v.getFeatures()]
            return model.headed(rows, matrix)

        self.assertEqual(model.demand(read("year,1,2\n2000,10,20.5\n2001,11,19\n")),
                         {"classes": [1, 2], "rows": [[10, 20.5], [11, 19]], "times": [2000, 2001]})
        self.assertEqual(model.demand(read("year,class_1,class_2\n2000,10,20\n")),
                         {"classes": [1, 2], "rows": [[10, 20]], "times": [2000]})
        self.assertEqual(model.matrix(read("1,2\n1,0\n1,1\n", True)), [[1, 0], [1, 1]])
        self.assertEqual([list(r.values()) for r in read("1,0\n1,1\n", True)], [[1, 0], [1, 1]])
        self.assertEqual(model.regional_demand(read("region,year,1,2\n1,2000,5,6\n2,2000,7,8\n"))["ids"], [1, 2])

    def test_objects_from_tool_to_tool(self):
        """The objects of a map keep their numbers (two cells that touch at a corner), one band keeps its name, a file
        of several bands gives them all, and a GeoPackage's table joins without its key."""
        make = Maker(self.dir)
        ids = make.raster("ids", np.array([[2, 1, 1], [1, 2, 1], [3, 3, 3]], float))
        bands = self.run_tool("stack_rename", {"INPUT_STACK": [ids, ids], "NAMES": "red, nir",
                                               "OUTPUT_STACK": str(self.dir / "two.tif")})["OUTPUT_STACK"]
        r = self.run_tool("stack_rename", {"INPUT_STACK": [bands, ids], "NAMES": "red, nir, ndvi",
                                           "OUTPUT_STACK": str(self.dir / "three.tif")})
        self.assertEqual(QgsRasterLayer(r["OUTPUT_STACK"], "three").bandCount(), 3)
        one = self.run_tool("stack_rename", {"INPUT_STACK": [ids], "NAMES": "ndvi", "OUTPUT_STACK": str(self.dir / "one.tif")})
        given = {"INPUT_MAP": ids, "INPUT_IMAGE": one["OUTPUT_STACK"], "FEATURES": "mean", "OUTPUT_MAP": "TEMPORARY_OUTPUT"}
        r = self.run_tool("objects_calc", given | {"EXPRESSION": "out twice = mean_ndvi * 2",
                                                   "OUTPUT_POLYGONS": str(self.dir / "objects.gpkg")})
        rows = self.rows(r["OUTPUT_POLYGONS"])
        self.assertEqual([(w["value"], w["cells"], w["twice"]) for w in rows], [(1, 4, 2), (2, 2, 4), (3, 3, 6)])
        r = self.run_tool("objects_join", given | {"INPUT_TABLE": r["OUTPUT_POLYGONS"], "COLUMNS": "twice",
                                                   "OUTPUT_POLYGONS": str(self.dir / "joined.gpkg")})
        self.assertEqual([w["twice"] for w in self.rows(r["OUTPUT_POLYGONS"])], [2, 4, 6])

    def test_layers_inside_a_zip(self):
        """A raster and a shapefile that QGIS reads from a zip."""
        import processing

        make = Maker(self.dir)
        ids = Path(make.raster("inside", np.array([[2, 1], [1, 2]], float)))
        shape = processing.run("native:creategrid", {"TYPE": 2, "EXTENT": ids.as_posix(), "HSPACING": 1, "VSPACING": 1,
                                                     "OUTPUT": str(self.dir / "cells.shp")})["OUTPUT"]
        with zipfile.ZipFile(self.dir / "both.zip", "w") as z:
            for f in [ids, *Path(shape).parent.glob("cells.*")]:
                z.write(f, f"data/{f.name}")
        place = f"/vsizip/{(self.dir / 'both.zip').as_posix()}/data"
        r = self.run_tool("raster_reclassify", {"INPUT_MAP": f"{place}/{ids.name}", "RULES": "2 -> 5",
                                                "OUTPUT_MAP": str(self.dir / "out.tif")})
        self.assertEqual(sorted(gdal.Open(r["OUTPUT_MAP"]).ReadAsArray().ravel().tolist()), [1, 1, 5, 5])
        r = self.run_tool("vector_buffer", {"INPUT_VECTOR": f"{place}/cells.shp", "DISTANCE": 1,
                                            "OUTPUT_VECTOR": str(self.dir / "wide.gpkg")})
        self.assertEqual(len(self.rows(r["OUTPUT_VECTOR"])), QgsVectorLayer(shape, "cells", "ogr").featureCount())

    def test_layers_of_any_name(self):
        """The names QGIS gives have spaces and accents, which the inputs of an operator have not."""
        up = np.add.outer(np.arange(20.0), np.arange(20.0))
        maps = []
        for k, (name, values) in enumerate((("Slope or aspect", up), ("Relevo (médio)", -up), ("Result", up % 7), ("Result", up % 5))):
            maps.append(QgsRasterLayer(raster(self.dir / f"any{k}.tif", values), name))
        r = self.run_tool("raster_correlation", {"INPUT_X": maps, "OUTPUT_PAIRS": str(self.dir / "pairs_any.csv"),
                                                 "OUTPUT_MATRIX": str(self.dir / "matrix_any.csv")})
        text = Path(r["OUTPUT_MATRIX"]).read_text(encoding="utf-8")
        for name in ("Slope or aspect", "Relevo (médio)", "Result", "Result 2"):
            self.assertIn(name, text)
        rows = {frozenset((w["x"], w["y"])): w for w in self.rows(r["OUTPUT_PAIRS"])}
        self.assertAlmostEqual(rows[frozenset(("Slope or aspect", "Relevo (médio)"))]["correlation"], -1)

    def test_an_expression_reads_other_layers(self):
        """The field calculator and the filter take other vector layers, a file's or in memory, by their names."""
        square = QgsGeometry.fromWkt("POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))")
        points = layer("Point", [(QgsGeometry.fromWkt(f"POINT({x} 5)"), []) for x in (5, 8, 14)])
        parks = layer("Polygon", [(square, [])])
        parks.setName("City parks")
        r = self.run_tool("vector_calc", {"INPUT_VECTOR": points, "INPUT_OTHERS": [parks, points],
                                          "EXPRESSION": "out inside = within(City_parks)\nout far = distance(City_parks)",
                                          "OUTPUT_VECTOR": str(self.dir / "inside.gpkg")})
        got = [(f["inside"], f["far"]) for f in QgsVectorLayer(r["OUTPUT_VECTOR"], "r", "ogr").getFeatures()]
        self.assertEqual([(bool(a), b) for a, b in got], [(True, 0), (True, 0), (False, 4)])
        r = self.run_tool("vector_filter", {"INPUT_VECTOR": points, "INPUT_OTHERS": [parks],
                                            "EXPRESSION": "within(City_parks)",
                                            "OUTPUT_VECTOR": str(self.dir / "kept.gpkg")})
        self.assertEqual(QgsVectorLayer(r["OUTPUT_VECTOR"], "r", "ogr").featureCount(), 2)

    def test_places_are_points_or_areas(self):
        """An input that takes a vector layer or a raster: a point and the cell it is in are the same place."""
        resistance = raster(self.dir / "resistance.tif", 1 + np.add.outer(np.arange(20), np.arange(20)) % 7, gdal.GDT_Float32)
        cell = np.zeros((20, 20))
        cell[4, 3] = 1
        area = raster(self.dir / "area.tif", cell, gdal.GDT_Byte)
        x0, dx, _, y0, _, dy = gdal.Open(str(resistance)).GetGeoTransform()
        crs = QgsRasterLayer(str(resistance), "r").crs().authid()
        self.assertEqual(crs, "EPSG:31983")
        point = layer("Point", [(QgsGeometry.fromWkt(f"POINT({x0 + 3.5 * dx} {y0 + 4.5 * dy})"), [])])
        made = {}
        for name, place in (("area", area), ("point", point)):
            for cells in (False, True):
                r = self.run_tool("accumulated_cost", {"INPUT_RESISTANCE": resistance, "INPUT_ORIGINS": place,
                                                       "SCALE": cells, "OUTPUT_MAP": str(self.dir / f"{name}{cells}.tif")})
                made[name, cells] = gdal.Open(r["OUTPUT_MAP"]).ReadAsArray()
        self.assertEqual(made["area", False][4, 3], 0)
        self.assertGreater(made["area", False].max(), 0)
        np.testing.assert_array_equal(made["area", False], made["point", False])
        np.testing.assert_allclose(made["area", False], made["area", True] * dx, rtol=1e-5)

    def test_a_matrix_keeps_its_names(self):
        """The columns of a matrix are numbers, which GDAL would read as a row of values."""
        points = np.zeros((20, 20))
        points[3, 3], points[16, 16] = 4, 7
        r = self.run_tool("circuit_pairwise", {
            "INPUT_HABITAT": raster(self.dir / "one.tif", np.ones((20, 20)), gdal.GDT_Float32),
            "INPUT_POINTS": raster(self.dir / "points.tif", points, gdal.GDT_Byte),
            "OUTPUT_RESISTANCES": "TEMPORARY_OUTPUT", "OUTPUT_CUM": str(self.dir / "cum.tif")})
        rows = self.rows(r["OUTPUT_RESISTANCES"])
        self.assertEqual([(w["id"], w["id_4"] > 0, w["id_7"] > 0) for w in rows], [(4, False, True), (7, True, False)])

        # and the next tool has the numbers back
        from terraflux_processing.base import number_columns

        back = Path(number_columns(r["OUTPUT_RESISTANCES"]))
        self.assertEqual(back.read_text(encoding="utf-8").splitlines()[0], "id,4,7")
        self.assertEqual(back.read_text(encoding="utf-8").splitlines()[1:],
                         Path(r["OUTPUT_RESISTANCES"]).read_text(encoding="utf-8").splitlines()[1:])
        pairs = self.dir / "pairs.csv"
        pairs.write_text("from,to,id_1\n1,2,3\n", encoding="utf-8")
        self.assertEqual(str(number_columns(str(pairs))), str(pairs))

    def test_a_band_and_a_table(self):
        lulc = np.ones((2, 20, 20))
        lulc[1, :, 10:] = 2
        path = raster(self.dir / "two.tif", lulc, gdal.GDT_Byte, 2)
        r = self.run_tool("metrics_class", {"INPUT_MAP": path, "BAND_MAP": 2, "METRICS": "ca, pland, np",
                                            "OUTPUT_TABLE": "TEMPORARY_OUTPUT"})
        self.assertTrue(r["OUTPUT_TABLE"].endswith(".csv"), r)
        rows = self.rows(r["OUTPUT_TABLE"])
        self.assertEqual([(w["class"], w["ca"], w["pland"], w["np"]) for w in rows], [(1, 200, 50, 1), (2, 200, 50, 1)])

    def test_the_band_that_the_form_says(self):
        """The first band of a file of several unless another is chosen, whatever the bands are called."""
        cover = np.ones((3, 20, 20))
        cover[1, :, 10:] = 2
        cover[2, :, 5:] = 3
        for names in (None, ("3", "1", "2"), ("1990", "2000", "2010")):
            path = raster(self.dir / f"bands_{names and names[0]}.tif", cover, gdal.GDT_Byte, 3)
            d = gdal.Open(path, gdal.GA_Update)
            for b, name in enumerate(names or ()):
                d.GetRasterBand(b + 1).SetDescription(name)
            d = None
            for given, classes in (({}, [1]), ({"BAND_MAP": 1}, [1]), ({"BAND_MAP": 2}, [1, 2]), ({"BAND_MAP": 3}, [1, 3]),
                                   ({"BAND_MAP": None}, [1, 1, 2, 1, 3])):
                r = self.run_tool("metrics_class", {"INPUT_MAP": path, "METRICS": "ca", "OUTPUT_TABLE": "TEMPORARY_OUTPUT",
                                                    **given})
                self.assertEqual([w["class"] for w in self.rows(r["OUTPUT_TABLE"])], classes, (names, given))

    def test_the_simulations_of_the_library(self):
        """CLUMondo and FUTURES with the settings of models the Python library saved: the maps it gives."""
        bridge = Path(__file__).parents[2] / "tests" / "data" / "bridge"
        island = Maker(self.dir).bands(bridge.parent / "inputs" / "sibuyan_drivers.tif")
        table = Maker(self.dir).table
        saved = str(bridge / "clumondo" / "model.json")
        r = self.run_tool("simulate_clumondo", {
            "INPUT_START": str(bridge / "clumondo" / "model_data" / "start.tif"), "INPUT_DRIVERS": island, "INPUT_SEED": 18,
            "SETTINGS": saved, "REGRESSIONS": saved, "TIMES": 6, "MAX_AGE": 5, "OUTPUT_MAPS": str(self.dir / "systems.tif")})
        self.assertTrue(same(r["OUTPUT_MAPS"], bridge / "clumondo" / "expected.tif"))
        data = bridge / "futures" / "model_data"
        node = json.loads((bridge / "futures" / "model.json").read_text(encoding="utf-8"))["nodes"][0]["params"]
        sizes = [[i, v] for i, of in zip(node["patch_sizes"]["ids"], node["patch_sizes"]["lists"]) for v in of]
        r = self.run_tool("simulate_futures", {
            "INPUT_LANDSCAPE": str(data / "start.tif"), "INPUT_PRESSURE": str(data / "pressure.tif"),
            "INPUT_SUBREGIONS": str(data / "subregions.tif"), "INPUT_DRIVERS": island, "INPUT_SEED": 19,
            "POTENTIAL": table("potential", ["subregion", "intercept", "devpressure", "slope", "elevation"],
                               [[1, -3.0, 0.05, -0.02, -0.001], [2, -2.5, 0.08, -0.03, -0.002]]),
            "DEMAND": table("demand", ["year", "1", "2"], [[0, 30, 20], [1, 25, 35], [2, 40, 15]]),
            "PATCH_SIZES": table("sizes", ["subregion", "size"], sizes), "NEIGHBORHOOD": 6, "COMPACTNESS_MEAN": 0.5,
            "COMPACTNESS_RANGE": 0.2, "OUTPUT_MAPS": str(self.dir / "towns.tif")})
        self.assertTrue(same(r["OUTPUT_MAPS"], bridge / "futures" / "expected.tif"))

    def test_the_drivers_of_each_class(self):
        """The step of each driver in the weights of evidence, and the drivers each class's regression takes."""
        inputs = Path(__file__).parents[2] / "tests" / "data" / "inputs"
        use, drivers = str(inputs / "sibuyan_landuse.tif"), Maker(self.dir).bands(inputs / "sibuyan_drivers.tif")
        r = self.run_tool("weights_of_evidence", {
            "INPUT_T0": use, "INPUT_T1": use, "BAND_T1": 2, "INPUT_DRIVERS": drivers, "RANGES": "dist_roads: 250, slope: 2",
            "OUTPUT_TABLE": str(self.dir / "weights.csv"), "OUTPUT_MODEL": str(self.dir / "weights.json")})
        ranges = json.loads(Path(r["OUTPUT_MODEL"]).read_text(encoding="utf-8"))
        ranges = ranges.get("ranges") or ranges
        self.assertIn("dist_roads", json.dumps(ranges))
        given = {"INPUT_LANDSCAPE": use, "INPUT_DRIVERS": drivers, "OUTPUT_SUITABILITY": str(self.dir / "fit.tif"),
                 "OUTPUT_MODEL": str(self.dir / "fit.json")}
        r = self.run_tool("suitability_logistic", given | {
            "FORMULAS": "1: elevation, slope\n2: dist_sea\n3: slope; 4: slope; 5: dist_urban"})
        model = json.loads(Path(r["OUTPUT_MODEL"]).read_text(encoding="utf-8"))
        self.assertEqual({f["class"]: f["drivers"] for f in model["fits"]}, {
            1: ["elevation", "slope"], 2: ["dist_sea"], 3: ["slope"], 4: ["slope"], 5: ["dist_urban"]})
        with self.assertRaisesRegex(Exception, "give a class and its layers"):
            self.run_tool("suitability_logistic", given | {"FORMULAS": "elevation, slope"})

    def bare(self, made, given, folder):
        """The operator run by terraflux with only the settings `given` in the form (and those an output turns on),
        its own defaults for the rest: what each output that differs from the plugin's is, or nothing."""
        from terraflux_processing import model, process
        from terraflux_processing.base import name_columns

        tool, inputs, params, outputs = made
        turned = {k for o in tool["outputs"] if o["name"] in outputs for k in o["sets"]}
        needed = {p["name"] for p in tool["params"] if p["required"]}
        params = {k: v for k, v in params.items() if k.upper() in given or k in turned | needed}
        folder.mkdir()
        again = {k: folder / Path(v).name for k, v in outputs.items()}
        (folder / "m.json").write_text(json.dumps(model.of_tool(tool, inputs, params, again)), encoding="utf-8")
        wrote = {}
        process.run(self.plugin.provider.program,
                    ["run", "m.json", "-o", "out", "--no-journal", "--messages", "json"], folder,
                    lambda: False, lambda e: e["event"] == "wrote" and wrote.update({e["output"]: folder / e["path"]}))
        for k, kind in model.left_in_the_run(tool).items():
            if k in outputs:
                again[k] = again[k] if model.as_table(kind, wrote[k], again[k]) else wrote[k]
        for o in tool["outputs"]:
            if o["kind"] == "table" and o["name"] in outputs:
                name_columns(again[o["name"]])
        return [k for k in outputs if not same(outputs[k], again[k])]

    @staticmethod
    def needed(names, given):
        """The tools named and those whose results they take."""
        found = {}

        class Done(dict):
            def __missing__(self, key):
                names.append(key)
                return Any()

        class Any(dict):
            def __missing__(self, key):
                return ""

        names = list(names)
        while names:
            name = names.pop()
            if name in found:
                continue
            found[name] = given[name]
            for v in given[name].values():
                if callable(v):
                    try:
                        v(Done())
                    except Exception:  # noqa: BLE001, S112 (it reads what the other tool wrote: the name is known by now)
                        continue
        return found

    def test_the_window_takes_the_files_a_tool_writes(self):
        """What a tool's window asks before it runs, which `processing.run` does not: each result may be temporary or a
        file of its kind."""
        context = QgsProcessingContext()
        for tool in self.plugin.provider.tools:
            made = {p.name(): p for p in self.plugin.provider.algorithm(tool["name"]).destinationParameterDefinitions()}
            for o in tool["outputs"]:
                p = made.get(f"OUTPUT_{o['name'].upper()}")
                if o["kind"] not in ("raster", "vector", "table") or p is None:
                    continue
                good = str(self.dir / f"x.{EXTENSIONS[o['kind']]}")
                for value in ("TEMPORARY_OUTPUT", good, QgsProcessingOutputLayerDefinition(good)):
                    self.assertEqual(p.isSupportedOutputValue(value, context), (True, ""), (tool["name"], o["name"], value))
                if o["kind"] == "table":
                    self.assertFalse(p.isSupportedOutputValue(str(self.dir / "x.gpkg"), context)[0])

    def test_every_tool(self):
        """Every tool of the catalogue with every output it can give, on small data; what one makes feeds the next.
        The results are those of the operator with its own defaults: the form's are the same."""
        from terraflux_processing import model, process

        folder = self.dir / "every"
        made, of_tool = [], model.of_tool
        model.of_tool = lambda *a: made.append(a) or of_tool(*a)
        self.addCleanup(setattr, model, "of_tool", of_tool)
        (folder / "future").mkdir(parents=True)
        (folder / "base").mkdir()
        tools = {t["name"]: t for t in self.plugin.provider.tools}
        given = {}
        for file in data_files():
            part = every_tool if file == "every_tool" else importlib.import_module(f"data.{file}")
            held = folder if part is every_tool else folder / file
            held.mkdir(exist_ok=True)
            more = part.build(Maker(held))
            self.assertFalse(set(given) & set(more), "tools with data in two files")
            given |= more
        if "TERRAFLUX_QGIS_DATA" in os.environ:
            self.assertFalse(set(given) - set(tools), "data of tools that are not in the catalogue")
        else:
            self.assertEqual(sorted(set(tools) - set(NOT_RUN)), sorted(given), "a tool without its data in every_tool.py or in data/")
        done, wrong, times, waiting = {}, [], {}, dict(given)

        class Later(Exception):
            pass

        class Done(dict):
            def __missing__(self, key):
                raise Later

        done = Done()
        only = os.environ.get("TERRAFLUX_QGIS_ONLY")
        if only:
            waiting = self.needed({k for k in given if only in k}, given)
        while waiting:
            ready = []
            for name, parameters in waiting.items():
                try:
                    ready.append((name, {k: v(done) if callable(v) else v for k, v in parameters.items()}))
                except Later:
                    continue
            if not ready:
                wrong.append(f"never ran, for want of others: {sorted(waiting)}")
                break
            for name, parameters in ready:
                del waiting[name]
                tool = tools[name]
                keys = {**{i["name"]: f"INPUT_{i['name'].upper()}" for i in tool["inputs"]},
                        **{p["name"]: p["name"].upper() for p in tool["params"]}}
                asked = {}
                for o in tool["outputs"]:
                    if o["kind"] in EXTENSIONS and all(keys[n] in parameters for n in o["needs"]):
                        ext = EXTENSIONS[o["kind"]]
                        asked[f"OUTPUT_{o['name'].upper()}"] = str(folder / f"{name}-{o['name']}.{ext}")
                t = time.time()
                try:
                    got = self.run_tool(name, {**parameters, **asked})
                except QgsProcessingException as e:
                    # the Linux packages are built with Ubuntu's GDAL 3.8 (README): the tool says so, nothing is wrong
                    if sys.platform == "linux" and "geodesic areas need GDAL 3.9 or later" in str(e):
                        print(f"[{name}: no geodesic areas in this GDAL] ", end="", file=sys.stderr)
                        continue
                    wrong.append(f"{name}: {str(e).strip()[-600:]}")
                    continue
                times[name] = time.time() - t
                try:
    # (a table of how long each took is never the same twice)
                    differ = [] if name == "batch_run" else self.bare(made[-1], parameters, folder / f"bare {name}")
                except process.Failed as e:
                    differ = [str(e)]
                if differ:
                    wrong.append(f"{name}: not what the operator gives with its own defaults: {', '.join(differ)}")
                for o in tool["outputs"]:
                    key = f"OUTPUT_{o['name'].upper()}"
                    if o["kind"] not in EXTENSIONS:
                        if not isinstance(got.get(key), {"number": (int, float), "text": str, "bool": bool}[o["kind"]]):
                            wrong.append(f"{name}: {o['name']} is not a {o['kind']}: {got.get(key)}")
                    elif o["kind"] == "model":
                        if key in asked and not Path(got[key]).is_file():
                            wrong.append(f"{name}: {o['name']} was not written")
                    elif key in asked:
                        layer = (QgsRasterLayer(got[key], "r") if o["kind"] == "raster" else
                                 QgsVectorLayer(got[key], "v", "ogr"))
                        if not layer.isValid():
                            wrong.append(f"{name}: {o['name']} is not a layer")
                        elif o["kind"] == "raster" and layer.width() * layer.height() == 0:
                            wrong.append(f"{name}: {o['name']} is empty")
                        elif o["kind"] == "vector" and o["geometry"] != "any":
                            kind = QgsWkbTypes.geometryDisplayString(layer.geometryType()).lower()
                            if kind != o["geometry"]:
                                wrong.append(f"{name}: {o['name']} is of {kind}, not {o['geometry']}")
                done[name] = got
                if "TERRAFLUX_QGIS_SEE" in os.environ:
                    for o in tool["outputs"]:
                        print(f"{name}.{o['name']}: {seen(got.get(f'OUTPUT_{o['name'].upper()}'))}")
        slow = sorted(times.items(), key=lambda x: -x[1])[:3]
        print(f"[{len(times)} tools in {sum(times.values()):.0f} s; the slowest "
              + ", ".join(f"{n} {s:.1f} s" for n, s in slow) + "] ", end="", file=sys.stderr)
        self.assertFalse(wrong, "\n" + "\n".join(wrong))

    def test_an_output_that_needs_a_setting(self):
        path = raster(self.dir / "one.tif", np.ones((20, 20)), gdal.GDT_Byte)
        with self.assertRaises(QgsProcessingException):
            self.run_tool("metrics_class", {"INPUT_MAP": path, "OUTPUT_MAP": str(self.dir / "m.tif")})

    def test_vectors_in_memory_and_only_those_selected(self):
        region = layer("Polygon", [(box(0, 0, 100, 100), [])])
        areas = layer("Polygon", [(box(10, 10, 30, 30), [1]), (box(35, 10, 55, 30), [2]), (box(80, 80, 90, 90), [3])],
                      "&field=id:integer")
        whole = self.run_tool("conn_protconn", {
            "INPUT_REGION": region, "INPUT_PROTECTED": areas, "DISTANCE": "1000, 10000", "DELTA": True,
            "OUTPUT_TABLE": str(self.dir / "protconn.csv"), "OUTPUT_DELTA": str(self.dir / "importância.gpkg")})
        rows = self.rows(whole["OUTPUT_TABLE"])
        self.assertEqual(len(rows), 2)
        self.assertAlmostEqual(rows[0]["Prot"], 9.0, places=6)    # 400 + 400 + 100 of 10,000 cells
        self.assertEqual(len(self.rows(whole["OUTPUT_DELTA"])), 6)    # each area at each distance
        areas.selectByExpression("id < 3")
        QgsProject.instance().addMapLayer(areas, False)
        some = self.run_tool("conn_protconn", {
            "INPUT_REGION": region, "DISTANCE": "1000", "OUTPUT_TABLE": str(self.dir / "some.csv"),
            "INPUT_PROTECTED": QgsProcessingFeatureSourceDefinition(areas.id(), True)})
        self.assertAlmostEqual(self.rows(some["OUTPUT_TABLE"])[0]["Prot"], 8.0, places=6)

    def test_several_outputs(self):
        # a river down column 10 of a valley, a dam in its middle
        r, c = np.mgrid[:41, :21]
        dem = raster(self.dir / "dem.tif", 500.0 - r + 20 * np.abs(c - 10))
        rivers = raster(self.dir / "rivers.tif", (c == 10).astype(float), gdal.GDT_Byte)
        dams = layer("Point", [(point(10, 20), ["a"])], "&field=name:string")
        out = {f"OUTPUT_{k}": str(self.dir / f"dci_{k}.{e}")
               for k, e in (("TABLE", "csv"), ("BARRIERS", "gpkg"), ("SEGMENTS", "tif"), ("REACH", "tif"))}
        got = self.run_tool("hydro_dci", {"INPUT_DEM": dem, "INPUT_STREAMS": rivers, "INPUT_BARRIERS": dams, **out})
        self.assertEqual(got, out)
        table = self.rows(out["OUTPUT_TABLE"])
        self.assertEqual((table[0]["segments"], table[0]["barriers"]), (2, 1))
        self.assertTrue(45 < table[0]["dci_p"] < 55, table)    # two halves: about 50
        self.assertEqual(len(np.unique(read(out["OUTPUT_SEGMENTS"]))), 3)
        self.assertEqual(self.rows(out["OUTPUT_BARRIERS"])[0]["name"], "a")

    def test_a_model(self):
        lulc = raster(self.dir / "m.tif", np.arange(100.0).reshape(10, 10))
        model = self.dir / "modelo.toml"
        model.write_text("""format = "terraflux/1"
[inputs.m]
kind = "map"
path = "missing.tif"
[[nodes]]
id = "double"
op = "raster.calc"
inputs = { a = "$m" }
params = { expression = "a * 2" }
[outputs.doubled]
from = "double.map"
""", encoding="utf-8")
        context = QgsProcessingContext()
        context.setProject(QgsProject.instance())
        r = self.processing.run("terraflux:run_model", {"MODEL": str(model), "VALUES": ["m", lulc],
                                                        "OUTPUT": str(self.dir / "saída")},
                                context=context, feedback=Panel())
        self.assertEqual(r["COUNT"], 1)
        np.testing.assert_array_equal(read(self.dir / "saída" / "doubled.tif"), 2 * np.arange(100).reshape(10, 10))
        self.assertEqual([d.name for d in context.layersToLoadOnCompletion().values()], ["doubled"])
        self.assertTrue(all(d.postProcessor() for d in context.layersToLoadOnCompletion().values()))

    def test_an_error_is_told(self):
        lulc = raster(self.dir / "e.tif", np.ones((10, 10)), gdal.GDT_Byte)
        with self.assertRaises(QgsProcessingException) as e:
            self.run_tool("metrics_class", {"INPUT_MAP": lulc, "METRICS": "nothing_like_it",
                                            "OUTPUT_TABLE": str(self.dir / "e.csv")})
        self.assertIn("nothing_like_it", str(e.exception))
        self.assertNotIn("node", str(e.exception))

    def test_a_cancelled_run_stops(self):
        from terraflux_processing import process

        t = time.time()
        with self.assertRaises(process.Cancelled):
            process.run(self.plugin.provider.program, ["--help"], self.dir, lambda: True, lambda *_: None)
        self.assertLess(time.time() - t, 5)


if __name__ == "__main__":
    app = QgsApplication([], False)
    app.initQgis()
    for p in (Path(QgsApplication.pkgDataPath()) / "python" / "plugins",):
        sys.path.append(str(p))
    print("QGIS", Qgis.version(), "Python", sys.version.split()[0])
    only = "Tools.test_every_tool" if "TERRAFLUX_QGIS_DATA" in os.environ else None
    if "TERRAFLUX_QGIS_TEST" in os.environ:    # (some tests alone, their names separated by commas)
        only = [f"Tools.{n}" for n in os.environ["TERRAFLUX_QGIS_TEST"].split(",")]
    result = unittest.main(exit=False, verbosity=2, defaultTest=only).result
    sys.stdout.flush()
    sys.stderr.flush()
    # (not by exitQgis: the layers a failed test's traceback holds would make it crash, and hide the failure)
    os._exit(not result.wasSuccessful())
