"""The model of "Terraflux in QGIS", made and run with QGIS's own Python:

    "C:/Program Files/QGIS 3.34.14/bin/python-qgis-ltr.bat" website/figures/getting-started/qgis_model.py

It writes website/static/data/tutorials/getting-started/terraflux-in-qgis/forest-pattern.model3, runs it on the
tutorial's clc.tif, and prints the cells of each class. terraflux: TERRAFLUX_EXE, else target/release.
"""

import os
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[3]
SITE = ROOT / "website" / "static" / "data" / "tutorials" / "getting-started"
sys.path.insert(0, str(ROOT / "qgis" / "provider"))

from qgis.core import QgsApplication, QgsVectorLayer
from qgis.PyQt.QtCore import QPointF, QSizeF

app = QgsApplication([], False)
app.initQgis()
sys.path.insert(0, QgsApplication.pkgDataPath() + "/python/plugins")

import processing
from processing.core.Processing import Processing
from qgis.core import (
    QgsProcessingModelAlgorithm,
    QgsProcessingModelChildAlgorithm,
    QgsProcessingModelChildParameterSource,
    QgsProcessingModelOutput,
    QgsProcessingModelParameter,
    QgsProcessingParameterNumber,
    QgsProcessingParameterRasterLayer,
)
from terraflux_processing.provider import TerrafluxProvider

Processing.initialize()
provider = TerrafluxProvider(os.environ.get("TERRAFLUX_EXE") or str(ROOT / "target" / "release" / "terraflux.exe"))
QgsApplication.processingRegistry().addProvider(provider)

of_input = lambda n: [QgsProcessingModelChildParameterSource.fromModelParameter(n)]
of_step = lambda n, o: [QgsProcessingModelChildParameterSource.fromChildOutput(n, o)]
fixed = lambda v: [QgsProcessingModelChildParameterSource.fromStaticValue(v)]

model = QgsProcessingModelAlgorithm("Forest pattern", "Forest")
for d, x in [(QgsProcessingParameterRasterLayer("land_cover", "Land cover"), 230),
                            (QgsProcessingParameterNumber("edge_width", "Edge width", defaultValue=2, minValue=1), 560)]:
    p = QgsProcessingModelParameter(d.name())
    p.setPosition(QPointF(x, 70))
    p.setSize(QSizeF(210, 32))
    model.addModelParameter(d, p)

steps = [
    ("forest", "terraflux:raster_reclassify", "Reclassify by rules", (230, 190),
     {"INPUT_MAP": of_input("land_cover"), "RULES": fixed("23..25 -> 2; * -> 1")}, None),
    ("pattern", "terraflux:landscape_mspa", "Morphological pattern analysis (MSPA)", (400, 310),
     {"INPUT_MAP": of_step("forest", "OUTPUT_MAP"), "EDGE_WIDTH": of_input("edge_width")}, ("Pattern", "OUTPUT_MAP", (760, 340))),
    ("count", "native:rasterlayeruniquevaluesreport", "Raster layer unique values report", (400, 440),
     {"INPUT": of_step("pattern", "OUTPUT_MAP"), "BAND": fixed(1)}, ("Cells of each class", "OUTPUT_TABLE", (760, 470))),
]
for name, tool, title, at, given, result in steps:
    c = QgsProcessingModelChildAlgorithm(tool)
    c.setChildId(name)
    c.setDescription(title)
    c.setPosition(QPointF(*at))
    c.setSize(QSizeF(270, 40))
    for key, source in given.items():
        c.addParameterSources(key, source)
    if result:
        o = QgsProcessingModelOutput(result[0], result[0])
        o.setChildId(name)
        o.setChildOutputName(result[1])
        o.setPosition(QPointF(*result[2]))
        o.setSize(QSizeF(210, 32))
        c.setModelOutputs({result[0]: o})
    model.addChildAlgorithm(c)

wrong = model.validate()
wrong = wrong[1] if isinstance(wrong, tuple) and not wrong[0] else None
if wrong:
    sys.exit(f"the model is not right: {wrong}")
file = SITE / "terraflux-in-qgis" / "forest-pattern.model3"
file.parent.mkdir(parents=True, exist_ok=True)
if not model.toFile(str(file)):
    sys.exit(f"could not write {file}")

read = QgsProcessingModelAlgorithm()
read.fromFile(str(file))
read.initAlgorithm()
given = {}
for d in read.parameterDefinitions():
    given[d.name()] = {"land_cover": f"/vsizip/{(SITE / 'getting-started.zip').as_posix()}/clc.tif",
                       "edge_width": 2}.get(d.name(), "TEMPORARY_OUTPUT")
done = processing.run(read, given)
table = next(v for k, v in done.items() if "class" in k.lower())
for f in (table if isinstance(table, QgsVectorLayer) else QgsVectorLayer(str(table), "t", "ogr")).getFeatures():
    print(f.attributes())
sys.stdout.flush()
os._exit(0)
