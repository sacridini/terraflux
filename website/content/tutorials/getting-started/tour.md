---
title: A tour of Terraflux
short: A tour of the application
description: The window and its panes, the Templates menu and its groups, opening and running a template, the operators' library and the / search, the viewer, basemaps and the settings, for someone who has never used the application.
order: 10
level: beginner
time: 20 min
template: MSPA of a forest
ops: [nlm.random_cluster, raster.reclassify, landscape.mspa]
---

This tutorial is the first thing to read after installing Terraflux. You will open the application, learn the
name and the job of every part of its window, open a ready-made model from the **Templates** menu, run it, look at
its map, change one of its settings, and find your way to the hundreds of operators it holds. You need no data of
your own and no experience with GIS software: everything here runs on maps that Terraflux draws by itself. At the
end you will know where things are, which is all the later tutorials assume.

## The idea: an analysis is a chain of boxes

Most GIS software works through menus: you open a map, choose *Raster > Reclassify* in a menu, fill a dialog, get
a new map, choose the next tool, and so on. When you want to do it again with another map, or with a different
setting halfway through, you repeat every click.

Terraflux keeps the chain itself. Each step of an analysis is a **node**: a box that runs one **operator** (read a
map, reclassify it, compute a fragmentation index...). The boxes are joined by **connections** that carry a map,
a table or a number from the output of one node to the input of the next. The whole chain is a **model**. Because
the model is kept, you can change any step and run it again: Terraflux recomputes only what that change touches.
A model is saved as a small text file that you can share, put in the supplementary material of a paper, or run on
another computer from the command line.

This way of working is called *visual programming* or a *model builder*; ecologists may know it from ArcGIS's
ModelBuilder, QGIS's graphical modeler or the land change software Dinamica EGO (Soares-Filho et al., 2002), whose
models are drawn the same way.

!!! science "Key idea"
    A model is a **graph**: nodes are operations, connections are the data passed between them. The graph says
    *what depends on what*, so the application knows the order to run the nodes in, and which nodes need to run
    again when you change one.

## When to use the application, and when the command line

Terraflux is two things in one program:

- the **application**, a window where you build, run and look at models: this tutorial;
- the **command line** (`terraflux run`, `terraflux check`...), which runs the same model files without a window:
  for long runs, many runs, servers and clusters. [Your first model](../first-model/) shows it.

You will usually build and check a model in the application and, when it is right, run it as many times as you need
from the command line. Nothing is lost between the two: they read and write the same file.

## What you need

Only Terraflux, installed as the [Quickstart](/quickstart/) explains. The templates used here draw their own maps
with *neutral landscape models*, random maps with a known structure (Gardner et al., 1987; Sciaini et al., 2018),
so they run without any file.

## The window

Open Terraflux (from the Start menu on Windows, Applications on macOS, the menu of your desktop on Linux, or by
typing `terraflux app` in a terminal). While the model is empty, the canvas holds the **Start a model** page:
*Start from your data* (open a raster or vectors, *Use my data* for a land change model or a template, open a
model), *Learn* (links to the tutorials) and *Start from a task*, the templates by group, with a *tutorial* link
beside those that have one. *Close* hides it; *Show this page when the model is empty* turns it off for good.

![The empty window of Terraflux](/img/tutorials/getting-started/tour/empty.png "Terraflux as it opens: the toolbar at the top, the Model pane in the whole window, its canvas holding the Start a model page, the Operators and Files drawers at its left edge, and a line of keyboard hints at the bottom. The other panes come when they have something to show. Screenshot of Terraflux 1.59 on Windows (the theme Slate).")

Here is the same window after a template has run, with its parts numbered. The template brings the Document and
the Viewer as tabs behind the Model's, and the **Prepare** drawer at the window's left edge, with the Operators
and Files drawers; here the Viewer's tab was dragged below the Model, to see both:

![The parts of the window](/img/tutorials/getting-started/tour/window.png "The window with the template 'MSPA of a forest' run, the Viewer dragged below the Model. Numbers are explained below. Screenshot of Terraflux 1.59 on Windows (the theme Slate).")

1. **The toolbar.** The **File** menu (*New model*, *Open...*, *Open recent*, *Save*, *Save as...*, *Open a raster
   or vectors...*, *Compare* and *Export report*), *Templates* (models to start from), *Operators* (the library
   as a menu), *Edit* (*Find and replace...*), *View* (panes on and off) and *Help* (the tutorials, the start
   page); at the right, **Tools** (*Use my data...*, a land change model from your maps: the model first, then
   your files; *Many runs...*, *Computers...* and *Assistant...*; on a wide window they are buttons on the bar
   itself) and **⚙**, the settings. A template run on drawn data says so above the canvas, with its own *Use my
   data...*.
