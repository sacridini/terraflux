//! Coastal vulnerability (InVEST's coastal vulnerability model, natcap.invest 3.20) as terraflux-py computes it
//! (`tf.services.coastal_vulnerability`): the shore points along the landmass, the fetch rays cast from them and
//! the bathymetry along them (the library's C++), wind and waves from Wave Watch III, surge, relief, habitats,
//! geomorphology, sea-level rise and population, their ranks and the exposure index. The geometries are GEOS's and
//! the warps GDAL's, as shapely and rasterio run them for the library, with its two corrections to InVEST.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use terraflux_gdal::geos;
use terraflux_graph::{Access, OpSignature, PortSpec, Type};
use terraflux_ls_sys::ffi;
use terraflux_raster::vector::{Column, Geometry, Vector};
use terraflux_raster::{Band, DataType, Grid, Raster};

use super::{text_table, threads};
use crate::files::Rasters;
use crate::{Args, Ctx, Error, Key, Map, Operator, Outputs, Result, Table, Value};

/// The 16 sectors of the fetch rays and of the Wave Watch III fields, in compass degrees.
const SECTORS: [i32; 16] = [0, 22, 45, 67, 90, 112, 135, 157, 180, 202, 225, 247, 270, 292, 315, 337];
const WWIII: [&str; 5] = ["REI_PCT", "REI_V", "WavP_", "WavPPCT", "V10PCT_"];
/// Metres around the shore points to look for the shelf contour.
const MAX_SURGE: f64 = 1.5e6;
/// Metres to the sea-level rise points.
const MAX_SLR: f64 = 500000.0;

const HABITAT_COLUMNS: &str =
    "the habitat table needs the columns id, path (or data), rank and 'protection distance (m)' (or distance)";

pub(super) struct CoastalVulnerability;

impl Operator for CoastalVulnerability {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "services.coastal_vulnerability",
            "Exposure of the coast to erosion and flooding: InVEST's coastal vulnerability model (natcap.invest \
             3.20), as the Python library computes it. Shore points along the landmass inside the area of interest \
             get a rank from 1 (sheltered) to 5 (exposed) for wind and waves (16 fetch rays and the Wave Watch III \
             points), surge (the distance to the continental shelf contour), relief, habitats and, optionally, \
             geomorphology and sea-level rise; the exposure index is the geometric mean of the ranks, and the role \
             of the habitats is what it would be without them.",
            Access::Global,
        )
        .input(PortSpec::new("aoi", Type::Vector, "the area of interest (polygons; a projected CRS in metres)"))
        .input(PortSpec::new("landmass", Type::Vector, "polygons of the land (their holes, lakes, are not coast)"))
        .input(PortSpec::new(
            "wwiii",
            Type::Vector,
            "Wave Watch III points: REI_PCT, REI_V, WavP_, WavPPCT and V10PCT_ by sector (0, 22, ..., 337)",
        ))
        .input(PortSpec::new("bathymetry", Type::Raster, "depth (negative at sea) out to the maximum fetch").one())
        .input(PortSpec::new("shelf_contour", Type::Vector, "lines of the edge of the continental shelf"))
        .input(PortSpec::new("dem", Type::Raster, "elevation over the coast").one())
        .input(PortSpec::optional("habitat_polygons", Type::Vector, "habitat polygons with an id (the habitat)"))
        .input(PortSpec::optional("habitat_maps", Type::Raster, "a map per habitat, by its name (0: none)"))
        .input(PortSpec::optional("geomorphology", Type::Vector, "lines with a RANK from 1 to 5"))
        .input(PortSpec::optional("population", Type::Raster, "people per cell").one())
        .input(PortSpec::optional("slr", Type::Vector, "sea-level rise points"))
        .output(PortSpec::new("exposure", Type::Vector, "the shore points: the ranks (R_...), exposure, habitat role"))
        .output(PortSpec::new("intermediate", Type::Vector, "the values before ranking"))
        .output(PortSpec::new("habitat_protection", Type::Table, "the rank of each habitat by point, and R_hab"))
        .output(PortSpec::new("fetch", Type::Vector, "the points: Wave Watch III, REI, fetch and depth by sector"))
        .output(PortSpec::new("fetch_rays", Type::Vector, "the rays cast from the points that start at sea"))
        .output(PortSpec::new("wave_energies", Type::Vector, "ocean and local wave energies, heights and periods"))
        .output(PortSpec::new("missing_geomorphology", Type::Vector, "points with no line (with geomorphology)"))
        .output(PortSpec::new("bathymetry", Type::Map, "the clipped bathymetry, its negative values"))
        .output(PortSpec::new("relief", Type::Map, "the clipped DEM, its negative values as 0"))
        .output(PortSpec::new("population", Type::Map, "the clipped population (with population)"))
        .param(PortSpec::new(
            "habitats",
            Type::Any,
            "a list of {id, rank (1 to 5), distance (protection, metres), path}, or InVEST's habitat table (a \
             file: id, path, rank, protection distance (m)); path may be left out when the id is in \
             habitat_polygons or habitat_maps",
        ))
        .param(PortSpec::new("model_resolution", Type::Number, "spacing of the shore points, metres"))
        .param(PortSpec::new("max_fetch_distance", Type::Number, "length of the fetch rays, metres"))
        .param(PortSpec::new("dem_averaging_radius", Type::Number, "radius of the mean elevation, metres"))
        .param(PortSpec::optional(
            "geomorphology_fill_value",
            Type::Number,
            "the rank of points with no geomorphology line within half the model resolution",
        ))
        .param(PortSpec::optional("population_radius", Type::Number, "radius of the population density, metres"))
        .param(PortSpec::optional("slr_field", Type::Text, "the field of the sea-level rise points"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        coastal(args).map_err(|e| Error::msg(format!("node {:?}: {e}", args.node)))
    }
}

fn gdal_err(e: String) -> Error {
    Error::msg(e)
}

// -- coordinates ----------------------------------------------------------------------------------------------

fn same(a: Option<&str>, b: Option<&str>) -> Result<bool> {
    let (Some(a), Some(b)) = (a, b) else { return Ok(true) };
    terraflux_gdal::same_crs(a, b).map_err(gdal_err)
}

fn transform_points(points: &mut [[f64; 2]], src: Option<&str>, dst: Option<&str>) -> Result<()> {
    if same(src, dst)? {
        return Ok(());
    }
    let (Some(src), Some(dst)) = (src, dst) else { return Ok(()) };
    let t = terraflux_gdal::Transform::new(src, dst).map_err(gdal_err)?;
    let (mut x, mut y): (Vec<f64>, Vec<f64>) = points.iter().map(|p| (p[0], p[1])).unzip();
    t.points(&mut x, &mut y);
    for (p, (x, y)) in points.iter_mut().zip(x.into_iter().zip(y)) {
        *p = [x, y];
    }
    Ok(())
}

