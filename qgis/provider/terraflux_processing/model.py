# SPDX-License-Identifier: GPL-3.0-or-later
"""The Terraflux model of a tool: its files read, the operator, the results asked for written (no QGIS needed here)."""

READ = {"raster": ("raster.read", "raster"), "vector": ("vector.read", "vector"), "table": ("table.read", "table")}
WRITE = {"raster": ("raster.write", "value"), "vector": ("vector.write", "vector"), "table": ("table.write", "table")}


def of_tool(tool, inputs, params, outputs):
    """`inputs`: by name, the settings of the node that reads it (path, layer, band); `params`: the operator's
    settings; `outputs`: by name, the file to write."""
    nodes = []
    wired = {}
    for i in tool["inputs"]:
        if i["name"] in inputs:
            op, port = READ[i["kind"]]
            node = f"in_{i['name']}"
            nodes.append({"id": node, "op": op, "params": inputs[i["name"]]})
            wired[i["name"]] = f"{node}.{port}"
    nodes.append({"id": "tool", "op": tool["op"], "inputs": wired, "params": params})
    for o in tool["outputs"]:
        if o["name"] in outputs:
            op, port = WRITE[o["kind"]]
            nodes.append({"id": f"out_{o['name']}", "op": op, "inputs": {port: f"tool.{o['name']}"},
                          "params": {"path": str(outputs[o["name"]])}})
    return {"format": "terraflux/1", "name": tool["title"], "nodes": nodes}


def listed(text):
    """"1, 2, forest" as a list, its numbers as numbers."""
    out = []
    for part in (p.strip() for p in text.replace(";", ",").split(",")):
        if not part:
            continue
        try:
            v = float(part)
            out.append(int(v) if v.is_integer() else v)
        except ValueError:
            out.append(part)
    return out
