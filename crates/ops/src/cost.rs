//! Distances over a grid, the library's port of the R package gdistance through its C++: transitions between
//! neighbouring cells (4, 8 or 16 directions, a function of the two cells' values), corrected for the cells'
//! distances (geoCorrection), and over them the accumulated cost from origins (accCost), the least costs between
//! points (costDistance) and the least-cost paths (shortestPath); random walks over them (commuteDistance,
//! passage, rSPDistance), and the matrix's own algebra (normalize, sumReciprocal, sums of transitions, R's
//! maths on the connections, the summary of each cell's); the barrier, area and Mahalanobis transitions and the
//! overlap of routes from a common origin (pathInc).
//!
//! A transition is a stack of a layer per direction (the value of the connection from each cell in that
//! direction, 0 none; a symmetric one keeps the directions after (0, 0) only, as the library's `Transition`) whose
//! grid carries its layout in the metadata item `terraflux_transition`. A set of transitions of one layout (the
//! barriers or areas of a map) is one stack of all their layers, the layout's `count` saying how many.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use terraflux_graph::{Access, OpSignature, PortSpec, Type};
use terraflux_ls_sys::ffi;
use terraflux_raster::Grid;
use terraflux_raster::vector::{Column, Geometry, Vector};

use crate::{Args, Ctx, Error, Key, Map, Operator, Outputs, Registry, Result, Stack, Table, Value, outputs};

/// The metadata item a transition's layout is kept in.
pub const ITEM: &str = "terraflux_transition";

pub fn register(r: &mut Registry) {
    r.add(Arc::new(TransitionOp));
    r.add(Arc::new(GeoCorrection));
    r.add(Arc::new(AccCost));
    r.add(Arc::new(CostDistance));
    r.add(Arc::new(ShortestPath));
    r.add(Arc::new(CommuteDistance));
    r.add(Arc::new(Passage));
    r.add(Arc::new(RspDistance));
    r.add(Arc::new(Normalize));
    r.add(Arc::new(SumReciprocal));
    r.add(Arc::new(Combine));
    r.add(Arc::new(TransitionMath));
    r.add(Arc::new(ToMap));
    r.add(Arc::new(Barriers));
    r.add(Arc::new(Areas));
    r.add(Arc::new(Mahal));
    r.add(Arc::new(PathInc));
    r.add(Arc::new(EnergyLandscape));
}

/// A transition's layout and grid (the library's GridInfo): what its stack's grid carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub directions: i32,
    pub symmetric: bool,
    /// "conductance" or "resistance".
    pub matrix_values: String,
    /// xmin, xmax, ymin, ymax.
    pub extent: [f64; 4],
    pub lonlat: bool,
    /// A global longitude/latitude grid: the columns wrap around.
    pub wrap: bool,
    /// The transitions in the stack (a set: barriers, areas).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub count: usize,
}

fn one() -> usize {
    1
}

fn is_one(n: &usize) -> bool {
    *n == 1
}

/// A transition: its values (directions x cells, row-major), layout and the grid of its map.
#[derive(Debug, Clone)]
pub struct Transition {
    pub values: Vec<f64>,
    pub layout: Layout,
    pub grid: Arc<Grid>,
}

impl Transition {
    pub fn cells(&self) -> usize {
        self.grid.width * self.grid.height
    }

    /// The grid as the C++ takes it: ny, nx, xmin, xmax, ymin, ymax, wrap.
    pub fn core(&self) -> [f64; 7] {
        let e = self.layout.extent;
        [self.grid.height as f64, self.grid.width as f64, e[0], e[1], e[2], e[3], f64::from(u8::from(self.layout.wrap))]
    }

    /// The directions' (row, column) offsets.
    pub fn offsets(&self) -> Result<Vec<(i32, i32)>> {
        offsets(self.layout.directions, self.layout.symmetric)
    }

    /// As a value: a stack of a layer per direction, its grid carrying the layout.
    pub fn value(self) -> Result<Value> {
        let offs = self.offsets()?;
        let n = self.cells();
        let mut g = (*self.grid).clone();
        g.geo.set_item(ITEM, Some(&serde_json::to_string(&self.layout).unwrap()));
        Ok(Value::Stack(Stack {
            grid: Arc::new(g),
            keys: offs.iter().map(|(r, c)| Key::Name(format!("{r},{c}"))).collect(),
            layers: self.values.chunks(n.max(1)).map(|c| Arc::new(c.to_vec())).collect(),
        }))
    }

    /// A set of transitions of one layout on one grid as a value: a stack of all their layers.
    pub fn set_value(set: Vec<Transition>) -> Result<Value> {
        let Some(first) = set.first() else { return Err(Error::msg("no transitions")) };
        let offs = first.offsets()?;
        let n = first.cells();
        let mut layout = first.layout.clone();
        layout.count = set.len();
        let mut g = (*first.grid).clone();
        g.geo.set_item(ITEM, Some(&serde_json::to_string(&layout).unwrap()));
        let (mut keys, mut layers) = (Vec::new(), Vec::new());
        for (k, t) in set.iter().enumerate() {
            keys.extend(offs.iter().map(|(r, c)| Key::Name(format!("{}/{r},{c}", k + 1))));
            layers.extend(t.values.chunks(n.max(1)).map(|c| Arc::new(c.to_vec())));
        }
        Ok(Value::Stack(Stack { grid: Arc::new(g), keys, layers }))
    }

    /// The transitions of a node's port: one, or a set.
    pub fn set_of(args: &Args, port: &str) -> Result<Vec<Transition>> {
        let fail = |m: &str| Error::msg(format!("node {:?}: {port}: {m}", args.node));
        let Some(Value::Stack(s)) = args.get(port) else { return Err(fail("connect a transition (cost.transition)")) };
        let layout: Layout = s
            .grid
            .geo
            .item(ITEM)
            .and_then(|t| serde_json::from_str(t).ok())
            .ok_or_else(|| fail("a transition (cost.transition), not any stack"))?;
        let mut g = (*s.grid).clone();
        g.geo.set_item(ITEM, None);
        let grid = Arc::new(g);
        let nd = offsets(layout.directions, layout.symmetric)?.len();
        if layout.count == 0 || s.layers.len() != nd * layout.count {
            return Err(fail("its layers do not match its directions"));
        }
        let n = grid.width * grid.height;
        Ok(s.layers
            .chunks(nd)
            .map(|ls| Transition {
                values: ls.iter().flat_map(|l| l.iter().copied()).collect(),
                layout: Layout { count: 1, ..layout.clone() },
                grid: grid.clone(),
            })
            .filter(|t| t.values.len() == nd * n)
            .collect())
    }

    /// The transition of a node's port.
    pub fn of(args: &Args, port: &str) -> Result<Transition> {
        let fail = |m: &str| Error::msg(format!("node {:?}: {port}: {m}", args.node));
        let Some(Value::Stack(s)) = args.get(port) else { return Err(fail("connect a transition (cost.transition)")) };
        let layout: Layout = s
            .grid
            .geo
            .item(ITEM)
            .and_then(|t| serde_json::from_str(t).ok())
            .ok_or_else(|| fail("a transition (cost.transition), not any stack"))?;
        if layout.count != 1 {
            return Err(fail("a set of transitions (cost.barriers, cost.areas): weights of cost.path_inc"));
        }
        let mut g = (*s.grid).clone();
        g.geo.set_item(ITEM, None);
        let t =
            Transition { values: s.layers.iter().flat_map(|l| l.iter().copied()).collect(), layout, grid: Arc::new(g) };
        if t.values.len() != t.offsets()?.len() * t.cells() {
            return Err(fail("its layers do not match its directions"));
        }
        Ok(t)
    }

    /// The neighbour cell of every (direction, cell) of a layout of the grid (-1: none).
    fn neighbours(&self, directions: i32, symmetric: bool) -> Result<Vec<i64>> {
        Ok(ffi::cost_neighbours(&self.core(), directions, symmetric)?)
    }

    /// Row (0) or column (1) sums of the matrix, or counts of its connections.
    fn margin(&self, margin: i32, count: bool) -> Result<Vec<f64>> {
        let l = &self.layout;
        Ok(ffi::cost_margin_sums(&self.values, &self.core(), l.directions, l.symmetric, margin, count)?)
    }

    /// The values in another layout (more directions; asymmetric from symmetric), as the library's _relayout.
    pub fn relayout(&self, directions: i32, symmetric: bool) -> Result<Vec<f64>> {
        let l = &self.layout;
        if directions == l.directions && symmetric == l.symmetric {
            return Ok(self.values.clone());
        }
        if symmetric && !l.symmetric {
            return Err(Error::msg("an asymmetric transition cannot be made symmetric"));
        }
        if directions < l.directions {
            return Err(Error::msg("cannot drop directions"));
        }
        let target = offsets(directions, symmetric)?;
        let index = |o: (i32, i32)| target.iter().position(|&t| t == o).unwrap();
        let n = self.cells();
        let mut out = vec![0.0; target.len() * n];
        let src = self.offsets()?;
        if symmetric || !l.symmetric {
            for (k, &o) in src.iter().enumerate() {
                let j = index(o);
                out[j * n..(j + 1) * n].copy_from_slice(&self.values[k * n..(k + 1) * n]);
            }
            return Ok(out);
        }
        let nb = self.neighbours(l.directions, l.symmetric)?;
        for (k, &(dr, dc)) in src.iter().enumerate() {
            let (fwd, back) = (index((dr, dc)), index((-dr, -dc)));
            for cell in 0..n {
                let (v, to) = (self.values[k * n + cell], nb[k * n + cell]);
                if to >= 0 && v != 0.0 {
                    out[fwd * n + cell] = v;
                    out[back * n + to as usize] = v;
                }
            }
        }
        Ok(out)
    }

