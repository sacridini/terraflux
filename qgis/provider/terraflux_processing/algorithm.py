# SPDX-License-Identifier: GPL-3.0-or-later
"""A tool of the catalogue: its form made from the entry, its run a small model that terraflux runs."""

import html
import json

from qgis.core import (
    QgsProcessingException,
    QgsProcessingParameterBand,
    QgsProcessingParameterBoolean,
    QgsProcessingParameterEnum,
    QgsProcessingParameterFeatureSource,
    QgsProcessingParameterNumber,
    QgsProcessingParameterRasterDestination,
    QgsProcessingParameterRasterLayer,
    QgsProcessingParameterString,
    QgsProcessingParameterVectorDestination,
)

from . import compat, model
from .base import TerrafluxAlgorithm, tell_types


def _input(name):
    return f"INPUT_{name.upper()}"


def _band(name):
    return f"BAND_{name.upper()}"


def _output(name):
    return f"OUTPUT_{name.upper()}"


class CatalogAlgorithm(TerrafluxAlgorithm):
    def __init__(self, tool, program):
        super().__init__(program)
        self.tool = tool

    def createInstance(self):
        return CatalogAlgorithm(self.tool, self.program)

    def name(self):
        return self.tool["name"]

    def displayName(self):
        return self.tool["title"]

    def group(self):
        return self.tool["group"]

    def groupId(self):
        return self.tool["group_id"]

    def tags(self):
        return [self.tool["op"], *self.tool["tags"]]

    def shortDescription(self):
        return self.tool["help"]

    def helpUrl(self):
        return self.tool["url"]

    def shortHelpString(self):
        t = self.tool
        parts = [f"<p>{html.escape(t['help'])}</p>"]
        for title, rows in (("Inputs", t["inputs"]), ("Settings", t["params"]), ("Outputs", t["outputs"])):
            if rows:
                items = "".join(f"<p><b>{html.escape(r['label'])}</b>: {html.escape(r['doc'])}</p>" for r in rows)
                parts.append(f"<h3>{title}</h3>{items}")
        parts.append(f"<p>Terraflux's operator: <code>{t['op']}</code></p>")
        return "".join(parts)

    # -- the form ---------------------------------------------------------------------------------------------------

    def _add(self, p, doc="", advanced=False):
        if advanced:
            p.setFlags(p.flags() | compat.ADVANCED)
        p.setHelp(doc)
        self.addParameter(p)

    def initAlgorithm(self, configuration=None):
        bands = []
        for i in self.tool["inputs"]:
            key, optional = _input(i["name"]), not i["required"]
            if i["kind"] == "raster":
                self._add(QgsProcessingParameterRasterLayer(key, i["label"], optional=optional), i["doc"])
                bands.append(i)
            else:
                kind = compat.VECTOR if i["kind"] == "table" else compat.GEOMETRY[i["geometry"]]
                self._add(QgsProcessingParameterFeatureSource(key, i["label"], [kind], optional=optional), i["doc"])
        for p in self.tool["params"]:
            self._add(self._setting(p), p["doc"], p["advanced"])
        for i in bands:
            self._add(QgsProcessingParameterBand(_band(i["name"]), f"{i['label']}: band", 1, _input(i["name"]),
                                                 optional=True), "The band read (the first by default).", True)
        for o in self.tool["outputs"]:
            key, optional = _output(o["name"]), not o["create"]
            if o["kind"] == "raster":
                p = QgsProcessingParameterRasterDestination(key, o["label"], optional=optional,
                                                            createByDefault=o["create"])
            else:
                kind = compat.VECTOR if o["kind"] == "table" else compat.GEOMETRY[o["geometry"]]
                p = QgsProcessingParameterVectorDestination(key, o["label"], kind, optional=optional,
                                                            createByDefault=o["create"])
            self._add(p, o["doc"])

    @staticmethod
    def _setting(p):
        key, label, default = p["name"].upper(), p["label"], p.get("default")
        optional = not p["required"] and default is None    # (with a default there is always a value: not "[optional]")
        if p["kind"] == "bool":
            return QgsProcessingParameterBoolean(key, label, defaultValue=default, optional=optional)
        if p["kind"] == "choice":
            return QgsProcessingParameterEnum(key, label, p["choices"], defaultValue=default, optional=optional,
                                              usesStaticStrings=True)
        if p["kind"] in ("integer", "number"):
            q = QgsProcessingParameterNumber(key, label, compat.INTEGER if p["kind"] == "integer" else compat.DOUBLE,
                                             default, optional)
            if "min" in p:
                q.setMinimum(p["min"])
            if "max" in p:
                q.setMaximum(p["max"])
            return q
        return QgsProcessingParameterString(key, label, defaultValue=default, optional=optional)

    # -- the run ----------------------------------------------------------------------------------------------------

    def _read(self, i, parameters, context, feedback):
        """The settings of the node that reads an input; None when it was not given."""
        key = _input(i["name"])
        if parameters.get(key) in (None, ""):
            return None
        if i["kind"] == "raster":
            layer = self.parameterAsRasterLayer(parameters, key, context)
            if layer is None:
                raise QgsProcessingException(self.invalidRasterError(parameters, key))
            if layer.providerType() != "gdal":
                raise QgsProcessingException(f"{i['label']}: {layer.name()} is not a raster file (it comes from "
                                             f"{layer.providerType()}). Save it as a file first.")
            node = {"path": layer.source()}
            band = self.parameterAsInt(parameters, _band(i["name"]), context)
            if band > 1:
                node["band"] = str(band - 1)
            return node
        # a layer in memory, filtered or with only the selected features is written to a temporary file first
        table = i["kind"] == "table"
        formats = ["csv", "tsv"] if table else ["gpkg", "shp", "geojson", "fgb"]
        path, layer = self.parameterAsCompatibleSourceLayerPathAndLayerName(parameters, key, context, formats,
                                                                           formats[0], feedback)
        if not path:
            raise QgsProcessingException(self.invalidSourceError(parameters, key))
        return {"path": path, "layer": layer} if layer and not table else {"path": path}

    def _value(self, p, parameters, context):
        """A setting's value for the operator; None when it was not given."""
        key = p["name"].upper()
        if parameters.get(key, p.get("default")) in (None, ""):
            return None
        if p["kind"] == "bool":
            return self.parameterAsBool(parameters, key, context)
        if p["kind"] == "integer":
            return self.parameterAsInt(parameters, key, context)
        if p["kind"] == "number":
            return self.parameterAsDouble(parameters, key, context)
        if p["kind"] == "choice":
            v = self.parameterAsEnumString(parameters, key, context)
            return int(v) if p.get("whole") else v
        text = self.parameterAsString(parameters, key, context).strip()
        return (model.listed(text) or None) if p["kind"] == "list" else (text or None)

    def step(self, at):
        part, _, name = at.partition("_")
        among = {"in": self.tool["inputs"], "out": self.tool["outputs"]}.get(part, [])
        label = next((e["label"] for e in among if e["name"] == name), None)
        if label is None:
            return self.tool["title"]
        return f"Reading {label}" if part == "in" else f"Writing {label}"

    def processAlgorithm(self, parameters, context, feedback):
        t = self.tool
        inputs = {i["name"]: self._read(i, parameters, context, feedback) for i in t["inputs"]}
        params = {p["name"]: self._value(p, parameters, context) for p in t["params"]}
        outputs = {o["name"]: self.parameterAsOutputLayer(parameters, _output(o["name"]), context)
                   for o in t["outputs"] if parameters.get(_output(o["name"])) not in (None, "")}
        inputs, params, outputs = ({k: v for k, v in d.items() if v not in (None, "")}
                                   for d in (inputs, params, outputs))
        if not outputs:
            raise QgsProcessingException("No output was asked for.")
        for o in t["outputs"]:
            if o["name"] in outputs and any(n not in inputs and n not in params for n in o["needs"]):
                raise QgsProcessingException(f"{o['label']} needs: {', '.join(o['needs'])}.")
        with self.workspace() as folder:
            file = folder / "tool.json"
            file.write_text(json.dumps(model.of_tool(t, inputs, params, outputs), ensure_ascii=False, indent=1),
                            encoding="utf-8")
            if self.terraflux(["run", file, "-o", folder / "output", "--no-journal"], folder, feedback) is None:
                return {}
        for o in t["outputs"]:
            if o["kind"] == "table" and o["name"] in outputs:
                tell_types(outputs[o["name"]])
        feedback.setProgress(100)
        return {_output(k): str(v) for k, v in outputs.items()}
