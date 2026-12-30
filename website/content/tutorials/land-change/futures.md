---
title: "FUTURES: urban growth as patches"
short: FUTURES
description: Simulate the growth of built land with FUTURES, from a development pressure, a potential per subregion and a library of observed patch sizes, calibrate the compactness of its patches and see how the incentive power moves growth between infill and sprawl.
order: 620
level: advanced
time: 60 min
ops: [futures.devpressure, futures.patch_library, futures.calibrate, futures.simulation, validate.futures, glm.fit, raster.calc]
series: Other land change models
part: 3
---

Towns and suburbs grow in patches: a housing estate, a shopping centre, a row of houses along a new road. Their
growth is driven by what is already built nearby, it varies from one county to the next, and its patches have
sizes and shapes that differ from region to region. **FUTURES** was built to simulate exactly this. In this part
you will fit its three pieces on the Plum Island Ecosystems between 1985 and 1991 (a development pressure, a
potential in each of two subregions, a library of the sizes of the patches developed), calibrate the compactness
of its patches, simulate the eight years from 1991 to 1999, compare them with the map of 1999, and move the setting
that decides between infill and sprawl. At the end you will know when FUTURES is the right model for a question
about urban growth and how to read what it gives.

## The idea

### Where it comes from

FUTURES (FUTure Urban-Regional Environment Simulation) was developed by Meentemeyer et al. (2013) at North
Carolina State University to project the urbanisation of the fast-growing region around Charlotte, North
Carolina, and its consequences for forests and farmland. Its authors wanted three things models of the time did
not combine: a demand for developed land that comes from the population of each county, a probability of
development that differs between counties, and patches of development whose sizes and shapes are learned from the
patches that really appeared. It has since been rewritten as the open-source GRASS GIS modules `r.futures`
(Petrasova et al., 2016) and used, for example, to compare conservation strategies under urban growth (Dorning
et al., 2015). Terraflux runs `r.futures`'s algorithms through the terraflux-py library.

FUTURES models one transition, from undeveloped to developed, in three submodels:

- **DEMAND**: how many cells each subregion (a county, a municipality) develops each year;
- **POTENTIAL**: the probability that each undeveloped cell is developed, from a regression per subregion;
- **PGA** (patch-growing algorithm): where the demand goes, as patches grown from seeds drawn on the potential.

### The development pressure

The best predictor of development is development nearby. FUTURES measures it as a **development pressure**: for
every cell, a sum over the developed cells around it, weighted by their distance.

!!! science "Key idea: development pressure"
    With the gravity method,

    \[ DP(i) = \sum_{j \in W(i)} \frac{s}{d_{ij}^{\gamma}} \]

    over the developed cells \(j\) within a circle \(W(i)\) of radius `size` cells around cell \(i\), \(d_{ij}\)
    their distance in cells, \(\gamma\) the decay (1.5 here) and \(s\) a scaling factor (1). A cell surrounded by
    development close by has a high pressure; an isolated one, none. As cells are developed during the
    simulation, the pressure around them is updated: development attracts development.

![The development pressure of Plum Island in 1985](/img/tutorials/land-change/futures/pressure.png "The development pressure of 1985 (futures.devpressure, radius 10 cells, gravity, gamma 1.5): highest inside and around the towns of the south-west.")

### The potential

The probability that an undeveloped cell becomes developed is a logistic function of the pressure and other
drivers, with coefficients that may differ between subregions:

!!! science "Key idea: the potential of a cell"
    \[ P(i) = \frac{1}{1 + e^{-(\beta_{0,r} + \beta_{DP,r}\, DP(i) + \sum_k \beta_{k,r}\, x_k(i))}} \]

    where \(r\) is the subregion of cell \(i\), \(x_k\) its drivers (slope, elevation...) and the \(\beta\)s are
    fitted on the cells that were undeveloped at the start of the calibration period: 1 if they were developed by
    its end, 0 if not. `r.futures.potential` fits a mixed-effects regression with an intercept per subregion; here,
    for simplicity, a separate logistic regression per subregion ([[glm.fit]]).

### The patch-growing algorithm

