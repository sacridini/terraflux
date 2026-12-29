//! The carbon lost by land change released over the years (`carbon.release`): what each pool loses where a class
//! gives way to another is committed in the year of the change, and leaves by the pool's own schedule: at once, in
//! equal parts over some years, or by a constant rate of decay. A bookkeeping model (Houghton et al. 1983), with the
//! schedule of Verra's VMD0055 v1.1 (its section on the emissions of unplanned deforestation) by name.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Deserialize;
use terraflux_graph::{Access, OpSignature, PortSpec, Type};

use crate::change_analysis::Series;
use crate::value::class_label;
use crate::{Args, Ctx, Error, Map, Operator, Outputs, Registry, Result, Table, Value, outputs};

pub fn register(r: &mut Registry) {
    r.add(Arc::new(Release));
}

/// A part of what a pool loses, and how it leaves: `years` (equal parts), `rate` (decay) or neither (at once).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    #[serde(default = "whole")]
    share: f64,
    years: Option<f64>,
    rate: Option<f64>,
}

fn whole() -> f64 {
    1.0
}

/// A pool's schedule as it is written: "immediate", one part, or parts whose shares sum to 1.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Schedule {
    Name(String),
    One(Part),
    Many(Vec<Part>),
}

impl Part {
    /// The share of the pool's loss released `age` years after the change (0: the year of the change itself).
    fn released(&self, age: usize) -> f64 {
        let a = age as f64;
        self.share
            * match (self.years, self.rate) {
                (Some(n), _) => {
                    if a < n {
                        1.0 / n
                    } else {
                        0.0
                    }
                }
                (None, Some(r)) => (-r * a).exp() * -(-r).exp_m1(),
                (None, None) => f64::from(age == 0),
            }
    }
}

impl Schedule {
    fn parts(self, pool: &str) -> std::result::Result<Vec<Part>, String> {
        let parts = match self {
            Schedule::Name(n) if n == "immediate" => vec![Part { share: 1.0, years: None, rate: None }],
            Schedule::Name(n) => {
                return Err(format!(
                    "release: {pool}: {n:?} is not \"immediate\", {{years}}, {{rate}} or a list of parts"
                ));
            }
            Schedule::One(p) => vec![p],
            Schedule::Many(v) => v,
        };
        for p in &parts {
            if p.years.is_some() && p.rate.is_some() {
                return Err(format!("release: {pool}: give years or a rate, not both"));
            }
            if p.years.is_some_and(|n| !(n >= 1.0 && n.fract() == 0.0)) {
                return Err(format!("release: {pool}: years must be a whole number, 1 or more"));
            }
            if p.rate.is_some_and(|r| !(r >= 0.0 && r.is_finite())) {
                return Err(format!("release: {pool}: the rate must be 0 (never released) or more, a year"));
            }
            if !(0.0..=1.0).contains(&p.share) {
                return Err(format!("release: {pool}: a share must be between 0 and 1"));
            }
        }
        let sum: f64 = parts.iter().map(|p| p.share).sum();
        if (sum - 1.0).abs() > 1e-9 {
            return Err(format!("release: {pool}: the shares sum to {sum}, not 1"));
        }
        Ok(parts)
    }
}

/// VMD0055 v1.1: above-ground biomass and litter at the change, below-ground biomass and dead wood 1/10 a year, soil
/// organic carbon and wood products 1/20 a year.
fn vmd0055(pool: &str) -> std::result::Result<Vec<Part>, String> {
    let years = match pool {
        "above_ground" | "litter" => None,
        "below_ground" | "dead_wood" => Some(10.0),
        "soil" | "wood_products" => Some(20.0),
        _ => {
            return Err(format!(
                "release: VMD0055 has the pools above_ground, litter, below_ground, dead_wood, soil and wood_products, \
                 not {pool:?}"
            ));
        }
    };
    Ok(vec![Part { share: 1.0, years, rate: None }])
}

/// The schedules of the pools, in the pools' order.
fn schedules(args: &Args, pools: &[String]) -> std::result::Result<Vec<Vec<Part>>, String> {
    match args.params.get("release") {
        None => Err("give how each pool is released (setting release)".into()),
        Some(serde_json::Value::String(s)) if s == "vmd0055" => pools.iter().map(|p| vmd0055(p)).collect(),
        Some(serde_json::Value::Object(o)) => {
            if let Some(k) = o.keys().find(|k| !pools.contains(k)) {
                return Err(format!("release: no class has a stock of the pool {k:?}"));
            }
            pools
                .iter()
                .map(|p| {
                    let v = o.get(p).ok_or_else(|| format!("release: the pool {p:?} has no schedule"))?;
                    let s: Schedule = serde_json::from_value(v.clone()).map_err(|_| {
                        format!("release: {p}: give \"immediate\", {{years}}, {{rate}} or a list of parts")
                    })?;
                    s.parts(p)
                })
                .collect()
        }
        Some(_) => Err("release: a schedule per pool, or \"vmd0055\"".into()),
    }
}

