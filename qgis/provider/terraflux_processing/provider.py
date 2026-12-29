# SPDX-License-Identifier: GPL-3.0-or-later
"""The provider "Terraflux" of the Processing toolbox: a tool for each entry of catalog.json and "Run a model"."""

import json
from pathlib import Path

from qgis.core import (
    QgsProcessing,
    QgsProcessingOutputLayerDefinition,
    QgsProcessingParameterVectorDestination,
    QgsProcessingProvider,
    QgsProperty,
)
from qgis.PyQt.QtGui import QIcon

from .algorithm import CatalogAlgorithm
from .run_model import RunModel

HERE = Path(__file__).parent


class TerrafluxProvider(QgsProcessingProvider):
    def __init__(self, program: str):
        super().__init__()
        self.program = program
        self.tools = json.loads((HERE / "catalog.json").read_text(encoding="utf-8"))["tools"]

    def loadAlgorithms(self):
        for tool in self.tools:
            self.addAlgorithm(CatalogAlgorithm(tool, self.program))
        self.addAlgorithm(RunModel(self.program))

    def id(self):
        return "terraflux"

    def name(self):
        return "Terraflux"

    def longName(self):
        return "Terraflux: landscape ecology"

    def icon(self):
        return QIcon(str(HERE / "icon.svg"))

    def svgIconPath(self):
        return str(HERE / "icon.svg")

    # what Terraflux writes: the first of each is the temporary files'
    def supportedOutputRasterLayerExtensions(self):
        return ["tif", "tiff"]

    def supportedOutputVectorLayerExtensions(self):
        return ["gpkg", "shp", "geojson", "fgb"]

    def supportedOutputTableExtensions(self):
        return ["csv", "tsv"]

    def isSupportedOutputValue(self, value, parameter, context):
        """What the tool's window asks before it runs. QGIS looks for a table's extension among the layers' and refuses
        every .csv, even the temporary ones."""
        if not isinstance(parameter, QgsProcessingParameterVectorDestination) or parameter.hasGeometry():
            return super().isSupportedOutputValue(value, parameter, context)
        if isinstance(value, QgsProcessingOutputLayerDefinition):
            value = value.sink
        if isinstance(value, QgsProperty):
            value = value.valueAsString(context.expressionContext(), "")[0]
        if value in (None, "", QgsProcessing.TEMPORARY_OUTPUT):
            return True, ""
        kinds = self.supportedOutputTableExtensions()
        if Path(str(value)).suffix.lower().lstrip(".") in kinds:
            return True, ""
        return False, f"A table is written as {' or '.join('.' + k for k in kinds)}, not as {Path(str(value)).name}"

    def defaultVectorFileExtension(self, hasGeometry=True):
        return "gpkg" if hasGeometry else "csv"

    def supportsNonFileBasedOutput(self):
        return False
