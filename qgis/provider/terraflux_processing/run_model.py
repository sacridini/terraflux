# SPDX-License-Identifier: GPL-3.0-or-later
""""Run a model": a model made in Terraflux run from QGIS, its results added to the project."""

from pathlib import Path

from qgis.core import (
    QgsProcessingContext,
    QgsProcessingException,
    QgsProcessingOutputNumber,
    QgsProcessingParameterBoolean,
    QgsProcessingParameterFile,
    QgsProcessingParameterFolderDestination,
    QgsProcessingParameterMatrix,
    QgsProcessingParameterString,
)

from .base import TerrafluxAlgorithm, tell_types
from .words import tr

LAYERS = (".tif", ".tiff", ".gpkg", ".shp", ".geojson", ".fgb", ".csv")


class RunModel(TerrafluxAlgorithm):
    def createInstance(self):
        return RunModel(self.program)

    def name(self):
        return "run_model"

    def displayName(self):
        return tr("Run a Terraflux model")

    def tags(self):
        return ["model", "toml", "workflow", "scenario", "Run a Terraflux model"]

    def shortHelpString(self):
        return tr("<p>Runs a model made in Terraflux (.toml or .json) and adds its outputs to the project.</p>"
                  "<p><b>Values to replace</b>: an input of the model and the file or value to give it, or a node's "
                  "setting (<code>node.setting</code>) and its value. A layer's file can be given by its path.</p>"
                  "<p><b>Scenario</b>: the name of one of the model's scenarios.</p>"
                  "<p><b>Output folder</b>: where the model's outputs and its manifest are written.</p>")

    def initAlgorithm(self, configuration=None):
        self.addParameter(QgsProcessingParameterFile("MODEL", tr("Model"),
                                                     fileFilter=tr("Terraflux models") + " (*.toml *.json)"))
        self.addParameter(QgsProcessingParameterMatrix("VALUES", tr("Values to replace"), numberRows=0,
                                                       headers=[tr("Input or node.setting"), tr("File or value")],
                                                       defaultValue=[], optional=True))
        self.addParameter(QgsProcessingParameterString("SCENARIO", tr("Scenario"), optional=True))
        self.addParameter(QgsProcessingParameterBoolean("LOAD", tr("Add the outputs to the project"),
                                                        defaultValue=True))
        self.addParameter(QgsProcessingParameterFolderDestination("OUTPUT", tr("Output folder")))
        self.addOutput(QgsProcessingOutputNumber("COUNT", tr("Files written")))

    def processAlgorithm(self, parameters, context, feedback):
        model = Path(self.parameterAsFile(parameters, "MODEL", context))
        if not model.is_file():
            raise QgsProcessingException(tr("No model at {path}.", path=model))
        out = Path(self.parameterAsString(parameters, "OUTPUT", context))
        out.mkdir(parents=True, exist_ok=True)
        args = ["run", model, "-o", out]
        cells = [str(v).strip() for v in self.parameterAsMatrix(parameters, "VALUES", context)]
        for name, value in zip(cells[::2], cells[1::2]):
            if name:
                args += ["--set", f"{name}={value}"]
        scenario = self.parameterAsString(parameters, "SCENARIO", context).strip()
        if scenario:
            args += ["--scenario", scenario]
        with self.workspace() as folder:
            files = self.terraflux([*args, "--styles", folder], model.parent, feedback)
        if files is None:
            return {}
        for file in files.values():
            if file.suffix.lower() == ".csv":
                tell_types(file)
        if self.parameterAsBool(parameters, "LOAD", context):
            for name, file in files.items():
                if file.suffix.lower() in LAYERS:
                    context.addLayerToLoadOnCompletion(
                        str(file), QgsProcessingContext.LayerDetails(name, context.project(), name))
                    self.paint(str(file), self.styles.get(name), name, context)
        return {"OUTPUT": str(out), "COUNT": len(files)}
