# SPDX-License-Identifier: GPL-3.0-or-later
"""The catalogue of the QGIS plugin's tools, qgis/provider/terraflux_processing/catalog.json: qgis/tools.toml (what a
person reviewed) joined with the operators' signatures, their labels in the application and their subjects.

    python tools/make_qgis_catalog.py [--ops ops.json] [--check]

--ops: the output of `terraflux ops --json` (default website/data/ops.json). --check: fail when the catalogue in the
repository is not the one made now, and write nothing.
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
FILES = {"map": "raster", "raster": "raster", "stack": "raster", "vector": "vector", "table": "table"}
KEYS = {"op", "title", "help", "tags", "shown", "hidden", "create", "names", "docs", "defaults", "kinds", "geometry",
        "limits", "needs", "output_names", "output_docs", "output_geometry", "shared", "group", "layers", "renamed",
        "kinds_inputs", "sets", "skip", "only", "only_outputs",
        "fields", "required", "kinds_outputs"}
FLOW = {"name", "nodes", "wires", "fixed", "inputs", "settings", "results", "optional"}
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
        m = re.search(r"\(default:? (-?\d+(?:\.\d+)?)(?=[);:, ])|\((-?\d+(?:\.\d+)?)\)", doc)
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
          "order": "."}
DATES = "The maps' dates, separated by commas, in the order of the list. Empty: the year in each layer's name."


def composed(tool: dict, sigs: dict) -> tuple[dict, dict]:
    """A tool of several operators: its signature, of the ports it shows, and the flow the plugin builds."""
    nodes = tool["nodes"]
    lost = [op for op in nodes.values() if op not in sigs]
    if lost:
        raise SystemExit(f"{tool['name']}: operators Terraflux does not have: {lost}")

    def port(part: str, place: str) -> dict:
        node, _, name = place.partition(".")
        found = next((p for p in sigs[nodes.get(node)][part] if p["name"] == name), None) if node in nodes else None
        if found is None:
            raise SystemExit(f"{tool['name']}: {place} is none of the {part}")
        return found

    several = {part: {k: [v] if isinstance(v, str) else v for k, v in tool.get(part, {}).items()}
               for part in ("inputs", "settings")}
    for to, of in tool.get("wires", {}).items():
        port("inputs", to), port("outputs", of)
    for place in tool.get("fixed", {}):
        port("params", place)
    sig = {of: [{**port(of, places[0]), "name": name, "required": name not in tool.get("optional", ())
                 and any(port(of, p)["required"] for p in places)}
                for name, places in several[part].items()] for part, of in (("inputs", "inputs"), ("settings", "params"))}
    sig["outputs"] = [{**port("outputs", place), "name": name} for name, place in tool["results"].items()]
    given = {p for places in several["inputs"].values() for p in places} | set(tool.get("wires", {}))
    given |= {p for places in several["settings"].values() for p in places} | set(tool.get("fixed", {}))
    for node, op in nodes.items():
        for p in [*sigs[op]["inputs"], *sigs[op]["params"]]:
            if p["required"] and f"{node}.{p['name']}" not in given:
                raise SystemExit(f"{tool['name']}: {node}.{p['name']} is required and nothing gives it")
    return sig, {"nodes": nodes, "wires": tool.get("wires", {}), "fixed": tool.get("fixed", {}),
                 **several, "results": tool["results"]}


def entry(tool: dict, sig: dict, labels: dict, subjects: list, shared: dict) -> dict:
    op = tool["op"]
    bad = set(tool) - KEYS - (FLOW if "nodes" in tool else set())
    if bad:
        raise SystemExit(f"{op}: unknown keys in tools.toml: {sorted(bad)}")
    ports = {k: {p["name"]: p for p in sig[k]} for k in ("inputs", "params", "outputs")}
    given = {**ports["inputs"], **ports["params"]}

    def known(key, names, among):
        lost = [n for n in names if n not in among]
        if lost:
            raise SystemExit(f"{op}: {key} names what the operator does not have: {lost}")

    for key in ("shown", "defaults", "limits", "kinds", "fields"):
        known(key, tool.get(key, ()), ports["params"])
    for key in ("names", "docs", "hidden", "only"):
        known(key, tool.get(key, ()), given)
    for key in ("geometry", "layers", "renamed", "kinds_inputs", "required"):
        known(key, tool.get(key, ()), ports["inputs"])
    for key in ("create", "needs", "sets", "skip", "kinds_outputs", "output_names", "output_docs", "output_geometry", "only_outputs"):
        known(key, tool.get(key, ()), ports["outputs"])
    for names in tool.get("needs", {}).values():
        known("needs", names, given)
    for settings in tool.get("sets", {}).values():
        known("sets", settings, ports["params"])
    tool = whole(tool, shared, set(given))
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
        if n in tool.get("layers", {}) or i["type"] == "stack":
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
        if kind == "vector":
            e["geometry"] = tool.get("geometry", {}).get(n, "any")
        if kind == "layers":
            e["named"] = tool.get("layers", {}).get(n, "names")
            e["doc"] = e["doc"].rstrip(".") + ORDERS[e["named"]]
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
        if e["kind"] is None:
            e["kind"] = "choice" if p.get("choices") else {"any": "list"}.get(p["type"], p["type"])
        if e["kind"] == "choice":
            e["choices"] = p["choices"]
            e["whole"] = p["type"] == "integer"
        if e["kind"] not in ("bool", "choice", "integer", "number", "list", "value", "text", "by_class", "table", "field"):
            raise SystemExit(f"{op}: the setting {n} ({p['type']}) does not fit a form: give its kind, or hide it")
        default = tool.get("defaults", {}).get(n, default_of(p))
        if e["kind"] == "bool" and default is None:
            # (a box not ticked is "no" for QGIS, never "not given")
            raise SystemExit(f"{op}: the setting {n} is yes or no and its help tells no default: give it in tools.toml")
        if default not in (None, ""):
            e["default"] = default
        if n in tool.get("limits", {}):
            e["min"], e["max"] = tool["limits"][n]
        params.append(e)
    for p in sig["params"]:
        if p["required"] and p["name"] in hidden:
            raise SystemExit(f"{op}: the setting {p['name']} is required and hidden")

    outputs = []
    written = {**FILES, "number": "number", "integer": "number"}
    # (what may be of several types says here what it is)
    typed = [{**o, "type": tool.get("kinds_outputs", {}).get(o["name"], o["type"])} for o in sig["outputs"]]
    kept = [o for o in typed if o["type"] in written and o["name"] not in skip]
    first = next(o["name"] for o in kept if o["type"] in FILES)
    for o in kept:
        n = o["name"]
        e = {"name": n, "kind": written[o["type"]], "label": tool.get("output_names", {}).get(n) or words(n),
             "doc": tool.get("output_docs", {}).get(n) or o["doc"][:1].upper() + o["doc"][1:],
             "create": n in tool.get("create", [first]), "needs": tool.get("needs", {}).get(n, []),
             "sets": tool.get("sets", {}).get(n, {})}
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
    a.add_argument("--check", action="store_true")
    a = a.parse_args()
    sigs = {s["name"]: s for s in json.loads(a.ops.read_text(encoding="utf-8"))}
    subjects = json.loads((ROOT / "website" / "data" / "subjects.json").read_text(encoding="utf-8"))["subjects"]
    source = (ROOT / "crates" / "app" / "src" / "op_label.rs").read_text(encoding="utf-8")
    labels = dict(re.findall(r'^    \("([a-z_0-9]+\.[a-z_0-9]+)", "([^"]+)"\),', source, re.MULTILINE))
    reviewed = tomllib.loads((ROOT / "qgis" / "tools.toml").read_text(encoding="utf-8"))
    tools = reviewed["tool"]
    lost = [t["op"] for t in tools if t["op"] not in sigs]
    if lost:
        raise SystemExit(f"tools.toml names operators Terraflux does not have: {lost}")
    entries, wrong = [], []
    for tool in tools:
        try:
            if "nodes" in tool:
                sig, flow = composed(tool, sigs)
                entries.append({**entry(tool, sig, labels, subjects, reviewed["shared"]), "flow": flow})
            else:
                entries.append(entry(tool, sigs[tool["op"]], labels, subjects, reviewed["shared"]))
        except SystemExit as e:
            wrong.append(str(e))
    if wrong:
        raise SystemExit("\n".join(wrong))
    made = json.dumps({"tools": entries}, ensure_ascii=False, indent=1) + "\n"
    if a.check:
        same = CATALOG.is_file() and CATALOG.read_text(encoding="utf-8") == made
        print("catalog.json is up to date" if same else "catalog.json is old: run tools/make_qgis_catalog.py")
        return 0 if same else 1
    CATALOG.write_text(made, encoding="utf-8", newline="\n")
    print(f"{CATALOG.relative_to(ROOT)}: {len(tools)} tools")
    return 0


if __name__ == "__main__":
    sys.exit(main())
