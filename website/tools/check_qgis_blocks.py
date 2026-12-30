"""Run the ```tfqgisrun blocks of the tutorials in a real QGIS and compare what comes out with what the page says.

    python website/tools/check_qgis_blocks.py                              # every page that has one
    python website/tools/check_qgis_blocks.py tutorials/fragmentation     # a page or a folder of content/
    python website/tools/check_qgis_blocks.py --qgis "C:/Program Files/QGIS 3.34.14/bin/python-qgis-ltr.bat" ...
    python website/tools/check_qgis_blocks.py --show ...                   # print the results found, to write `expect:`

What runs is the code the page shows for QGIS's Python console (lib/qgisrun.py), block after block, in a temporary
folder with the files the page links under /data/. The tools are this repository's (qgis/provider), run by the terraflux
of TERRAFLUX_EXE (default target/debug, then target/release). QGIS: `--qgis` or TERRAFLUX_QGIS_PYTHON, the Python of a
QGIS (on Linux, python3). At most 4 threads. Exit status 1 if a block fails or a number differs. Not part of the CI.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
SITE, ROOT = HERE.parent, HERE.parents[1]
BLOCK = re.compile(r"^```tfqgisrun\n(.*?)^```$", re.DOTALL | re.MULTILINE)
DOWNLOAD = re.compile(r"\(/data/([^)\s#?]+)\)")

WORKER = r'''
import contextlib, io, json, os, sys, traceback
job = json.load(open(sys.argv[1], encoding="utf-8"))
sys.path.insert(0, job["provider"])
import numpy as np
from osgeo import gdal
from qgis.core import QgsApplication, QgsProcessingFeedback, QgsVectorLayer
gdal.UseExceptions()
app = QgsApplication([], False); app.initQgis()
sys.path.insert(0, QgsApplication.pkgDataPath() + "/python/plugins")
import processing
from processing.core.Processing import Processing
Processing.initialize()
from terraflux_processing.provider import TerrafluxProvider
provider = TerrafluxProvider(os.environ["TERRAFLUX_EXE"])
QgsApplication.processingRegistry().addProvider(provider)

def rows(path):
    """A result as a table: a table's rows, or how many cells have each value of a map."""
    if not path.lower().endswith((".tif", ".tiff")):
        v = QgsVectorLayer(path, "x", "ogr")
        names = [f.name() for f in v.fields()]
        return names, [["" if x is None or str(x) == "NULL" else x for x in f.attributes()] for f in v.getFeatures()]
    d = gdal.Open(path)
    if d.RasterCount > 1:    # a stack: a row for each band
        table = []
        for b in (d.GetRasterBand(i + 1) for i in range(d.RasterCount)):
            a, nodata = b.ReadAsArray().astype(float), b.GetNoDataValue()
            a = a[~np.isnan(a) & (a != nodata if nodata is not None else True)]
            table.append([b.GetDescription() or str(b.GetBand()), int(a.size), *((a.min(), a.mean(), a.max()) if a.size else ("", "", ""))])
        return ["band", "cells", "min", "mean", "max"], table
    a = d.GetRasterBand(1).ReadAsArray().astype(float).ravel()
    nodata = d.GetRasterBand(1).GetNoDataValue()
    a = a[~np.isnan(a) & (a != nodata if nodata is not None else True)]
    values, cells = np.unique(a, return_counts=True)
    if len(values) > 300:
        return ["measure", "value"], [["cells", int(a.size)], ["min", a.min()], ["mean", a.mean()], ["max", a.max()]]
    return ["value", "cells"], [[float(v), int(n)] for v, n in zip(values, cells)]