    /// A transition of other values on the same grid.
    fn like(&self, values: Vec<f64>, directions: i32, symmetric: bool) -> Transition {
        let layout = Layout { directions, symmetric, ..self.layout.clone() };
        Transition { values, layout, grid: self.grid.clone() }
    }

    /// Whether the matrix is symmetric (gdistance's isSymmetric): always for symmetric transitions, for
    /// asymmetric ones when every connection equals its reverse.
    pub fn is_symmetric(&self) -> Result<bool> {
        if self.layout.symmetric {
            return Ok(true);
        }
        let offs = self.offsets()?;
        let (ny, nx, n) = (self.grid.height as i64, self.grid.width as i64, self.cells());
        let index = |o: (i32, i32)| offs.iter().position(|&x| x == o);
        for (k, &(dr, dc)) in offs.iter().enumerate() {
            let back = index((-dr, -dc));
            for cell in 0..n {
                let v = self.values[k * n + cell];
                let (r, c) = (cell as i64 / nx, cell as i64 % nx);
                let (r2, mut c2) = (r + i64::from(dr), c + i64::from(dc));
                if self.layout.wrap {
                    c2 = c2.rem_euclid(nx);
                }
                if r2 < 0 || r2 >= ny || c2 < 0 || c2 >= nx {
                    continue;
                }
                let other = (r2 * nx + c2) as usize;
                let w = back.map_or(0.0, |b| self.values[b * n + other]);
                if v != w {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

/// The directions of a layout: (row, column) offsets.
pub fn offsets(directions: i32, symmetric: bool) -> Result<Vec<(i32, i32)>> {
    let v = ffi::cost_offsets(directions, symmetric)?;
    Ok(v.chunks(2).map(|p| (p[0], p[1])).collect())
}

/// A map's grid as a transition's (the library's make_grid): its extent, whether its CRS is longitude/latitude
/// and whether it wraps around the globe.
pub fn grid_layout(g: &Grid) -> Result<([f64; 4], bool, bool)> {
    let t = g.transform;
    if t[2] != 0.0 || t[4] != 0.0 {
        return Err(Error::msg("rotated rasters are not supported"));
    }
    let (nx, ny) = (g.width, g.height);
    let (xmin, xmax, ymin, ymax) = (t[0], t[0] + nx as f64 * t[1], t[3] + ny as f64 * t[5], t[3]);
    if !(xmax > xmin && ymax > ymin) {
        return Err(Error::msg("the extent must have xmax > xmin and ymax > ymin"));
    }
    let crs = crate::prepare::crs_of(g);
    let lonlat =
        crs.as_deref().is_some_and(|c| c.contains("longlat") || terraflux_gdal::is_geographic(c).unwrap_or(false));
    let ext_ll = xmin > -365.0 && xmax < 365.0 && ymin > -90.1 && ymax < 90.1;
    let could_be_ll = lonlat || (crs.is_none() && ext_ll);
    let xres = (xmax - xmin) / nx as f64;
    let wrap = could_be_ll && (xmin + 180.0).abs() / xres <= 0.1 && (xmax - 180.0).abs() / xres <= 0.1;
    if wrap && nx < 5 {
        return Err(Error::msg("a global longitude/latitude grid needs at least 5 columns"));
    }
    Ok(([xmin, xmax, ymin, ymax], lonlat, wrap))
}

/// The cells of points (x, y) on a transition's grid (the library's cells_of_xy): -1 outside.
pub fn cells_of_xy(xy: &[[f64; 2]], t: &Transition) -> Vec<i64> {
    let (ny, nx) = (t.grid.height as f64, t.grid.width as f64);
    let [xmin, xmax, ymin, ymax] = t.layout.extent;
    let (yres_inv, xres_inv) = (ny / (ymax - ymin), nx / (xmax - xmin));
    xy.iter()
        .map(|&[x, y]| {
            let row = if y == ymin { ny - 1.0 } else { ((ymax - y) * yres_inv).floor() };
            let col = if x == xmax { nx - 1.0 } else { ((x - xmin) * xres_inv).floor() };
            if row.is_nan() || col.is_nan() || row < 0.0 || row >= ny || col < 0.0 || col >= nx {
                -1
            } else {
                (row * nx + col) as i64
            }
        })
        .collect()
}

/// Where of a node's port: the cells of a mask on the grid (its cells not 0), or of points (their
/// coordinates: features reprojected to the transition's grid, every point of multipoints).
fn cells_of(args: &Args, port: &str, t: &Transition) -> Result<Vec<i64>> {
    match args.get(port) {
        Some(Value::Map(m)) => {
            if m.data.len() != t.cells() {
                return Err(Error::msg(format!(
                    "node {:?}: {port}: the mask must have the transition's shape",
                    args.node
                )));
            }
            Ok(m.data.iter().enumerate().filter(|(_, v)| !v.is_nan() && **v != 0.0).map(|(k, _)| k as i64).collect())
        }
        Some(Value::Vector(v)) => {
            let v = crate::vector::on_grid(v, &t.grid)?;
            let mut xy = Vec::new();
            for g in &v.geometries {
                g.points(&mut |p| xy.push(p));
            }
            Ok(cells_of_xy(&xy, t))
        }
        Some(v) => Err(Error::msg(format!("node {:?}: {port}: points or a mask, not a {:?}", args.node, v.ty()))),
        None => Err(Error::msg(format!("node {:?}: connect the {port}", args.node))),
    }
}

/// The library's _clean: NaN connections left out (and said).
fn clean(values: &mut [f64]) {
    for v in values.iter_mut() {
        if v.is_nan() {
            *v = 0.0;
        }
    }
}

/// The cells of a node's port with those outside the grid left out.
fn inside(args: &Args, port: &str, t: &Transition) -> Result<Vec<i64>> {
    Ok(cells_of(args, port, t)?.into_iter().filter(|c| *c >= 0).collect())
}

/// A symmetric transition, or why not.
fn symmetric_of(args: &Args, what: &str) -> Result<Transition> {
    let t = Transition::of(args, "transition")?;
    if !t.is_symmetric()? {
        return Err(Error::msg(format!("node {:?}: {what} needs a symmetric transition", args.node)));
    }
    Ok(t)
}

/// A square or rectangular matrix as a table: a row per point from, its number, then a column per point to.
fn matrix_table(m: &[f64], nf: usize, nt: usize) -> Table {
    let mut table = Table::new(std::iter::once("point".to_string()).chain((1..=nt).map(|j| j.to_string())).collect());
    table.rows = (0..nf)
        .map(|i| std::iter::once((i + 1) as f64).chain(m[i * nt..(i + 1) * nt].iter().copied()).collect())
        .collect();
    table
}

fn theta_of(args: &Args) -> Result<f64> {
    let theta: f64 = args.param("theta", f64::NAN)?;
    if !(0.0..=20.0).contains(&theta) {
        return Err(Error::msg(format!("node {:?}: theta must be between 0 and 20 (gdistance's range)", args.node)));
    }
    Ok(theta)
}

fn net_of(args: &Args) -> Result<bool> {
    match args.param("total_net", "net".to_string())?.as_str() {
        "net" => Ok(true),
        "total" => Ok(false),
        _ => Err(Error::msg(format!("node {:?}: total_net should be either total or net", args.node))),
    }
}

const BUILTINS: [&str; 10] = ["mean", "min", "max", "sum", "prod", "from", "to", "diff", "harmonic", "geometric"];

fn transition_port(sig: OpSignature) -> OpSignature {
    sig.input(PortSpec::new("transition", Type::Stack, "a transition (cost.transition)"))
}

struct TransitionOp;

impl Operator for TransitionOp {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "cost.transition",
            "A transition between neighbouring cells (gdistance's transition through terraflux-py's C++): the \
             connection of every cell with its 4, 8 or 16 neighbours, a function of the two cells' values (mean, \
             min, max, sum, prod, from, to, diff, harmonic, geometric), none where either has no value. Usually of \
             a conductance (1 / resistance), then corrected for the cells' distances (cost.geo_correction).",
            Access::Global,
        )
        .input(PortSpec::new("map", Type::Map, "the values (a conductance, usually)"))
        .output(PortSpec::new("transition", Type::Stack, "a layer per direction"))
        .param(
            PortSpec::optional("function", Type::Text, "of the two cells' values: mean (default)...").choices(BUILTINS),
        )
        .param(PortSpec::optional("directions", Type::Integer, "4, 8 (default) or 16").choices([4, 8, 16]))
        .param(PortSpec::optional("symmetric", Type::Bool, "one value per pair of cells (default true)"))
        .param(PortSpec::optional(
            "reciprocal",
            Type::Bool,
            "1 / the function's value (a conductance of a resistance; gdistance's 1 / transition(r, mean))",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |e: Error| Error::msg(format!("node {:?}: {e}", args.node));
        let m = args.map("map")?;
        let function: String = args.param("function", "mean".to_string())?;
        let directions: i32 = args.param("directions", 8)?;
        let symmetric: bool = args.param("symmetric", true)?;
        if !BUILTINS.contains(&function.as_str()) {
            return Err(fail(Error::msg(format!("unknown function {function:?}; built-in: {}", BUILTINS.join(", ")))));
        }
        let (extent, lonlat, wrap) = grid_layout(&m.grid).map_err(fail)?;
        let layout =
            Layout { directions, symmetric, matrix_values: "conductance".into(), extent, lonlat, wrap, count: 1 };
        let mut t = Transition { values: Vec::new(), layout, grid: m.grid.clone() };
        t.values = ffi::cost_builtin(&m.data, &t.core(), directions, symmetric, &function)?;
        if args.param("reciprocal", false)? {
            // on the connections only, as the library's number / transition
            for v in t.values.iter_mut().filter(|v| **v != 0.0) {
                *v = 1.0 / *v;
            }
        }
        Ok(outputs([("transition", t.value()?)]))
    }
}

struct GeoCorrection;

impl Operator for GeoCorrection {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.geo_correction",
            "A transition corrected for the distances between cells' centres (gdistance's geoCorrection through \
             terraflux-py's C++): divided by them (type c, least-cost distances), or also by the cells' widths across \
             the connection (type r, random walks); great-circle distances on longitude/latitude grids.",
            Access::Global,
        ))
        .output(PortSpec::new("transition", Type::Stack, "the corrected transition"))
        .param(PortSpec::optional("type", Type::Text, "c (default) or r").choices(["c", "r"]))
        .param(PortSpec::optional(
            "scale",
            Type::Bool,
            "scaled by the distance between the grid's first cells",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let mut t = Transition::of(args, "transition")?;
        let kind: String = args.param("type", "c".to_string())?;
        let l = &t.layout;
        t.values = ffi::cost_geo_correction(
            &t.values,
            &t.core(),
            l.directions,
            l.symmetric,
            l.lonlat,
            &kind,
            l.matrix_values == "resistance",
            args.param("scale", false)?,
            false,
        )
        .map_err(|e| Error::msg(format!("node {:?}: {e}", args.node)))?;
        clean(&mut t.values);
        Ok(outputs([("transition", t.value()?)]))
    }
}

struct AccCost;

impl Operator for AccCost {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.acc_cost",
            "The accumulated cost from the nearest origin over a transition of conductances (gdistance's accCost \
             through terraflux-py's C++): inf where no origin can be reached.",
            Access::Global,
        ))
        .input(PortSpec::new("origins", Type::Any, "points (vector features) or a mask (its cells not 0)"))
        .output(PortSpec::new("map", Type::Map, "the accumulated cost"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let t = Transition::of(args, "transition")?;
        let cells: Vec<i64> = cells_of(args, "origins", &t)?.into_iter().filter(|c| *c >= 0).collect();
        let [xmin, xmax, ymin, ymax] = t.layout.extent;
        let out = ffi::cost_accumulated(
            &t.values,
            t.grid.height as i64,
            t.grid.width as i64,
            xmin,
            xmax,
            ymin,
            ymax,
            t.layout.wrap,
            t.layout.directions,
            t.layout.symmetric,
            &cells,
        )
        .map_err(|e| Error::msg(format!("node {:?}: {e}", args.node)))?;
        Ok(outputs([("map", Value::Map(Map::new(t.grid.clone(), out)))]))
    }
}

/// The sorted unique cells of a list, those inside the grid.
fn unique(cells: &[i64]) -> Vec<i64> {
    let mut u: Vec<i64> = cells.iter().copied().filter(|c| *c >= 0).collect();
    u.sort_unstable();
    u.dedup();
    u
}

struct CostDistance;

impl Operator for CostDistance {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.distance",
            "The least costs between points over a transition of conductances (gdistance's costDistance through \
             terraflux-py's C++): from every point to every other (a symmetric matrix when the transition is), or to \
             every point of another set; no value for points outside the grid.",
            Access::Global,
        ))
        .input(PortSpec::new("from", Type::Vector, "the points"))
        .input(PortSpec::optional("to", Type::Vector, "other points (default: the same)"))
        .output(PortSpec::new(
            "table",
            Type::Table,
            "a row per point from: its number, then the cost to each point",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |e: Error| Error::msg(format!("node {:?}: {e}", args.node));
        let t = Transition::of(args, "transition")?;
        let fc = cells_of(args, "from", &t)?;
        let to_given = args.get("to").is_some();
        let tc = if to_given { cells_of(args, "to", &t)? } else { fc.clone() };
        let (uf, ut) = (unique(&fc), if to_given { unique(&tc) } else { unique(&fc) });
        let l = &t.layout;
        let m = ffi::cost_matrix(&t.values, &t.core(), l.directions, l.symmetric, &uf, &ut)
            .map_err(|e| fail(Error::msg(e.to_string())))?;
        let (nf, nt) = (fc.len(), tc.len());
        let mut out = vec![f64::NAN; nf * nt];
        for (i, &a) in fc.iter().enumerate() {
            for (j, &b) in tc.iter().enumerate() {
                if a >= 0 && b >= 0 {
                    let (p, q) = (uf.binary_search(&a).unwrap(), ut.binary_search(&b).unwrap());
                    out[i * nt + j] = m[p * ut.len() + q];
                }
            }
        }
        // as.dist: the lower triangle, mirrored, 0 on the diagonal
        if !to_given && t.is_symmetric()? {
            for i in 0..nf {
                for j in 0..nf {
                    out[i * nt + j] = match i.cmp(&j) {
                        std::cmp::Ordering::Greater => out[i * nt + j] + 0.0,
                        std::cmp::Ordering::Less => out[j * nt + i] + 0.0,
                        std::cmp::Ordering::Equal => {
                            if fc[i] >= 0 {
                                0.0
                            } else {
                                f64::NAN
                            }
                        }
                    };
                }
            }
        }
        Ok(outputs([("table", Value::Table(matrix_table(&out, nf, nt)))]))
    }
}

struct ShortestPath;

impl Operator for ShortestPath {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.shortest_path",
            "The least-cost paths from an origin to goals over a transition of conductances (gdistance's \
             shortestPath through terraflux-py's C++, igraph's ties): lines through the cells' centres, and a map of \
             the share of the paths that cross each cell.",
            Access::Global,
        ))
        .input(PortSpec::new("origin", Type::Vector, "the origin (the first point)"))
        .input(PortSpec::new("goals", Type::Vector, "the goals"))
        .output(PortSpec::new("lines", Type::Vector, "a line per goal (id 1..)"))
        .output(PortSpec::new("map", Type::Map, "the share of the paths through each cell"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |m: String| Error::msg(format!("node {:?}: {m}", args.node));
        let t = Transition::of(args, "transition")?;
        let oc = cells_of(args, "origin", &t)?;
        let origin = *oc.first().filter(|c| **c >= 0).ok_or_else(|| fail("the origin is outside the grid".into()))?;
        let gc = cells_of(args, "goals", &t)?;
        let valid: Vec<i64> = gc.iter().copied().filter(|c| *c >= 0).collect();
        let l = &t.layout;
        let found = ffi::cost_paths(&t.values, &t.core(), l.directions, l.symmetric, origin, &valid)
            .map_err(|e| fail(e.to_string()))?;
        let mut paths: Vec<Vec<i64>> = vec![Vec::new(); gc.len()];
        let mut k = 0;
        for (i, &c) in gc.iter().enumerate() {
            if c >= 0 {
                paths[i] = found.cells[found.offsets[k] as usize..found.offsets[k + 1] as usize].to_vec();
                k += 1;
            }
        }
        let nx = t.grid.width as i64;
        let [xmin, xmax, ymin, ymax] = l.extent;
        let (xres, yres) = ((xmax - xmin) / nx as f64, (ymax - ymin) / t.grid.height as f64);
        let centre = |c: i64| [((c % nx) as f64 + 0.5) * xres + xmin, ymax - ((c / nx) as f64 + 0.5) * yres];
        let lines = Vector {
            geometries: paths
                .iter()
                .map(|p| {
                    if p.len() >= 2 {
                        Geometry::LineString(p.iter().map(|&c| centre(c)).collect())
                    } else {
                        Geometry::Empty
                    }
                })
                .collect(),
            attributes: vec![("id".into(), Column::Numbers((1..=paths.len()).map(|i| i as f64).collect()))],
            crs: crate::prepare::crs_of(&t.grid),
        };
        let mut share = vec![0.0; t.cells()];
        let w = 1.0 / paths.len().max(1) as f64;
        for p in &paths {
            let mut seen: Vec<i64> = p.clone();
            seen.sort_unstable();
            seen.dedup();
            for c in seen {
                share[c as usize] += w;
            }
        }
        Ok(outputs([("lines", Value::Vector(Arc::new(lines))), ("map", Value::Map(Map::new(t.grid.clone(), share)))]))
    }
}

struct CommuteDistance;

impl Operator for CommuteDistance {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.commute_distance",
            "The expected commute distances of a random walk between points (gdistance's commuteDistance through \
             terraflux-py's C++): how long a walk that moves to a neighbour with a probability proportional to the \
             conductance takes, on average, to reach the other point and come back; the effective resistance \
             times the graph's volume. inf between separate parts of the graph, no value for points outside it.",
            Access::Global,
        ))
        .input(PortSpec::new("points", Type::Vector, "the points"))
        .output(PortSpec::new(
            "table",
            Type::Table,
            "a row per point: its number, then the distance to each point",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let t = symmetric_of(args, "commute_distance")?;
        let cells = cells_of(args, "points", &t)?;
        let l = &t.layout;
        let c = ffi::cost_commute(&t.values, &t.core(), l.directions, l.symmetric, &cells)
            .map_err(|e| Error::msg(format!("node {:?}: {e}", args.node)))?;
        let n = cells.len();
        let out: Vec<f64> = if c.part_volume.len() == 1 {
            c.resistance.iter().map(|r| r * c.volume).collect()
        } else {
            (0..n * n)
                .map(|k| {
                    let p = c.part[k / n];
                    c.resistance[k] * if p >= 0 { c.part_volume[p as usize] } else { f64::NAN }
                })
                .collect()
        };
        Ok(outputs([("table", Value::Table(matrix_table(&out, n, n)))]))
    }
}

