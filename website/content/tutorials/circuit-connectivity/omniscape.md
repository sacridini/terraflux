---
title: "Omniscape: connectivity everywhere"
short: Omniscape
description: Map connectivity across a whole landscape without choosing areas to connect, with Omniscape's moving-window circuits, read the cumulative current, the flow potential and the normalised current, and see how the window's radius changes the channels it finds.
order: 40
level: advanced
time: 45 min
template: Circuit connectivity
ops: [circuit.omniscape, circuit.omniscape_ini, raster.reclassify]
series: Circuit connectivity
part: 4
---

Circuitscape needs areas to connect: reserves, populations, forests. Often there are none to choose. Species
live throughout a landscape in varying densities, and climate change asks how *everything* can move, not just how
reserve A reaches reserve B. **Omniscape** answers with circuits too, but everywhere at once: it connects every
cell to its neighbourhood, and adds up the currents. In this last part of the series you run it on the landscape
around Hannover, read its three maps (cumulative current, flow potential and normalised current), and move a
slider over the size of the neighbourhood to see which channels appear for species that move 1 to 5 km. At the end
you will be able to map omnidirectional connectivity, choose its settings and read where movement is channelled
or impeded.

## The idea

### Moving-window circuits

McRae et al. (2016) built Omniscape to map connectivity for the whole Pacific Northwest of the United States,
"wall to wall", for the movement of plants and animals under climate change. Its algorithm (Landau et al., 2021,
for the Julia version, Omniscape.jl) is a moving window of circuits:

1. Every cell (or one cell in every block of `block_size` × `block_size`) is in turn a **target**, grounded.
2. Every cell within `radius` of the target is a **source**, injecting current in proportion to its **source
   strength**: by default its conductance (1 / resistance), so good habitat sends more current, as if it held
   more animals.
3. The circuit of the window is solved; its currents are added to the **cumulative current** map.

The cumulative current of a cell is thus the movement through it among all pairs of places within the radius,
weighted by how much habitat each holds. No areas are chosen: every place is a source and a destination.

!!! science "Key idea: flow potential and normalised current"
    The cumulative current is high both where the landscape *channels* movement and where there is simply a lot
    of habitat sending current. To separate the two, Omniscape runs the same windows a second time with a
    resistance of 1 everywhere: the **flow potential**, the current there would be if the landscape offered no
    resistance, with the same sources. The **normalised current** is their ratio:

    \[ \text{normalised} = \frac{\text{cumulative current}}{\text{flow potential}} \]

    Above 1, movement is **channelled** (more current than an even landscape would carry: a corridor or pinch
    point); near 1, it flows as freely as it could; below 1, it is **impeded** (the landscape blocks movement that
    would otherwise pass).

## When to use it

- **Regional connectivity maps** without core areas, for planning or for climate adaptation (McRae et al., 2016).
- **Many species at once**: with resistance from naturalness or human modification rather than from one species,
  Omniscape maps the connectivity of "nature" as a whole.
- **Finding channels and barriers** in continuous habitat: the normalised current.
- **Changes**: the same model before and after a plan, a road, or a climate change (its `condition1` and
  `condition1_future` inputs restrict movement to places of similar climate now and in the future).

Phillips et al. (2021) compared several methods of mapping omnidirectional connectivity, Omniscape among them,
and discuss how their maps differ. When the question is about particular areas, use
[Circuitscape](../circuitscape/).

## What you need

- **A resistance**: here the class resistance of [part 2](../resistance-surfaces/), from
  [`clc_100m.tif`](/data/tutorials/habitat-networks/connectivity-as-a-graph/clc_100m.tif).
- **A radius**, in cells: the distance over which the species moves in a lifetime or a generation (Omniscape's
  window should cover the dispersal distance of interest). Here 10 to 50 cells, 1 to 5 km.
- **Time.** Omniscape solves one circuit per target. With `block_size = 1`, a map of 250,000 cells means 250,000
  circuits; `block_size` makes one target per block (and spreads its result over the block), dividing the work by
  its square. The four runs below took about five minutes together. Try the settings on a small extent first:
  **Stop** in the application ends the run, but Omniscape cannot stop in the middle of its circuits and goes on in
  the background until it is done.

## Build the model

