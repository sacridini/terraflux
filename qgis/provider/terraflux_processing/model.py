# SPDX-License-Identifier: GPL-3.0-or-later
"""The Terraflux model of a tool: its files read, the operator, the results asked for written (no QGIS needed here)."""

import copy
import csv
import json
import re

READ = {"raster": ("raster.read", "raster"), "vector": ("vector.read", "vector"), "table": ("table.read", "table"),
        "model": ("ml.read", "model")}
WRITE = {"raster": ("raster.write", "value"), "vector": ("vector.write", "vector"), "table": ("table.write", "table"),
         "model": ("ml.write", "model")}
VALUES = ("number", "text", "bool")    # (what a result that is not a file can be)
PORT = re.compile(r"[^A-Za-z0-9_-]+")    # (what the name of an operator's input may not have)
YEAR = re.compile(r"(?<!\d)(?:1[89]|2[01])\d\d(?!\d)")


def of_tool(tool, inputs, params, outputs):
    """`inputs`: by name, the settings of the node that reads the file (path, layer, band); of several rasters, by the
    name of each; a number as it is; of a layer of either kind, also its `kind`. `params`: the operator's settings. `outputs`: by name, the file to write."""
    nodes, wired = [], {}
    flow = tool.get("flow")
    for i in tool["inputs"]:
        n = i["name"]
        if n not in inputs:
            continue
        given = inputs[n]
        if i["kind"] == "number":
            wired[n] = given
        elif i["kind"] in ("layers", "vectors") and flow and any(p.endswith(".*") for p in flow["inputs"][n]):
            op, port = READ["raster" if i["kind"] == "layers" else "vector"]
            wired[n] = {}
            ports = numbered([PORT.sub("_", name) for name in given], "_")
            for k, (name, node) in enumerate(zip(ports, given.values())):
                nodes.append({"id": f"in_{n}__{k + 1}", "op": op, "params": {k: v for k, v in node.items() if k != "named"}})
                wired[n][name] = f"in_{n}__{k + 1}.{port}"
        elif i["kind"] == "layers" and len(given) > 1:
            # (an input's name has only letters, digits, _ and -: any other name is given to the layer afterwards)
            again = sorted(given) if any(PORT.search(name) for name in given) else None
            of = {}
            for k, (name, node) in enumerate(given.items()):
                nodes.append({"id": f"in_{n}__{k + 1}", "op": "raster.read", "params": node})
                of[f"layer_{again.index(name):03}" if again else name] = f"in_{n}__{k + 1}.raster"
            nodes.append({"id": f"in_{n}", "op": "stack.of", "inputs": of})
            wired[n] = f"in_{n}.stack"
            if again:
                nodes.append({"id": f"in_{n}__named", "op": "stack.rename", "inputs": {"stack": wired[n]},
                              "params": {"names": again}})
                wired[n] = f"in_{n}__named.stack"
        else:
            # (one file of several bands is a series as it is)
            kind, node = i["kind"], given
            if kind == "layers":
                kind, node = "raster", next(iter(given.values()))
            elif kind == "layer":    # (a vector layer or a raster: what was given says which)
                kind, node = given["kind"], {k: v for k, v in given.items() if k != "kind"}
            op, port = READ[kind]
            called, node = node.get("named"), {k: v for k, v in node.items() if k != "named"}
            nodes.append({"id": f"in_{n}", "op": op, "params": node})
            wired[n] = f"in_{n}.{port}"
            if called:    # (a map alone, whose name counts: a stack of one)
                nodes += [{"id": f"in_{n}__one", "op": "stack.of", "inputs": {"one": wired[n]}},
                          {"id": f"in_{n}__named", "op": "stack.rename", "inputs": {"stack": f"in_{n}__one.stack"},
                           "params": {"names": [called]}}]
                wired[n] = f"in_{n}__named.stack"
    if flow:
        numbers = [o["name"] for o in tool["outputs"] if o["kind"] in VALUES]
        nodes += _of_flow(flow, wired, params, [*outputs, *numbers])
    else:
        nodes.append({"id": "tool", "op": tool["op"], "inputs": wired, "params": params})
    results = {k: f"do_{v}" for k, v in flow["results"].items()} if flow else {o["name"]: f"tool.{o['name']}" for o in tool["outputs"]}
    numbers = {}
    for o in tool["outputs"]:
        if o["kind"] in VALUES or o["name"] in outputs and o["name"] in left_in_the_run(tool):
            numbers[o["name"]] = {"from": results[o["name"]]}
        elif o["name"] in outputs:
            op, port = WRITE[o["kind"]]
            nodes.append({"id": f"out_{o['name']}", "op": op, "inputs": {port: results[o["name"]]},
                          "params": {"path": str(outputs[o["name"]])}})
    return {"format": "terraflux/1", "name": tool["title"], "nodes": nodes, "outputs": numbers}


