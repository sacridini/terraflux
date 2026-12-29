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
        "limits", "needs", "output_names", "output_docs", "output_geometry"}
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
        m = re.search(r"\(default:? (-?\d+(?:\.\d+)?)\b(?!/)|\((-?\d+(?:\.\d+)?)\)", doc)
        if m:
            v = float(m[1] or m[2])
            return int(v) if p["type"] == "integer" else v
    return None


def entry(tool: dict, sig: dict, labels: dict, subjects: list) -> dict:
    op = tool["op"]
    bad = set(tool) - KEYS
    if bad:
        raise SystemExit(f"{op}: unknown keys in tools.toml: {sorted(bad)}")
    ports = {k: {p["name"]: p for p in sig[k]} for k in ("inputs", "params", "outputs")}
    given = {**ports["inputs"], **ports["params"]}

    def known(key, names, among):
        lost = [n for n in names if n not in among]
        if lost:
            raise SystemExit(f"{op}: {key} names what the operator does not have: {lost}")

    for key in ("shown", "hidden", "defaults", "limits", "kinds"):
        known(key, tool.get(key, ()), ports["params"])
    for key in ("names", "docs"):
        known(key, tool.get(key, ()), given)
    known("geometry", tool.get("geometry", ()), ports["inputs"])
    for key in ("create", "needs", "output_names", "output_docs", "output_geometry"):
        known(key, tool.get(key, ()), ports["outputs"])
    for names in tool.get("needs", {}).values():
        known("needs", names, given)
    label = lambda n: tool.get("names", {}).get(n) or words(n)
    doc = lambda n: tool.get("docs", {}).get(n) or given[n]["doc"][:1].upper() + given[n]["doc"][1:]

    inputs = []
    for i in sig["inputs"]:
        kind = FILES.get(i["type"])
        if kind is None:
            if i["required"]:
                raise SystemExit(f"{op}: the input {i['name']} ({i['type']}) is not a file")
            continue
        inputs.append({"name": i["name"], "kind": kind, "required": i["required"], "label": label(i["name"]),
                       "doc": doc(i["name"])})
        if kind == "vector":
            inputs[-1]["geometry"] = tool.get("geometry", {}).get(i["name"], "any")

    shown = tool.get("shown", [])
    order = shown + [p["name"] for p in sig["params"] if p["name"] not in shown]
    params = []
    for p in (ports["params"][n] for n in order if n not in tool.get("hidden", ())):
        n = p["name"]
        e = {"name": n, "kind": tool.get("kinds", {}).get(n), "required": p["required"], "label": label(n),
             "doc": doc(n), "advanced": n not in shown}
        if e["kind"] is None:
            e["kind"] = "choice" if p.get("choices") else {"any": "list"}.get(p["type"], p["type"])
        if e["kind"] == "choice":
            e["choices"] = p["choices"]
            e["whole"] = p["type"] == "integer"
        if e["kind"] not in ("bool", "choice", "integer", "number", "list", "text"):
            raise SystemExit(f"{op}: the setting {n} ({p['type']}) does not fit a form: give its kind, or hide it")
        default = tool.get("defaults", {}).get(n, default_of(p))
        if e["kind"] == "bool" and default is None:
            # (a box not ticked is "no" for QGIS, never "not given")
            raise SystemExit(f"{op}: the setting {n} is yes or no and its help tells no default: give it in tools.toml")
        if default is not None:
            e["default"] = default
        if n in tool.get("limits", {}):
            e["min"], e["max"] = tool["limits"][n]
        params.append(e)

    outputs = []
    first = next(o["name"] for o in sig["outputs"] if o["type"] in FILES)
    for o in (o for o in sig["outputs"] if o["type"] in FILES):
        n = o["name"]
        e = {"name": n, "kind": FILES[o["type"]], "label": tool.get("output_names", {}).get(n) or words(n),
             "doc": tool.get("output_docs", {}).get(n) or o["doc"][:1].upper() + o["doc"][1:],
             "create": n in tool.get("create", [first]), "needs": tool.get("needs", {}).get(n, [])}
        if e["kind"] == "vector":
            e["geometry"] = tool.get("output_geometry", {}).get(n, "any")
        outputs.append(e)
    group = subject(op, subjects)
    return {"op": op, "name": op.replace(".", "_"), "title": tool.get("title") or labels[op], "group": group,
            "group_id": slug(group).replace("-", "_"), "help": tool["help"], "tags": tool.get("tags", []),
            "url": f"{SITE}/operators/{slug(group)}/#op-{op.replace('.', '-').replace('_', '-')}",
            "inputs": inputs, "params": params, "outputs": outputs}


def main() -> int:
    a = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    a.add_argument("--ops", type=Path, default=ROOT / "website" / "data" / "ops.json")
    a.add_argument("--check", action="store_true")
    a = a.parse_args()
    sigs = {s["name"]: s for s in json.loads(a.ops.read_text(encoding="utf-8"))}
    subjects = json.loads((ROOT / "website" / "data" / "subjects.json").read_text(encoding="utf-8"))["subjects"]
    source = (ROOT / "crates" / "app" / "src" / "op_label.rs").read_text(encoding="utf-8")
    labels = dict(re.findall(r'^    \("([a-z_0-9]+\.[a-z_0-9]+)", "([^"]+)"\),', source, re.MULTILINE))
    tools = tomllib.loads((ROOT / "qgis" / "tools.toml").read_text(encoding="utf-8"))["tool"]
    lost = [t["op"] for t in tools if t["op"] not in sigs]
    if lost:
        raise SystemExit(f"tools.toml names operators Terraflux does not have: {lost}")
    made = json.dumps({"tools": [entry(t, sigs[t["op"]], labels, subjects) for t in tools]}, ensure_ascii=False,
                      indent=1) + "\n"
    if a.check:
        same = CATALOG.is_file() and CATALOG.read_text(encoding="utf-8") == made
        print("catalog.json is up to date" if same else "catalog.json is old: run tools/make_qgis_catalog.py")
        return 0 if same else 1
    CATALOG.write_text(made, encoding="utf-8", newline="\n")
    print(f"{CATALOG.relative_to(ROOT)}: {len(tools)} tools")
    return 0


if __name__ == "__main__":
    sys.exit(main())