[[circuit.omniscape]] (library subject **Circuit connectivity**) takes the `resistance` and, optionally, a
`source` map of source strengths. Its outputs are `current` (the cumulative current), `flow_potential` and
`normalized` (given only when the settings of the same names are on: with them off the model still runs, and only
a node connected to the missing map stops, saying so).

```tfgraph
#! caption: Omniscape on the class resistance: every cell connected to all within 3 km, a target every 5 cells, with the flow potential and the normalised current.
#! numbered: true
#! highlight: omniscape
format = "terraflux/1"

[[nodes]]
id = "land"
op = "raster.read"
params = { path = "clc_100m.tif" }

[[nodes]]
id = "resistance"
op = "raster.reclassify"
inputs = { map = "land.raster" }
params = { rules = "23 24 25 -> 1\n29 -> 2\n21 26 27 32 35 36 -> 5\n18 20 -> 10\n12 -> 20\n10 11 -> 30\n7 8 9 -> 50\n1 2 3 4 5 6 40 41 -> 100\n* -> 20" }
note = "A resistance per class (part 2)."

[[nodes]]
id = "omniscape"
op = "circuit.omniscape"
inputs = { resistance = "resistance.map" }
params = { radius = 30, block_size = 5, flow_potential = true, normalized_current = true }
note = "Windows of 30 cells (3 km); a target every 5 cells."

[[plots]]
id = "plot"
title = "Normalised current"
layers = [{ from = "omniscape.normalized" }]
```

The settings:

- `radius`: the window's radius in cells. The most important choice (below).
- `block_size`: an odd number of cells; one target per block. 1 is exact; 3 to 9 are usual for large maps.
  `correct_artifacts` (on by default) smooths the seams between blocks.
- `source` (input) and `source_threshold`: your own source strengths (a suitability, a population density) and
  the value below which a cell sends nothing. Without them, sources are the conductance, and `r_cutoff` stops
  cells above a resistance from being sources.
- `buffer`: cells beyond the radius included in each window's circuit (but not as sources), so that current can
  go around obstacles near the window's edge.
- `flow_potential`, `normalized_current`: the two other maps.
- `condition1`, `condition2` (inputs) with `comparison1`, `condition1_lower`, `condition1_upper`: *conditional
  connectivity*, where a source connects to a target only if their conditions (a temperature, an elevation)
  match within limits.

!!! app "Omniscape's INI files"
    [[circuit.omniscape_ini]] runs an Omniscape INI file as it is, with every option of Omniscape 0.7, and
    writes the outputs as Omniscape names them in its project folder. Use it to repeat an analysis made with
    Omniscape.jl, or to share one.

## Read the results

### The three maps

```tfgallery
columns: 2
caption: "Left: the cumulative current with a radius of 3 km (logarithmic). Right: the flow potential, the same windows with no resistance. Both are high over the forests, which hold the strongest sources; only their ratio says where the landscape itself channels movement."
images:
  - { src: /img/tutorials/circuit-connectivity/omniscape/current_30.png, caption: "Cumulative current" }
  - { src: /img/tutorials/circuit-connectivity/omniscape/flow_30.png, caption: "Flow potential" }
```

The **cumulative current** is brightest over the large forests: they are full of strong sources, and current
flows freely inside them. It is also bright in strips of woods and pasture between forests, and dark over the lake
and Hannover. The **flow potential** has the same bright forests (it uses the same sources) but none of the
landscape's structure. Their ratio is the map to read.

### The normalised current at four radii

Move the slider: each frame is a real run with a different radius (1, 2, 3 and 5 km), coloured with 1 in white,
channelled movement in red and impeded movement in blue.

