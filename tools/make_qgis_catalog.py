# SPDX-License-Identifier: GPL-3.0-or-later
"""The catalogue of the QGIS plugin's tools, qgis/provider/terraflux_processing/catalog.json: qgis/tools/*.toml (what
a person reviewed) joined with the operators' signatures, their labels in the application and their subjects.

    python tools/make_qgis_catalog.py [--ops ops.json] [--files a,b] [--check]

--ops: the output of `terraflux ops --json` (default website/data/ops.json). --check: fail when the catalogue in the
repository is not the one made now, or when an operator is neither in a tool nor in qgis/tools/left_out.toml, and
write nothing.
"""

import argparse
import json
import re
import sys
import unicodedata
from pathlib import Path

import tomllib

ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / "qgis" / "provider" / "terraflux_processing" / "catalog.json"
TOOLS = ROOT / "qgis" / "tools"
LEFT_OUT = "left_out.toml"
FILES = {"map": "raster", "raster": "raster", "stack": "raster", "vector": "vector", "table": "table",
         "ml_model": "model"}
# the operators that take every band of their rasters: their tools offer no band
EVERY_BAND = ("raster.clip", "raster.convert", "raster.fill", "raster.match", "raster.reproject", "raster.resample")
# the operators that read the values of their `like` too, not only its grid
LIKE_READ = ("segment.from_vector", "prioritize.refine")
# what a result in memory is written as: a table (model.py makes it), or a file only Terraflux reads
WRITTEN = {"index_lists": "table", "folds": "table", "tables": "table", "agents": "table", "futures_library": "table", "markov": "table", "demand": "table", "regional": "table", "patches": "table", "report": "table", "glm": "model", "woe": "model"}
KEYS = {"op", "name", "title", "help", "tags", "shown", "hidden", "create", "names", "docs", "defaults", "kinds", "geometry",
        "limits", "needs", "output_names", "output_docs", "output_geometry", "shared", "group", "layers", "renamed",
        "kinds_inputs", "sets", "skip", "only", "only_outputs",
        "fields", "required", "kinds_outputs", "extra", "said", "saved", "lines", "drawn", "choices"}
FLOW = {"nodes", "wires", "fixed", "inputs", "settings", "results", "optional", "main", "loops", "or_else", "when", "given"}
# the settings a table's file gives, in the shape the operator reads (model.py makes it)
OF_TABLES = ("rows", "lists", "grouped", "nested", "records", "matrix", "counts", "markov", "patches", "demand", "regional_demand", "types", "futures_demand", "futures_potential", "futures_patches")
# the settings drawn on the map, over an input (`drawn`)
DRAWN = ("merge_lines", "cut_lines", "delete_points", "absorb_points")
KINDS = ("bool", "choice", "integer", "number", "list", "value", "text", "by_class", "class_lists", "table", "field", "file", "folder", "new_file", "path",
         "json", "pairs", "written", "by_line", *OF_TABLES, *DRAWN)
SITE = "https://sacridini.github.io/terraflux"


def slug(text: str) -> str:
    text = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[-\s]+", "-", re.sub(r"[^\w\s-]", "", text)).strip("-")


def subject(op: str, subjects: list) -> str:
    """The operator's subject in Terraflux: by its name, else by its prefix."""
    for key in (op, op.split(".")[0]):
        for s in subjects:
            if key in s["prefixes"]:
                return s["title"]
    raise SystemExit(f"{op}: no subject in website/data/subjects.json")


def words(name: str) -> str:
    text = name.replace("_", " ")
    return text[0].upper() + text[1:]


def default_of(p: dict):
    """The default a setting's help tells: "(default 7)", "8 (default)"; None when it tells none."""
    doc = p["doc"]
    if p["type"] == "bool":
        m = re.search(r"\bdefault:? (true|false)|\((true|false)\)", doc)
        return None if m is None else (m[1] or m[2]) == "true"
    if p.get("choices"):
        found = [c for c in p["choices"] if re.search(rf"(?<![\w.]){re.escape(c)} \(default|default:? {re.escape(c)}\b", doc)]
        return found[0] if len(found) == 1 else None
    if p["type"] in ("number", "integer"):
        m = re.search(r"\(default:? (-?\d+(?:\.\d+)?)(?=[);:, ])|(?<!\w)\((-?\d+(?:\.\d+)?)\)", doc)
        if m:
            v = float(m[1] or m[2])
            return int(v) if p["type"] == "integer" else v
    return None


