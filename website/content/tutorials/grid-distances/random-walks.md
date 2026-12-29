---
title: Random walks and randomised shortest paths
short: Random walks and RSP
description: Model dispersers that know the way less and less well, from the least-cost path to a random walk, with gdistance's passages and commute distances and Saerens' randomised shortest paths, and see with a slider how the parameter theta widens a path into a corridor and a corridor into a cloud.
order: 20
level: advanced
time: 50 min
template: Least costs and random walks
ops: [cost.passage, cost.rsp_distance, cost.commute_distance, cost.transition, cost.geo_correction, cost.distance]
series: Grid distances
part: 2
---

A least-cost path ([part 1](../cost-distance/)) assumes an animal that knows the whole landscape and takes the
single best route. A random walk ([circuit theory](/tutorials/circuit-connectivity/circuit-theory/)) assumes one
that knows nothing and stumbles from cell to cell. Real dispersers are somewhere between: they prefer good routes
without knowing the best one. **Randomised shortest paths** model exactly that range, with one parameter, θ
(theta), that slides from a random walk to the least-cost path. In this part you compute, between the southern
forest and the north-eastern one around Hannover, the passages of a random walk and of randomised shortest paths
at six values of θ, and the commute, randomised and least-cost distances between five forests. At the end you
will know what θ means, how to choose it, and what each kind of distance says.

## The idea

### Random walks: passages and commute distance

A **random walker** on the grid moves from its cell to a neighbour with a probability proportional to the
conductance of the connection: it is more likely to step into forest than into a town, but it never plans. Two
quantities describe its trips between two places, both computed exactly from the transition (van Etten, 2017):

- the **passages** through each cell: the net number of times a walker going from the origin to the goal crosses
  the cell. It is the electric current of circuit theory for 1 A from origin to goal (Doyle & Snell, 1984; McRae
  et al., 2008), and it maps where random dispersers go.
- the **commute distance** between two points: the expected number of steps (weighted by their costs) a walker
  needs to go from one to the other and back. It is the effective resistance times the total conductance of the
  graph (Chandra et al., 1996), so it ranks pairs exactly as circuit theory's isolation by resistance does
  (McRae, 2006).

### Randomised shortest paths

Saerens et al. (2009) defined a family of walks between these extremes. Among all possible paths from the origin
to the goal, a **randomised shortest path** (RSP) walker picks one with a probability that balances two things:
the path's cost, and its likelihood under the random walk. The balance is set by θ:

!!! science "Key idea: theta"
    The probability of a path \(\wp\) from origin to goal is proportional to
    \(\tilde\pi(\wp)\, e^{-\theta\, c(\wp)}\), where \(\tilde\pi(\wp)\) is its probability under the random walk
    and \(c(\wp)\) its total cost.

    - \(\theta \to 0\): the cost is ignored, and the walker is a **random walk**.
    - \(\theta\) large: only the cheapest paths keep any probability, and the walker follows the **least-cost
      path**.
    - In between: walkers prefer cheap paths but spread over several, more the smaller θ.

    θ has units: one over cost. If costs are a hundred times larger (cells of 100 m instead of 1), the same
    behaviour needs a θ a hundred times smaller. Always state the cost units with θ.

Panzacchi et al. (2016) brought RSP into movement ecology: they derived resistances for wild reindeer in Norway
from step selection functions, and showed that the RSP passages at an intermediate θ predicted the reindeer's
movement corridors, and the barriers between them, better than either extreme. Kivimäki et al. (2014) developed
the theory and compared RSP distances with other distances between nodes of a graph.

## When to use it

- **Movement corridors for species with some knowledge of the landscape**: dispersers that avoid the worst land
  but explore; animals moving within a familiar region (Panzacchi et al., 2016).
- **A sensitivity analysis of the movement model itself**: running θ from small to large shows which corridors
  are robust (present at every θ) and which exist only if animals know the best route.
- **Distances between populations**: commute distance (random walk) and RSP distance as alternatives to least
  cost, compared against genetic data.
- **The overlap of routes** between locations from one origin, for spread and dispersal history:
  [[cost.path_inc]] (van Etten & Hijmans, 2010).

## What you need

The resistance, transition and forests of [part 1](../cost-distance/):
[`clc_100m.tif`](/data/tutorials/habitat-networks/connectivity-as-a-graph/clc_100m.tif) and
[`forests.geojson`](/data/tutorials/grid-distances/cost-distance/forests.geojson). The template **Least costs and
random walks** (**Templates > Connectivity**) has the same chain on a landscape drawn by chance, with θ = 0.05 on
costs in cells.