fn transform_geoms(geometries: Vec<Geometry>, src: Option<&str>, dst: &str) -> Result<Vec<Geometry>> {
    if same(src, Some(dst))? {
        return Ok(geometries);
    }
    let v = Vector { geometries, attributes: Vec::new(), crs: src.map(String::from) };
    Ok(terraflux_gdal::reproject_vector(&v, dst).map_err(gdal_err)?.geometries)
}

/// pygeoprocessing.transform_bounding_box: the edges sampled, transformed, their extremes.
fn transform_bbox(bb: [f64; 4], src: Option<&str>, dst: Option<&str>) -> Result<[f64; 4]> {
    let corners = [[bb[0], bb[3]], [bb[0], bb[1]], [bb[2], bb[1]], [bb[2], bb[3]]];
    let mut out = [0.0; 4];
    for k in 0..4 {
        let (pa, pb) = (corners[k], corners[(k + 1) % 4]);
        // numpy.linspace(0, 1, 11)
        let mut pts: Vec<[f64; 2]> = (0..11)
            .map(|i| {
                let v = if i == 10 { 1.0 } else { f64::from(i) * 0.1 };
                [pa[0] * v + pb[0] * (1.0 - v), pa[1] * v + pb[1] * (1.0 - v)]
            })
            .collect();
        transform_points(&mut pts, src, dst)?;
        let values = pts.iter().map(|p| p[k % 2]);
        out[k] = if k < 2 {
            values.fold(f64::INFINITY, |m, v| if v < m || v.is_nan() { v } else { m })
        } else {
            values.fold(f64::NEG_INFINITY, |m, v| if v > m || v.is_nan() { v } else { m })
        };
    }
    if out.iter().any(|v| !v.is_finite()) {
        return Err(Error::msg(format!("could not transform the bounding box {bb:?} between the CRS of the inputs")));
    }
    Ok([out[0].min(out[2]), out[1].min(out[3]), out[0].max(out[2]), out[1].max(out[3])])
}

/// shapely's `box`: counterclockwise from the lower right corner.
fn rectangle(b: [f64; 4]) -> Geometry {
    Geometry::Polygon(vec![vec![[b[2], b[1]], [b[2], b[3]], [b[0], b[3]], [b[0], b[1]], [b[2], b[1]]]])
}

fn nonempty(geometries: &[Geometry]) -> Vec<Geometry> {
    geometries.iter().filter(|g| !matches!(g, Geometry::Empty)).cloned().collect()
}

fn xy_of(v: &Vector) -> Result<Vec<[f64; 2]>> {
    v.geometries
        .iter()
        .map(|g| match g {
            Geometry::Point(p) => Ok(*p),
            _ => Err(Error::msg("expected points")),
        })
        .collect()
}

/// A column by its name (not case-sensitive) as numbers.
fn column(v: &Vector, name: &str, what: &str) -> Result<Vec<f64>> {
    v.attributes
        .iter()
        .rev()
        .find(|(n, _)| n.to_lowercase() == name.to_lowercase())
        .map(|(_, c)| c.numbers())
        .ok_or_else(|| Error::msg(format!("{what} lacks the field '{name}'")))
}

// -- rasters ------------------------------------------------------------------------------------------------

/// A raster with the type its file would have: NaN where missing, and the NoData value it is written with.
struct Cells {
    values: Vec<f64>,
    gt: [f64; 6],
    nx: usize,
    ny: usize,
    dtype: DataType,
    nodata: Option<f64>,
    crs: String,
}

/// The type of a computed map (not read from a file): float32 when it holds every value, else float64. Never a
/// type of whole numbers, which a warp would round to.
fn type_of(values: &[f64]) -> (DataType, Option<f64>) {
    let narrow = values.iter().all(|&v| v.is_nan() || f64::from(v as f32) == v);
    (if narrow { DataType::F32 } else { DataType::F64 }, Some(f64::NAN))
}

fn cells_of(values: &[f64], grid: &Grid, what: &str, dtype: DataType, nodata: Option<f64>) -> Result<Cells> {
    let crs = crate::prepare::crs_of(grid).ok_or_else(|| Error::msg(format!("{what} has no CRS")))?;
    if grid.transform[2] != 0.0 || grid.transform[4] != 0.0 {
        return Err(Error::msg("rotated rasters are not supported"));
    }
    Ok(Cells { values: values.to_vec(), gt: grid.transform, nx: grid.width, ny: grid.height, dtype, nodata, crs })
}

fn cells_of_map(m: &Map, what: &str) -> Result<Cells> {
    let (dtype, nodata) = type_of(&m.data);
    cells_of(&m.data, &m.grid, what, dtype, nodata)
}

/// A layer of rasters on disk, with the type and NoData of its file.
fn cells_of_raster(r: &Rasters, layer: usize, what: &str) -> Result<Cells> {
    let l = &r.layers[layer];
    let dtype = r.images[l.image].meta().dtype;
    cells_of(&r.read(layer)?, r.grid_of(layer), what, dtype, l.nodata)
}

/// The raster of a port: of a file (its band chosen, the first by default) or a computed map.
fn cells_of_port(args: &Args, port: &str, what: &str) -> Result<Cells> {
    match args.get(port) {
        Some(Value::Raster(r)) => cells_of_raster(r, r.chosen, what),
        _ => cells_of_map(args.map(port)?, what),
    }
}

/// The raster of a habitat in habitat_maps, by the name of its layer (None: no layer of that name).
fn habitat_map(args: &Args, id: &str, what: &str) -> Result<Option<Cells>> {
    Ok(match args.get("habitat_maps") {
        None => None,
        Some(Value::Raster(r)) => match r.layers.iter().position(|l| l.name == id) {
            Some(k) => Some(cells_of_raster(r, k, what)?),
            None => None,
        },
        Some(v @ Value::Map(m)) if crate::files::layer_name(v) == Some(id) => Some(cells_of_map(m, what)?),
        Some(Value::Map(_)) => None,
        Some(_) => {
            let s = args.stack("habitat_maps")?;
            match s.keys.iter().position(|k| matches!(k, Key::Name(n) if n == id) || k.to_string() == id) {
                Some(k) => {
                    let (dtype, nodata) = type_of(&s.layers[k]);
                    Some(cells_of(&s.layers[k], &s.grid, what, dtype, nodata)?)
                }
                None => None,
            }
        }
    })
}

/// A target of gdal.Warp: its bounds, cell size and size.
struct Target {
    te: [f64; 4],
    res: [f64; 2],
    nx: usize,
    ny: usize,
}

impl Target {
    /// pygeoprocessing.warp_raster's target_bb fitted to the pixel size, as gdal.Warp then makes it.
    fn new(bb: [f64; 4], px: [f64; 2]) -> Target {
        let count = |span: f64, p: f64| {
            let mut n = (span / p).abs() as usize;
            if ((n as f64 * p).abs() - span).abs() > 1e-8 {
                n += 1;
            }
            n.max(1)
        };
        let (n, m) = (count(bb[2] - bb[0], px[0]), count(bb[3] - bb[1], px[1]));
        let maxx = bb[0] + (px[0] * n as f64).abs();
        let maxy = bb[1] + (px[1] * m as f64).abs();
        let res = [px[0].abs(), px[1].abs()];
        let nx = ((maxx - bb[0] + res[0] / 2.0) / res[0]) as usize; // gdalwarp -te -tr
        let ny = (((maxy - bb[1]).abs() + res[1] / 2.0) / res[1]) as usize;
        Target { te: [bb[0], bb[1], maxx, maxy], res, nx, ny }
    }