def saved(data, where):
    """The settings in a JSON file: as they are, or, when the file is a model of Terraflux (as the Python library's
    Model.save writes them), those of its node of the operator `where` ("op", or "op:setting" for one of them)."""
    if not (isinstance(data, dict) and str(data.get("format", "")).startswith("terraflux/")):
        return data
    op, _, setting = where.partition(":")
    waiting = list(data.get("nodes", []))
    while waiting:
        node = waiting.pop(0)
        if node.get("op") == op:
            params = node.get("params", {})
            return params[setting] if setting else params
        waiting += (node.get("body") or {}).get("nodes", [])
    raise ValueError(f"the model has no node of {op}")


def left_in_the_run(tool):
    """The results the model's own outputs write, in the run's folder, by name: what each is. A table per step of a
    loop (put in one file), and what no operator writes (a demand, a Markov chain, fitted regressions...)."""
    flow = tool.get("flow", {})
    collected = {f"{node}.{name}" for node, loop in flow.get("loops", {}).items() for name in loop.get("collect", {})}
    steps = {o["name"]: "steps" for o in tool["outputs"]
             if o["kind"] == "table" and flow and flow["results"][o["name"]] in collected}
    return steps | {o["name"]: o["of"] for o in tool["outputs"] if "of" in o}


def as_table(kind, made, path):
    """What the run wrote as JSON in a table (CSV) the tools take back; False when `kind` is not one of these."""
    if kind not in TABLES_OF:
        return False
    with open(made, encoding="utf-8") as f:
        rows = TABLES_OF[kind](json.load(f))
    with open(path, "w", encoding="utf-8", newline="") as f:
        out = csv.DictWriter(f, list(rows[0]) if rows else [], lineterminator="\n")
        out.writeheader()
        out.writerows(rows)
    return True


def of_table(read, write):
    """A table's file written again in the format of another's extension."""
    return {"format": "terraflux/1", "name": "Table", "outputs": {},
            "nodes": [{"id": "read", "op": "table.read", "params": {"path": str(read)}},
                      {"id": "write", "op": "table.write", "inputs": {"table": "read.table"}, "params": {"path": str(write)}}]}


def _of_flow(flow, wired, params, asked):
    """The operators of a tool made of several: those the results asked for need, each with what it takes."""
    loops = flow.get("loops", {})
    made = {n: {"id": f"do_{n}", "op": op, "inputs": {}, "params": {}} for n, op in flow["nodes"].items()}
    made |= {n: {"id": f"do_{n}", "op": "control.repeat", "inputs": {}, "params": {}} for n in loops}

    def put(part, places, value):
        for place in places:
            node, _, name = place.partition(".")
            name, _, within = name.partition(".")
            holder = made[node]["inputs" if node in loops else part]
            if name == "*":
                holder.update(value)
            elif within:
                holder.setdefault(name, {})[within] = value
            else:
                holder[name] = copy.deepcopy(value)

    for name, other in flow.get("or_else", {}).items():
        if name not in wired and other in wired:
            wired = {**wired, name: wired[other]}
    given = {*wired, *params}
    out = {n for n, all_of in flow.get("when", {}).items()
           if any((c.lstrip("!") in given) == c.startswith("!") for c in all_of)}
    wires = {}
    for to, of in flow["wires"].items():
        found = next((w for w in ([of] if isinstance(of, str) else of) if w.partition(".")[0] not in out), None)
        if found:
            wires[to] = found
            put("inputs", [to], found if found.startswith("@") else f"do_{found}")
    for name, value in wired.items():
        put("inputs", flow["inputs"][name], value)
    for place, value in flow.get("given", {}).items():
        put("inputs", [place], value)
    for place, value in flow["fixed"].items():
        put("params", [place], value)
    for name, value in params.items():
        put("params", flow["settings"][name], value)
    needed, waiting = set(), [flow["results"][n].partition(".")[0] for n in asked]
    while waiting:
        node = waiting.pop()
        if node not in needed:
            needed.add(node)
            waiting += [of.partition(".")[0] for to, of in wires.items()
                        if to.partition(".")[0] == node and not of.startswith("@")]
            waiting += loops.get(node, {}).get("nodes", [])
    inside = {n for loop in loops.values() for n in loop["nodes"]}
    for name, loop in loops.items():
        made[name]["body"] = {"nodes": [made[n] for n in loop["nodes"]],
                              **{k: {n: f"do_{of}" for n, of in loop.get(k, {}).items()} for k in ("carry", "collect")}}
        if "until" in loop:
            made[name]["body"]["until"] = f"do_{loop['until']}"
        if not made[name]["params"]:
            del made[name]["params"]
    return [n for name, n in made.items() if name in needed and name not in inside]