## Build the model

### 1. Two corrections of the transition

From the [[cost.transition]] of part 1 (1 / the mean resistance of each pair of neighbours), make two
corrected transitions with [[cost.geo_correction]], both with `scale = true` so that costs are in cells (a step
through forest costs 1, through arable land 20), which keeps θ readable:

- `type = "c"`, for costs: least costs and RSP.
- `type = "r"`, for random walks: it also corrects for the width of the cells across the connection, as gdistance
  advises for random walks.

### 2. Passages

[[cost.passage]] takes the `transition`, the `origins` and the `goals` (points, or masks: here the southern forest
and the north-eastern one, made as in part 1). Without `theta` it computes the random walk's passages; with
`theta` (0 to 20), the randomised shortest paths' net passages (`total_net = "total"` for the total, both
directions counted).

### 3. Distances between points

[[cost.commute_distance]] (on the `r` transition) and [[cost.rsp_distance]] (on the `c` transition, with a
`theta`) give tables of distances between every pair of points, like [[cost.distance]] for least costs.

```tfgraph
#! caption: Random walks and randomised shortest paths from the southern forest to the north-eastern one, and three distances between five forests.
#! numbered: true
#! highlight: for_costs, for_walks, walk, rsp, commute, rsp_distance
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

[[nodes]]
id = "north_east"
op = "raster.calc"
inputs = { p = "patch.map" }
params = { expression = "coalesce(p == 96, 0)" }

[[nodes]]
id = "transition"
op = "cost.transition"
inputs = { map = "resistance.map" }
params = { function = "mean", directions = 8, reciprocal = true }

[[nodes]]
id = "for_costs"
op = "cost.geo_correction"
inputs = { transition = "transition.transition" }
params = { type = "c", scale = true }
note = "Costs in cells."

[[nodes]]
id = "for_walks"
op = "cost.geo_correction"
inputs = { transition = "transition.transition" }
params = { type = "r", scale = true }
note = "For random walks."

[[nodes]]
id = "walk"
op = "cost.passage"
inputs = { transition = "for_walks.transition", origins = "south.map", goals = "north_east.map" }
note = "A random walk's passages."

[[nodes]]
id = "rsp"
op = "cost.passage"
inputs = { transition = "for_costs.transition", origins = "south.map", goals = "north_east.map" }
params = { theta = 0.001 }
note = "Randomised shortest paths."

[[nodes]]
id = "forests"
op = "vector.read"
params = { path = "forests.geojson" }

[[nodes]]
id = "commute"
op = "cost.commute_distance"
inputs = { transition = "for_walks.transition", points = "forests.vector" }

[[nodes]]
id = "rsp_distance"
op = "cost.rsp_distance"
inputs = { transition = "for_costs.transition", from = "forests.vector" }
params = { theta = 0.001 }
```

Running several values of θ means several [[cost.passage]] nodes (or a loop, see
[loops](/tutorials/building-models/loops/)). Each took about a second here; a whole grid of 250,000 cells is
solved at once.

## Read the results

### From a random walk to the least-cost path

Move the slider: the first frame is the random walk, the others RSP with θ growing from 0.00001 to 0.01 (costs in
cells). Passages are on a logarithmic scale from 0.001 to 1, over the land cover (pale); the two forests are
green.

