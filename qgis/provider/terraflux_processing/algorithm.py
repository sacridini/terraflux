# SPDX-License-Identifier: GPL-3.0-or-later
"""A tool of the catalogue: its form made from the entry, its run a small model that terraflux runs."""

import html
import json
import os
import shutil
from pathlib import Path

from qgis.core import (
    QgsCoordinateTransform,
    QgsProcessingException,
    QgsProcessingOutputBoolean,
    QgsProcessingOutputNumber,
    QgsProcessingOutputString,
    QgsProcessingParameterBand,
    QgsProcessingParameterBoolean,
    QgsProcessingParameterEnum,
    QgsProcessingParameterFeatureSource,
    QgsProcessingParameterField,
    QgsProcessingParameterFile,
    QgsProcessingParameterFileDestination,
    QgsProcessingParameterMapLayer,
    QgsProcessingParameterMultipleLayers,
    QgsProcessingParameterNumber,
    QgsProcessingParameterRasterDestination,
    QgsProcessingParameterRasterLayer,
    QgsProcessingParameterString,
    QgsProcessingParameterVectorDestination,
    QgsProcessingUtils,
    QgsRasterLayer,
)
from qgis.PyQt.QtCore import QVariant

from . import compat, model
from .base import (
    ARCHIVES,
    TerrafluxAlgorithm,
    number_columns,
    out_of_archive,
    tell_types,
)

VALUES = {"number": QgsProcessingOutputNumber, "text": QgsProcessingOutputString, "bool": QgsProcessingOutputBoolean}
MODELS = "Fitted models (*.json)"
VECTORS = ["gpkg", "shp", "geojson", "fgb"]    # (what Terraflux reads as it is; the first is written)


def _input(name):
    return f"INPUT_{name.upper()}"


def _whole(path):
    """The full path of a file named from the folder of the session (the Python console's `"map.tif"`): Terraflux runs in
    another. What is no file here (GDAL's NETCDF:..., /vsicurl/...) stays as it is, but for a file in an archive (a layer
    dragged from a zip), which is taken out of it."""
    if path and path.startswith(ARCHIVES):
        return out_of_archive(path)
    return os.path.abspath(path) if path and os.path.exists(path) else path


def _band(name):
    return f"BAND_{name.upper()}"


def _output(name):
    return f"OUTPUT_{name.upper()}"


