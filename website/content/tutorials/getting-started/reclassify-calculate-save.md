---
title: Reclassify, calculate and save
description: Change a map's classes with rules, compute new maps cell by cell with map algebra, fill gaps, derive slope and hillshade from an elevation model, and save the results in the right file type.
order: 60
level: beginner
time: 35 min
ops: [raster.reclassify, raster.calc, raster.write, raster.convert, raster.fill, raster.terrain, raster.legend]
---

Most analyses start by turning the maps you have into the maps a method needs: a land cover of 26 classes into
"forest" and "not forest", an elevation model into a slope, a map with holes into a complete one. In this tutorial
you will learn the rule syntax of [[raster.reclassify]], write your first expressions of map algebra with
[[raster.calc]] (the share of forest around every cell, the edge of every forest), fill gaps with [[raster.fill]],
compute a slope and a hillshade with [[raster.terrain]], and save the results with [[raster.write]] and
[[raster.convert]] in a type and format that suit them.

## The idea: maps from maps

Each operation in this tutorial takes one or more maps and returns a new map of the same grid, computed **cell
by cell**. The idea is older than most GIS software: Dana Tomlin's *map algebra* (Tomlin, 1990) described a whole
analysis as a sequence of such operations, of three kinds:

- **local** operations use only the cell itself: reclassify a code, multiply by a constant, combine two maps
  with a condition ("this if that, else the other");
- **focal** operations use the cell and its neighbourhood: the mean of the 3 x 3 cells around it, the slope from
  the heights around it;
- **zonal** operations use all the cells of a zone: the mean elevation of each reserve (see
  [Vector data](../vector-data/)).

!!! science "Key idea: local and focal operations"
    A local operation computes each output cell \(y_{ij}\) from the input cells at the same place,
    \(y_{ij} = f(x_{ij}, z_{ij}, \dots)\). A focal operation computes it from a neighbourhood \(N_{ij}\) of
    cells around \((i, j)\): for the mean in a square of radius \(r\),

    \[ y_{ij} = \frac{1}{|N_{ij}|} \sum_{(k,l) \in N_{ij}} x_{kl}, \qquad N_{ij} = \{(k,l) : |k-i| \le r,\ |l-j| \le r\} \]

    where \(|N_{ij}|\) is the number of cells with a value in the square. With \(r = 1\) the square is 3 x 3
    cells; with \(r = 20\), 41 x 41.

## When to use it