```tfslider
label: Movement model
caption: "The passages of walkers from the southern forest to the north-eastern one. The random walk spreads over the whole landscape; small θ give a broad band; as θ grows the band narrows to the least-cost corridor of part 1, north through the centre-west then east past the lake."
frames:
  - { value: "Random walk", src: /img/tutorials/grid-distances/random-walks/walk.png, stats: { "θ": "0 (random walk)", "Peak passage outside the forests": "0.03", "Cells with passage ≥ 0.01": "1,701" } }
  - { value: "θ = 0.00001", src: /img/tutorials/grid-distances/random-walks/rsp_0.png, stats: { "θ": "0.00001", "Peak passage outside the forests": "0.05", "Cells with passage ≥ 0.01": "5,166", "Expected cost (RSP)": "6,957" } }
  - { value: "θ = 0.0001", src: /img/tutorials/grid-distances/random-walks/rsp_1.png, stats: { "θ": "0.0001", "Peak passage outside the forests": "0.07", "Cells with passage ≥ 0.01": "8,832", "Expected cost (RSP)": "5,856" } }
  - { value: "θ = 0.0003", src: /img/tutorials/grid-distances/random-walks/rsp_2.png, stats: { "θ": "0.0003", "Peak passage outside the forests": "0.12", "Cells with passage ≥ 0.01": "8,891", "Expected cost (RSP)": "5,225" } }
  - { value: "θ = 0.001", src: /img/tutorials/grid-distances/random-walks/rsp_3.png, stats: { "θ": "0.001", "Peak passage outside the forests": "0.28", "Cells with passage ≥ 0.01": "5,641", "Expected cost (RSP)": "4,179" } }
  - { value: "θ = 0.003", src: /img/tutorials/grid-distances/random-walks/rsp_4.png, stats: { "θ": "0.003", "Peak passage outside the forests": "0.52", "Cells with passage ≥ 0.01": "4,111", "Expected cost (RSP)": "3,529" } }
  - { value: "θ = 0.01", src: /img/tutorials/grid-distances/random-walks/rsp_5.png, stats: { "θ": "0.01", "Peak passage outside the forests": "0.72", "Cells with passage ≥ 0.01": "3,302", "Expected cost (RSP)": "3,126" } }
```

![The colour scale of the passages](/img/tutorials/grid-distances/random-walks/passage-scale.png "The scale of every frame: net passages of a walker through the cell, logarithmic.")

What the slider shows:

- **The random walk goes everywhere.** Its passages cover the whole landscape thinly: no cell outside the forests
  sees more than 3% of the walkers, and the brightest channels are the woods and pastures that conduct best,
  wherever they are. Up to the connection scheme, it is Circuitscape's current between the two forests
  ([Circuitscape](/tutorials/circuit-connectivity/circuitscape/)).
- **Small θ draws a broad band.** At θ = 0.0001 the walkers keep to the half of the landscape between the forests,
  in a band some 15 km wide, with denser channels inside it.
- **Large θ draws the corridor.** From θ = 0.001 the band narrows; at θ = 0.01, 72% of the walkers pass through
  the busiest cell, and the passages trace the least-cost corridor of [part 1](../cost-distance/).
- **The robust corridor.** The channel north through the centre-west and east past the lake is bright at every θ
  from 0.0001 up: the strongest evidence for a corridor is that it survives the choice of the movement model.

The count of cells with passage of at least 0.01 first grows (walkers concentrate from everywhere into the band)
then shrinks (the band narrows to a corridor); the peak passage only grows.

### Distances: random walk, RSP and least cost

```tfchart
type: line
data: /data/tutorials/grid-distances/random-walks/rsp-distance.csv
x: theta
y: [rsp, least_cost]
labels: { rsp: "RSP expected cost", least_cost: "Least cost" }
colors: { rsp: "#e8901f", least_cost: "#3b8a5a" }
xlabel: "θ (per unit of cost, costs in cells)"
ylabel: Cost (cells of forest)
height: 280
caption: "The expected cost of an RSP walk from the southern forest's point to the north-eastern one's (cost.rsp_distance), against θ, with the least cost (cost.distance). As θ grows the expected cost falls towards the least cost: walkers waste less on detours."
```

At θ = 0.00001 an RSP walker spends on average 6,957 (cells of forest) to go from the southern forest to the
north-eastern one, three times the least cost (2,189); at θ = 0.01, 3,126, still 43% above it. The expected cost
is the price of not knowing the way, and it falls as walkers know more.

Between the five forests, the three distances rank the ten pairs almost alike: the rank correlation of least
costs with commute distances is 0.95, with RSP distances (θ = 0.0001 or 0.003) 0.98. The pairs are far enough
apart, and the landscape's main corridors clear enough, that the models agree on *which* forests are isolated;
they disagree on *how* walkers get between them. That is the general lesson: distances are robust to the movement
model, maps of movement much less.

| Pair of forests | Least cost (cells) | Commute distance (millions) |
|---|---|---|
| North-east – Far north-east | 611 | 1.64 |
| North-east – North-west | 752 | 2.21 |
| South – South-west | 1,023 | 1.78 |
| North-west – Far north-east | 1,320 | 2.72 |
| South-west – North-west | 1,566 | 2.79 |
| South – North-west | 1,924 | 2.68 |
| South – North-east | 2,189 | 3.01 |
| North-east – South-west | 2,308 | 3.41 |
| South – Far north-east | 2,795 | 3.53 |
| South-west – Far north-east | 2,876 | 3.94 |

