"""A ```tfqgisrun block of a tutorial: one tool of the QGIS plugin as the reader fills it, and what it gives.

    tool: fragmentation_fad          # its name in the plugin's catalogue
    id: fad                          # to use its results in a later block of the page
    with:                            # what the reader fills: inputs and settings; the rest keep their defaults
      map: input.tif                 # a file the page links, or "@id.output", a result of an earlier block
      window: 27
      map_band: 2                  # the band of that file (the form's advanced "Map: band"); without it, the first
    make: [classes, stats]           # the results asked for (without it, those made by default)
    save: { map: canopy.tif }        # a result saved with a name of its own, that a later expression calls it by
    expect:                          # what comes out, checked by tools/check_qgis_blocks.py
      stats: |                       # a table: CSV, the first column finds the row; numbers to the digits written
        window,intact,average
        27,7.35,73.54
      classes: |                     # a map: how many cells have each value (more than 300 values: measure,value with
        value,cells                  #  cells, min, mean and max; a map of several bands: band,cells,min,mean,max)
        6,31000
      index: 32.5                    # a number

The labels, the group and the kinds come from the catalogue, so the page always says what the form says. The same code
the page shows for QGIS's Python console is what the check runs.
"""

from __future__ import annotations

import csv
import html
import io
import json
import pathlib

CATALOG = pathlib.Path(__file__).resolve().parents[2] / "qgis" / "provider" / "terraflux_processing" / "catalog.json"
KEYS = {"tool", "id", "with", "make", "save", "expect"}
FILES = ("raster", "vector", "table", "model")


class Wrong(Exception):
    pass


def tools() -> dict:
    return {t["name"]: t for t in json.loads(CATALOG.read_text(encoding="utf-8"))["tools"]}


class Step:
    """A block, read against the catalogue and the blocks before it (`before`, by id)."""

    def __init__(self, spec: dict, catalog: dict, before: dict):
        if set(spec) - KEYS:
            raise Wrong(f"unknown keys {sorted(set(spec) - KEYS)}")
        name = spec.get("tool")
        if name not in catalog:
            raise Wrong(f"no tool {name!r} in the QGIS plugin")
        self.tool, self.id, self.before = catalog[name], spec.get("id", name), before
        if self.id in before:
            raise Wrong(f"two blocks with the id {self.id!r}")
        fields = {f["name"]: (f, part) for part in ("inputs", "params") for f in self.tool[part]}
        for f in self.tool["inputs"]:    # (the band of a raster is a field of the form, which the catalogue leaves out)
            if f["kind"] == "raster" and "no_band" not in f:
                fields[f["name"] + "_band"] = ({"name": f["name"], "label": f"{f['label']}: band", "kind": "band",
                                                "required": False, "advanced": True}, "params")
        self.filled = []    # (the field, whether an input, the value)
        for key, value in (spec.get("with") or {}).items():
            if key not in fields:
                raise Wrong(f"{name} has no field {key!r}")
            field, part = fields[key]
            if field["kind"] == "choice" and str(value) not in field["choices"]:
                raise Wrong(f"{name}: {key} is one of {field['choices']}, not {value!r}")
            self.filled.append((field, part == "inputs", value))
        given = {f["name"] for f, _, _ in self.filled}
        lost = [f["name"] for f, _ in fields.values() if f["required"] and f["name"] not in given and f.get("default") is None]
        if lost:
            raise Wrong(f"{name}: required and not given: {lost}")
        outputs = {o["name"]: o for o in self.tool["outputs"]}
        asked = spec.get("make")
        unknown = (set(asked or ()) | set(spec.get("expect") or ())) - set(outputs)
        if unknown:
            raise Wrong(f"{name} has no result {sorted(unknown)}")
        self.made = [o for o in outputs.values() if (o["create"] if asked is None else o["name"] in asked)]
        self.asked = asked is not None
        self.save = spec.get("save") or {}
        if set(self.save) - {o["name"] for o in self.made if o["kind"] in FILES}:
            raise Wrong(f"{name}: a result is saved and not made: {sorted(self.save)}")
        self.expect = {}
        for key, what in (spec.get("expect") or {}).items():
            if outputs[key]["kind"] in FILES:
                if outputs[key] not in self.made:
                    raise Wrong(f"{name}: {key} is expected and not made")
                if not isinstance(what, int):    # (a number alone: how many rows)
                    what = [[c.strip() for c in row] for row in csv.reader(io.StringIO(what)) if row]
            self.expect[key] = (outputs[key], what)
        self.sources(lambda found: found)

    def sources(self, of):
        """The fields that take an earlier result, checked: `of(place)` for each."""
        for field, is_input, value in self.filled:
            for v in value if isinstance(value, list) else [value]:
                if isinstance(v, str) and v.startswith("@"):
                    of(self.source(v))

    def source(self, place: str):
        """The earlier block and the result that `@id.output` names."""
        step, _, output = place[1:].partition(".")
        found = self.before.get(step)
        made = next((o for o in found.made if o["name"] == output), None) if found else None
        if made is None:
            raise Wrong(f"{place} is no result of an earlier block")
        return found, made

    def files(self) -> list:
        """The files of the page that the fields take."""
        return [v for _, is_input, value in self.filled if is_input
                for v in (value if isinstance(value, list) else [value]) if isinstance(v, str) and not v.startswith("@")]

    def code(self) -> str:
        """The call for QGIS's Python console."""
        def text(v, is_input):
            if is_input and isinstance(v, list):
                return "[" + ", ".join(text(x, True) for x in v) + "]"
            if isinstance(v, str) and v.startswith("@"):
                step, made = self.source(v)
                return f'{step.id}["OUTPUT_{made["name"].upper()}"]'
            if isinstance(v, list):    # (a list is text in the form)
                v = ", ".join(str(x) for x in v)
            if isinstance(v, (bool, int, float)):
                return repr(v)
            return json.dumps(str(v), ensure_ascii=False)

        lines = []
        for field, is_input, value in self.filled:
            key = f"INPUT_{field['name'].upper()}" if is_input else field["name"].upper()
            if field["kind"] == "band":
                key = f"BAND_{key}"
            if field["kind"] in ("choice", "list", "text", "value") and not isinstance(value, list):
                value = str(value)
            lines.append(f'    "{key}": {text(value, is_input)},')
        lines += [f'    "OUTPUT_{o["name"].upper()}": "{self.save.get(o["name"], "TEMPORARY_OUTPUT")}",'
                  for o in self.made if o["kind"] in FILES]
        return f'{self.id} = processing.run("terraflux:{self.tool["name"]}", {{\n' + "\n".join(lines) + "\n})"