    fn gt(&self) -> [f64; 6] {
        [self.te[0], self.res[0], 0.0, self.te[3], 0.0, -self.res[1]]
    }
}

/// A folder of the warps' files, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("terraflux-coastal-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| Error::msg(format!("{}: {e}", dir.display())))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// gdal.Warp, bilinear, onto the target in `crs`: the source's type and NoData kept (0 where there is no source
/// of a raster without NoData).
fn warp(src: &Cells, to: &Target, crs: &str) -> Result<Cells> {
    let dir = Scratch::new()?;
    let (from, into) = (dir.0.join("in.tif"), dir.0.join("out.tif"));
    let fill = src.nodata.unwrap_or(f64::NAN);
    let mut grid = Grid::new(src.nx, src.ny);
    grid.transform = src.gt;
    let data = src.values.iter().map(|&v| if v.is_nan() { fill } else { v }).collect();
    let raster = Raster { grid, bands: vec![Band { name: None, data }], dtype: src.dtype, nodata: src.nodata };
    raster.write(&from).map_err(|e| Error::msg(format!("{}: {e}", from.display())))?;
    // one coordinate system written two ways is not to be transformed
    let source = if same(Some(&src.crs), Some(crs))? { crs } else { &src.crs };
    let mut a: Vec<String> = ["-r", "bilinear", "-s_srs", source, "-t_srs", crs, "-te"].map(String::from).to_vec();
    a.extend(to.te.iter().map(f64::to_string));
    a.push("-tr".into());
    a.extend(to.res.iter().map(f64::to_string));
    a.extend(["-wo".into(), format!("NUM_THREADS={}", threads())]);
    terraflux_gdal::warp(&[Path::new(&from)], &into, &a).map_err(gdal_err)?;
    let out = Raster::read(&into).map_err(|e| Error::msg(format!("{}: {e}", into.display())))?;
    if out.grid.width != to.nx || out.grid.height != to.ny {
        return Err(Error::msg(format!(
            "GDAL made {} x {} cells, not {} x {}",
            out.grid.width, out.grid.height, to.nx, to.ny
        )));
    }
    let values = out.bands[0]
        .data
        .iter()
        .map(|&v| match src.nodata {
            Some(nd) if v == nd => f64::NAN,
            None if v.is_nan() => 0.0,
            _ => v,
        })
        .collect();
    Ok(Cells { values, gt: to.gt(), nx: to.nx, ny: to.ny, dtype: src.dtype, nodata: src.nodata, crs: crs.to_string() })
}

/// InVEST's clip_and_project_raster: the raster clipped (bilinear, its own CRS and pixel size) to the box (given in
/// `crs`), then warped (bilinear) to `crs`.
fn clip_project(src: &Cells, bb: [f64; 4], crs: &str, res: f64) -> Result<Cells> {
    let px = [src.gt[1], src.gt[5]];
    let first = Target::new(transform_bbox(bb, Some(crs), Some(&src.crs))?, px);
    let w1 = warp(src, &first, &src.crs)?;
    let gt1 = w1.gt;
    let xb = [gt1[0], gt1[0] + w1.nx as f64 * gt1[1] + w1.ny as f64 * gt1[2]];
    let yb = [gt1[3], gt1[3] + w1.nx as f64 * gt1[4] + w1.ny as f64 * gt1[5]];
    let bb1 = [xb[0].min(xb[1]), yb[0].min(yb[1]), xb[0].max(xb[1]), yb[0].max(yb[1])];
    let tpx = if terraflux_gdal::is_geographic(&src.crs).map_err(gdal_err)? {
        [res, -res]
    } else {
        let units = terraflux_gdal::linear_units(&src.crs).map_err(gdal_err)?;
        [px[0] * units, px[1] * units]
    };
    let second = Target::new(transform_bbox(bb1, Some(&src.crs), Some(crs))?, tpx);
    if same(Some(&src.crs), Some(crs))? && second.gt() == gt1 && (second.nx, second.ny) == (w1.nx, w1.ny) {
        return Ok(w1); // the same grid: gdal.Warp copies the values
    }
    warp(&w1, &second, crs)
}

/// The cells as the C++ kernels take them: float32 or float64 (the other empty), and their NoData.
struct Kernel {
    f32s: Vec<f32>,
    f64s: Vec<f64>,
    has_nodata: bool,
    nodata: f64,
    /// Whether NoData is tested exactly (integers), not as numpy.isclose.
    exact: bool,
}

fn kernel_of(c: &Cells, values: &[f64]) -> Kernel {
    if c.dtype.is_float() {
        let has_nodata = c.nodata.is_some_and(|n| !n.is_nan());
        let nodata = if has_nodata { c.nodata.unwrap() } else { 0.0 };
        let (mut f32s, mut f64s) = (Vec::new(), Vec::new());
        if c.dtype == DataType::F32 {
            f32s = values.iter().map(|&v| v as f32).collect();
        } else {
            f64s = values.to_vec();
        }
        Kernel { f32s, f64s, has_nodata, nodata, exact: false }
    } else {
        let has_nodata = c.nodata.is_some() || values.iter().any(|v| v.is_nan());
        let nodata = c.nodata.unwrap_or_else(|| c.dtype.range().0);
        let f64s = values.iter().map(|&v| if v.is_nan() { nodata } else { v }).collect();
        Kernel { f32s: Vec::new(), f64s, has_nodata, nodata, exact: true }
    }
}

/// The sum, count (-1: off the raster) and whether any is not 0 of the valid cells within the radius of each
/// point: pygeoprocessing's dichotomous kernel of InVEST's _aggregate_raster_values_in_radius.
fn aggregate(points: &[f64], c: &Cells, values: &[f64], radius: f64) -> Result<(Vec<f64>, Vec<i64>, Vec<u8>)> {
    let d = (radius / c.gt[1]).abs() as i64;
    let kernel: Vec<u8> =
        (-d..=d).flat_map(|y| (-d..=d).map(move |x| u8::from((y as f64).hypot(x as f64) <= d as f64))).collect();
    let k = kernel_of(c, values);
    let n = points.len() / 2;
    let (mut sum, mut count, mut nonzero) = (vec![0.0; n], vec![0i64; n], vec![0u8; n]);
    ffi::serv_coastal_aggregate(
        points,
        &k.f32s,
        &k.f64s,
        c.ny as i64,
        c.nx as i64,
        &c.gt,
        k.has_nodata,
        k.nodata,
        k.exact,
        &kernel,
        2 * d + 1,
        d,
        &mut sum,
        &mut count,
        &mut nonzero,
        threads(),
    )?;
    Ok((sum, count, nonzero))
}

