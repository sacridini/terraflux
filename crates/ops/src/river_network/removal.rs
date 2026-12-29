//! The barriers to remove from a river network under a budget (`hydro.remove_barriers`), as the library's
//! tf.hydro.remove_barriers: the best set of removals of every cost up to the budget, for the dendritic connectivity
//! index, by dynamic programming on the river's tree. From the headwaters to the mouth, each segment keeps the sets
//! of removals above it that no other beats in cost, reach and connected pairs.

use std::collections::HashSet;
use std::sync::Arc;

use terraflux_graph::{Access, OpSignature, PortSpec, Type};

use super::{Cut, Segments, cut};
use crate::rivers::dem_and_flats;
use crate::{Args, Ctx, Error, Operator, Outputs, Registry, Result, Table, Value, outputs};

pub(super) fn register(r: &mut Registry) {
    r.add(Arc::new(RemoveBarriers));
}

/// The values of a set that count upstream: what reaches a segment from above it, what it reaches there (one, when
/// symmetric) and the connected pairs, the last one always; the others 0.
type Vals = [f64; 3];

/// Sets of removals under the budget, by cost: their values and their barriers, a bit per segment. `f` and `g`: the
/// factors within which the values and the pairs are the best (1: proven).
#[derive(Debug, Clone)]
pub struct Sets {
    pub cost: Vec<f64>,
    pub vals: Vec<Vals>,
    bits: Vec<Vec<u64>>,
    f: f64,
    pub g: f64,
}

impl Sets {
    pub fn has(&self, set: usize, segment: usize) -> bool {
        self.bits[set][segment / 64] >> (segment % 64) & 1 == 1
    }
}

/// A set before it is kept: its cost, its values and the two it joins (or the one, and whether the barrier goes).
type Candidate = (f64, Vals, u32, u32);

/// The candidates no other beats (none costs as little or less and is as good or better in every value), by cost,
/// thinned to `limit` when there are more: the cheapest of the sets whose values are within a factor 1 + eps, for the
/// smallest eps that will do. That factor, too.
fn pruned(mut c: Vec<Candidate>, limit: usize) -> (Vec<Candidate>, f64) {
    c.sort_by(|a, b| {
        let by = |k: usize| b.1[k].total_cmp(&a.1[k]);
        a.0.total_cmp(&b.0).then(by(0)).then(by(1)).then(by(2))
    });
    let mut kept: Vec<Candidate> = Vec::new();
    // the values kept, those that beat others lately first: most candidates fall at once
    let mut front: Vec<Vals> = Vec::new();
    for x in c {
        let v = x.1;
        match front.iter().position(|k| k[0] >= v[0] && k[1] >= v[1] && k[2] >= v[2]) {
            Some(0) => {}
            Some(at) => front.swap(at, at / 2),
            None => {
                // those it beats in values beat no later one that it does not beat
                front.retain(|k| !(v[0] >= k[0] && v[1] >= k[1] && v[2] >= k[2]));
                front.push(v);
                kept.push(x);
            }
        }
    }
    if kept.len() <= limit {
        return (kept, 1.0);
    }
    let logs: Vec<Vals> = kept.iter().map(|x| x.1.map(f64::ln)).collect();
    let cheapest = |eps: f64| -> Vec<usize> {
        let step = eps.ln_1p();
        let mut seen = HashSet::new();
        (0..logs.len()).filter(|&i| seen.insert(logs[i].map(|l| (l / step).floor().to_bits()))).collect()
    };
    let (mut low, mut high) = (-9.0f64, 1.0f64); // powers of ten
    for _ in 0..12 {
        let mid = (low + high) / 2.0;
        if cheapest(10f64.powf(mid)).len() <= limit {
            high = mid;
        } else {
            low = mid;
        }
    }
    let eps = 10f64.powf(high);
    let rows = cheapest(eps);
    (rows.into_iter().map(|i| kept[i]).collect(), 1.0 + eps)
}