def whole(tool: dict, shared: dict, among: set) -> dict:
    """The tool with what it takes from the shared groups (only what the operator has); its own entries win."""
    out = dict(tool)
    for name in tool.get("shared", []):
        for key, given in shared[name].items():
            if isinstance(given, dict):
                out[key] = {**{k: v for k, v in given.items() if k in among}, **out.get(key, {})}
            else:
                out[key] = [n for n in given if n in among] + [n for n in out.get(key, []) if n not in given]
    return out


# what the layers of an input of several are called, told in its help
ORDERS = {"names": ". Each layer goes by its name.",
          "dates": ". The year in each layer's name is its date (land_2010); without one, the order of the list counts.",
          "order": ".",
          "bands": ". Of a file of several bands, every one."}
DATES = "The maps' dates, separated by commas, in the order of the list. Empty: the year in each layer's name."


def extra(name: str, kind: str) -> dict:
    """An input the operator takes by any name (a map of raster.calc's expression)."""
    return {"name": name, "type": kind, "required": False, "doc": ""}


def flowing(tool: dict, flows: dict) -> dict:
    """The tool with the flow it is made on (`flow`): the operators around its own, which is the node `do`. What the
    tool says itself wins; a node of the flow set to "" is not there, nor what is wired to it."""
    if "flow" not in tool:
        return tool
    if tool["flow"] not in flows:
        raise SystemExit(f"{tool['op']}: no flow named {tool['flow']}")
    made = {"main": "do", **flows[tool["flow"]], **{k: v for k, v in tool.items() if k != "flow"}}
    for key in ("nodes", "wires", "fixed", "inputs", "settings", "results"):
        made[key] = {**({"do": tool["op"]} if key == "nodes" else {}), **flows[tool["flow"]].get(key, {}), **tool.get(key, {})}
        made[key] = {k: v for k, v in made[key].items() if v != ""}
    made["shared"] = [*flows[tool["flow"]].get("shared", []), *tool.get("shared", [])]

    def there(place):
        return place.startswith("@") or place.partition(".")[0] in {*made["nodes"], *made.get("loops", {})}

    wires = {to: [w for w in ([of] if isinstance(of, str) else of) if there(w)] for to, of in made["wires"].items()}
    made["wires"] = {to: of if len(of) > 1 else of[0] for to, of in wires.items() if of and there(to)}
    made["fixed"] = {k: v for k, v in made["fixed"].items() if there(k)}
    made["results"] = {k: v for k, v in made["results"].items() if there(v)}
    for part in ("inputs", "settings"):
        places = {k: [p for p in ([v] if isinstance(v, str) else v) if there(p)] for k, v in made[part].items()}
        made[part] = {k: v for k, v in places.items() if v}
    return made


