---
title: Terrain from an elevation model
short: Terrain indices
description: Turn a digital elevation model into slope, aspect, topographic position, ruggedness, curvature and heat load, and learn what each one says about the places species live.
order: 10
level: beginner
time: 45 min
ops: [raster.read, raster.reproject, raster.terrain, surface.terrain, surface.tpi, surface.tri, surface.vrm, surface.curvature, surface.hli, surface.hsp, raster.calc]
series: Continuous surfaces
part: 1
---

In this tutorial you take a real digital elevation model of a forested, mountainous corner of south-western
Oregon and turn it, node by node, into the terrain variables ecologists use most: slope and aspect, a shaded
relief, the topographic position of every cell (ridge, slope or valley), two measures of ruggedness, curvature
and the heat load a slope receives from the sun. At the end you will have a model that classifies the landscape
into ridges, upper slopes, middle slopes, flats, lower slopes and valleys, you will know how the size of the
window changes that classification, and you will know which numbers to report and which mistakes to avoid.

## The idea

An **elevation model** (a *DEM*, digital elevation model) is a *raster*: a grid of square cells, each holding
the height of the ground at that place, here in metres above sea level. Elevation itself matters to species
(temperature falls by roughly 0.6 °C for every 100 m you climb), but most of what topography does to organisms
comes from the *shape* of the ground around a cell: how steep it is, which way it faces, whether it sits on a
crest or in a hollow, whether the ground there is smooth or broken. Those shapes control how much sun a slope
receives, where water and cold air drain and collect, how deep the soil is, how exposed a site is to wind, and how
hard it is for an animal to cross it. Terrain analysis measures them, cell by cell, from the heights of each cell
and its neighbours (Moore et al., 1991).

![The elevation model of the tutorial, over its own shaded relief](/img/tutorials/surface-metrics/terrain/elevation.png "The elevation of the study area, 8.1 km by 11.1 km of the Oregon Coast Range foothills in cells of 30 m, from 440 m in the valley of the south-east corner to 1,388 m on the northern summit. The grey shading underneath is the hillshade made later in this tutorial.")

Every terrain index in this tutorial is a **neighbourhood operation**: the value of a cell is computed from a
small *window* of cells centred on it. Some indices use a fixed window of 3 × 3 cells (slope, aspect,
curvature); others let you choose the window, and with it the **scale** of the landforms you are measuring.

!!! science "Key idea: slope and aspect from a 3 × 3 window"
    Horn (1981) estimated the rate of change of elevation in the east–west direction,
    \( \partial z / \partial x \), and in the north–south direction, \( \partial z / \partial y \), from the
    eight neighbours of a cell, weighting the neighbours that share a side with it twice as much as those that
    touch it at a corner:

    \[ \frac{\partial z}{\partial x} = \frac{(z_3 + 2z_6 + z_9) - (z_1 + 2z_4 + z_7)}{8\,\Delta x} \qquad
       \frac{\partial z}{\partial y} = \frac{(z_7 + 2z_8 + z_9) - (z_1 + 2z_2 + z_3)}{8\,\Delta y} \]

    where \( z_1 \dots z_9 \) are the elevations of the window read row by row from the top left, and
    \( \Delta x, \Delta y \) the width and height of a cell in metres. The **slope** is the angle of the
    steepest descent, \( \arctan \sqrt{(\partial z/\partial x)^2 + (\partial z/\partial y)^2} \), in degrees;
    the **aspect** is the compass direction that steepest descent points to, 0° north, 90° east, 180° south,
    270° west.

You can check it by hand on a real cell of the map. The window below is the cell in row 200, column 120 of the
elevation model and its eight neighbours:

![A 3 × 3 window of the elevation model and Horn's weights](/img/tutorials/surface-metrics/terrain/horn-window.png "Left: the elevations around one cell (orange) of the map. Middle and right: the weights Horn's method gives each neighbour to estimate the change of elevation towards the east and towards the south.")

East minus west: \( (991.1 + 2 \times 983.6 + 967.7) - (956.2 + 2 \times 946.8 + 934.5) = 141.7 \) m, divided
by \( 8 \times 30 \) m gives \( \partial z/\partial x = 0.590 \): the ground rises 59 cm for every metre towards
the east. South minus north gives \( -89.9 / 240 = -0.375 \): it falls towards the south. The slope is
\( \arctan \sqrt{0.590^2 + 0.375^2} = \arctan 0.699 = 35.0° \), and the steepest descent points west and south,
an aspect of 237.6°, a south-west-facing slope. Terraflux's slope at that cell is 34.95° and its aspect
237.6°: the same numbers.

**Topographic position** asks a different question: is the cell higher or lower than the ground around it?
Weiss (2001) proposed the *topographic position index* (TPI), the elevation of a cell minus the mean elevation
of a window around it. The same index is used on the sea floor as the *bathymetric position index*, and Wilson
et al. (2007) compared it with other terrain variables at several scales to map habitats on the continental
slope; De Reu et al. (2013) studied how it behaves in landscapes that mix flat plains and hills.

!!! science "Key idea: topographic position index"
    \[ \mathrm{TPI} = z_0 - \bar{z}_W \]

    where \( z_0 \) is the elevation of the cell and \( \bar{z}_W \) the mean elevation of the cells of a
    window \( W \) centred on it (in Terraflux the window includes the cell itself). TPI is in metres:
    **positive** on ridges, hilltops and the shoulders of slopes (the cell stands above its surroundings),
    **negative** in valleys, hollows and at the foot of slopes, and **near zero** both on flat ground and in the
    middle of an even slope. The size of \( W \) decides which landforms you see: a small window finds a boulder
    field's bumps and a gully, a large one finds whole mountains and valleys.

The figure below shows what the window size does, along one row of the map. With a window of 5 cells (150 m) the
mean follows the ground closely, and the TPI only picks up small bumps; with 41 cells (1.2 km) the mean is a
smooth line under the ridges and above the valleys, and the TPI marks the large landforms with differences of
up to 100 m.

![Elevation along one row of the map, the mean of two windows and the two TPIs](/img/tutorials/surface-metrics/terrain/tpi-profile.png "Top: elevation along a west–east row of the map, and the mean of the cells around each one in windows of 5 and 41 cells (here along the row only, for the drawing; Terraflux's windows are squares). Bottom: the TPI is the difference between the line and each mean.")

Two other families of indices complete the toolkit:

- **Ruggedness**: how broken the ground is. Riley et al. (1999) defined the *terrain ruggedness index* (TRI)
  as the square root of the sum of the squared differences in elevation between a cell and its neighbours, in
  metres; it was designed for habitat studies of mountain wildlife. Sappington et al. (2007) noticed that TRI is
  mostly a measure of slope (a steep, smooth hillside scores high) and proposed the *vector ruggedness measure*
  (VRM), which looks at how much the *directions* the ground faces vary within a window, so that an even slope,
  however steep, has a VRM near 0. They developed it for desert bighorn sheep, which seek broken terrain to
  escape predators.
- **Curvature** and **heat load**. Zevenbergen & Thorne (1987) fitted a polynomial surface to the 3 × 3
  window and derived from it the *profile curvature* (along the line of steepest slope: does the slope steepen
  or flatten downhill?) and the *planform curvature* (across it: do flow lines converge into a hollow or
  diverge over a spur?). McCune & Keon (2002) gave equations for the potential direct solar radiation a slope
  receives in a year from its slope, aspect and latitude, and a *heat load index* that folds aspect so that
  south-west slopes, which receive the sun in the warm afternoon, are the hottest in the northern hemisphere.

## When to use it

Terrain indices are among the most common predictors in ecology, because topography is measured everywhere at
fine resolution (global elevation models have cells of 30 m) while the climate, soil and moisture it controls
are not. Use them to:

- **Explain or predict where species occur.** Slope, aspect, heat load and topographic position are standard
  covariates of species distribution models for plants and animals; McCune & Keon (2002) built their heat load
  index for vegetation scientists, and Sappington et al. (2007) showed that VRM separates the broken terrain
  used by desert bighorn sheep from terrain that is merely steep.
- **Map microclimate and moisture.** North-facing slopes and valley bottoms are cooler and wetter; ridges and
  south-west slopes are hotter and drier. Valley bottoms (negative TPI, concave planform curvature) collect
  water and cold air.
- **Classify landforms.** TPI at one or two scales separates ridges, slopes and valleys (Weiss, 2001; De Reu et
  al., 2013), a common way to stratify field sampling or to map habitats.
- **Describe resistance to movement.** Slope and ruggedness are frequent ingredients of resistance surfaces for
  connectivity studies (see [Circuit connectivity](../../circuit-connectivity/) and
  [Grid distances](../../grid-distances/)).

What terrain indices are *not*: they are not measurements of climate, moisture or soil, only proxies of them,
and they inherit every error of the elevation model (artefacts of the sensor, trees and buildings in a surface
model, stripes, holes). They also are not texture metrics of other continuous variables such as greenness or
canopy height: for those, see the next part, [Surface metrics: texture without patches](../surface-texture/).

## What you need

- **An elevation model**, as a GeoTIFF or any format GDAL reads. Here: `orelevation.tif`, the Shuttle Radar
  Topography Mission (SRTM) elevation of a forested area of south-western Oregon in cells of 1 arc-second
  (about 30 m), the example data of the R package geodiv and of terraflux-py (in Terraflux's repository,
  `extern/terraflux-py/src/terraflux/surface/data/`). Save it as `elevation.tif` next to your model.
- **Projected coordinates.** The file is in longitude and latitude (EPSG:4326). Terrain indices compare heights
  in metres with distances, so they need the cells' sides in metres. Terraflux's slope and aspect handle
  longitude and latitude correctly, but the curvatures and anything built from fixed distances assume a grid in
  metres, and a cell of 1 arc-second is 30.9 m tall and only 22.6 m wide at 43° north. The first step of the model
  is therefore a *reprojection*: a change of the map's *coordinate reference system* (CRS) to a projected one, here
  the Universal Transverse Mercator zone 10 north (EPSG:32610), in square cells of 30 m.
- **The template**, if you want to start from a model that already runs: *Templates → Surfaces and uncertainty →
  Terrain of a surface* draws a fractal relief with [[nlm.mpd]] and computes most of the indices of this page.
  Replace its first two nodes by a [[raster.read]] of your file to use real data.

## Build the model

### Read and reproject the elevation

<div class="steps" markdown>

1. In the operators' library, open the subject **IO** (or press `/` and type *read*) and click
   [[raster.read]]. In the Node pane, set **path** to `elevation.tif`. Rename the node `dem` (++ctrl+r++).
2. With `dem` selected, click [[raster.reproject]] in **Data preparation**: it comes connected to `dem`'s
   `raster` output. Set **crs** to `EPSG:32610`, **resolution** to `30`, **resampling** to `bilinear` and
   **extent** to `[500010, 4760850, 508110, 4771920]`. Rename it `elevation`.
3. Press ++ctrl+enter++ to run to the node and see the map in the Viewer.

</div>

```tfgraph
#! caption: The elevation model read and reprojected to UTM zone 10N in cells of 30 m.
#! highlight: elevation
#! numbered: true
format = "terraflux/1"

[[nodes]]
id = "dem"
op = "raster.read"
params = { path = "elevation.tif" }
note = "SRTM elevation, 1 arc-second, longitude and latitude."

[[nodes]]
id = "elevation"
op = "raster.reproject"
inputs = { raster = "dem.raster" }
params = { crs = "EPSG:32610", resolution = 30, extent = [500010, 4760850, 508110, 4771920], resampling = "bilinear" }
note = "Square cells of 30 m in metres; the extent leaves out the edge cells the reprojection cannot fill."
```

Why each setting: **resampling** says how the new cells take their values from the old ones. Elevation is a
continuous variable, so *bilinear* (a weighted mean of the four nearest old cells) is right; *near* (the nearest
cell) would create small steps, and steps become false slopes. The **extent** (west, south, east, north, in
metres) is optional: without it the new grid is slightly larger than the data and its last column has no
values, because a rectangle in longitude and latitude is not a rectangle in UTM. Cutting it off avoids a line of
empty cells along the edge of every index. The result has 369 rows and 270 columns.

### Slope, aspect and a shaded relief

<div class="steps" markdown>

1. Select `elevation` and, in the subject **Surface metrics**, click [[surface.terrain]] twice: one node with
   **v** = `slope`, one with **v** = `aspect`. Both read `elevation`'s output (drag from the `raster` port of
   `elevation` to the `map` input of each if they did not connect on their own).