/// The two sets of sets together: a removal of each, within the budget.
fn join(a: &Sets, b: &Sets, budget: f64, limit: usize, f: f64, g: f64, with: impl Fn(&Vals, &Vals) -> Vals) -> Sets {
    let mut c = Vec::new();
    for (i, (ca, va)) in a.cost.iter().zip(&a.vals).enumerate() {
        for (j, (cb, vb)) in b.cost.iter().zip(&b.vals).enumerate() {
            if ca + cb > budget {
                break; // by cost: the others cost more
            }
            c.push((ca + cb, with(va, vb), i as u32, j as u32));
        }
    }
    let (kept, factor) = pruned(c, limit);
    Sets {
        cost: kept.iter().map(|x| x.0).collect(),
        vals: kept.iter().map(|x| x.1).collect(),
        bits: kept
            .iter()
            .map(|x| a.bits[x.2 as usize].iter().zip(&b.bits[x.3 as usize]).map(|(p, q)| p | q).collect())
            .collect(),
        f: f * factor,
        g: g * factor,
    }
}

/// What to gain: the connected pairs (the potamodromous index), or what the mouths reach (the diadromous one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objective {
    Potamodromous,
    Diadromous,
}

/// The undominated sets of the segments' barriers (the one below each) to remove, by cost; the objective, unscaled,
/// is each set's `vals[0]`. `cost`: of each segment's barrier (NaN: it stays); `after_up` and `after_down`: its
/// passabilities once removed. Exact while no segment has more than `limit` sets.
#[allow(clippy::too_many_arguments)]
pub fn best_sets(
    seg: &Segments,
    cost: &[f64],
    after_up: &[f64],
    after_down: &[f64],
    budget: f64,
    symmetric: bool,
    objective: Objective,
    limit: usize,
) -> Sets {
    let n = seg.below.len();
    let words = n.div_ceil(64).max(1);
    let pairs = objective == Objective::Potamodromous;
    // the factors of a barrier on what reaches a segment from above and what it reaches there
    let cross = |up: f64, down: f64| -> Vals {
        let (going_down, going_up) = if symmetric { (up * down, up * down) } else { (down, up) };
        if pairs { [going_down, if symmetric { 0.0 } else { going_up }, 1.0] } else { [0.0, 0.0, going_up] }
    };
    let with = |a: &Vals, b: &Vals| -> Vals {
        let met = match (pairs, symmetric) {
            (false, _) => 0.0,
            (true, true) => 2.0 * a[0] * b[0],
            (true, false) => a[0] * b[1] + b[0] * a[1],
        };
        [a[0] + b[0], a[1] + b[1], a[2] + b[2] + met]
    };
    let one = |v: Vals| Sets { cost: vec![0.0], vals: vec![v], bits: vec![vec![0; words]], f: 1.0, g: 1.0 };
    let mut sets: Vec<Option<Sets>> = seg
        .weight
        .iter()
        .map(|&w| Some(one(if pairs { [w, if symmetric { 0.0 } else { w }, w * w] } else { [0.0, 0.0, w] })))
        .collect();
    let mut whole = one([0.0; 3]);
    for s in seg.order() {
        let own = sets[s].take().unwrap_or_else(|| one([0.0; 3]));
        let Some(b) = seg.below[s] else {
            // the networks do not meet: their values add up
            let end = Sets { vals: own.vals.iter().map(|v| [0.0, 0.0, v[2]]).collect(), ..own };
            let g = whole.g.max(end.g);
            whole = join(&whole, &end, budget, limit, g, g, |a, b| [0.0, 0.0, a[2] + b[2]]);
            continue;
        };
        let by = |v: &Vals, c: Vals| [v[0] * c[0], v[1] * c[1], v[2] * c[2]];
        let kept = cross(seg.up[s], seg.down[s]);
        let mut c: Vec<Candidate> =
            own.vals.iter().zip(&own.cost).enumerate().map(|(i, (v, c))| (*c, by(v, kept), i as u32, 0)).collect();
        if cost[s].is_finite() {
            let gone = cross(after_up[s], after_down[s]);
            let all = own.vals.iter().zip(&own.cost).enumerate();
            c.extend(
                all.filter(|(_, (_, c))| **c + cost[s] <= budget)
                    .map(|(i, (v, c))| (c + cost[s], by(v, gone), i as u32, 1)),
            );
        }
        let (c, factor) = pruned(c, limit);
        let above = Sets {
            cost: c.iter().map(|x| x.0).collect(),
            vals: c.iter().map(|x| x.1).collect(),
            bits: c
                .iter()
                .map(|x| {
                    let mut bits = own.bits[x.2 as usize].clone();
                    bits[s / 64] |= u64::from(x.3) << (s % 64);
                    bits
                })
                .collect(),
            f: own.f * factor,
            g: own.g * factor,
        };
        let at = sets[b].take().unwrap_or_else(|| one([0.0; 3]));
        let f = at.f.max(above.f);
        let g = at.g.max(above.g).max(if pairs { at.f * above.f } else { f });
        sets[b] = Some(join(&at, &above, budget, limit, f, g, with));
    }
    whole.vals.iter_mut().for_each(|v| *v = [v[2], 0.0, 0.0]);
    whole
}