def numbered(names, sep):
    """The names, the repeated ones with a number: Result, Result 2, Result 3."""
    out = []
    for name in names:
        free = (n for k in range(1, len(names) + 1) for n in [name if k == 1 else f"{name}{sep}{k}"]
                if n not in out and (k == 1 or n not in names))
        out.append(next(free))
    return out


def layer_names(named, names):
    """What each raster of an input of several is called in the series, which Terraflux orders by these names:
    "names", the layers' own, the repeated ones numbered (QGIS calls every result of a tool the same); "dates", the year in each name (when every one has one of its own); else their order."""
    if named == "names":
        return numbered(names, " ")
    if named == "dates":
        years = [YEAR.findall(n) for n in names]
        if all(years) and len({y[-1] for y in years}) == len(names):
            return [y[-1] for y in years]
    return [f"{k + 1:03}" for k in range(len(names))]


# -- what a table's file gives a setting ------------------------------------------------------------------------------

def rows(table):
    """A row as an object: [{from: 1, to: 2, cells: 40}, ...]."""
    return [{k: v for k, v in row.items() if v is not None} for row in table]


def headed(table, matrix=False):
    """The rows under the table's own names. GDAL takes a first line with a number in it (year, 1, 2) for a row of
    values, and calls the columns field_1, field_2..."""
    names = list(table[0])
    first = [table[0][k] for k in names]
    if len(table) < 2 or any(k != f"field_{i + 1}" for i, k in enumerate(names)) or None in first:
        return table
    words = [v for v in first if isinstance(v, str) and _as_number(v) is v]
    if not words and not (matrix and len(table) == len(names) + 1):    # (numbers alone: the names of a square matrix)
        return table
    said = [str(v) if isinstance(v, str) else f"{v:g}" for v in first]
    return [{n: _as_number(v) for n, v in zip(said, row.values())} for row in table[1:]]


def _as_number(v):
    if not isinstance(v, str):
        return v
    try:
        return int(v)
    except ValueError:
        pass
    try:
        return float(v)
    except ValueError:
        return v


def _class(name):
    """The class a column is of: 3, class_3, forest."""
    m = re.search(r"-?\d+$", name)
    return int(m[0]) if m else name


def demand(table):
    """The cells of each class at each step, the first the start: a column per class, and the date in one if there is."""
    dates = next((k for k in table[0] if k.lower() in ("year", "date", "time", "step")), None)
    classes = [k for k in table[0] if k != dates]
    out = {"classes": [_class(k) for k in classes], "rows": [[row[k] for k in classes] for row in table]}
    return out | ({"times": [row[dates] for row in table]} if dates else {})


def types(table):
    """CRAFTY's agent functional types, a row each: production_<service> and sensitivity_<capital> are its columns."""
    out = []
    for row in rows(table):
        kind = {"production": {}, "sensitivity": {}}
        for k, v in row.items():
            part, _, of = k.partition("_")
            if part in kind and of:
                kind[part][of] = v
            else:
                kind[k] = v
        out.append(kind)
    return out


def _region(row):
    return next((k for k in row if k.lower() in ("region", "subregion", "id")), None)


def regional_demand(table):
    """A demand per region: the rows of `demand` with the region in a column."""
    at = _region(table[0])
    if at is None:
        raise ValueError("no column named region")
    ids = list(dict.fromkeys(row[at] for row in table))
    return {"ids": ids, "demands": [{"table": demand([{k: v for k, v in row.items() if k != at} for row in table if row[at] == i])}
                                    for i in ids]}


