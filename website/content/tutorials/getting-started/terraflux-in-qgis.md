---
title: Terraflux in QGIS
short: Terraflux in QGIS
description: From QGIS with no plugin to a model of your own - add Terraflux's tools to QGIS, run the first one, chain it with QGIS's in the model designer, and repeat it over many settings in a batch.
order: 80
level: beginner
time: 30 min
ops: [raster.reclassify, landscape.mspa]
---

In this tutorial you will put Terraflux's tools in QGIS, find how much of the forest around Hanover is **core forest** (forest far enough
from its edges), and then do it in three ways: tool by tool, as a model that you run with one click, and as a batch over six edge
widths. You need no experience with Terraflux. It helps to have opened a map in QGIS before.

It is the way into the sections **In QGIS** of the other tutorials: each of them does its analysis with these tools, in this manner.

## The idea: the tools in QGIS, the work in Terraflux

QGIS keeps its analysis tools in one list, the **Processing toolbox**. A plugin that comes with Terraflux adds a group to it, with the
operators of the application as tools. You fill a form with the layers of your project, and press **Run**. Behind the form, QGIS calls the
Terraflux installed on your computer, which does the work and gives the result back as a layer.

So there are two ways to use Terraflux, and they give the same numbers:

- **the application** keeps the whole analysis on a canvas, with loops, scenarios, plots and reports, and runs again only what a change
  touches ([A tour of Terraflux](../tour/));
- **QGIS** is handy when your data and your maps are already there, and you need one tool or a short chain of them.

## What you need

- **Terraflux** ([installation](/quickstart/)) and **QGIS 3.34 or newer**, opened at least once.
- [getting-started.zip](/data/tutorials/getting-started/getting-started.zip), extracted to a folder. This tutorial uses `clc.tif`, the
  CORINE land cover around Hanover, in Germany (2000 x 2000 cells of 25 m), and `window.tif`, a piece of it of 15 x 15 km.

## Add the tools to QGIS

1. Close QGIS. In Terraflux, choose **Help > QGIS plugin...** and press **Add to QGIS**.
2. Open QGIS. In **Plugins > Manage and Install Plugins... > Installed**, tick **Terraflux**.
3. Open the toolbox with **Processing > Toolbox**. The group **Terraflux** is in the list.

