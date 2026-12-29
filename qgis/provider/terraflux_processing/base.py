# SPDX-License-Identifier: GPL-3.0-or-later
"""What every tool shares: terraflux run with the panel's messages, its folder of work made and removed."""

import csv
import math
import re
import shutil
import tempfile
from contextlib import contextmanager
from pathlib import Path

from osgeo import gdal, ogr
from qgis.core import (
    QgsProcessingAlgorithm,
    QgsProcessingException,
    QgsProcessingLayerPostProcessorInterface,
    QgsProcessingUtils,
)
from qgis.PyQt.QtGui import QIcon
from qgis.PyQt.QtXml import QDomDocument

from . import process

_CSVT = {ogr.OFTInteger: "Integer", ogr.OFTInteger64: "Integer64", ogr.OFTReal: "Real"}


def name_columns(table):
    """Names for the columns a table calls by a number (the pairs of a matrix: id, 1.0, 3.0): id_1, id_3. GDAL takes a
    first line with a number for a row of values, and the columns would be field_1, field_2... `number_columns` gives a
    tool that takes the table the numbers back."""
    if Path(table).suffix.lower() != ".csv":
        return
    with open(table, encoding="utf-8", newline="") as f:
        head = next(csv.reader([f.readline()]), [])
        named = [h if not _number(h) else f"{head[0]}_{float(h):g}" if k and not _number(head[0]) else f"column_{float(h):g}"
                 for k, h in enumerate(head)]
        if named == head:
            return
        rest = f.read()
    with open(table, "w", encoding="utf-8", newline="") as f:
        csv.writer(f, lineterminator="\n").writerow(named)
        f.write(rest)


def number_columns(table):
    """The table a tool reads: itself, or a copy with the numbers `name_columns` took from its columns' names."""
    if Path(table).suffix.lower() != ".csv":
        return table
    with open(table, encoding="utf-8-sig", errors="replace", newline="") as f:
        head = next(csv.reader([f.readline()]), [])
        named = [h.rpartition("_") for h in head]
        back = [n if stem in ((head[0], "column") if k else ("column",)) and _number(n) else h
                for k, (h, (stem, _, n)) in enumerate(zip(head, named))]
        if back == head:
            return table
        rest = f.read()
    copy = QgsProcessingUtils.generateTempFilename(Path(table).name)
    with open(copy, "w", encoding="utf-8", newline="") as f:
        csv.writer(f, lineterminator="\n").writerow(back)
        f.write(rest)
    return copy


def _number(text):
    try:
        return math.isfinite(float(text))
    except ValueError:
        return False


def tell_types(table):
    """The types of a CSV's columns in the .csvt beside it, which GDAL and QGIS read: without it every number is text."""
    name_columns(table)
    try:
        d = gdal.OpenEx(str(table), gdal.OF_VECTOR, allowed_drivers=["CSV"],
                        open_options=["AUTODETECT_TYPE=YES", "AUTODETECT_SIZE_LIMIT=0"])
    except RuntimeError:
        return
    if d is None:
        return
    fields = d.GetLayer(0).GetLayerDefn()
    kinds = [_CSVT.get(fields.GetFieldDefn(i).GetType(), "String") for i in range(fields.GetFieldCount())]
    d = None
    Path(table).with_suffix(".csvt").write_text(",".join(f'"{k}"' for k in kinds) + "\n", encoding="ascii")


# (QGIS does not keep the Python objects: without this they would be gone before the layers are loaded)
_painters = []


class Styled(QgsProcessingLayerPostProcessorInterface):
    """Gives a map, once QGIS has loaded it, the colours and the classes' names it has in Terraflux. A style chosen
    by the user for this output (Processing's "Edit rendering styles for outputs") is left alone."""

    def __init__(self, qml, algorithm, output):
        super().__init__()
        self.qml, self.algorithm, self.output = qml, algorithm, output
        _painters.append(self)

    def postProcessLayer(self, layer, context, feedback):
        if self in _painters:
            _painters.remove(self)
        if not self._chosen():
            document = QDomDocument()
            document.setContent(self.qml)
            layer.importNamedStyle(document)
            layer.triggerRepaint()

    def _chosen(self):
        try:
            from processing.core.RenderingStyles import RenderingStyles
        except ImportError:
            return False
        return bool(RenderingStyles.getStyle(self.algorithm, self.output))


VECTORS = {".gpkg", ".geojson", ".json", ".shp", ".fgb", ".parquet"}
SITE = "https://sacridini.github.io/terraflux/"


class TerrafluxAlgorithm(QgsProcessingAlgorithm):
    def __init__(self, program):
        super().__init__()
        self.program = program

    def icon(self):
        return QIcon(self.svgIconPath())

    def svgIconPath(self):
        return str(Path(__file__).parent / "icon.svg")

    def helpUrl(self):
        return SITE

    def canExecute(self):
        if Path(self.program).is_file():
            return True, ""
        return False, f"Terraflux is no longer at {self.program}. Reload the plugin, or install Terraflux again."

    @contextmanager
    def workspace(self):
        folder = Path(tempfile.mkdtemp(prefix="terraflux_", dir=QgsProcessingUtils.tempFolder()))
        try:
            yield folder
        finally:
            shutil.rmtree(folder, ignore_errors=True)

    def terraflux(self, args, folder, feedback):
        """Runs terraflux: the files of the model's outputs, by name; None when the user cancelled it. The styles
        told (`--styles`) are in `self.styles`: their text by the output, or the node, that wrote the map."""

        wrote = {}
        self.styles = {}

        def hear(e):
            kind = e["event"]
            if kind == "progress":
                feedback.setProgress(100 * e["share"])
                feedback.setProgressText(f"{self.step(e['at'])}: {e['text']}")
            elif kind == "warning":
                feedback.pushWarning(e["message"])
            elif kind == "wrote":
                wrote[e["output"]] = Path(folder, e["path"])
            elif kind == "style":
                self.styles[e["output"]] = Path(folder, e["path"]).read_text(encoding="utf-8")
            elif kind == "done":
                feedback.pushInfo(f"Terraflux: {e['seconds']:.1f} s")
            elif kind == "line":
                feedback.pushInfo(e["text"])

        try:
            process.run(self.program, [*args, "--messages", "json"], folder, feedback.isCanceled, hear)
        except process.Cancelled:
            return None
        except process.Failed as e:
            # (the node's place in the model made here says nothing to whoever filled in a form)
            raise QgsProcessingException(re.sub(r'^(\w+: )?node "(tool|do_\w+)": ', "", str(e))) from None
        return wrote

    def paint(self, path, style, output, context):
        """The map in the file `path` loaded in the colours of a style, when it is to be loaded; lines and points over
        the maps, and not under them."""
        if not context.willLoadLayerOnCompletion(path):
            return
        details = context.layerToLoadOnCompletionDetails(path)
        if Path(path).suffix.lower() in VECTORS:
            details.layerSortKey = 1    # (the highest is the first of the panel)
        if style:
            details.setPostProcessor(Styled(style, self.id(), output))

    def step(self, at):
        """How the panel calls a node of the model that runs."""
        return at