The commute distance is large (a walker going from one forest to another and back takes millions of cost units
of wandering) and compressed: the closest pair is at 42% of the farthest, against 21% for least costs.
Random walkers waste so much on wandering that distance matters relatively less to them.

!!! paper "In the literature"
    Report the resistance, the transition and its correction, the origins and goals, and θ **with its cost
    units**; better, show results at several θ, as above. Panzacchi et al. (2016) chose θ by fitting it to
    observed movements; without movement data, present a range. van Etten (2017) documents the gdistance
    functions these operators reproduce.

### In QGIS

In the [QGIS plugin](/app/qgis-plugin/), the resistance and the two forests as in [part 1](../cost-distance/):

```tfqgisrun
tool: raster_reclassify
id: resistance
with:
  map: clc_100m.tif
  rules: "23 24 25 -> 1\n29 -> 2\n21 26 27 32 35 36 -> 5\n18 20 -> 10\n12 -> 20\n10 11 -> 30\n7 8 9 -> 50\n1 2 3 4 5 6 40 41 -> 100\n* -> 20"
```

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

The random walk. The tool makes the transition and its correction itself: `r` for a random walk, `c` when there is a theta.
**Costs in cells** is the `scale` of the corrections:

```tfqgisrun
tool: random_walk_passages
id: walk
with:
  resistance: "@resistance.map"
  origins: "@south.map"
  goals: "@north_east.map"
  scale: true
```

Randomised shortest paths are the same tool with a **Preference for cheap routes (theta)**:

```tfqgisrun
tool: random_walk_passages
id: rsp
with:
  resistance: "@resistance.map"
  origins: "@south.map"
  goals: "@north_east.map"
  theta: 0.001
  scale: true
```

![The passages of randomised shortest paths, in QGIS](/img/tutorials/grid-distances/random-walks/qgis-rsp.png "The passages with θ = 0.001, from the southern forest to the north-eastern one, in QGIS.")

The cells outside the forests with a passage of at least 0.01:

```tfqgisrun
tool: raster_calc
id: channel
with:
  a: "@rsp.map"
  b: "@south.map"
  c: "@north_east.map"
  expression: "a >= 0.01 and b + c == 0"
expect:
  map: |
    value,cells
    1,5641
```

5,641, as in the slider. For its other frames, **Run as Batch Process** with a theta in each row. The two distances between
the five points:

```tfqgisrun
tool: commute_distances
id: commute
with:
  resistance: "@resistance.map"
  points: forests.geojson
  scale: true
expect:
  table: |
    point,point_2,point_3,point_4,point_5
    1,3013754,1778933,2683466,3532454
```

```tfqgisrun
tool: randomised_path_distances
id: rsp_distance
with:
  resistance: "@resistance.map"
  from: forests.geojson
  theta: 0.001
  scale: true
expect:
  table: |
    point,point_2,point_3,point_4,point_5
    1,4179,1919,3632,5891
```

Without **Costs in cells** the costs are in metres, and the same walk needs a theta 100 times smaller (the cells have 100 m).

### In Python

