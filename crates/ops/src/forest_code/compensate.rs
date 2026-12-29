//! The Reserva Legal compensated between properties (`forest_code.compensate`: Lei 12.651/2012, art. 66), as the
//! library's tf.forest_code.compensate: the most area in all, then the least area times distance, by its network
//! simplex (opt/transport.hpp).

use std::collections::BTreeMap;
use std::sync::Arc;

use terraflux_graph::{Access, OpSignature, PortSpec, Type};
use terraflux_ls_sys::ffi;

use super::{fail, on};
use crate::{Args, Ctx, Error, Map, Operator, Outputs, Registry, Result, Table, Value, outputs};

pub(super) fn register(r: &mut Registry) {
    r.add(Arc::new(Compensate));
}

/// The most pairs of properties of a biome taken without a largest distance.
const MOST_PAIRS: usize = 50_000_000;

struct Compensate;

impl Operator for Compensate {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "forest_code.compensate",
            "The Reserva Legal's deficits made up for with other properties' surplus (Lei 12.651/2012, art. 66): an \
             equivalent area in the same biome and, in another state, in a priority area (§§ 5 and 6); what was \
             cleared after 22 July 2008 cannot be compensated. The most area compensated in all and, among the ways \
             to do that, the nearest (the least area times distance). The potential of a region, not a market: \
             prices, owners who do not take part and the states' own rules are not in it.",
            Access::Global,
        )
        .input(PortSpec::new("properties", Type::Map, "the rural properties (ids), as forest_code.reserve's"))
        .input(PortSpec::new(
            "reserve",
            Type::Table,
            "the balance: forest_code.reserve's table, made with vegetation_2008 (without it every deficit is taken \
             as compensable)",
        ))
        .input(PortSpec::optional("biome", Type::Map, "the biomes (codes); a property is of the one it has most of"))
        .input(PortSpec::optional("state", Type::Map, "the states (codes); a property is of the one it has most of"))
        .input(PortSpec::optional(
            "priority",
            Type::Map,
            "the priority areas (non-zero) for the compensation from another state: half a property or more",
        ))
        .output(PortSpec::new(
            "pairs",
            Type::Table,
            "a row per arrangement: property (with the deficit), offered_by, area_ha, distance (between their \
             centres), biome",
        ))
        .output(PortSpec::new(
            "properties",
            Type::Table,
            "a row per property: property, biome and state (with their maps), deficit_ha, compensable_ha, \
             compensated_ha, remaining_ha (the deficit left), offer_ha, used_ha",
        ))
        .output(PortSpec::new(
            "biomes",
            Type::Table,
            "a row per biome: biome, deficit_ha, compensable_ha, offer_ha, compensated_ha, uncovered_ha",
        ))
        .output(PortSpec::new(
            "balance",
            Type::Map,
            "every property's surplus not used (positive) or deficit left (negative), ha",
        ))
        .param(PortSpec::optional(
            "max_distance",
            Type::Number,
            "the largest distance between two properties' centres, map units (default: any)",
        ))
        .param(PortSpec::optional(
            "small_quotas",
            Type::Bool,
            "also offer the vegetation in the Reserva Legal of the properties of up to 4 fiscal modules, which may \
             give quotas (CRA; art. 44, § 4)",
        ))
    }

    fn run(&self, ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        compensate(ctx, args).map_err(|e| fail(args, e))
    }
}

/// The most frequent value of each property (the smallest of equals), NaN without any.
fn majority(m: &Map, of: &[usize], k: usize) -> Vec<f64> {
    let mut counts: Vec<Vec<(f64, u64)>> = vec![Vec::new(); k];
    for (&q, &v) in of.iter().zip(m.data.iter()) {
        if q == usize::MAX || v.is_nan() {
            continue;
        }
        match counts[q].iter_mut().find(|(c, _)| *c == v) {
            Some((_, n)) => *n += 1,
            None => counts[q].push((v, 1)),
        }
    }
    counts
        .iter()
        .map(|c| c.iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.total_cmp(&a.0))).map_or(f64::NAN, |(v, _)| *v))
        .collect()
}