Every year, each subregion must develop its demand. The PGA draws a **seed** among the undeveloped cells in
proportion to their potential; a seed is accepted with a probability equal to its potential; from it, a patch
grows to a size drawn from the **patch library** (the sizes of the patches developed in the calibration period),
adding cells next to the patch with a preference for compact shapes set by the **compactness** (an exponent of the
distance to the seed, drawn around `compactness_mean` within `compactness_range`). The pressure is updated around
every new cell, and the next seed is drawn. The **incentive power** raises the potential to a power before the
seeds are drawn: above 1 it favours the cells of highest potential, mostly near existing development (**infill**);
below 1 it flattens the differences and lets development jump into the countryside (**sprawl**).

## When to use it

FUTURES suits questions about **urban and suburban growth**: how much farmland or forest a region loses to
development, where, and in what patches; how planning policies (infill, zoning, protected land) change it; how
population scenarios translate into land. Its strengths are the demand by subregion, the pressure that makes
growth self-reinforcing, and patches whose sizes come from data.

It is not a model of several land uses competing (CLUE-S, [PLUS](/tutorials/land-change/plus-cars/)), nor of
forest transitions (Dinamica EGO): it knows developed and undeveloped only. [Choosing a land change
model](/tutorials/land-change/choosing-a-model/) compares the families.

## What you need

- **Maps of developed land** (1 developed, 0 not, no value outside the study area) at two dates at least: here
  the built class (2) of Plum Island's land use maps of 1985, 1991 and 1999, made with [[raster.calc]] (`lu == 2`).
- **Drivers** of the potential (here `slope` and `elevation` of `pie_drivers.tif`).
- **Subregions**: a map of ids (counties). Plum Island has no counties in its data, so the map is cut into a
  western (1) and an eastern half (2) to show how subregions work.
- **A demand** per subregion and year: here the yearly trend of 1985-1991 (281 cells in the west, 257 in the
  east), kept for 1992-1999.

![The two subregions](/img/tutorials/land-change/futures/subregions.png "The two subregions used here in the place of counties: the west (1) and the east (2) of the study area.")

## Build the model

### Step 1: the pressure, the potential and the patch library

```tfgraph
#! caption: The pieces of FUTURES fitted on 1985-1991 (the west's potential shown; the east's is the same with c != 2). Developed land at both dates (nodes 5, 6), the pressure of 1985 (7) added to the drivers (8), the cells undeveloped in 1985 of the west with their state of 1991 (9), the potential (10) and the library of patch sizes (11).
#! numbered: true
#! highlight: pressure, potential_west, library
#! params: false
format = "terraflux/1"

[[nodes]]
id = "lu1985"
op = "raster.read"
params = { path = "pie_landuse.tif", band = "1985" }

[[nodes]]
id = "lu1991"
op = "raster.read"
params = { path = "pie_landuse.tif", band = "1991" }

[[nodes]]
id = "drivers"
op = "raster.read"
params = { path = "pie_drivers.tif" }

[[nodes]]
id = "counties"
op = "raster.read"
params = { path = "subregions.tif" }

[[nodes]]
id = "dev1985"
op = "raster.calc"
inputs = { lu = "lu1985.raster" }
params = { expression = "lu == 2" }

[[nodes]]
id = "dev1991"
op = "raster.calc"
inputs = { lu = "lu1991.raster" }
params = { expression = "lu == 2" }

[[nodes]]
id = "pressure"
op = "futures.devpressure"
inputs = { developed = "dev1985.map" }
params = { size = 10, method = "gravity", gamma = 1.5, scaling_factor = 1.0 }

[[nodes]]
id = "predictors"
op = "stack.set"
inputs = { stack = "drivers.raster", map = "pressure.map" }
params = { name = "devpressure" }

[[nodes]]
id = "new_west"
op = "raster.calc"
inputs = { a = "dev1985.map", b = "dev1991.map", c = "counties.raster" }
params = { expression = "None if a == 1 or c != 1 else b" }

[[nodes]]
id = "potential_west"
op = "glm.fit"
inputs = { landscape = "new_west.map", drivers = "predictors.stack" }
params = { formulas = { 1 = ["devpressure", "slope", "elevation"] } }

[[nodes]]
id = "library"
op = "futures.patch_library"
inputs = { start = "dev1985.map", end = "dev1991.map", subregions = "counties.raster" }
params = { per_subregion = true }
```

