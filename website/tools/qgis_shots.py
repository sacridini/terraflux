"""The pictures of QGIS in the tutorials, taken from a real QGIS running the page's own ```tfqgisrun blocks.

    python website/tools/qgis_shots.py website/figures/fragmentation/qgis.yaml            # every picture of the file
    python website/tools/qgis_shots.py website/figures/fragmentation/qgis.yaml --only fad # those with this in their names

The file lists the pages and, for each, its pictures (written to static/img/<page>/<name>.png):

    tutorials/fragmentation/fragmentation-and-habitat-loss:
      - { name: qgis-form, form: fad }                    # the tool's window, filled as the block says
      - name: qgis-fad                                    # QGIS's window after the blocks up to this one
        window: fad
        show: [classes]                                   # the results left on, "other.map" for another block's
        extent: [x0, y0, x1, y1]                          # as shares of the layer, from its bottom left (default: all, with a margin)
        search: density                                   # what is typed in the toolbox
        band: CANAPE_CODE                                 # the band shown, by its name or number (default: the first)
        max: 0.1                                          # the ramp's end, when the text has the reader set it
        by: ProtConn                                      # polygons or points: Graduated on this field (`classes`, `ramp`)
        colours: { 1: ["#1f7a3d", Interior] }             # a value's colour and name, when the text has the reader give them
      - { name: model, model: /data/tutorials/x.model3 }  # a model of the site in the model designer

QGIS has no window on the screen (Qt's offscreen platform) and a profile of its own in website/.cache, in English: the
user's is never touched. QGIS: `--qgis`, TERRAFLUX_QGIS or the one installed. terraflux: TERRAFLUX_EXE, else target/.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
SITE, ROOT = HERE.parent, HERE.parents[1]
sys.path[:0] = [str(SITE), str(HERE)]

import yaml
from check_qgis_blocks import BLOCK, gather
from lib import qgisrun

INI = """[PythonPlugins]
terraflux=true
processing=true

[locale]
overrideFlag=true
userLocale=en_US
globalLocale=en_US

[qgis]
style=fusion
checkVersion=false
showTips340=false
showTips334=false

[app]
projections\\unknownCrsBehavior=NoAction
"""

INSIDE = r'''
import json, os, pathlib, sys, traceback
from qgis.PyQt.QtCore import QEventLoop, Qt, QTimer
from qgis.PyQt.QtWidgets import QApplication, QDialog, QDockWidget, QLineEdit, QTreeView, QWidget
from qgis.PyQt.QtGui import QColor
from qgis.core import (QgsClassificationEqualInterval, QgsGraduatedSymbolRenderer, QgsPalettedRasterRenderer, QgsProject,
                       QgsRasterLayer, QgsRectangle, QgsSettings, QgsStyle, QgsVectorLayer)
from qgis.utils import iface

job = json.load(open(os.environ["TF_SHOTS"], encoding="utf-8"))

def rest(ms=300):
    loop = QEventLoop(); QTimer.singleShot(ms, loop.quit); loop.exec_() if hasattr(loop, "exec_") else loop.exec()

def layer(path):
    """The page's file as a layer of the project, once."""
    for l in QgsProject.instance().mapLayers().values():
        if l.name() == pathlib.Path(path).stem:
            return l
    l = QgsRasterLayer(path, pathlib.Path(path).stem)
    l = l if l.isValid() and pathlib.Path(path).suffix != ".csv" else QgsVectorLayer(path, pathlib.Path(path).stem, "ogr")
    return QgsProject.instance().addMapLayer(l)

