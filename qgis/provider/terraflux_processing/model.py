# SPDX-License-Identifier: GPL-3.0-or-later
"""The Terraflux model of a tool: its files read, the operator, the results asked for written (no QGIS needed here)."""

import re

READ = {"raster": ("raster.read", "raster"), "vector": ("vector.read", "vector"), "table": ("table.read", "table"),
        "model": ("ml.read", "model")}
WRITE = {"raster": ("raster.write", "value"), "vector": ("vector.write", "vector"), "table": ("table.write", "table"),
         "model": ("ml.write", "model")}
VALUES = ("number", "text", "bool")    # (what a result that is not a file can be)
YEAR = re.compile(r"(?<!\d)(?:1[89]|2[01])\d\d(?!\d)")


def of_tool(tool, inputs, params, outputs):
    """`inputs`: by name, the settings of the node that reads the file (path, layer, band); of several rasters, by the
    name of each; a number as it is. `params`: the operator's settings. `outputs`: by name, the file to write."""
    nodes, wired = [], {}
    for i in tool["inputs"]:
        n = i["name"]
        if n not in inputs:
            continue
        given = inputs[n]
        if i["kind"] == "number":
            wired[n] = given
        elif i["kind"] == "layers" and len(given) > 1:
            of = {}
            for k, (name, node) in enumerate(given.items()):
                nodes.append({"id": f"in_{n}__{k + 1}", "op": "raster.read", "params": node})
                of[name] = f"in_{n}__{k + 1}.raster"
            nodes.append({"id": f"in_{n}", "op": "stack.of", "inputs": of})
            wired[n] = f"in_{n}.stack"
        else:
            # (one file of several bands is a series as it is)
            op, port = READ["raster" if i["kind"] == "layers" else i["kind"]]
            node = next(iter(given.values())) if i["kind"] == "layers" else given
            nodes.append({"id": f"in_{n}", "op": op, "params": node})
            wired[n] = f"in_{n}.{port}"
    flow = tool.get("flow")
    if flow:
        numbers = [o["name"] for o in tool["outputs"] if o["kind"] in VALUES]
        nodes += _of_flow(flow, wired, params, [*outputs, *numbers])
    else:
        nodes.append({"id": "tool", "op": tool["op"], "inputs": wired, "params": params})
    results = {k: f"do_{v}" for k, v in flow["results"].items()} if flow else {o["name"]: f"tool.{o['name']}" for o in tool["outputs"]}
    numbers = {}
    for o in tool["outputs"]:
        if o["kind"] in VALUES:
            numbers[o["name"]] = {"from": results[o["name"]]}
        elif o["name"] in outputs:
            op, port = WRITE[o["kind"]]
            nodes.append({"id": f"out_{o['name']}", "op": op, "inputs": {port: results[o["name"]]},
                          "params": {"path": str(outputs[o["name"]])}})
    return {"format": "terraflux/1", "name": tool["title"], "nodes": nodes, "outputs": numbers}


def _of_flow(flow, wired, params, asked):
    """The operators of a tool made of several: those the results asked for need, each with what it takes."""
    made = {n: {"id": f"do_{n}", "op": op, "inputs": {}, "params": {}} for n, op in flow["nodes"].items()}

    def put(part, places, value):
        for place in places:
            node, _, name = place.partition(".")
            made[node][part][name] = value

    for to, of in flow["wires"].items():
        put("inputs", [to], f"do_{of}")
    for name, value in wired.items():
        put("inputs", flow["inputs"][name], value)
    for place, value in flow["fixed"].items():
        put("params", [place], value)
    for name, value in params.items():
        put("params", flow["settings"][name], value)
    needed, waiting = set(), [flow["results"][n].partition(".")[0] for n in asked]
    while waiting:
        node = waiting.pop()
        if node not in needed:
            needed.add(node)
            waiting += [of.partition(".")[0] for to, of in flow["wires"].items() if to.partition(".")[0] == node]
    return [n for name, n in made.items() if name in needed]


def layer_names(named, names):
    """What each raster of an input of several is called in the series, which Terraflux orders by these names:
    "names", the layers' own; "dates", the year in each name (when every one has one of its own); else their order."""
    if named == "names":
        if len(set(names)) < len(names):
            raise ValueError(f"two layers have the same name: {', '.join(names)}")
        return list(names)
    if named == "dates":
        years = [YEAR.findall(n) for n in names]
        if all(years) and len({y[-1] for y in years}) == len(names):
            return [y[-1] for y in years]
    return [f"{k + 1:03}" for k in range(len(names))]


def number(text):
    v = float(text)
    return int(v) if v.is_integer() else v


def listed(text):
    """"1, 2, forest" as a list, its numbers as numbers."""
    out = []
    for part in (p.strip() for p in text.replace(";", ",").split(",")):
        if part:
            try:
                out.append(number(part))
            except ValueError:
                out.append(part)
    return out


def by_class(text):
    """"1: 120, 2: 35" as {"1": 120, "2": 35}; a number alone as itself."""
    if ":" not in text:
        try:
            return number(text)
        except ValueError:
            raise ValueError(f"{text!r} is not a number, nor numbers by class (1: 120, 2: 35)") from None
    out = {}
    for part in (p.strip() for p in text.replace(";", ",").split(",")):
        if not part:
            continue
        name, _, value = part.partition(":")
        try:
            out[name.strip()] = number(value)
        except ValueError:
            raise ValueError(f"{part!r}: give a class and its number (1: 120, 2: 35)") from None
    return out
