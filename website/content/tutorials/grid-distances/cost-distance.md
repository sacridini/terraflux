---
title: Cost distance, least-cost paths and corridors
short: Cost distance and paths
description: Measure distances the way a disperser pays for them with R's gdistance operators, accumulate the cost of crossing a landscape from a forest, draw isochrones, trace the least-cost paths to four other forests and widen the best one into a corridor.
order: 10
level: beginner
time: 45 min
template: Least costs and random walks
ops: [cost.transition, cost.geo_correction, cost.acc_cost, cost.shortest_path, cost.distance, vector.read, vector.write, raster.calc]
series: Grid distances
part: 1
---

How far is one forest from another, for an animal that has to cross the fields, villages and roads between them?
Not the 29 km of a ruler: it depends on what lies in the way. In this part you measure distance as a **cost**, the
sum of the resistances crossed, the way the R package gdistance does and as Terraflux's `cost` operators
reproduce it to the last digit. You compute the **accumulated cost** of reaching every cell from the large
southern forest around Hannover, read it as **isochrones**, trace the **least-cost paths** to four other
forests, compare their costs with straight distances, and widen the best path into a **least-cost corridor**. At
the end you will have the tools behind most corridor designs, and know their assumptions.

## The idea

### A landscape as a grid of connections

gdistance (van Etten, 2017) describes a raster as a graph: every cell is a node connected to its 4, 8 or 16
neighbours, and each connection has a value, the **transition**. For movement the transition is a
**conductance**: how easily a walker passes from one cell to the next. It is made from the cells' values by a
function of the two (the mean, the minimum...), usually of the conductance of each cell, 1 / its resistance.

Two corrections follow. A diagonal step is longer than a side step (√2 times), so the conductance between two
cells is divided by the distance between their centres (**geographic correction**, type `c` for costs); on a
grid in degrees, those distances shrink towards the poles, which the correction takes into account. The cost of
a step is then its length divided by its conductance: the length times the mean resistance.

!!! science "Key idea: accumulated cost and least-cost path"
    The **accumulated cost** of a cell is the least sum of step costs along any route to it from the nearest
    origin, found by Dijkstra's algorithm (Dijkstra, 1959). The **least-cost path** to a goal is the route that
    achieves it. With a resistance of 1 in forest and cells of 100 m, a step through forest costs 100 and a step
    through arable land (resistance 20) costs 2,000: the cost is in "metres of forest".

    Least-cost modelling became a standard tool of landscape ecology with Adriaensen et al. (2003), who called
    the cost distance a *functional* distance: it measures the landscape as the species experiences it.

### Isochrones and corridors

An accumulated cost map can be read like a map of travel time: lines of equal cost, **isochrones**, enclose the
land a disperser can reach for a given effort. And instead of a single path, which a real animal is unlikely to
follow exactly, planners draw a **least-cost corridor**: every cell through which the best route between two
areas is at most a few percent dearer than the least cost (Beier et al., 2008). The corridor shows the room
there is on the ground and the alternatives a path hides.

## When to use it

- **Distances between populations or reserves** that account for the matrix: for habitat graphs
  ([least-cost links](/tutorials/habitat-networks/least-cost-links/)), for isolation in genetic studies, for
  dispersal models.
- **Designing corridors** between two areas (Beier et al., 2008), and comparing them.
- **Accessibility**: how far, in effort, every place is from a source (a reserve, a road, a town).

What it assumes: the animal knows the landscape and takes the best route. For animals exploring unknown country,
random walks and circuit theory are better models ([part 2](../random-walks/),
[circuit connectivity](/tutorials/circuit-connectivity/circuit-theory/)). Least-cost paths are also sensitive to
the resistance values (Etherington, 2016): treat the path as one plausible route among many.

## What you need

- **A resistance**: the class resistance of [resistance surfaces](/tutorials/circuit-connectivity/resistance-surfaces/),
  from [`clc_100m.tif`](/data/tutorials/habitat-networks/connectivity-as-a-graph/clc_100m.tif) (CORINE Land Cover
  around Hannover at 100 m): forest 1, arable land 20, towns and water 100, and so on.
