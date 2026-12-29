//! The edges of tablelands as permanent protection areas (`surface.tableland`: APP das bordas de tabuleiros e
//! chapadas, Lei 12.651/2012, art. 4, VIII), as the library's tf.surface.tableland.

use std::sync::Arc;

use terraflux_graph::{Access, OpSignature, PortSpec, Type};
use terraflux_ls_sys::ffi;

use super::fail;
use crate::forest_code::{groups, nearest};
use crate::{Args, Ctx, Error, Map, Operator, Outputs, Registry, Result, Table, Value, outputs};

pub(super) fn register(r: &mut Registry) {
    r.add(Arc::new(Tableland));
}

struct Tableland;

impl Operator for Tableland {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "surface.tableland",
            "The edges of tablelands and chapadas as permanent protection areas (Lei 12.651/2012, art. 4, VIII): a \
             strip of 100 m from the break line of the relief, on the tableland's side. With CONAMA 303/2002's \
             definitions: a tableland is flat land (slope below 10%) of more than 10 ha that ends in an escarpment, a \
             ramp of 45° or more. A coarse DEM smooths the escarpments: lower scarp then. A map to start from, not a \
             legal boundary.",
            Access::Global,
        )
        .input(PortSpec::new("dem", Type::Map, "the DEM (metres), projected or in longitude / latitude"))
        .output(PortSpec::new("app", Type::Map, "1 in the strip along the edges, 0 elsewhere"))
        .output(PortSpec::new("tableland", Type::Map, "the tableland of each cell (a row of the table), 0 elsewhere"))
        .output(PortSpec::new(
            "table",
            Type::Table,
            "a row per tableland: tableland, area_ha, mean_slope (percent), elevation (mean), edge_cells (its cells at \
             the top of an escarpment)",
        ))
        .param(PortSpec::optional("width", Type::Number, "the strip's width, m (100, the law's least)"))
        .param(PortSpec::optional("flat", Type::Number, "the slope under which a cell is flat, percent (10)"))
        .param(PortSpec::optional("min_area", Type::Number, "the least area of a tableland, hectares (10)"))
        .param(PortSpec::optional("scarp", Type::Number, "the least slope of an escarpment, degrees (45)"))
        .param(PortSpec::optional(
            "gap",
            Type::Number,
            "the widest passage between the flat land and the escarpment, m, where the DEM rounds the break (2 cells)",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        tableland(args).map_err(fail(args))
    }
}

