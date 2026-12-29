# SPDX-License-Identifier: GPL-3.0-or-later
"""The QGIS plugin tested in a QGIS without a window, with the terraflux installed (or TERRAFLUX_EXE).

    python-qgis-ltr.bat qgis\\tests\\run.py        (Windows, from QGIS's bin folder)
    python3 qgis/tests/run.py                     (Linux, with python3-qgis)
"""

import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
os.environ.setdefault("TERRAFLUX_QGIS_TOOLS", str(HERE.parent / "provider"))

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
    QgsProject,
    QgsRectangle,
    QgsVectorLayer,
)

gdal.UseExceptions()
CELL, ORIGIN = 100.0, (200000.0, 7500000.0)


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

    def test_the_cost_of_another_process(self):
        path = raster(self.dir / "tiny.tif", np.ones((5, 5)), gdal.GDT_Byte)
        t = time.time()
        for _ in range(3):
            self.run_tool("metrics_class", {"INPUT_MAP": path, "METRICS": "ca",
                                            "OUTPUT_TABLE": str(self.dir / "tiny.csv")})
        each = (time.time() - t) / 3
        print(f"[{each:.2f} s for a tool on 25 cells] ", end="", file=sys.stderr)
        self.assertLess(each, 3)

    def test_a_band_and_a_table(self):
        lulc = np.ones((2, 20, 20))
        lulc[1, :, 10:] = 2
        path = raster(self.dir / "two.tif", lulc, gdal.GDT_Byte, 2)
        r = self.run_tool("metrics_class", {"INPUT_MAP": path, "BAND_MAP": 2, "METRICS": "ca, pland, np",
                                            "OUTPUT_TABLE": "TEMPORARY_OUTPUT"})
        self.assertTrue(r["OUTPUT_TABLE"].endswith(".csv"), r)
        rows = self.rows(r["OUTPUT_TABLE"])
        self.assertEqual([(w["class"], w["ca"], w["pland"], w["np"]) for w in rows], [(1, 200, 50, 1), (2, 200, 50, 1)])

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

    def test_an_error_is_told(self):
        lulc = raster(self.dir / "e.tif", np.ones((10, 10)), gdal.GDT_Byte)
        with self.assertRaises(QgsProcessingException) as e:
            self.run_tool("metrics_class", {"INPUT_MAP": lulc, "METRICS": "nothing_like_it",
                                            "OUTPUT_TABLE": str(self.dir / "e.csv")})
        self.assertIn("nothing_like_it", str(e.exception))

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
    result = unittest.main(exit=False, verbosity=2).result
    app.exitQgis()
    sys.exit(not result.wasSuccessful())