struct Passage;

impl Operator for Passage {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.passage",
            "The passages of a random walk from origins to goals through every cell (gdistance's passage through \
             terraflux-py's C++). Without theta: the net number of times a random walk passes through each cell, the \
             current of a unit current from the origins to the goals (a symmetric transition; 1 at the origins and \
             goals, 0 off the graph). With theta (0 to 20): randomised shortest paths (Saerens et al. 2009), that \
             prefer cheap routes more as theta grows; no value off the graph.",
            Access::Global,
        ))
        .input(PortSpec::new("origins", Type::Any, "points (vector features) or a mask (its cells not 0)"))
        .input(PortSpec::new("goals", Type::Any, "points (vector features) or a mask (its cells not 0)"))
        .output(PortSpec::new("map", Type::Map, "the passages"))
        .param(PortSpec::optional("theta", Type::Number, "randomised shortest paths, 0 to 20 (default: none)"))
        .param(
            PortSpec::optional("total_net", Type::Text, "with theta: net (default) or total passages")
                .choices(["net", "total"]),
        )
        .param(PortSpec::optional(
            "gdistance_compat",
            Type::Bool,
            "without theta: gdistance's potential of the grounded cell (default true); false: the exact currents",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |e: cxx::Exception| Error::msg(format!("node {:?}: {e}", args.node));
        let t = Transition::of(args, "transition")?;
        let (oc, gc) = (inside(args, "origins", &t)?, inside(args, "goals", &t)?);
        let net = net_of(args)?;
        let l = &t.layout;
        let out = if args.params.get("theta").is_none_or(|v| v.is_null()) {
            let t = symmetric_of(args, "passage without theta")?;
            if !net {
                return Err(Error::msg(format!(
                    "node {:?}: without theta only net passages (gdistance: try a low value of theta instead)",
                    args.node
                )));
            }
            let quirk: bool = args.param("gdistance_compat", true)?;
            ffi::cost_rw_passages(&t.values, &t.core(), l.directions, l.symmetric, &oc, &gc, quirk).map_err(fail)?
        } else {
            let theta = theta_of(args)?;
            ffi::cost_rsp_passages(&t.values, &t.core(), l.directions, l.symmetric, &oc, &gc, theta, net, false)
                .map_err(fail)?
        };
        Ok(outputs([("map", Value::Map(Map::new(t.grid.clone(), out)))]))
    }
}

