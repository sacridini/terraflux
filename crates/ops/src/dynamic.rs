//! Dynamic variables (the library's `distance_to`, `share_of`): drivers computed again from the simulated map
//! at every step, and the stacks they go into (`stack.set`, `stack.classes`) or are taken from (`stack.layer`).

use std::sync::Arc;

use terraflux_graph::{Access, OpSignature, PortSpec, Type};
use terraflux_ls_sys::ffi;

use crate::{Args, Ctx, Error, Key, Map, Operator, Outputs, Registry, Result, Stack, Table, Value, outputs};

fn classes_param(args: &Args) -> Result<Vec<f64>> {
    match args.params.get("classes") {
        Some(serde_json::Value::Number(n)) => Ok(vec![n.as_f64().unwrap()]),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| Error::msg(format!("classes: {e}"))),
        None => Err(Error::msg(format!("node {:?}: give the classes", args.node))),
    }
}

/// The Euclidean distance from each cell to the nearest cell of some classes (exact, between cell centres),
/// in map units (`res` the side of a cell) or cells; the map's diagonal everywhere when no cell has them; NaN
/// where the map has no value.
pub fn distance_to(land: &Map, classes: &[f64], res: f64) -> Result<Map> {
    let (ny, nx) = land.shape();
    let origin: Vec<u8> = land.data.iter().map(|v| u8::from(classes.contains(v))).collect();
    let mut out = if origin.contains(&1) {
        ffi::distance_exact(&origin, ny as i64, nx as i64, res)?
    } else {
        vec![(ny as f64).hypot(nx as f64) * res; ny * nx]
    };
    for (o, v) in out.iter_mut().zip(land.data.iter()) {
        if v.is_nan() {
            *o = f64::NAN;
        }
    }
    Ok(Map::new(land.grid.clone(), out))
}

/// A transition of conductances on the map's grid (the library's `tf.cost.Transition`): the value of the
/// connection from each cell in each direction of gdistance's layout.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostLayout {
    /// 4, 8 or 16.
    pub directions: i32,
    /// Whether the transition keeps one value per pair of cells (the directions after (0, 0) only).
    pub symmetric: bool,
    /// The grid's extent (xmin, xmax, ymin, ymax) as the transition was made.
    pub extent: [f64; 4],
    /// Whether the columns wrap around (global longitude/latitude).
    #[serde(default)]
    pub wrap: bool,
}

/// The accumulated cost from the nearest cell of some classes over a transition of conductances (gdistance's
/// accCost; the library's `distance_to(..., cost=...)`): inf where no such cell can be reached, or everywhere
/// when the map has none; NaN where the map has no value.
pub fn cost_to(land: &Map, classes: &[f64], values: &[f64], layout: &CostLayout) -> Result<Map> {
    let (ny, nx) = land.shape();
    let sources: Vec<i64> =
        land.data.iter().enumerate().filter(|(_, v)| classes.contains(v)).map(|(i, _)| i as i64).collect();
    let mut out = if sources.is_empty() {
        vec![f64::INFINITY; ny * nx]
    } else {
        let [xmin, xmax, ymin, ymax] = layout.extent;
        ffi::cost_accumulated(
            values,
            ny as i64,
            nx as i64,
            xmin,
            xmax,
            ymin,
            ymax,
            layout.wrap,
            layout.directions,
            layout.symmetric,
            &sources,
        )?
    };
    for (o, v) in out.iter_mut().zip(land.data.iter()) {
        if v.is_nan() {
            *o = f64::NAN;
        }
    }
    Ok(Map::new(land.grid.clone(), out))
}

/// The share of the cells around each cell (weights of the window, the cells without a value left out) that
/// hold some classes; NaN where the map has no value.
pub fn share_of(land: &Map, classes: &[f64], window: &[Vec<f64>]) -> Result<Map> {
    let (ny, nx) = land.shape();
    let (wy, wx) = (window.len(), window.first().map_or(0, Vec::len));
    if wy % 2 == 0 || wx % 2 == 0 || window.iter().any(|r| r.len() != wx) {
        return Err(Error::msg("the window needs two odd sides"));
    }
    let presence: Vec<f64> = land
        .data
        .iter()
        .map(|v| if v.is_nan() { f64::NAN } else { f64::from(u8::from(classes.contains(v))) })
        .collect();
    let mut out = ffi::focal_mean(&presence, ny as i64, nx as i64, &window.concat(), wy as i32, wx as i32)?;
    for (o, v) in out.iter_mut().zip(land.data.iter()) {
        if v.is_nan() {
            *o = f64::NAN;
        }
    }
    Ok(Map::new(land.grid.clone(), out))
}