def composed(tool: dict, sigs: dict) -> tuple[dict, dict]:
    """A tool of several operators: its signature, of the ports it shows, and the flow the plugin builds."""
    nodes, loops = tool["nodes"], tool.get("loops", {})
    lost = [op for op in nodes.values() if op not in sigs]
    if lost:
        raise SystemExit(f"{tool['name']}: operators Terraflux does not have: {lost}")

    def port(part: str, place: str) -> dict:
        node, _, name = place.partition(".")
        if node in loops:
            return of_loop(part, node, name)
        if part == "inputs" and name == "*" and node in nodes:    # (a layer each, an input of its name)
            if not sigs[nodes[node]].get("extra"):
                raise SystemExit(f"{tool['name']}: {node} takes no inputs of other names")
            return {"name": "*", "type": "stack", "required": True, "doc": "The layers."}
        if part == "params" and name == "*" and node in nodes:    # (all the node's settings, from one table)
            return {"name": "*", "type": "any", "required": True, "doc": ""}
        name, _, within = name.partition(".")    # (a value inside a setting: step.allocation.max_iter)
        found = next((p for p in sigs[nodes.get(node)][part] if p["name"] == name), None) if node in nodes else None
        if found is None and part == "inputs" and node in nodes and sigs[nodes[node]].get("extra"):
            found = extra(name, tool.get("extra", {}).get(name, "map"))
        if found is None:
            raise SystemExit(f"{tool['name']}: {place} is none of the {part}")
        return {**found, "required": False, "type": "any", "doc": ""} if within else found

    def of_loop(part: str, node: str, name: str) -> dict:
        """A port of a loop: how many times it runs, what it carries from step to step and what it collects."""
        loop = loops[node]
        if part != "outputs" and name == "times":
            return {"name": "times", "type": "integer", "required": True, "doc": "How many steps are simulated."}
        ends = {**loop.get("collect", {}), **loop.get("carry", {})} if part == "outputs" else loop.get("carry", {})
        if name not in ends:
            raise SystemExit(f"{tool['name']}: {node}.{name} is nothing the loop has")
        return {**port("outputs", ends[name]), "required": True}

    if any(n not in nodes for loop in loops.values() for n in loop["nodes"]):
        raise SystemExit(f"{tool['name']}: a loop of nodes that are not there")

    several = {part: {k: [v] if isinstance(v, str) else v for k, v in tool.get(part, {}).items()}
               for part in ("inputs", "settings")}
    results = dict(tool.get("results", {}))
    if tool.get("main"):
        # (the ports of this node that nothing here speaks of are the form's, by their own names)
        node = tool["main"]
        for part, of, spoken in (("inputs", "inputs", tool.get("wires", {})), ("settings", "params", tool.get("fixed", {}))):
            spoken = {*spoken, *(p for places in several[part].values() for p in places)}
            for p in sigs[nodes[node]][of]:
                if f"{node}.{p['name']}" not in spoken:
                    several[part].setdefault(p["name"], [f"{node}.{p['name']}"])
        for p in sigs[nodes[node]]["outputs"]:
            if (p["type"] in FILES or p["type"] in ("number", "integer")) and f"{node}.{p['name']}" not in results.values():
                results.setdefault(p["name"], f"{node}.{p['name']}")
    for to, of in tool.get("wires", {}).items():
        port("inputs", to)
        for one in [of] if isinstance(of, str) else of:
            if not one.startswith("@"):    # (what a loop gives its nodes: @step, @landscape)
                port("outputs", one)
    for place in tool.get("fixed", {}):
        port("params", place)
    sig = {of: [{**port(of, places[0]), "name": name, "required": name not in tool.get("optional", ())
                 and any(port(of, p)["required"] for p in places)}
                for name, places in several[part].items()] for part, of in (("inputs", "inputs"), ("settings", "params"))}
    sig["outputs"] = [{**port("outputs", place), "name": name} for name, place in results.items()]
    given = {p for places in several["inputs"].values() for p in places} | set(tool.get("wires", {}))
    given |= {p for places in several["settings"].values() for p in places} | set(tool.get("fixed", {})) | set(tool.get("given", {}))
    given = {".".join(p.split(".")[:2]) for p in given}
    for node, op in nodes.items():
        for p in [*sigs[op]["inputs"], *sigs[op]["params"]]:
            if p["required"] and f"{node}.{p['name']}" not in given and f"{node}.*" not in given:
                raise SystemExit(f"{tool['name']}: {node}.{p['name']} is required and nothing gives it")
    for node, loop in loops.items():
        for name in ("times", *loop.get("carry", {})):
            if f"{node}.{name}" not in given:
                raise SystemExit(f"{tool['name']}: nothing gives {node}.{name}")
    lost = [n for pair in tool.get("or_else", {}).items() for n in pair if n not in several["inputs"]]
    if lost:
        raise SystemExit(f"{tool['name']}: or_else names what is no input: {lost}")
    given = {*several["inputs"], *several["settings"]}
    when = {k: [v] if isinstance(v, str) else v for k, v in tool.get("when", {}).items()}
    if set(when) - set(nodes) or {n.lstrip("!") for v in when.values() for n in v} - given:
        raise SystemExit(f"{tool['name']}: when names what is not there")
    for place in tool.get("given", {}):    # (an input's value, the same always)
        port("inputs", place)
    more = {k: tool[k] for k in ("loops", "or_else", "given") if k in tool} | ({"when": when} if when else {})
    return sig, {**more, "nodes": nodes, "wires": tool.get("wires", {}), "fixed": tool.get("fixed", {}),
                 **several, "results": results}