struct RspDistance;

impl Operator for RspDistance {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.rsp_distance",
            "Randomised-shortest-path distances between points (gdistance's rSPDistance through terraflux-py's C++): \
             the expected cost of the walk from each point to each other, near a random walk's with theta near 0, \
             near the least cost with large theta. No value for points off the grid.",
            Access::Global,
        ))
        .input(PortSpec::new("from", Type::Vector, "the points"))
        .input(PortSpec::optional("to", Type::Vector, "other points (default: the same)"))
        .output(PortSpec::new("table", Type::Table, "a row per point from: its number, then the cost to each point"))
        .param(PortSpec::new("theta", Type::Number, "0 to 20"))
        .param(
            PortSpec::optional("total_net", Type::Text, "the cost of the net (default) or total passages")
                .choices(["net", "total"]),
        )
        .param(
            PortSpec::optional("method", Type::Integer, "1 (default): exp(-theta cost) P; 2: P^theta").choices([1, 2]),
        )
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let t = Transition::of(args, "transition")?;
        let theta = theta_of(args)?;
        let method: i32 = args.param("method", 1)?;
        if method != 1 && method != 2 {
            return Err(Error::msg(format!("node {:?}: method should be either 1 or 2", args.node)));
        }
        let fc = cells_of(args, "from", &t)?;
        let tc = if args.get("to").is_some() { cells_of(args, "to", &t)? } else { fc.clone() };
        let l = &t.layout;
        let out = ffi::cost_rsp_distances(
            &t.values,
            &t.core(),
            l.directions,
            l.symmetric,
            &fc,
            &tc,
            theta,
            net_of(args)?,
            method,
        )
        .map_err(|e| Error::msg(format!("node {:?}: {e}", args.node)))?;
        Ok(outputs([("table", Value::Table(matrix_table(&out, fc.len(), tc.len())))]))
    }
}

struct Normalize;

impl Operator for Normalize {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.normalize",
            "A transition normalised (gdistance's normalize): each row divided by its sum (the probabilities of a \
             random walk; asymmetric), each column, or by the square roots of the row and column sums (stays \
             symmetric).",
            Access::Global,
        ))
        .output(PortSpec::new("transition", Type::Stack, "the normalised transition"))
        .param(PortSpec::optional("method", Type::Text, "row (default), col or symm").choices(["row", "col", "symm"]))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let t = Transition::of(args, "transition")?;
        let method: String = args.param("method", "row".to_string())?;
        let (d, n) = (t.layout.directions, t.cells());
        let out = match method.as_str() {
            "row" | "col" => {
                let inv: Vec<f64> = t
                    .margin(if method == "row" { 0 } else { 1 }, false)?
                    .iter()
                    .map(|s| {
                        let v = 1.0 / s;
                        if v.is_infinite() { 0.0 } else { v }
                    })
                    .collect();
                let v = t.relayout(d, false)?;
                let out: Vec<f64> = if method == "row" {
                    v.iter().enumerate().map(|(k, x)| x * inv[k % n]).collect()
                } else {
                    let nb = t.neighbours(d, false)?;
                    v.iter().zip(&nb).map(|(x, &b)| if b >= 0 { x * inv[b as usize] } else { 0.0 }).collect()
                };
                t.like(out, d, false)
            }
            "symm" => {
                let rs = ffi::cost_rmath("pow", &t.margin(0, false)?, -0.5)?;
                let cs = ffi::cost_rmath("pow", &t.margin(1, false)?, -0.5)?;
                let s = t.layout.symmetric;
                let nb = t.neighbours(d, s)?;
                let out: Vec<f64> = t
                    .values
                    .iter()
                    .zip(&nb)
                    .enumerate()
                    .map(|(k, (&x, &b))| {
                        if b < 0 || x == 0.0 {
                            return 0.0;
                        }
                        let (cell, b) = ((k % n) as i64, b);
                        // forceSymmetric: the upper triangle, (x * rs[lower]) * cs[higher]
                        let (lo, hi) = if s { (cell.min(b), cell.max(b)) } else { (cell, b) };
                        (x * rs[lo as usize]) * cs[hi as usize]
                    })
                    .collect();
                t.like(out, d, s)
            }
            _ => return Err(Error::msg(format!("node {:?}: invalid method {method:?}: row, col or symm", args.node))),
        };
        Ok(outputs([("transition", out.value()?)]))
    }
}

/// Two transitions on the same grid in their common layout: the most directions, symmetric when both are.
fn common(a: &Transition, b: &Transition) -> Result<(Vec<f64>, Vec<f64>, i32, bool)> {
    let (ga, gb) = (&a.grid, &b.grid);
    if ga.width != gb.width
        || ga.height != gb.height
        || a.layout.extent != b.layout.extent
        || a.layout.lonlat != b.layout.lonlat
    {
        return Err(Error::msg("transitions on different grids"));
    }
    let d = a.layout.directions.max(b.layout.directions);
    let s = a.layout.symmetric && b.layout.symmetric;
    Ok((a.relayout(d, s)?, b.relayout(d, s)?, d, s))
}

