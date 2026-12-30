---
title: Terraflux in QGIS
short: QGIS plugin
description: Run Terraflux's tools from QGIS's Processing toolbox - how to add them, use them on your layers, chain them with other tools, and put right what goes wrong.
order: 52
---

If you already work in QGIS (a free GIS), you can run Terraflux from there. A **plugin** that comes with Terraflux
adds its tools to QGIS's **Processing toolbox**, the list of tools QGIS keeps on the right of its window. You choose your
layers in a form, press **Run**, and the result is added to your project, in the colours it has in Terraflux.

The work is done by the Terraflux installed on your computer, not by QGIS. So the results are the same as in the
application, they come at Terraflux's speed, and an error in a tool does not close QGIS.

## Add it to QGIS

You need [Terraflux](/quickstart/) and QGIS **3.34 or newer** (QGIS 4 included). Open QGIS at least once before, so that
it makes its folders.

1. **Put the plugin in QGIS.** On Windows, tick **Add Terraflux's tools to QGIS** on the installer's last page. On any
   system, Terraflux offers the plugin when it finds a QGIS on the computer. You can also choose **Help > QGIS
   plugin...** in Terraflux and press **Add to QGIS**, or write `terraflux qgis install` in a terminal.
2. **Open QGIS** (close it first if it was open).
3. **Tick Terraflux** in **Plugins > Manage and Install Plugins... > Installed**. This is done once.
4. Open the toolbox with **Processing > Toolbox** and look for the group **Terraflux**.

Add the plugin again only when you install another QGIS or make another *profile* (a separate set of QGIS settings).
When Terraflux is updated, the tools in QGIS are those of the new version by themselves: the plugin is small, and it
loads them from Terraflux each time QGIS opens.

## Run a tool

Double-click a tool to open its form. For example, for a map of forest patterns with **MSPA**:

1. **Habitat patterns > Morphological pattern analysis (MSPA)**.
2. Choose your land cover raster, and write the code of the forest in **Habitat classes** (several codes: `1, 2`).
3. Press **Run**. The map of cores, bridges, edges and islets is added to the project, with its legend.

Some things work the same way in every tool:

- **Any layer of the project** can be an input: a file, a layer in memory, a filtered layer, or only the features selected
  (tick *Selected features only*). A raster must be a file: save a web layer first.
- **Advanced parameters** hold the settings you seldom need. Their defaults are those of the reference tools.
- **Results are temporary** unless you choose a file. Other results, such as a table beside a map, are in the same form:
  choose where to save them, or skip them.
- **Several maps of different years** go in one list. Put the year in each layer's name (`land_2000`, `land_2010`): the tool
  reads it as the date.
- **A table** can be any table of the project: a CSV file, a sheet, or the table of a layer. The help of the setting says
  which columns it needs.
- **Numbers for each class** are written as `1: 120, 2: 35`: the class, then its number.
- The panel on the right explains each setting, and **Help** opens the method's page on this site.

## Chain tools

The tools are ordinary Processing tools, so QGIS can combine them with its own:

- in the **model designer** (**Processing > Graphical Modeler**), the result of a Terraflux tool can go into a QGIS
  tool, and the other way round;
- **Run as Batch Process...** repeats a tool over many files;
- in QGIS's **Python console**, a tool is called by its name:

```python
import processing

processing.run("terraflux:landscape_mspa", {
    "INPUT_MAP": "land_cover.tif",
    "FOREGROUND": "1",
    "OUTPUT_MAP": "mspa.tif",
})
```

**Run a Terraflux model** runs a whole model made in the application (a `.toml` file). You can replace its inputs by
your layers and choose one of its scenarios. A model with many steps is faster this way than a chain of tools,
because the maps between the steps are not written to disk.

## The tools

```tfqgis
```

Almost every operator of the application is here, alone or as a part of a tool: what passes between operators in
memory, such as image objects or a fitted model, stays inside one tool, from files to files. A few tools need more:

- **Downloads** (GBIF, climate, elevation, satellite scenes) need the internet.
- **Segment Anything** and the **embeddings by a foundation model** need
  [ONNX Runtime](https://onnxruntime.ai) on the computer.

What is left out are the parts of a model, such as loops and branches, and the charts: QGIS has its own model designer.

## When something is wrong

Terraflux can check the plugin and repair it. The same check is in three places:

- **in QGIS**: **Plugins > Terraflux > Check and repair...**
- **in Terraflux**: **Help > QGIS plugin...**
- **in a terminal**: `terraflux qgis status` tells, `terraflux qgis repair` also puts right.

It runs a small model, looks for the tools, and looks at each profile of QGIS: a plugin that is missing, old,
changed or incomplete, or that points to a Terraflux moved elsewhere. It changes nothing but the plugin's own folder.

| What you see | What to do |
|---|---|
| *Terraflux is not installed on this computer* | Install [Terraflux](/quickstart/), then open QGIS again. |
| The toolbox has no **Terraflux** group | Tick the plugin in **Plugins > Manage and Install Plugins... > Installed**. |
| *This Terraflux came without its QGIS tools* | Install Terraflux again from the site: this copy is old or incomplete. |
| *Another plugin* is in the folder `terraflux` | Move that folder elsewhere, then repair. |

To use another Terraflux than the one that added the plugin, set `terraflux/program` to its path in **Settings > Options >
Advanced**.

## Take it out

**Help > QGIS plugin... > Remove from QGIS**, or `terraflux qgis uninstall`. On Windows, removing Terraflux also removes
the plugin. On macOS and Linux, take it out before you delete Terraflux.

## Going further

- [Terraflux in QGIS](/tutorials/getting-started/terraflux-in-qgis/), a tutorial: the first tool, a model with QGIS's tools, a batch.
- The [tutorials](/tutorials/): each analysis has a section **In QGIS**, with the tools and the settings.
- [Export to QGIS](/app/qgis/): a run of the application written as a QGIS project.
- [Operators](/operators/): every tool's method, settings and references.
- [Models](/cli/models/): how to write and run a model.