def futures_demand(table):
    """The cells each subregion develops at each step: a column per subregion, and the year in one if there is."""
    dates = next((k for k in table[0] if k.lower() in ("year", "date", "time", "step")), None)
    regions = [k for k in table[0] if k != dates]
    out = {"subregions": [_class(k) for k in regions], "rows": [[row[k] for k in regions] for row in table]}
    return out | ({"years": [row[dates] for row in table]} if dates else {})


def futures_potential(table):
    """The coefficients of the development potential as r.futures.potential writes them: the subregion, the intercept
    and the pressure's in columns of their names, and a column per predictor."""
    names = {k.lower(): k for k in table[0]}
    at, intercept = _region(table[0]), names.get("intercept")
    pressure = next((k for low, k in names.items() if low.startswith("devpressure")), None)
    if intercept is None or pressure is None:
        raise ValueError("no columns named intercept and devpressure")
    predictors = [k for k in table[0] if k not in (at, intercept, pressure)]
    return {"ids": [row[at] for row in table] if at else None, "intercept": [row[intercept] for row in table],
            "devpressure": [row[pressure] for row in table], "predictors": predictors,
            "coefficients": [[row[k] or 0 for k in predictors] for row in table]}


def futures_patches(table):
    """The sizes of the patches, a row each, as the tool that measures them writes them; by subregion when they say it."""
    at = _region(table[0])
    ids = list(dict.fromkeys(row[at] for row in table if row[at] is not None)) if at else []
    return {"ids": ids or None, "lists": [[row["size"] for row in table if row[at] == i] for i in ids]
            or [[row["size"] for row in table]]}


def _fields(table):
    return [k for k in table[0] if k.lower() not in ("fid", "ogc_fid")]


def lists(table):
    """A list per row, of its values in the order of the columns."""
    return [[row[k] for k in _fields(table)] for row in table]


def grouped(table):
    """What the second column has for each name of the first: {species: [classes]}."""
    a, b, *_ = _fields(table)
    out = {}
    for row in table:
        out.setdefault(str(row[a]), []).append(str(row[b]))
    return out


def nested(table):
    """The first column's names, in each the second's with the number of the third: {class: {pool: stock}}."""
    a, b, c, *_ = _fields(table)
    out = {}
    for row in table:
        out.setdefault(str(row[a]), {})[str(row[b])] = row[c]
    return out


def records(table):
    """The rows without the columns they leave empty."""
    return [{k: str(v) for k, v in row.items() if v not in (None, "") and k in _fields(table)} for row in table]


def matrix(table):
    """A conversion matrix: a row and a column per class, the class of the rows in a first column when it is named."""
    names = [k for k in table[0] if k.lower() not in ("from", "class", "name")]
    return [[row[k] or 0 for k in names] for row in table]


def counts(table):
    """MOLUSCE's cross table: the cells that go from each class to each other, and the classes."""
    names = {k.lower(): k for k in table[0]}
    if not {"from", "to", "cells"} <= set(names):
        raise ValueError("its columns are from, to and cells")
    out = [{k: row[names[k]] for k in ("from", "to", "cells")} for row in table]
    return {"classes": sorted({row[k] for row in out for k in ("from", "to")}), "counts": out}


def _of_library(lib):
    ids = lib["ids"] or [None] * len(lib["lists"])
    return [{"subregion": "" if i is None else _whole(i), "size": _whole(v)} for i, sizes in zip(ids, lib["lists"])
            for v in sizes]


def _whole(v):
    return int(v) if float(v).is_integer() else v


def markov(table):
    """A chain, a row per transition: from, to, period (the rate of the whole period), step (of one step), steps."""
    classes = list(dict.fromkeys(row["from"] for row in table))
    rate = {(row["from"], row["to"]): row for row in table}

    def square(column):
        return [[(rate.get((a, b)) or {}).get(column) or 0 for b in classes] for a in classes]

    out = {"classes": classes, "single": square("period")}
    if table[0].get("steps"):
        out["steps"] = table[0]["steps"]
    return out | ({"multi": square("step")} if table[0].get("step") is not None else {})


def _of_markov(m):
    k = len(m["classes"])
    return [{"from": _whole(a), "to": _whole(b), "period": m["single"][i * k + j], "step": m["multi"][i * k + j],
             "steps": m["steps"]} for i, a in enumerate(m["classes"]) for j, b in enumerate(m["classes"])]