2. **Run and Stop**, then the model's name and how long the last run took (*done in 0.04 s*). **Run** (++f5++) runs
   the whole model. Beside them, **Step** pauses a run after each step of a loop, until *Next* or *Continue* (see
   [Loops](../../building-models/loops/#step-5-run-it-step-by-step)).
3. **A node's box**, here the selected one (outlined in blue): its name, its operator (`landscape.mspa`) in
   small letters and the **⚙** at the right of it, its inputs at the left and its outputs at the right, and under
   them its main **settings**, a row each (`connectivity 8`, `edge_width 1`; a row *+ 2 settings* counts the
   others and unfolds them). Click a value to change it on the box. The **⚙**, a setting the box cannot edit
   (a script, a table, a file) or ++shift+enter++ open all the node's settings in a panel beside the box (shown
   [below](#change-a-setting)): its name (which you can change), what its operator does, its **Inputs** (what is
   connected to it), its **Settings**, then its record: **Note** (what the node is for, shown on the canvas),
   **Why** (why this operator and these settings), the collapsible **References, assumptions, alternatives**, and
   *Delete node*. The same content is in the **Node** pane (**View > Node**), which does not open by itself unless
   you turn on **open the Node pane by itself** in the settings; with no node selected, it holds the model's own
   record (its name, description, request, summary and author).
4. **The drawers** at the window's left edge: **Files**, and **Prepare**, which appears with
   the first data. Move the pointer to a tab and its drawer slides out; a click on the tab opens it as a pane.
   Prepare holds the data of the node selected compared with the model's *reference grid*, and the steps that put
   it on that grid in a click (see [One grid for all your maps](../one-grid/)).
5. **The Model pane**: the canvas where the nodes and their connections are drawn. Its tab has the **Document**
   tab beside it, the same model read as text ([The model's document](../../building-models/the-model-document/)).
   A node is as wide as its
   names need (an input's and an output's never run into each other); drag its right edge to make it wider, and
   double-click the edge to bring it back to the width its names need.
6. **The Model pane's bar**: where you are in the model (*Whole model*, or inside a loop), **Run to here** (run the
   node selected and what it needs, ++ctrl+enter++), **Arrange** (tidy the nodes, ++ctrl+l++), **Undo** and **Redo**, **update after
   every edit** (run again by itself after every change), **Times** (after a run, the boxes coloured by their
   share of its time), **Text** (the model as text) and **Classes** (the model as the tree of its classes).
7. **The Viewer.** It shows what the node selected gives, refreshed at every run; a double click on a node
   brings it to the front with that node's output, and keeps it there as a layer. The **Layers** at the map's
   left list the maps and vectors drawn together (shown or hidden, dragged over or under each other, their
   opacity, *zoom* to see all of one); the *Layers* button above the map hides them.
8. **Save output** (the map shown as a GeoTIFF file, with or without a [[raster.write]] node added to the model),
   the **Plots** of the model (here *Plot: MSPA*, the one shown: what the Viewer shows kept with the model, see
   [Plots and figures](../../building-models/plots-and-tables/)) and **Metadata** (what the file or map says about
   itself: size, cell size, coordinate system, no data...).
9. **The legend**: the classes of the map with their colours and their number of cells (here 300 x 300 cells, of
   which 33,168 are core forest), or a colour bar for continuous values.
10. **The key hints**: a reminder of the mouse and keyboard actions of the pane under the pointer.

!!! tip "Arrange the window your way"
    Every pane is a tab. Drag a tab to put it beside, above or below another; drag it out of the window and it
    becomes a window of its own, to put on a second screen (or right-click the tab: *Open in a window of its
    own*). ++ctrl+w++ closes the tab in front, and **View** turns each pane on or off (*Many runs*, *Computers*,
    *Simulation*, *Areas* and *Validation* are off at first). **View > Reset the layout** brings back the window as
    it first was. Terraflux remembers the layout between sessions.

## Templates: models to start from

A **template** is a small, complete model, made to show how a kind of analysis is built. It opens in the Model
pane, arranges itself, and **runs at once**, so you see its result before you have touched anything. Every node of
a template has a note that says what it does and what to put in its place for your own study (*in its place, a
raster.read of a map of yours*). **File > Use my data...** does that for you: it puts your files in place of the
data a template draws ([The application](/app/window/#use-my-data)).

Open the **Templates** menu. Its templates are in seven groups:

![The Templates menu, the group Patterns open](/img/tutorials/getting-started/tour/templates-menu.png "The Templates menu: seven groups, here Patterns (GuidosToolbox) open, and below them Yours, your own templates.")

| Group | Its templates | Tutorials |
|---|---|---|
| Patterns (GuidosToolbox) | MSPA of a forest, MSPA of your map, Forest from a surface, Fragmentation of a forest, Patterns and objects, Landscape mosaic, MSPA's edge width, Forest gain and loss | [Habitat patterns](../../habitat-patterns/) |
| Landscape metrics | Landscape metrics, Patches and their shapes, Kinds of landscapes | [Landscape metrics](../../landscape-metrics/) |
| Connectivity | Network of a forest (MSPA), Habitat network (Conefor), Circuit connectivity, Least costs and random walks, Restoring a corridor | [Habitat networks](../../habitat-networks/), [Circuit connectivity](../../circuit-connectivity/), [Grid distances](../../grid-distances/) |
| Conservation and restoration | Ecological intactness, Zonation, Marxan and irreplaceability, Conservation planning (linear programming), Irreplaceability of a plan, Restoration plan, Multi-action planning | [Spatial prioritization](../../spatial-prioritization/), [Distance and restoration](../../distance-restoration/) |
| Species | Species distribution model, A species in a warmer climate | [Species distributions](../../species-distributions/) |
| Land change | Dinamica EGO, CLUE-S, Drivers of land change, A city that grows (a loop), Farmers on their parcels (agents), CRAFTY: farmers and foresters, Land change analysis, Validating a simulation | [Land change simulation](../../land-change/) |
| Surfaces and uncertainty | Neutral landscapes, More neutral landscapes, Terrain of a surface, Carbon and its uncertainty | [Surface metrics](../../surface-metrics/), [Uncertainty](../../uncertainty/) |

Hover over a template's name to read what it does. Below the groups, **Yours** lists the templates you saved
yourself ([Your first model](../first-model/#save-your-own-template) shows how).

Each template gives a different kind of result. These six were run from the same menu (here by the command line,
which runs the same files):

```tfgallery
columns: 3
caption: "What six templates give, each in a few seconds and without data of your own: MSPA's classes of a forest, its fragmentation (the density of forest around each forest cell, from red, rare, to dark green, intact; white is not forest), the current of Circuitscape between four patches, the heat load of a terrain, a fractal neutral landscape, and the uncertainty (standard deviation) of a forest's carbon from 500 Monte Carlo draws."
images:
  - { src: /img/tutorials/getting-started/tour/t_mspa-of-a-forest.png, caption: "MSPA of a forest" }
  - { src: /img/tutorials/getting-started/tour/t_fragmentation-of-a-forest.png, caption: "Fragmentation of a forest" }
  - { src: /img/tutorials/getting-started/tour/t_circuit-connectivity.png, caption: "Circuit connectivity" }
  - { src: /img/tutorials/getting-started/tour/t_terrain-of-a-surface.png, caption: "Terrain of a surface" }
  - { src: /img/tutorials/getting-started/tour/t_neutral-landscapes.png, caption: "Neutral landscapes" }
  - { src: /img/tutorials/getting-started/tour/t_carbon-and-its-uncertainty.png, caption: "Carbon and its uncertainty" }
```

## Open and run a template

Let us open the simplest one. It finds the **core** of a forest, the part far enough from its edge that edge
effects (more light, wind, predators, people) do not reach it, with GuidosToolbox's *morphological spatial
pattern analysis*, MSPA (Soille & Vogt, 2009). You do not need to understand MSPA yet: the tutorial
[MSPA](../../habitat-patterns/mspa/) does that. Here it is only an example of a model.

<div class="steps" markdown>

1. Click **Templates**, move to **Patterns (GuidosToolbox)** and click **MSPA of a forest**.
2. Three nodes appear in the Model pane, joined from left to right, and run at once: the title bar says *done in*
   a few hundredths of a second.
3. The Viewer shows the result, the template's Plot **MSPA** (the Viewer's header says *Plot: MSPA*): the forest
   split into core (green), edge (black), perforation (blue), islets, bridges, loops and branches.
4. The node `mspa` is selected (outlined in blue), and its box shows its main settings.

</div>

The model is this graph. The same drawing appears in every tutorial of this site, with the model file under it
(click *Model file (TOML)*):

```tfgraph
#! caption: The template "MSPA of a forest": a map drawn by chance, its forest made the foreground, MSPA, and a Plot of the result.
#! numbered: true
format = "terraflux/1"
name = "MSPA of a forest"

[[nodes]]
id = "landscape"
op = "nlm.random_cluster"
params = { rows = 300, columns = 300, p = 0.55, weights = [0.3, 0.15, 0.55], seed = 7 }
note = "A map of three classes drawn by chance (1 farming, 2 water, 3 forest): in its place, a raster.read of a map of yours."

[[nodes]]
id = "forest"
op = "raster.reclassify"
inputs = { map = "landscape.map" }
params = { rules = "3 -> 2\n* -> 1" }
note = "MSPA reads 2 as the foreground and 1 as the background: the forest (3) becomes 2, every other class 1."

[[nodes]]
id = "mspa"
op = "landscape.mspa"
inputs = { map = "forest.map" }
params = { edge_width = 1, connectivity = 8 }
note = "Core, islet, perforation, edge, loop, bridge and branch, as GuidosToolbox computes them."

[[plots]]
id = "plot"
title = "MSPA"
layers = [{ from = "mspa.map" }]
note = "Its map in the Viewer, in GuidosToolbox's colours, refreshed at every run."
```

Read it from left to right. Node 1, [[nlm.random_cluster]], draws a landscape of 300 x 300 cells in three classes
(1 farming, 2 water, 3 forest). Node 2, [[raster.reclassify]], turns the forest into 2 and everything else into 1,
because MSPA expects 2 for the habitat it analyses (the *foreground*) and 1 for the rest. Node 3,
[[landscape.mspa]], runs MSPA. Each box lists its inputs on the left edge and its outputs on the right; the
connection from `landscape.map` to `forest`'s input `map` is how the map travels. The `[[plots]]` at the end of the
model file is not a node: it is a **Plot**, a view of the result kept with the model, listed in the Viewer's
**Plots** menu (see [Plots and figures](../../building-models/plots-and-tables/)).

![The Model pane with the template](/img/tutorials/getting-started/tour/model-pane.png "The Model pane: the nodes, each with its name, its operator in small letters and its ⚙, its inputs (left) and outputs (right), and its main settings in rows. The green dot at the top right of a node says that it ran; mspa is selected (blue outline).")

### Look at any step

Click a node to select it: the Viewer shows what it gives. Click `landscape` and the Viewer shows the three classes
drawn by chance; click `forest` and you see the two classes MSPA reads. This is how you check a model step by
step: **look at the output of every node** before you trust the last one. A double click on a node shows its map in
the Viewer and keeps it as a layer, to keep it in view while you work on another node.

The small dot at the top right of a node tells how it did in the last run: green when it ran, a darker green when
its result came from the cache (nothing it depends on had changed), orange while it runs, red when it failed.

### Change a setting

Select `mspa`. On its box, the row `edge_width` holds 1: the edge of the forest is one cell wide. Click the
value, type `3` and press ++enter++ (or click elsewhere). Because **update after every edit** is
ticked, the model runs again at once: only `mspa` runs, `landscape` and `forest` come from the cache, and the
Viewer shows wider edges and smaller cores. Settings with a few possible values, such as
`connectivity` (8 or 4 neighbours), are chosen in a list instead. The **⚙** of the box (or ++shift+enter++) opens
all the settings of the node, with what each one means, in a panel beside it:

![The settings panel of mspa](/img/tutorials/getting-started/tour/node-pane.png "The settings panel opened beside the box of mspa (it is placed at the left of the box when the canvas has no room at its right): its operator and what it does, its input map connected to forest.map, and its settings, those the box shows (connectivity, edge_width) and the others. A star marks an input that must be connected. Screenshot of Terraflux 1.51 (the theme Slate).")

Hover over the name of a setting to read what it means. Every setting of every operator is also in the
[operator reference](/operators/).

### Why a cell has its value: Trace

Looking at every step tells you what each node gives. **Trace** answers a narrower question that comes up as soon
as a result surprises you: why does *this* cell have *this* value? Select `mspa`, click a cell of the forest's core
in the Viewer (the cell is outlined), and click **Trace this cell** in the bar above the map; a right click on the
cell offers the same in a menu. The **Trace** pane opens at the right of the window. At its top are the node and the
cell (its row, its column and its coordinates) and a sentence that sums up the answer; under it, a card per node,
from the cell back through the graph to the data, each with the node's value at that cell and how the node made it:

- for map algebra ([[raster.calc]]), its expression, and the same expression with the cell's values in place of
  the names (`2 if 1 == 1 and 0.71 > 0.45 else 1`);
- for an operator that reads the cells around (a moving window), the window of values around the cell;
- for an operator that works patch by patch ([[raster.label]], [[raster.sieve]], [[landscape.mspa]],
  [[metrics.patch]]...), the whole **patch** the cell is in: its class, how many cells it has, joined by 4 or 8
  neighbours as the operator joins them, and the rows and columns it spans; its card's name draws the patch's
  border on the Viewer's map, around the cell (picking another cell lets it go). Here the card of `mspa` names the
  patch of `forest` (class 2) the cell belongs to: a core cell is part of a patch of forest wide enough to have a
  core;
- for an operator that uses the whole map (a regression fitted, a Markov chain), what it does, in a sentence;
- for the data read or drawn, nothing more: the chain ends there.

A card's name selects its node and shows that node's map in the Viewer with the same cell outlined, so you can
walk the chain on the maps themselves; the name of an input in a card jumps to that input's card. When the model
has a loop, **Trace inside the loops** runs it again keeping what the loop's nodes give at that cell, step by step.
A land change allocation ([[lulcc.step]] for CLUE-S and ordered allocation, [[dinamica.step]] for Dinamica EGO's
Expander and Patcher) then tells the steps at which the cell changed class and, at each, the step's demand (the
cells of each class, and how many more or fewer than at the step before) or the rate of its transition; a cell that
never changed says so. A line **why** tells what made the cell the one chosen: for CLUE-S, its suitability for each
class there, how the class it took ranks among the cells (*above 92% of the cells*) and the elasticity its own class
held it with (the iteration variable CLUE adds to each class until the demand is met is not kept by the step, and
the line says so); for Dinamica, its probability of that transition there and how it ranks, since the Expander
and the Patcher draw the cells of each change among the most probable. Inside a group, the node selected shows its map in the Viewer too, named by its place in the
group (`preparation/temperature`), and its cells are traced the same way.

**Copy** copies the trace as text. **Ask the assistant why** gives it to the application's assistant, to explain
in words; **Explain with an MCP assistant**, in the cell's right-click menu, keeps it for an assistant connected
through `terraflux mcp` and copies a request to paste in it ([AI assistants](/cli/assistants/)).

**Compare with another cell** asks a different question: why do *these two* cells differ? Trace one cell, click
**Compare with another cell** and click a second cell in the Viewer (or right-click it and choose **Compare with the
traced cell**). The two cells are marked **A** and **B** on the map, and the pane becomes **Two cells compared**:
both values, a sentence, **Where the difference begins** and **The chain**. The chain is the same nodes as a trace,
but those that differ are shown with the value at A and at B, and the runs of nodes that are the same are folded
into one line (*show all* opens them). The difference begins at a node whose values differ while everything it reads
is the same at both, or at a switch that ran another branch, and the card tells why:

- the **data** differ: the node reads no other node and the two cells hold other values;
- the **cells around** differ: same inputs, but other neighbours in the window of a moving-window operator;
- the **whole map** differs: an allocation or a regression decided it, with the lines of each cell side by side;
- the **patches** differ: the two cells belong to other patches;
- the **place** differs: the expression uses the position, or draws at random, with the same inputs;
- a **switch** ran another branch at the two cells;
- an **input** that is no node's, a `$` input of the model or a literal, has another value;
- a **setting** differs (when comparing scenarios, below);
- or *not known from here*, when a value was not kept, the trace stopped, or the difference was decided inside a
  loop not yet traced (**Trace inside the loops** follows it into the loop's body).

![The Trace pane comparing two cells](/img/tutorials/getting-started/tour/trace-compare.png "Two cells of the CLUE-S simulation compared: the cell at row 40, column 60 (A) and the cell at row 70, column 75 (B), marked on the map, and the Trace pane telling where their values begin to differ and the chain of nodes between them.")

The trace follows the branch a [[control.switch]] ran, step by step in a loop, and the `@names` of groups and
switches to what they are given. In a model with loops, **Trace inside the loops** runs the model once keeping both
cells; the comparison looks for the step at which the two series part (*the series are the same up to step 2 and part
at step 3*) and compares the nodes at that step. **Swap A and B** exchanges the cells, **Trace A alone** goes back to
one cell, and **Ask the assistant why** and **Copy** take the comparison.

**Compare with a scenario** compares one cell with itself: the model runs again with the scenario you choose from the
model's list, and A is the cell in the model as it is, B the same cell in that scenario (the pane is titled **One
cell in two scenarios**). The difference begins at the branch a switch ran, at a setting the scenario changed or at
a `$` input it set apart, and the sentence names which.

### In QGIS

With the [QGIS plugin](/app/qgis-plugin/), the template's three operators are three tools of the **Processing Toolbox** (no file is needed):

```tfqgisrun
tool: nlm_random_cluster
id: landscape
with:
  rows: 300
  columns: 300
  p: 0.55
  weights: [0.3, 0.15, 0.55]
  seed: 7
```

```tfqgisrun
tool: raster_reclassify
id: forest
with:
  map: "@landscape.map"
  rules: "3 -> 2\n* -> 1"
```

```tfqgisrun
tool: landscape_mspa
id: mspa
with:
  map: "@forest.map"
  connectivity: 8
```

Each tool adds its map to the project, and the next one takes it from the list. For a model of your own in QGIS, put the same
tools in the **Model Designer**.

### In Python

The template is three calls of the library; nothing else of this tour (the window, the library of operators, the
Viewer) has a counterpart in code. New to the library? Start with the
[quickstart](/python/getting-started/quickstart/) and the [installation](/python/getting-started/installation/).
Same landscape (300 x 300 cells, the same weights and seed), the same forest made the foreground, the same MSPA
with an edge of one cell:

```python
import terraflux as tf

landscape = tf.nlm.random_cluster(300, 300, p=0.55, ai=[0.3, 0.15, 0.55], seed=7, rescale=False)   # classes 1, 2, 3
forest = tf.reclassify(landscape, foreground=3)             # class 3 = forest becomes 2, the rest 1
morph = tf.mspa(forest, edge_width=1, connectivity=8)
print(tf.mspa_stats(morph).loc[["Core", "Edge", "Branch", "Islet"], ["pixels", "pct_foreground"]].round(1))
```

```text
        pixels  pct_foreground
class                         
Core     33183            68.4
Edge      7857            16.2
Branch    1357             2.8
Islet      763             1.6
```

[`tf.nlm.random_cluster`][terraflux.nlm.random_cluster] takes the classes' weights as `ai` (the operator's `weights`);
`rescale=False` keeps the classes as 1, 2 and 3 instead of values from 0 to 1. [`tf.reclassify`][terraflux.reclassify]
with `foreground=` is the operator's rules `3 -> 2` and `* -> 1`; [`tf.mspa`][terraflux.mspa] takes the settings of
the node, and `tf.mspa_stats` the area of each class. In the application, *File > Python script* writes a whole model
as a script of the library.

## The operators' library

Terraflux has about 300 operators. There are three ways to add one to a model.

**The pane.** The **Operators** pane (from the panes' menu; or as a drawer at the window's left edge, beside
**Files**, if **the operators in a drawer at the left edge** is on in the settings). At its top are your favourites, then the operators by subject, with a
search box; files are opened with ++ctrl+o++ (**File > Open a raster or vectors...**) or dragged from the
**Files** drawer. Click an operator and a new
node appears, **already connected** to the node selected, so a chain is built click after click.

**The Operators menu** in the toolbar holds the same library.

**The search: ++slash++.** Press ++slash++ anywhere (when you are not typing in a box). A search opens over the
window; type part of an operator's name or of what it does (`reclass`, `distance`, `core`), choose with the
arrows, and press ++enter++: the operator is added after the node selected, and the new node becomes the selected
one. A chain of five nodes takes five searches, without the mouse. ++esc++ closes the search.

The library is ordered by subject, the same subjects as the categories of this site's tutorials:

| Subject | Prefixes of its operators | For |
|---|---|---|
| IO | `raster.read`, `raster.write`, `vector.read`, `vector.write` | reading and writing files |
| Data preparation | `raster.*`, `vector.*` | reprojecting, resampling, clipping, reclassifying, rasterizing |
| Habitat patterns, Fragmentation | `landscape.*`, `patterns.*`, `fragmentation.*` | GuidosToolbox |
| Landscape metrics | `metrics.*` | landscapemetrics and FRAGSTATS |
| Habitat networks, Circuit connectivity, Grid distances | `networks.*`, `conn.*`, `circuit.*`, `cost.*` | connectivity |
| Surface metrics, Distance & restoration, Change detection | `surface.*`, `distance.*`, `restoration.*`, `change.*` | terrain, restoration, diffeR |
| Large data & batch | `batch.*` | many files |
| Neutral landscape models | `nlm.*` | NLMR's random maps |
| Biodiversity analysis, Spatial prioritization, Species distributions | `bio.*`, `prioritize.*`, `sdm.*` | Biodiverse, Zonation, Marxan, linear programming, MaxNet |
| Land change simulation | `markov.*`, `woe.*`, `dinamica.*`, `lulcc.*`, `plus.*`, `agents.*`... | Dinamica EGO, CLUE-S, PLUS, agents |
| Uncertainty | `uncertainty.*` | Monte Carlo, error propagation |
| Map algebra, Model flow | `map.*`, `stack.*`, `control.*`, `rng.*`, `plugin.*` | the pieces of every model ([Building models](../../building-models/)) |

!!! tip "Favourites"
    Right-click an operator in the library to put it in a coloured collection of favourites (red, orange, yellow,
    green, blue, purple, grey). Your favourites are listed at the top of the drawer.

### The data catalog

**File > Data catalog...** (or "Data catalog" in ++ctrl+k++) lists the public datasets Terraflux downloads, a card
each: WorldClim 2.1 and CHELSA 2.1 (the climate of today and CMIP6 futures), the Copernicus DEM, SoilGrids 2.0,
MapBiomas Brazil, Hydrography90m, ESA WorldCover (land cover at 10 m), Hansen's Global Forest Change (tree cover,
the year of loss), MODIS (the vegetation indices NDVI and EVI every 16 days, the land surface temperature of the
day and of the night, the burned area by month, the yearly gross and net primary production) and GBIF's occurrences
of a species
(added as an [[sdm.download_gbif]] node). Search them (`rain`, `soil`, `Brazil`, `future`) or filter by theme. A card
says what the dataset holds, its resolution, years and coverage, its **licence** (WorldClim's is non-commercial,
CHELSA's public domain, Hydrography90m's non-commercial on its record) and the paper to cite, with a button that
copies it.

Choose what to fetch (the bioclimatic variables by name, the months, the scenario and period of a future, the
soil's property and depths, MapBiomas' years as `1985-2000, 2024`) and the grid: a map of the model (by default
the first), the data then warped onto its extent, cells and coordinate system, or a box of longitudes and
latitudes. **Cut to the area** takes polygons the model gives (an area drawn on the map, a region read): no data
outside them, and the grid may then be **the area's bounds** (in longitudes and latitudes, widened to whole
cells). **Add to the model** adds a [[data.download]] node so set: it reads only the part the grid covers, once
(the files stay in the cache), and carries the dataset's reference, which **Methods and citations** lists. Under
the button, what is in the cache already for those choices (nothing to download, or so many layers); **Preview**
fetches the first layer over the grid, coarse (200 cells a side), and shows it before anything is added, or, for
GBIF, how many records it has.

The **STAC catalogue** card (theme *imagery*) adds a [[data.stac]] node, not a [[data.download]]: the scenes of a
collection of a public STAC catalogue, with presets for Earth Search (Sentinel-2 L2A, Landsat Collection 2, the
Copernicus DEM) and for Microsoft's Planetary Computer (Sentinel-2, Landsat, a 10 m land cover by year; its files
are signed with a token the node asks, with no key). Choose the collection, the assets (`red, green, blue, nir`),
the dates (`2024-06-01/2024-08-31`), the most cloud cover and how the scenes are combined (the median of the cells
with values, the first scene with a value...). For Sentinel-2 and Landsat, **Mask clouds per pixel** (on) takes
each scene's clouds, their shadows and cirrus out before the scenes are combined, from the scene's own classification
(SCL, QA_PIXEL), and writes `mask = "auto"`; *and snow* marks the snow too and *grow by* widens the mask by some cells
(1 by default, as the edges of clouds are not marked well). Without it, a median keeps the clouds where they persist,
as in the humid tropics, whatever the cloud cover asked for. Cells of 10 m are in the cell sizes of the box. There is no preview
of scenes: add the node and run it. In a model file it reads:

```toml
[[nodes]]
id = "s2"
op = "data.stac"
[nodes.params]
url = "https://earth-search.aws.element84.com/v1"
collection = "sentinel-2-l2a"
assets = ["red", "nir"]
datetime = "2024-06-01/2024-08-31"
query = '{"eo:cloud_cover": {"lt": 20}}'
mask = "auto"
mask_buffer = 1
composite = "median"
extent = [2.10, 41.38, 2.12, 41.40]
cellsize = 0.0001
```

The result is the same as the Python library's `tf.download.stac` for the same request, except for the mask, which
the library does not apply yet (the exported script says so in a comment).

## The viewer

Whatever the node selected gives is shown in the **Viewer**: a map with its legend, the layers of a stack one at a
time (with **<** and **>** buttons and a slider), the maps of a loop's steps, a table (sortable, and drawn as bars,
lines or points), or a single value. If the node has not run yet, the Viewer says so: *Not run yet: ctrl+enter
runs it, and what it needs*.