fn tableland(args: &Args) -> Result<Outputs> {
    let m = args.map("dem")?;
    let width: f64 = args.param("width", 100.0)?;
    let flat: f64 = args.param("flat", 10.0)?;
    let min_area: f64 = args.param("min_area", 10.0)?;
    let scarp: f64 = args.param("scarp", 45.0)?;
    if !(width > 0.0 && flat > 0.0 && min_area >= 0.0 && scarp > 0.0 && scarp < 90.0) {
        return Err(Error::msg("width and flat are above 0, min_area 0 or more, scarp between 0 and 90 degrees"));
    }
    let (ny, nx) = m.shape();
    let z = &m.data;
    let (e, lonlat) = crate::surface::extent_of(&m.grid);
    let slope = ffi::surf_terrain(z, nx as i32, ny as i32, &e, lonlat, 8, true, false)?;
    let (dx, dy) = crate::hydro::cells(&m.grid);
    let ha = dx * dy / 10_000.0;
    let reach = args.opt_param::<f64>("gap")?.unwrap_or(2.0 * dx.max(dy));
    let percent = |k: usize| slope[k].to_radians().tan() * 100.0;
    let n = ny * nx;
    let steep: Vec<bool> = (0..n).map(|k| !z[k].is_nan() && slope[k] >= scarp).collect();
    let level: Vec<bool> = (0..n).map(|k| !z[k].is_nan() && percent(k) < flat).collect();
    let (label, sizes) = groups(&level, ny, nx);
    let high = |k: usize| label[k] != usize::MAX && sizes[label[k]] as f64 * ha > min_area;
    // the top of the escarpments: steep cells within the gap of flat land and below it (by more than a flat slope
    // explains), and that land's cells; a steep cell not below it is still the tableland, its slope the cliff's
    let (mut top, mut edge, mut beside) = (vec![false; n], vec![false; n], vec![false; n]);
    let (ri, rj) = ((reach / dy) as i64, (reach / dx) as i64);
    let offsets: Vec<(i64, i64, f64)> = (-ri..=ri)
        .flat_map(|i| (-rj..=rj).map(move |j| (i, j)))
        .map(|(i, j)| (i, j, (i as f64 * dy).hypot(j as f64 * dx)))
        .filter(|&(_, _, far)| far > 0.0 && far <= reach * (1.0 + 1e-9))
        .collect();
    for k in (0..n).filter(|&k| steep[k]) {
        for &(i, j, far) in &offsets {
            let (r, c) = ((k / nx) as i64 + i, (k % nx) as i64 + j);
            if r < 0 || c < 0 || r >= ny as i64 || c >= nx as i64 {
                continue;
            }
            let q = r as usize * nx + c as usize;
            if high(q) {
                beside[k] = true;
                if z[q] - z[k] > far * flat / 100.0 {
                    top[k] = true;
                    edge[q] = true;
                }
            }
        }
    }
    let mut app = vec![false; n];
    if top.contains(&true) {
        // the strip: near the escarpment's top, at the tableland's level (no lower than a flat slope from the nearest
        // cell of its edge explains: not the ramp nor its foot) and joined to that edge
        let (d, _) = nearest(&top, ny, nx, dx, dy);
        let (away, at) = nearest(&edge, ny, nx, dx, dy);
        let near: Vec<bool> = (0..n)
            .map(|k| {
                !z[k].is_nan()
                    && (!steep[k] || (beside[k] && !top[k]))
                    && d[k] - dx.min(dy) / 2.0 <= width * (1.0 + 1e-9)
                    && at[k].is_some_and(|q| z[q] - z[k] <= away[k] * flat / 100.0 + 1e-9)
            })
            .collect();
        let (strip, count) = groups(&near, ny, nx);
        let mut kept = vec![false; count.len()];
        for k in (0..n).filter(|&k| edge[k] && near[k]) {
            kept[strip[k]] = true;
        }
        app = strip.iter().map(|&s| s != usize::MAX && kept[s]).collect();
    }
    // the tablelands with an edge, numbered in the order of their first cells
    let mut id = vec![0usize; sizes.len()];
    for k in (0..n).filter(|&k| edge[k]) {
        id[label[k]] = 1;
    }
    let mut count = 0;
    for v in id.iter_mut().filter(|v| **v > 0) {
        count += 1;
        *v = count;
    }
    let land: Vec<usize> = label.iter().map(|&l| if l == usize::MAX { 0 } else { id[l] }).collect();
    let mut sums = vec![[0.0f64; 4]; count + 1];
    for k in (0..n).filter(|&k| land[k] > 0) {
        let s = &mut sums[land[k]];
        s[0] += 1.0;
        s[1] += percent(k);
        s[2] += z[k];
        s[3] += f64::from(u8::from(edge[k]));
    }
    let mut t =
        Table::new(["tableland", "area_ha", "mean_slope", "elevation", "edge_cells"].map(String::from).to_vec());
    for (i, s) in sums.iter().enumerate().skip(1) {
        t.rows.push(vec![i as f64, s[0] * ha, s[1] / s[0], s[2] / s[0], s[3]]);
    }
    let map = |f: &dyn Fn(usize) -> f64| -> Value {
        let v = (0..n).map(|k| if z[k].is_nan() { f64::NAN } else { f(k) }).collect();
        Value::Map(Map::new(m.grid.clone(), v))
    };
    Ok(outputs([
        ("app", map(&|k| f64::from(u8::from(app[k])))),
        ("tableland", map(&|k| land[k] as f64)),
        ("table", Value::Table(t)),
    ]))
}