<div class="steps" markdown>

1. **The maps** (nodes 1 to 4): the land use of 1985 and 1991, the drivers and the subregions.
2. **Developed or not** (nodes 5 and 6): [[raster.calc]] with `lu == 2` gives 1 for built land, 0 for the rest, and
   no value outside the study area.
3. **The pressure** (node 7, [[futures.devpressure]]): `size` is the radius of the window in cells (10, about
   1 km), `method` the decay (`gravity`, `occurrence` or `kernel`), `gamma` and `scaling_factor` as in the formula.
4. **The predictors** (node 8, [[stack.set]]): the pressure added to the drivers' stack under the name
   `devpressure`, so that the regression can use it.
5. **What to explain** (node 9): only the cells of the west that were undeveloped in 1985, with their state in 1991
   (1 developed since, 0 still undeveloped); the others get no value and are left out of the fit.
6. **The potential** (node 10, [[glm.fit]]): a logistic regression of that map on `devpressure`, `slope` and
   `elevation`. The east has its own (`new_east`, `potential_east`).
7. **The library** (node 11, [[futures.patch_library]]): the patches developed between the two maps (groups of
   new cells joined by their four neighbours), their sizes in cells, one list per subregion with
   `per_subregion = true`.

</div>

The fitted coefficients:

| Subregion | Intercept | Pressure | Slope | Elevation |
|---|---:|---:|---:|---:|
| West | −3.235 | 0.066 | −0.035 | 0.0003 |
| East | −4.223 | 0.132 | −0.029 | 0.0043 |

In both halves the pressure raises the potential and the slope lowers it, but the east responds twice as strongly
to the pressure: its development clings more closely to existing development. This is why subregions matter.

```tfchart
type: bar
data: /data/tutorials/land-change/futures/patch_sizes.csv
x: size
y: [patches]
colors: { patches: "#b4508a" }
xlabel: Patch size (cells of about 100 m)
ylabel: Patches developed 1985-1991
height: 280
caption: The patch library of Plum Island: 1,139 patches developed between 1985 and 1991, nearly half of them a single cell, a few of more than 30 cells (mean 2.9, largest 44).
```

### Step 2: calibrate the compactness

The library gives the sizes; the shape is set by the compactness. [[futures.calibrate]] (`r.futures.calib`)
simulates the calibration period with every combination of `compactness_means`, `compactness_ranges` and
`discount_factors`, `repeat` times each, and compares the simulated patches with the observed ones: the histograms
of their areas and of their compactness (perimeter / (2√(π area))), by a chi-square distance. It ranks the
combinations by the mean of the two errors. Tried here: means 0.1, 0.3, 0.5, 0.7 and 0.9, ranges 0.05 and 0.3,
four repeats each:

| Compactness mean | Range | Area error | Compactness error | Combined |
|---:|---:|---:|---:|---:|
| 0.7 | 0.3 | 0.809 | 0.498 | **0.654** |
| 0.3 | 0.3 | 0.662 | 0.721 | 0.692 |
| 0.9 | 0.05 | 0.695 | 0.836 | 0.765 |
| 0.9 | 0.3 | 0.677 | 0.855 | 0.766 |
| 0.5 | 0.05 | 0.812 | 0.744 | 0.778 |

(the errors are relative to the largest of each; the full table is
[calibration.csv](/data/tutorials/land-change/futures/calibration.csv)). The best, a mean of 0.7 and a range of
0.3, is used below. The ranking is not sharp: with four repeats, the first two are close. More repeats narrow it.

### Step 3: simulate 1991 to 1999