The same walks are in `tf.cost`: [`tf.cost.passage`][terraflux.cost.passage] ([[cost.passage]]),
[`tf.cost.rsp_distance`][terraflux.cost.rsp_distance], [`tf.cost.commute_distance`][terraflux.cost.commute_distance]
and [`tf.cost.cost_distance`][terraflux.cost.cost_distance], on the data of part 1 (`clc_100m.tif` and
`forests.geojson`, in the folder of the part's downloads). The two transitions are the graph's two corrections of one
transition, with `scale=True` (costs in cells):

```python
import numpy as np
from scipy import ndimage
import terraflux as tf

land = tf.load_raster("clc_100m.tif")
classes = {23: 1, 24: 1, 25: 1, 29: 2, 21: 5, 26: 5, 27: 5, 32: 5, 35: 5, 36: 5, 18: 10, 20: 10, 12: 20,
           10: 30, 11: 30, 7: 50, 8: 50, 9: 50, 1: 100, 2: 100, 3: 100, 4: 100, 5: 100, 6: 100, 40: 100, 41: 100}
resistance = tf.reclassify(land, classes, others=20)
base = 1 / tf.cost.transition(resistance, "mean", 8)
for_costs = tf.cost.geo_correction(base, "c", scale=True)      # for least costs and RSP
for_walks = tf.cost.geo_correction(base, "r", scale=True)      # for random walks: also the width across the connection

forests = tf.load_vector("forests.geojson")
xy = np.c_[forests.geometry.x, forests.geometry.y]
patches, _ = ndimage.label(np.isin(land.values, [23, 24, 25]), structure=np.ones((3, 3)))
col = np.rint((xy[:, 0] - land.x.values[0]) / 100).astype(int)
row = np.rint((land.y.values[0] - xy[:, 1]) / 100).astype(int)
ids = patches[row, col]
south, north_east = patches == ids[0], patches == ids[1]       # the two forests as masks, as in part 1
outside = ~(south | north_east)

def summary(p):
    """The slider's numbers: the peak passage outside the forests and the cells with passage >= 0.01."""
    v = p.values
    return round(float(np.nanmax(v[outside])), 2), int(((v >= 0.01) & outside).sum())

walk = tf.cost.passage(for_walks, south, north_east)           # no theta: the random walk
print("random walk", summary(walk))
for theta in (0.00001, 0.0001, 0.0003, 0.001, 0.003, 0.01):
    rsp = tf.cost.passage(for_costs, south, north_east, theta=theta)     # theta: 0 to 20, per cell of cost
    expected = tf.cost.rsp_distance(for_costs, xy[:1], xy[1:2], theta=theta)[0, 0]
    print(theta, summary(rsp), round(float(expected), 1))
```

```text
random walk (0.03, 1701)
1e-05 (0.05, 5166) 6957.0
0.0001 (0.07, 8832) 5855.5
0.0003 (0.12, 8891) 5224.5
0.001 (0.28, 5641) 4179.1
0.003 (0.52, 4111) 3528.7
0.01 (0.72, 3302) 3125.7
```

These are the numbers of the slider's frames (the peak and the count of cells; the expected cost is that of the RSP
distance table below). Origins and goals are masks here, or points; with `theta` the passages are those of the randomised
shortest paths, `None` (or leaving it out) gives the random walk, and the options of [[cost.passage]] are
`total_net="total"` (both directions counted), `output="transition"` (the passages per connection) and, without theta,
`gdistance_compat=False` (the exact currents).

The three distances between the five forests:

```python
least = tf.cost.cost_distance(for_costs, xy)                    # least costs, in cells of forest
commute = tf.cost.commute_distance(for_walks, xy)               # needs a symmetric transition
rsp_d = tf.cost.rsp_distance(for_costs, xy, xy, theta=0.0001)   # matrices: from the rows to the columns
print(least.round(0))
print((commute / 1e6).round(2))

rank = lambda a: a.argsort().argsort()
pairs = np.triu_indices(len(xy), 1)
print([round(float(np.corrcoef(rank(least[pairs]), rank(m[pairs]))[0, 1]), 2) for m in (commute, rsp_d)])
print(round(commute[pairs].min() / commute[pairs].max(), 2), round(least[pairs].min() / least[pairs].max(), 2))
```

```text
[[   0. 2189. 1023. 1924. 2795.]
 [2189.    0. 2308.  752.  611.]
 [1023. 2308.    0. 1566. 2876.]
 [1924.  752. 1566.    0. 1320.]
 [2795.  611. 2876. 1320.    0.]]
[[0.   3.01 1.78 2.68 3.53]
 [3.01 0.   3.41 2.21 1.64]
 [1.78 3.41 0.   2.79 3.94]
 [2.68 2.21 2.79 0.   2.72]
 [3.53 1.64 3.94 2.72 0.  ]]
[0.95, 0.98]
0.42 0.21
```

The matrices are the part's table, with the commute distances in millions; the rank correlations of the least costs with
the commute distance and with the RSP distance (0.003 gives 0.98 too) are the 0.95 and 0.98 of the text, and the closest
pair is at 42% of the farthest for commute distances against 21% for least costs. `method=2` in `rsp_distance` weights
the steps by `P ** theta` instead of `exp(-theta * cost) * P`, and `total_net="total"` counts every passage instead of
the net ones.

#### Walks on a transition of another kind