struct RemoveBarriers;

impl Operator for RemoveBarriers {
    fn signature(&self) -> OpSignature {
        dem_and_flats(OpSignature::new(
            "hydro.remove_barriers",
            "The barriers (dams, weirs, culverts) to remove from a river network under a budget: the set that gains \
             the most connectivity, by the dendritic connectivity index. hydro.dci ranks the barriers by what each \
             gives alone; together they give more or less than the sum (of two dams in a row, one is worth little \
             without the other). The best set for every cost up to the budget, proven the best while gap is 0.",
            Access::Global,
        ))
        .input(PortSpec::new(
            "streams",
            Type::Map,
            "the river network: non-zero on its cells (hydro.streams, the links)",
        ))
        .input(PortSpec::new(
            "barriers",
            Type::Vector,
            "the barriers as points, moved onto the streams; their cost, and their passability from the attributes \
             pass_u and pass_d, or passability (0 to 1)",
        ))
        .input(PortSpec::optional(
            "weights",
            Type::Map,
            "the habitat of each cell: a segment weighs the length of its cells times this (default 1)",
        ))
        .output(PortSpec::new(
            "curve",
            Type::Table,
            "the best set of every cost up to the budget, each better than the ones before: cost, removed (how many), \
             dci (the objective, 0 to 100), gain (over no removal)",
        ))
        .output(PortSpec::new(
            "barriers",
            Type::Vector,
            "the barriers moved, their attributes and removed (1 in the best set of the budget, else 0) and \
             first_cost (the cost of the first set of the curve that has it)",
        ))
        .output(PortSpec::new(
            "table",
            Type::Table,
            "a row per network with barriers: network, barriers, removed, cost, dci_p, dci_d and, after the removals \
             of the budget, dci_p_after, dci_d_after",
        ))
        .output(PortSpec::new(
            "gap",
            Type::Number,
            "how far the sets may be from the best, percent of the objective: 0, they are proven the best",
        ))
        .param(PortSpec::new("budget", Type::Number, "the most the removals may cost together"))
        .param(PortSpec::optional(
            "cost",
            Type::Text,
            "the attribute with each barrier's cost; without a value it cannot be removed (default cost, or 1 each \
             without that attribute: the budget is then a number of barriers)",
        ))
        .param(
            PortSpec::optional(
                "objective",
                Type::Text,
                "potamodromous (default: the chance that a fish can swim between two points of the river) or \
                 diadromous (between the mouth and a point: species that come from the sea)",
            )
            .choices(["potamodromous", "diadromous"]),
        )
        .param(PortSpec::optional(
            "after",
            Type::Text,
            "the attribute with a barrier's passability once treated, each way, for a fish ladder instead of a \
             removal (default pass_after, or 1 without it)",
        ))
        .param(PortSpec::optional(
            "passability",
            Type::Number,
            "of the barriers without pass_u, pass_d or passability attributes (0: impassable)",
        ))
        .param(
            PortSpec::optional(
                "direction",
                Type::Text,
                "symmetric (default: the product of the passabilities up and down at every barrier, Cote's) or \
                 asymmetric (up through a barrier going upstream, down going downstream)",
            )
            .choices(["symmetric", "asymmetric"]),
        )
        .param(PortSpec::optional(
            "snap",
            Type::Number,
            "the largest move of a barrier onto the streams, map units (300 m; 3 cells without a projection)",
        ))
        .param(PortSpec::optional(
            "max_sets",
            Type::Integer,
            "the most sets kept at a segment (2000): with more, near twins are thinned out and gap tells what that may \
             have lost",
        ))
    }