```tfgraph
#! caption: The simulation from 1991: developed land (node 5) and its pressure (6) start FUTURES (7), which reads the drivers and the subregions and grows the demand of each subregion for eight years. The potential, the demand and the patch library are its settings (shortened here; the full model is in simulation.toml).
#! numbered: true
#! highlight: futures
#! params: false
format = "terraflux/1"

[[nodes]]
id = "land"
op = "raster.read"
params = { path = "pie_landuse.tif", band = "1991" }

[[nodes]]
id = "end"
op = "raster.read"
params = { path = "pie_landuse.tif", band = "1999" }

[[nodes]]
id = "drivers"
op = "raster.read"
params = { path = "pie_drivers.tif" }

[[nodes]]
id = "counties"
op = "raster.read"
params = { path = "subregions.tif" }

[[nodes]]
id = "developed"
op = "raster.calc"
inputs = { lu = "land.raster" }
params = { expression = "lu == 2" }

[[nodes]]
id = "pressure"
op = "futures.devpressure"
inputs = { developed = "developed.map" }
params = { size = 10, method = "gravity", gamma = 1.5, scaling_factor = 1.0 }

[[nodes]]
id = "futures"
op = "futures.simulation"
inputs = { landscape = "developed.map", pressure = "pressure.map", drivers = "drivers.raster", subregions = "counties.raster", seed = 1 }
params = { potential = { ids = [1, 2], intercept = [-3.234651, -4.223066], devpressure = [0.06569, 0.132427], predictors = ["slope", "elevation"], coefficients = [[-0.035282, 0.000257], [-0.028677, 0.004273]] }, demand = { subregions = [1, 2], rows = [[281, 257], [281, 257], [281, 257], [281, 257], [281, 257], [281, 257], [281, 257], [281, 257]], years = [1992, 1993, 1994, 1995, 1996, 1997, 1998, 1999] }, patch_sizes = { ids = [1, 2], lists = [[1, 1, 1, 2, 3, 5, 9], [1, 1, 2, 2, 4, 7, 12]] }, neighborhood = 10, approach = "gravity", gamma = 1.5, scaling_factor = 1.0, discount_factor = 1.0, compactness_mean = 0.7, compactness_range = 0.3, num_neighbors = 4, seed_search = "probability", incentive_power = 1.0 }
```

[[futures.simulation]] (`r.futures.simulation`) is one node that runs every year itself; it is not built from a
loop, because its pieces (the pressure updated around every new cell, the seeds, the patches) are intertwined
within a year. Its inputs: `landscape` (developed or not at the start), `pressure` (at the start, with the same
settings as the potential was fitted with), `drivers` (the predictors by name), `subregions` and `seed`. Its
settings:

- `potential`: the coefficients, `{ ids, intercept, devpressure, predictors, coefficients }`, a value per
  subregion (copied from the two regressions above);
- `demand`: `{ subregions, rows, years }`, a row per year with the cells of each subregion;
- `patch_sizes`: the library (`futures.patch_library`'s output, `{ ids, lists }`);
- the pressure's `neighborhood`, `approach`, `gamma` and `scaling_factor` (the same as node 6);
- the PGA's `compactness_mean`, `compactness_range`, `discount_factor` (multiplies the patch sizes),
  `num_neighbors` (4 or 8) and `seed_search`;
- `incentive_power` (1: neither infill nor sprawl favoured).

It also takes zoning, restrictions and FUTURES' flood submodel (`climate`, with catchments, flood maps, damage
and adaptation), not used here. Its outputs: `maps` (developed or not after each year), `development` (the year
each cell was developed) and `info` (per year and subregion, the cells developed and the demand carried over when
it could not be met: `overflow`).

## Read the results

### Eight years

```tfslider
label: Year
caption: The centre of Plum Island simulated by FUTURES from 1991 to 1999 (seed 1): grey, developed in 1991; purple, developed since. Every year about 540 cells (281 in the west, 257 in the east) are added, in patches drawn from the library.
frames:
  - { value: 1991, src: /img/tutorials/land-change/futures/year_0.png, stats: { "Developed cells": "40,350" } }
  - { value: 1992, src: /img/tutorials/land-change/futures/year_1.png, stats: { "Developed cells": "40,901" } }
  - { value: 1993, src: /img/tutorials/land-change/futures/year_2.png, stats: { "Developed cells": "41,446" } }
  - { value: 1994, src: /img/tutorials/land-change/futures/year_3.png, stats: { "Developed cells": "41,978" } }
  - { value: 1995, src: /img/tutorials/land-change/futures/year_4.png, stats: { "Developed cells": "42,503" } }
  - { value: 1996, src: /img/tutorials/land-change/futures/year_5.png, stats: { "Developed cells": "43,043" } }
  - { value: 1997, src: /img/tutorials/land-change/futures/year_6.png, stats: { "Developed cells": "43,590" } }
  - { value: 1998, src: /img/tutorials/land-change/futures/year_7.png, stats: { "Developed cells": "44,123" } }
  - { value: 1999, src: /img/tutorials/land-change/futures/year_8.png, stats: { "Developed cells": "44,654" } }
chart:
  type: line
  data: /data/tutorials/land-change/futures/yearly.csv
  x: year
  y: [developed]
  labels: { developed: "Developed cells" }
  colors: { developed: "#b4508a" }
```