struct DistanceTo;

impl Operator for DistanceTo {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "dynamic.distance_to",
            "The distance from each cell to the nearest cell of some classes (exact Euclidean distance between \
             cell centres), in map units or cells: a driver that moves with the simulated map.",
            Access::Global,
        )
        .input(PortSpec::new("landscape", Type::Map, "the map"))
        .input(PortSpec::optional(
            "cost",
            Type::Stack,
            "a transition of conductances, a layer per direction (the accumulated cost instead of the distance)",
        ))
        .output(PortSpec::new("distance", Type::Map, "the distances (NaN where the map has no value)"))
        .param(PortSpec::new("classes", Type::Any, "a class or a list"))
        .param(
            PortSpec::optional("unit", Type::Text, "\"map\" (default; square cells) or \"cells\"")
                .choices(["map", "cells"]),
        )
        .param(PortSpec::optional(
            "layout",
            Type::Any,
            "the transition's { directions, symmetric, extent, wrap } (with `cost`)",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let land = args.map("landscape")?;
        let classes = classes_param(args)?;
        if let Some(cost) = args.opt_stack("cost")? {
            let layout: CostLayout = args
                .opt_param("layout")?
                .ok_or_else(|| Error::msg(format!("node {:?}: a cost needs its layout", args.node)))?;
            if (cost.grid.height, cost.grid.width) != (land.grid.height, land.grid.width) {
                return Err(Error::msg("the cost transition differs in shape from the map"));
            }
            let values: Vec<f64> = cost.layers.iter().flat_map(|l| l.iter().copied()).collect();
            return Ok(outputs([("distance", Value::Map(cost_to(land, &classes, &values, &layout)?))]));
        }
        let unit: String = args.param("unit", "map".to_string())?;
        let res = match unit.as_str() {
            "cells" => 1.0,
            "map" => {
                let (rx, ry) = land.grid.resolution();
                if (rx - ry).abs() > 1e-9 * rx.abs().max(ry.abs()) {
                    return Err(Error::msg("distances in map units need square cells (unit = \"cells\")"));
                }
                rx
            }
            u => return Err(Error::msg(format!("unit must be \"map\" or \"cells\", not {u:?}"))),
        };
        Ok(outputs([("distance", Value::Map(distance_to(land, &classes, res)?))]))
    }
}

struct ShareOf;

impl Operator for ShareOf {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "dynamic.share_of",
            "The share of the cells around each cell that hold some classes (the mean of the window's weights x \
             presence over the cells with a value): a driver that moves with the simulated map.",
            Access::Halo(1),
        )
        .input(PortSpec::new("landscape", Type::Map, "the map"))
        .output(PortSpec::new("share", Type::Map, "the shares (NaN where the map has no value)"))
        .param(PortSpec::new("classes", Type::Any, "a class or a list"))
        .param(PortSpec::optional("window", Type::Any, "the side of a window of ones (3), or its weights"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let land = args.map("landscape")?;
        let classes = classes_param(args)?;
        let window: Vec<Vec<f64>> = match args.params.get("window") {
            None => vec![vec![1.0; 3]; 3],
            Some(serde_json::Value::Number(n)) => {
                let s = n.as_u64().ok_or_else(|| Error::msg("the window's side must be a whole number"))? as usize;
                vec![vec![1.0; s]; s]
            }
            Some(v) => serde_json::from_value(v.clone()).map_err(|e| Error::msg(format!("window: {e}")))?,
        };
        Ok(outputs([("share", Value::Map(share_of(land, &classes, &window)?))]))
    }
}

struct Set;