```tfslider
label: Window radius
caption: "Omniscape's normalised current with windows of 1 to 5 km. Red: channelled (more current than an open landscape would carry); white: free; blue: impeded. Small radii show local detail around every wood; large radii pick out the regional channels between forest blocks, and the blue shadows of the lake and the city grow."
frames:
  - { value: "1 km", src: /img/tutorials/circuit-connectivity/omniscape/normalized_10.png, stats: { "Radius": "10 cells", "Block": "3 cells", "Channelled (> 1.5)": "1.1%", "Impeded (< 0.5)": "17.6%", "Median": "0.90" } }
  - { value: "2 km", src: /img/tutorials/circuit-connectivity/omniscape/normalized_20.png, stats: { "Radius": "20 cells", "Block": "5 cells", "Channelled (> 1.5)": "3.8%", "Impeded (< 0.5)": "23.7%", "Median": "0.78" } }
  - { value: "3 km", src: /img/tutorials/circuit-connectivity/omniscape/normalized_30.png, stats: { "Radius": "30 cells", "Block": "5 cells", "Channelled (> 1.5)": "6.1%", "Impeded (< 0.5)": "24.8%", "Median": "0.76" } }
  - { value: "5 km", src: /img/tutorials/circuit-connectivity/omniscape/normalized_50.png, stats: { "Radius": "50 cells", "Block": "7 cells", "Channelled (> 1.5)": "9.7%", "Impeded (< 0.5)": "24.9%", "Median": "0.75" } }
chart:
  type: line
  data: /data/tutorials/circuit-connectivity/omniscape/shares.csv
  x: radius
  y: [channelled, impeded]
  labels: { channelled: "Channelled (> 1.5)", impeded: "Impeded (< 0.5)" }
  colors: { channelled: "#c4361d", impeded: "#2f6f9f" }
  ylabel: "% of the landscape"
```

How to read it:

- **Inside large forests the normalised current is near 1**: movement is as free as it could be, neither
  channelled nor impeded. Forest is not where connectivity is at stake.
- **Red strips are channels**: narrow woods, hedges of pasture and heath, and gaps between towns, where movement
  between forests crowds. These are Omniscape's pinch points, the places to protect, and they multiply with the
  radius: 1.1% of the landscape is channelled at 1 km, 9.7% at 5 km.
- **Blue is impeded**: open arable land and towns, where movement that would cross an even landscape goes around.
  The edges of the large forests are blue at small radii (current leaves them reluctantly into the farmland). The
  share of impeded land grows from 18% to 25% and then stays.
- **The radius sets the question.** At 1 km the map describes how animals move around their own wood; at 5 km how
  they move between forest blocks. Regional plans use the larger radius; a study of a small mammal the smaller.

!!! paper "In the literature"
    Report the resistance and the source strengths, the radius (in cells and kilometres), the block size, and the
    map shown (cumulative or normalised, with its colour scale). McRae et al. (2016) classified the normalised
    current into categories (impeded, diffuse, intensified, channelised) to make maps for planners; the same
    can be done with [[raster.reclassify]] on the `normalized` output.

### From a map to categories for planners

A continuous ratio is hard to act on. Following McRae et al. (2016), classify the normalised current into a few
categories with one [[raster.calc]] on `omniscape.normalized`:

```text
1 if n < 0.5 else 2 if n < 1.5 else 3 if n < 2.5 else 4
```

1 **impeded** (movement blocked, a candidate barrier to remove), 2 **diffuse** (movement flows as freely as the
sources allow), 3 **intensified** (movement concentrates), 4 **channelised** (strong pinch points). The
thresholds are conventions: state them. In this landscape, at 3 km, a quarter of the land is impeded (mostly
arable land far from woods and the towns) and 6% is intensified or channelised.

```tfgraph
#! caption: The normalised current classified into four categories for a map planners can read.
#! fragment: true
#! highlight: classes
[[nodes]]
id = "classes"
op = "raster.calc"
inputs = { n = "omniscape.normalized" }
params = { expression = "1 if n < 0.5 else 2 if n < 1.5 else 3 if n < 2.5 else 4" }
note = "1 impeded, 2 diffuse, 3 intensified, 4 channelised."
```

### Omniscape and Circuitscape compared

The two use the same circuits and differ in what they connect:

| | Circuitscape (pairwise) | Omniscape |
|---|---|---|
| Sources and destinations | chosen focal areas | every cell, within a radius |
| Strength of a source | 1 A per area | the cell's habitat quality (conductance or a source map) |
| Distance limit | none: two areas 50 km apart are connected | the radius |
| Main map | cumulative current between the areas | normalised current |
| Answers | how areas connect, and through where | where the landscape channels or blocks movement in general |

Run on the same resistance, they agree on the main channels between the large forests (compare the
[pairwise current](../circuitscape/) with the red strips at 5 km), but Omniscape also shows the local channels
between small woods that no pair of large forests uses, and the impeded land around every forest edge. A complete
connectivity study often uses both: Omniscape for the map of the region, Circuitscape for the links between the
areas that matter.