![Legend](/img/tutorials/land-change/futures/legend3.png)

![The year each cell was developed](/img/tutorials/land-change/futures/development.png "The development output: the year each cell was developed, before 1992, in 1992-1995 or in 1996-1999. New development fills gaps and extends the edges of the developed areas, with a few new patches in the countryside.")

Each subregion meets its demand every year (with a few cells carried to the next year when a patch overshoots,
the `overflow` columns of `info`).

### Against 1999

```tfcompare
caption: Drag the handle between the observed development of 1999 (left) and the simulated one (right): grey, developed in 1991; purple, developed between 1991 and 1999.
before: { src: /img/tutorials/land-change/futures/cmp_observed.png, label: Observed 1999 }
after: { src: /img/tutorials/land-change/futures/cmp_simulated.png, label: Simulated 1999 }
```

[[validate.futures]] (`r.futures.validation`) compares the simulated map of 1999 with the observed one (both 0/1),
from the map of 1991: a figure of merit of **0.034**, kappa simulation of 0.020, a quantity disagreement of
0.006 and an allocation disagreement of 0.053. The figure of merit is as low as Dinamica EGO's on the same landscape
([Validating a simulation](/tutorials/land-change/validating-a-simulation/#the-honest-test-a-period-the-model-did-not-see)):
Plum Island's new development is scattered in small patches that no model with these drivers places cell by cell.
The quantity disagreement has a clear cause: the trend of 1985-1991 asked for 4,304 new cells, while 3,105 were
developed between 1991 and 1999. Growth slowed in the 1990s; a demand from population projections, as FUTURES
intends, would have done better than a trend.

### What to report

The demand of each subregion and its source; the pressure's settings; the potential's coefficients per subregion;
the patch library (its period, the number and sizes of patches); the calibrated compactness and how it was chosen;
the incentive power; the validation against an observed map; replicates (several seeds).

### In QGIS

With the [QGIS plugin](/app/qgis-plugin/), add [pie_landuse.tif](/data/tutorials/land-change/clue-s-ideas/pie_landuse.tif), [pie_drivers.tif](/data/tutorials/land-change/clue-s-ideas/pie_drivers.tif) and, of [land-change-tables.zip](/data/tutorials/land-change/land-change-tables.zip), `subregions.tif`, `potential.csv` and `development.csv`. The developed land of each year, the pressure and
the library of patches:

```tfqgisrun
tool: raster_calc
id: dev1985
with:
  a: "pie_landuse.tif"
  expression: "a == 2"
```

```tfqgisrun
tool: raster_calc
id: dev1991
with:
  a: "pie_landuse.tif"
  a_band: 2
  expression: "a == 2"
expect:
  map: |
    value,cells
    1,40350
```

```tfqgisrun
tool: futures_devpressure
id: pressure
with:
  developed: "@dev1991.map"
```

```tfqgisrun
tool: futures_patch_library
id: patches
with:
  start: "@dev1985.map"
  end: "@dev1991.map"
  subregions: subregions.tif
  per_subregion: true
expect:
  table: 1139
```

`potential.csv` has the coefficients of the two regressions of the part, fitted outside the tool, and `development.csv` the cells to develop
in each year:

```tfqgisrun
tool: simulate_futures
id: simulation
with:
  landscape: "@dev1991.map"
  pressure: "@pressure.map"
  seed: 1
  drivers: [pie_drivers.tif]
  subregions: subregions.tif
  potential: potential.csv
  demand: development.csv
  patch_sizes: "@patches.table"
  compactness_mean: 0.7
  compactness_range: 0.3
make: [maps, development, info]
```

![The year each cell was developed, in QGIS](/img/tutorials/land-change/futures/qgis-development.png "The year in which FUTURES developed each cell, in QGIS: band 8 (1999), with names and quieter colours given in **Symbology**.")

The developed land of 1999 against the simulated:

```tfqgisrun
tool: raster_calc
id: dev1999
with:
  a: "pie_landuse.tif"
  a_band: 3
  expression: "a == 2"
expect:
  map: |
    value,cells
    1,43455
```

```tfqgisrun
tool: validate_futures
id: validation
with:
  reference: "@dev1999.map"
  original: "@dev1991.map"
  simulated: "@simulation.maps"
  simulated_band: 8
```

The compactness is chosen by *Calibrate the patches of urban growth (FUTURES)*, with the pressure of 1985 and the demand of 1986 to 1991.

### In Python

Each node of step 1 is a piece of the library: [`development_pressure`][terraflux.simulate.development_pressure]
(node 7), the potential ([`DevelopmentPotential`][terraflux.simulate.DevelopmentPotential]) and
[`patch_library`][terraflux.simulate.patch_library] (node 11); the calibration of step 2 is
[`calibrate_patches`][terraflux.simulate.calibrate_patches], and the simulation of step 3 a
[`Model`][terraflux.simulate.Model] with [`PatchGrowing`][terraflux.simulate.PatchGrowing] and a
[`DevelopmentDemand`][terraflux.simulate.DevelopmentDemand]. The Plum Island maps are the library's example data; the
two subregions (the west and the east half of the map, in place of counties) are made from the column of each cell:

```python
import numpy as np
import pandas as pd
import terraflux as tf
import xarray as xr
from scipy import ndimage

S = tf.simulate
lu = tf.load_raster(S.example_data("pie_landuse"))
ef = tf.load_raster(S.example_data("pie_drivers"))
dev85, dev91, dev99 = [(lu[k] == 2).where(lu[k].notnull()) for k in range(3)]     # built land: 1, else 0
width = lu.sizes["x"]
column = xr.zeros_like(lu[0], dtype=float) + xr.DataArray(np.arange(width), dims="x")
counties = (1 + (column >= width // 2)).where(lu[0].notnull())                  # 1 west, 2 east

pressure = S.development_pressure(dev85, 10, method="gravity", gamma=1.5, scaling_factor=1.0)   # node 7
slope, elev = ef.sel(band="slope"), ef.sel(band="elevation")
rows = {}
for county in (1, 2):                      # the cells undeveloped in 1985, with their state in 1991 (node 9)
    m = ((counties == county) & (dev85 == 0)).values
    sample = pd.DataFrame({"developed": dev91.values[m], "devpressure": pressure.values[m],
                           "slope": slope.values[m], "elevation": elev.values[m]}).dropna()
    rows[county] = S.DevelopmentPotential.fit(sample, subregions=None).table.iloc[0]    # a glm, node 10
potential = S.DevelopmentPotential(pd.DataFrame(rows).T)
print(potential.table.round(6))
```

```text
   intercept  devpressure     slope  elevation
1  -3.234651     0.065690 -0.035282   0.000257
2  -4.223066     0.132427 -0.028677   0.004273
```

The coefficients of the part's table (west -3.235, 0.066, -0.035, 0.0003; east -4.223, 0.132, -0.029, 0.0043).
`DevelopmentPotential.fit` with a `subregion` column fits r.futures.potential's mixed model instead. The patch
library, and the calibration of the compactness on 1985-1991 (the demand of the period, as the observed yearly rate):

```python
library = S.patch_library(dev85, dev91, subregions=counties, per_subregion=True)    # sizes per subregion
sizes = np.concatenate(list(library.values()))
print(len(sizes), "patches, mean", round(sizes.mean(), 1), "largest", sizes.max(), "single cells", round((sizes == 1).mean(), 2))

drv = {"slope": slope, "elevation": elev}                  # the predictors, by name
count = lambda m, county: int((m.where(counties == county) == 1).sum())
rate = {c: (count(dev91, c) - count(dev85, c)) / 6 for c in (1, 2)}      # cells a year, 1985-1991
print({c: round(r) for c, r in rate.items()}, "observed 1991-1999:", {c: count(dev99, c) - count(dev91, c) for c in (1, 2)})

calibration_demand = S.DevelopmentDemand(pd.DataFrame({c: [round(r)] * 6 for c, r in rate.items()}, index=range(1986, 1992)))
model = S.Model(potential, calibration_demand, S.PatchGrowing(library, subregions=counties))
calibration = S.calibrate_patches(model, dev85, dev91, drv, compactness_means=[0.1, 0.3, 0.5, 0.7, 0.9],
                                  compactness_ranges=[0.05, 0.3], repeat=4, seed=1, per_subregion=True)
print(calibration.round(3).head(3).to_string(index=False))
```

```text
1139 patches, mean 2.9 largest 44 single cells 0.48
{1: 281, 2: 257} observed 1991-1999: {1: 1560, 2: 1545}
 discount_factor  compactness_mean  compactness_range  area_error  compactness_error  combined_error
             1.0               0.7               0.30       0.688              0.509           0.598
             1.0               0.7               0.05       0.723              0.604           0.663
             1.0               0.9               0.05       0.698              0.730           0.714
```

The library is the part's (1,139 patches, mean 2.9, largest 44, nearly half of one cell) and so is the demand
(281 and 257 cells a year; 1,560 and 1,545 were developed in 1991-1999). The ranking puts a mean of 0.7 and a range
of 0.3 first, as the part's table; the errors are other numbers, because the repeats draw other random patches (the
ranking among the first is not sharp, as the part says). The simulation from 1991 with the best compactness, and
the validation against 1999 ([`futures_validation`][terraflux.simulate.futures_validation]):

```python
demand = S.DevelopmentDemand(pd.DataFrame({c: [round(r)] * 8 for c, r in rate.items()}, index=range(1992, 2000)))
best = calibration.iloc[0]


def futures(incentive=1.0):
    growth = S.PatchGrowing(library, subregions=counties, compactness_mean=float(best.compactness_mean),
                            compactness_range=float(best.compactness_range), incentive_power=incentive)
    return S.Model(potential, demand, growth).run(dev91, drv, seed=1)     # the pressure of 1991 is computed


sim = futures()
print([int((sim.maps[k] == 1).sum()) for k in (0, 1, 8)])
print(sim.steps.iloc[[0, 7]].to_string())
v = S.futures_validation(dev99, sim.maps[-1], dev91)
print(round(v["figure_of_merit"], 3), round(float(v["total_quantity"]), 3), round(float(v["total_allocation"]), 3))
```

```text
[40350, 40893, 44654]
      year  developed_1  overflow_1  developed_2  overflow_2
step                                                        
1     1992          286           5          257           0
8     1999          281           0          255           0
0.035 0.011 0.053
```

The developed cells go from 40,350 in 1991 to 44,654 in 1999, as the slider (a few cells per year differ). `sim.steps`
has the cells developed in each subregion and the `overflow` carried over, `sim.development` the year each cell was
developed, and the figure of merit is the part's 0.034 (0.035 here), and the allocation disagreement its 0.053; the quantity
disagreement is 0.011 here against its 0.006, because the patches drawn are not the application's.

## Settings that change the answer

### The incentive power: infill or sprawl

```tfslider
label: Incentive power
caption: The centre of Plum Island in 1999 with other incentive powers (real runs, seed 1): grey, developed in 1991; purple, developed since. Below 1, development spreads into the countryside; above 1, it hugs the existing development.
frames:
  - { value: 0.25, src: /img/tutorials/land-change/futures/incentive_0.25.png, stats: { "New cells": "4,304", "New cells next to 1991 development": "53%" } }
  - { value: 0.5, src: /img/tutorials/land-change/futures/incentive_0.5.png, stats: { "New cells": "4,304", "New cells next to 1991 development": "63%" } }
  - { value: 1.0, src: /img/tutorials/land-change/futures/incentive_1.0.png, stats: { "New cells": "4,304", "New cells next to 1991 development": "77%" } }
  - { value: 2.0, src: /img/tutorials/land-change/futures/incentive_2.0.png, stats: { "New cells": "1,166 of 4,304", "New cells next to 1991 development": "93%" } }
start: 2
```

From 0.25 to 1 the share of new development that touches the development of 1991 rises from 53% to 77%: the
incentive power is FUTURES' lever for policies of compact growth. At 2, and more so at 4, something else happens:
the potentials, raised to the power, become so small that few seeds are accepted, and the simulation **fails to
meet the demand** (1,166 of 4,304 cells at 2; 16 at 4), carrying the rest over year after year (negative
`overflow` in `info`). Read `info` after every run with an incentive power above 1, and if the demand is not met,
raise the potential (a larger scaling factor of the pressure) or keep the power lower.

### Other settings

- **The pressure's radius, decay and scaling**: they must be the same in [[futures.devpressure]] (the potential's
  fit) and in the simulation, or the coefficients no longer apply.