fn two_transitions(sig: OpSignature) -> OpSignature {
    sig.input(PortSpec::new("a", Type::Stack, "a transition"))
        .input(PortSpec::new("b", Type::Stack, "another, on the same grid"))
        .output(PortSpec::new("transition", Type::Stack, "the result"))
}

struct SumReciprocal;

impl Operator for SumReciprocal {
    fn signature(&self) -> OpSignature {
        two_transitions(OpSignature::new(
            "cost.sum_reciprocal",
            "Two transitions of conductances as resistances in series (gdistance's sumReciprocal): 1 / (1/a + 1/b) \
             on the connections.",
            Access::Global,
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |e: Error| Error::msg(format!("node {:?}: {e}", args.node));
        let resist = |t: Transition| -> Transition {
            if t.layout.matrix_values != "conductance" {
                return t;
            }
            let v = t
                .values
                .iter()
                .map(|&x| if x != 0.0 { 1.0 / x } else { 0.0 })
                .map(|x| if x.is_infinite() { 0.0 } else { x })
                .collect();
            let (d, s) = (t.layout.directions, t.layout.symmetric);
            t.like(v, d, s)
        };
        let a = resist(Transition::of(args, "a")?);
        let b = resist(Transition::of(args, "b")?);
        let (va, vb, d, s) = common(&a, &b).map_err(fail)?;
        let out: Vec<f64> = va
            .iter()
            .zip(&vb)
            .map(|(x, y)| x + y)
            .map(|x| if x != 0.0 { 1.0 / x } else { 0.0 })
            .map(|x| if x.is_infinite() { 0.0 } else { x })
            .collect();
        let mut t = a.like(out, d, s);
        t.layout.matrix_values = "conductance".into();
        Ok(outputs([("transition", t.value()?)]))
    }
}

struct Combine;

impl Operator for Combine {
    fn signature(&self) -> OpSignature {
        two_transitions(OpSignature::new(
            "cost.combine",
            "Two transitions on the same grid added, subtracted or multiplied connection by connection \
             (gdistance's Arith on TransitionLayers), in their common layout: the most directions, symmetric when \
             both are.",
            Access::Global,
        ))
        .param(PortSpec::optional("operation", Type::Text, "sum (default), difference or product").choices([
            "sum",
            "difference",
            "product",
        ]))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |e: Error| Error::msg(format!("node {:?}: {e}", args.node));
        let (a, b) = (Transition::of(args, "a")?, Transition::of(args, "b")?);
        let (va, vb, d, s) = common(&a, &b).map_err(fail)?;
        let op: String = args.param("operation", "sum".to_string())?;
        let f: fn(f64, f64) -> f64 = match op.as_str() {
            "sum" => |x, y| x + y,
            "difference" => |x, y| x - y,
            "product" => |x, y| x * y,
            _ => return Err(fail(Error::msg(format!("unknown operation {op:?}: sum, difference or product")))),
        };
        let out = va.iter().zip(&vb).map(|(x, y)| f(*x, *y)).collect();
        Ok(outputs([("transition", a.like(out, d, s).value()?)]))
    }
}

struct TransitionMath;

impl Operator for TransitionMath {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.math",
            "A function of a transition's values on its connections (the Python library's Transition.map, R's maths to the \
             bit): sqrt, exp, log, pow (to a value), multiply (by a value) or divide (a value by each, the \
             reciprocal for 1); NaN results leave the connection out.",
            Access::Global,
        ))
        .output(PortSpec::new("transition", Type::Stack, "the result"))
        .param(
            PortSpec::new("function", Type::Text, "sqrt, exp, log, pow, multiply or divide")
                .choices(["sqrt", "exp", "log", "pow", "multiply", "divide"]),
        )
        .param(PortSpec::optional("value", Type::Number, "the power, the factor or the dividend (default 1)"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let mut t = Transition::of(args, "transition")?;
        let function: String = args.param("function", String::new())?;
        let value: f64 = args.param("value", 1.0)?;
        let on: Vec<usize> = (0..t.values.len()).filter(|&k| t.values[k] != 0.0).collect();
        let x: Vec<f64> = on.iter().map(|&k| t.values[k]).collect();
        let y: Vec<f64> = match function.as_str() {
            "sqrt" | "exp" | "log" | "pow" => ffi::cost_rmath(&function, &x, value)?,
            "multiply" => {
                // tr * number: every value
                t.values.iter_mut().for_each(|v| *v *= value);
                return Ok(outputs([("transition", t.value()?)]));
            }
            "divide" => x.iter().map(|v| value / v).collect(),
            _ => return Err(Error::msg(format!("node {:?}: unknown function {function:?}", args.node))),
        };
        let mut out = vec![0.0; t.values.len()];
        for (&k, v) in on.iter().zip(y) {
            out[k] = v;
        }
        clean(&mut out);
        t.values = out;
        Ok(outputs([("transition", t.value()?)]))
    }
}

const REDUCE: [&str; 6] = ["NZcolMeans", "NZrowMeans", "colSums", "rowSums", "colMeans", "rowMeans"];

struct ToMap;

impl Operator for ToMap {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.to_map",
            "A map of each cell's connections (gdistance's raster() of a TransitionLayer): sums or means of the \
             matrix's columns (connections into the cell) or rows (out of it); NZ: the mean over the connections \
             only (no value without any).",
            Access::Global,
        ))
        .output(PortSpec::new("map", Type::Map, "a value per cell"))
        .param(PortSpec::optional("reduce", Type::Text, "NZcolMeans (default)...").choices(REDUCE))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let t = Transition::of(args, "transition")?;
        let reduce: String = args.param("reduce", "NZcolMeans".to_string())?;
        if !REDUCE.contains(&reduce.as_str()) {
            return Err(Error::msg(format!("node {:?}: reduce must be one of {}", args.node, REDUCE.join(", "))));
        }
        let margin = if reduce.contains("col") { 1 } else { 0 };
        let sums = t.margin(margin, false)?;
        let n = t.cells() as f64;
        let out: Vec<f64> = if reduce.starts_with("NZ") {
            sums.iter().zip(t.margin(margin, true)?).map(|(s, c)| s / c).collect()
        } else if reduce.ends_with("Means") {
            sums.iter().map(|s| s / n).collect()
        } else {
            sums
        };
        Ok(outputs([("map", Value::Map(Map::new(t.grid.clone(), out)))]))
    }
}

/// An empty transition on a map's grid (its layout from the grid).
fn on_grid(grid: &Arc<Grid>, directions: i32, symmetric: bool, matrix_values: &str) -> Result<Transition> {
    if ![4, 8, 16].contains(&directions) {
        return Err(Error::msg("directions must be 4, 8 or 16"));
    }
    let (extent, lonlat, wrap) = grid_layout(grid)?;
    let layout = Layout { directions, symmetric, matrix_values: matrix_values.into(), extent, lonlat, wrap, count: 1 };
    Ok(Transition { values: Vec::new(), layout, grid: grid.clone() })
}

/// gdistance's .matrIndex: the i-th pair (1-based) of n categories, (larger, smaller).
fn matr_index(i: usize, n: usize) -> (usize, usize) {
    let cc: Vec<i64> = (1..n)
        .rev()
        .scan(0i64, |s, v| {
            *s += v as i64;
            Some(*s)
        })
        .collect();
    let second = cc.iter().position(|&c| c - i as i64 >= 0).unwrap() + 1;
    let before = if second >= 2 { cc[second - 2] } else { 0 };
    ((-before + i as i64 + second as i64) as usize, second)
}

struct Barriers;

impl Operator for Barriers {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "cost.barriers",
            "Barrier transitions of a map (gdistance's transition(x, \"barriers\")): each marks with 1 (as \
             resistances) the connections that cross a boundary, as weights of cost.path_inc. With breaks: one \
             per break, between a cell below it and one above; else the values are categories: one per pair of \
             categories in gdistance's order ((2, 1), (3, 1), ..., (3, 2), ...), two (one per way) when not \
             symmetric.",
            Access::Global,
        )
        .input(PortSpec::new("map", Type::Map, "the values"))
        .output(PortSpec::new("transitions", Type::Stack, "a set of transitions"))
        .param(PortSpec::optional("directions", Type::Integer, "4, 8 (default) or 16").choices([4, 8, 16]))
        .param(PortSpec::optional("breaks", Type::Any, "breaks of continuous values: [b1, b2, ...]"))
        .param(PortSpec::optional("symmetric", Type::Bool, "categories: both ways in one (default true)"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |e: Error| Error::msg(format!("node {:?}: {e}", args.node));
        let m = args.map("map")?;
        let directions: i32 = args.param("directions", 8)?;
        let base = on_grid(&m.grid, directions, false, "resistance").map_err(fail)?;
        let flat = &m.data;
        let mut set = Vec::new();
        if let Some(breaks) = args.opt_param::<Vec<f64>>("breaks")? {
            let lo = ffi::cost_builtin(flat, &base.core(), directions, false, "min")?;
            let hi = ffi::cost_builtin(flat, &base.core(), directions, false, "max")?;
            for b in breaks {
                let hit = lo.iter().zip(&hi).map(|(l, h)| f64::from(u8::from(*l < b && *h > b))).collect();
                set.push(base.like(hit, directions, false));
            }
        } else {
            let mut cats: Vec<f64> = flat.iter().copied().filter(|v| v.is_finite()).collect();
            cats.sort_by(f64::total_cmp);
            cats.dedup();
            let n = cats.len();
            if n < 2 {
                return Err(fail(Error::msg("barriers between categories need two or more")));
            }
            let nb = base.neighbours(directions, false)?;
            let cells = flat.len();
            let pair = |a: f64, b: f64, both: bool| -> Vec<f64> {
                nb.iter()
                    .enumerate()
                    .map(|(k, &to)| {
                        if to < 0 {
                            return 0.0;
                        }
                        let (x, y) = (flat[k % cells], flat[to as usize]);
                        f64::from(u8::from((x == a && y == b) || (both && x == b && y == a)))
                    })
                    .collect()
            };
            let symmetric: bool = args.param("symmetric", true)?;
            for i in 1..=(n * n - n) / 2 {
                let (j1, j2) = matr_index(i, n);
                let (c1, c2) = (cats[j1 - 1], cats[j2 - 1]);
                if symmetric {
                    set.push(base.like(pair(c1, c2, true), directions, false));
                } else {
                    set.push(base.like(pair(c1, c2, false), directions, false));
                    set.push(base.like(pair(c2, c1, false), directions, false));
                }
            }
        }
        if set.is_empty() {
            return Err(fail(Error::msg("no barriers: give breaks")));
        }
        Ok(outputs([("transitions", Transition::set_value(set)?)]))
    }
}