/// numpy.mean of the valid cells within the radius (float32 for float32 rasters), NaN for none.
fn means(points: &[f64], c: &Cells, values: &[f64], radius: f64) -> Result<Vec<f64>> {
    let (sum, count, _) = aggregate(points, c, values, radius)?;
    Ok(sum
        .iter()
        .zip(&count)
        .map(|(&s, &n)| {
            if n <= 0 {
                f64::NAN
            } else if c.dtype == DataType::F32 {
                f64::from(s as f32 / n as f32)
            } else {
                s / n as f64
            }
        })
        .collect())
}

// -- the steps ------------------------------------------------------------------------------------------------

/// InVEST's prepare_landmass_line_index_and_interpolate_shore_points: the exterior edges of the landmass (all, for
/// the rays; x0, y0, x1, y1) and the points every `res` along those in the area of interest.
fn shore(aoi: &Geometry, land: &Geometry, res: f64) -> Result<(Vec<f64>, Vec<[f64; 2]>)> {
    let (mut segments, mut points) = (Vec::new(), Vec::new());
    for polygon in land.polygons() {
        let Some(ring) = polygon.first().filter(|r| !r.is_empty()) else { continue };
        let start = ring[0];
        let mut seq = vec![start];
        seq.extend(ring[1..].iter().filter(|p| **p != start));
        // only edges of length 0 are left out (InVEST: numpy.isclose(..., rtol=1e-7), see the library's docs)
        let edges: Vec<[[f64; 2]; 2]> =
            (0..seq.len()).map(|i| [seq[i], seq[(i + 1) % seq.len()]]).filter(|e| e[0] != e[1]).collect();
        segments.extend(edges.iter().flat_map(|e| [e[0][0], e[0][1], e[1][0], e[1][1]]));
        let pieces = geos::lines_within(aoi, &edges).map_err(gdal_err)?;
        let merged = geos::line_merge(&pieces).map_err(gdal_err)?;
        points.extend(geos::points_along(&merged, res).map_err(gdal_err)?);
    }
    Ok((segments, points))
}

/// The `k` nearest of `tree` to each point, nearest first, with their distances.
fn nearest(tree: &[[f64; 2]], points: &[[f64; 2]], k: usize) -> Vec<Vec<(usize, f64)>> {
    let mut order: Vec<usize> = (0..tree.len()).filter(|&i| tree[i][0].is_finite() && tree[i][1].is_finite()).collect();
    order.sort_by(|&a, &b| tree[a][0].total_cmp(&tree[b][0]));
    let k = k.min(order.len());
    points
        .iter()
        .map(|p| {
            let mut best: Vec<(f64, usize)> = Vec::with_capacity(k + 1);
            let mid = order.partition_point(|&i| tree[i][0] < p[0]);
            // outwards along x, until the difference in x alone is farther than the k-th
            for side in [&mut (mid..order.len()) as &mut dyn Iterator<Item = usize>, &mut (0..mid).rev()] {
                for j in side {
                    let i = order[j];
                    let (dx, dy) = (tree[i][0] - p[0], tree[i][1] - p[1]);
                    if best.len() == k && best.last().is_some_and(|b| dx * dx > b.0) {
                        break;
                    }
                    let d2 = dx * dx + dy * dy;
                    let at = best.partition_point(|b| b.0 < d2 || (b.0 == d2 && b.1 < i));
                    if at < k {
                        best.insert(at, (d2, i));
                        best.truncate(k);
                    }
                }
            }
            best.into_iter().map(|(d2, i)| (i, d2.sqrt())).collect()
        })
        .collect()
}

/// numpy.average of the neighbours closer than `max_dist`, weighed by `max_dist` - distance, the sums in order of
/// nearness; none when no neighbour is that close.
fn weighted(columns: &[Vec<f64>], near: &[(usize, f64)], max_dist: f64) -> Option<Vec<f64>> {
    let mut num = vec![0.0; columns.len()];
    let mut den = 0.0;
    let mut started = false;
    for &(i, d) in near.iter().filter(|n| n.1 < max_dist) {
        let w = max_dist - d;
        for (s, c) in num.iter_mut().zip(columns) {
            *s = if started { *s + c[i] * w } else { c[i] * w };
        }
        den = if started { den + w } else { w };
        started = true;
    }
    started.then(|| num.into_iter().map(|s| s / den).collect())
}

/// compute_wave_height and compute_wave_period of InVEST, from the wind speed, the fetch and the depth.
fn wave_height_period(un: f64, fetch: f64, depth: f64) -> (f64, f64) {
    let un = if un < 1.0 { 1.0 } else { un };
    let g = 9.81;
    let dn = -depth;
    let un2 = un.powf(2.0);
    let ds = g * dn / un2;
    let fs = g * fetch / un2;
    let a = (0.343 * ds.powf(1.14)).tanh();
    let b = (4.41e-4 * fs.powf(0.79) / a).tanh();
    let h = (0.24 * un2 / g) * (a * b).powf(0.572);
    let a = (0.1 * ds.powf(2.01)).tanh();
    let b = (2.77e-7 * fs.powf(1.45) / a).tanh();
    (h, 7.69 * un / g * (a * b).powf(0.187))
}

/// InVEST's _bin_values_to_percentiles: ranks 1 to 5 by the quintiles of the values (NaN for NaN).
fn bin(values: &[f64], invert: bool) -> Vec<f64> {
    let base: Vec<f64> = values.iter().map(|&v| if invert { -v } else { v }).collect();
    let mut sorted: Vec<f64> = base.iter().copied().filter(|v| !v.is_nan()).collect();
    sorted.sort_by(f64::total_cmp);
    // numpy.nanpercentile (linear)
    let percentiles: Vec<f64> = [20.0, 40.0, 60.0, 80.0, 100.0]
        .iter()
        .map(|p| {
            if sorted.is_empty() {
                return f64::NAN;
            }
            let at = (sorted.len() - 1) as f64 * (p / 100.0);
            let below = at.floor() as usize;
            let (a, b) = (sorted[below], sorted[(below + 1).min(sorted.len() - 1)]);
            let t = at - below as f64;
            if t >= 0.5 { b - (b - a) * (1.0 - t) } else { a + (b - a) * t }
        })
        .collect();
    base.iter()
        .map(|&v| {
            // numpy.searchsorted (left): the percentiles below the value, NaN past them all
            let k = percentiles.iter().filter(|&&p| p < v || (v.is_nan() && !p.is_nan())).count();
            if v.is_nan() || k >= percentiles.len() { f64::NAN } else { (k + 1) as f64 }
        })
        .collect()
}