2. Select `elevation` again and add [[raster.terrain]] from **Data preparation**, with **measure** =
   `hillshade`.

</div>

```tfgraph
#! caption: Slope and aspect by Horn's method, and a hillshade by GDAL's gdaldem.
#! highlight: slope, aspect, shade
#! numbered: true
format = "terraflux/1"

[[nodes]]
id = "dem"
op = "raster.read"
params = { path = "elevation.tif" }

[[nodes]]
id = "elevation"
op = "raster.reproject"
inputs = { raster = "dem.raster" }
params = { crs = "EPSG:32610", resolution = 30, extent = [500010, 4760850, 508110, 4771920], resampling = "bilinear" }

[[nodes]]
id = "slope"
op = "surface.terrain"
inputs = { map = "elevation.raster" }
params = { v = "slope" }
note = "Degrees, Horn's 8 neighbours."

[[nodes]]
id = "aspect"
op = "surface.terrain"
inputs = { map = "elevation.raster" }
params = { v = "aspect" }
note = "Degrees clockwise from north."

[[nodes]]
id = "shade"
op = "raster.terrain"
inputs = { raster = "elevation.raster" }
params = { measure = "hillshade" }
note = "The relief lit from the north-west."
```

[[surface.terrain]] computes slope or aspect as the R package terra does (Horn's eight neighbours by default;
**neighbors** = 4 uses only the four that share a side, which is noisier). Its **unit** is degrees by default;
radians are there for formulas that need them. Cells on the edge of the map get no value, because their window
is incomplete. [[raster.terrain]] runs GDAL's `gdaldem` on the raster: it gives slope, aspect, hillshade, TRI, TPI
and roughness, and is the operator to use on files too large for memory. A *hillshade* is the relief drawn as if
lit by a lamp, by default from the north-west (azimuth 315°) at 45° above the horizon, a grey value from 0 (in
shadow) to 255; it is a picture, not a measurement, but nothing shows the shape of the land better, and it makes
a good background for other maps. GDAL's options can change the lamp (**options** = `-az 270 -alt 30`).

```tfgallery
columns: 3
caption: "Slope, aspect and hillshade of the study area. Aspect is a circular variable: 0° and 360° are the same direction (north), which the circular colour ramp shows."
images:
  - { src: /img/tutorials/surface-metrics/terrain/slope.png, caption: "Slope: mean 18.1°, steepest 58.2°" }
  - { src: /img/tutorials/surface-metrics/terrain/aspect.png, caption: "Aspect: the direction downhill" }
  - { src: /img/tutorials/surface-metrics/terrain/hillshade.png, caption: "Hillshade: lit from the north-west" }
```

!!! warning "Never average aspect as a number"
    Aspect is an angle: 359° and 1° both face north, but their mean is 180°, south. Before using aspect in a
    regression or a mean, transform it: \( \cos(\text{aspect}) \) (*northness*, 1 north, −1 south) and
    \( \sin(\text{aspect}) \) (*eastness*), or the heat load below, or [[surface.trasp]], Roberts & Cooper's
    transformed aspect, 0 for north-north-east slopes and 1 for south-south-west ones.

### Position, ruggedness and curvature

<div class="steps" markdown>

1. Select `elevation` and add, from **Surface metrics**, [[surface.tpi]] with **scale** = `15` (a square of
   15 × 15 cells, 450 m on a side).
2. Add [[surface.tri]] with **s** = `3` and [[surface.vrm]] with **s** = `5`.
3. Add [[surface.curvature]] twice, with **type** = `profile` and **type** = `planform`.

</div>

```tfgraph
#! caption: Topographic position at 450 m, two measures of ruggedness, and the two curvatures.
#! highlight: tpi, tri, vrm, profile, planform
#! numbered: true
format = "terraflux/1"

[[nodes]]
id = "dem"
op = "raster.read"
params = { path = "elevation.tif" }

[[nodes]]
id = "elevation"
op = "raster.reproject"
inputs = { raster = "dem.raster" }
params = { crs = "EPSG:32610", resolution = 30, extent = [500010, 4760850, 508110, 4771920], resampling = "bilinear" }

[[nodes]]
id = "tpi"
op = "surface.tpi"
inputs = { map = "elevation.raster" }
params = { scale = 15 }
note = "Elevation less the mean of 15 x 15 cells."

[[nodes]]
id = "tri"
op = "surface.tri"
inputs = { map = "elevation.raster" }
params = { s = 3 }
note = "Riley's ruggedness, metres."

[[nodes]]
id = "vrm"
op = "surface.vrm"
inputs = { map = "elevation.raster" }
params = { s = 5 }
note = "Dispersion of the ground's normals, 0 to 1."

[[nodes]]
id = "profile"
op = "surface.curvature"
inputs = { map = "elevation.raster" }
params = { type = "profile" }

[[nodes]]
id = "planform"
op = "surface.curvature"
inputs = { map = "elevation.raster" }
params = { type = "planform" }
```

The settings that matter:

- **scale** of [[surface.tpi]]: with **win** = `rectangle` (the default) it is the side of the square window in
  cells, an odd number; with **win** = `circle` it is the radius of a circular window in map units (metres here),
  at least two cells. Choose it from the size of the landforms that matter to your question: the width of the
  valleys your species follows, the size of a frost hollow, the distance over which cold air drains. **normalize**
  divides the TPI by the standard deviation of the window, which makes values comparable between rugged and gentle
  areas (De Reu et al., 2013 discuss this variant).
- **s** of [[surface.tri]] and [[surface.vrm]] is the window, odd numbers of cells or `[rows, columns]`. Riley's
  TRI was defined on 3 × 3 cells; VRM is often computed over several windows to find the scale at which a
  species responds to ruggedness.
- **type** of [[surface.curvature]]: `profile`, `planform`, `total` (their sum), or McNab's and Bolstad's
  simpler indices (`mcnab`, `bolstad`), both based on how much the cell differs from its neighbours.

[[surface.hsp]], the *hierarchical slope position* (Murphy et al., 2010), sums standardised TPIs over a range of
window sizes (by default 3 to 27 cells in steps of 4), for a single map of position that does not depend on one
scale. [[surface.srr]] (the surface relief ratio), [[surface.dissection]] and [[surface.spherical_sd]] are
other summaries of the relief within a window.

