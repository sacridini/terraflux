"""Draft the ```tfqgisrun blocks of a tutorial from the graphs it shows, to write its `### In QGIS` section from.

    python website/tools/draft_qgis_blocks.py tutorials/biodiversity/richness-and-endemism.md
    python website/tools/draft_qgis_blocks.py --missing tutorials       # only the steps without a tool, by page

For every ```tfgraph of the page, the tools of the plugin that do its nodes, in order, with the graph's settings (the
tool's defaults left out). A tool made of several operators takes the nodes it stands for. What is left is said in a
`# no tool` line: a reader is a file or a layer, a writer is the box of the result, a plot is the reader's. What a tool
cannot do of the graph is said over its block. The draft is a start: read it, choose the results worth a table, write the words (AUTHORING.md, "### In QGIS").
"""

from __future__ import annotations

import argparse
import itertools
import json
import pathlib
import re
import sys

import tomllib

SITE = pathlib.Path(__file__).resolve().parents[1]
GRAPH = re.compile(r"^```tfgraph[^\n]*\n(.*?)^```$", re.DOTALL | re.MULTILINE)
READERS = {"raster.read", "vector.read", "table.read", "stack.read"}


def listed(v) -> list:
    return v if isinstance(v, list) else [] if v is None else [v]


def lost_by(tool: dict, taken: dict, nodes: dict) -> list:
    """What the graph gives to the nodes taken and the tool cannot: a wire, or a setting that is not its own value."""
    flow, lost = tool["flow"], []
    wired = set(flow.get("wires") or {}) | {p for v in (flow.get("inputs") or {}).values() for p in listed(v)}
    settable = {p for v in (flow.get("settings") or {}).values() for p in listed(v)}
    fixed = flow.get("fixed") or {}
    for part, n in taken.items():
        for port in nodes[n].get("inputs", {}):
            if f"{part}.{port}" not in wired:
                lost.append(f"{n}.{port} (a wire)")
        for name, v in nodes[n].get("params", {}).items():
            own = fixed.get(f"{part}.{name}", (fixed.get(part) or {}).get(name) if isinstance(fixed.get(part), dict) else None)
            if f"{part}.{name}" not in settable and own != v:
                lost.append(f"{n}.{name} = {json.dumps(v, ensure_ascii=False)}")
    return lost


def match(tool: dict, nodes: dict, new: set) -> tuple | None:
    """The nodes of the graph that a tool of several operators stands for ({its node: the graph's}): the most of the ones
    still without a tool (`new`), with the least lost."""
    flow = tool["flow"]
    parts, wires = flow["nodes"], flow.get("wires") or {}
    if not new & {n for n, d in nodes.items() if d["op"] in parts.values()}:
        return None
    options = [[(p, None)] * (p in (flow.get("when") or {})) + [(p, n) for n, d in nodes.items() if d["op"] == op] for p, op in parts.items()]
    size = 1
    for o in options:
        size *= len(o)
    if not size or size > 50000:
        return None
    best = None
    for choice in itertools.product(*options):
        taken = {p: n for p, n in choice if n}
        if len(set(taken.values())) != len(taken) or not new & set(taken.values()):
            continue
        fits = True
        for to, sources in wires.items():
            node, _, port = to.partition(".")
            if node in taken:
                has = {str(x) for x in listed(nodes[taken[node]].get("inputs", {}).get(port))}
                own = {f"{taken[part]}.{output}" for part, _, output in (q.partition(".") for q in listed(sources)) if part in taken}
                fits = fits and own <= has
                # (a wire from a node the tool does not take is no wire of the tool)
                fits = fits and (has <= own or to in {p for v in (flow.get("inputs") or {}).values() for p in listed(v)})
        if fits:
            score = (len(new & set(taken.values())), -len(lost_by(tool, taken, nodes)), len(taken), -len(parts))
            if best is None or score > best[0]:
                best = (score, taken)
    return best