/// The stocks of the pools by class, tC/ha, and the pools (every class has all of them).
#[allow(clippy::type_complexity)]
fn stocks(args: &Args) -> std::result::Result<(BTreeMap<u64, Vec<f64>>, Vec<String>), String> {
    let given: BTreeMap<String, BTreeMap<String, f64>> =
        args.opt_param("stock").map_err(|e| e.to_string())?.ok_or("give the stocks of the classes (setting stock)")?;
    let mut pools: Vec<String> = given.values().flat_map(|m| m.keys().cloned()).collect();
    pools.sort();
    pools.dedup();
    if pools.is_empty() {
        return Err("stock: a pool at least".into());
    }
    let mut out = BTreeMap::new();
    for (k, m) in &given {
        let c: f64 = k.trim().parse().map_err(|_| format!("stock: {k:?} is not a class"))?;
        let row: std::result::Result<Vec<f64>, String> = pools
            .iter()
            .map(|p| match m.get(p) {
                Some(v) if v.is_finite() && *v >= 0.0 => Ok(*v),
                Some(v) => Err(format!("stock: the class {k} has a stock of {v} in the pool {p:?}")),
                None => Err(format!("stock: the class {k} has no stock of the pool {p:?} (0 if it holds none)")),
            })
            .collect();
        out.insert(c.to_bits(), row?);
    }
    Ok((out, pools))
}

/// A year of a series: a whole number.
fn whole_year(t: f64) -> std::result::Result<i64, String> {
    if t.fract() == 0.0 && t.abs() < 1e6 {
        Ok(t as i64)
    } else {
        Err(format!("the dates must be whole years, not {t}"))
    }
}

struct Release;