- **The patch library**: a library from a period of large developments makes large patches; `discount_factor`
  scales the sizes (below 1, smaller patches).
- **The demand**: the most consequential choice, and the one validation exposed here.

### The incentive power in Python

`incentive_power` is an argument of `PatchGrowing`; the share of the new development next to the development of 1991
is counted with a 3 x 3 dilation. The warnings are the model failing to find seeds, which is the failure to meet the
demand of the part:

```python
import warnings

old = dev91.values == 1
near = ndimage.binary_dilation(old, structure=np.ones((3, 3)))
for power in (0.25, 0.5, 1.0, 2.0):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")                     # "too many failed attempts to find a seed"
        end = futures(power).maps[-1].values == 1
    new = end & ~old
    print(power, int(new.sum()), f"{100 * (new & near).sum() / new.sum():.0f}% next to the development of 1991")
```

```text
0.25 4304 55% next to the development of 1991
0.5 4304 64% next to the development of 1991
1.0 4304 75% next to the development of 1991
2.0 1077 94% next to the development of 1991
```

From 0.25 to 1 the share rises (53% to 77% in the part; the count of neighbours differs a little) with the 4,304 cells
of the demand; at 2 the potentials raised to the power fail to place the demand and a quarter of it is developed
(1,166 cells in the part, 1,077 here: other seeds).