Nothing above needs the landscape of the part: a transition from any rule can be walked. On the volcano of part 1 (the
direction-dependent walking speed of Tobler's function, costs in seconds, so theta is per second), the passages of the
walk from A to B at four values of theta, as the share of cells with a passage above 0.01:

```python
dem = tf.load_raster(tf.cost.example_data("maungawhau"))
slope = tf.cost.geo_correction(tf.cost.transition(dem, "diff", 8, symmetric=False))
speed = slope.map(lambda s: 6 * np.exp(-3.5 * np.abs(s + 0.05)) / 3.6, pairs="all")
conductance = tf.cost.geo_correction(speed)                    # 1 / seconds per step
A, B = (2667670, 6479000), (2667800, 6479400)
passages = {theta: tf.cost.passage(conductance, A, B, theta=theta) for theta in (0, 0.001, 0.01, 1)}
print({theta: round(float((p > 0.01).mean()), 3) for theta, p in passages.items()})
print(tf.cost.rsp_distance(conductance, [A], [B], theta=0.1).round(0))
symmetric = tf.cost.geo_correction(1 / tf.cost.transition(dem, "mean", 8))
print(tf.cost.commute_distance(symmetric, [A, B]).round(0))
```

```text
{0: 0.917, 0.001: 0.18, 0.01: 0.118, 1: 0.019}
[[534.]]
[[    0. 35013.]
 [35013.     0.]]
```

![Passages of the walk from A to B for four values of theta](/img/python/cost_theta.png)

The random walk (theta = 0) passes through 92% of the volcano's cells with more than 0.01; with theta = 0.001 (per second
of walking) 18%, and with 1 it keeps to a narrow band (2%) along the least-cost route. The randomised walk takes 534 s on
average, 83 s more than the least-cost route (451 s). The commute distance, for symmetric transitions only, is the
effective resistance of the circuit view times the sum of all conductances.

#### The overlap of routes from a common origin

[[cost.path_inc]] has its own function, [`tf.cost.path_inc`][terraflux.cost.path_inc]: if populations spread from one
origin, two whose routes share much of the way should be closer genetically than two whose routes split early. The
example data hold the genetic distances between 23 European populations of the Y-chromosome haplogroup R1b1b2 and their
locations, and a map of Europe (land = 1, 1/3 degree cells):

```python
europe = tf.load_raster(tf.cost.example_data("europe"))
pops = tf.load_table(tf.cost.example_data("pop_coord"))
genetic = tf.load_table(tf.cost.example_data("gen_dist")).set_index("population")
walk_europe = tf.cost.geo_correction(tf.cost.transition(europe, "mean", 16), "r", scale=True)

pop_xy = pops[["x", "y"]].to_numpy()
routes = tf.cost.path_inc(walk_europe, (37.0, 39.0), pop_xy)    # from Anatolia
pairs = np.triu_indices(len(pops), 1)
g = genetic.loc[pops["population"], pops["population"]].to_numpy()[pairs]
print({name: round(float(np.corrcoef(m[pairs], g)[0, 1]), 2) for name, m in routes.items()})
```

```text
{'overlap': -0.73, 'nonoverlap': 0.56}
```

`path_inc` computes, for every population, the flow of a random walk from the origin to it on every connection, then for
every pair the flow the two routes share (`overlap`) and the flow they do not (`nonoverlap`), each connection weighted by
its cost. The more two routes overlap, the smaller the genetic distance (a correlation of -0.73). For comparison, least
costs and commute distances over the same map:

```python
coast = tf.cost.geo_correction(tf.cost.transition(europe, "mean", 16), "c")
least_cost = tf.cost.cost_distance(coast, pop_xy)
commute_eu = tf.cost.commute_distance(walk_europe, pop_xy)
print(round(float(np.corrcoef(least_cost[pairs], g)[0, 1]), 2),
      round(float(np.corrcoef(commute_eu[pairs], g)[0, 1]), 2))
```

```text
0.59 -0.03
```

![Genetic distance against route overlap and least-cost distance](/img/python/cost_europe.png)

Least-cost distances over land explain less (0.59) and commute distances, which ignore the direction of spread, nothing
(-0.03). Correlations between the pairs of one set of points are not independent: test them with a Mantel test
(permuting the populations) before drawing conclusions. `path_inc(..., weight=...)` takes another transition or a list
of them as the weight of the connections; [`tf.cost.barriers`][terraflux.cost.barriers]`(r, breaks=[...])` marks the
connections that cross given values (without breaks, the boundaries between categories) and
[`tf.cost.areas`][terraflux.cost.areas]`(r)` those inside each category, to ask how much of the routes' overlap happens
across a barrier or in an area. On a longitude/latitude grid, random walks need `geo_correction(tr, "r")`, which also
shrinks the north-south connections towards the poles; linear systems are factorised with a nested-dissection sparse
Cholesky (4 million cells: a random-walk passage map in 4.5 s).