def render(step: Step, first: bool, highlight) -> str:
    """The block as the reader sees it: where the tool is, what to fill, what comes out, the console's code."""
    esc = lambda t: html.escape(str(t))

    def shown(field, is_input, value):
        if isinstance(value, bool):
            return "ticked" if value else "not ticked"
        if isinstance(value, str) and value.startswith("@"):
            of, made = step.source(value)
            return f"<em>{esc(made['label'])}</em>, from <em>{esc(of.tool['title'])}</em>"
        if is_input and isinstance(value, list):
            return ", ".join(shown(field, True, v) for v in value)
        text = ", ".join(str(v) for v in value) if isinstance(value, list) else str(value)
        return f"<code>{esc(text)}</code>"

    rows = "".join(
        f"<tr><th scope='row'>{esc(f['label'])}{'<small>advanced</small>' if f.get('advanced') else ''}</th>"
        f"<td>{shown(f, is_input, v)}</td></tr>" for f, is_input, v in step.filled)
    made = [o for o in step.made if o["kind"] in FILES]
    off = [o for o in made if not o["create"]]
    results = ", ".join(f"<em>{esc(o['label'])}</em>"
                        + (f", saved as <code>{esc(step.save[o['name']])}</code>" if o["name"] in step.save else "") for o in made)
    if off:
        results += " (choose where to save " + ", ".join(f"<em>{esc(o['label'])}</em>" for o in off) + ": skipped by default)"
    out = [f"<figure class='qg-run'><div class='qg-head'><span class='qg-path'>Processing Toolbox › Terraflux › "
           f"{esc(step.tool['group'])}</span><strong>{esc(step.tool['title'])}</strong></div>"
           f"<table class='qg-form'><tbody>{rows}"
           + (f"<tr class='qg-out'><th scope='row'>Results</th><td>{results}</td></tr>" if results else "") + "</tbody></table>"]
    for output, what in step.expect.values():
        if isinstance(what, int) and output["kind"] in FILES:
            many = f"{what:,} " + ("features" if output["kind"] == "vector" else "rows")
            out.append(f"<div class='qg-got'><span>{esc(output['label'])}: <strong>{many}</strong></span></div>")
        elif output["kind"] in FILES:
            head = "".join(f"<th>{esc(c).replace('_', '_<wbr>')}</th>" for c in what[0])
            body = "".join("<tr>" + "".join(f"<td>{esc(c)}</td>" for c in row) + "</tr>" for row in what[1:])
            out.append(f"<div class='qg-got'><span>{esc(output['label'])}</span><div class='table-scroll'><table><thead><tr>"
                       f"{head}</tr></thead><tbody>{body}</tbody></table></div></div>")
        else:
            out.append(f"<div class='qg-got'><span>{esc(output['label'])}: <strong>{esc(what)}</strong></span></div>")
    code = ("import processing\n\n" if first else "") + step.code()
    out.append(f"<details class='qg-code'><summary>In QGIS's Python console</summary>{highlight(code, 'python')}</details></figure>")
    return "".join(out)