### In QGIS

The resistance of part 2, with the [QGIS plugin](/app/qgis-plugin/):

```tfqgisrun
tool: raster_reclassify
id: resistance
with:
  map: clc_100m.tif
  rules: "23 24 25 -> 1\n29 -> 2\n21 26 27 32 35 36 -> 5\n18 20 -> 10\n12 -> 20\n10 11 -> 30\n7 8 9 -> 50\n1 2 3 4 5 6 40 41 -> 100\n* -> 20"
```

Then Omniscape, at the slider's first radius, 1 km, which is the quickest. For the 3 km of the graph, write 30 cells and a
target every 5. *Flow potential* is skipped by default:

```tfqgisrun
tool: circuit_omniscape
id: omniscape
with:
  resistance: "@resistance.map"
  radius: 10
  block_size: 3
```

![The normalised current at 1 km in QGIS](/img/tutorials/circuit-connectivity/omniscape/qgis-normalized.png "The normalised current with windows of 1 km in QGIS.")

And the categories for planners:

```tfqgisrun
tool: raster_calc
id: classes
with:
  a: "@omniscape.normalized"
  expression: "1 if a < 0.5 else 2 if a < 1.5 else 3 if a < 2.5 else 4"
expect:
  map: |
    value,cells
    1,43943
    2,203328
    3,2708
    4,21
```

Name the four values in **Layer Properties > Symbology**. 43,943 of the 250,000 cells are impeded, the 17.6% of the slider. In
a run at 5 km the panel's **Cancel** stops the tool at once.

### In Python

Omniscape is [`circuit.omniscape`][terraflux.circuit.omniscape]: the resistance, the radius in cells and the settings of
the node. The resistance is the class table of [part 2](../resistance-surfaces/), made again here from the same land
cover:

```python
import numpy as np
import terraflux as tf
from terraflux import circuit

land = tf.load_raster("clc_100m.tif")
groups = {1.0: [23, 24, 25], 2.0: [29], 5.0: [21, 26, 27, 32, 35, 36], 10.0: [18, 20], 20.0: [12],
          30.0: [10, 11], 50.0: [7, 8, 9], 100.0: [1, 2, 3, 4, 5, 6, 40, 41]}    # part 2's table
resistance = tf.reclassify(land, {c: r for r, cs in groups.items() for c in cs}, others=20.0, dtype="float64")

flow = circuit.omniscape(
    resistance,
    radius=30,                  # window radius in cells: 3 km at 100 m
    block_size=5,               # one target per 5 x 5 block, with the correction of the seams
    flow_potential=True,        # the same windows over a resistance of 1
    normalized_current=True,    # cumulative current / flow potential
)
print(list(flow.data_vars))
```

```text
['cum_currmap', 'flow_potential', 'normalized_cum_currmap']
```

`flow` is a dataset of three maps on the resistance's grid, the three outputs of the node:

| Output | Meaning |
|---|---|
| `cum_currmap` | the cumulative current: where movement concentrates |
| `flow_potential` | the current if the whole landscape were equally easy to cross |
| `normalized_cum_currmap` | their ratio: above 1 channelled, near 1 free, below 1 impeded |

`tf.plot(flow)` draws them on a logarithmic scale and `tf.save(flow, "omniscape_out")` writes a GeoTIFF per map and the
settings as a table. The shares of the part's slider are counted on the normalised current. Here are the four radii of
the slider, with its blocks (the library solves every window exactly, so these are the part's numbers, in seconds rather than minutes):

```python
for radius, block in [(10, 3), (20, 5), (30, 5), (50, 7)]:
    run = circuit.omniscape(resistance, radius=radius, block_size=block, flow_potential=True, normalized_current=True)
    n = run["normalized_cum_currmap"].values
    n = n[~np.isnan(n)]
    print(f"radius {radius:2d}, block {block}: channelled (> 1.5) {100 * (n > 1.5).mean():4.1f}%, "
          f"impeded (< 0.5) {100 * (n < 0.5).mean():4.1f}%, median {np.median(n):.2f}")
```

```text
radius 10, block 3: channelled (> 1.5)  1.1%, impeded (< 0.5) 17.6%, median 0.90
radius 20, block 5: channelled (> 1.5)  3.8%, impeded (< 0.5) 23.7%, median 0.78
radius 30, block 5: channelled (> 1.5)  6.1%, impeded (< 0.5) 24.8%, median 0.76
radius 50, block 7: channelled (> 1.5)  9.7%, impeded (< 0.5) 24.9%, median 0.75
```

The 3 km run (`flow`) is the one of the categories, with the part's thresholds on the normalised current (1 impeded, 2
diffuse, 3 intensified, 4 channelised):