PATCH = ("mean", "variance", "isometry")


def patches(table):
    """The Expander's and the Patcher's settings of each transition, a row each."""
    return [{"from": row["from"], "to": row["to"], "expansion": row["expansion"],
             **{f: [row[f"{f}_{k}"] for k in PATCH] for f in ("expander", "patcher")}} for row in table]


def _of_patches(p):
    return [{"from": _whole(t["from"]), "to": _whole(t["to"]), "expansion": t["expansion"],
             **{f"{f}_{k}": v for f in ("expander", "patcher") for k, v in zip(PATCH, t[f])}} for t in p["transitions"]]


def _of_demand(d):
    return [{"year": _whole(t), **{f"class_{_whole(c)}": _whole(v) for c, v in zip(d["classes"], row)}}
            for t, row in zip(d["times"], d["table"])]


def _of_regional(parts):
    return [{"region": _whole(p["region"]), **row} for p in parts for row in _of_demand(p["demand"])]


def _of_index_lists(lists):
    """The indices of Biodiverse that are lists: a row for each of their items in each cell."""
    out = []
    for name, cells in lists.items():
        for cell, items in cells.items():
            at = dict(zip(("x", "y"), cell.split(":")))
            pairs = items.items() if isinstance(items, dict) else ((i, 1) for i in items)
            out += [{"index": name, "x": at.get("x"), "y": at.get("y"), "item": k, "value": v} for k, v in pairs]
    return out


def _of_folds(folds):
    """The records of folds that share records: a row for each record of each fold and what it is there."""
    return [{"fold": k, "record": i + 1, "use": use} for k, fold in enumerate(folds, 1)
            for use, records in zip(("train", "test"), fold.values() if isinstance(fold, dict) else fold) for i in records]


def _of_report(steps):
    """The steps of a preparation: what each did last, after the counts."""
    return [{k: s.get(k) for k in ("step", "presences", "removed", "detail")} for s in steps]


TABLES_OF = {"index_lists": _of_index_lists, "folds": _of_folds, "markov": _of_markov, "patches": _of_patches, "demand": _of_demand, "regional": _of_regional,
             "futures_library": _of_library, "report": _of_report}
OF_TABLES = {f.__name__: f for f in (rows, lists, grouped, nested, records, matrix, counts, markov, patches, demand, regional_demand, types, futures_demand, futures_potential,
                                     futures_patches)}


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


def pairs(text):
    """"marsh: wet, water: wet" as {"marsh": "wet", "water": "wet"}."""
    out = {}
    for part in (p.strip() for p in text.replace(";", ",").replace("\n", ",").split(",")):
        if part:
            name, colon, value = part.partition(":")
            if not colon or not name.strip() or not value.strip():
                raise ValueError(f"{part!r}: give the two names with a colon between them (marsh: wet, water: wet)")
            out[name.strip()] = value.strip()
    return out


def by_line(text):
    """A list of what each line says; a line alone as itself."""
    out = [line.strip() for line in text.splitlines() if line.strip()]
    return out[0] if len(out) == 1 else out


def class_lists(text):
    """"1: elevation, slope", a line for each class, as {"1": ["elevation", "slope"]}."""
    out = {}
    for line in (line.strip() for line in text.replace(";", "\n").splitlines()):
        if line:
            name, colon, values = line.partition(":")
            names = [v.strip() for v in values.split(",") if v.strip()]
            if not colon or not name.strip() or not names:
                raise ValueError(f"{line!r}: give a class and its layers (1: elevation, slope), a line for each class")
            out[name.strip()] = names
    return out


def written(text):
    """Settings written as JSON: {"edge_width": 2}."""
    try:
        out = json.loads(text)
    except ValueError as e:
        raise ValueError(f"it is not JSON, such as {{\"edge_width\": 2}} ({e})") from None
    if not isinstance(out, dict):
        raise ValueError('it is not an object of JSON, such as {"edge_width": 2}')  # noqa: TRY004
    return out


# the edits of objects drawn as lines or points: what each feature asks for
DRAWN = {"merge_lines": lambda xy: {"merge": xy}, "cut_lines": lambda xy: {"cut": xy},
         "delete_points": lambda xy: {"delete": xy[0], "into": "none"},
         "absorb_points": lambda xy: {"delete": xy[0], "into": "neighbour"}}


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