- **Origins and goals**: areas (a raster mask) or points (vector features). Here the southern forest (patch 55,
  9,151 ha) as an area, and five forests as points,
  [`forests.geojson`](/data/tutorials/grid-distances/cost-distance/forests.geojson): one point in each of the
  southern forest (55), the north-eastern one (96), the south-western (8), the north-western (30) and the far
  north-eastern (110), at the cell of each forest nearest its centre.

The application's template **Least costs and random walks** (**Templates > Connectivity**) has the accumulated
cost and the passages of [part 2](../random-walks/) on a landscape drawn by chance.

![The resistance from the land cover](/img/tutorials/grid-distances/cost-distance/resistance.png "The resistance (logarithmic): forest 1 (pale), arable land 20 (purple), towns, roads and Lake Steinhude 100 (black).")

## Build the model

### 1. The transition

[[cost.transition]] (library subject **Grid distances**) takes the resistance as `map`. With `reciprocal = true`
it makes, for every pair of neighbours, 1 / the function of their values: with `function = "mean"`, 1 / the mean
resistance, the conductance of the connection (gdistance's `1 / transition(r, mean)`). `directions = 8`
connects each cell to its eight neighbours. Its output, a *transition*, is what every other `cost` operator reads.

[[cost.geo_correction]] then divides each conductance by the distance between the cells' centres (`type = "c"`):
after it, costs are in the map's units (metres) times resistance.

### 2. The accumulated cost from the southern forest

The southern forest as a mask: the patches of the forest numbered as in the
[habitat networks](/tutorials/habitat-networks/connectivity-as-a-graph/) series ([[conn.graph_from_raster]],
[[conn.nodes]], [[conn.to_map]]), then [[raster.calc]] `coalesce(p == 55, 0)`, 1 in the forest and 0 elsewhere.
[[cost.acc_cost]] takes the corrected `transition` and the mask as `origins` (cells not 0), and gives the
accumulated cost from the nearest origin cell to every cell (infinite where no route exists).

### 3. Least-cost paths and costs between points

[[vector.read]] reads the five points. [[cost.shortest_path]] takes the transition, an `origin` (the first point
of a layer) and `goals`, and gives the `lines` of the least-cost paths (one per goal) and a `map` of the share of
paths through each cell. [[cost.distance]] gives the least cost from every point to every other (a table).

```tfgraph
#! caption: The accumulated cost from the southern forest, the least-cost paths from it to four other forests and the least costs between all five, over the class resistance.
#! numbered: true
#! highlight: transition, corrected, cost, paths, least_costs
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
note = "A resistance per class."

[[nodes]]
id = "transition"
op = "cost.transition"
inputs = { map = "resistance.map" }
params = { function = "mean", directions = 8, reciprocal = true }
note = "1 / the mean resistance of each pair of neighbours."

[[nodes]]
id = "corrected"
op = "cost.geo_correction"
inputs = { transition = "transition.transition" }
params = { type = "c" }
note = "Divided by the distance between the cells' centres."

[[nodes]]
id = "graph"
op = "conn.graph_from_raster"
inputs = { map = "land.raster" }
params = { habitat = [23, 24, 25] }

[[nodes]]
id = "patches"
op = "conn.nodes"
inputs = { map = "land.raster" }
params = { habitat = [23, 24, 25] }

[[nodes]]
id = "patch"
op = "conn.to_map"
inputs = { graph = "graph.graph", table = "patches.table" }
params = { column = "id" }

[[nodes]]
id = "south"
op = "raster.calc"
inputs = { p = "patch.map" }
params = { expression = "coalesce(p == 55, 0)" }
note = "The southern forest: 1 inside, 0 elsewhere."

[[nodes]]
id = "cost"
op = "cost.acc_cost"
inputs = { transition = "corrected.transition", origins = "south.map" }
note = "The cost of the cheapest route from the forest to every cell."

[[nodes]]
id = "forests"
op = "vector.read"
params = { path = "forests.geojson" }
note = "A point in each of five forests; the first is the southern one."

[[nodes]]
id = "paths"
op = "cost.shortest_path"
inputs = { transition = "corrected.transition", origin = "forests.vector", goals = "forests.vector" }

[[nodes]]
id = "least_costs"
op = "cost.distance"
inputs = { transition = "corrected.transition", from = "forests.vector" }
```

To keep the paths, connect `paths.lines` to a [[vector.write]] (a GeoPackage or GeoJSON); the application also
draws them over a map when you open them.

!!! note "gdistance and GuidosToolbox"
    The `restoration` operators of [costs and corridors](/tutorials/distance-restoration/costs-and-corridors/)
    compute costs too, with GuidosToolbox's conventions (cells as resistances, costs in cells). The `cost`
    operators follow gdistance's (transitions of conductances, costs in map units) and give its numbers exactly,
    so that a study done in R can be repeated in Terraflux.

## Read the results

### The accumulated cost and its isochrones

![The accumulated cost from the southern forest, with isochrones and the least-cost paths to four forests](/img/tutorials/grid-distances/cost-distance/acc-cost.png "The accumulated cost from the southern forest (in thousands: km of forest), with isochrones (white) at 25, 50, 100, 150, 200, 300 and 400, and the least-cost paths (orange) from the point in the southern forest to the four other forests.")

The isochrones are far from circles. They stretch north along the belt of woods and pastures in the centre-west,
and pinch against Hannover in the east, where the cost rises fastest: the land east of the city lies beyond the
300 and 400 lines though it is no farther than the north-west. Lake Steinhude makes a hole of high cost north of
the 100 line. The south-western forest lies just beyond the isochrone of 100 (as much effort as crossing 100 km
of forest, or 5 km of arable land); the north-eastern forest near the 200 line.

### Least-cost paths and costs

The paths follow the cheap land: from the southern forest they run north through the centre-west, then branch
west to the north-western forest and east to the north-eastern ones; the path to the south-western forest goes
north first, to cross the farmland where it is narrowest. They are far longer than straight lines: 45 km to the
north-eastern forest (29 km straight), 71 km to the far north-eastern one (43 km straight).

| Pair of forests | Straight distance (km) | Least cost (thousands) | Ratio |
|---|---|---|---|
| South – South-west | 19.2 | 102.3 | 5.3 |
| South – North-east | 29.3 | 218.9 | 7.5 |
| South – North-west | 33.3 | 192.4 | 5.8 |
| South – Far north-east | 42.6 | 279.5 | 6.6 |
| North-east – North-west | 24.5 | 75.2 | 3.1 |
| North-east – Far north-east | 14.2 | 61.1 | 4.3 |
| North-west – Far north-east | 35.3 | 132.0 | 3.7 |
| South-west – North-west | 27.3 | 156.6 | 5.7 |
| North-east – South-west | 37.9 | 230.8 | 6.1 |
| South-west – Far north-east | 52.1 | 287.6 | 5.5 |

```tfchart
type: bar
data: /data/tutorials/grid-distances/cost-distance/least-costs.csv
x: pair
y: [ratio]
labels: { ratio: "Least cost / straight distance" }
colors: { ratio: "#3b8a5a" }
ylabel: "Thousands of cost per km"
height: 280
caption: "The least cost of each pair over its straight distance. Pairs in the north (North-east – North-west: 3.1) are joined by woods and pastures; pairs that must cross the southern farmland or pass Hannover cost twice as much per kilometre."
```

The ratio of cost to distance is the landscape's "roughness" between two forests. The northern forests are
cheap to join (3 to 4 thousand per km: much of the way through woods and pasture); the southern forest is costly
to leave towards the north-east (7.5: open farmland, then Hannover's suburbs). A habitat graph with straight
distances treats these pairs as alike; with least costs it does not ([least-cost links](/tutorials/habitat-networks/least-cost-links/)).

### A least-cost corridor

The same model gives a corridor between two *areas*: the accumulated cost from the southern forest plus the
accumulated cost from the north-eastern forest (a second [[cost.acc_cost]] from a mask of patch 96, and a
[[raster.calc]] `a + b`) is, in each cell, the cost of the best route between the two forests through that cell.
Its least value (202,287 here) is the cost of the least-cost path; cells a little above it are on routes almost
as good.

![The least-cost corridor between the southern forest and the north-eastern one](/img/tutorials/grid-distances/cost-distance/corridor.png "The cells whose best route between the southern and the north-eastern forests (green) costs at most 2% (red), 5% (orange) or 10% (pale) more than the least-cost path, over the land cover (pale). The corridor runs north through the centre-west and turns east past Lake Steinhude.")

Within 2% of the least cost lie 4,003 cells (40 km²); within 5%, 7,133; within 10%, 14,771. The corridor is
narrow where every route must pass the same place, as between Lake Steinhude and the villages to its east (a
pinch point for this pair), and wide in the woods of the centre-west, where routes of almost equal cost run side
by side. The
threshold is a choice: Beier et al. (2008) discuss choosing it so that the corridor has a width the species needs
along its whole length.

!!! paper "In the literature"
    Report the resistance and its sources, the neighbourhood (4, 8 or 16), the transition function, the
    geographic correction, the origins and goals, and for corridors the threshold. Adriaensen et al. (2003),
    Beier et al. (2008) and Etherington (2016) are the references for the method; van Etten (2017) for gdistance,
    whose operators these are.

### In QGIS

In the [QGIS plugin](/app/qgis-plugin/), first the resistance of each class (a rule in each line):

```tfqgisrun
tool: raster_reclassify
id: resistance
with:
  map: clc_100m.tif
  rules: "23 24 25 -> 1\n29 -> 2\n21 26 27 32 35 36 -> 5\n18 20 -> 10\n12 -> 20\n10 11 -> 30\n7 8 9 -> 50\n1 2 3 4 5 6 40 41 -> 100\n* -> 20"
```

The tools of **Distance & restoration** make the transition from it and correct it themselves; **Neighbours of a cell** and,
under **Advanced Parameters**, **Resistance between two cells** are its settings. The least-cost paths leave from the first
point of the layer, the southern forest:

```tfqgisrun
tool: least_cost_paths
id: paths
with:
  resistance: "@resistance.map"
  origin: forests.geojson
  goals: forests.geojson
```

A line for each goal, in the order of the points (the first, from the southern forest to itself, has no length). The costs
between all five points:

```tfqgisrun
tool: least_cost_distances
id: costs
with:
  resistance: "@resistance.map"
  from: forests.geojson
expect:
  table: |
    point,point_2,point_3,point_4,point_5
    1,218939,102312,192382,279518
    2,0,230767,75218,61110
```

#### The isochrones and the corridor in QGIS

These start from whole forests: number the patches and keep one in each map.

```tfqgisrun
tool: raster_calc
id: forest
with:
  a: "clc_100m.tif"
  expression: "a >= 23 and a <= 25"
```

```tfqgisrun
tool: raster_label
id: patches
with:
  map: "@forest.map"
  classes: [1]
  neighbours: 8
```

```tfqgisrun
tool: raster_calc
id: south
with:
  a: "@patches.map"
  expression: "coalesce(a == 125, 0)"
expect:
  map: |
    value,cells
    1,9151
```

```tfqgisrun
tool: raster_calc
id: north_east
with:
  a: "@patches.map"
  expression: "coalesce(a == 68, 0)"
expect:
  map: |
    value,cells
    1,2860
```

The numbers are the tool's own: 125 is the southern forest (55 above) and 68 the north-eastern one (96). **Origins** takes
points or a raster of areas such as these:

```tfqgisrun
tool: accumulated_cost
id: from_south
with:
  resistance: "@resistance.map"
  origins: "@south.map"
```

```tfqgisrun
tool: accumulated_cost
id: from_north_east
with:
  resistance: "@resistance.map"
  origins: "@north_east.map"
```

![The accumulated cost from the southern forest, in QGIS](/img/tutorials/grid-distances/cost-distance/qgis-cost.png "The accumulated cost from the southern forest, in QGIS. The bright patches are Lake Steinhude and Hannover.")

For the isochrones, run QGIS's own **Contour** on the first map, or give it the renderer **Contours** in **Layer Styling**.
The corridor is the sum of the two maps, here as the share by which each cell's best route is dearer than the least cost:

```tfqgisrun
tool: raster_calc
id: corridor
with:
  a: "@from_south.map"
  b: "@from_north_east.map"
  expression: "(a + b) / 202287 - 1"
```

The least cost, 202,287, is the smallest value of `a + b` (**Layer Properties > Information**, or **Raster layer
statistics**). The cells outside the two forests within 2% (1), 5% (2) and 10% (3):

```tfqgisrun
tool: raster_calc
id: within
with:
  a: "@corridor.map"
  b: "@south.map"
  c: "@north_east.map"
  expression: "0 if b + c > 0 or a > 0.1 else 1 if a <= 0.02 else 2 if a <= 0.05 else 3"
expect:
  map: |
    value,cells
    1,4003
    2,3130
    3,7638
```

4,003 cells within 2%, 7,133 within 5% and 14,771 within 10%, as above.

### In Python

All the `cost` operators are in the library, as `tf.cost`: gdistance's transitions, accumulated costs, paths and
distances, with the same numbers. The graph reads two files of the part, `clc_100m.tif` and `forests.geojson`, which the
reader has downloaded; the resistance is the graph's reclassification (node 2), here as a table of classes:

```python
import numpy as np
from scipy import ndimage
import terraflux as tf

land = tf.load_raster("clc_100m.tif")
classes = {23: 1, 24: 1, 25: 1, 29: 2, 21: 5, 26: 5, 27: 5, 32: 5, 35: 5, 36: 5, 18: 10, 20: 10, 12: 20,
           10: 30, 11: 30, 7: 50, 8: 50, 9: 50, 1: 100, 2: 100, 3: 100, 4: 100, 5: 100, 6: 100, 40: 100, 41: 100}
resistance = tf.reclassify(land, classes, others=20)           # every other class: 20, the graph's "* -> 20"

tr = 1 / tf.cost.transition(resistance, "mean", 8)             # conductance = 1 / the mean resistance of the pair
tr = tf.cost.geo_correction(tr, "c")                           # divided by the distance between the cells' centres
print(tr)
```

```text
Transition(500 x 500 cells, 8 directions, symmetric, conductance, 1994004 connections)
```

[`tf.cost.transition`][terraflux.cost.transition] connects every pair of neighbouring cells that both have a value (4, 8
or 16 directions) with a function of the two values, `"mean"` here (a callable is accepted too, below); the `1 /` in
front is the operator's `reciprocal = true`. [`tf.cost.geo_correction`][terraflux.cost.geo_correction] is the operator's
`type = "c"` (`"r"` for random walks, `scale=True` for costs in cells, as in [part 2](../random-walks/)). On a grid in
degrees the distances between the centres are those on the ellipsoid.

The graph numbers the forests with its [[conn.nodes]] node; here they are the forests (8 neighbours, as there) that the
five points of `forests.geojson` fall in, which are the same ones:

```python
forests = tf.load_vector("forests.geojson")
xy = np.c_[forests.geometry.x, forests.geometry.y]            # south, north-east, south-west, north-west, far north-east
patches, n_patches = ndimage.label(np.isin(land.values, [23, 24, 25]), structure=np.ones((3, 3)))
col = np.rint((xy[:, 0] - land.x.values[0]) / 100).astype(int)     # the cell of each point (100 m cells)
row = np.rint((land.y.values[0] - xy[:, 1]) / 100).astype(int)
ids = patches[row, col]
south = patches == ids[0]                                      # the southern forest as a mask
print(n_patches, "forests;", int(south.sum()), "cells in the southern one")

cost = tf.cost.acc_cost(tr, south)                             # origins: coordinates, or a mask of cells not 0
print(round(float(cost.values[np.isfinite(cost.values)].max())), "is the highest accumulated cost")
```

```text
154 forests; 9151 cells in the southern one
512657 is the highest accumulated cost
```

[`tf.cost.acc_cost`][terraflux.cost.acc_cost] gives a DataArray of the accumulated cost, in map units times resistance
(`inf` where no origin can be reached). `tf.plot(cost)` draws it; the isochrones of the figure are the contours of
`cost.values / 1000` at 25, 50, 100, 150, 200, 300 and 400 (matplotlib's `contour`). Origins may also be points: a
coordinate pair, an array or a GeoDataFrame.

The paths and the costs between the five points, with the table of the part (least cost over straight distance):

```python
paths = tf.cost.shortest_path(tr, xy[0], xy[1:], output="lines")    # one origin, four goals: a GeoDataFrame of lines
print((paths.length / 1000).round(1).tolist(), "km")

least = tf.cost.cost_distance(tr, xy) / 1000                   # the least cost between every two points, in thousands
straight = np.hypot(*(xy[:, None] - xy[None]).transpose(2, 0, 1)) / 1000
print(least.round(1))
print((least[0, 1:] / straight[0, 1:]).round(1), "cost per km from the southern forest")
```

```text
[45.4, 25.5, 40.7, 70.9] km
[[  0.  218.9 102.3 192.4 279.5]
 [218.9   0.  230.8  75.2  61.1]
 [102.3 230.8   0.  156.6 287.6]
 [192.4  75.2 156.6   0.  132. ]
 [279.5  61.1 287.6 132.    0. ]]
[7.5 5.3 5.8 6.6] cost per km from the southern forest
```

The paths are 45.4, 25.5, 40.7 and 70.9 km long, in the order of the goals (to the north-eastern forest 45 km, 29 km
straight; to the far north-eastern one 71 km, 43 km straight). The matrix is the graph's `least_costs` table, and the
ratios the "Ratio" column. [`tf.cost.shortest_path`][terraflux.cost.shortest_path] also gives `output="cells"` (the cells
of each path, row-major, origin first), `"transition"` (the share of the paths on each connection, the graph's `map`)
and `"transitions"` (one per goal); among equally cheap paths it returns the one gdistance's Dijkstra does. The lines
write with `tf.write_vector(paths, "paths.gpkg")`.

The corridor of the last section is two accumulated costs added:

```python
north_east = patches == ids[1]
both = cost + tf.cost.acc_cost(tr, north_east)                 # the best route between the forests, through each cell
best = float(both.min())
over = 100 * (both.values / best - 1)                          # % dearer than the least-cost path
print(round(best), {limit: int(((over <= limit) & ~(south | north_east)).sum()) for limit in (2, 5, 10)})
```

```text
202287 {2: 4003, 5: 7133, 10: 14771}
```

The least cost is the 202,287 of the text and the cells within 2, 5 and 10% are its 4,003, 7,133 and 14,771.

#### Costs that depend on the direction

A transition may have a value of its own for each direction (`symmetric=False`), which is what slopes need: the way back
climbs where the way out descended. Library example data, the elevation of the Maungawhau volcano in Auckland (10 m
cells), with Tobler's hiking function (about 6 km/h on a gentle descent, slower uphill and on steep descents):

```python
dem = tf.load_raster(tf.cost.example_data("maungawhau"))
rise = tf.cost.transition(dem, "diff", 8, symmetric=False)    # elevation to - elevation from
slope = tf.cost.geo_correction(rise)                          # rise / distance
speed = slope.map(lambda s: 6 * np.exp(-3.5 * np.abs(s + 0.05)) / 3.6, pairs="all")   # m/s
conductance = tf.cost.geo_correction(speed)                   # 1 / seconds per step
A, B = (2667670, 6479000), (2667800, 6479400)                 # the foot of the volcano, and the other side
print((tf.cost.cost_distance(conductance, [A, B]) / 60).round(1))    # minutes, from the rows to the columns
```

```text
[[0.  7.5]
 [8.1 0. ]]
```

`map(..., pairs="all")` applies the function to every pair of neighbours, also to the flat ones whose rise is 0 (which
had no connection). The cost of a step is the reciprocal of the conductance, here seconds. The two directions differ: 7.5
minutes out, 8.1 back. The accumulated time and the routes:

```python
time_from_a = tf.cost.acc_cost(conductance, A)
there = tf.cost.shortest_path(conductance, A, B, output="lines")
back = tf.cost.shortest_path(conductance, B, A, output="lines")
tf.plot([(time_from_a / 60).rename("minutes from A"), there, back])      # one map, three layers
print(round(float(time_from_a.max()) / 60, 1), round(there.length.iloc[0]), round(back.length.iloc[0]))
```

```text
11.6 487 487
```

![Travel time from A and the routes to B and back](/img/python/cost_hiking.png)

Every cell of the volcano is less than 12 minutes from A; the two routes are equally long (487 m) but take different
lines around the crater.

#### Other options of the transition

- **Directions**: 16 directions add the knight moves (two cells one way, one the other), which make least-cost routes
  less angular; 4 gives staircases.
- **Longitude/latitude grids**: the distances between cells are geodesic, and on a grid spanning 360 degrees the columns
  wrap around the 180th meridian.
- **Any rule**: a callable receives the two cells' values (`x[0]` the first cell, `x[1]` the second) for all connections
  at once; `map`, `*`, `+` and numbers combine transitions; [`tf.cost.sum_reciprocal`][terraflux.cost.sum_reciprocal]
  adds resistances in series, and [`tf.cost.normalize`][terraflux.cost.normalize] gives the random walk's probabilities
  (part 2).
- **Speed**: the graph is never built as a matrix; least-cost searches run directly on the grid, and several sources in
  parallel (4 million cells: a cost surface in 0.6 s).

## Settings that change the answer

- **The resistance**, above all its contrasts (see the [sensitivity analysis](/tutorials/circuit-connectivity/resistance-surfaces/)).
- **Neighbours**: 4 (no diagonals: paths look like staircases and costs are higher), 8 (the usual), 16 (knight's
  moves too: smoother paths, a little cheaper).
- **The transition function**: the mean of the two cells' conductances, or the minimum (a barrier cell blocks the
  connection), or a harmonic or geometric mean.
- **The corridor's threshold**: 2%, 5% or 10% give corridors of very different widths.
- **Points or areas**: from a point, the path starts at that cell; from an area, from its cheapest edge. Use areas
  for reserves.

## Common pitfalls

- **Resistance of 0 or no value.** A cell without a value is not in the graph: a barrier. A resistance of 0 makes
  an infinite conductance; avoid it.
- **Forgetting the geographic correction.** Without it, diagonal steps cost the same as side steps, and costs are
  not in map units.
- **Comparing costs between resistance surfaces.** Costs scale with the resistance; compare paths and rankings,
  not raw costs.
- **Paths at the map's edge.** A path that hugs the edge may want to go around something outside the map. Use a
  study area larger than the region of interest.
- **One path as "the" corridor.** A path is one route; draw the corridor and say how wide it is.

## Going further

- [Part 2: random walks and randomised shortest paths](../random-walks/): from the best route to walkers that do
  not know the way.
- [Costs and corridors](/tutorials/distance-restoration/costs-and-corridors/): what restoring a corridor gains.
- [Least-cost links](/tutorials/habitat-networks/least-cost-links/): least costs in a habitat graph.
- [Circuitscape](/tutorials/circuit-connectivity/circuitscape/): currents instead of a path.
- The operators: [[cost.transition]], [[cost.geo_correction]], [[cost.acc_cost]], [[cost.shortest_path]],
  [[cost.distance]], [[cost.to_map]], [[cost.math]], [[cost.combine]].

## References

- Adriaensen, F., Chardon, J. P., De Blust, G., Swinnen, E., Villalba, S., Gulinck, H., & Matthysen, E. (2003). The application of 'least-cost' modelling as a functional landscape model. *Landscape and Urban Planning*, 64(4), 233–247. https://doi.org/10.1016/S0169-2046(02)00242-6
- Beier, P., Majka, D. R., & Spencer, W. D. (2008). Forks in the road: choices in procedures for designing wildland linkages. *Conservation Biology*, 22(4), 836–851. https://doi.org/10.1111/j.1523-1739.2008.00942.x
- Dijkstra, E. W. (1959). A note on two problems in connexion with graphs. *Numerische Mathematik*, 1(1), 269–271. https://doi.org/10.1007/BF01386390
- Etherington, T. R. (2016). Least-cost modelling and landscape ecology: concepts, applications, and opportunities. *Current Landscape Ecology Reports*, 1(1), 40–53. https://doi.org/10.1007/s40823-016-0006-9
- van Etten, J. (2017). R package gdistance: distances and routes on geographical grids. *Journal of Statistical Software*, 76(13). https://doi.org/10.18637/jss.v076.i13