You do this once. [The plugin's page](/app/qgis-plugin/) has the other ways, and what to do when something is wrong.

## Run the first tool

Add `clc.tif` to the project: drag it from the file manager into QGIS. Its values are classes of land cover, and 23, 24 and 25 are the
forests. The first tool makes a map with 2 where there is forest and 1 elsewhere, the two values the next one reads.

Type `reclassify` in the search box of the toolbox. QGIS has tools of this name too: take **Reclassify by rules**, of the group
**Terraflux > Data preparation**. Double-click it, choose `clc` in **Map**, and write the rules:

```tfqgisrun
tool: raster_reclassify
id: forest
with:
  map: clc.tif
  rules: "23..25 -> 2; * -> 1"
expect:
  map: |
    value,cells
    2,824612
```

![The form of a tool](/img/tutorials/getting-started/terraflux-in-qgis/form.png "The form of the tool: the settings on the left, what they mean on the right.")

Press **Run**. The new layer is **temporary**: QGIS deletes it when it closes. To keep a result, choose a file in the form, or use
**Make Permanent** in the layer's menu.

!!! tip "The blocks of the tutorials"
    The box above is how the tutorials show a tool: its name, and the settings to change under the names they have in the form. What is
    not in the box stays as it is. **In QGIS's Python console**, at its foot, is the
    same run as code.

## Give its result to another tool

A tool's result is a layer like any other, so the next tool can read it. **Morphological pattern analysis (MSPA)**, in **Habitat patterns**,
tells the core of the forest from its edges and the strips between its patches (Soille & Vogt, 2009). In **Land cover or habitat map**,
choose the layer that the first tool made. **Edge width (cells)** is how deep the edge goes into the forest: 2 cells are 50 m.

```tfqgisrun
tool: landscape_mspa
id: mspa
with:
  map: "@forest.map"
  edge_width: 2
```

![The result in QGIS](/img/tutorials/getting-started/terraflux-in-qgis/mspa.png "The forest around Hanover: core in green, edge in black. The names and colours of the classes come with the layer.")

The colours and the names of the classes are the ones of the application. To know how much there is of each class, use a tool of QGIS:
**Raster layer unique values report**, in **Raster analysis**, counts the cells of each value and gives their area. Core is the value 17:
419.8 km², 81% of the forest.

## Make a model of the three tools

To do the same with another map, you would fill three forms again. QGIS's **model designer** keeps the chain, and a model mixes
Terraflux's tools and QGIS's.

1. Open **Processing > Graphical Modeler...** (**Model Designer** in newer versions).
2. From **Inputs**, on the left, drag **Raster Layer** to the canvas, and name it `Land cover`. Drag **Number**, and name it `Edge width`,
   with a default of 2.
3. From **Algorithms**, drag **Reclassify by rules**. Beside **Map**, press the button and choose **Model Input**, then `Land cover`. Write
   the rules as before.
4. Drag **Morphological pattern analysis (MSPA)**. Its map is an **Algorithm Output**, the one of the first tool. **Edge width (cells)** is
   the **Model Input** `Edge width`. Give its result a name, `Pattern`: a result with a name is kept.
5. Drag QGIS's **Raster layer unique values report**. Its input is the output of MSPA. Name its table `Cells of each class`.
6. Give the model a name and a group, save it, and run it with the green arrow.

![The model in QGIS's model designer](/img/tutorials/getting-started/terraflux-in-qgis/model.png "The model: two inputs, two tools of Terraflux and one of QGIS.")

You can also take it ready:
[forest-pattern.model3](/data/tutorials/getting-started/terraflux-in-qgis/forest-pattern.model3). In the toolbox, press the button of the
models (the gears) and choose **Add Model to Toolbox...**. It then appears in the toolbox, under **Models**, as one tool with two settings.

!!! tip "Long chains"
    Between two tools the map is written to disk and read again. For a chain of many steps over large maps, build the model in the
    application and run it with **Run a Terraflux model**, in this same toolbox: the maps stay in memory.

## Repeat it over many settings

How much core there is depends on the edge width. To compare six of them on the smaller map, make the forest of `window.tif` first:

```tfqgisrun
tool: raster_reclassify
id: window
with:
  map: window.tif
  rules: "23..25 -> 2; * -> 1"
```

Then open *Morphological pattern analysis (MSPA)* again and press **Run as Batch Process...**, at the foot of its form. The batch is a table,
with a row for each run and a column for each setting:

1. In **Land cover or habitat map**, choose the forest of `window.tif` in the first row, then **Autofill > Fill Down** to repeat it.
2. Add rows with the green **+**, up to six, and write 1, 2, 3, 4, 6 and 8 in **Edge width (cells)**.
3. In the column of the result, press **...** and give a name such as `mspa_`; in the window that opens, choose **Fill with parameter
   values** and *Edge width (cells)*, so that each file has its width in its name.
4. Press **Run**.

The first row, for example, is this run:

```tfqgisrun
tool: landscape_mspa
id: narrow
with:
  map: "@window.map"
  edge_width: 1
```

The core falls from 88.1% of the forest with an edge of 25 m to 41.1% with one of 200 m:

| Edge width (cells) | Edge (m) | Core (% of the forest) |
|---|---|---|
| 1 | 25 | 88.1 |
| 2 | 50 | 77.2 |
| 3 | 75 | 70.0 |
| 4 | 100 | 63.6 |
| 6 | 150 | 51.1 |
| 8 | 200 | 41.1 |

This is why the edge width has to come from what you know of the species, and be told with the result. [Your first model](../first-model/)
makes the same comparison in the application.

## Common pitfalls

- **A tool of QGIS with a similar name.** Several names are in both. Look at the group: Terraflux's tools are under **Terraflux**.
- **A map in degrees.** A width in cells or a distance in metres needs a projected coordinate system. Reproject first
  ([Coordinate systems](../coordinate-systems/#in-qgis)).
- **Maps on different grids.** Tools with several maps need them on the same cells
  ([One grid for all your maps](../one-grid/#in-qgis)).
- **The first band.** A tool that reads one map takes the first band of the file. To take another, choose it in **Advanced Parameters**.
- **A result that disappeared.** It was a temporary layer. Save the ones you want to keep.
- **Layers with the same name.** Several runs of a tool make layers of the same name. Rename them (++f2++ in the **Layers** panel) before you
  give them to another tool.

## Going further

- The sections **In QGIS** of the other tutorials, such as [MSPA](../../habitat-patterns/mspa/#in-qgis),
  [Fragmentation](../../fragmentation/fragmentation-and-habitat-loss/#in-qgis) or
  [Habitat quality](../../ecosystem-services/habitat-quality/#in-qgis).
- [Terraflux in QGIS](/app/qgis-plugin/), the plugin's page: every tool, and how to check and repair the plugin.
- [Export to QGIS](/app/qgis/): a run of the application as a QGIS project.

## References

- Soille, P., & Vogt, P. (2009). Morphological segmentation of binary patterns. *Pattern Recognition Letters*, 30(4), 456-459.
  https://doi.org/10.1016/j.patrec.2008.10.015