def entry(tool: dict, sig: dict, labels: dict, subjects: list, shared: dict) -> dict:
    op = tool["op"]
    bad = set(tool) - KEYS - (FLOW if "nodes" in tool else set())
    if bad:
        raise SystemExit(f"{op}: unknown keys in qgis/tools: {sorted(bad)}")
    if "extra" in tool and "nodes" not in tool:
        if not sig.get("extra"):
            raise SystemExit(f"{op}: takes no inputs of other names")
        sig = {**sig, "inputs": [*sig["inputs"], *(extra(n, k) for n, k in tool["extra"].items())]}
    ports = {k: {p["name"]: p for p in sig[k]} for k in ("inputs", "params", "outputs")}
    given = {**ports["inputs"], **ports["params"]}

    def known(key, names, among):
        lost = [n for n in names if n not in among]
        if lost:
            raise SystemExit(f"{op}: {key} names what the operator does not have: {lost}")

    for key in ("shown", "limits", "kinds", "fields", "drawn"):
        known(key, tool.get(key, ()), ports["params"])
    for key in ("names", "docs", "hidden", "only", "defaults"):
        known(key, tool.get(key, ()), given)
    for key in ("geometry", "layers", "renamed", "kinds_inputs", "required"):
        known(key, tool.get(key, ()), ports["inputs"])
    for key in ("create", "needs", "sets", "skip", "kinds_outputs", "output_names", "output_docs", "output_geometry", "only_outputs", "said"):
        known(key, tool.get(key, ()), ports["outputs"])
    for names in tool.get("needs", {}).values():
        known("needs", names, given)
    for settings in tool.get("sets", {}).values():
        known("sets", settings, ports["params"])
    tool = whole(tool, shared, set(given) | set(ports["outputs"]))
    hidden = set(tool.get("hidden", ())) | {k for s in tool.get("sets", {}).values() for k in s}
    if "only" in tool:
        hidden |= set(given) - set(tool["only"])
    skip = set(tool.get("skip", ()))
    if "only_outputs" in tool:
        skip |= set(ports["outputs"]) - set(tool["only_outputs"])

    def label(n):
        return tool.get("names", {}).get(n) or words(n)

    def doc(p):
        if p["name"] in ("dates", "times") and "dates" in tool.get("layers", {}).values():
            return DATES
        return tool.get("docs", {}).get(p["name"]) or p["doc"][:1].upper() + p["doc"][1:]

    inputs = []
    for i in sig["inputs"]:
        n = i["name"]
        kind = tool.get("kinds_inputs", {}).get(n) or FILES.get(i["type"])
        if n in tool.get("layers", {}) or i["type"] == "stack" and kind != "vectors":
            kind = "layers"
        elif i["type"] in ("number", "integer"):
            kind = "number"
        if n in hidden or kind is None:
            if i["required"]:
                raise SystemExit(f"{op}: the input {n} ({i['type']}) is required and not in the form")
            if n not in hidden:
                raise SystemExit(f"{op}: the input {n} ({i['type']}) does not fit a form: hide it")
            continue
        e = {"name": n, "kind": kind, "required": i["required"] or n in tool.get("required", ()),
             "label": tool.get("renamed", {}).get(n) or label(n), "doc": doc(i)}
        if kind in ("vector", "vectors", "layer"):
            e["geometry"] = tool.get("geometry", {}).get(n, "any")
        if kind == "raster" and (op in EVERY_BAND or n == "like" and "whose cells to fill" not in i["doc"]
                                 and op not in LIKE_READ):    # (`like`: only its grid is read)
            e["no_band"] = True
        elif kind == "raster" and i["type"] != "map" and ("stack" in i["doc"] or n == "image"):
            e["every_band"] = True    # (an image: its bands are read together, unless one is chosen)
        if kind == "layers":
            e["named"] = tool.get("layers", {}).get(n, "names")
            e["doc"] = e["doc"].rstrip(".") + ORDERS[e["named"]]
        if kind == "number":
            e |= {"whole": True} if i["type"] == "integer" else {}
            e |= {"default": tool["defaults"][n]} if n in tool.get("defaults", {}) else {}
        inputs.append(e)

    shown = tool.get("shown", [])
    order = shown + [p["name"] for p in sig["params"] if p["name"] not in shown]
    params = []
    for p in (ports["params"][n] for n in order if n not in hidden):
        n = p["name"]
        of = tool.get("fields", {}).get(n)
        if of and of not in {i["name"] for i in inputs}:
            raise SystemExit(f"{op}: the field {n} is of an input not in the form: {of}")
        e = {"name": n, "kind": "field" if of else tool.get("kinds", {}).get(n), "required": p["required"], "label": label(n),
             "doc": doc(p), "advanced": n not in shown}
        if of:
            e["of"] = of
        if e["kind"] in DRAWN:
            e["of"] = tool["drawn"][n]
        if n in tool.get("saved", {}):
            e["saved"] = tool["saved"][n]
        if n in tool.get("lines", ()):
            e["lines"] = True
        if e["kind"] is None:
            e["kind"] = "choice" if p.get("choices") or n in tool.get("choices", {}) else {"any": "list"}.get(p["type"], p["type"])
        if e["kind"] == "choice":
            e["choices"] = tool.get("choices", {}).get(n) or p["choices"]
            e["whole"] = p["type"] == "integer"
        if e["kind"] not in KINDS:
            raise SystemExit(f"{op}: the setting {n} ({p['type']}) does not fit a form: give its kind, or hide it")
        default = tool.get("defaults", {}).get(n, default_of(p))
        if e["kind"] == "bool" and default is None:
            # (a box not ticked is "no" for QGIS, never "not given")
            raise SystemExit(f"{op}: the setting {n} is yes or no and its help tells no default: give it in qgis/tools")
        if default not in (None, ""):
            e["default"] = default
        if n in tool.get("limits", {}):
            e["min"], e["max"] = tool["limits"][n]
        params.append(e)
    for p in sig["params"]:
        if p["required"] and p["name"] in hidden:
            raise SystemExit(f"{op}: the setting {p['name']} is required and hidden")

    outputs = []
    written = {**FILES, **WRITTEN, "number": "number", "integer": "number"}
    said = {"text": "text", "bool": "bool"}
    # (what may be of several types says here what it is)
    typed = [{**o, "type": tool.get("kinds_outputs", {}).get(o["name"], o["type"])} for o in sig["outputs"]]
    kept = [o for o in typed if (o["type"] in written or (o["type"] in said and o["name"] in tool.get("said", ())))
            and o["name"] not in skip]
    if not kept:
        raise SystemExit(f"{op}: no result that QGIS can take")
    written |= said
    first = next((o["name"] for o in kept if o["type"] in FILES or o["type"] in WRITTEN), None)
    for o in kept:
        n = o["name"]
        e = {"name": n, "kind": written[o["type"]], "label": tool.get("output_names", {}).get(n) or words(n),
             "doc": tool.get("output_docs", {}).get(n) or o["doc"][:1].upper() + o["doc"][1:],
             "create": n in tool.get("create", [first]), "needs": tool.get("needs", {}).get(n, []),
             "sets": tool.get("sets", {}).get(n, {})}
        if o["type"] in WRITTEN:
            e["of"] = o["type"]
        if e["kind"] == "vector":
            e["geometry"] = tool.get("output_geometry", {}).get(n, "any")
        outputs.append(e)
    group = tool.get("group") or subject(op, subjects)
    anchor = f"/operators/{slug(subject(op, subjects))}/#op-{op.replace('.', '-').replace('_', '-')}"
    return {"op": op, "name": tool.get("name") or op.replace(".", "_"), "title": tool.get("title") or labels[op], "group": group,
            "group_id": slug(group).replace("-", "_"), "help": tool["help"], "tags": tool.get("tags", []),
            "url": SITE + anchor, "inputs": inputs, "params": params, "outputs": outputs}