out = []
for page in job["pages"]:
    os.chdir(page["folder"])
    names = {"processing": processing}
    for step in page["steps"]:
        got = {"page": page["page"], "id": step["id"]}
        try:
            exec(step["code"], names)
            r = names[step["id"]]
            for name, kind in step["read"]:
                value = r["OUTPUT_" + name.upper()]
                got[name] = rows(value) if kind in ("raster", "vector", "table") else value
        except Exception:
            out.append({**got, "went wrong": traceback.format_exc(limit=-2)})
            break    # (the next blocks of the page may read this one's results)
        out.append(got)
json.dump(out, open(sys.argv[2], "w", encoding="utf-8"), default=str)
sys.stdout.flush(); os._exit(0)    # (QGIS without a window may crash as it closes)
'''


def qgis_python() -> str | None:
    if os.environ.get("TERRAFLUX_QGIS_PYTHON"):
        return os.environ["TERRAFLUX_QGIS_PYTHON"]
    for folder in sorted(pathlib.Path("C:/Program Files").glob("QGIS 3*")) if os.name == "nt" else []:
        for name in ("python-qgis-ltr.bat", "python-qgis.bat"):
            if (folder / "bin" / name).exists():
                return str(folder / "bin" / name)
    return None if os.name == "nt" else "python3"


def equal(said: str, found) -> bool:
    """Whether the page's number is the result's, rounded to the digits the page writes."""
    try:
        v = float(found)
    except (TypeError, ValueError):
        return said == str(found)
    try:
        want = float(said)
    except ValueError:
        return False
    digits = len(said.partition(".")[2])
    return abs(v - want) <= 0.5 * 10**-digits + 1e-9


def compare(said, found) -> list[str]:
    if not isinstance(said, list) and isinstance(found, (list, tuple)):    # (a number alone: how many rows)
        return [] if equal(str(said), len(found[1])) else [f"the page says {said} rows, QGIS gives {len(found[1])}"]
    if not isinstance(said, list):
        return [] if equal(str(said), found) else [f"the page says {said}, QGIS gives {found}"]
    (names, rows), wrong = found, []
    lost = [c for c in said[0] if c not in names]
    if lost:
        return [f"no column {lost} among {names}"]
    at = [names.index(c) for c in said[0]]
    for row in said[1:]:
        same = [r for r in rows if equal(row[0], r[at[0]])]
        for v, i in zip(row[1:], at[1:]):    # (several with that name: the next columns tell, as in a table of pairs)
            same = same if len(same) < 2 else [r for r in same if equal(v, r[i])]
        if len(same) != 1:
            wrong.append(f"{len(same)} rows with {said[0][0]} = {row[0]}")
            continue
        wrong += [f"{said[0][0]} = {row[0]}: the page says {c} = {v}, QGIS gives {same[0][i]}"
                  for c, v, i in zip(said[0], row, at) if not equal(v, same[0][i])]
    return wrong


def gather(text: str, steps, folder: pathlib.Path) -> None:
    """The files the page links, and the files and folders of its zips that a block takes, in a folder."""
    code = "\n".join(s.code() for s in steps)
    for data in sorted(set(DOWNLOAD.findall(text))):
        file = shutil.copy(SITE / "static" / "data" / data, folder)
        if data.endswith(".zip"):
            with zipfile.ZipFile(file) as z:
                for member in z.namelist():
                    parent, _, name = member.rpartition("/")
                    parent = parent.rpartition("/")[2]
                    if name and f'"{member.partition("/")[0]}/' in code:    # (a path into the zip's folder: a project)
                        z.extract(member, folder)
                    if name and f'"{name}"' in code:
                        (folder / name).write_bytes(z.read(member))
                    if name and parent and f'"{parent}"' in code:
                        (folder / parent).mkdir(exist_ok=True)
                        (folder / parent / name).write_bytes(z.read(member))


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("pages", nargs="*", default=["tutorials"])
    ap.add_argument("--qgis", default=qgis_python())
    ap.add_argument("--show", action="store_true")
    a = ap.parse_args()
    sys.path.insert(0, str(SITE))
    import yaml
    from lib import qgisrun

    if not a.qgis:
        sys.exit("no QGIS found: --qgis its Python (python-qgis-ltr.bat)")
    exe = os.environ.get("TERRAFLUX_EXE") or next(
        (str(p) for k in ("debug", "release") for p in (ROOT / "target" / k).glob("terraflux*") if p.name in ("terraflux", "terraflux.exe")), None)
    if not exe:
        sys.exit("no terraflux: build it, or set TERRAFLUX_EXE")
    catalog, pages, steps = qgisrun.tools(), [], {}
    with tempfile.TemporaryDirectory(prefix="terraflux qgis ", ignore_cleanup_errors=True) as held:
        for p in a.pages:
            path = SITE / "content" / p
            for file in sorted(path.rglob("*.md")) if path.is_dir() else [path]:
                text, name, before = file.read_text(encoding="utf-8"), file.relative_to(SITE / "content").as_posix(), {}
                for source in BLOCK.findall(text):
                    step = qgisrun.Step(yaml.safe_load(source), catalog, before)
                    before[step.id] = step
                    steps[name, step.id] = step
                if not before:
                    continue
                folder = pathlib.Path(held) / str(len(pages))
                folder.mkdir()
                gather(text, before.values(), folder)
                pages.append({"page": name, "folder": str(folder), "steps": [
                    {"id": s.id, "code": s.code(),
                     "read": [(o["name"], o["kind"]) for o in s.tool["outputs"] if o["name"] in s.expect or (a.show and o in s.made and o["kind"] != "model")]}
                    for s in before.values()]})
        if not pages:
            print("no page with a tfqgisrun block")
            return 0
        job, worker, result = (pathlib.Path(held) / n for n in ("job.json", "worker.py", "result.json"))
        job.write_text(json.dumps({"provider": str(ROOT / "qgis" / "provider"), "pages": pages}), encoding="utf-8")
        worker.write_text(WORKER, encoding="utf-8")
        threads = dict.fromkeys(("TERRAFLUX_THREADS", "OMP_NUM_THREADS", "RAYON_NUM_THREADS", "GDAL_NUM_THREADS"), "4")
        env = {**threads, **os.environ, "TERRAFLUX_EXE": exe, "QT_QPA_PLATFORM": "offscreen", "PYTHONIOENCODING": "utf-8"}
        for k in ("PYTHONPATH", "PYTHONHOME"):
            env.pop(k, None)
        r = subprocess.run([a.qgis, str(worker), str(job), str(result)], env=env, check=False, capture_output=True, text=True,
                           encoding="utf-8", errors="replace")
        if not result.exists():
            sys.exit(f"QGIS did not run:\n{r.stdout[-2000:]}\n{r.stderr[-3000:]}")
        bad = 0
        for got in json.loads(result.read_text(encoding="utf-8")):
            step, said = steps[got["page"], got["id"]], f"{got['page']} [{got['id']}]"
            if "went wrong" in got:
                bad += 1
                print(f"FAIL {said}\n{got['went wrong']}")
                continue
            if a.show:
                for o in step.made:
                    v = got.get(o["name"])
                    if isinstance(v, list):
                        print(f"  {said} {o['name']}: {','.join(v[0])}")
                        print("\n".join("    " + ",".join(str(round(x, 4) if isinstance(x, float) else x) for x in row) for row in v[1][:120]))
                    else:
                        print(f"  {said} {o['name']}: {v}")
            wrong = [f"{o['label']}: {w}" for name, (o, what) in step.expect.items() for w in compare(what, got[name])]
            bad += bool(wrong)
            print(("FAIL " if wrong else "ok   ") + said + "".join(f"\n     {w}" for w in wrong))
    print(f"{len(steps)} blocks in {len(pages)} pages, {bad} wrong")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.path.insert(0, str(HERE))
    from one_at_a_time import held  # (heavy runs take turns)

    with held():
        sys.exit(main())