def main():
    import processing
    # (no window asks which transformation to use between two CRSs: no one would answer it)
    QgsSettings().setValue("Projections/promptWhenMultipleTransformsExist", False)
    QgsSettings().setValue("app/projections/promptWhenMultipleTransformsExist", False)
    win = iface.mainWindow()
    for page in job["pages"]:
        os.chdir(page["folder"])
        QgsProject.instance().clear()
        names, by_id = {}, {}
        for shot in page["models"]:
            from processing.modeler.ModelerDialog import ModelerDialog
            from qgis.core import QgsProcessingModelAlgorithm
            model = QgsProcessingModelAlgorithm()
            if not model.fromFile(shot["model"]):
                raise ValueError("no model in " + shot["model"])
            d = ModelerDialog.create(model)
            d.resize(*shot.get("size", (1360, 760))); d.show(); rest(1200)
            d.view().centerOn(d.view().scene().itemsBoundingRect().center()); rest(300)
            d.grab().save(shot["file"]); d.hide(); rest(100)
        for step in page["steps"]:
            for f in step["files"]:
                layer(os.path.abspath(f))
            for shot in step["forms"]:
                given = {k: (layer(os.path.abspath(v)).id() if k.startswith("INPUT_") and isinstance(v, str) and not v.startswith("@")
                             else by_id[v[1:]].id() if k.startswith("INPUT_") and isinstance(v, str) else v) for k, v in step["given"].items()}
                d = processing.createAlgorithmDialog("terraflux:" + step["tool"], given)
                d.resize(*shot.get("size", (980, 640))); d.show(); rest(700)
                d.grab().save(shot["file"]); d.close(); rest(100)
            if not step["run"]:
                continue
            before = set(QgsProject.instance().mapLayers())
            exec(step["code"].replace("processing.run(", "processing.runAndLoadResults("), {"processing": processing}, names)
            made = [l for i, l in QgsProject.instance().mapLayers().items() if i not in before]
            for name, label in step["made"]:
                found = next((l for l in made if l.name() == label), None)
                if found is not None:
                    by_id[f"{step['id']}.{name}"] = found
            for shot in step["windows"]:
                shown = [by_id[n if "." in n else f"{step['id']}.{n}"] for n in shot["show"]]
                on = {l.id() for l in shown}
                tree = QgsProject.instance().layerTreeRoot()
                for node in tree.findLayers():
                    node.setItemVisibilityChecked(node.layerId() in on); node.setExpanded(node.layerId() in on)
                win.resize(*shot.get("size", (1360, 800))); win.show()
                for dock in win.findChildren(QDockWidget):
                    dock.setVisible(dock.objectName() in ("Layers", "ProcessingToolbox"))
                box = win.findChild(QDockWidget, "ProcessingToolbox")
                for line in box.findChildren(QLineEdit)[:1]:
                    line.setText(""); line.setText(shot.get("search", ""))
                for tools in box.findChildren(QTreeView):
                    tools.expandAll()
                first = shown[0]
                if "by" in shot:    # (Symbology > Graduated, on this field)
                    ramp = QgsStyle.defaultStyle().colorRamp(shot.get("ramp", "Viridis"))
                    graduated = QgsGraduatedSymbolRenderer(shot["by"])
                    graduated.setSourceColorRamp(ramp)
                    graduated.setClassificationMethod(QgsClassificationEqualInterval())
                    graduated.updateClasses(first, shot.get("classes", 5)); graduated.updateColorRamp(ramp)
                    first.setRenderer(graduated); first.triggerRepaint()
                    iface.layerTreeView().refreshLayerSymbology(first.id())
                def ends(least, most):
                    r = first.renderer().clone(); shader = r.shader().rasterShaderFunction()
                    low, high = shader.minimumValue(), shader.maximumValue()
                    items = shader.colorRampItemList()
                    for it in items:
                        it.value = least + (it.value - low) * (most - least) / (high - low); it.label = f"{it.value:g}"
                    shader.setColorRampItemList(items); shader.setMinimumValue(least); shader.setMaximumValue(most)
                    r.setClassificationMin(least); r.setClassificationMax(most); first.setRenderer(r); first.triggerRepaint()
                    iface.layerTreeView().refreshLayerSymbology(first.id())
                band = 1
                if "band" in shot:    # (Symbology > Band)
                    called = [first.bandName(b + 1).partition(": ")[2] for b in range(first.bandCount())]
                    band = called.index(str(shot["band"])) + 1 if str(shot["band"]) in called else int(shot["band"])
                    r = first.renderer()
                    if hasattr(r, "classes"):
                        r = QgsPalettedRasterRenderer(first.dataProvider(), band, r.classes())
                    else:
                        r = r.clone()
                        (r.setInputBand if hasattr(r, "setInputBand") else r.setBand)(band)
                    first.setRenderer(r); first.triggerRepaint(); iface.layerTreeView().refreshLayerSymbology(first.id())
                    if not hasattr(r, "classes"):    # (Min / max, for the ramp of this band)
                        s = first.dataProvider().bandStatistics(band)
                        ends(s.minimumValue, s.maximumValue)
                if "colours" in shot:    # (what the reader gives by hand in the layer's properties)
                    first.setRenderer(QgsPalettedRasterRenderer(first.dataProvider(), band, [
                        QgsPalettedRasterRenderer.Class(float(v), QColor(c), t) for v, (c, t) in shot["colours"].items()]))
                    first.triggerRepaint(); iface.layerTreeView().refreshLayerSymbology(first.id())
                if "max" in shot:    # (Symbology > Max, the ramp's end)
                    ends(first.renderer().shader().rasterShaderFunction().minimumValue(), shot["max"])
                e, (x0, y0, x1, y1) = first.extent(), shot.get("extent", (-0.04, -0.04, 1.04, 1.04))
                w, h = e.width(), e.height()
                iface.setActiveLayer(first)
                iface.messageBar().clearWidgets()
                canvas = iface.mapCanvas()
                QgsProject.instance().setCrs(first.crs())    # (none when the data has none: in degrees a map in metres is cut)
                canvas.setDestinationCrs(first.crs())
                rest(300)
                canvas.setExtent(QgsRectangle(e.xMinimum() + x0 * w, e.yMinimum() + y0 * h, e.xMinimum() + x1 * w, e.yMinimum() + y1 * h))
                canvas.refresh(); canvas.waitWhileRendering(); rest(700); canvas.waitWhileRendering()
                win.grab().save(shot["file"])