def _plain(v):
    """A field's value as a number when it is one (a CSV without its types gives text), None for a missing one."""
    if v is None or (hasattr(v, "isNull") and v.isNull()) or v == "":
        return None
    try:
        return model.number(v)
    except (TypeError, ValueError):
        return str(v)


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
        parts.append(f"<p><a href=\"{t['url']}\">The method and its references</a> (Terraflux's operator "
                     f"<code>{t['op']}</code>)</p>")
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
                if "no_band" not in i:
                    bands.append(i)
            elif i["kind"] in ("layers", "vectors"):
                kind = compat.RASTER if i["kind"] == "layers" else compat.GEOMETRY[i["geometry"]]
                self._add(QgsProcessingParameterMultipleLayers(key, i["label"], kind, optional=optional), i["doc"])
            elif i["kind"] == "layer":
                self._add(QgsProcessingParameterMapLayer(key, i["label"], optional=optional,
                                                         types=[compat.GEOMETRY[i["geometry"]], compat.RASTER]), i["doc"])
            elif i["kind"] == "number":
                self._add(QgsProcessingParameterNumber(key, i["label"], compat.INTEGER if i.get("whole") else compat.DOUBLE,
                                                       i.get("default"), optional and "default" not in i), i["doc"])
            elif i["kind"] == "model":
                self._add(QgsProcessingParameterFile(key, i["label"], optional=optional, fileFilter=MODELS), i["doc"])
            else:
                kind = compat.VECTOR if i["kind"] == "table" else compat.GEOMETRY[i["geometry"]]
                self._add(QgsProcessingParameterFeatureSource(key, i["label"], [kind], optional=optional), i["doc"])
        for p in self.tool["params"]:
            self._add(self._setting(p), p["doc"], p["advanced"])
        for i in bands:
            every = "every_band" in i
            self._add(QgsProcessingParameterBand(_band(i["name"]), f"{i['label']}: band", None if every else 1,
                                                 _input(i["name"]), optional=True),
                      "The band read. Not set: every band, together." if every else
                      "The band read, the first by default. Not set: the tool runs for every band, where it can.", True)
        # (the first result made by default is the tool's; any other can be skipped)
        main = next((o["name"] for o in self.tool["outputs"] if o["create"] and o["kind"] not in VALUES), None)
        for o in self.tool["outputs"]:
            key, optional = _output(o["name"]), o["name"] != main
            if o["kind"] in VALUES:
                self.addOutput(VALUES[o["kind"]](key, o["label"]))
                continue
            if o["kind"] == "raster":
                p = QgsProcessingParameterRasterDestination(key, o["label"], optional=optional,
                                                            createByDefault=o["create"])
            elif o["kind"] == "model":
                p = QgsProcessingParameterFileDestination(key, o["label"], MODELS, optional=optional,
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
        if p["kind"] == "field":
            return QgsProcessingParameterField(key, label, default, _input(p["of"]), optional=optional)
        if p["kind"] in ("file", "folder", "json"):
            return QgsProcessingParameterFile(key, label, compat.FOLDER if p["kind"] == "folder" else compat.FILE,
                                              optional=optional)
        if p["kind"] == "new_file":
            return QgsProcessingParameterFileDestination(key, label, optional=optional)
        if p["kind"] in model.DRAWN:
            kind = compat.VECTOR_POINT if p["kind"].endswith("points") else compat.VECTOR_LINE
            return QgsProcessingParameterFeatureSource(key, label, [kind], optional=optional)
        if p["kind"] == "table" or p["kind"] in model.OF_TABLES:
            return QgsProcessingParameterFeatureSource(key, label, [compat.VECTOR], optional=optional)
        return QgsProcessingParameterString(key, label, default, p.get("lines", False) or p["kind"] in ("by_line", "class_lists"), optional)

    # -- the run ----------------------------------------------------------------------------------------------------

    def _read(self, i, parameters, context, feedback):
        """The settings of the node that reads an input; None when it was not given."""
        key = _input(i["name"])
        if parameters.get(key, i.get("default")) in (None, ""):
            return None
        if i["kind"] == "number":
            return (self.parameterAsInt if i.get("whole") else self.parameterAsDouble)(parameters, key, context)
        if i["kind"] == "model":
            return {"path": _whole(self.parameterAsFile(parameters, key, context))}
        if i["kind"] in ("layers", "vectors"):
            layers = self.parameterAsLayerList(parameters, key, context) or []
            if not layers:
                return None
            if i["kind"] == "vectors":
                return dict(zip(model.layer_names("names", [layer.name() for layer in layers]),
                                [self._layer_file(i, layer, context, feedback) for layer in layers]))
            nodes = [self._file(i, layer) for layer in layers]
            named = i["named"]
            if len(layers) == 1 and layers[0].bandCount() == 1 and named == "names":
                nodes[0]["named"] = layers[0].name()    # (a map alone goes by its name as well)
            if len(layers) > 1 and named == "bands":
                nodes = [node | ({"band": f"#{b + 1}"} if layer.bandCount() > 1 else {})
                         for node, layer in zip(nodes, layers) for b in range(layer.bandCount())]
                layers = [layer for layer in layers for _ in range(layer.bandCount())]
            if named == "dates" and any(p["name"] in ("times", "dates") and self._value(p, parameters, context, feedback)
                                        for p in self.tool["params"]):
                named = "order"    # (the dates given are those of the maps as listed)
            names = model.layer_names(named, [layer.name() for layer in layers])
            if len(names) > 1:
                feedback.pushInfo(f"{i['label']}: " + ", ".join(f"{n} = {v.name()}" for n, v in zip(names, layers)))
            return dict(zip(names, nodes))
        if i["kind"] == "layer":
            layer = self.parameterAsLayer(parameters, key, context)
            if layer is None:
                raise QgsProcessingException(f"{i['label']}: the layer could not be read.")
            if isinstance(layer, QgsRasterLayer):
                return self._file(i, layer) | {"kind": "raster"}
            return self._features(key, False, parameters, context, feedback) | {"kind": "vector"}
        if i["kind"] == "raster":
            layer = self.parameterAsRasterLayer(parameters, key, context)
            if layer is None:
                raise QgsProcessingException(self.invalidRasterError(parameters, key))
            node, band = self._file(i, layer), 1
            if "no_band" in i:
                return node
            if layer.bandCount() > 1:
                band = parameters.get(_band(i["name"]), None if "every_band" in i else 1)
                if band in (None, "") or isinstance(band, QVariant) and band.isNull():
                    return node
                band = self.parameterAsInt(parameters, _band(i["name"]), context)
                node["band"] = f"#{band}"
            # (of an image, one band keeps its name: that of the objects' attributes, mean_ndvi)
            name = layer.bandName(band).partition(": ")[2] if "every_band" in i else ""
            return node | ({"named": name} if name else {})
        return self._features(key, i["kind"] == "table", parameters, context, feedback)

    @staticmethod
    def _file(i, layer):
        if layer.providerType() != "gdal":
            raise QgsProcessingException(f"{i['label']}: {layer.name()} is not a raster file (it comes from "
                                         f"{layer.providerType()}). Save it as a file first.")
        return {"path": _whole(layer.source())}

    @staticmethod
    def _layer_file(i, layer, context, feedback):
        """The settings that read a vector layer of several; one in memory or filtered is written to a file first."""
        path, name = QgsProcessingUtils.convertToCompatibleFormatAndLayerName(
            layer, False, "layer", VECTORS, VECTORS[0], context, feedback)
        if not path:
            raise QgsProcessingException(f"{i['label']}: {layer.name()} could not be read.")
        return {"path": _whole(path), "layer": name} if name else {"path": _whole(path)}

    def _features(self, key, table, parameters, context, feedback):
        """The settings that read a layer or a table. One in memory, filtered or with only the selected features is
        written to a temporary file first."""
        formats = ["csv", "tsv"] if table else VECTORS
        path, layer = self.parameterAsCompatibleSourceLayerPathAndLayerName(parameters, key, context, formats,
                                                                           formats[0], feedback)
        if not path:
            raise QgsProcessingException(self.invalidSourceError(parameters, key))
        path = _whole(path)
        if table:    # (the key of a GeoPackage is no column of its table)
            source = self.parameterAsVectorLayer(parameters, key, context)
            keyed = source is not None and source.storageType() == "GPKG" and _whole(source.source()) != path
            return {"path": number_columns(path, drop="fid" if keyed else None)}
        return {"path": path, "layer": layer} if layer else {"path": path}

    def _keep(self, kind, made, wanted, folder, feedback):
        """A result the run left in its folder, put where the user wants it."""
        if model.as_table(kind, made, folder / "table.csv"):
            made = folder / "table.csv"
        if wanted.suffix.lower() in (made.suffix.lower(), ".csv"):
            wanted.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(made, wanted)
            return
        file = folder / "table.json"
        file.write_text(json.dumps(model.of_table(made, wanted), ensure_ascii=False), encoding="utf-8")
        self.terraflux(["run", file, "-o", folder / "output", "--no-journal"], folder, feedback)

    def _value(self, p, parameters, context, feedback):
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
        if p["kind"] == "table":
            return self._features(key, True, parameters, context, feedback)["path"]
        if p["kind"] == "file":
            return _whole(self.parameterAsFile(parameters, key, context)) or None
        if p["kind"] == "new_file":
            return os.path.abspath(self.parameterAsFileOutput(parameters, key, context))
        if p["kind"] == "path":
            return os.path.abspath(self.parameterAsString(parameters, key, context))
        if p["kind"] == "folder":    # (also one not made yet, or a pattern of files)
            path = self.parameterAsFile(parameters, key, context)
            return path if not path or path.startswith("/vsi") else os.path.abspath(path)
        if p["kind"] == "json":
            if not self.parameterAsFile(parameters, key, context):
                return None
            try:
                data = json.loads(Path(self.parameterAsFile(parameters, key, context)).read_text(encoding="utf-8"))
                return model.saved(data, p["saved"]) if "saved" in p else data
            except (KeyError, OSError, ValueError) as e:
                raise QgsProcessingException(f"{p['label']}: {e}") from None
        if p["kind"] in model.DRAWN:
            return self._drawn(p, parameters, context)
        if p["kind"] in model.OF_TABLES:
            if not p["required"] and parameters.get(key) in (None, ""):
                return None
            source = self.parameterAsSource(parameters, key, context)
            if source is None:
                raise QgsProcessingException(self.invalidSourceError(parameters, key))
            names = [f.name() for f in source.fields()]
            rows = [{n: _plain(v) for n, v in zip(names, f.attributes())} for f in source.getFeatures()]
            if not rows:
                raise QgsProcessingException(f"{p['label']}: the table has no rows.")
            try:
                return model.OF_TABLES[p["kind"]](model.headed(rows, p["kind"] == "matrix"))
            except (KeyError, ValueError) as e:
                raise QgsProcessingException(f"{p['label']}: {e}") from None
        text = self.parameterAsString(parameters, key, context).strip()
        if p["kind"] in ("by_class", "class_lists", "pairs", "written", "by_line") and text:
            try:
                return getattr(model, p["kind"])(text)
            except ValueError as e:
                raise QgsProcessingException(f"{p['label']}: {e}") from None
        if p["kind"] in ("list", "value"):
            values = model.listed(text)
            return (values[0] if p["kind"] == "value" and len(values) == 1 else values) if values else None
        return text or None

    def _drawn(self, p, parameters, context):
        """The edits that lines or points ask for, in the coordinates of the raster they are drawn over."""
        source = self.parameterAsSource(parameters, p["name"].upper(), context)
        if source is None:
            return None
        over = self.parameterAsRasterLayer(parameters, _input(p["of"]), context)
        to = QgsCoordinateTransform(source.sourceCrs(), over.crs(), context.transformContext())
        out = []
        for f in source.getFeatures():
            shape = f.geometry()
            if shape.isNull():
                continue
            shape.transform(to)
            for part in shape.asGeometryCollection() if shape.isMultipart() else [shape]:
                out.append(model.DRAWN[p["kind"]]([[v.x(), v.y()] for v in part.vertices()]))
        return out or None

    def step(self, at):
        part, _, name = at.partition("__")[0].partition("_")
        among = {"in": self.tool["inputs"], "out": self.tool["outputs"]}.get(part, [])
        label = next((e["label"] for e in among if e["name"] == name), None)
        if label is None:
            return self.tool["title"]
        return f"Reading {label}" if part == "in" else f"Writing {label}"

    def processAlgorithm(self, parameters, context, feedback):
        t = self.tool
        inputs = {i["name"]: self._read(i, parameters, context, feedback) for i in t["inputs"]}
        params = {p["name"]: self._value(p, parameters, context, feedback) for p in t["params"]}
        files = {"model": self.parameterAsFileOutput}
        outputs = {o["name"]: files.get(o["kind"], self.parameterAsOutputLayer)(parameters, _output(o["name"]), context)
                   for o in t["outputs"]
                   if o["kind"] not in VALUES and parameters.get(_output(o["name"])) not in (None, "")}
        inputs, params, outputs = ({k: v for k, v in d.items() if v not in (None, "")}
                                   for d in (inputs, params, outputs))
        if not outputs and all(o["kind"] not in VALUES for o in t["outputs"]):
            raise QgsProcessingException("No output was asked for.")
        for o in t["outputs"]:
            if o["name"] in outputs:
                params.update(o["sets"])
            if o["name"] in outputs and any(n not in inputs and n not in params for n in o["needs"]):
                labels = {e["name"]: e["label"] for e in [*t["params"], *t["inputs"]]}
                raise QgsProcessingException(f"{o['label']} needs: {', '.join(labels[n] for n in o['needs'])}.")
        with self.workspace() as folder:
            file = folder / "tool.json"
            # (Terraflux runs in another folder. The paths in `outputs` stay as given: QGIS knows its layers by them)
            files = {k: os.path.abspath(v) for k, v in outputs.items()}
            file.write_text(json.dumps(model.of_tool(t, inputs, params, files), ensure_ascii=False, indent=1),
                            encoding="utf-8")
            wrote = self.terraflux(["run", file, "-o", folder / "output", "--styles", folder / "styles", "--no-journal"],
                                   folder, feedback)
            if wrote is None:
                return {}
            for name, kind in model.left_in_the_run(t).items():
                if name in outputs:
                    self._keep(kind, wrote.pop(name), Path(outputs[name]), folder, feedback)
            numbers = {k: v.read_text(encoding="utf-8") for k, v in wrote.items()}
            numbers = {k: v if wrote[k].suffix == ".txt" else json.loads(v) for k, v in numbers.items()}
        for o in t["outputs"]:
            if o["kind"] == "table" and o["name"] in outputs:
                tell_types(outputs[o["name"]])
        feedback.setProgress(100)
        for name, path in outputs.items():
            self.paint(path, self.styles.get(f"out_{name}"), _output(name), context)
        for o in t["outputs"]:
            if o["name"] in numbers:
                feedback.pushInfo(f"{o['label']}: {numbers[o['name']]}")
        written = {p["name"].upper(): params[p["name"]] for p in t["params"] if p["kind"] == "new_file" and p["name"] in params}
        return written | {_output(k): v if k in numbers else str(v) for k, v in {**outputs, **numbers}.items()}