```tfgallery
columns: 2
caption: Topographic position at 450 m, ruggedness by Riley's TRI and by Sappington's VRM.
images:
  - { src: /img/tutorials/surface-metrics/terrain/tpi15.png, caption: "TPI, 15 × 15 cells: red above the surroundings, blue below" }
  - { src: /img/tutorials/surface-metrics/terrain/tri.png, caption: "TRI, 3 × 3 cells: mean 25.8 m" }
  - { src: /img/tutorials/surface-metrics/terrain/vrm.png, caption: "VRM, 5 × 5 cells: mean 0.012" }
  - { src: /img/tutorials/surface-metrics/terrain/profile.png, caption: "Profile curvature: orange convex, purple concave" }
```

### Heat load

The last two steps turn the indices into variables ready for an ecological analysis. First, the heat load:
add [[surface.hli]] and connect `aspect`'s `map` to its `aspect` input and `slope`'s `map` to its `slope`
input. Set **scaled** to true.

```tfgraph
#! caption: Heat load from slope, aspect and the latitude of the map.
#! highlight: heat
#! numbered: true
format = "terraflux/1"

[[nodes]]
id = "dem"
op = "raster.read"
params = { path = "elevation.tif" }

[[nodes]]
id = "elevation"
op = "raster.reproject"
inputs = { raster = "dem.raster" }
params = { crs = "EPSG:32610", resolution = 30, extent = [500010, 4760850, 508110, 4771920], resampling = "bilinear" }

[[nodes]]
id = "slope"
op = "surface.terrain"
inputs = { map = "elevation.raster" }
params = { v = "slope" }

[[nodes]]
id = "aspect"
op = "surface.terrain"
inputs = { map = "elevation.raster" }
params = { v = "aspect" }

[[nodes]]
id = "heat"
op = "surface.hli"
inputs = { aspect = "aspect.map", slope = "slope.map" }
params = { scaled = true }
note = "McCune & Keon's equation 1; latitude from the map (43.05 N)."
```

[[surface.hli]] takes the latitude of the centre of the map from its CRS (43.05° N here) unless you give
**latitude**. **hemisphere** is `northern` by default, and with **force_hemisphere** left at true the
hemisphere you give is used as it is: for a map south of the equator, set **hemisphere** = `southern` (or
**force_hemisphere** = false to let the latitude decide). In the southern hemisphere the warmest slopes face
north-west, not south-west. With **scaled** = true the index is McCune & Keon's potential direct radiation in
MJ cm⁻² yr⁻¹; without it, its natural logarithm. **equation** chooses among McCune & Keon's three equations
(the first, the default, uses slope, folded aspect and latitude).

### Slope positions

Then the classification of the landscape into slope positions:

<div class="steps" markdown>

1. Add a [[raster.calc]] (subject **Map algebra**) named `position`. Connect `tpi`'s map to an input you name `t`
   and `slope`'s map to an input named `s`, and write the expression
   `6 if t > 17.8 else 5 if t > 8.9 else 4 if t >= -8.9 and s > 5 else 3 if t >= -8.9 else 2 if t >= -17.8 else 1`.
2. Press ++f5++ to run the whole model, and click `position` to see the classes in the **Viewer**. Keep the map
   with **Plots › Save as a new plot**, titled `Slope positions`.

</div>

```tfgraph
#! caption: Weiss's six slope positions from the TPI and the slope (settings hidden in the boxes; open the model file to see them).
#! highlight: position
#! numbered: true
#! params: false
format = "terraflux/1"

[[nodes]]
id = "dem"
op = "raster.read"
params = { path = "elevation.tif" }

[[nodes]]
id = "elevation"
op = "raster.reproject"
inputs = { raster = "dem.raster" }
params = { crs = "EPSG:32610", resolution = 30, extent = [500010, 4760850, 508110, 4771920], resampling = "bilinear" }

[[nodes]]
id = "slope"
op = "surface.terrain"
inputs = { map = "elevation.raster" }
params = { v = "slope" }

[[nodes]]
id = "tpi"
op = "surface.tpi"
inputs = { map = "elevation.raster" }
params = { scale = 15 }

[[nodes]]
id = "position"
op = "raster.calc"
inputs = { t = "tpi.map", s = "slope.map" }
params = { expression = "6 if t > 17.8 else 5 if t > 8.9 else 4 if t >= -8.9 and s > 5 else 3 if t >= -8.9 else 2 if t >= -17.8 else 1" }
note = "1 valley, 2 lower slope, 3 flat, 4 middle slope, 5 upper slope, 6 ridge."
```

The expression in `position` is Weiss's (2001) classification, written in [[raster.calc]]'s language: a cell more
than one standard deviation of the TPI above its surroundings is a ridge (6); between half and one standard
deviation above, an upper slope (5); within half a standard deviation of its surroundings it is a middle slope
(4) if steeper than 5°, a flat (3) if not; between half and one standard deviation below, a lower slope (2); more
than one below, a valley (1). The thresholds are numbers in metres because [[raster.calc]] works cell by cell: the
standard deviation of this map's TPI at 15 cells is 17.8 m (compute it once from the `tpi` map written to a
file, with any statistics tool), so the thresholds are ±17.8 m and ±8.9 m. With another map or another window, recompute them.

```tfgallery
columns: 2
caption: Heat load and the slope positions of Weiss, both from the model above.
images:
  - { src: /img/tutorials/surface-metrics/terrain/heat.png, caption: "Heat load: south-west faces hottest" }
  - { src: /img/tutorials/surface-metrics/terrain/position_15.png, caption: "Slope positions, TPI at 15 × 15 cells (colours as in the slider below)" }
```