Over a map:

- the **wheel** zooms around the pointer, **dragging** pans, a **double click** shows the whole map again;
- the corner shows the **coordinates** under the pointer, the **row** and **column** of the cell and its
  **value** (see [Your first raster](../first-raster/#what-the-viewer-shows));
- **Colours** chooses a colour ramp (by default the colours fit the data: classes a colour each, values a ramp);
  *cividis* and *orange to purple, centred on 0* read the same to colour-blind readers, and **View > Colour
  vision** draws every map and legend as a reader with protanopia, deuteranopia or tritanopia sees them, to check
  a figure before it is published (the bar at the top says so until you set it back), the charts too. When two
  classes of a legend look alike (to normal vision or to the vision chosen) a warning under it names them, with a
  button for colour-blind safe colours (also in Colours);
- **Compare** puts another map beside this one: another output of the run (a scenario, another date, the
  observed map) or another layer of the same one (step 1 and step 50 of a simulation). As a **Curtain**, the
  other map is right of a line you drag across the map with its handle; **Side by side**, the two maps are in two
  views that zoom and pan together, a cross marking in one where the pointer is in the other. Both maps are drawn
  in the same colours (the classes of both, or one range from the lower minimum to the higher maximum), so that
  the same value is the same colour, and the corner reads out the values of both under the pointer. As a
  **Difference**, one map shows how they differ: for maps of values, the other map minus this one, in a ramp
  centred on 0 (with the mean difference and the share of cells higher and lower); for maps of classes, the
  transitions, a class each named by both legends ("forest -> pasture", the most common first, the cells that
  kept their class in grey), with how many cells changed. The difference is drawn where the map is, and
  **Figure...** can make a figure of it. A comparison worth keeping goes in the model: with it shown, choose
  **Plots › Save as a new plot**; the Plot opens with the comparison, and the report shows the two maps, and their
  difference when asked;
- **Layers** keep outputs on the map whatever node you click: the map shown is kept with the pin (a double click
  on a node keeps it too), **Add a layer** adds other maps and vector layers of the run, and each layer is shown
  or hidden, moved up or down, made more or less opaque (vectors styled) or taken away. A click on a layer's name
  shows that map, with its legend; the layers listed under it are drawn under it, those over it over it, and the
  pointer tells each map's value;
- **Plots**, in the Viewer's header, lists the model's Plots: a click opens one (its layers, the map shown, its
  comparison, a table's chart). **Save as a new plot** keeps what the Viewer shows with the model; with a Plot
  open, the menu also holds its **title**, **Update the plot** and **Remove the plot**. The Document and the report
  show the Plots as figures (see [Plots and figures](../../building-models/plots-and-tables/));
- clicking a cell lists, under **This cell in every map**, its value in every map of the run at the same place
  (placed by their coordinates; *outside* where a map does not reach it): the land cover, the elevation and the
  model's result of one place side by side. A name shows that map, and **Copy** copies the list;
- clicking a cell of a **stack** draws a chart of that cell's value in every layer.

**Figure...**, at the top of the panel beside the map, makes a figure for a paper of the map shown: alone, beside
the map compared, or every layer of a stack or a series as panels (a), (b)... in columns. Give it a title, the
width (85 mm is a journal's column, 180 mm its page) and the resolution (300 or 600 DPI, as journals ask), and
choose the legend, the scale bar (in metres or kilometres, also on a map in longitudes and latitudes), the north
arrow, the coordinates along the edges and the **location inset** (a small map of the world around, the map's place
in red, in its bottom right corner); the preview follows. The vector layers drawn over the map (in **Layers**) are drawn
over it in the figure too, in their colours, cut at the map's edge. **Save PNG...** records the
resolution in the file, so that a word processor places it at its width; **Save SVG...** keeps the text as text,
to change in Inkscape or Illustrator; **Save PDF...** writes a PDF of the figure's size, its lines and text as
lines and text (the font embedded) and the maps as pictures. The **Font** (Source Sans 3, Inter or the
application's Ubuntu Light) and the **Text size** are those of every format: the SVG names the font in its text, the
PDF embeds it and the PNG draws its letters. The **legend** and the **scale bar** stand where they fall by themselves,
in a corner or at a place of your own (x and y in percent), or you drag them in the preview; a legend by hand goes
over the figure (over each map when the maps have their own legends), and nothing leaves it. The font, the size and
the places are kept for the next figure.

A map of several layers (a stack, the steps of a loop, the bands of a raster) has **Play** beside its slider
(the layers one after another, again and again; the arrows or the slider stop it), a **speed** in frames a second
(the same for playing and for saving, and for the Simulation pane), and **Save as GIF...** under them: the layers
as an animated GIF, for a talk or a class, each with its name in its corner and its legend under it. **Save as
MP4...** saves the same frames as a video (H.264, made by terraflux itself: nothing to install), which slides
and video players take. The steps of a series share one set of colours, so that a value keeps its colour from step to step; the
layers of a stack or a raster (often different variables) each keep their own, as the Viewer shows them. The
**Simulation** pane has the same buttons for the steps of a run (*step 12 of 50*) and for the maps of an input's
stack. A small map is enlarged, a large one is read every few cells (at most 800 pixels a side), and the
animation is made in the background while you keep working.

### Basemaps

Under **Basemap** you can put a map of the world under your data: *Satellite (Esri)*, *Topographic (Esri)*,
*OpenStreetMap*, *OpenTopoMap* or *Light (Carto)*. Terraflux downloads the tiles, reprojects them onto your map's
coordinate system and keeps them in a cache on your computer. *show the data* and its **opacity** slider let you
see through your map to the imagery: the quickest way to check that a land cover map is where it should be, and
whether its forest really is forest. With the pointer over a map, the key ++b++ puts the satellite imagery under
it (and ++b++ again takes it away).

!!! warning "A basemap needs coordinates"
    A basemap can only be placed under a map that has a **coordinate reference system** (CRS): it must know where
    on Earth the cells are. The templates' maps are drawn by chance, on no place, so they have none; a GeoTIFF of
    a real place usually has one. A basemap also needs an Internet connection the first time an area is shown. See
    [Coordinate systems](../coordinate-systems/) for files without a CRS.

## The model as a document

Beside the Model pane's tab is the **Document** tab: the same model read as the methods section of a paper, for
whoever reads, checks or reviews it rather than builds it. Its nodes are told in stages (*Data*, *Preparation*,
*Model*, *Validation*, *Results*), a step each, with its note, a sentence of what it does with its settings and
where its inputs come from ("MSPA's patterns of forest: connected by 8 neighbours, the edges 1 cell wide."), its
settings, and its map or table from the last run; the model's Plots are its numbered figures. A step's name selects its
node, and a setting can be changed there as in the Node pane. **Export report** writes it as a web page or a PDF,
and **Methods and citations** drafts the methods section of a paper from the model, with the papers to cite
(also `terraflux methods model.toml` on the
[command line](/cli/models/#terraflux-methods), and the `methods` tool of the AI assistants).
**File > Export to QGIS...** writes the run's maps, in their colours, as a QGIS project
([Opening the results in QGIS](../reclassify-calculate-save/#opening-the-results-in-qgis)).
[The model's document](../../building-models/the-model-document/) explains it all.

**File > Python script...** writes the model as a Python script of
[terraflux](https://github.com/sacridini/terraflux-py) (`pip install terraflux-py`, `import terraflux as tf`), the Python library whose methods Terraflux runs, for the paper's
code availability, a supervisor or a reviewer who asks for the code: a call of the library a node, in the order the
model runs them, its note as a comment and its settings as the function's arguments. A calculator keeps its script,
run in numpy by a helper written at the top of the file; reclassification rules become `tf.reclassify`'s table, and
the foreground of MSPA, FAD and the other patterns `tf.reclassify(map, foreground=...)`. Containers become
Python's own: a loop a `for` over its steps (what it carries assigned at the end of each step, what it collects
appended to a list, its end a `break`), a loop over a collection a `for` over its elements, a switch an `if` per
branch, a group its body in place. A species distribution model becomes terraflux-py's `prepare`, `fit` and
`predict`; landscape metrics `tf.landscape_metrics`; a prioritization prioritizr's `problem()` chain as terraflux-py
builds it (objective, targets, penalties, constraints, the solver), Zonation `tf.prioritize.zonation`; Markov
chains and weights of evidence their terraflux-py classes. The window says how many nodes were translated; a node
without a counterpart known yet stays as a comment with its settings, to write by hand (the allocation of
Dinamica, CLUE-S and PLUS, which terraflux-py runs only as a whole model with `tf.simulate.run`, says so). The
neutral landscapes, the calculator, the reclassification, GuidosToolbox's patterns, Zonation, the prioritization,
the species distribution model and the loops give the same maps as the model (the same seeds: NLMR's maps).

## The Changes pane

The **Changes** pane (**View > Changes**) lists what changed in the model since an earlier version of it, node by
node, each change to keep or undo: what an AI assistant changed, or the differences with the saved file, with a
commit of the model's file in git, or with another model file (**File > Compare**). For a node changed, it shows its
map or table before and now, side by side. [AI assistants](/cli/assistants/#the-changes-pane-what-the-assistant-changed)
explains it.

## Working day to day

### Several models at once

*Open...* or *New model* with a model already open puts the new one in a tab of its own: a strip of tabs appears
under the toolbar (*2 models open*), each model in a colour of its own, the one in front stronger and outlined, and
its colour beside its name in the toolbar. Click a tab to bring its model to the front; ++ctrl+tab++ and
++ctrl+shift+tab++ go from one to the next, and ++ctrl+shift+w++ (or the tab's **×**, or a middle click on it)
closes the one in front. The models behind keep running: a long run goes on while you work on another model. Each
tab keeps its own canvas, selection and Viewer. Nodes copied in one tab paste in another.

When Terraflux starts without a model given, the models that were open when it closed open again, in their tabs,
each with its view as you left it: where the canvas looked, the node selected, what the Viewer showed (run again
the quick way, only what it needs). A model opened later from *Open recent* gets its view back too.

### Going back: the History

**History**, in the Model pane's bar, lists the edits of the model by name (*added suit (raster.calc)*,
*reclass: setting threshold: 3 → 4*, *3 nodes moved*, *the MCP: add_node, connect* for an assistant's), the one you
are at marked and those undone faint. A click goes back, or forward, to any of them at once; *compare* opens the
Changes pane with the model as it was then. ++ctrl+z++ and ++ctrl+shift+z++ still go one step at a time.

### Edits never lost

Closing the window, *New model*, *Open...* or a template with edits not saved first asks *Save the changes to …?*
(*Save*, *Don't save*, *Cancel*). While a model has edits not saved, a copy of it is kept every half a minute in
your application data; if Terraflux ends without saving (a crash, the power gone), the next time it opens a strip
offers them: *Recover* opens the model with those edits, *Discard* throws them away, *Later* asks again next time.

### Files not found

A model written on another computer, or whose data folder moved, reads files that are not where it says. A strip
over the canvas (and the Problems pane) says so: *2 files of the model are not found*. When the model is saved
in a folder, Terraflux first looks for them around it by itself (its folder and the one above), so a project
copied whole is found at once: *2 found beside the model*, and **Apply** makes the model read them from there.
Otherwise **Locate them...** lists each file with the nodes that read it: *Look in a folder...* finds them by the
end of their old path or by their name, and once one is found the same change of folder is tried on the others;
*Choose...* points to one by hand. Windows paths and Unix paths are read alike, so a model made on Windows finds
its data on Linux or macOS, and the other way round. The paths are written relative to the model's folder, in one
step of undo. On the command line, [`terraflux relink`](/cli/models/#terraflux-relink) does the same.

### Notes and frames on the canvas

A right click on the empty canvas, *Add a note here*: a card with a text, for whoever reads the model. Select
nodes and choose *Frame them* in their menu: a rectangle around them with a title (the text's first line), which
follows them when they move. Drag a frame by its title to move its nodes; a node let go inside a frame joins it,
and its menu's *Take it out of the frame* takes it out. A double click edits the text, the menu gives the colour,
++delete++ removes the note or frame selected (a frame's nodes stay). Copying, duplicating or dragging with ++ctrl++
nodes takes the frames around them along. Notes and frames are kept in the model's file; the frames of the whole
model become the sections of [its document](../../building-models/the-model-document/).

### How long things take

After a run, each box tells under its corner how long it took (*2.4 s*, *cache* when it came from the cache).
**Times**, in the Model pane's bar, washes the boxes in a warm colour by their share of the run and lists the five
slowest, each a click away. A model opened again shows the times of its runs before, fainter (*~2.4 s*), until it
runs again. While a model runs, the progress bar in the toolbar says the time left (*~14 min left*, from the times
of the runs before; *about* when it is guessed from how far the run is), and its tooltip when it will end by the
clock (*ends about 14:32*).

### Long runs

While a model runs, the computer is kept from going to sleep (the screen may still go dark). When a run of more
than 10 seconds ends while Terraflux is not in front, the system shows a notification (*land: done*, or *failed*
and why) and the window's button in the taskbar lights up; on Windows and Linux, a click on the notification
brings Terraflux to the front. Both can be turned off in the settings.

## Settings

**⚙** at the right of the toolbar opens the settings, a window in sections (*Appearance*, *Model builder*, *Runs*,
*Performance*, *Cloud storage*, *Node libraries*, *Keyboard* and *About & updates*), which opens in the middle of
the screen (you can move it). The ones to know:

- **Theme** (*Appearance*): the colours of the window. The modern themes (*Slate*, dark blue, the default; *Graphite*, dark grey
  and orange; *Midnight*, deep navy and violet; *Canopy*, dark green; *Paper*, light, in the colours of this
  website; *Ash*, light grey and orange) have rounded panes and cards, switches and a font of their own; the
  classic themes (*Classic*, *Immaterial*, *Field Notes*, *Riparian*, *Angst Robot*, *Twenty Four Carat*) keep the
  square look;
- **Text size** and **Interface zoom** (*Appearance*): for a small laptop screen or a projector;
- **Model builder**: how the canvas looks (*a node's main settings on its box*, on at first; *a minimap*, *wires go
  around the boxes*), *open the Node pane by itself* (off at first: a node's settings open in the panel beside its
  box) and, under *When Terraflux starts*, *reopen the models open last* (on at first);
- **Runs**: *keep the computer awake while a model runs*, and *tell when a run of more than 10 s ends* (a
  notification when Terraflux is not in front; the seconds can be changed);
- **Threads** (*Performance*): how many of the computer's cores the operators use. By default three quarters of them (a quarter
  left free), so that the computer stays usable while a model runs; the change takes effect at the next start.

Settings, favourites and the layout are kept in your user's application data (`%APPDATA%\Terraflux` on Windows,
`~/Library/Application Support/Terraflux` on macOS, `~/.config/Terraflux` on Linux).

## The keys worth learning

| Key | Does |
|---|---|
| ++f5++ | run the whole model |
| ++ctrl+enter++ | run up to the node selected (what it needs, the rest from the cache) |
| ++slash++ | search the operators and add one after the node selected |
| ++ctrl+o++ | open a raster or vectors |
| ++ctrl+s++ | save the model |
| ++ctrl+l++ | arrange the nodes in tidy columns |
| ++ctrl+r++ | rename the node selected |
| ++delete++ or ++backspace++ | delete the nodes selected |
| ++tab++ | go to the Model pane, and ++tab++ again back to where you were |
| ++ctrl+w++ | close the pane's tab in front |
| ++ctrl+tab++, ++ctrl+shift+tab++ | the next model open, the one before |
| ++ctrl+shift+w++ | close the model in front (asked first when it has edits not saved) |
| ++ctrl+k++ | the commands: anything of the application by its name (*History*, a pane, a node...) |
| ++home++ | fit the whole graph in the canvas |
| ++b++ (over a map) | satellite imagery under the map, or none |
| arrows (over the canvas) | go to the node beside the one selected; ++enter++ shows its output |

On macOS, ++cmd++ takes the place of ++ctrl++.

## Common pitfalls

- **Nothing happens when I press a key.** Keys go to the pane under the pointer, and not while you type in a box:
  click on the canvas first.
- **The map I expect is not shown.** The Viewer shows the node *selected*. Click the node whose output you want,
  or double-click it to bring the Viewer to the front with it.
- **A required input is missing.** Inputs that must be connected are marked with a star in the Node pane and are
  drawn in orange on the canvas until they are; **Run** stays greyed out while a model has errors, which the Model
  pane's **Text** view lists.
- **A template's result looks random.** It is: the templates draw their maps by chance (with a fixed *seed*, so
  the same map each time). Replace the first node by a [[raster.read]] of your own map to use real data (the
  [Quickstart](/quickstart/) does it), or let **File > Use my data...** do it for every map of the template.
- **A pane disappeared.** Turn it back on in **View**, or **View > Reset the layout**.

## Going further

- [Your first raster](../first-raster/): what the numbers in the viewer mean.
- [Your first model](../first-model/): build a model by hand, connect its nodes, save it and run it from the
  command line.
- [Building models](../../building-models/): map algebra, stacks, loops, groups and plugins.
- The [Glossary](/glossary/) and the [operator reference](/operators/).

## References

- Gardner, R. H., Milne, B. T., Turner, M. G., & O'Neill, R. V. (1987). Neutral models for the analysis of broad-scale landscape pattern. *Landscape Ecology*, 1(1), 19–28. https://doi.org/10.1007/BF02275262
- Sciaini, M., Fritsch, M., Scherer, C., & Simpkins, C. E. (2018). NLMR and landscapetools: An integrated environment for simulating and modifying neutral landscape models in R. *Methods in Ecology and Evolution*, 9(11), 2240–2248. https://doi.org/10.1111/2041-210X.13076
- Soares-Filho, B. S., Coutinho Cerqueira, G., & Lopes Pennachin, C. (2002). DINAMICA: a stochastic cellular automata model designed to simulate the landscape dynamics in an Amazonian colonization frontier. *Ecological Modelling*, 154(3), 217–235. https://doi.org/10.1016/S0304-3800(02)00059-5
- Soille, P., & Vogt, P. (2009). Morphological segmentation of binary patterns. *Pattern Recognition Letters*, 30(4), 456–459. https://doi.org/10.1016/j.patrec.2008.10.015

**See also:** [The application](/app/), the reference manual of the window: every pane, menu, setting and shortcut.