## Common pitfalls

- **Fitting the potential on all cells.** It must be fitted on the cells undeveloped at the start, with their state
  at the end; developed cells would teach the model where development *is*, not where it *appears*.
- **A pressure computed differently** in the fit and in the simulation.
- **Subregions with no development** in the calibration period: their regression cannot be fitted; merge them.
- **Ignoring `overflow`**: a demand not met is a silent failure of the scenario.
- **One run.** The PGA is stochastic: run replicates
  ([Calibration and many runs](/tutorials/land-change/calibration-and-many-runs/)).

## Going further

- [MOLUSCE](/tutorials/land-change/molusce/), the next part, and [PLUS](/tutorials/land-change/plus-cars/), the
  other patch-generating models.
- [A demand per region](/tutorials/land-change/regional-demand/): subregions in the other models.
- [Validating a simulation](/tutorials/land-change/validating-a-simulation/).
- The operators: [[futures.devpressure]], [[futures.patch_library]], [[futures.calibrate]],
  [[futures.simulation]], [[validate.futures]].

## References

- Dorning, M. A., Koch, J., Shoemaker, D. A., & Meentemeyer, R. K. (2015). Simulating urbanization scenarios reveals tradeoffs between conservation planning strategies. *Landscape and Urban Planning*, 136, 28–39. https://doi.org/10.1016/j.landurbplan.2014.11.011
- Meentemeyer, R. K., Tang, W., Dorning, M. A., Vogler, J. B., Cunniffe, N. J., & Shoemaker, D. A. (2013). FUTURES: multilevel simulations of emerging urban–rural landscape structure using a stochastic patch-growing algorithm. *Annals of the Association of American Geographers*, 103(4), 785–807. https://doi.org/10.1080/00045608.2012.707591
- Petrasova, A., Petras, V., Van Berkel, D., Harmon, B. A., Mitasova, H., & Meentemeyer, R. K. (2016). Open source approach to urban growth simulation. *The International Archives of the Photogrammetry, Remote Sensing and Spatial Information Sciences*, XLI-B7, 953–959. https://doi.org/10.5194/isprs-archives-XLI-B7-953-2016