struct Areas;

impl Operator for Areas {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "cost.areas",
            "Area transitions of a map of categories (gdistance's transition(x, \"areas\")): one per category k \
             (1, 2, ... n: the value k), 1 between two cells of it, 0.5 between one of it and another cell, as \
             weights of cost.path_inc.",
            Access::Global,
        )
        .input(PortSpec::new("map", Type::Map, "categories 1..n"))
        .output(PortSpec::new("transitions", Type::Stack, "a set of transitions"))
        .param(PortSpec::optional("directions", Type::Integer, "4, 8 (default) or 16").choices([4, 8, 16]))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let m = args.map("map")?;
        let directions: i32 = args.param("directions", 8)?;
        let base = on_grid(&m.grid, directions, true, "conductance")
            .map_err(|e| Error::msg(format!("node {:?}: {e}", args.node)))?;
        let flat = &m.data;
        let mut cats: Vec<f64> = flat.iter().copied().filter(|v| v.is_finite()).collect();
        cats.sort_by(f64::total_cmp);
        cats.dedup();
        let nb = base.neighbours(directions, true)?;
        let cells = flat.len();
        let set: Vec<Transition> = (1..=cats.len())
            .map(|k| {
                let k = k as f64;
                let v = nb
                    .iter()
                    .enumerate()
                    .map(|(e, &to)| {
                        if to < 0 {
                            return 0.0;
                        }
                        let (x, y) = (flat[e % cells], flat[to as usize]);
                        if !x.is_finite() || !y.is_finite() {
                            return 0.0;
                        }
                        (f64::from(u8::from(x == k)) + f64::from(u8::from(y == k))) / 2.0
                    })
                    .collect();
                base.like(v, directions, true)
            })
            .collect();
        if set.is_empty() {
            return Err(Error::msg(format!("node {:?}: the map has no categories", args.node)));
        }
        Ok(outputs([("transitions", Transition::set_value(set)?)]))
    }
}

/// raster::adjacent's direction order (row, column offsets), which sets the order of the pairs and so the bits of
/// their mean.
fn adjacent_order(directions: i32) -> &'static [(i64, i64)] {
    match directions {
        4 => &[(0, -1), (0, 1), (-1, 0), (1, 0)],
        8 => &[(-1, -1), (0, -1), (1, -1), (-1, 1), (0, 1), (1, 1), (-1, 0), (1, 0)],
        _ => &[
            (-1, -2),
            (1, -2),
            (-1, 2),
            (1, 2),
            (-2, -1),
            (-1, -1),
            (0, -1),
            (1, -1),
            (2, -1),
            (-2, 1),
            (-1, 1),
            (0, 1),
            (1, 1),
            (2, 1),
            (-1, 0),
            (1, 0),
        ],
    }
}

/// LAPACK 3.12's dgetrf2 (the recursive LU with partial pivoting) over R's reference BLAS, on the block
/// a[r0.., c0..] of an n-column row-major matrix; ipiv 1-based, relative to the block (the library's _rlinalg).
#[allow(clippy::too_many_arguments)]
fn dgetrf2(
    a: &mut [f64],
    n_cols: usize,
    r0: usize,
    c0: usize,
    m: usize,
    n: usize,
    ipiv: &mut [usize],
    p0: usize,
) -> usize {
    let at = |r: usize, c: usize| r * n_cols + c;
    let mut info = 0;
    if m == 0 || n == 0 {
        return 0;
    }
    if m == 1 {
        ipiv[p0] = 1;
        if a[at(r0, c0)] == 0.0 {
            info = 1;
        }
    } else if n == 1 {
        let sfmin = 2.2250738585072014e-308;
        let (mut i, mut dmax) = (1, a[at(r0, c0)].abs());
        for k in 2..=m {
            if a[at(r0 + k - 1, c0)].abs() > dmax {
                (i, dmax) = (k, a[at(r0 + k - 1, c0)].abs());
            }
        }
        ipiv[p0] = i;
        if a[at(r0 + i - 1, c0)] != 0.0 {
            if i != 1 {
                a.swap(at(r0, c0), at(r0 + i - 1, c0));
            }
            if a[at(r0, c0)].abs() >= sfmin {
                let s = 1.0 / a[at(r0, c0)];
                for k in 1..m {
                    a[at(r0 + k, c0)] = s * a[at(r0 + k, c0)];
                }
            } else {
                for k in 1..m {
                    a[at(r0 + k, c0)] /= a[at(r0, c0)];
                }
            }
        } else {
            info = 1;
        }
    } else {
        let n1 = m.min(n) / 2;
        let n2 = n - n1;
        let iinfo = dgetrf2(a, n_cols, r0, c0, m, n1, ipiv, p0);
        if info == 0 && iinfo > 0 {
            info = iinfo;
        }
        for i in 1..=n1 {
            let ip = ipiv[p0 + i - 1];
            if ip != i {
                for j in c0 + n1..c0 + n {
                    a.swap(at(r0 + i - 1, j), at(r0 + ip - 1, j));
                }
            }
        }
        // dtrsm L, L, N, U: A12 := L11^-1 A12
        for j in c0 + n1..c0 + n {
            for k in 0..n1 {
                let bkj = a[at(r0 + k, j)];
                for i in k + 1..n1 {
                    a[at(r0 + i, j)] = a[at(r0 + i, j)] - bkj * a[at(r0 + i, c0 + k)];
                }
            }
        }
        // dgemm N, N: A22 := A22 - A21 A12
        for j in 0..n2 {
            for l in 0..n1 {
                let temp = -a[at(r0 + l, c0 + n1 + j)];
                for i in 0..m - n1 {
                    a[at(r0 + n1 + i, c0 + n1 + j)] =
                        a[at(r0 + n1 + i, c0 + n1 + j)] + temp * a[at(r0 + n1 + i, c0 + l)];
                }
            }
        }
        let iinfo = dgetrf2(a, n_cols, r0 + n1, c0 + n1, m - n1, n2, ipiv, p0 + n1);
        if info == 0 && iinfo > 0 {
            info = iinfo + n1;
        }
        for i in n1..m.min(n) {
            ipiv[p0 + i] += n1;
        }
        for i in n1 + 1..=m.min(n) {
            let ip = ipiv[p0 + i - 1];
            if ip != i {
                for j in c0..c0 + n1 {
                    a.swap(at(r0 + i - 1, j), at(r0 + ip - 1, j));
                }
            }
        }
    }
    info
}

/// R's solve(a): the inverse of a small square matrix (row-major), bit for bit (LAPACK's dgesv over R's BLAS).
pub fn r_solve(a: &[f64], n: usize) -> Result<Vec<f64>> {
    let mut lu = a.to_vec();
    let mut ipiv = vec![0; n];
    let info = dgetrf2(&mut lu, n, 0, 0, n, n, &mut ipiv, 0);
    if info > 0 {
        return Err(Error::msg(format!("Lapack routine dgesv: system is exactly singular: U[{info},{info}] = 0")));
    }
    let mut x: Vec<f64> = (0..n * n).map(|k| f64::from(u8::from(k / n == k % n))).collect();
    let at = |r: usize, c: usize| r * n + c;
    for i in 1..=n {
        let ip = ipiv[i - 1];
        if ip != i {
            for j in 0..n {
                x.swap(at(i - 1, j), at(ip - 1, j));
            }
        }
    }
    for j in 0..n {
        for k in 0..n {
            let bkj = x[at(k, j)];
            for i in k + 1..n {
                x[at(i, j)] = x[at(i, j)] - bkj * lu[at(i, k)];
            }
        }
    }
    for j in 0..n {
        for k in (0..n).rev() {
            x[at(k, j)] /= lu[at(k, k)];
            let bkj = x[at(k, j)];
            for i in 0..k {
                x[at(i, j)] = x[at(i, j)] - bkj * lu[at(i, k)];
            }
        }
    }
    Ok(x)
}