def main() -> int:
    a = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    a.add_argument("--ops", type=Path, default=ROOT / "website" / "data" / "ops.json")
    a.add_argument("--files", default="", help="only the tools of these files of qgis/tools (vector,raster): while writing them")
    a.add_argument("--check", action="store_true")
    a = a.parse_args()
    sigs = {s["name"]: s for s in json.loads(a.ops.read_text(encoding="utf-8"))}
    subjects = json.loads((ROOT / "website" / "data" / "subjects.json").read_text(encoding="utf-8"))["subjects"]
    source = (ROOT / "crates" / "app" / "src" / "op_label.rs").read_text(encoding="utf-8")
    labels = dict(re.findall(r'^    \("([a-z_0-9]+\.[a-z_0-9]+)", "([^"]+)"\),', source, re.MULTILINE))
    tools, shared, flows, left_out = [], {}, {}, {}
    asked = [n for n in a.files.split(",") if n]
    for file in [TOOLS / f"{n}.toml" for n in asked] or sorted(TOOLS.glob("*.toml")):
        reviewed = tomllib.loads(file.read_text(encoding="utf-8"))
        if file.name == LEFT_OUT:
            left_out = reviewed
            continue
        twice = set(shared) & set(reviewed.get("shared", {}))
        if twice:
            raise SystemExit(f"{file.name}: shared groups of another file: {sorted(twice)}")
        shared |= reviewed.get("shared", {})
        flows |= reviewed.get("flows", {})
        tools += reviewed.get("tool", [])
    tools = [flowing(t, flows) for t in tools]
    lost = [t["op"] for t in tools if t["op"] not in sigs]
    if lost:
        raise SystemExit(f"qgis/tools names operators Terraflux does not have: {lost}")
    names = [t.get("name") or t["op"].replace(".", "_") for t in tools]
    twice = sorted({n for n in names if names.count(n) > 1})
    if twice:
        raise SystemExit(f"tools of one name: {twice}")
    entries, wrong = [], []
    for tool in tools:
        try:
            if "nodes" in tool:
                sig, flow = composed(tool, sigs)
                entries.append({**entry(tool, sig, labels, subjects, shared), "flow": flow})
            else:
                entries.append(entry(tool, sigs[tool["op"]], labels, subjects, shared))
        except SystemExit as e:
            wrong.append(str(e))
    if wrong:
        raise SystemExit("\n".join(wrong))
    used = {op for t in tools for op in (t["op"], *t.get("nodes", {}).values())}
    used |= {"control.repeat" for t in tools if t.get("loops")}
    if used & set(left_out):
        raise SystemExit(f"{LEFT_OUT}: these are in a tool: {sorted(used & set(left_out))}")
    if set(left_out) - set(sigs):
        raise SystemExit(f"{LEFT_OUT}: operators Terraflux does not have: {sorted(set(left_out) - set(sigs))}")
    missing = sorted(set(sigs) - used - set(left_out))
    if missing and not asked:
        print(f"{len(missing)} operators in no tool, nor in {LEFT_OUT}: {', '.join(missing)}", file=sys.stderr)
    made = json.dumps({"tools": entries}, ensure_ascii=False, indent=1) + "\n"
    if a.check:
        same = CATALOG.is_file() and CATALOG.read_text(encoding="utf-8") == made
        print("catalog.json is up to date" if same else "catalog.json is old: run tools/make_qgis_catalog.py")
        return 0 if same and not missing else 1
    CATALOG.write_text(made, encoding="utf-8", newline="\n")
    print(f"{CATALOG.relative_to(ROOT)}: {len(tools)} tools, {len(used)} operators of {len(sigs)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