impl Operator for Release {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "carbon.release",
            "The emissions of land change over the years, by carbon pool: what a pool loses where a class gives way to \
             another is committed in the year of the change and released by the pool's schedule, at once, in equal \
             parts over some years or by a constant rate of decay (a bookkeeping model). The year of a change is the \
             first of its release. What a pool gains is a removal in the year of the change; for the growth of a \
             secondary forest with its age, use carbon.emissions.",
            Access::Global,
        )
        .input(PortSpec::new("maps", Type::Raster, "the maps of classes, a layer per date (years)"))
        .output(PortSpec::new(
            "years",
            Type::Table,
            "a row per year: year, committed, released, removals, net (released less removals), stored (committed and \
             not released yet), t of CO2 or of C",
        ))
        .output(PortSpec::new(
            "pools",
            Type::Table,
            "a row per year and pool: year, pool, committed, released, removals, stored",
        ))
        .output(PortSpec::new("committed", Type::Map, "every cell's committed emission over the series, t per hectare"))
        .param(PortSpec::new("stock", Type::Any, "the stock of each class in each pool, tC/ha: {class: {pool: stock}}"))
        .param(PortSpec::new(
            "release",
            Type::Any,
            "how each pool's loss is released: {pool: \"immediate\", {years} (equal parts), {rate} (decay a year; 0 \
             never) or a list of {share, years or rate} whose shares sum to 1}; or \"vmd0055\", Verra's: \
             above_ground and litter at once, below_ground and dead_wood over 10 years, soil and wood_products over 20",
        ))
        .param(PortSpec::optional("until", Type::Integer, "the last year of the tables (default: the last map's)"))
        .param(
            PortSpec::optional(
                "timing",
                Type::Text,
                "the year of the changes between two maps: even (default, the same area every year of the period) or \
                 end (all in the later map's year, as carbon.emissions)",
            )
            .choices(["even", "end"]),
        )
        .param(PortSpec::optional("co2", Type::Bool, "in tonnes of CO2 (C × 44/12; default true), else of carbon"))
        .param(PortSpec::optional("times", Type::Any, "the years of the maps (default: the layers' names)"))
        .param(PortSpec::optional(
            "cell_area",
            Type::Number,
            "a cell's area in m2 (default: the cells' sides)",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let fail = |m: String| Error::msg(format!("node {:?}: {m}", args.node));
        let s = Series::of(args, "maps")?;
        let (stock, pools) = stocks(args).map_err(fail)?;
        let parts = schedules(args, &pools).map_err(fail)?;
        let factor = if args.param("co2", true)? { 44.0 / 12.0 } else { 1.0 };
        let even = match args.param("timing", "even".to_string())?.as_str() {
            "even" => true,
            "end" => false,
            t => return Err(fail(format!("timing: {t:?} is not even or end"))),
        };
        let years =
            s.times.iter().map(|t| whole_year(*t)).collect::<std::result::Result<Vec<i64>, _>>().map_err(fail)?;
        if years.windows(2).any(|w| w[1] <= w[0]) {
            return Err(fail("the years of the maps must increase".into()));
        }
        let (first, last) = (years[0] + 1, years[years.len() - 1]);
        let until = args.opt_param::<i64>("until")?.unwrap_or(last);
        if until < last || until - last > 10_000 {
            return Err(fail(format!("until: a year from {last}, the last map's, on")));
        }
        let ny = (until - first + 1) as usize;
        let np = pools.len();
        let ha = s.cell_area / 10_000.0;
        // what each pool commits and gains in each year, t
        let mut committed = vec![vec![0.0; ny]; np];
        let mut gained = vec![vec![0.0; ny]; np];
        let mut map: Vec<f64> = s.maps[0].iter().map(|v| if v.is_nan() { f64::NAN } else { 0.0 }).collect();
        for t in 1..s.maps.len() {
            let (a, b) = (&s.maps[t - 1], &s.maps[t]);
            // the cells of each transition, then its stocks: one product per pair of classes, not per cell
            let mut cells: BTreeMap<(u64, u64), f64> = BTreeMap::new();
            for i in 0..a.len() {
                if a[i].is_nan() || b[i].is_nan() {
                    map[i] = f64::NAN;
                } else if a[i] != b[i] {
                    *cells.entry((a[i].to_bits(), b[i].to_bits())).or_default() += 1.0;
                }
            }
            let span = if even { years[t - 1] + 1..=years[t] } else { years[t]..=years[t] };
            let n = (span.end() - span.start() + 1) as f64;
            let mut loss: BTreeMap<(u64, u64), f64> = BTreeMap::new();
            for (&(from, to), &count) in &cells {
                let of = |c: u64| {
                    stock.get(&c).ok_or_else(|| {
                        fail(format!("the class {} has no stocks (setting stock)", class_label(f64::from_bits(c))))
                    })
                };
                let (x, y) = (of(from)?, of(to)?);
                let mut lost = 0.0;
                for p in 0..np {
                    let d = (x[p] - y[p]) * factor;
                    let into = if d > 0.0 { &mut committed[p] } else { &mut gained[p] };
                    for year in span.clone() {
                        into[(year - first) as usize] += d.abs() * count * ha / n;
                    }
                    lost += d.max(0.0);
                }
                loss.insert((from, to), lost);
            }
            for i in 0..a.len() {
                if !map[i].is_nan() && a[i] != b[i] {
                    map[i] += loss[&(a[i].to_bits(), b[i].to_bits())];
                }
            }
        }
        let mut by_year =
            Table::new(["year", "committed", "released", "removals", "net", "stored"].map(String::from).to_vec());
        let mut by_pool =
            Table::new(["year", "pool", "committed", "released", "removals", "stored"].map(String::from).to_vec());
        by_pool.labels.insert("pool".into(), pools.clone());
        let mut stored = vec![0.0; np];
        for y in 0..ny {
            let year = (first + y as i64) as f64;
            let mut sum = [0.0; 4];
            for p in 0..np {
                let released: f64 = (0..=y)
                    .filter(|&c| committed[p][c] != 0.0)
                    .map(|c| committed[p][c] * parts[p].iter().map(|q| q.released(y - c)).sum::<f64>())
                    .sum();
                stored[p] += committed[p][y] - released;
                // the last of a release leaves rounding behind
                if stored[p].abs() < 1e-12 * committed[p].iter().sum::<f64>() {
                    stored[p] = 0.0;
                }
                let row = [committed[p][y], released, gained[p][y], stored[p]];
                by_pool.rows.push(vec![year, (p + 1) as f64, row[0], row[1], row[2], row[3]]);
                sum.iter_mut().zip(row).for_each(|(s, v)| *s += v);
            }
            by_year.rows.push(vec![year, sum[0], sum[1], sum[2], sum[1] - sum[2], sum[3]]);
        }
        Ok(outputs([
            ("years", Value::Table(by_year)),
            ("pools", Value::Table(by_pool)),
            ("committed", Value::Map(Map::new(s.grid.clone(), map))),
        ]))
    }
}