```python
n = flow["normalized_cum_currmap"].values
classes = np.where(n < 0.5, 1, np.where(n < 1.5, 2, np.where(n < 2.5, 3, 4)))
share = {k: round(100 * float((classes[~np.isnan(n)] == k).mean()), 1) for k in (1, 2, 3, 4)}
print(share)
```

```text
{1: 24.8, 2: 69.2, 3: 5.7, 4: 0.3}
```

A quarter of the land is impeded and 6% intensified or channelised, as in the part. The other settings of the node are
arguments of the call:

- `source=` an array of your own source strengths (a suitability, a density), with `source_threshold=`, and `r_cutoff=` to
  stop cells above a resistance from sending; without them the sources are the conductance (`resistance_is_conductance=True`
  reads a conductance instead).
- `buffer=` cells beyond the radius in each window's circuit, `correct_artifacts=` (on) the seams between blocks, and
  `four_neighbors=`.
- `condition1=`, `condition2=` with `comparison1=`, `condition1_lower=`, `condition1_upper=` (and the `_future` maps,
  `compare_to_future=`): conditional connectivity.
- `memory_limit=` the bytes the solves may use (by default half of the physical memory): with large windows fewer
  threads run at once when a full window's factorisation would not fit, which is the thing to watch on a large map,
  since a window's memory grows with its size. `n_threads=` caps the cores.

Omniscape's INI files run as they are, with every option of Omniscape 0.7:

<!-- no-run -->
```python
circuit.omniscape_ini("my_omniscape.ini")
```

## Settings that change the answer

- **The radius**, as above. When the dispersal distance is uncertain, run two radii and look for channels present
  in both.
- **The source strengths.** Sources from conductance make good habitat the main sender. A separate source map
  (habitat suitability, or the presence of a species) changes where current starts; a source threshold stops poor
  habitat from sending at all.
- **The block size.** Larger blocks are faster but coarser; channels narrower than a block can blur. Check a
  small area with `block_size = 1`.
- **The resistance** (part 2): as with Circuitscape, the contrasts sharpen or soften the channels.

## Common pitfalls

- **Reading the cumulative current as connectivity.** It is dominated by where the sources are. Read the
  normalised current for channels and barriers, and the cumulative current for where most movement goes.
- **Edges.** Windows near the map's edge are cut, so current there is low and normalised values unreliable.
  Analyse a buffer of at least the radius around the study area.
- **A radius in metres.** `radius` is in cells: 30 means 3 km only with cells of 100 m.
- **Block artefacts.** With large blocks and `correct_artifacts = false`, a regular pattern of squares appears;
  keep the correction on.
- **Run time.** Time grows with the square of the radius over the block size. Start small, then refine.

## Going further

- [Part 3: Circuitscape](../circuitscape/), when there are areas to connect.
- [Habitat networks](/tutorials/habitat-networks/connectivity-as-a-graph/): connectivity of habitat patches.
- [Grid distances](/tutorials/grid-distances/cost-distance/): least costs and random walks.
- The operators: [[circuit.omniscape]], [[circuit.omniscape_ini]].

## References

- Landau, V. A., Shah, V. B., Anantharaman, R., & Hall, K. R. (2021). Omniscape.jl: software to compute omnidirectional landscape connectivity. *Journal of Open Source Software*, 6(57), 2829. https://doi.org/10.21105/joss.02829
- McRae, B. H., Popper, K., Jones, A., et al. (2016). *Conserving nature's stage: mapping omnidirectional connectivity for resilient terrestrial landscapes in the Pacific Northwest*. The Nature Conservancy, Portland, Oregon.
- Phillips, P., Clark, M. M., Baral, S., Koen, E. L., & Bowman, J. (2021). Comparison of methods for estimating omnidirectional landscape connectivity. *Landscape Ecology*, 36(6), 1647–1661. https://doi.org/10.1007/s10980-021-01254-2