def draft(nodes: dict, done: dict, tools: list) -> tuple[list, list]:
    """The blocks for the nodes not in `done`, which holds the places of what is drafted already."""
    free, steps = set(nodes) - {n for n, _ in done}, []
    files = {n: d.get("params", {}).get("path", "?") for n, d in nodes.items() if d["op"] in READERS}
    single = {}
    for t in tools:
        if not t.get("flow") and t.get("op"):
            single.setdefault(t["op"], t)
    several = [t for t in tools if t.get("flow")]
    order = list(nodes)

    def place(source: str) -> str:
        node, _, output = str(source).partition(".")
        return files.get(node) or done.get((node, output)) or f"?{source}"

    def add(tool, taken, name, values, results, lost=()):
        steps.append((max(order.index(n) for n in taken), tool, taken, name, values, lost))
        free.difference_update(taken)
        for (node, output), result in results.items():
            done[node, output] = f"@{name}.{result}"
        for n in taken:
            done.setdefault((n, ""), "")

    for n in order:
        if n in free and nodes[n]["op"] in single:
            t = single[nodes[n]["op"]]
            values = {k: ("in", v) for k, v in nodes[n].get("inputs", {}).items()} | {k: ("set", v) for k, v in nodes[n].get("params", {}).items()}
            add(t, [n], n, values, {(n, o["name"]): o["name"] for o in t["outputs"]})
    while new := {n for n in free if nodes[n]["op"] not in READERS and not nodes[n]["op"].endswith(".write")}:
        found = [(m, t) for t in several if (m := match(t, nodes, new))]
        if not found:
            break
        (_, m), t = max(found, key=lambda f: f[0][0])
        flow, values, results = t["flow"], {}, {}
        for part, kind, of in (("inputs", "in", "inputs"), ("settings", "set", "params")):
            for name, places in (flow.get(part) or {}).items():
                for p in listed(places):
                    node, _, port = p.partition(".")
                    if node in m and port in nodes[m[node]].get(of, {}):
                        values[name] = (kind, nodes[m[node]][of][port])
        for name, p in (flow.get("results") or {}).items():
            node, _, output = str(p).partition(".")
            if node in m:
                results[m[node], output] = name
        name = max((n for n in m.values() if n in new), key=order.index)
        add(t, list(m.values()), name, values, results, lost_by(t, m, nodes))
    text = []
    for _, t, taken, name, values, lost in sorted(steps, key=lambda s: s[0]):
        fields = {f["name"]: f for part in ("inputs", "params") for f in t[part]}
        if t["name"] == "raster_calc" and any(kind == "in" for kind, _ in values.values()):    # (its maps are a to f; a graph gives them any name)
            maps = [k for k, (kind, _) in values.items() if kind == "in"]
            new = dict(zip(maps, "abcdef", strict=False))
            script = re.sub(r"\b(" + "|".join(maps) + r")\b", lambda m, new=new: new[m[1]], values["expression"][1])
            values = {new.get(k, k): v for k, v in values.items()} | {"expression": ("set", script)}
        asked = {k: o["name"] for o in t["outputs"] for k in o.get("sets") or {}}
        lines = [f"tool: {t['name']}", f"id: {name}", "with:"]
        make = [asked[k] for k in values if k in asked]
        for key, (kind, v) in values.items():
            if key in asked:
                continue
            if key not in fields:
                lost = [*lost, f"{key} = {json.dumps(v, ensure_ascii=False)}"]
                continue
            if kind == "in":
                v = [place(x) for x in v] if isinstance(v, list) else place(v)
            elif v == fields[key].get("default"):
                continue
            lines.append(f"  {key}: {json.dumps(v, ensure_ascii=False)}")
        if make:
            lines.append(f"make: [{', '.join(dict.fromkeys([o['name'] for o in t['outputs'] if o['create']] + make))}]")
        results = ", ".join(o["name"] + ("" if o["create"] else "*") for o in t["outputs"])
        text.append(f"# {t['title']} <- {', '.join(taken)} | results: {results}" + (f"\n# NOT IN THE TOOL: {'; '.join(lost)}" if lost else "")
                    + "\n```tfqgisrun\n" + "\n".join(lines) + "\n```")
    for n in free:
        done.setdefault((n, ""), "")
    return text, [(n, nodes[n]["op"], files.get(n)) for n in order if n in free]


def together(nodes: dict, graph: dict) -> dict:
    """The nodes of the page so far with the ones of its next graph: one drawn again is the same, one changed is new."""
    names = {}
    for n in graph.get("nodes", []):
        n = json.loads(json.dumps(n, default=str))
        n["inputs"] = {k: [names.get(str(x).partition(".")[0], str(x).partition(".")[0]) + "." + str(x).partition(".")[2] for x in v]
                       if isinstance(v, list) else names.get(str(v).partition(".")[0], str(v).partition(".")[0]) + "." + str(v).partition(".")[2]
                       for k, v in n.get("inputs", {}).items()}
        name = first = n["id"]
        k = 2
        while name in nodes and any(nodes[name].get(q, {}) != n.get(q, {}) for q in ("op", "inputs", "params")):
            name, k = f"{first}_{k}", k + 1
        names[first] = name
        nodes[name] = n
    return nodes


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("pages", nargs="+")
    ap.add_argument("--missing", action="store_true")
    a = ap.parse_args()
    sys.path.insert(0, str(SITE))
    from lib import qgisrun

    tools = list(qgisrun.tools().values())
    for p in a.pages:
        path = SITE / "content" / p
        for file in sorted(path.rglob("*.md")) if path.is_dir() else [path]:
            page = file.relative_to(SITE / "content").as_posix()
            nodes, done = {}, {}
            for k, source in enumerate(GRAPH.findall(file.read_text(encoding="utf-8")), 1):
                try:
                    text, lost = draft(together(nodes, tomllib.loads(source)), done, tools)
                except tomllib.TOMLDecodeError as e:
                    print(f"{page} graph {k}: not TOML ({e})")
                    continue
                if a.missing:
                    lost = [f"{n} {op}" for n, op, _ in lost if op not in READERS and not op.endswith(".write")]
                    lost += [x[2:].split("\n")[0] for t in text for x in t.split("\n") if x.startswith("# NOT")]
                    if lost:
                        print(f"{page} graph {k} ({len(text)} tools): " + ", ".join(lost))
                    continue
                print(f"\n## graph {k}\n")
                print("\n\n".join(text))
                for n, op, f in lost:
                    print(f"# no tool: {n} {op}{' ' + str(f) if f else ''}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