## Settings that change the answer

- **θ**, as above, relative to the cost units. Rescale the costs (`scale`) and θ changes meaning.
- **The correction**: `c` for costs and RSP, `r` for random walks; using `c` for a random walk changes the
  passages at the cells' edges.
- **`total_net`**: net passages (the default) count a back-and-forth as nothing; total passages count both
  crossings, and are larger where walkers hesitate.
- **`gdistance_compat`** (random walks): gdistance's convention for the grounded cell (the default) or the exact
  currents (`false`); the difference is visible only next to the goal.
- **The resistance**, as for every model of the series.

## Common pitfalls

- **θ copied from another study.** θ depends on the cost units and on the resistance's scale. A θ of 0.05 from
  the template (costs in cells of a 100 × 100 grid) means something else on another map.
- **Too large θ.** Above some value the walkers all take the least-cost path and nothing more is learned; θ is
  limited to 20, and useful values are usually far smaller.
- **Passages read as probabilities of use.** They are net crossings per walker from origin to goal; a cell with
  passage 0.3 is crossed (net) by three walkers in ten.
- **Random walks on uncorrected transitions.** Without the geographic correction, diagonal steps are as likely as
  side steps, and the walk drifts diagonally.

## Going further

- [Part 1: cost distance, paths and corridors](../cost-distance/).
- [Circuit theory](/tutorials/circuit-connectivity/circuit-theory/): the random walk as electric current.
- [Habitat networks](/tutorials/habitat-networks/least-cost-links/): habitat graphs with least-cost and
  commute-time distances (`distance = "commute-time"`), and [[conn.graph_from_samc]] for settling probabilities of
  absorbing random walks.
- The operators: [[cost.passage]], [[cost.rsp_distance]], [[cost.commute_distance]], [[cost.path_inc]],
  [[cost.normalize]], [[cost.barriers]], [[cost.areas]], [[cost.mahal]].

## References

- Chandra, A. K., Raghavan, P., Ruzzo, W. L., Smolensky, R., & Tiwari, P. (1996). The electrical resistance of a graph captures its commute and cover times. *Computational Complexity*, 6(4), 312–340. https://doi.org/10.1007/BF01270385
- Doyle, P. G., & Snell, J. L. (1984). *Random walks and electric networks*. Mathematical Association of America. https://doi.org/10.5948/UPO9781614440222
- Kivimäki, I., Shimbo, M., & Saerens, M. (2014). Developments in the theory of randomized shortest paths with a comparison of graph node distances. *Physica A: Statistical Mechanics and its Applications*, 393, 600–616. https://doi.org/10.1016/j.physa.2013.09.016
- McRae, B. H. (2006). Isolation by resistance. *Evolution*, 60(8), 1551–1561. https://doi.org/10.1111/j.0014-3820.2006.tb00500.x
- McRae, B. H., Dickson, B. G., Keitt, T. H., & Shah, V. B. (2008). Using circuit theory to model connectivity in ecology, evolution, and conservation. *Ecology*, 89(10), 2712–2724. https://doi.org/10.1890/07-1861.1
- Panzacchi, M., Van Moorter, B., Strand, O., Saerens, M., Kivimäki, I., St. Clair, C. C., Herfindal, I., & Boitani, L. (2016). Predicting the continuum between corridors and barriers to animal movements using Step Selection Functions and Randomized Shortest Paths. *Journal of Animal Ecology*, 85(1), 32–42. https://doi.org/10.1111/1365-2656.12386
- Saerens, M., Achbany, Y., Fouss, F., & Yen, L. (2009). Randomized shortest-path problems: two related models. *Neural Computation*, 21(8), 2363–2404. https://doi.org/10.1162/neco.2009.11-07-643
- van Etten, J. (2017). R package gdistance: distances and routes on geographical grids. *Journal of Statistical Software*, 76(13). https://doi.org/10.18637/jss.v076.i13
- van Etten, J., & Hijmans, R. J. (2010). A geospatial modelling approach integrating archaeobotany and genetics to trace the origin and dispersal of domesticated plants. *PLoS ONE*, 5(8), e12060. https://doi.org/10.1371/journal.pone.0012060