- **Reclassify** to group classes (26 CORINE classes into 6 groups), to make a binary habitat map for MSPA or
  connectivity, to code a map as a method expects (GuidosToolbox's 1 background, 2 foreground), to turn a
  continuous map into classes (slope into 0–5°, 5–15°, steeper), or to set some codes as no data.
- **Map algebra** for anything you can write as a formula: suitability rules, masks, differences between two
  dates, neighbourhood shares.
- **Fill** gaps (clouds, voids of an elevation model) before a method that cannot handle missing cells.
- **Terrain** to derive slope, aspect, hillshade and ruggedness from an elevation model, the most common
  explanatory variables after distances.

For full landscape metrics use the [landscape metrics](../../landscape-metrics/) tutorials; for many more surface
measures (curvature, heat load, topographic position) see [Surface metrics](../../surface-metrics/).

## What you need

The CORINE land cover around Hanover and the SRTM elevation model of Oregon from
[Your first raster](../first-raster/). Every model below runs as it is once the files are next to it.

## Reclassify: rules, one per line

[[raster.reclassify]] changes a map's values by **rules**, one per line, `values -> new value`:

| Rule | Means |
|---|---|
| `3 -> 1` | the value 3 becomes 1 |
| `1 2 3 -> 1` | 1, 2 and 3 become 1 |
| `0..10 -> 2` | every value from 0 to 10, **both ends included**, becomes 2 (decimals too: 4.5) |
| `0 10 2` | the same range: three fields, from, to, becomes (a table's rows pasted, with commas or tabs, read so too) |
| `700..inf -> 3` | 700 and every value above it becomes 3 |
| `5 -> nan` | 5 becomes **no data** |
| `* -> 0` | every value no rule above took becomes 0 |

The **first** rule that takes a value decides. The rule `*` is the exception: it takes only the values that no
other rule takes, wherever it is written. Values no rule takes stay as they are, and cells with no data stay
without data (no rule changes them). Here is a toy map of 6 x 6 cells through the rules `1 2 3 -> 1`, `4..6 -> 2`, `9 -> nan` and
`* -> 0`:

```tfgallery
columns: 2
caption: "A toy map before and after the rules. 1 to 3 became 1, 4 to 6 became 2, 9 became no data (hatched), every other value (0, 7, 8, 12) became 0 under the rule *. The two cells that had no data in the file (hatched on the left) stay without data: * does not take them."
images:
  - { src: /img/tutorials/getting-started/reclassify-calculate-save/toy_in.png, caption: "Before" }
  - { src: /img/tutorials/getting-started/reclassify-calculate-save/toy_out.png, caption: "After: 1 2 3 -> 1, 4..6 -> 2, 9 -> nan, * -> 0" }
```

Now a real use: CORINE's 44 classes are organised by their codes, so ranges group them. Codes 1 to 11 are
artificial surfaces, 12 to 22 agricultural areas, 23 to 25 forests, 26 to 34 shrub, grassland and open areas,
35 to 39 wetlands and 40 to 44 water:

```tfgraph
#! caption: Group CORINE's classes into six, name them, and keep a Plot of the result.
#! highlight: groups, named
format = "terraflux/1"

[[nodes]]
id = "landcover"
op = "raster.read"
params = { path = "clc.tif" }

[[nodes]]
id = "groups"
op = "raster.reclassify"
inputs = { map = "landcover.raster" }
params = { rules = "1..11 -> 1\n12..22 -> 2\n23..25 -> 3\n26..34 -> 4\n35..39 -> 5\n40..44 -> 6" }
note = "CORINE's level-1 groups, by the ranges of its codes."

[[nodes]]
id = "named"
op = "raster.legend"
inputs = { map = "groups.map" }
params = { classes = [[1, "Urban", "#b4508a"], [2, "Farmland", "#d9a441"], [3, "Forest", "#3b8a5a"], [4, "Open natural", "#a7c957"], [5, "Wetland", "#6f8fbf"], [6, "Water", "#2f6f9f"]] }

[[plots]]
id = "plot"
title = "Six groups"
layers = [{ from = "named.map" }]
```

```tfcompare
caption: "Drag the handle: the 26 CORINE classes present around Hanover (left) and the six groups made by the rules (right). Farmland covers 61.2% of the area, forest 20.6%, urban land 14.8%, water 1.6%, wetlands (the peat bogs around the Steinhuder Meer) 1.5%, open natural land 0.3%."
before: { src: /img/tutorials/getting-started/reclassify-calculate-save/clc_26.png, label: "26 classes" }
after: { src: /img/tutorials/getting-started/reclassify-calculate-save/clc_6.png, label: "6 groups" }
```

![The six groups with their legend](/img/tutorials/getting-started/reclassify-calculate-save/clc_6_legend.png "The six groups, named and coloured by the raster.legend node after the reclassification.")

A reclassification changes the classes, so the legend of the original map does not follow it: name the new
classes with a [[raster.legend]] node after it, as above.

!!! app "In the application: rules as a table"
    Select a [[raster.reclassify]] node: the Node pane shows its rules as a **table**, one row per rule in three
    columns, **from**, **to** and **becomes**. A range is its start in *from* and its end in *to* (`0`, `10`,
    `2`: from 0 to 10 becomes 2), no `..` to type; leave *to* empty for values (`1 2 3` or `*`) and write `inf`
    in it for every value above the start. Under it **+ a rule** and **+ every other value** (a rule `* -> 0`). Beside it the classes of the map it reads are listed with their share; **A rule per class**
    fills the table with one row for each of them, ready to edit. For a continuous map it shows the range instead,
    and **4 equal ranges** writes four rules of ranges of the same width, giving 1 to 4.

### Reclassify in QGIS

With the [QGIS plugin](/app/qgis-plugin/), add `clc.tif` of [getting-started.zip](/data/tutorials/getting-started/getting-started.zip). The rules are typed as in the node, one per line;
the names and colours come from a table, `classes_groups.csv`:

```tfqgisrun
tool: raster_reclassify
id: groups
with:
  map: clc.tif
  rules: "1..11 -> 1\n12..22 -> 2\n23..25 -> 3\n26..34 -> 4\n35..39 -> 5\n40..44 -> 6"
expect:
  map: |
    value,cells
    1,593190
    2,2448931
    3,824612
    4,12242
    5,59084
    6,61941
```

```tfqgisrun
tool: raster_legend
id: named
with:
  map: "@groups.map"
  classes: classes_groups.csv
```

![The six groups in QGIS](/img/tutorials/getting-started/reclassify-calculate-save/qgis-groups.png "The six groups of land cover around Hanover in QGIS.")

### Reclassify in Python

[`tf.reclassify`][terraflux.reclassify] takes the rules as a dictionary, a list or a table. A range is
`(low, high)` and holds `low <= v < high`, so CORINE's `1..11` is `(1, 12)`. New to the library? Start with the
[quickstart](/python/getting-started/quickstart/) and the [installation](/python/getting-started/installation/).

```python
import terraflux as tf

landcover = tf.load_raster(tf.example_data("clc"))          # the part's clc.tif, shipped with the library
groups = tf.reclassify(landcover, {(1, 12): 1, (12, 23): 2, (23, 26): 3, (26, 35): 4, (35, 40): 5, (40, 45): 6})
share = groups.to_series().value_counts(normalize=True).sort_index() * 100
print(share.round(1).to_dict())
```

```text
{1: 14.8, 2: 61.2, 3: 20.6, 4: 0.3, 5: 1.5, 6: 1.5}
```

The shares of the chart's caption: farmland 61.2%, forest 20.6%, urban land 14.8%. Values the table does not hold keep
their own value (`others="keep"`); `others=0` is the rule `* -> 0`, `others="nodata"` makes them no data, and
`foreground=` makes the habitat map of MSPA (see [Your first model](../first-model/#in-python)). The names and
colours of the classes are not an operator here: [`tf.write_raster`][terraflux.write_raster] takes them as
`colormap=` (a dictionary of class to colour), and the plots of [`tf.plot`][terraflux.plot] choose their own.

## Map algebra: raster.calc

[[raster.calc]] computes a map cell by cell from an **expression** over its inputs. The inputs take any names you
give them, and the expression uses those names (a stack's layers are `stack.layer`). Its language
(docs/modelling.md in the repository has the full list):

| | |
|---|---|
| values | numbers, `pi`, `None` (a missing cell), `True` and `False`, the inputs by name |
| arithmetic | `+ - * / %`, `**` (power) |
| comparisons | `< <= > >= == !=`, giving 1 (true) or 0 (false) |
| logic | `and or not`, `a if c else b` |
| functions | `abs sqrt exp log log10 floor ceil round min max clamp(x, lo, hi) isnull(x) coalesce(x, y)` |
| neighbourhoods | `nbsum nbmean nbmin nbmax nbcount(x, r)`: the square of radius `r` cells around each cell, itself included, cells with no data left out |

A missing value makes the result missing, unless `isnull` or `coalesce` handle it. Because comparisons give 1 or
0, `lc >= 23 and lc <= 25` is already a forest map: 1 in the three forest classes, 0 elsewhere. Two examples on
the 15 x 15 km window:

```tfgraph
#! caption: Two focal operations of map algebra: the share of forest within 500 m of every cell, and the forest's edge.
#! highlight: share, edge
format = "terraflux/1"

[[nodes]]
id = "landcover"
op = "raster.read"
params = { path = "window.tif" }

[[nodes]]
id = "share"
op = "raster.calc"
inputs = { lc = "landcover.raster" }
params = { expression = "nbmean(lc >= 23 and lc <= 25, 20)" }
note = "The mean of the forest map (1/0) in the square of 41 x 41 cells (1 x 1 km) around each cell: its share of forest."

[[nodes]]
id = "edge"
op = "raster.calc"
inputs = { lc = "landcover.raster" }
params = { expression = "(nbmin(lc >= 23 and lc <= 25, 1) == 0) + 1 if lc >= 23 and lc <= 25 else 0" }
note = "Forest cells with a non-forest cell among their 8 neighbours are edge (2), the others interior (1); 0 is not forest."
```

```tfgallery
columns: 2
caption: "Left: the share of forest in the 1 x 1 km square around each cell, 0 to 1 (a habitat amount, as many species respond to). Right: a corner of the window with every forest cell marked as interior or edge; over the whole window 10,620 forest cells (2.9%) are edge and 78,611 (21.8%) interior."
images:
  - { src: /img/tutorials/getting-started/reclassify-calculate-save/share.png, caption: "nbmean(forest, 20)" }
  - { src: /img/tutorials/getting-started/reclassify-calculate-save/edge.png, caption: "Edge and interior" }
```

!!! tip "Radii are counted in cells"
    `nbmean(x, 20)` means 20 cells, so its distance depends on the resolution: 500 m on this 25 m map, 600 m on a
    30 m map. The radius is a whole number, written in the expression or given by a number input of the node
    (`nbmean(forest, r)` with an input `r = 20`), which a batch or a scenario can then change.

### Map algebra in QGIS

*Raster calculator (Terraflux)* takes the node's expressions, neighbourhoods included, with the maps as **a**, **b**, **c**...
On `window.tif`:

```tfqgisrun
tool: raster_calc
id: share
with:
  a: "window.tif"
  expression: "nbmean(a >= 23 and a <= 25, 20)"
expect:
  map: |
    measure,value
    min,0
    max,1
```

```tfqgisrun
tool: raster_calc
id: edge
with:
  a: "window.tif"
  expression: "(nbmin(a >= 23 and a <= 25, 1) == 0) + 1 if a >= 23 and a <= 25 else 0"
expect:
  map: |
    value,cells
    1,78611
    2,10620
```

### Map algebra in Python

A map is an `xarray.DataArray`, so its algebra is numpy's: comparisons give booleans, and the neighbourhood functions
`nbmean` and `nbmin` are `scipy.ndimage` filters (a square of radius 20 is a filter of side 41). The same two
examples on the 15 x 15 km window, which [`tf.clip`][terraflux.clip] cuts out of the map:

```python
import numpy as np
from scipy import ndimage

window = tf.clip(landcover, (4261250, 3267500, 4276250, 3282500))          # the 15 x 15 km window, 600 x 600 cells
is_forest = ((window >= 23) & (window <= 25)).values.astype("float32")
ones = np.ones_like(is_forest)
# nbmean(forest, 20): the mean of the 41 x 41 cells around each cell, those outside the map left out
share = ndimage.uniform_filter(is_forest, 41, mode="constant") / ndimage.uniform_filter(ones, 41, mode="constant")
# nbmin(forest, 1): a forest cell with a non-forest cell among its 8 neighbours is edge
inner = ndimage.minimum_filter(is_forest, 3, mode="nearest") == 1
edge = (is_forest == 1) & ~inner
print(f"share of forest within 500 m: {share.min():.2f} to {share.max():.2f}")
print(f"forest cells: {int(is_forest.sum()):,}; edge {int(edge.sum()):,} ({edge.mean() * 100:.1f}%), "
      f"interior {int((is_forest.astype(bool) & inner).sum()):,} ({(is_forest.astype(bool) & inner).mean() * 100:.1f}%)")
```

```text
share of forest within 500 m: 0.00 to 1.00
forest cells: 89,231; edge 10,620 (2.9%), interior 78,611 (21.8%)
```

The same counts as the caption of the two maps. Cells with no data stay `NaN` in a `float` array and make the result
missing, as in the expression; `np.where(cond, a, b)` is `a if cond else b`. The radius is in cells here too.

## Fill gaps: raster.fill

Satellite images have clouds, elevation models have voids, rasterized samples have holes. [[raster.fill]] fills
cells with no value from the cells around them (GDAL's `gdal_fillnodata`: inverse distance weighting, up to
`max_distance` cells, 100 by default), optionally smoothing the filled cells (`smoothing` passes). To see how
well it does, the elevation model of Oregon was given gaps where the NDVI is below 0.4 (the clear-cuts) and
filled:

```tfgraph
#! caption: Make gaps in an elevation model, write it, and fill the gaps from the cells around them.
#! highlight: filled
format = "terraflux/1"

[[nodes]]
id = "elevation"
op = "raster.read"
params = { path = "orelevation.tif" }

[[nodes]]
id = "ndvi"
op = "raster.read"
params = { path = "orforest.tif" }

[[nodes]]
id = "gaps"
op = "raster.calc"
inputs = { elevation = "elevation.raster", ndvi = "ndvi.raster" }
params = { expression = "None if ndvi < 0.4 else elevation" }
note = "Gaps for the demonstration: no value where the vegetation index is low."

[[nodes]]
id = "gaps_file"
op = "raster.write"
inputs = { value = "gaps.map" }
params = { path = "gaps.tif", type = "f32" }

[[nodes]]
id = "gaps_disk"
op = "raster.read"
params = { path = "gaps.tif" }

[[nodes]]
id = "filled"
op = "raster.fill"
inputs = { raster = "gaps_disk.raster" }
params = { max_distance = 100, path = "filled.tif" }
```

```tfcompare
caption: "Drag the handle. Left: 1,069 cells (0.8%) without a value. Right: filled by raster.fill. Against the true elevations, the filled cells are off by 4.7 m on average (90% of them by less than 9.9 m, the worst by 30 m), on slopes where the elevation changes by tens of metres from cell to cell."
before: { src: /img/tutorials/getting-started/reclassify-calculate-save/gaps.png, label: "With gaps" }
after: { src: /img/tutorials/getting-started/reclassify-calculate-save/filled.png, label: "Filled" }
```

Filling invents values: fine for small gaps in a smooth surface, wrong for large ones or for classes. Never fill
a land cover map this way (interpolated codes are invented classes); fill a categorical map from another source,
or leave the gap as no data.

### Fill gaps in QGIS

The elevation without the cells of low NDVI, and the gaps filled, with `elevation.tif` and `ndvi.tif` of the same zip:

```tfqgisrun
tool: raster_calc
id: gaps
with:
  a: "elevation.tif"
  b: "ndvi.tif"
  expression: "None if b < 0.4 else a"
```

```tfqgisrun
tool: raster_fill
id: filled
with:
  raster: "@gaps.map"
```

## A first derived product: slope and hillshade

[[raster.terrain]] computes measures of a surface with GDAL's `gdaldem`: `slope` (degrees by default; percent with
`options = "-p"`), `aspect`, `hillshade`, `TRI` (terrain ruggedness), `TPI` (topographic position) and
`roughness`. Slope and the other gradients use the 3 x 3 cells around each cell (Horn's method; Horn, 1981), so
the surface must be in metres (see [Coordinate systems](../coordinate-systems/#terrain-in-degrees)):

```tfgraph
#! caption: Reproject the elevation model to metres, then compute its slope and a hillshade.
#! highlight: slope, hillshade
format = "terraflux/1"

[[nodes]]
id = "elevation"
op = "raster.read"
params = { path = "orelevation.tif" }

[[nodes]]
id = "elevation_utm"
op = "raster.reproject"
inputs = { raster = "elevation.raster" }
params = { crs = "EPSG:32610", resolution = 30, path = "elevation_utm.tif" }

[[nodes]]
id = "slope"
op = "raster.terrain"
inputs = { raster = "elevation_utm.raster" }
params = { measure = "slope", path = "slope.tif" }
note = "Degrees, by Horn's method."

[[nodes]]
id = "hillshade"
op = "raster.terrain"
inputs = { raster = "elevation_utm.raster" }
params = { measure = "hillshade", path = "hillshade.tif" }
note = "The relief lit from the north-west, 0 to 255: for maps, not for analysis."
```

```tfgallery
columns: 2
caption: "Left: slope, 0 to 57°, mean 18°: steep valley sides, flat ridges and valley floors. Right: the hillshade, the relief as if lit from the north-west, a background for maps."
images:
  - { src: /img/tutorials/getting-started/reclassify-calculate-save/slope.png, caption: "Slope (degrees)" }
  - { src: /img/tutorials/getting-started/reclassify-calculate-save/hillshade.png, caption: "Hillshade" }
```

### Slope and hillshade in QGIS

```tfqgisrun
tool: raster_reproject
id: utm
with:
  raster: elevation.tif
  crs: "EPSG:32610"
  resolution: 30
```

```tfqgisrun
tool: raster_terrain
id: slope
with:
  raster: "@utm.raster"
expect:
  raster: |
    measure,value
    mean,18.0
```

```tfqgisrun
tool: raster_terrain
id: hillshade
with:
  raster: "@utm.raster"
  measure: hillshade
```

For the relief under another map, put the hillshade below it in **Layers** and lower the opacity of the map above in **Layer
Styling**.

### Slope in Python

[`tf.reproject`][terraflux.reproject] with a `crs` and `res` (the cell size, in the units of the new CRS) is
[[raster.reproject]], and [`tf.surface.terrain`][terraflux.surface.terrain] computes the slope with Horn's method. The
elevation model is the library's `orelevation`:

```python
elevation = tf.load_raster(tf.surface.example_data("orelevation"))            # SRTM, EPSG:4326
utm = tf.reproject(elevation, "EPSG:32610", res=30)                          # metres, cells of 30 m
slope = tf.surface.terrain(utm, "slope")                                     # degrees, Horn's method
print(utm.shape, f"slope: mean {float(slope.mean()):.1f}, max {float(slope.max()):.0f} degrees")
```

```text
(371, 273) slope: mean 18.0, max 57 degrees
```

The mean (18°) and the maximum (57°) are the part's; the grid has one more row and one more column than the part's
272 x 370 cells, (with `res=` alone, the library suggests the corners of the new grid itself).
`terrain` also gives the aspect (`"aspect"`), in degrees or radians (`unit=`), and four-neighbour slopes
(`neighbors=4`); [`tf.surface.tri`][terraflux.surface.tri] and [`tf.surface.tpi`][terraflux.surface.tpi] are the
ruggedness and the topographic position. The library has no hillshade and no counterpart of [[raster.fill]]'s filling
of gaps: for these, the application (or GDAL's own `gdaldem` and `gdal_fillnodata`).

## Save the results

### raster.write: a GeoTIFF, in the smallest type

[[raster.write]] writes a map, a stack (a band per map), the maps of a loop (a band per step) or rasters on disk
(copied block by block, whatever their size) to a GeoTIFF. Its settings are `path` (relative to the model's
folder) and `type`, the cell type: `u8`, `i8`, `u16`, `i16`, `u32`, `i32`, `u64`, `i64`, `f32` or `f64`. Without
`type` it chooses the **smallest type that holds the values**: `u8` for classes up to 255, `f32` or `f64` for
decimals. The files are compressed (Deflate). Here are the six groups of CORINE (2000 x 2000 cells) written in
three types:

| Type | Uncompressed | File written |
|---|---|---|
| `u8` (chosen by default) | 4.0 MB | 115 KB |
| `i32` | 16.0 MB | 171 KB |
| `f64` | 32.0 MB | 221 KB |

Compression hides most of the difference on disk for a map of few classes, but not in memory, where a map takes
its uncompressed size. Use whole-number types for classes and `f32` for decimal values; `f64` is rarely needed.
A map written from a [[raster.legend]] carries its names and colours into the file (as the metadata item
`terraflux_legend`), so Terraflux shows them when the file is read again. The bands of a stack are written with
its layers' names as their descriptions (GDAL's band names, which QGIS and R show), so the file reads back with the
same layers; a band that had no name in the file it came from is written without one.

### Writing in QGIS

A result goes to a temporary file unless you say where: in the field of the result, **... > Save to File...** before the run,
or **Export > Save As...** on the layer after it. *Change the cell type of a raster* writes a smaller type:

```tfqgisrun
tool: raster_convert
id: small
with:
  raster: "@groups.map"
  type: Byte
```

### Writing in Python

[`tf.write_raster`][terraflux.write_raster] is [[raster.write]]: `dtype` is the cell type (numpy's names:
`uint8`, `int32`, `float64`...), and the file is compressed (`compress="deflate"` is the node's compression;
the library's default is `"lzw"`). The six groups in three types:

```python
import os

for dtype in ["uint8", "int32", "float64"]:
    path = tf.write_raster(groups, f"groups_{dtype}.tif", dtype=dtype, compress="deflate")
    print(f"{dtype:8s} {os.path.getsize(path) / 1024:5.0f} KB on disk, {groups.size * np.dtype(dtype).itemsize / 1e6:4.1f} MB in memory")
```

```text
uint8      125 KB on disk,  4.0 MB in memory
int32      187 KB on disk, 16.0 MB in memory
float64    284 KB on disk, 32.0 MB in memory
```

The memory is the table's; the files are 9% to 28% larger than the part's (115, 171 and 221 KB) because the
library's Deflate setting differs from the application's. Without `dtype` it keeps the map's own (here `uint8`);
`nodata=` sets the value that means no data, and `band_names=` names the bands of a stack. [`tf.save`][terraflux.save]
writes a whole result (maps, tables and numbers) to a folder.

### raster.convert: other formats, cloud-optimised GeoTIFFs

[[raster.convert]] copies rasters into another format or type with GDAL's `gdal_translate`: `format` is GDAL's name
(`GTiff`, `COG`, `HFA` for Erdas `.img`, `netCDF`, `KEA`...), `type` GDAL's type names (`Byte`, `Int16`, `UInt16`,
`Int32`, `Float32`, `Float64`...) and `options` more of `gdal_translate`'s options. A **COG** (cloud-optimised
GeoTIFF) is a GeoTIFF arranged in tiles with smaller copies of itself (**overviews**), so that a viewer or a web
service can read just the part and the zoom it needs:

```tfgraph
#! caption: Copy a GeoTIFF into a cloud-optimised GeoTIFF (COG).
#! highlight: cog
format = "terraflux/1"

[[nodes]]
id = "groups"
op = "raster.read"
params = { path = "groups.tif" }

[[nodes]]
id = "cog"
op = "raster.convert"
inputs = { raster = "groups.raster" }
params = { format = "COG", path = "groups_cog.tif" }
note = "Tiles of 512 x 512 cells, overviews at 1/2 and 1/4."
```

The COG of the six groups is 202 KB, with tiles of 512 x 512 cells and overviews at 1/2 and 1/4 of the
resolution: larger than the plain GeoTIFF, much faster to show over a network. Publish maps as COGs; keep plain
GeoTIFFs for work.

### Saving from the viewer

You do not need a write node to keep a map you are looking at. In the viewer's header, **Save output** offers
**As a file...** (a GeoTIFF for maps, a GeoPackage for vectors, CSV or JSON for tables and values, written in the
background) and, for maps, **As a file, and a write node in the model...**, which also adds a [[raster.write]] node
so that the model writes it again at every run. **Save as a raster...** in the Operators pane adds such a node after
the node selected.

### Opening the results in QGIS

**File > Export to QGIS...** (or **Save output > In a QGIS project...** in the viewer) lists the maps and vector
layers of the run; tick those you want (the model's outputs, the map shown and the vector layers drawn over it are
ticked at first) and choose a folder. Terraflux writes each map as a GeoTIFF and each vector layer as a GeoPackage,
with a QGIS project that opens them all (`.qgz`, as QGIS saves its own, or `.qgs`, the same project as text: a
choice in the window), in the colours you see in Terraflux: the classes as a paletted map with their names (those of
the legend you gave, or MSPA's), values on the same ramp from the same minimum to the same maximum, and the vector
layers as the viewer draws them over the map (their colour, fill and line width; by an attribute, a colour per class
or ranges of its numbers along the ramp). A vector layer ticked has its own options under it: **labels** by one of
its attributes, its points' **marker** (a circle, square, triangle, diamond, star, cross, pentagon or hexagon) and
**as rules**, its style written as QGIS's rules (a rule each class or range, and one for the features of none) to
change in QGIS rule by rule. **Open in QGIS**
opens the project. A raster read from a file is referred to where it is, not copied, and each GeoTIFF written has
its style beside it (a `.qml` of the same name), which QGIS uses when you add the file to another project by hand.

**Layers: one GeoPackage** puts every layer of the export in a single file, `<project>.gpkg`: the vector layers as its
tables and the maps as its raster tiles (whole numbers as 16-bit tiles, other values as Float32 tiles, the missing
cells and the coordinate system kept), each named after its layer. The project points into that file and keeps the
same colours and legends; a raster read from a file is copied in too. It is off when GDAL is missing or has no
GeoPackage driver (the window says why). The default is still the folder of files.

## Common pitfalls

- **Ranges that overlap or leave gaps.** `0..10 -> 1` and `10..20 -> 2` both take 10 (the first rule wins);
  `0..9 -> 1` and `10..20 -> 2` leave 9.5 unchanged on a decimal map. A rule `*` catches what is left.
- **Forgetting no data.** No rule touches cells without data, not even `*`. If they should become a value, use
  [[raster.calc]] with `coalesce(x, 0)` (or `0 if isnull(x) else x`).
- **Radii in cells, not metres.** Convert the distance you mean by the cell size.
- **Integer division and types.** A share computed from whole numbers is fine in [[raster.calc]] (it computes in
  decimals), but writing it with `type = "u8"` rounds it to 0 or 1. Let [[raster.write]] choose, or say `f32`.
- **Hillshades in analyses.** A hillshade depends on an arbitrary light direction; use slope, aspect or
  topographic position as variables.

## Going further

- [The raster calculator](../../../calculators/raster/): the language of raster.calc, with a playground.
- [Your first model](../first-model/): nodes, ports, the cache and the model file.
- [Map algebra](../../building-models/) in the Building models tutorials, and [Surface metrics](../../surface-metrics/).
- The operators: [[raster.reclassify]], [[raster.calc]], [[raster.fill]], [[raster.terrain]], [[raster.write]],
  [[raster.convert]], [[raster.legend]].

## References

- Horn, B. K. P. (1981). Hill shading and the reflectance map. *Proceedings of the IEEE*, 69(1), 14–47. https://doi.org/10.1109/PROC.1981.11918
- Tomlin, C. D. (1990). *Geographic Information Systems and Cartographic Modeling*. Prentice Hall.