/// InVEST's _calc_Rhab of a point's habitat ranks, with Python's arithmetic.
fn r_hab(ranks: &[f64]) -> f64 {
    if ranks.is_empty() {
        return 5.0;
    }
    if ranks.iter().any(|r| r.is_nan()) {
        return f64::NAN;
    }
    let (mut sum_sq, mut min_rank) = (0.0, 5.0f64);
    for &r in ranks {
        min_rank = min_rank.min(r);
        sum_sq += (5.0 - r).powf(2.0);
    }
    if sum_sq > 0.0 {
        let worst = 5.0 - min_rank;
        (4.8 - 0.5 * ((1.5 * worst).powf(2.0) + sum_sq - worst.powf(2.0)).powf(0.5)).max(1.0)
    } else {
        5.0
    }
}

/// A habitat of the settings: its file (none: in habitat_polygons or habitat_maps).
struct Habitat {
    id: String,
    path: Option<String>,
    rank: i64,
    distance: f64,
}

/// The habitats: a list of {id, rank, distance, path}, or InVEST's habitat table (a file; its relative paths are
/// taken from its folder when they are there).
fn habitats_of(args: &Args) -> Result<Vec<Habitat>> {
    let wrong = || {
        Error::msg(
            "habitats is InVEST's table (id, path, rank, protection distance (m)) or a list of \
             {id, rank, distance, path}",
        )
    };
    let mut folder = None;
    let rows: Vec<serde_json::Map<String, serde_json::Value>> = match args.params.get("habitats").ok_or_else(wrong)? {
        serde_json::Value::String(path) => {
            let path = path.trim();
            let text = std::fs::read_to_string(path).map_err(|e| Error::msg(format!("{path}: {e}")))?;
            folder = Path::new(path).parent().map(Path::to_path_buf);
            let t = text_table(text.trim_start_matches('\u{feff}'));
            let head: Vec<String> =
                t.first().map(|h| h.iter().map(|c| c.trim().to_lowercase()).collect()).unwrap_or_default();
            let has = |k: &str| head.iter().any(|c| c == k);
            if !has("id") || !has("rank") || !(has("protection distance (m)") || has("distance")) {
                return Err(Error::msg(HABITAT_COLUMNS));
            }
            t.iter()
                .skip(1)
                .map(|r| head.iter().cloned().zip(r.iter().map(|x| serde_json::Value::String(x.clone()))).collect())
                .collect()
        }
        serde_json::Value::Array(a) => a
            .iter()
            .map(|r| {
                r.as_object()
                    .map(|o| o.iter().map(|(k, v)| (k.trim().to_lowercase(), v.clone())).collect())
                    .ok_or_else(wrong)
            })
            .collect::<Result<_>>()?,
        _ => return Err(wrong()),
    };
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let text = |k: &str| match r.get(k) {
            Some(serde_json::Value::String(s)) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
            Some(v) if !v.is_null() => Some(v.to_string()),
            _ => None,
        };
        let id = text("id").ok_or_else(|| Error::msg(HABITAT_COLUMNS))?;
        let num = |v: Option<String>| -> Result<f64> {
            let v =
                v.ok_or_else(|| Error::msg(format!("habitat '{id}': give its data, rank and protection distance")))?;
            v.parse().map_err(|_| Error::msg(format!("habitat '{id}': {v:?} is not a number")))
        };
        let rank = num(text("rank"))?.trunc() as i64;
        let distance = num(text("protection distance (m)").or_else(|| text("distance")))?;
        if !(1..=5).contains(&rank) {
            return Err(Error::msg(format!("habitat '{id}': the rank goes from 1 to 5, got {rank}")));
        }
        if distance.is_nan() || distance < 0.0 {
            return Err(Error::msg(format!("habitat '{id}': the protection distance must be >= 0")));
        }
        let path = text("data").or_else(|| text("path")).map(|p| match &folder {
            Some(d) if Path::new(&p).is_relative() && d.join(&p).exists() => d.join(&p).to_string_lossy().into_owned(),
            _ => p,
        });
        out.push(Habitat { id, path, rank, distance });
    }
    Ok(out)
}

/// A habitat's data: polygons or a raster.
enum Data {
    Polygons(Vec<Geometry>, Option<String>),
    Raster(Cells),
}

fn habitat_data(args: &Args, h: &Habitat) -> Result<Data> {
    let what = format!("habitat '{}'", h.id);
    if let Some(path) = &h.path {
        let ext = Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        const RASTERS: [&str; 10] = ["tif", "tiff", "vrt", "img", "asc", "nc", "jp2", "bil", "hgt", "grd"];
        return Ok(if RASTERS.contains(&ext.as_str()) {
            let r = Rasters::open(path, None, None)?;
            Data::Raster(cells_of_raster(&r, r.chosen, &what)?)
        } else {
            let v = terraflux_gdal::read_vector(path, None).map_err(gdal_err)?;
            Data::Polygons(v.geometries, v.crs)
        });
    }
    if args.get("habitat_polygons").is_some() {
        let v = crate::vector::vector_of(args, "habitat_polygons")?;
        let ids: Vec<String> = match v.attributes.iter().find(|(n, _)| n.to_lowercase() == "id") {
            Some((_, Column::Texts(t))) => t.iter().map(|s| s.trim().to_string()).collect(),
            Some((_, Column::Numbers(x))) => x.iter().map(f64::to_string).collect(),
            None => return Err(Error::msg("the habitat polygons lack the field 'id'")),
        };
        let keep: Vec<usize> = (0..v.len()).filter(|&i| ids[i] == h.id).collect();
        if !keep.is_empty() {
            return Ok(Data::Polygons(v.select(&keep).geometries, v.crs.clone()));
        }
    }
    if let Some(cells) = habitat_map(args, &h.id, &what)? {
        return Ok(Data::Raster(cells));
    }
    Err(Error::msg(format!("{what}: give its data, rank and protection distance")))
}

/// Points with columns, in the area of interest's coordinate system.
fn point_layer(xy: &[[f64; 2]], crs: &str, attributes: Vec<(String, Column)>) -> Value {
    Value::Vector(Arc::new(Vector {
        geometries: xy.iter().map(|&p| Geometry::Point(p)).collect(),
        attributes,
        crs: Some(crs.to_string()),
    }))
}

fn numbers(name: &str, v: &[f64]) -> (String, Column) {
    (name.to_string(), Column::Numbers(v.to_vec()))
}

fn map_of(c: &Cells, values: Vec<f64>, wkt: &str) -> Value {
    let mut grid = Grid::new(c.nx, c.ny);
    grid.transform = c.gt;
    grid.geo.wkt = Some(wkt.to_string());
    Value::Map(Map::new(Arc::new(grid), values))
}

/// numpy.minimum and numpy.maximum: NaN stays.
fn np_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || a < b { a } else { b }
}

fn np_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b { a } else { b }
}