??? note "The whole model, in one file"
    The stages above together, ready to paste into a file next to `elevation.tif` (12 nodes and a Plot; open it in the
    application, or run it with `terraflux run`).

    ```toml
    format = "terraflux/1"

    [[nodes]]
    id = "dem"
    op = "raster.read"
    params = { path = "elevation.tif" }

    [[nodes]]
    id = "elevation"
    op = "raster.reproject"
    inputs = { raster = "dem.raster" }
    params = { crs = "EPSG:32610", resolution = 30, extent = [500010, 4760850, 508110, 4771920], resampling = "bilinear" }

    [[nodes]]
    id = "slope"
    op = "surface.terrain"
    inputs = { map = "elevation.raster" }
    params = { v = "slope" }

    [[nodes]]
    id = "aspect"
    op = "surface.terrain"
    inputs = { map = "elevation.raster" }
    params = { v = "aspect" }

    [[nodes]]
    id = "shade"
    op = "raster.terrain"
    inputs = { raster = "elevation.raster" }
    params = { measure = "hillshade" }

    [[nodes]]
    id = "tpi"
    op = "surface.tpi"
    inputs = { map = "elevation.raster" }
    params = { scale = 15 }

    [[nodes]]
    id = "tri"
    op = "surface.tri"
    inputs = { map = "elevation.raster" }
    params = { s = 3 }

    [[nodes]]
    id = "vrm"
    op = "surface.vrm"
    inputs = { map = "elevation.raster" }
    params = { s = 5 }

    [[nodes]]
    id = "profile"
    op = "surface.curvature"
    inputs = { map = "elevation.raster" }
    params = { type = "profile" }

    [[nodes]]
    id = "planform"
    op = "surface.curvature"
    inputs = { map = "elevation.raster" }
    params = { type = "planform" }

    [[nodes]]
    id = "heat"
    op = "surface.hli"
    inputs = { aspect = "aspect.map", slope = "slope.map" }
    params = { scaled = true }

    [[nodes]]
    id = "position"
    op = "raster.calc"
    inputs = { t = "tpi.map", s = "slope.map" }
    params = { expression = "6 if t > 17.8 else 5 if t > 8.9 else 4 if t >= -8.9 and s > 5 else 3 if t >= -8.9 else 2 if t >= -17.8 else 1" }

    [[plots]]
    id = "plot"
    title = "Slope positions"
    layers = [{ from = "position.map" }]
    ```

=== "Application"

    Open the model with *Open...* in the bar at the top, or build it as above. Click a node and press ++ctrl+enter++ to run to it:
    its map shows in the **Viewer**, with its legend. A double click on a node shows its map in the Viewer
    and keeps it there as a layer. The Viewer's **Plots** menu opens the Plot *Slope positions*. To keep a map as a
    file, use **Save output** in the Viewer's header, or add a [[raster.write]] node after it.

=== "Command line"

    Save the model as `terrain.toml` beside `elevation.tif`, add a [[raster.write]] node for each map you want
    on disk (its **path** the file to write), and run:

    ```bash
    terraflux check terrain.toml
    terraflux run terrain.toml --out output
    ```

### In QGIS

With the [QGIS plugin](/app/qgis-plugin/), add [`elevation.tif`](/data/tutorials/terrain-hydrology/depressions-and-flow/elevation.tif) and put it
in metres:

```tfqgisrun
tool: raster_reproject
id: elevation
with:
  raster: elevation.tif
  crs: "EPSG:32610"
  resolution: 30
  extent: [500010, 4760850, 508110, 4771920]
  resampling: bilinear
```

Every index is a tool of **Surface metrics**, and each takes this map:

```tfqgisrun
tool: surface_terrain
id: slope
with:
  map: "@elevation.raster"
expect:
  map: |
    measure,value
    mean,18.1
    max,58.2
```

```tfqgisrun
tool: surface_terrain
id: aspect
with:
  map: "@elevation.raster"
  v: aspect
```

```tfqgisrun
tool: raster_terrain
id: shade
with:
  raster: "@elevation.raster"
  measure: hillshade
```

```tfqgisrun
tool: surface_tpi
id: tpi
with:
  map: "@elevation.raster"
  scale: 15
expect:
  map: |
    measure,value
    min,-70
    max,67
```

```tfqgisrun
tool: surface_tri
id: tri
with:
  map: "@elevation.raster"
  s: 3
expect:
  map: |
    measure,value
    mean,25.8
```

```tfqgisrun
tool: surface_vrm
id: vrm
with:
  map: "@elevation.raster"
  s: 5
expect:
  map: |
    measure,value
    mean,0.0122
```

```tfqgisrun
tool: surface_curvature
id: profile
with:
  map: "@elevation.raster"
  type: profile
```

```tfqgisrun
tool: surface_curvature
id: planform
with:
  map: "@elevation.raster"
  type: planform
```

The heat load takes the elevation and makes the slope and the aspect itself; its latitude is the map's.
**Exponential of the index** (**Advanced Parameters**) is the operator's `scaled`:

```tfqgisrun
tool: surface_hli
id: heat
with:
  dem: "@elevation.raster"
  scaled: true
expect:
  map: |
    measure,value
    min,0.19
    mean,0.77
    max,1.07
```

How the measures of ruggedness go with the slope, and the slope positions of Weiss, whose thresholds are 0.5 and 1
standard deviation of the TPI (17.8 m, from **Statistics and histogram of maps**):

```tfqgisrun
tool: raster_correlation
id: alike
with:
  x: ["@slope.map", "@tri.map", "@vrm.map"]
```

```tfqgisrun
tool: raster_stats
id: spread
with:
  map: ["@tpi.map"]
```

```tfqgisrun
tool: raster_calc
id: position
with:
  a: "@tpi.map"
  b: "@slope.map"
  expression: "6 if a > 17.8 else 5 if a > 8.9 else 4 if a >= -8.9 and b > 5 else 3 if a >= -8.9 else 2 if a >= -17.8 else 1"
```

![The slope positions in QGIS](/img/tutorials/surface-metrics/terrain/qgis-positions.png "The slope positions in QGIS: 1 valley, 2 lower slope, 3 flat, 4 middle slope, 5 upper slope and 6 ridge.")

For the windows of the slider, run the TPI again with a **Window** of 3, 41 or 61 (**Run as Batch Process** takes them all).

### In Python

Every index of the part is in `tf.surface`, with the example data the part reads: `orelevation` is the
`elevation.tif` of node 1. [`tf.reproject`][terraflux.reproject] is [[raster.reproject]]; the part's **extent** is
given as a grid to put the map on, with `like=` (its CRS, its cells and its extent), so that the edge of every index is
the part's:

```python
import numpy as np
import xarray as xr
import terraflux as tf

dem0 = tf.load_raster(tf.surface.example_data("orelevation"))      # EPSG:4326, 1 arc-second
# the grid of node 2: UTM zone 10N, cells of 30 m, extent [500010, 4760850, 508110, 4771920]
grid = xr.DataArray(np.zeros((369, 270)), dims=("y", "x"),
                    coords={"y": 4771920 - 15 - 30 * np.arange(369), "x": 500010 + 15 + 30 * np.arange(270)})
dem = tf.reproject(dem0, like=grid.rio.write_crs("EPSG:32610"), resampling="bilinear")
print(dem.shape, round(float(dem.min()), 1), "to", round(float(dem.max()), 1), "m")
```

```text
(369, 270) 439.6 to 1388.0 m
```

Without `like=`, `tf.reproject(dem0, "EPSG:32610", res=30)` gives the grid GDAL suggests, slightly larger than the
data, with a line of empty cells at some edges; the values elsewhere are the same to a fraction of a cell's shift.
The indices (each takes the DEM and returns a map on its grid):

```python
slope = tf.surface.terrain(dem, "slope")                 # degrees, Horn's method; "aspect" too
aspect = tf.surface.terrain(dem, "aspect")
tpi = tf.surface.tpi(dem, 15)                            # elevation minus the mean of 15 x 15 cells
tri = tf.surface.tri(dem, 3)                             # Riley's TRI, 3 x 3 cells
vrm = tf.surface.vrm(dem, 5)                             # Sappington's VRM, 5 x 5 cells
profile = tf.surface.curvature(dem, "profile")           # "planform" is the other
planform = tf.surface.curvature(dem, "planform")
heat = tf.surface.hli(aspect, slope, scaled=True)        # McCune & Keon; latitude from the map's CRS

print(f"slope  mean {float(slope.mean()):.1f}  max {float(slope.max()):.1f} degrees")
print(f"TPI    {float(tpi.min()):.1f} to {float(tpi.max()):.1f} m, sd {float(tpi.std()):.1f}")
print(f"TRI    mean {float(tri.mean()):.1f} m;  VRM mean {float(vrm.mean()):.4f}")
print(f"heat   {float(heat.min()):.2f} to {float(heat.max()):.2f}, mean {float(heat.mean()):.2f}")
```

```text
slope  mean 18.1  max 58.2 degrees
TPI    -70.4 to 67.3 m, sd 17.8
TRI    mean 25.8 m;  VRM mean 0.0122
heat   0.19 to 1.07, mean 0.77
```

These are the numbers of "Read the results" (the TRI of 25.8 m, and the 0.98 and 0.09, as there). [`tf.surface.terrain`][terraflux.surface.terrain] takes `unit`
(`degrees` or `radians`) and `neighbors` (8 for Horn, 4 for the direct neighbours);
[`tf.surface.tpi`][terraflux.surface.tpi] takes the `scale` in cells, `win` (`rectangle` or `circle`) and `normalize`
for the standardised TPI; [`tf.surface.hli`][terraflux.surface.hli] takes `latitude`, `hemisphere`, `equation` and
`direct`, with the same meaning as the operator's settings. The hillshade of [[raster.terrain]] has no function in the
library: `tf.plot(dem)` draws the elevation without it.

The maps are xarray rasters: correlations, the slope positions of Weiss and the shares of the part are a few lines
of numpy. The thresholds are the ones of the part, ±0.5 and ±1 standard deviation of this TPI (17.8 m):

```python
ok = slope.notnull() & tri.notnull() & vrm.notnull()
print("correlation with slope: TRI", round(float(xr.corr(tri.where(ok), slope.where(ok))), 2),
      ", VRM", round(float(xr.corr(vrm.where(ok), slope.where(ok))), 2))

t, s = tpi.values, slope.values
pos = np.select([t > 17.8, t > 8.9, (t >= -8.9) & (s > 5), t >= -8.9, t >= -17.8], [6, 5, 4, 3, 2], 1).astype(float)
pos[np.isnan(t) | np.isnan(s)] = np.nan
position = slope.copy(data=pos)            # 1 valley, 2 lower slope, 3 flat, 4 middle slope, 5 upper slope, 6 ridge
names = ["valley", "lower slope", "flat", "middle slope", "upper slope", "ridge"]
print({n: round(float((position == k).sum() / position.notnull().sum() * 100), 1) for k, n in enumerate(names, 1)})
tf.write_raster(position, "positions.tif")
```

```text
correlation with slope: TRI 0.98 , VRM 0.09
{'valley': 15.0, 'lower slope': 14.1, 'flat': 1.7, 'middle slope': 38.3, 'upper slope': 15.2, 'ridge': 15.8}
```

The window is the setting that matters most, as the slider of "Settings that change the answer" shows. In Python it is
the `scale` of [`tf.surface.tpi`][terraflux.surface.tpi]; [`tf.surface.hsp`][terraflux.surface.hsp] sums standardised
TPIs over a range of scales (`min_scale`, `max_scale`, `inc`) into the hierarchical slope position of Murphy et al.
(2010), and [`tf.surface.srr`][terraflux.surface.srr], [`tf.surface.dissection`][terraflux.surface.dissection], [`tf.surface.spherical_sd`][terraflux.surface.spherical_sd] and [`tf.surface.trasp`][terraflux.surface.trasp] complete the set:

```python
for scale in (3, 15, 41, 61):
    w = tf.surface.tpi(dem, scale)
    print(f"{scale:2d} cells ({scale * 30:4d} m): TPI sd {float(w.std()):5.1f} m")
hsp = tf.surface.hsp(dem)
print("hsp", round(float(hsp.min()), 1), "to", round(float(hsp.max()), 1))
```

```text
 3 cells (  90 m): TPI sd   2.0 m
15 cells ( 450 m): TPI sd  17.8 m
41 cells (1230 m): TPI sd  46.7 m
61 cells (1830 m): TPI sd  64.2 m
hsp -2659.3 to 2520.4
```

## Read the results