impl Operator for Set {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "stack.set",
            "A stack with a map in the layer of a name (replacing the layer of that name, else added at the end): \
             a dynamic variable in place of the static driver of the same name.",
            Access::Local,
        )
        .input(PortSpec::new("stack", Type::Stack, "the stack"))
        .input(PortSpec::new("map", Type::Map, "the map"))
        .output(PortSpec::new("stack", Type::Stack, "the stack with the map"))
        .param(PortSpec::new("name", Type::Text, "the layer's name"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let s = args.stack("stack")?;
        let m = args.map("map")?;
        let name: String = args.param("name", String::new())?;
        if name.is_empty() {
            return Err(Error::msg(format!("node {:?}: give the layer's name", args.node)));
        }
        if m.data.len() != s.grid.cells() {
            return Err(Error::msg("the map differs in size from the stack"));
        }
        let mut out = s.clone();
        let key = Key::Name(name);
        match out.keys.iter().position(|k| *k == key) {
            Some(i) => out.layers[i] = m.data.clone(),
            None => {
                out.keys.push(key);
                out.layers.push(m.data.clone());
            }
        }
        Ok(outputs([("stack", Value::Stack(out))]))
    }
}

struct Classes;

impl Operator for Classes {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "stack.classes",
            "A stack whose layers are named by class (\"1\", \"2\"...) or transition (\"1_to_3\") as the suitability \
             of each class or the probability of each transition (e.g. computed elsewhere and read from a file).",
            Access::None,
        )
        .input(PortSpec::new("stack", Type::Stack, "layers named by class"))
        .output(PortSpec::new("stack", Type::Stack, "a layer per class"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let s = args.stack("stack")?;
        let keys = s
            .keys
            .iter()
            .map(|k| match k {
                Key::Name(n) => {
                    let bad = || Error::msg(format!("the layer {n:?} is not named by a class (or \"from_to_to\")"));
                    match n.split_once("_to_") {
                        Some((f, t)) => Ok(Key::Transition(
                            f.trim().parse().map_err(|_| bad())?,
                            t.trim().parse().map_err(|_| bad())?,
                        )),
                        None => n.trim().parse::<f64>().map(Key::Class).map_err(|_| bad()),
                    }
                }
                other => Ok(other.clone()),
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(outputs([("stack", Value::Stack(Stack { grid: s.grid.clone(), keys, layers: s.layers.clone() }))]))
    }
}

/// `stack.rename`: the layers of a stack named again, some dropped, the values scaled.
struct Rename;

impl Operator for Rename {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "stack.rename",
            "A stack whose layers are named again, in order: `names` has a name for each layer of the input (the \
             bands of a file), an empty name or null drops the layer. Optionally every layer kept is then multiplied \
             by `scale` and `offset` is added (an image's digital numbers to reflectance: scale 0.0001; Landsat \
             collection 2: scale 0.0000275, offset -0.2). Use it to give the bands of an image the names the model \
             reads (blue, green, red, nir, swir1, swir2).",
            Access::Local,
        )
        .input(PortSpec::new("stack", Type::Stack, "the stack (or the bands of a file)"))
        .output(PortSpec::new("stack", Type::Stack, "the stack with the names, the layers kept"))
        .param(PortSpec::new("names", Type::Any, "a list with a name for each layer, in order (\"\" or null: drop it)"))
        .param(PortSpec::optional("scale", Type::Number, "every layer kept multiplied by this (default 1)"))
        .param(PortSpec::optional("offset", Type::Number, "this added after the scale (default 0)"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let s = args.stack("stack")?;
        // (a name of digits alone, a year, comes as a number)
        let names: Vec<Option<String>> = args
            .opt_param::<Vec<serde_json::Value>>("names")?
            .map(|names| {
                let text = |n: serde_json::Value| match n {
                    serde_json::Value::Null => None,
                    serde_json::Value::String(s) => Some(s),
                    n => Some(n.to_string()),
                };
                names.into_iter().map(text).collect()
            })
            .ok_or_else(|| Error::msg(format!("node {:?}: give the layers' names", args.node)))?;
        if names.len() != s.layers.len() {
            return Err(Error::msg(format!(
                "node {:?}: {} names for {} layers",
                args.node,
                names.len(),
                s.layers.len()
            )));
        }
        let scale: f64 = args.param("scale", 1.0)?;
        let offset: f64 = args.param("offset", 0.0)?;
        let (mut keys, mut layers) = (Vec::new(), Vec::new());
        for (name, layer) in names.into_iter().zip(&s.layers) {
            let Some(name) = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) else { continue };
            if keys.contains(&Key::Name(name.clone())) {
                return Err(Error::msg(format!("node {:?}: two layers named {name:?}", args.node)));
            }
            keys.push(Key::Name(name));
            layers.push(if scale == 1.0 && offset == 0.0 {
                layer.clone()
            } else {
                Arc::new(layer.iter().map(|v| v * scale + offset).collect())
            });
        }
        if keys.is_empty() {
            return Err(Error::msg(format!("node {:?}: every layer is dropped", args.node)));
        }
        Ok(outputs([("stack", Value::Stack(Stack { grid: s.grid.clone(), keys, layers }))]))
    }
}

/// `stack.extract_layer`: one layer of a stack taken out as a map.
struct Layer;

impl Operator for Layer {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "stack.extract_layer",
            "Take one layer out of a stack as a map, by its name or its 0-based number: a band of rasters (the bands of a \
             file), a layer of a stack (prioritize.evaluate's ferrier: total), a step of the series of a loop (1..).",
            Access::Local,
        )
        .input(PortSpec::new("stack", Type::Raster, "a stack, the series of maps of a loop or rasters"))
        .output(PortSpec::new("map", Type::Map, "the layer"))
        .param(PortSpec::new("layer", Type::Any, "the layer's name, or its 0-based number"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let v = args.get("stack").ok_or_else(|| Error::msg(format!("node {:?}: no input \"stack\"", args.node)))?;
        let layer = match args.params.get("layer") {
            None | Some(serde_json::Value::Null) => String::new(),
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(x) => x.to_string(),
        };
        if layer.is_empty() {
            return Err(Error::msg(format!("node {:?}: give the layer's name or number", args.node)));
        }
        Ok(outputs([("map", Value::Map(layer_of(v, &layer)?))]))
    }
}

/// One layer of a value as a map: by its name (a stack's key, a band's name, a step of a series: 1..), else by its
/// 0-based number; `last` is the last one when no layer is named so.
pub fn layer_of(v: &Value, layer: &str) -> Result<Map> {
    let pick = |names: &[String]| {
        names
            .iter()
            .position(|n| n == layer)
            .or_else(|| layer.parse::<usize>().ok().filter(|&i| i < names.len()))
            .or_else(|| (layer == "last" && !names.is_empty()).then(|| names.len() - 1))
    };
    let missing = |names: &[String]| {
        let shown: Vec<&str> = names.iter().take(12).map(String::as_str).collect();
        let more = if names.len() > 12 { format!(" and {} more", names.len() - 12) } else { String::new() };
        Error::msg(format!("no layer {layer:?} (the layers: {}{more})", shown.join(", ")))
    };
    match v {
        Value::Stack(s) => {
            let names: Vec<String> = s.keys.iter().map(|k| k.to_string()).collect();
            let i = pick(&names).ok_or_else(|| missing(&names))?;
            Ok(Map { grid: s.grid.clone(), data: s.layers[i].clone() })
        }
        Value::Raster(r) => {
            let names: Vec<String> = r.layers.iter().map(|l| l.name.clone()).collect();
            let i = pick(&names).ok_or_else(|| missing(&names))?;
            r.choose(i).map()
        }
        Value::Series(items) if items.iter().all(|x| matches!(x, Value::Map(_))) => {
            let names: Vec<String> = (1..=items.len()).map(|i| i.to_string()).collect();
            let i = pick(&names).ok_or_else(|| missing(&names))?;
            let Value::Map(m) = &items[i] else { unreachable!() };
            Ok(m.clone())
        }
        Value::Map(m) if layer == "0" || layer == "last" => Ok(m.clone()),
        other => Err(Error::msg(format!("a {:?} has no layers", other.ty()))),
    }
}

pub fn register(r: &mut Registry) {
    r.add(Arc::new(DistanceTo));
    r.add(Arc::new(ShareOf));
    r.add(Arc::new(Set));
    r.add(Arc::new(Layer));
    r.add(Arc::new(Rename));
    r.add(Arc::new(Of));
    r.add(Arc::new(TableOf));
    r.add(Arc::new(Classes));
}

/// `table.of`: a table written in the settings.
struct TableOf;

impl Operator for TableOf {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "table.of",
            "A table written in the settings: its columns' names and its rows of numbers (null: no value) or of \
             names (text, such as the soils' and land uses' names of a SWAT+ project), such as the small tables a \
             planning problem takes.",
            Access::Local,
        )
        .output(PortSpec::new("table", Type::Table, "the table"))
        .param(PortSpec::new("columns", Type::Any, "the columns' names"))
        .param(PortSpec::new(
            "rows",
            Type::Any,
            "the rows: [[value, ...], ...], as many values as columns; a column is numbers or text, not both",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let node = args.node;
        let columns: Vec<String> = args.param("columns", Vec::new())?;
        let rows: Vec<Vec<serde_json::Value>> = args.param("rows", Vec::new())?;
        if columns.is_empty() {
            return Err(Error::msg(format!("node {node:?}: the table has no columns")));
        }
        if let Some(k) = rows.iter().position(|r| r.len() != columns.len()) {
            return Err(Error::msg(format!(
                "node {node:?}: row {} has {} numbers for {} columns",
                k + 1,
                rows[k].len(),
                columns.len()
            )));
        }
        let mut t = Table::new(columns.clone());
        t.rows = vec![vec![f64::NAN; columns.len()]; rows.len()];
        for (j, name) in columns.iter().enumerate() {
            // a column of text: its names as the labels of the numbers 1, 2... in order of first appearance
            let mut names: Vec<String> = Vec::new();
            for (i, r) in rows.iter().enumerate() {
                t.rows[i][j] = match &r[j] {
                    serde_json::Value::Null => f64::NAN,
                    serde_json::Value::Number(x) => {
                        if !names.is_empty() {
                            return Err(Error::msg(format!(
                                "node {node:?}: the column {name:?} mixes text and numbers"
                            )));
                        }
                        x.as_f64().unwrap_or(f64::NAN)
                    }
                    serde_json::Value::String(s) => {
                        if names.is_empty() && t.rows[..i].iter().any(|p| !p[j].is_nan()) {
                            return Err(Error::msg(format!(
                                "node {node:?}: the column {name:?} mixes text and numbers"
                            )));
                        }
                        let k = names.iter().position(|x| x == s).unwrap_or_else(|| {
                            names.push(s.clone());
                            names.len() - 1
                        });
                        (k + 1) as f64
                    }
                    other => {
                        return Err(Error::msg(format!(
                            "node {node:?}: row {} has {other} in {name:?}: a number, a text or null",
                            i + 1
                        )));
                    }
                };
            }
            if !names.is_empty() {
                t.labels.insert(name.clone(), names);
            }
        }
        Ok(outputs([("table", Value::Table(t))]))
    }
}

/// `stack.of`: maps of a grid as one stack.
struct Of;

/// A layer's key from its name: a transition (`1_to_2`), a class (`1`) or a name.
fn key_of_name(name: &str) -> Key {
    let num = |t: &str| t.parse::<f64>().ok().filter(|x| x.is_finite());
    if let Some((a, b)) = name.split_once("_to_")
        && let (Some(a), Some(b)) = (num(a), num(b))
    {
        return Key::Transition(a, b);
    }
    match num(name) {
        Some(c) => Key::Class(c),
        None => Key::Name(name.to_string()),
    }
}

impl Operator for Of {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "stack.of",
            "Maps of one grid as a stack, a layer each named as its input (any names: the features of a \
             prioritization, the drivers of a model), in the order of their names. A name `1_to_2` makes the \
             layer a transition's (a probability for dinamica.step), a name `1` a class's (a suitability).",
            Access::Local,
        )
        .extra(Type::Map)
        .together()
        .output(PortSpec::new("stack", Type::Stack, "the maps' stack"))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let mut grid = None;
        let (mut keys, mut layers) = (Vec::new(), Vec::new());
        for (name, v) in &args.inputs {
            let Value::Map(m) = v else {
                return Err(Error::msg(format!("node {:?}: {name} is no map", args.node)));
            };
            let g = grid.get_or_insert_with(|| m.grid.clone());
            if (g.width, g.height) != (m.grid.width, m.grid.height) {
                return Err(Error::msg(format!("node {:?}: {name} is not on the grid of the others", args.node)));
            }
            keys.push(key_of_name(name));
            layers.push(m.data.clone());
        }
        let grid = grid.ok_or_else(|| Error::msg(format!("node {:?}: no maps", args.node)))?;
        Ok(outputs([("stack", Value::Stack(Stack { grid, keys, layers }))]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table written in the settings holds names too: text columns as labels of numbers, in order of appearance.
    #[test]
    fn a_table_of_numbers_and_names() {
        let params = serde_json::json!({
            "columns": ["code", "name", "k"],
            "rows": [[1, "FRSD", 0.5], [2, "PAST", null], [3, "FRSD", 2]]
        });
        let params = params.as_object().unwrap();
        let args = Args { node: "t", inputs: Default::default(), params };
        let out = TableOf.run(&mut Ctx::default(), &args).unwrap();
        let Some(Value::Table(t)) = out.get("table") else { panic!("no table") };
        assert_eq!(t.rows[0], [1.0, 1.0, 0.5]);
        assert_eq!(t.rows[1][1], 2.0);
        assert!(t.rows[1][2].is_nan());
        assert_eq!(t.rows[2][1], 1.0);
        assert_eq!(t.cell(1, t.rows[2][1]), "FRSD");
        assert_eq!(t.cell(1, t.rows[1][1]), "PAST");
        assert!(!t.labels.contains_key("code"));
        // a column is numbers or text
        let mixed = serde_json::json!({ "columns": ["a"], "rows": [[1], ["x"]] });
        let args = Args { node: "t", inputs: Default::default(), params: mixed.as_object().unwrap() };
        assert!(TableOf.run(&mut Ctx::default(), &args).unwrap_err().to_string().contains("mixes"));
    }

    #[test]
    fn rename_names_drops_and_scales_the_layers() {
        let grid = Arc::new(terraflux_raster::Grid::new(2, 1));
        let stack = Value::Stack(Stack {
            grid: grid.clone(),
            keys: ["B2", "B3", "B9"].iter().map(|n| Key::Name(n.to_string())).collect(),
            layers: vec![Arc::new(vec![1000.0, 2000.0]), Arc::new(vec![3000.0, 4000.0]), Arc::new(vec![5.0, 6.0])],
        });
        let run = |params: serde_json::Value| {
            let inputs = [("stack".to_string(), stack.clone())].into_iter().collect();
            let args = Args { node: "t", inputs, params: params.as_object().unwrap() };
            Rename.run(&mut Ctx::default(), &args)
        };
        let out = run(serde_json::json!({ "names": ["blue", "green", null], "scale": 0.0001 })).unwrap();
        let Some(Value::Stack(s)) = out.get("stack") else { panic!("no stack") };
        assert_eq!(s.keys, [Key::Name("blue".into()), Key::Name("green".into())]);
        assert!((s.layers[0][0] - 0.1).abs() < 1e-12 && (s.layers[1][1] - 0.4).abs() < 1e-12);
        let out = run(serde_json::json!({ "names": ["a", "b", ""], "scale": 0.5, "offset": -1 })).unwrap();
        let Some(Value::Stack(s)) = out.get("stack") else { panic!("no stack") };
        assert_eq!(s.layers[0][0], 499.0);
        assert!(run(serde_json::json!({ "names": ["a", "b"] })).unwrap_err().to_string().contains("2 names for 3"));
        assert!(run(serde_json::json!({ "names": ["a", "a", "c"] })).unwrap_err().to_string().contains("two layers"));
    }

    #[test]
    fn last_names_the_last_layer_unless_a_layer_is_called_so() {
        let grid = Arc::new(terraflux_raster::Grid::new(2, 1));
        let step = |x: f64| Value::Map(Map::new(grid.clone(), vec![x, x]));
        let series = Value::Series(vec![step(1.0), step(2.0), step(3.0)]);
        assert_eq!(layer_of(&series, "last").unwrap().data[0], 3.0);
        assert_eq!(layer_of(&series, "1").unwrap().data[0], 1.0);
        assert_eq!(layer_of(&step(5.0), "last").unwrap().data[0], 5.0);
        assert!(layer_of(&Value::Series(Vec::new()), "last").is_err());
    }
}