/// (x %*% a) %*% x for every row x of d (n x k), as R computes it (two dgemv).
fn quadratic_forms(d: &[f64], k: usize, a: &[f64]) -> Vec<f64> {
    d.chunks(k)
        .map(|x| {
            let z: Vec<f64> = (0..k)
                .map(|j| {
                    let mut t = 0.0;
                    for i in 0..k {
                        t += a[i * k + j] * x[i];
                    }
                    0.0 + 1.0 * t
                })
                .collect();
            let mut out = 0.0;
            for j in 0..k {
                out += (1.0 * x[j]) * z[j];
            }
            out
        })
        .collect()
}

struct Mahal;

impl Operator for Mahal {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "cost.mahal",
            "The Mahalanobis transition of a stack of maps (gdistance's transition(brick, \"mahal\")): for every \
             pair of neighbouring cells with values in all maps, the Mahalanobis distance d between their values \
             (with the inverse of the maps' covariance); the connection is mean(d) / (d + mean(d)). R's cov, \
             solve, %*% and mean, to the bit.",
            Access::Global,
        )
        .input(PortSpec::new("maps", Type::Stack, "two or more maps"))
        .output(PortSpec::new("transition", Type::Stack, "a symmetric transition"))
        .param(PortSpec::optional("directions", Type::Integer, "4, 8 (default) or 16").choices([4, 8, 16]))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |e: Error| Error::msg(format!("node {:?}: {e}", args.node));
        let Some(Value::Stack(s)) = args.get("maps") else { return Err(fail(Error::msg("connect a stack of maps"))) };
        let k = s.layers.len();
        if k < 2 {
            return Err(fail(Error::msg("the Mahalanobis transition needs two or more maps")));
        }
        let directions: i32 = args.param("directions", 8)?;
        let mut t = on_grid(&s.grid, directions, true, "conductance").map_err(fail)?;
        let (ny, nx) = (s.grid.height as i64, s.grid.width as i64);
        let n = (ny * nx) as usize;
        let row = |c: usize| -> Vec<f64> { s.layers.iter().map(|l| l[c]).collect() };
        let complete: Vec<bool> = (0..n).map(|c| s.layers.iter().all(|l| !l[c].is_nan())).collect();
        let data: Vec<usize> = (0..n).filter(|&c| complete[c]).collect();
        // raster::adjacent(pairs = TRUE, target = the cells with data), in its order
        let (mut froms, mut tos) = (Vec::new(), Vec::new());
        for &(dr, dc) in adjacent_order(directions) {
            for &c in &data {
                let (r, col) = (c as i64 / nx, c as i64 % nx);
                let (r2, mut c2) = (r + dr, col + dc);
                if t.layout.wrap {
                    c2 = c2.rem_euclid(nx);
                }
                if r2 < 0 || r2 >= ny || c2 < 0 || c2 >= nx {
                    continue;
                }
                let to = (r2 * nx + c2) as usize;
                if complete[to] {
                    froms.push(c);
                    tos.push(to);
                }
            }
        }
        let mut diff = Vec::with_capacity(froms.len() * k);
        for (&a, &b) in froms.iter().zip(&tos) {
            let (x, y) = (row(a), row(b));
            diff.extend(x.iter().zip(&y).map(|(p, q)| p - q));
        }
        let obs: Vec<f64> = data.iter().flat_map(|&c| row(c)).collect();
        let cov = ffi::cost_r_cov(&obs, data.len() as i64, k as i64)?;
        let inv = r_solve(&cov, k).map_err(fail)?;
        let q = quadratic_forms(&diff, k, &inv);
        let d = ffi::cost_rmath("sqrt", &q, 0.0)?;
        let m = ffi::cost_r_mean(&d);
        let w: Vec<f64> = d.iter().map(|v| m / (v + m)).collect();
        // both orientations of a pair carry the same bits: the lower cell first, into the symmetric layout
        let nb = t.neighbours(directions, true)?;
        let mut at = std::collections::HashMap::new();
        for (p, &b) in nb.iter().enumerate() {
            if b >= 0 {
                let c = (p % n) as i64;
                at.entry((c.min(b), c.max(b))).or_insert(p);
            }
        }
        let mut out = vec![0.0; nb.len()];
        for ((&a, &b), v) in froms.iter().zip(&tos).zip(w) {
            if a < b
                && let Some(&p) = at.get(&(a as i64, b as i64))
            {
                out[p] = v;
            }
        }
        t.values = out;
        Ok(outputs([("transition", t.value()?)]))
    }
}

impl Transition {
    /// The matrix's value at (from, to): the connection from a cell to a neighbour (0 none).
    fn at(&self, offs: &[(i32, i32)], from: i64, to: i64) -> f64 {
        let nx = self.grid.width as i64;
        let (dr, mut dc) = (to / nx - from / nx, to % nx - from % nx);
        if self.layout.wrap && dc.abs() > 2 {
            dc = if dc > 0 { dc - nx } else { dc + nx };
        }
        let n = self.cells();
        let find = |o: (i64, i64)| offs.iter().position(|&(r, c)| (i64::from(r), i64::from(c)) == o);
        if let Some(k) = find((dr, dc)) {
            return self.values[k * n + from as usize];
        }
        if self.layout.symmetric
            && let Some(k) = find((-dr, -dc))
        {
            return self.values[k * n + to as usize];
        }
        0.0
    }
}

struct PathInc;

impl Operator for PathInc {
    fn signature(&self) -> OpSignature {
        transition_port(OpSignature::new(
            "cost.path_inc",
            "The overlap and non-overlap of the routes from a common origin to each location (gdistance's pathInc \
             through terraflux-py's C++, van Etten & Hijmans 2010): the flow of a random walk (or, with theta, of \
             randomised shortest paths) from the origin to each location on every connection, then for each pair \
             of locations the sum over the connections of min(f1, f2) (overlap) or max(f1, f2)(1 - min) - min \
             (non-overlap), weighted by the cost of each connection or by weights (a transition, or a set: \
             cost.barriers, cost.areas; a result per transition).",
            Access::Global,
        ))
        .input(PortSpec::new("origin", Type::Vector, "the common origin (one point)"))
        .input(PortSpec::new("from", Type::Vector, "the locations"))
        .input(PortSpec::optional("to", Type::Vector, "other locations (default: the pairs among from)"))
        .input(PortSpec::optional("weights", Type::Stack, "a transition or a set (default: the costs)"))
        .output(PortSpec::new("overlap", Type::Table, "a row per weight and location: its numbers, then each pair's"))
        .output(PortSpec::new("nonoverlap", Type::Table, "the same, of the non-overlap"))
        .param(PortSpec::optional("theta", Type::Number, "randomised shortest paths, 0 to 20 (default: random walks)"))
        .param(PortSpec::optional(
            "gdistance_compat",
            Type::Bool,
            "random walks: gdistance's grounded cell (default true)",
        ))
    }