def go():
    try:
        main()
        said = "ok"
    except Exception:
        said = traceback.format_exc()
    open(job["said"], "w", encoding="utf-8").write(said)
    os._exit(0)

QTimer.singleShot(2500, go)
'''


def qgis() -> str | None:
    for folder in sorted(pathlib.Path("C:/Program Files").glob("QGIS 3*")) if os.name == "nt" else []:
        for name in ("qgis-ltr.bat", "qgis.bat"):
            if (folder / "bin" / name).exists():
                return str(folder / "bin" / name)
    return shutil.which("qgis")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("file", type=pathlib.Path)
    ap.add_argument("--only", default="")
    ap.add_argument("--qgis", default=os.environ.get("TERRAFLUX_QGIS") or qgis())
    a = ap.parse_args()
    exe = os.environ.get("TERRAFLUX_EXE") or next(
        str(p) for k in ("debug", "release") for p in (ROOT / "target" / k).glob("terraflux*") if p.name in ("terraflux", "terraflux.exe"))
    catalog, pages = qgisrun.tools(), []
    profile = SITE / ".cache" / "qgis-shots"
    shutil.rmtree(profile, ignore_errors=True)
    home = profile / "profiles" / "shots"
    (home / "QGIS").mkdir(parents=True)
    (home / "QGIS" / "QGIS3.ini").write_text(INI, encoding="utf-8")
    shutil.copytree(ROOT / "qgis" / "terraflux", home / "python" / "plugins" / "terraflux",
                    ignore=shutil.ignore_patterns("__pycache__"))
    with tempfile.TemporaryDirectory(prefix="terraflux-shots-", ignore_cleanup_errors=True) as held:
        for page, shots in yaml.safe_load(a.file.read_text(encoding="utf-8")).items():
            text, before = (SITE / "content" / f"{page}.md").read_text(encoding="utf-8"), {}
            shots = [s for s in shots if a.only in s["name"] or a.only in page]
            if not shots:
                continue
            for source in BLOCK.findall(text):
                step = qgisrun.Step(yaml.safe_load(source), catalog, before)
                before[step.id] = step
            folder, images = pathlib.Path(held) / str(len(pages)), SITE / "static" / "img" / page
            folder.mkdir(), images.mkdir(parents=True, exist_ok=True)
            gather(text, before.values(), folder)
            for s in shots:
                s["file"] = str(images / f"{s['name']}.png")
                if "model" in s:
                    s["model"] = str(SITE / "static" / s["model"].lstrip("/"))
                elif s.get("form", s.get("window")) not in before:
                    sys.exit(f"{page}: {s['name']}: no block {s.get('form', s.get('window'))!r}")
            # (a block runs when a picture needs it, or a block that runs reads it)
            needed = [s["window"] for s in shots if "window" in s]
            needed += [n.partition(".")[0] for s in shots for n in s.get("show", []) if "." in n]
            needed += [src.id for s in shots if "form" in s for src in read_by(before[s["form"]])]
            for n in needed:
                needed += [src.id for src in read_by(before[n]) if src.id not in needed]
            pages.append({"folder": str(folder), "models": [s for s in shots if "model" in s], "steps": [{
                "id": s.id, "tool": s.tool["name"], "code": s.code(), "files": s.files() if s.id in needed or any(x.get("form") == s.id for x in shots) else [],
                "given": {(f"INPUT_{f['name']}" if i else f["name"]).upper(): ", ".join(map(str, v)) if isinstance(v, list) and not i else v
                          for f, i, v in s.filled},
                "made": [(o["name"], o["label"]) for o in s.made], "run": s.id in needed,
                "forms": [x for x in shots if x.get("form") == s.id], "windows": [x for x in shots if x.get("window") == s.id],
            } for s in before.values()]})
        job, code, said = (pathlib.Path(held) / n for n in ("job.json", "inside.py", "said.txt"))
        job.write_text(json.dumps({"pages": pages, "said": str(said)}), encoding="utf-8")
        code.write_text(INSIDE, encoding="utf-8")
        threads = dict.fromkeys(("TERRAFLUX_THREADS", "OMP_NUM_THREADS", "RAYON_NUM_THREADS", "GDAL_NUM_THREADS"), "4")
        env = {**threads, **os.environ, "TF_SHOTS": str(job), "TERRAFLUX_EXE": exe, "QT_QPA_PLATFORM": "offscreen",
               "TERRAFLUX_QGIS_TOOLS": str(ROOT / "qgis" / "provider")}
        if os.name == "nt":
            env["QT_QPA_FONTDIR"] = "C:\\Windows\\Fonts"
        for k in ("PYTHONPATH", "PYTHONHOME"):
            env.pop(k, None)
        r = subprocess.Popen([a.qgis, "--nologo", "--noversioncheck", "--lang", "en", "--profiles-path", str(profile), "--profile", "shots",
                              "--code", str(code)], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
        try:
            heard = r.communicate(timeout=900)[0]
        except subprocess.TimeoutExpired:
            if os.name == "nt":    # (QGIS is a child of its .bat, and would go on without it)
                subprocess.run(["taskkill", "/F", "/T", "/PID", str(r.pid)], check=False, capture_output=True)
            r.kill()
            heard = "stopped after 15 minutes\n" + r.communicate()[0]
        words = said.read_text(encoding="utf-8") if said.exists() else f"QGIS ended without a word:\n{heard[-4000:]}"
    print(words)
    return words != "ok"


def read_by(step) -> list:
    """The earlier blocks whose results this one takes."""
    found = []
    step.sources(lambda place: found.append(place[0]))
    return found


if __name__ == "__main__":
    sys.path.insert(0, str(HERE))
    from one_at_a_time import held  # (heavy runs take turns)

    with held():
        sys.exit(main())