fn coastal(args: &Args) -> Result<Outputs> {
    let number = |k: &str| args.opt_param::<f64>(k);
    let (Some(res), Some(fetch), Some(dem_radius)) =
        (number("model_resolution")?, number("max_fetch_distance")?, number("dem_averaging_radius")?)
    else {
        return Err(Error::msg("give the model_resolution, max_fetch_distance and dem_averaging_radius"));
    };
    if !(res > 0.0 && fetch > 0.0 && dem_radius >= 0.0) {
        return Err(Error::msg("model_resolution and max_fetch_distance must be > 0, dem_averaging_radius >= 0"));
    }
    let fill = number("geomorphology_fill_value")?;
    let population_radius = number("population_radius")?;
    let slr_field = args.opt_param::<String>("slr_field")?.filter(|f| !f.trim().is_empty());
    if args.get("geomorphology").is_some() != fill.is_some() {
        return Err(Error::msg("give geomorphology and geomorphology_fill_value together"));
    }
    if args.get("population").is_some() != population_radius.is_some() {
        return Err(Error::msg("give population and population_radius together"));
    }
    if args.get("slr").is_some() != slr_field.is_some() {
        return Err(Error::msg("give slr and slr_field together"));
    }
    let habitats = habitats_of(args)?;
    let vector = |port: &str| crate::vector::vector_of(args, port);

    let aoi = vector("aoi")?;
    let projected = "the area of interest must be in a projected CRS, in metres";
    let crs = aoi.crs.clone().ok_or_else(|| Error::msg(projected))?;
    let crs = crs.as_str();
    if terraflux_gdal::is_geographic(crs).map_err(gdal_err)? {
        return Err(Error::msg(projected));
    }
    if terraflux_gdal::linear_units(crs).map_err(gdal_err)? != 1.0 {
        return Err(Error::msg("the area of interest must be in a projected CRS in metres"));
    }
    let wkt = terraflux_gdal::crs_wkt(crs).map_err(gdal_err)?;
    let shoreline = || {
        Error::msg("no shoreline was found within the area of interest: the landmass must have some edges within it")
    };
    let mut bb = aoi.bounds().ok_or_else(shoreline)?;
    let pad = fetch + res;
    bb = [bb[0] - pad, bb[1] - pad, bb[2] + pad, bb[3] + pad];

    // the landmass clipped to the area plus the fetch, in the AOI's CRS
    let land = vector("landmass")?;
    let land_crs = land.crs.as_deref();
    let geoms = geos::valid_or_buffered(&nonempty(&land.geometries)).map_err(gdal_err)?;
    let window = rectangle(transform_bbox(bb, Some(crs), land_crs)?);
    let clipped = nonempty(&geos::clip(&geoms, &window, true).map_err(gdal_err)?);
    let clipped = geos::valid_or_buffered(&transform_geoms(clipped, land_crs, crs)?).map_err(gdal_err)?;
    let union = geos::union(&clipped).map_err(gdal_err)?;

    let area = geos::valid_or_buffered(&nonempty(&aoi.geometries)).map_err(gdal_err)?;
    let area = geos::union(&area).map_err(gdal_err)?;
    let (segments, xy) = shore(&area, &union, res)?;
    let n = xy.len();
    if n == 0 {
        return Err(shoreline());
    }
    let ids: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let flat: Vec<f64> = xy.concat();

    // fetch rays and the bathymetry along them
    let deltas: Vec<[f64; 2]> = (0..16)
        .map(|k| {
            let compass = f64::from(k) / 16.0 * 360.0;
            let cart = -(compass - 90.0);
            [(cart * std::f64::consts::PI / 180.0).cos(), (cart * std::f64::consts::PI / 180.0).sin()]
        })
        .collect();
    let origins: Vec<[f64; 2]> =
        xy.iter().flat_map(|p| deltas.iter().map(move |d| [p[0] + d[0] * 1.0, p[1] + d[1] * 1.0])).collect();
    let on_land: Vec<u8> =
        geos::points_intersect(&union, &origins).map_err(gdal_err)?.into_iter().map(u8::from).collect();
    let rays = ffi::serv_coastal_rays(&flat, &on_land, &deltas.concat(), fetch, &segments, threads())?;
    let (fdist, ends) = rays.split_at(n * 16);

    let bathy = clip_project(&cells_of_port(args, "bathymetry", "the bathymetry")?, bb, crs, res)?;
    let negative: Vec<f64> = bathy.values.iter().map(|&v| if v < 0.0 { v } else { f64::NAN }).collect();
    let water: Vec<usize> = (0..n * 16).filter(|&o| on_land[o] == 0).collect();
    let starts: Vec<f64> = water.iter().flat_map(|&o| origins[o]).collect();
    let stops: Vec<f64> = water.iter().flat_map(|&o| [ends[2 * o], ends[2 * o + 1]]).collect();
    let mut depth = vec![0.0; water.len()];
    let k = kernel_of(&bathy, &negative);
    let status = ffi::serv_coastal_ray_depth(
        &starts,
        &stops,
        &k.f32s,
        &k.f64s,
        bathy.ny as i64,
        bathy.nx as i64,
        &bathy.gt,
        k.has_nodata,
        k.nodata,
        &mut depth,
        threads(),
    )?;
    if status >= 0 {
        return Err(Error::msg(
            "failed to read the bathymetry along a fetch ray: does the bathymetry cover the area of the fetch rays?",
        ));
    }
    if status <= -2 {
        return Err(Error::msg("searched the entire bathymetry raster for valid values and found none"));
    }
    let mut fdepth = vec![f64::NAN; n * 16];
    for (&o, &d) in water.iter().zip(&depth) {
        fdepth[o] = d;
    }

    // Wave Watch III at the shore, wind and waves
    let w = vector("wwiii")?;
    let names: Vec<(&String, &Column)> =
        w.attributes.iter().filter(|(c, _)| c != "I" && c != "J").map(|(c, v)| (c, v)).collect();
    let lower: std::collections::BTreeMap<String, usize> =
        names.iter().enumerate().map(|(i, (c, _))| (c.to_lowercase(), i)).collect();
    let need: Vec<String> = WWIII.iter().flat_map(|p| SECTORS.iter().map(move |d| format!("{p}{d}"))).collect();
    let missing: Vec<String> =
        need.iter().filter(|c| !lower.contains_key(&c.to_lowercase())).map(|c| format!("'{c}'")).collect();
    if !missing.is_empty() {
        return Err(Error::msg(format!(
            "the Wave Watch III points lack the field(s) [{}]{}",
            missing[..missing.len().min(5)].join(", "),
            if missing.len() > 5 { "..." } else { "" }
        )));
    }
    let wcrs = w.crs.as_deref();
    let max_dist = match wcrs {
        Some(c) if !terraflux_gdal::is_geographic(c).map_err(gdal_err)? => 210000.0,
        _ => 3.0,
    };
    let mut at_wwiii = xy.clone();
    transform_points(&mut at_wwiii, Some(crs), wcrs)?;
    let columns: Vec<Vec<f64>> = names.iter().map(|(_, c)| c.numbers()).collect();
    let mut wvals = vec![vec![0.0; n]; names.len()];
    for (i, near) in nearest(&xy_of(w)?, &at_wwiii, 3).iter().enumerate() {
        let avg = weighted(&columns, near, max_dist).ok_or_else(|| {
            Error::msg(
                "no Wave Watch III point was found near the area of interest: is it far outside the coverage of the \
                 Wave Watch III points?",
            )
        })?;
        for (c, v) in wvals.iter_mut().zip(avg) {
            c[i] = v;
        }
    }
    let field = |prefix: &str, d: i32| -> &Vec<f64> { &wvals[lower[&format!("{prefix}{d}").to_lowercase()]] };

    let mut rei = vec![0.0; n];
    for (k, &d) in SECTORS.iter().enumerate() {
        let (pct, v) = (field("REI_PCT", d), field("REI_V", d));
        for i in 0..n {
            rei[i] += fdist[i * 16 + k] * pct[i] * v[i];
        }
    }
    let (mut e_ocean, mut e_local) = (vec![0.0; n], vec![0.0; n]);
    let (mut hmin, mut hmax) = (vec![f64::INFINITY; n], vec![f64::NEG_INFINITY; n]);
    let (mut tmin, mut tmax) = (vec![f64::INFINITY; n], vec![f64::NEG_INFINITY; n]);
    let mut any_ray = vec![false; n];
    for (k, &d) in SECTORS.iter().enumerate() {
        let (power, share) = (field("WavP_", d), field("WavPPCT", d));
        let (pct, wind) = (field("REI_PCT", d), field("V10PCT_", d));
        for i in 0..n {
            let fd = fdist[i * 16 + k];
            // numpy.isclose(fd, fetch): the ray reaches the open ocean
            if (fd - fetch).abs() <= 1e-8 + 1e-5 * fetch.abs() {
                e_ocean[i] += power[i] * share[i];
            }
            if fd > 0.0 {
                let dep = fdepth[i * 16 + k];
                let (h, t) = wave_height_period(wind[i], fd, if dep.is_nan() { -1.0 } else { dep });
                e_local[i] += 0.5 * h.powf(2.0) * t * pct[i];
                hmin[i] = np_min(hmin[i], h);
                hmax[i] = np_max(hmax[i], h);
                tmin[i] = np_min(tmin[i], t);
                tmax[i] = np_max(tmax[i], t);
                any_ray[i] = true;
            }
        }
    }
    for a in [&mut hmin, &mut hmax, &mut tmin, &mut tmax] {
        a.iter_mut().zip(&any_ray).filter(|(_, any)| !**any).for_each(|(v, _)| *v = f64::NAN);
    }
    // Python's max(ocean, local)
    let wave: Vec<f64> = e_ocean.iter().zip(&e_local).map(|(&o, &l)| if l > o { l } else { o }).collect();
    let diff: Vec<f64> = e_ocean.iter().zip(&e_local).map(|(o, l)| o - l).collect();
    let kind: Vec<String> = diff
        .iter()
        .map(|&d| {
            if d > 0.0 {
                "ocean"
            } else if d < 0.0 {
                "local"
            } else {
                ""
            }
            .to_string()
        })
        .collect();

    // surge: distance to the shelf contour
    let shelf = vector("shelf_contour")?;
    let shelf_crs = shelf.crs.as_deref();
    let sbb = xy.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
        [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
    });
    let around = |d: f64| [sbb[0] - d, sbb[1] - d, sbb[2] + d, sbb[3] + d];
    let sclip = rectangle(transform_bbox(around(MAX_SURGE), Some(crs), shelf_crs)?);
    let sg = nonempty(&geos::clip(&nonempty(&shelf.geometries), &sclip, false).map_err(gdal_err)?);
    let shelf_union = geos::line_merge(&transform_geoms(sg, shelf_crs, crs)?).map_err(gdal_err)?;
    if matches!(shelf_union, Geometry::Empty) {
        return Err(Error::msg("no part of the shelf contour is within 1500 km of the area of interest"));
    }
    let surge = geos::distances(&xy, &shelf_union).map_err(gdal_err)?;

    // relief
    let dem = clip_project(&cells_of_port(args, "dem", "the DEM")?, around(dem_radius), crs, res)?;
    let positive: Vec<f64> = dem.values.iter().map(|&v| if v.is_nan() || v > 0.0 { v } else { 0.0 }).collect();
    let relief = means(&flat, &dem, &positive, dem_radius)?;

    // habitats
    let mut ranks = Vec::with_capacity(habitats.len());
    for h in &habitats {
        let hbb = around(h.distance);
        let rank = h.rank as f64;
        let r: Vec<f64> = match habitat_data(args, h)? {
            Data::Polygons(geometries, hcrs) => {
                // InVEST's search_for_vector_habitat: rank where a polygon lies within the distance of the point
                let hcrs = hcrs.as_deref();
                let window = rectangle(transform_bbox(hbb, Some(crs), hcrs)?);
                let g = geos::valid_or_buffered(&nonempty(&geometries)).map_err(gdal_err)?;
                let g = nonempty(&geos::clip(&g, &window, false).map_err(gdal_err)?);
                let g = transform_geoms(g, hcrs, crs)?;
                let near = geos::within_distance(&xy, &g, h.distance).map_err(gdal_err)?;
                near.into_iter().map(|n| if n { rank } else { 5.0 }).collect()
            }
            Data::Raster(cells) => {
                let c = clip_project(&cells, hbb, crs, res)?;
                let (_, count, nonzero) = aggregate(&flat, &c, &c.values, h.distance)?;
                count
                    .iter()
                    .zip(&nonzero)
                    .map(|(&n, &any)| {
                        if n < 0 {
                            f64::NAN
                        } else if any != 0 {
                            rank
                        } else {
                            5.0
                        }
                    })
                    .collect()
            }
        };
        ranks.push(r);
    }
    let rhab: Vec<f64> = (0..n).map(|i| r_hab(&ranks.iter().map(|r| r[i]).collect::<Vec<_>>())).collect();
    let mut protection = Table::new(
        std::iter::once("shore_id".to_string())
            .chain(habitats.iter().map(|h| h.id.clone()))
            .chain(std::iter::once("R_hab".to_string()))
            .collect(),
    );
    protection.rows = (0..n)
        .map(|i| std::iter::once(ids[i]).chain(ranks.iter().map(|r| r[i])).chain(std::iter::once(rhab[i])).collect())
        .collect();

    let mut out = Outputs::new();

    // geomorphology
    let mut geo_vals = None;
    if let Some(fill) = fill {
        let g = vector("geomorphology")?;
        let rank = column(g, "RANK", "the geomorphology")?;
        let keep: Vec<usize> = (0..g.len()).filter(|&i| !matches!(g.geometries[i], Geometry::Empty)).collect();
        let lines = transform_geoms(g.select(&keep).geometries, g.crs.as_deref(), crs)?;
        let ok = geos::valid(&lines).map_err(gdal_err)?;
        let (mut gg, mut rk) = (Vec::new(), Vec::new());
        for ((line, ok), &i) in lines.into_iter().zip(ok).zip(&keep) {
            if ok {
                gg.push(line);
                rk.push(rank[i]);
            }
        }
        let mut values = vec![fill; n];
        let mut found = vec![false; n];
        if !gg.is_empty() {
            let points: Vec<Geometry> = xy.iter().map(|&p| Geometry::Point(p)).collect();
            let buffers = terraflux_gdal::buffer(&points, res / 2.0, 30).map_err(gdal_err)?;
            let index = geos::GeosIndex::new(&gg).map_err(gdal_err)?;
            let pairs = index.pairs(&buffers, geos::Predicate::Intersects, None).map_err(gdal_err)?;
            for chunk in pairs.chunk_by(|a, b| a.0 == b.0) {
                // the mean of the distinct ranks near the point
                let mut set: Vec<f64> = chunk.iter().map(|&(_, j)| rk[j]).collect();
                set.sort_by(f64::total_cmp);
                set.dedup();
                let i = chunk[0].0;
                values[i] = set.iter().sum::<f64>() / set.len() as f64;
                found[i] = true;
            }
        }
        let lost: Vec<usize> = (0..n).filter(|&i| !found[i]).collect();
        let lost_xy: Vec<[f64; 2]> = lost.iter().map(|&i| xy[i]).collect();
        let lost_ids: Vec<f64> = lost.iter().map(|&i| ids[i]).collect();
        out.insert("missing_geomorphology".into(), point_layer(&lost_xy, crs, vec![numbers("shore_id", &lost_ids)]));
        geo_vals = Some(values);
    }

    // sea-level rise
    let mut slr_vals = None;
    if let Some(name) = &slr_field {
        let s = vector("slr")?;
        let values = vec![column(s, name, "the sea-level rise points")?];
        let mut sxy = xy_of(s)?;
        transform_points(&mut sxy, s.crs.as_deref(), Some(crs))?;
        let near = nearest(&sxy, &xy, 2);
        slr_vals = Some(
            near.iter().map(|near| weighted(&values, near, MAX_SLR).map_or(f64::NAN, |v| v[0])).collect::<Vec<_>>(),
        );
    }

    // population
    let mut pop_vals = None;
    if let Some(radius) = population_radius {
        let c = clip_project(&cells_of_port(args, "population", "the population")?, around(radius), crs, res)?;
        let area = (c.gt[1] * c.gt[5]).abs() / 1e6;
        let density: Vec<f64> = means(&flat, &c, &c.values, radius)?
            .into_iter()
            .map(|v| if c.dtype == DataType::F32 { f64::from(v as f32 / area as f32) } else { v / area })
            .collect();
        pop_vals = Some(density);
        out.insert("population".into(), map_of(&c, c.values.clone(), &wkt));
    }

    // ranks and exposure
    let mut last: Vec<(String, Vec<f64>)> = vec![("R_hab".into(), rhab)];
    let mut inter: Vec<(String, Column)> = vec![numbers("shore_id", &ids)];
    let variables = [
        ("R_wind", Some(&rei), true),
        ("R_wave", Some(&wave), true),
        ("R_surge", Some(&surge), true),
        ("R_relief", Some(&relief), true),
        ("R_geomorph", geo_vals.as_ref(), false),
        ("R_slr", slr_vals.as_ref(), true),
        ("population", pop_vals.as_ref(), false),
    ];
    for (name, values, to_bin) in variables {
        let Some(values) = values else { continue };
        if to_bin {
            last.push((name.into(), bin(values, name == "R_relief")));
            inter.push(numbers(&name[2..], values));
        } else {
            last.push((name.into(), values.clone()));
        }
    }
    let geometric_mean = |columns: &[&[f64]]| -> Vec<f64> {
        let power = 1.0 / columns.len() as f64;
        (0..n).map(|i| columns[1..].iter().fold(columns[0][i], |p, c| p * c[i]).powf(power)).collect()
    };
    let fives = vec![5.0; n];
    let all: Vec<&[f64]> = last.iter().filter(|(k, _)| k.starts_with("R_")).map(|(_, v)| v.as_slice()).collect();
    let others: Vec<&[f64]> = last
        .iter()
        .filter(|(k, _)| k.starts_with("R_") && k != "R_hab")
        .map(|(_, v)| v.as_slice())
        .chain(std::iter::once(fives.as_slice()))
        .collect();
    let exposure = geometric_mean(&all);
    let no_habitats = geometric_mean(&others);
    let role: Vec<f64> = exposure.iter().zip(&no_habitats).map(|(a, b)| (a - b).abs()).collect();
    let mut columns_out = vec![numbers("shore_id", &ids)];
    columns_out.extend(last.iter().map(|(k, v)| numbers(k, v)));
    columns_out.push(numbers("exposure", &exposure));
    columns_out.push(numbers("habitat_role", &role));
    columns_out.push(numbers("exposure_no_habitats", &no_habitats));
    out.insert("exposure".into(), point_layer(&xy, crs, columns_out));
    out.insert("intermediate".into(), point_layer(&xy, crs, inter));
    out.insert("habitat_protection".into(), Value::Table(protection));

    let mut fetch_columns = vec![numbers("shore_id", &ids)];
    for (k, (name, _)) in names.iter().enumerate() {
        if need.iter().any(|c| c.to_lowercase() == name.to_lowercase()) {
            fetch_columns.push(numbers(name, &wvals[k]));
        }
    }
    fetch_columns.push(numbers("REI", &rei));
    for (k, d) in SECTORS.iter().enumerate() {
        fetch_columns.push(numbers(&format!("fdist_{d}"), &(0..n).map(|i| fdist[i * 16 + k]).collect::<Vec<_>>()));
        fetch_columns.push(numbers(&format!("fdepth_{d}"), &(0..n).map(|i| fdepth[i * 16 + k]).collect::<Vec<_>>()));
    }
    out.insert("fetch".into(), point_layer(&xy, crs, fetch_columns));
    out.insert(
        "fetch_rays".into(),
        Value::Vector(Arc::new(Vector {
            geometries: water
                .iter()
                .map(|&o| Geometry::LineString(vec![origins[o], [ends[2 * o], ends[2 * o + 1]]]))
                .collect(),
            attributes: vec![
                numbers("fetch_dist", &water.iter().map(|&o| fdist[o]).collect::<Vec<_>>()),
                numbers("direction", &water.iter().map(|&o| f64::from(SECTORS[o % 16])).collect::<Vec<_>>()),
            ],
            crs: Some(crs.to_string()),
        })),
    );
    out.insert(
        "wave_energies".into(),
        point_layer(
            &xy,
            crs,
            vec![
                numbers("shore_id", &ids),
                numbers("E_ocean", &e_ocean),
                numbers("E_local", &e_local),
                numbers("Eo_El_diff", &diff),
                ("max_E_type".to_string(), Column::Texts(kind)),
                numbers("maxH_local", &hmax),
                numbers("minH_local", &hmin),
                numbers("maxT_local", &tmax),
                numbers("minT_local", &tmin),
            ],
        ),
    );
    out.insert("bathymetry".into(), map_of(&bathy, negative, &wkt));
    out.insert("relief".into(), map_of(&dem, positive, &wkt));
    Ok(out)
}