fn compensate(ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
    let p = args.map("properties")?;
    let Some(Value::Table(table)) = args.get("reserve") else {
        return Err(Error::msg("reserve: the balance's table (forest_code.reserve)"));
    };
    let map = |name: &str| -> Result<Option<&Map>> {
        let m = args.opt_map(name)?;
        if m.is_some_and(|m| m.data.len() != p.data.len()) {
            return Err(Error::msg(format!("{name} and the properties differ in size")));
        }
        Ok(m)
    };
    let max_distance: Option<f64> = args.opt_param("max_distance")?;
    // the properties, by their ids
    let mut ids: Vec<f64> = p.data.iter().copied().filter(|v| on(*v)).collect();
    ids.sort_by(f64::total_cmp);
    ids.dedup();
    let k = ids.len();
    let index: BTreeMap<u64, usize> = ids.iter().enumerate().map(|(i, v)| (v.to_bits(), i)).collect();
    let of: Vec<usize> = p.data.iter().map(|v| if on(*v) { index[&v.to_bits()] } else { usize::MAX }).collect();
    let column = |name: &str| table.columns.iter().position(|c| c == name);
    let need_column = |name: &str| column(name).ok_or_else(|| Error::msg(format!("reserve has no column {name:?}")));
    let id = need_column("property")?;
    let mut row = vec![usize::MAX; k];
    for (i, r) in table.rows.iter().enumerate() {
        if let Some(&q) = index.get(&r[id].to_bits()) {
            row[q] = i;
        }
    }
    if table.rows.len() != k || row.contains(&usize::MAX) {
        return Err(Error::msg("the properties are not those of the balance"));
    }
    let values = |c: usize| -> Vec<f64> { row.iter().map(|&i| table.rows[i][c]).collect() };
    let deficit = values(need_column("deficit_ha")?);
    let mut offer = values(need_column("surplus_ha")?);
    let old = column("deficit_2008_ha").map_or_else(|| vec![f64::NAN; k], values);
    if old.iter().all(|v| v.is_nan()) && deficit.iter().any(|d| *d > 0.0) {
        ctx.warn("the balance has no vegetation of 22 July 2008: every deficit is taken as compensable");
    }
    let need: Vec<f64> = deficit.iter().zip(&old).map(|(d, o)| if o.is_nan() { *d } else { d.min(*o) }).collect();
    if args.param("small_quotas", false)? {
        let (modules, counted) = (values(need_column("modules")?), values(need_column("counted_ha")?));
        for q in 0..k {
            if modules[q] <= 4.0 && deficit[q] <= 0.0 {
                offer[q] = counted[q];
            }
        }
    }
    let (biome, state) = (map("biome")?, map("state")?);
    let kind = biome.map_or_else(|| vec![1.0; k], |m| majority(m, &of, k));
    let place = state.map_or_else(|| vec![1.0; k], |m| majority(m, &of, k));
    // their centres, and those in the priority areas
    let nx = p.grid.width;
    let t = p.grid.transform;
    let priority = map("priority")?;
    let (mut cells, mut col, mut line, mut inside) = (vec![0.0; k], vec![0.0; k], vec![0.0; k], vec![0.0; k]);
    for (i, &q) in of.iter().enumerate().filter(|(_, q)| **q != usize::MAX) {
        cells[q] += 1.0;
        col[q] += (i % nx) as f64;
        line[q] += (i / nx) as f64;
        inside[q] += f64::from(u8::from(priority.is_some_and(|m| on(m.data[i]))));
    }
    let x: Vec<f64> = (0..k).map(|q| t[0] + (col[q] / cells[q] + 0.5) * t[1]).collect();
    let y: Vec<f64> = (0..k).map(|q| t[3] + (line[q] / cells[q] + 0.5) * t[5]).collect();
    let first: Vec<bool> = (0..k).map(|q| inside[q] / cells[q] >= 0.5).collect();

    let known = |q: usize| !kind[q].is_nan() && !place[q].is_nan();
    let mut kinds: Vec<f64> = kind.iter().copied().filter(|v| !v.is_nan()).collect();
    kinds.sort_by(f64::total_cmp);
    kinds.dedup();
    let mut pairs: Vec<(usize, usize, f64, f64)> = Vec::new();
    for (step, b) in kinds.iter().enumerate() {
        ctx.progress(Some(step as f64 / kinds.len() as f64), "the pairs of properties");
        let buy: Vec<usize> = (0..k).filter(|&q| kind[q] == *b && known(q) && need[q] > 0.0).collect();
        let sell: Vec<usize> = (0..k).filter(|&q| kind[q] == *b && known(q) && offer[q] > 0.0).collect();
        if max_distance.is_none() && buy.len() * sell.len() > MOST_PAIRS {
            return Err(Error::msg(format!(
                "{} x {} pairs of properties in a biome: give max_distance",
                buy.len(),
                sell.len()
            )));
        }
        // the pairs the law and the distance allow
        let (mut start, mut seller, mut distance) = (vec![0i64], Vec::new(), Vec::new());
        for &a in &buy {
            for (j, &z) in sell.iter().enumerate() {
                let d = (x[z] - x[a]).hypot(y[z] - y[a]);
                if (place[z] == place[a] || first[z]) && max_distance.is_none_or(|m| d <= m) {
                    seller.push(j as i32);
                    distance.push(d);
                }
            }
            start.push(seller.len() as i64);
        }
        if seller.is_empty() {
            continue;
        }
        let needs: Vec<f64> = buy.iter().map(|&q| need[q]).collect();
        let offers: Vec<f64> = sell.iter().map(|&q| offer[q]).collect();
        let area = ffi::opt_transport(&needs, &offers, &start, &seller, &distance)?;
        for (i, &a) in buy.iter().enumerate() {
            for e in start[i] as usize..start[i + 1] as usize {
                if area[e] > 1e-9 {
                    pairs.push((a, sell[seller[e] as usize], area[e], distance[e]));
                }
            }
        }
    }
    pairs.sort_by_key(|v| (v.0, v.1));
    let (mut done, mut used) = (vec![0.0; k], vec![0.0; k]);
    let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut arranged = Table::new(names(&["property", "offered_by", "area_ha", "distance", "biome"]));
    for &(a, z, area, d) in &pairs {
        done[a] += area;
        used[z] += area;
        arranged.rows.push(vec![ids[a], ids[z], area, d, kind[a]]);
    }
    let left: Vec<f64> = (0..k).map(|q| (deficit[q] - done[q]).max(0.0)).collect();
    let mut columns = vec!["property"];
    columns.extend(biome.map(|_| "biome"));
    columns.extend(state.map(|_| "state"));
    columns.extend(["deficit_ha", "compensable_ha", "compensated_ha", "remaining_ha", "offer_ha", "used_ha"]);
    let mut per = Table::new(names(&columns));
    let mut sums: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
    for q in 0..k {
        let mut r = vec![ids[q]];
        r.extend(biome.map(|_| kind[q]));
        r.extend(state.map(|_| place[q]));
        r.extend([deficit[q], need[q], done[q], left[q], offer[q], used[q]]);
        per.rows.push(r);
        if let Some(b) = kinds.iter().position(|b| *b == kind[q]) {
            let s = sums.entry(b).or_default();
            for (s, v) in s.iter_mut().zip([deficit[q], need[q], offer[q], done[q]]) {
                *s += v;
            }
        }
    }
    let mut by_biome =
        Table::new(names(&["biome", "deficit_ha", "compensable_ha", "offer_ha", "compensated_ha", "uncovered_ha"]));
    for (b, s) in sums {
        by_biome.rows.push(vec![kinds[b], s[0], s[1], s[2], s[3], (s[1] - s[3]).max(0.0)]);
    }
    let balance: Vec<f64> =
        of.iter().map(|&q| if q == usize::MAX { f64::NAN } else { (offer[q] - used[q]).max(0.0) - left[q] }).collect();
    Ok(outputs([
        ("pairs", Value::Table(arranged)),
        ("properties", Value::Table(per)),
        ("biomes", Value::Table(by_biome)),
        ("balance", Value::Map(Map::new(p.grid.clone(), balance))),
    ]))
}