**Slope.** The study area is steep: the mean slope is 18.1° and the steepest cells reach 58.2°. The flat cells
are few and lie along the valley floor in the south-east. When you report a slope, give its unit (degrees or
percent: 45° is 100 %), the resolution of the elevation model, and the method (Horn's).

**Topographic position.** The TPI at 450 m ranges from −70 m to +67 m; its standard deviation is 17.8 m.
Red cells (positive) draw the crests of the ridges and their spurs; blue cells (negative) draw the stream
network, from the main valley in the south-east up into the smallest side valleys. The slope positions
derived from it are the map most people find readable: at this scale 15.8 % of the cells are ridges, 15.2 % upper
slopes, 38.3 % middle slopes, 1.7 % flats, 14.1 % lower slopes and 15.0 % valleys. These shares are not
discoveries about the landscape: thresholds at ±0.5 and ±1 standard deviation put about 15 % of the cells in each
tail by construction, whatever the land looks like. What the map shows is *where* the ridges and valleys are,
and that is what you would use to stratify sampling or as a covariate.

**Ruggedness.** TRI and VRM measure different things, and the data show it. Across the cells of the map, TRI is
almost a copy of slope (correlation 0.98), while VRM is nearly independent of it (correlation 0.09): VRM is high
only where the ground faces many directions within a short distance, along the crests of the ridges and in the
heads of the gullies. The chart samples 500 cells:

```tfchart
type: scatter
data: /data/tutorials/surface-metrics/terrain/tri-vrm-slope.csv
x: slope
y: [TRI, VRM_x1000]
labels: { TRI: "TRI (m)", VRM_x1000: "VRM × 1000" }
colors: { TRI: "#e8901f", VRM_x1000: "#2f6f9f" }
xlabel: Slope (degrees)
ylabel: Index
height: 320
caption: TRI rises with slope almost exactly; VRM does not. 500 cells drawn at random from the maps of the model.
```

If your question is about steepness, use slope; if it is about broken, irregular ground (escape terrain,
microhabitats, rock outcrops), VRM separates it from steepness, as Sappington et al. (2007) intended.

**Curvature.** Both curvatures are in units of 1/m (the inverse of the radius of a curve that fits the
ground). In Terraflux, positive values are **convex** cells and negative values **concave** ones: on this map
both are positively correlated with the TPI (0.56 for profile curvature, 0.51 for planform curvature), as
crests stand above their surroundings. Convex profile curvature marks the shoulders where slopes steepen
downhill; concave planform curvature marks hollows where flow converges. Programs differ in the sign they give
to profile curvature, so check it before comparing values with another study.

**Heat load.** Values go from 0.19 to 1.07 MJ cm⁻² yr⁻¹ (mean 0.77). Steep slopes (over 15°) facing south-west
average 0.98, those facing north-east 0.47: half the potential radiation, on slopes a few hundred metres
apart. That difference is what makes north-east slopes cooler and moister, and in many regions it separates
forest types on opposite sides of the same ridge.

**How to report.** Give the elevation model (source, resolution, date), the projection, the algorithm of each
index (Horn for slope and aspect; Zevenbergen & Thorne for curvature; Riley's TRI; Sappington's VRM; McCune &
Keon's heat load with the equation number and the latitude), and the window of every index that has one, in
cells **and** in metres. A figure with the hillshade under the index you discuss helps readers see where it
is high.

## Settings that change the answer

The window of the TPI is the setting that matters most: it decides what a ridge is. Move the slider to see the
slope positions recomputed from the TPI at windows of 3 to 61 cells (90 m to 1.8 km), each with its own
thresholds (±0.5 and ±1 standard deviation of that TPI):

![Legend of the slope positions](/img/tutorials/surface-metrics/terrain/position-legend.png "The six slope positions of Weiss (2001).")

```tfslider
label: TPI window (m)
caption: Slope positions from the TPI at seven window sizes, over the hillshade. Small windows find every bump and gully; large ones find whole ridges and valleys, and lose a wider border of the map where the window does not fit. The chart shows how the TPI's standard deviation (the size of the relief seen) grows with the window, and how much of the map keeps a value.
frames:
  - { value: 90, src: /img/tutorials/surface-metrics/terrain/position_3.png, caption: "3 × 3 cells: thresholds ±1.0 and ±2.0 m", stats: { Ridges: "13.9%", Valleys: "14.1%", "Map with a value": "98.7%" } }
  - { value: 150, src: /img/tutorials/surface-metrics/terrain/position_5.png, caption: "5 × 5 cells: thresholds ±2.2 and ±4.4 m", stats: { Ridges: "14.7%", Valleys: "14.7%", "Map with a value": "97.5%" } }
  - { value: 270, src: /img/tutorials/surface-metrics/terrain/position_9.png, caption: "9 × 9 cells: thresholds ±4.9 and ±9.7 m", stats: { Ridges: "15.3%", Valleys: "15.0%", "Map with a value": "94.9%" } }
  - { value: 450, src: /img/tutorials/surface-metrics/terrain/position_15.png, caption: "15 × 15 cells: thresholds ±8.9 and ±17.8 m", stats: { Ridges: "15.8%", Valleys: "15.0%", "Map with a value": "91.2%" } }
  - { value: 750, src: /img/tutorials/surface-metrics/terrain/position_25.png, caption: "25 × 25 cells: thresholds ±15.0 and ±29.9 m", stats: { Ridges: "15.9%", Valleys: "15.2%", "Map with a value": "85.2%" } }
  - { value: 1230, src: /img/tutorials/surface-metrics/terrain/position_41.png, caption: "41 × 41 cells: thresholds ±23.4 and ±46.7 m", stats: { Ridges: "16.8%", Valleys: "15.6%", "Map with a value": "76.0%" } }
  - { value: 1830, src: /img/tutorials/surface-metrics/terrain/position_61.png, caption: "61 × 61 cells: thresholds ±32.1 and ±64.2 m", stats: { Ridges: "18.2%", Valleys: "16.3%", "Map with a value": "65.1%" } }
start: 3
chart:
  type: line
  data: /data/tutorials/surface-metrics/terrain/tpi-scale.csv
  x: window_m
  y: ["TPI standard deviation (m)", "Cells with a value (%)"]
  colors: { "TPI standard deviation (m)": "#b5452c", "Cells with a value (%)": "#2f6f9f" }
  xlabel: Window (m)
  height: 260
```

Three things to notice:

1. **The landforms change, not their share.** At 90 m, "ridges" are the tops of small bumps scattered over every
   slope; at 1.8 km they are the main crest lines, several hundred metres wide. The shares stay near 15 %
   because the thresholds follow the standard deviation.
2. **The relief grows with the window.** The standard deviation of the TPI rises from 2 m to 64 m: a large
   window compares a cell with ground far away, which differs more. Never compare TPI values computed with
   different windows.
3. **The edges are lost.** A cell whose window reaches beyond the map (or a cell without a value) gets no
   value, so a window of 61 cells leaves out a border 30 cells (900 m) wide: a third of this small map. Read your
   elevation model with a margin of at least half the largest window around your study area, and cut it
   afterwards.

To keep information from several scales, compute the TPI at two windows (one for local landforms, one for large
ones, as Weiss did) or use [[surface.hsp]].

The windows of TRI and VRM work the same way: at 3 × 3 cells they describe the roughness of the ground over
90 m; at 15 × 15 cells, over 450 m. A good rule for all of them: try several windows, let the ecological data
(the species' locations, the plots' measurements) choose the scale, and report which windows you tried.

## Common pitfalls

- **Geographic coordinates.** On a map in longitude and latitude, a cell's width in metres shrinks towards the
  poles. [[surface.terrain]] takes it into account (cell widths in metres per row, as terra does): on the
  original grid it gives a mean slope of 18.5°, close to the 18.1° of the projected map. GDAL's
  [[raster.terrain]] does not: with its usual option `-s 111120` (metres per degree) it uses the same scale for
  both directions, takes the cells to be 37 % wider than they are at this latitude, and gives a mean slope of
  only 16.1°. Reproject first, as in this tutorial, and both operators agree (18.07° each).
- **Resampling with the nearest cell.** Reprojecting or resampling elevation with `near` creates terraces, and
  the slope between terraces is noise. Use `bilinear` or `cubic` for elevation.
- **Vertical units.** If the elevation is in feet and the cells in metres, every slope is wrong. Check both in
  the file's description.
- **Surface models.** Some free "elevation" products measure, in places, the top of the canopy or of buildings
  rather than the ground (radar models such as SRTM do so partly in dense forest). Clearings then look like pits, and edges of forests like cliffs.
- **Edges and holes.** Every window that touches the edge of the map or a cell without value is missing. Fill
  small holes first ([[raster.fill]]) and read a margin around the study area.
- **Aspect on flat ground.** Where the slope is zero, aspect is undefined. Mask flat cells before using aspect,
  or use heat load, which goes smoothly to the value of flat ground.
- **Hemisphere.** [[surface.hli]] assumes the northern hemisphere unless told otherwise.
- **Scale chosen by habit.** A 3 × 3 window on a 30 m model and on a 1 m lidar model measure different things.
  Report windows in metres.

## Going further

- [Landforms with geomorphons](../geomorphons/): name each cell's landform (ridge, slope, valley...) from the
  terrain seen around it, at the scale of a search radius.
- [Hilltops protected by Brazil's Forest Code](../hilltops/): the APP de topo de morro of Lei 12.651/2012, hill
  by hill.
- [Surface metrics: texture without patches](../surface-texture/): describe any continuous surface (greenness,
  canopy height, the elevation itself) by its roughness, the shape of its distribution and its spatial
  structure, in one number or in moving windows.
- [Species distributions](../../species-distributions/): use slope, heat load and topographic position as
  covariates.
- [Circuit connectivity](../../circuit-connectivity/) and [Grid distances](../../grid-distances/): slope and
  ruggedness as resistance to movement.
- The operators' reference: [[surface.terrain]], [[surface.tpi]], [[surface.tri]], [[surface.vrm]],
  [[surface.curvature]], [[surface.hli]], [[surface.hsp]], [[surface.trasp]], [[raster.terrain]].

## References

- De Reu, J., Bourgeois, J., Bats, M., Zwertvaegher, A., Gelorini, V., De Smedt, P., Chu, W., Antrop, M., De Maeyer, P., Finke, P., Van Meirvenne, M., Verniers, J., & Crombé, P. (2013). Application of the topographic position index to heterogeneous landscapes. *Geomorphology*, 186, 39–49. https://doi.org/10.1016/j.geomorph.2012.12.015
- Horn, B. K. P. (1981). Hill shading and the reflectance map. *Proceedings of the IEEE*, 69(1), 14–47. https://doi.org/10.1109/PROC.1981.11918
- McCune, B., & Keon, D. (2002). Equations for potential annual direct incident radiation and heat load. *Journal of Vegetation Science*, 13(4), 603–606. https://doi.org/10.1111/j.1654-1103.2002.tb02087.x
- Moore, I. D., Grayson, R. B., & Ladson, A. R. (1991). Digital terrain modelling: A review of hydrological, geomorphological, and biological applications. *Hydrological Processes*, 5(1), 3–30. https://doi.org/10.1002/hyp.3360050103
- Murphy, M. A., Evans, J. S., & Storfer, A. (2010). Quantifying *Bufo boreas* connectivity in Yellowstone National Park with landscape genetics. *Ecology*, 91(1), 252–261. https://doi.org/10.1890/08-0879.1
- Riley, S. J., DeGloria, S. D., & Elliot, R. (1999). A terrain ruggedness index that quantifies topographic heterogeneity. *Intermountain Journal of Sciences*, 5(1–4), 23–27.
- Roberts, D. W., & Cooper, S. V. (1989). Concepts and techniques of vegetation mapping. In *Land Classifications Based on Vegetation: Applications for Resource Management* (pp. 90–96). USDA Forest Service General Technical Report INT-257.
- Sappington, J. M., Longshore, K. M., & Thompson, D. B. (2007). Quantifying landscape ruggedness for animal habitat analysis: A case study using bighorn sheep in the Mojave Desert. *Journal of Wildlife Management*, 71(5), 1419–1426. https://doi.org/10.2193/2005-723
- Weiss, A. D. (2001). *Topographic position and landforms analysis*. Poster presentation, ESRI User Conference, San Diego, CA.
- Wilson, M. F. J., O'Connell, B., Brown, C., Guinan, J. C., & Grehan, A. J. (2007). Multiscale terrain analysis of multibeam bathymetry data for habitat mapping on the continental slope. *Marine Geodesy*, 30(1–2), 3–35. https://doi.org/10.1080/01490410701295962
- Zevenbergen, L. W., & Thorne, C. R. (1987). Quantitative analysis of land surface topography. *Earth Surface Processes and Landforms*, 12(1), 47–56. https://doi.org/10.1002/esp.3290120107