    fn run(&self, ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |m: String| Error::msg(format!("node {:?}: {m}", args.node));
        let t = Transition::of(args, "transition")?;
        let theta = if args.params.get("theta").is_none_or(|v| v.is_null()) {
            if !t.is_symmetric()? {
                return Err(fail("path_inc without theta needs a symmetric transition".into()));
            }
            f64::NAN
        } else {
            theta_of(args)?
        };
        let oc = cells_of(args, "origin", &t)?;
        if oc.len() != 1 || oc[0] < 0 {
            return Err(fail("path_inc needs one origin inside the grid".into()));
        }
        let l = &t.layout;
        let core = t.core();
        let edges = ffi::cost_graph_edges(&t.values, &core, l.directions, l.symmetric)?;
        let ne = edges.value.len();
        let inf0 = |v: f64| if v.is_infinite() { 0.0 } else { v };
        let r: Vec<Vec<f64>> = if args.get("weights").is_some() {
            let set = Transition::set_of(args, "weights")?;
            let mut r = Vec::new();
            for w in set {
                let (gw, gt) = (&w.grid, &t.grid);
                if gw.width != gt.width
                    || gw.height != gt.height
                    || w.layout.extent != l.extent
                    || w.layout.lonlat != l.lonlat
                {
                    return Err(fail("the weight is on another grid".into()));
                }
                let offs = w.offsets()?;
                let conductance = w.layout.matrix_values == "conductance";
                r.push(
                    edges
                        .from
                        .iter()
                        .zip(&edges.to)
                        .map(|(&a, &b)| {
                            let v = w.at(&offs, a, b);
                            inf0(if conductance { 1.0 / v } else { v })
                        })
                        .collect(),
                );
            }
            r
        } else {
            vec![edges.value.iter().map(|v| inf0(1.0 / v)).collect()]
        };
        let nr = r.len();
        let rflat: Vec<f64> = r.concat();
        let fc = cells_of(args, "from", &t)?;
        let tc = if args.get("to").is_some() { Some(cells_of(args, "to", &t)?) } else { None };
        let quirk: bool = args.param("gdistance_compat", true)?;
        let flows = |cells: &[i64]| -> Result<(Vec<i64>, Vec<f64>)> {
            let u = unique(cells);
            let f = ffi::cost_path_flows(&t.values, &core, l.directions, l.symmetric, oc[0], &u, theta, quirk)
                .map_err(|e| fail(e.to_string()))?;
            Ok((u, f))
        };
        let (ua, mut fa) = flows(&fc)?;
        let (ub, mut fb) = match &tc {
            None => (ua.clone(), fa.clone()),
            Some(tc) => flows(tc)?,
        };
        // (every walk to another cell passes somewhere: no flow at all is exp(-theta cost) below the smallest number)
        let mut lost = 0;
        for (cells, f, told) in [(&ua, &mut fa, true), (&ub, &mut fb, tc.is_some())] {
            for (p, &c) in cells.iter().enumerate() {
                let of = &mut f[p * ne..(p + 1) * ne];
                if theta > 0.0 && c != oc[0] && of.iter().all(|v| *v == 0.0) {
                    of.fill(f64::NAN);
                    lost += usize::from(told);
                }
            }
        }
        if lost > 0 {
            ctx.warn(format!(
                "theta {theta} is too large for these costs: the walks to {lost} of the locations have a probability too \
                 small to compute, so they have no overlap. theta is per unit of cost: try one some hundreds of times \
                 smaller"
            ));
        }
        let (na, nb) = (ua.len(), ub.len());
        let upper = tc.is_none();
        let res = ffi::cost_path_overlap(&fa, na as i64, &fb, nb as i64, ne as i64, &rflat, nr as i64, &[0, 1], upper)?;
        // locations off the graph (their flows are NaN): no result
        let off = |f: &[f64], n: usize| -> Vec<bool> {
            (0..n).map(|p| f[p * ne..(p + 1) * ne].iter().any(|v| v.is_nan())).collect()
        };
        let (off_a, off_b) = (off(&fa, na), off(&fb, nb));
        let index =
            |cells: &[i64], u: &[i64], off: &[bool]| -> Vec<i64> {
                cells
                    .iter()
                    .map(|&c| {
                        if c < 0 { -1 } else { u.binary_search(&c).map_or(-1, |p| if off[p] { -1 } else { p as i64 }) }
                    })
                    .collect()
            };
        let ia = index(&fc, &ua, &off_a);
        let ib = match &tc {
            None => ia.clone(),
            Some(tc) => index(tc, &ub, &off_b),
        };
        let nt = ib.len();
        let mut tables = Vec::new();
        for f in 0..2 {
            let mut table = Table::new(
                ["weight".to_string(), "point".to_string()]
                    .into_iter()
                    .chain((1..=nt).map(|j| j.to_string()))
                    .collect(),
            );
            for li in 0..nr {
                let base = (f * nr + li) * na * nb;
                let v = |p: usize, q: usize| -> f64 {
                    let x = res[base + p * nb + q];
                    if off_a[p] || off_b[q] {
                        return f64::NAN;
                    }
                    x
                };
                // np.triu(v) + np.triu(v, 1).T
                let sym = |p: usize, q: usize| -> f64 {
                    let a = if p <= q { v(p, q) } else { 0.0 };
                    let b = if q < p { v(q, p) } else { 0.0 };
                    a + b
                };
                for (i, &pa) in ia.iter().enumerate() {
                    let mut row = vec![(li + 1) as f64, (i + 1) as f64];
                    for (j, &pb) in ib.iter().enumerate() {
                        row.push(if pa < 0 || pb < 0 {
                            f64::NAN
                        } else if upper && i == j {
                            0.0
                        } else if upper {
                            sym(pa as usize, pb as usize)
                        } else {
                            v(pa as usize, pb as usize)
                        });
                    }
                    table.rows.push(row);
                }
            }
            tables.push(table);
        }
        let non = tables.pop().unwrap();
        Ok(outputs([("overlap", Value::Table(tables.pop().unwrap())), ("nonoverlap", Value::Table(non))]))
    }
}

struct EnergyLandscape;

impl Operator for EnergyLandscape {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "cost.energy_landscape",
            "The energy cost of walking over a terrain (the R package enerscape 1.2.0, Berti et al. 2022, through \
             terraflux-py's C++, bit for bit): the cost of getting onto each cell, averaged over its 4 or 8 \
             neighbours, each the energy of walking from the neighbour onto the cell over the distance in three \
             dimensions and the slope between their heights. The animal model is Pontzer's (2016) allometric cost \
             of locomotion for a body mass in kg, lowest on a gentle descent; the human one is Looney et al.'s \
             (2019) equation of the energy of walking at a speed v. A resistance surface for least-cost paths and \
             circuit theory (log it to plot it). The border cells, cells with no height in their neighbourhood and \
             costs of exactly 0 have no value. The DEM must be in metres, projected (or without a coordinate \
             system), with square cells.",
            Access::Global,
        )
        .input(PortSpec::new("dem", Type::Map, "the elevation, in metres"))
        .output(PortSpec::new("energy", Type::Map, "the energy of walking onto each cell, in J or kcal"))
        .output(PortSpec::new("conductance", Type::Map, "1 / energy (no value where the energy has none or is 0)"))
        .param(PortSpec::new("mass", Type::Number, "the body mass, in kg (above 0)"))
        .param(PortSpec::optional("unit", Type::Text, "joule (default) or kcal").choices(["joule", "kcal"]))
        .param(PortSpec::optional("neigh", Type::Integer, "the neighbours of a cell: 4 or 8 (default)").choices([4, 8]))
        .param(
            PortSpec::optional("model", Type::Text, "animal (Pontzer 2016, default) or human (Looney et al. 2019)")
                .choices(["animal", "human"]),
        )
        .param(PortSpec::optional("v", Type::Number, "model human: the walking speed in m/s (default 1.39)"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |m: String| Error::msg(format!("node {:?}: {m}", args.node));
        let dem = args.map("dem")?;
        let unit: String = args.param("unit", "joule".to_string())?;
        let model: String = args.param("model", "animal".to_string())?;
        let neigh: i64 = args.param("neigh", 8)?;
        if unit != "joule" && unit != "kcal" {
            return Err(fail(format!("unit must be one of joule, kcal, got {unit:?}")));
        }
        if model != "animal" && model != "human" {
            return Err(fail(format!("model must be one of animal, human, got {model:?}")));
        }
        if neigh != 4 && neigh != 8 {
            return Err(fail(format!("neigh must be 4 or 8, got {neigh}")));
        }
        let Some(mass) = args.opt_param::<f64>("mass")? else {
            return Err(fail("mass: the body mass in kg (a positive number)".into()));
        };
        if !(mass > 0.0 && mass.is_finite()) {
            return Err(fail(format!("mass must be a positive number (kg), got {mass}")));
        }
        let v = args.opt_param::<f64>("v")?;
        if model == "animal" && v.is_some() {
            return Err(fail("v (the walking speed) is for model human".into()));
        }
        let speed = v.unwrap_or(1.39);
        if !(speed > 0.0 && speed.is_finite()) {
            return Err(fail(format!("v must be a positive speed (m/s), got {speed}")));
        }
        let g = &dem.grid;
        let (lonlat, [xmin, xmax, ymin, ymax]) = {
            let t = g.transform;
            if t[2] != 0.0 || t[4] != 0.0 {
                return Err(fail("rotated rasters are not supported".into()));
            }
            let crs = crate::prepare::crs_of(g);
            let ll = crs
                .as_deref()
                .is_some_and(|c| c.contains("longlat") || terraflux_gdal::is_geographic(c).unwrap_or(false));
            (ll, [t[0], t[0] + g.width as f64 * t[1], t[3] + g.height as f64 * t[5], t[3]])
        };
        if lonlat {
            return Err(fail(
                "dem: the CRS is in degrees; project it to metres first (the energies need metres)".into(),
            ));
        }
        // the cell sizes as the library takes them, from the extent
        let (dx, dy) = ((xmax - xmin) / g.width as f64, (ymax - ymin) / g.height as f64);
        // (a NaN size is not square either)
        if (dx - dy).abs().partial_cmp(&1e-2).is_none_or(|o| o.is_gt()) {
            return Err(fail(format!(
                "dem: the cells must be square (sizes {dx} x {dy}); resample it to square cells"
            )));
        }
        let en = ffi::cost_energy_landscape(
            &dem.data,
            g.height as i64,
            g.width as i64,
            mass,
            dx,
            neigh as i32,
            model == "human",
            speed,
            unit == "kcal",
            crate::threads::current() as i32,
        )?;
        let cond: Vec<f64> = en.iter().map(|&e| if e != 0.0 { 1.0 / e } else { f64::NAN }).collect();
        Ok(outputs([
            ("energy", Value::Map(Map::new(g.clone(), en))),
            ("conductance", Value::Map(Map::new(g.clone(), cond))),
        ]))
    }
}