    fn run(&self, ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        remove_barriers(ctx, args).map_err(|e| Error::msg(format!("node {:?}: {e}", args.node)))
    }
}

fn remove_barriers(ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
    let budget: f64 = args.param("budget", f64::NAN)?;
    if !(budget.is_finite() && budget >= 0.0) {
        return Err(Error::msg("the budget must be 0 or more"));
    }
    let objective = match args.param("objective", "potamodromous".to_string())?.as_str() {
        "potamodromous" => Objective::Potamodromous,
        "diadromous" => Objective::Diadromous,
        o => return Err(Error::msg(format!("objective must be potamodromous or diadromous, got {o:?}"))),
    };
    let limit: usize = args.param("max_sets", 2000)?;
    if limit < 2 {
        return Err(Error::msg("max_sets must be 2 or more"));
    }
    let Cut { v, at, pass_u, pass_d, net, barrier_cell, symmetric, moved, .. } = cut(ctx, args)?;
    let nb = v.len();
    // an attribute by its name, or by its usual name when there is one
    let column = |param: &str, usual: &str| -> Result<Option<Vec<f64>>> {
        let given = args.opt_param::<String>(param)?.filter(|s| !s.is_empty());
        let name = given.as_deref().unwrap_or(usual);
        match v.attributes.iter().find(|(n, _)| n == name) {
            Some((_, c)) => Ok(Some(c.numbers())),
            None if name == usual => Ok(None),
            None => Err(Error::msg(format!("the barriers have no attribute {name:?}"))),
        }
    };
    let cost = column("cost", "cost")?.unwrap_or_else(|| vec![1.0; nb]);
    if cost.iter().any(|c| *c < 0.0) {
        return Err(Error::msg("a cost must be 0 or more"));
    }
    let after: Vec<f64> = column("after", "pass_after")?
        .unwrap_or_else(|| vec![1.0; nb])
        .iter()
        .map(|p| if p.is_nan() { 1.0 } else { *p })
        .collect();
    if after.iter().any(|p| !(0.0..=1.0).contains(p)) {
        return Err(Error::msg("a passability is between 0 and 1"));
    }
    // barriers on one cell are each on its own: a segment without length between one and the next
    let mut chain = Segments { below: net.below.clone(), weight: net.weight.clone(), up: Vec::new(), down: Vec::new() };
    let mut owner: Vec<Option<usize>> = vec![None; net.below.len()]; // the barrier below each segment
    let mut extra = Vec::new();
    for (s, cell) in barrier_cell.iter().enumerate() {
        if cell.is_none() || net.below[s].is_none() {
            continue;
        }
        let mut here = (0..nb).filter(|&i| at[i] == *cell);
        owner[s] = here.next();
        extra.extend(here.map(|i| (s, i)));
    }
    for (s, i) in extra {
        // s -> its barrier -> a new segment -> barrier i -> what was below
        chain.below.push(chain.below[s]);
        chain.below[s] = Some(chain.below.len() - 1);
        chain.weight.push(0.0);
        owner.push(Some(i));
    }
    let n = chain.below.len();
    let of = |x: &[f64], none: f64| -> Vec<f64> { owner.iter().map(|o| o.map_or(none, |i| x[i])).collect() };
    chain.up = of(&pass_u, 1.0);
    chain.down = of(&pass_d, 1.0);
    let price = of(&cost, f64::NAN);
    let better = of(&after, 1.0);
    let most = |x: &[f64]| -> Vec<f64> { x.iter().zip(&better).map(|(a, b)| a.max(*b)).collect() };
    let (up, down) = (most(&chain.up), most(&chain.down));
    let sets = best_sets(&chain, &price, &up, &down, budget, symmetric, objective, limit);

    let mouth = chain.mouths();
    let mut total = vec![0.0; n];
    for s in 0..n {
        total[mouth[s]] += chain.weight[s];
    }
    let scale: f64 = match objective {
        Objective::Potamodromous => total.iter().map(|t| t * t).sum(),
        Objective::Diadromous => total.iter().sum(),
    };
    let value = |k: usize| if scale > 0.0 { 100.0 * sets.vals[k][0] / scale } else { f64::NAN };
    let mut curve = Table::new(["cost", "removed", "dci", "gain"].map(String::from).to_vec());
    for k in 0..sets.cost.len() {
        let removed = (0..n).filter(|&s| sets.has(k, s)).count();
        curve.rows.push(vec![sets.cost[k], removed as f64, value(k), value(k) - value(0)]);
    }
    let last = sets.cost.len() - 1;
    let (mut removed, mut first) = (vec![0.0; nb], vec![f64::NAN; nb]);
    for (s, o) in owner.iter().enumerate() {
        let Some(i) = *o else { continue };
        removed[i] = f64::from(u8::from(sets.has(last, s)));
        if let Some(k) = (0..=last).find(|&k| sets.has(k, s)) {
            first[i] = sets.cost[k];
        }
    }
    let before = chain.dci(symmetric);
    for s in (0..n).filter(|&s| sets.has(last, s)) {
        (chain.up[s], chain.down[s]) = (up[s], down[s]);
    }
    let then = chain.dci(symmetric);
    let mut table = Table::new(
        ["network", "barriers", "removed", "cost", "dci_p", "dci_d", "dci_p_after", "dci_d_after"]
            .map(String::from)
            .to_vec(),
    );
    let mut networks: Vec<usize> = (0..n).filter(|&s| owner[s].is_some()).map(|s| mouth[s]).collect();
    networks.sort_unstable();
    networks.dedup();
    for m in networks {
        let own: Vec<usize> = (0..n).filter(|&s| owner[s].is_some() && mouth[s] == m).collect();
        let gone: Vec<usize> = own.iter().copied().filter(|&s| sets.has(last, s)).collect();
        let spent: f64 = gone.iter().map(|&s| price[s]).sum();
        let ((p, d), (pa, da)) = (before[&m], then[&m]);
        table.rows.push(vec![(m + 1) as f64, own.len() as f64, gone.len() as f64, spent, p, d, pa, da]);
    }
    let gap = 100.0 * (sets.g - 1.0);
    if gap > 0.0 {
        ctx.warn(format!(
            "more than {limit} sets at a segment: the ones given may be up to {gap:.2} % from the best (raise max_sets)"
        ));
    }
    let columns = vec![("removed".to_string(), removed), ("first_cost".to_string(), first)];
    let (moved, _) = crate::vector::with_columns(&moved, columns);
    Ok(outputs([
        ("curve", Value::Table(curve)),
        ("barriers", Value::Vector(Arc::new(moved))),
        ("table", Value::Table(table)),
        ("gap", Value::Number(gap)),
    ]))
}
