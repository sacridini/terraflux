//! The model as a Python script of terraflux (the Python library whose kernels Terraflux runs): for the paper, the
//! supervisor or the reviewer who asks for the code. Each node becomes a call of the library's function of the same
//! method, in the order the model runs them: its inputs as the values of the nodes before, its settings as the
//! function's arguments (by their names in the library), its outputs as the result or its fields. A calculator's
//! script is kept as it is, run in numpy by a helper written into the script; reclassification rules become
//! `tf.reclassify`'s table; the foreground of the habitat patterns (MSPA, FAD...) `tf.reclassify(foreground=...)`.
//! Containers become Python's own: a loop (`control.repeat`) a `for` over its steps, its carried values assigned
//! at the end of each, what it collects appended to lists; `control.each` a `for` over the collection's elements;
//! `control.switch` an `if`/`elif` per branch; a group its body in place. The species distribution models
//! (the library's prepare, fit and predict), the landscape metrics, a prioritization (prioritizr's `problem()`, as
//! the library builds it), Zonation and the pieces of the land change models (Markov, weights of evidence, the
//! changes and their validation, the logistic regressions, the demands, Dinamica's roads and continuous patcher)
//! are calls of their own; the allocation of Dinamica, CLUE-S and PLUS, which the library runs only as a whole model
//! (`tf.simulate.run`), is said so. SWAT+ is the library's `tf.hydro.swat` (`load_txtinout`, `watershed`, `climate` with
//! `from_tables`, `wgn_from_series`, `run`, `hru_map`, `channel_map`, `reach_discharge`); swat.set a helper written
//! into the script that adds the calibration.cal row as Terraflux does, and the weather's tables and the results'
//! (year, day, object) helpers that put them in the library's shape and back.
//! Tables are pandas' DataFrames and vector features geopandas' GeoDataFrames. Reading features, burning them,
//! their zones' statistics and the values at points are the library's (`load_vector`, `rasterize`, `zonal_stats`,
//! `extract`); the operators of tables (filter, calc, aggregate, select, sort, join, pivot) and of features (filter,
//! calc, buffer, clip, dissolve, reproject, join, spatial_join, overlay, points, from_table, polygonize, geometry,
//! distance, grid_zones) helpers written into the script that do what Terraflux does, features given also as the
//! table of their attributes. The expressions of the filters and calculators are kept as they are, run in numpy
//! over the columns by the calculator's helper.
//! The random forests and boostings of `ml` (fit, predict, importance, partial dependence) are scikit-learn's own calls
//! on a table or on the cells of maps (the library has no function for them; Terraflux's trees are scikit-learn's, to
//! the bit), MaxNet fitted alone the library's estimator, the randomisations and the properties of a basedata and the
//! metrics of sample plots the library's `randomise`, `read_properties` and `sample_metrics` (python/models.rs).
//! The operators the library has no function for are helpers too (python_tools.py, written into the script only when
//! used), as Terraflux runs them: the statistics of maps and stacks (`raster.stats`, `stack.reduce`, the correlation
//! and the standardization), their moving windows and patches (`raster.focal`, majority, sieve, label, expand,
//! shrink), the classes by breaks (`raster.classify`, Jenks's apart), gdaldem's terrain (`raster.terrain`: slope,
//! aspect, hillshade, TRI, TPI, roughness, as GDAL 3.12 computes them, its own options apart), a map's legend, the
//! layers of a stack, the checks (a Python `AssertionError`, or a warning with `warn`, the same condition and message),
//! `value.calc` (the calculator's expression over numbers and a table's row), numpy's generator (`rng.numpy`), the
//! agents (a table of attributes) and `batch.run` (the library's `tf.batch`). A submodel is read beside the model and
//! becomes a group.
//! A node with no counterpart known stays as a comment with its settings, the script saying which; so does a setting
//! with none that would change the result.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde_json::Value;
use terraflux_graph::{Input, Model, Node, Ref, Source};
use terraflux_ops::Registry;

/// How a node's call is made.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// The arguments as they are.
    Plain,
    /// The map through `tf.reclassify(map, foreground=...)` when the node gives the foreground's classes.
    Habitat,
    /// A neutral landscape: its size from `like` (columns, rows), else the settings or 256.
    Grid,
    /// A method of a class: `call` is its full name (`tf.conn.HabitatGraph.centrality`), the argument with `""` the
    /// receiver (`g.centrality(...)`).
    Method,
}

/// An operator's counterpart in the library.
struct Py {
    op: &'static str,
    call: &'static str,
    /// The node's inputs and settings, by their names here, and the function's argument (`""`: the first, by
    /// position).
    args: &'static [(&'static str, &'static str)],
    /// Arguments given when the node does not give them (Terraflux's defaults where the library's differ).
    defaults: &'static [(&'static str, &'static str)],
    /// The outputs: the port and what of the result it is (`""`: the result, `.field`).
    outs: &'static [(&'static str, &'static str)],
    kind: Kind,
}

const GRID: &[(&str, &str)] = &[("rows", "nrow"), ("columns", "ncol"), ("resolution", "resolution")];

macro_rules! nlm {
    ($op:literal, $call:literal, [$($a:literal => $b:literal),*], defaults: [$($k:literal = $v:literal),*]) => {
        Py {
            op: $op,
            call: $call,
            args: &[("rows", "nrow"), ("columns", "ncol"), ("resolution", "resolution"), $(($a, $b)),*],
            defaults: &[$(($k, $v)),*],
            outs: &[("map", "")],
            kind: Kind::Grid,
        }
    };
}

const MAPPED: &[Py] = &[
    Py {
        op: "raster.read",
        call: "tf.load_raster",
        args: &[("path", "")],
        defaults: &[],
        outs: &[("raster", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "raster.write",
        call: "tf.write_raster",
        args: &[("value", ""), ("path", "path"), ("type", "dtype")],
        defaults: &[],
        outs: &[("path", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "vector.write",
        call: "tf.write_vector",
        args: &[("vector", ""), ("path", "path"), ("layer", "layer")],
        defaults: &[],
        outs: &[("path", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "table.read",
        call: "tf.load_table",
        args: &[("path", "")],
        defaults: &[],
        outs: &[("table", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "table.write",
        call: "tf.write_table",
        args: &[("table", ""), ("path", "path")],
        defaults: &[],
        outs: &[("path", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "landscape.mspa",
        call: "tf.mspa",
        args: &[("map", ""), ("connectivity", "connectivity"), ("edge_width", "edge_width"), ("internal", "internal")],
        defaults: &[],
        outs: &[("map", "")],
        kind: Kind::Habitat,
    },
    Py {
        op: "landscape.spa",
        call: "tf.spa",
        args: &[("map", ""), ("variant", "variant")],
        defaults: &[],
        outs: &[("map", ".map"), ("stats", ".stats"), ("porosity", ".porosity")],
        kind: Kind::Habitat,
    },
    Py {
        op: "landscape.accounting",
        call: "tf.accounting",
        args: &[
            ("map", ""),
            ("thresholds", "thresholds"),
            ("connectivity", "connectivity"),
            ("highlight_largest", "highlight_largest"),
            ("pixel_resolution", "pixel_resolution"),
        ],
        defaults: &[],
        outs: &[("map", ".classes"), ("ids", ".ids"), ("area", ".area"), ("stats", ".stats")],
        kind: Kind::Habitat,
    },
    Py {
        op: "fragmentation.fad",
        call: "tf.fad",
        args: &[("map", ""), ("window", "window_size")],
        defaults: &[],
        outs: &[("map", ".density"), ("classes", ".classes"), ("stats", ".stats")],
        kind: Kind::Habitat,
    },
    Py {
        op: "fragmentation.fad_multiscale",
        call: "tf.fad_multiscale",
        args: &[("map", ""), ("windows", "window_sizes")],
        defaults: &[],
        outs: &[("map", ".multiscale_map"), ("classes", ".classes"), ("stats", ".stats")],
        kind: Kind::Habitat,
    },
    Py {
        op: "fragmentation.fos",
        call: "tf.fos",
        args: &[
            ("map", ""),
            ("window", "window_size"),
            ("method", "method"),
            ("classes", "classes"),
            ("connectivity", "connectivity"),
            ("grayscale", "grayscale"),
            ("gray_threshold", "gray_threshold"),
            ("pixel_resolution", "pixel_resolution"),
        ],
        defaults: &[],
        outs: &[("map", ".map"), ("stats", ".stats")],
        kind: Kind::Habitat,
    },
    nlm!("nlm.random", "tf.nlm.random", ["seed" => "seed", "rescale" => "rescale"], defaults: ["seed" = "1"]),
    nlm!("nlm.gaussian_field", "tf.nlm.gaussian_field",
         ["range" => "autocorr_range", "variance" => "mag_var", "nugget" => "nug", "seed" => "seed"], defaults: ["seed" = "1"]),
    nlm!("nlm.fbm", "tf.nlm.fbm", ["dimension" => "fract_dim", "seed" => "seed"], defaults: ["seed" = "1"]),
    nlm!("nlm.random_cluster", "tf.nlm.random_cluster",
         ["p" => "p", "weights" => "ai", "neighbourhood" => "neighbourhood", "seed" => "seed"],
         defaults: ["seed" = "1", "rescale" = "False"]),
    nlm!("nlm.distance_gradient", "tf.nlm.distance_gradient", ["origin" => "origin", "nlmr_compat" => "nlmr_compat", "rescale" => "rescale"],
         defaults: []),
    nlm!("nlm.planar_gradient", "tf.nlm.planar_gradient", ["direction" => "direction", "seed" => "seed", "rescale" => "rescale"], defaults: ["seed" = "1"]),
    nlm!("nlm.edge_gradient", "tf.nlm.edge_gradient", ["direction" => "direction", "seed" => "seed", "rescale" => "rescale"], defaults: ["seed" = "1"]),
    nlm!("nlm.mpd", "tf.nlm.mpd",
         ["roughness" => "roughness", "deviation" => "rand_dev", "torus" => "torus", "nlmr_compat" => "nlmr_compat", "seed" => "seed", "rescale" => "rescale"],
         defaults: ["seed" = "1"]),
    nlm!("nlm.mosaic_tess", "tf.nlm.mosaic_tess", ["germs" => "germs", "nlmr_compat" => "nlmr_compat", "seed" => "seed", "rescale" => "rescale"], defaults: ["seed" = "1"]),
    nlm!("nlm.mosaic_gibbs", "tf.nlm.mosaic_gibbs",
         ["germs" => "germs", "r" => "R", "patch_classes" => "patch_classes", "nlmr_compat" => "nlmr_compat", "seed" => "seed", "rescale" => "rescale"],
         defaults: ["seed" = "1"]),
    nlm!("nlm.percolation", "tf.nlm.percolation", ["prob" => "prob", "seed" => "seed"], defaults: ["seed" = "1"]),
    nlm!("nlm.random_rectangular_cluster", "tf.nlm.random_rectangular_cluster", ["minl" => "minl", "maxl" => "maxl", "seed" => "seed", "rescale" => "rescale"],
         defaults: ["seed" = "1"]),
    nlm!("nlm.neigh", "tf.nlm.neigh",
         ["p_neigh" => "p_neigh", "p_empty" => "p_empty", "categories" => "categories",
          "neighbourhood" => "neighbourhood", "proportions" => "proportions", "seed" => "seed", "rescale" => "rescale"], defaults: ["seed" = "1"]),
    Py {
        op: "nlm.curds",
        call: "tf.nlm.curds",
        args: &[
            ("curds", "curds"),
            ("steps", "recursion_steps"),
            ("wheyes", "wheyes"),
            ("resolution", "resolution"),
            ("seed", "seed"),
        ],
        defaults: &[("seed", "1")],
        outs: &[("map", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "sdm.background",
        call: "tf.sdm.background",
        args: &[
            ("env", ""),
            ("n", "n"),
            ("occurrences", "occ"),
            ("area", "area"),
            ("bias", "bias"),
            ("distance", "distance"),
            ("envelope", "envelope"),
            ("exclude_occurrences", "exclude_occurrences"),
            ("tryf", "tryf"),
            ("lonlat_correction", "lonlat_correction"),
            ("seed", "seed"),
            ("x", "x"),
            ("y", "y"),
        ],
        defaults: &[("seed", "1")],
        outs: &[("points", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "sdm.importance",
        call: "tf.sdm.importance",
        args: &[("model", ""), ("n_repeats", "n_repeats"), ("seed", "seed")],
        defaults: &[],
        outs: &[("importance", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "sdm.response_curves",
        call: "tf.sdm.response_curves",
        args: &[("model", ""), ("of", "predictors"), ("n", "n"), ("fixed", "fixed")],
        defaults: &[],
        outs: &[("curves", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "markov.fit",
        call: "tf.simulate.Markov.from_maps",
        args: &[("t0", ""), ("t1", ""), ("steps", "steps")],
        defaults: &[],
        outs: &[("markov", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "demand.from_maps",
        call: "tf.simulate.AreaDemand.from_maps",
        args: &[("maps", ""), ("times", "times"), ("out_times", "out_times")],
        defaults: &[],
        outs: &[("demand", ""), ("steps", ".steps")],
        kind: Kind::Plain,
    },
    Py {
        op: "woe.fit",
        call: "tf.simulate.weights_of_evidence",
        args: &[
            ("t0", ""),
            ("t1", ""),
            ("drivers", ""),
            ("ranges", "ranges"),
            ("increment", "increment"),
            ("min_delta", "min_delta"),
            ("max_delta", "max_delta"),
            ("tolerance", "tolerance"),
            ("categorical", "categorical"),
            ("fix_abnormal", "fix_abnormal"),
            ("possible", "possible"),
            ("transitions", "transitions"),
        ],
        defaults: &[],
        outs: &[("model", ""), ("table", ".table")],
        kind: Kind::Plain,
    },
    Py {
        op: "change.transitions",
        call: "tf.simulate.changes",
        args: &[("maps", ""), ("times", "times"), ("cell_area", "cell_area")],
        defaults: &[],
        outs: &[("table", ".table"), ("one_step", ".one_step"), ("areas", ".areas"), ("matrix", ".matrix()")],
        kind: Kind::Plain,
    },
    Py {
        op: "validate.three_map",
        call: "tf.simulate.three_map_comparison",
        args: &[("t0", ""), ("t1", ""), ("simulated", ""), ("factors", "factors"), ("categories", "categories")],
        defaults: &[],
        outs: &[("table", ".table"), ("budget", ".agreement_budget"), ("figure_of_merit", ".figure_of_merit")],
        kind: Kind::Plain,
    },
    Py {
        op: "surface.terrain",
        call: "tf.surface.terrain",
        args: &[("map", ""), ("v", "v"), ("unit", "unit"), ("neighbors", "neighbors")],
        defaults: &[],
        outs: &[("map", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "surface.tpi",
        call: "tf.surface.tpi",
        args: &[("map", ""), ("scale", "scale"), ("win", "win"), ("normalize", "normalize")],
        defaults: &[],
        outs: &[("map", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "surface.vrm",
        call: "tf.surface.vrm",
        args: &[("map", ""), ("s", "s")],
        defaults: &[],
        outs: &[("map", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "surface.curvature",
        call: "tf.surface.curvature",
        args: &[("map", ""), ("type", "type")],
        defaults: &[],
        outs: &[("map", "")],
        kind: Kind::Plain,
    },
    Py {
        op: "nlm.classify",
        call: "tf.nlm.classify",
        args: &[("map", ""), ("n", "n"), ("weights", "weighting"), ("real", "real_land"), ("mask_value", "mask_val")],
        defaults: &[],
        outs: &[("classes", "")],
        kind: Kind::Plain,
    },
];

// The counterparts of each family of operators, in a file of its own (python/*.rs).
mod change;
mod conn;
mod cost;
mod general;
mod models;
mod movement;
mod prioritize;
mod sdm;
mod terrain;
mod tools;

/// Every operator called with its arguments mapped: this file's and each family's.
fn mapped() -> impl Iterator<Item = &'static Py> {
    [
        MAPPED,
        change::MAPPED,
        conn::MAPPED,
        cost::MAPPED,
        general::MAPPED,
        movement::MAPPED,
        prioritize::MAPPED,
        sdm::MAPPED,
        terrain::MAPPED,
    ]
    .into_iter()
    .flatten()
}

/// A family's operators translated by code of their own.
fn family_special(n: &Node, var: &str, sc: &Scope) -> Result<Option<Code>, String> {
    for f in [
        change::special,
        conn::special,
        cost::special,
        general::special,
        models::special,
        movement::special,
        prioritize::special,
        sdm::special,
        terrain::special,
        tools::special,
    ] {
        if let Some(code) = f(n, var, sc)? {
            return Ok(Some(code));
        }
    }
    Ok(None)
}

/// Operators whose inputs and settings are the arguments of the library's function of the same name, by the same
/// names, and that give one output: called with them as they are.
const BY_NAME: &[(&str, &str)] = &[
    ("conn.eca_change_grid", "tf.conn.eca_change_grid"),
    ("conn.make_grid", "tf.conn.make_grid"),
    ("hydro.breach", "tf.hydro.breach"),
    ("hydro.centrality", "tf.hydro.centrality"),
    ("hydro.connectivity_index", "tf.hydro.connectivity_index"),
    ("hydro.distance_to_channel", "tf.hydro.distance_to_channel"),
    ("hydro.fill", "tf.hydro.fill"),
    ("hydro.flow_accumulation", "tf.hydro.flow_accumulation"),
    ("hydro.flow_direction", "tf.hydro.flow_direction"),
    ("hydro.hand", "tf.hydro.hand"),
    ("hydro.network_distance", "tf.hydro.network_distance"),
    ("hydro.spi", "tf.hydro.spi"),
    ("hydro.sti", "tf.hydro.sti"),
    ("hydro.streams", "tf.hydro.streams"),
    ("hydro.twi", "tf.hydro.twi"),
    ("hydro.watersheds", "tf.hydro.watersheds"),
    ("nlm.merge", "tf.nlm.merge"),
    ("prioritize.decay_connectivity", "tf.prioritize.decay_connectivity"),
    ("prioritize.protected_cells", "tf.prioritize.protected_cells"),
    ("prioritize.refine", "tf.prioritize.refine"),
    ("redd.nrt", "tf.redd.nrt"),
    ("sdm.exdet", "tf.sdm.exdet"),
    ("sdm.mess", "tf.sdm.mess"),
    ("sdm.mop", "tf.sdm.mop"),
    ("sdm.reference_data", "tf.sdm.reference_data"),
    ("sdm.vif", "tf.sdm.vif"),
    ("sensitivity.design", "tf.sensitivity.design"),
    ("stats.idw", "tf.stats.idw"),
    ("stats.moran", "tf.stats.moran"),
    ("surface.gravity", "tf.surface.gravity"),
    ("surface.hli", "tf.surface.hli"),
    ("uncertainty.product_sd", "tf.uncertainty.product_sd"),
    ("uncertainty.sum_sd", "tf.uncertainty.sum_sd"),
];

/// The helper that runs a calculator's script in numpy (written into the script when a calculator is in it).
pub const CALC_HELPER: &str = include_str!("python_calc.py");

/// The helpers of stacks, tables, features and containers (stack.of, table.of, control.each, control.switch; the
/// operators of tables and of vector features).
pub const FLOW_HELPER: &str = include_str!("python_flow.py");

/// The helpers of SWAT+ (the weather's tables and the results as Terraflux gives them, swat.set) and the parameters
/// swat.set changes, as the port calibrates them (name: object, lowest and highest value of cal_parms.cal).
const SWAT_HELPER: &str = include_str!("python_swat.py");

/// The helpers of the operators with no function in the library (statistics, windows and patches of maps, the stack's
/// layers, the checks, value.calc, batch.run's table, the agents): python_tools.py.
pub const TOOLS_HELPER: &str = include_str!("python_tools.py");

fn swat_helper() -> String {
    let parms: Vec<String> = terraflux_ops::swat::PARAMETERS
        .iter()
        .map(|(name, kind, low, high)| format!("    {}: ({}, {low:?}, {high:?}),\n", text(name), text(kind)))
        .collect();
    format!("{}\n\n_SWAT_PARAMETERS = {{\n{}}}\n", SWAT_HELPER.trim_end(), parms.concat())
}

/// Zonation's settings and inputs of the same name in the library's `zonation`.
const ZONATION: &[&str] = &[
    "rule",
    "rule_param",
    "weights",
    "abf_z",
    "weight_groups",
    "group_weights",
    "thresholds",
    "extract",
    "nodata",
    "zero_mode",
    "keep_zeros",
    "cost_in_ranking",
    "area",
    "bits",
    "max_iterations",
    "ranking_error",
    "stop_on_plateau",
    "smoothing_factor",
    "curves_interval",
    "seed",
    "condition",
    "renormalize",
    "retention",
    "connectivity",
    "self_multiply",
    "interaction",
    "interaction2",
    "matrix_connectivity",
    "matrices",
    "groups",
    "preprocessing",
    "impact_groups",
    "impact_bins",
    "impact",
    "cumulative_impact",
    "transformed",
    "cost",
    "hierarchic_mask",
    "analysis_area",
    "solution",
];

/// The objectives of a prioritization the library's problem takes, and whether they take a budget.
const OBJECTIVES: &[(&str, bool)] = &[
    ("min_set", false),
    ("max_utility", true),
    ("max_features", true),
    ("min_shortfall", true),
    ("min_largest_shortfall", true),
    ("max_cover", true),
];

/// A model as a Python script.
#[derive(Clone, Debug, Default)]
pub struct Script {
    pub text: String,
    /// The nodes translated, and those left as comments (their id, operator and why).
    pub translated: usize,
    pub left: Vec<(String, String, String)>,
}

/// A value of JSON as Python writes it.
pub fn literal(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => text(s),
        Value::Array(a) => format!("[{}]", a.iter().map(literal).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => {
            format!(
                "{{{}}}",
                o.iter().map(|(k, v)| format!("{}: {}", text(k), literal(v))).collect::<Vec<_>>().join(", ")
            )
        }
    }
}

/// A text as a Python string.
fn text(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const RESERVED: &[&str] = &[
    "False",
    "None",
    "True",
    "and",
    "as",
    "assert",
    "async",
    "await",
    "break",
    "class",
    "continue",
    "def",
    "del",
    "elif",
    "else",
    "except",
    "finally",
    "for",
    "from",
    "global",
    "if",
    "import",
    "in",
    "is",
    "lambda",
    "nonlocal",
    "not",
    "or",
    "pass",
    "raise",
    "return",
    "try",
    "while",
    "with",
    "yield",
    "tf",
    "np",
    "Path",
    "MODEL_DIR",
    "OUT",
    "map",
    "print",
    "type",
    "input",
    "len",
    "list",
    "dict",
    "set",
    "min",
    "max",
    "sum",
    "abs",
    "round",
    "range",
    // Python's own functions, which the helpers call
    "all",
    "any",
    "bool",
    "enumerate",
    "filter",
    "float",
    "format",
    "getattr",
    "hasattr",
    "id",
    "int",
    "isinstance",
    "iter",
    "next",
    "object",
    "open",
    "repr",
    "reversed",
    "sorted",
    "str",
    "tuple",
    "zip",
];

/// A name of the model (a node's id, an input's) as a Python variable.
pub fn variable(id: &str) -> String {
    let mut v: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if v.is_empty() || v.starts_with(|c: char| c.is_ascii_digit()) {
        v.insert_str(0, "n_");
    }
    if RESERVED.contains(&v.as_str()) || v.starts_with("_") {
        v.push('_');
    }
    v
}

/// A path of the model (relative to its folder) as Python writes it.
fn path(p: &str) -> String {
    let unix = p.replace('\\', "/");
    if Path::new(p).is_absolute() || unix.starts_with('/') || unix.contains("://") || unix.starts_with("/vsi") {
        format!("Path({})", text(&unix))
    } else {
        format!("MODEL_DIR / {}", text(&unix))
    }
}

/// Reclassification rules (`1 2 -> 1`, `0..10 -> 2`, `0 10 2`, `* -> 0`, `5 -> nan`) as `tf.reclassify`'s table
/// (ranges `[low, high)`: both ends in, the high end just past its value) and `others`.
pub fn reclassify_table(rules: &str) -> Result<(String, Option<String>), String> {
    let mut entries = Vec::new();
    let mut others = None;
    let num = |s: &str| -> Result<String, String> {
        let s = s.trim();
        match s.to_lowercase().as_str() {
            "nan" | "none" | "nodata" => Ok("np.nan".into()),
            _ => s.parse::<f64>().map(|_| s.to_string()).map_err(|_| format!("{s:?} is not a number")),
        }
    };
    for line in rules.split(['\n', ';']).map(str::trim).filter(|l| !l.is_empty()) {
        let fields: Vec<&str> = line.split([' ', ',', '\t']).map(str::trim).filter(|f| !f.is_empty()).collect();
        let (from, to) = match line.split_once("->") {
            Some((f, t)) => (f.to_string(), t.to_string()),
            None if fields.len() == 3 => (format!("{}..{}", fields[0], fields[1]), fields[2].to_string()),
            None => return Err(format!("{line:?}: not a rule")),
        };
        let to = num(&to)?;
        for f in from.split([' ', ',']).map(str::trim).filter(|f| !f.is_empty()) {
            if f == "*" {
                others.get_or_insert(to.clone());
            } else if let Some((a, b)) = f.split_once("..") {
                entries.push(format!("({}, np.nextafter({}, np.inf)): {to}", num(a)?, num(b)?));
            } else {
                entries.push(format!("{}: {to}", num(f)?));
            }
        }
    }
    Ok((format!("{{{}}}", entries.join(", ")), others))
}

/// What a node is in the script: the expression of each of its outputs.
struct Made {
    outs: HashMap<String, String>,
}

/// Where references are looked up: the nodes made and the values carried (`@name`) in a scope (a container's
/// body), then in the scopes around it; the model's inputs (`$name`).
struct Scope<'a> {
    made: HashMap<String, Made>,
    carried: HashMap<String, String>,
    inputs: &'a BTreeMap<String, String>,
    /// The model's folder (relative paths of files read while writing), when it is on disk.
    folder: Option<&'a Path>,
    parent: Option<&'a Scope<'a>>,
}

impl<'a> Scope<'a> {
    fn top(inputs: &'a BTreeMap<String, String>, folder: Option<&'a Path>) -> Self {
        Scope { made: HashMap::new(), carried: HashMap::new(), inputs, folder, parent: None }
    }

    fn child<'b>(&'b self, carried: HashMap<String, String>) -> Scope<'b>
    where
        'a: 'b,
    {
        Scope { made: HashMap::new(), carried, inputs: self.inputs, folder: self.folder, parent: Some(self) }
    }

    fn made(&self, id: &str) -> Option<&Made> {
        self.made.get(id).or_else(|| self.parent?.made(id))
    }

    fn carried(&self, name: &str) -> Option<&String> {
        self.carried.get(name).or_else(|| self.parent?.carried(name))
    }
}

/// The helpers a node's code calls (each written into the script once).
#[derive(Clone, Copy, PartialEq)]
enum Need {
    Nothing,
    Calc,
    Flow,
    /// Both: the expressions over a table's rows and features (python_flow.py's, run by python_calc.py's).
    Both,
    /// SWAT+'s tables of the weather and of the results, and swat.set's change (python_swat.py's).
    Swat,
    /// The helpers of python_tools.py (they run the calculator's too).
    Tools,
}

/// The script being written: what was translated, the helpers it needs, the Python names taken.
struct Writer<'r> {
    r: &'r Registry,
    out: Script,
    calc: bool,
    flow: bool,
    swat: bool,
    tools: bool,
    names: HashSet<String>,
}

impl Writer<'_> {
    /// A Python name not taken yet: the name, else with `_2`, `_3`...
    fn fresh(&mut self, base: &str) -> String {
        let mut v = base.to_string();
        let mut k = 2;
        while self.names.contains(&v) {
            v = format!("{base}_{k}");
            k += 1;
        }
        self.names.insert(v.clone());
        v
    }

    /// The nodes of a scope in the order they run, a block each.
    fn nodes(&mut self, nodes: &[Node], sc: &mut Scope, prefix: &str) -> String {
        let ids = terraflux_graph::ids(nodes);
        let order = terraflux_graph::order(nodes, |n| terraflux_graph::dependencies_among(n, &ids))
            .unwrap_or_else(|_| nodes.iter().collect());
        let mut body = String::new();
        for n in order {
            body.push_str(&self.block(n, sc, prefix));
            body.push('\n');
        }
        body
    }

    /// A node's block: its note and why as comments, then its code; or why it is not translated and its settings.
    fn block(&mut self, n: &Node, sc: &mut Scope, prefix: &str) -> String {
        let mut block = String::new();
        block.push_str(&format!("# {} ({})", n.id, n.op));
        if let Some(note) = n.note.as_deref().filter(|t| !t.trim().is_empty()) {
            block.push_str(&format!(": {}", one_line(note)));
        }
        block.push('\n');
        if let Some(why) = n.why.as_deref().filter(|t| !t.trim().is_empty()) {
            block.push_str(&format!("# why: {}\n", one_line(why)));
        }
        if let Some(d) = &n.data {
            block.push_str(&format!("# stands for your data: {}\n", one_line(&d.summary())));
        }
        let var = self.fresh(&variable(&n.id));
        let made = if n.body.is_some() { self.container(n, &var, sc, prefix) } else { node(n, self.r, &var, sc) };
        match made {
            Ok((code, outs, need)) => {
                self.calc |= matches!(need, Need::Calc | Need::Both);
                self.flow |= matches!(need, Need::Flow | Need::Both);
                self.swat |= need == Need::Swat;
                self.tools |= need == Need::Tools;
                self.out.translated += 1;
                block.push_str(&code);
                sc.made.insert(n.id.clone(), Made { outs });
            }
            Err(why) => {
                self.out.left.push((format!("{prefix}{}", n.id), n.op.clone(), why.clone()));
                block.push_str(&format!("# not translated: {why}\n"));
                for (k, v) in &n.params {
                    block.push_str(&format!("#   {k} = {}\n", literal(v)));
                }
                for (k, s) in &n.inputs {
                    let s = match s {
                        Source::Ref(x) => x.clone(),
                        Source::Literal(v) => literal(v),
                    };
                    block.push_str(&format!("#   input {k} <- {s}\n"));
                }
                block.push_str(&format!("{var} = None\n"));
                sc.made.insert(n.id.clone(), Made { outs: HashMap::new() });
            }
        }
        block
    }

    /// A container in Python's own terms: a loop's steps a `for`, its carried values assigned at the end of each and
    /// what it collects appended to lists; a loop over a collection a `for` over its elements, what it collects
    /// gathered; a switch an `if` per branch; a group its body in place. Its inputs (`@name` inside) a variable each.
    fn container(&mut self, n: &Node, var: &str, sc: &Scope, prefix: &str) -> Result<Code, String> {
        let body = n.body.as_ref().ok_or("no body")?;
        let inner = format!("{prefix}{}/", n.id);
        let own: &[&str] = match n.op.as_str() {
            "control.repeat" => &["times"],
            terraflux_graph::EACH => &["over"],
            terraflux_graph::SWITCH => &["case"],
            _ => &[],
        };
        if n.op == "control.repeat"
            && let Some(name) = body.carry.keys().find(|k| !n.inputs.contains_key(*k))
        {
            return Err(format!("no first value for @{name}"));
        }
        let mut code = String::new();
        let mut carried = HashMap::new();
        for k in n.inputs.keys().filter(|k| !own.contains(&k.as_str())) {
            let v = value_of(n, k, sc)?.unwrap_or_else(|| "None".into());
            let name = self.fresh(&variable(&format!("{var}_{k}")));
            code.push_str(&format!("{name} = {v}\n"));
            carried.insert(k.clone(), name);
        }
        let mut outs: HashMap<String, String> = HashMap::new();
        let mut need = Need::Nothing;
        match n.op.as_str() {
            "control.repeat" | terraflux_graph::EACH => {
                let each = n.op == terraflux_graph::EACH;
                let (head, items) = if each {
                    let over = value_of(n, "over", sc)?.ok_or("nothing to go over (over)")?;
                    let items = self.fresh(&format!("{var}_elements"));
                    code.push_str(&format!("{items} = _elements({over})\n"));
                    let (index, name, item) = (self.fresh("index"), self.fresh("name"), self.fresh("item"));
                    let head = format!("for {index}, ({name}, {item}) in enumerate({items}, start=1):\n");
                    for (k, v) in [("index", index), ("name", name), ("item", item)] {
                        carried.insert(k.into(), v);
                    }
                    need = Need::Flow;
                    (head, Some(items))
                } else {
                    let times = value_of(n, "times", sc)?.ok_or("its times are not given")?;
                    let step = self.fresh("step");
                    let head = format!("for {step} in range(1, int({times}) + 1):\n");
                    carried.insert("step".into(), step);
                    (head, None)
                };
                let mut series = Vec::new();
                for k in body.collect.keys() {
                    let list = self.fresh(&variable(&format!("{var}_{k}")));
                    code.push_str(&format!("{list} = []\n"));
                    series.push((k.clone(), list));
                }
                let mut child = sc.child(carried.clone());
                let mut inside = self.nodes(&body.nodes, &mut child, &inner);
                if let Some(u) = body.until.as_ref().filter(|_| !each) {
                    let u = loose(u, &child, &mut inside);
                    inside.push_str(&format!(
                        "if {u}:  # the loop's end: this step neither collected nor carried\n    break\n"
                    ));
                }
                for (k, list) in &series {
                    let v = loose(&body.collect[k], &child, &mut inside);
                    inside.push_str(&format!("{list}.append({v})\n"));
                }
                if !each && !body.carry.is_empty() {
                    let names: Vec<&str> = body.carry.keys().map(|k| carried[k].as_str()).collect();
                    let values: Vec<String> = body.carry.values().map(|r| loose(r, &child, &mut inside)).collect();
                    inside.push_str(&format!("{} = {}\n", names.join(", "), values.join(", ")));
                    for k in body.carry.keys() {
                        outs.insert(k.clone(), carried[k].clone());
                    }
                }
                code.push_str(&head);
                code.push_str(&indent(&inside));
                for (k, list) in series {
                    if let Some(items) = &items {
                        code.push_str(&format!("{list} = _gather({list}, [k for k, _ in {items}], \"item\")\n"));
                    }
                    outs.insert(k, list);
                }
            }
            terraflux_graph::SWITCH => {
                let case = value_of(n, "case", sc)?.ok_or("no case")?;
                let cv = self.fresh(&format!("{var}_case"));
                code.push_str(&format!("{cv} = _case({case})\n"));
                need = Need::Flow;
                let mut branches: Vec<Branch> = Vec::new();
                for b in &body.nodes {
                    let mut child = sc.child(carried.clone());
                    let block = self.block(b, &mut child, &inner);
                    let made = child.made.remove(&b.id).map(|m| m.outs).unwrap_or_default();
                    let cond = match b.id.as_str() {
                        "otherwise" => None,
                        id => Some(match id.strip_prefix("case_") {
                            Some(v) => format!("{cv} in ({}, {})", text(id), text(v)),
                            None => format!("{cv} == {}", text(id)),
                        }),
                    };
                    branches.push((cond, block, made, b.id.clone()));
                }
                let ports: BTreeSet<String> = branches.iter().flat_map(|b| b.2.keys().cloned()).collect();
                // one output: the switch's own name; more, a name each
                let mut names: Vec<(String, String)> = Vec::new();
                for p in &ports {
                    let name =
                        if ports.len() == 1 { var.to_string() } else { self.fresh(&variable(&format!("{var}_{p}"))) };
                    names.push((p.clone(), name));
                }
                let branch = self.fresh(&format!("{var}_branch"));
                let filled = |b: &Branch| {
                    let mut t = b.1.clone();
                    for (p, name) in &names {
                        t.push_str(&format!("{name} = {}\n", b.2.get(p).map_or("None", String::as_str)));
                    }
                    t.push_str(&format!("{branch} = {}\n", text(&b.3)));
                    t
                };
                let (cases, otherwise): (Vec<_>, Vec<_>) = branches.iter().partition(|b| b.0.is_some());
                for (i, b) in cases.iter().enumerate() {
                    code.push_str(&format!("{} {}:\n", if i == 0 { "if" } else { "elif" }, b.0.as_deref().unwrap()));
                    code.push_str(&indent(&filled(b)));
                }
                let rest = match otherwise.first() {
                    Some(b) => filled(b),
                    None => format!("raise ValueError(f\"no branch for the case {{{cv}!r}}\")\n"),
                };
                if cases.is_empty() {
                    code.push_str(&rest);
                } else {
                    code.push_str("else:\n");
                    code.push_str(&indent(&rest));
                }
                for (p, name) in names {
                    outs.insert(p, name);
                }
                outs.insert("branch".into(), branch);
            }
            _ => {
                // a group: its body in place, its outputs what they name
                let mut child = sc.child(carried);
                let inside = self.nodes(&body.nodes, &mut child, &inner);
                if !inside.trim().is_empty() {
                    code.push_str(inside.trim_end());
                    code.push('\n');
                }
                for (name, r) in &body.outputs {
                    let mut said = String::new();
                    outs.insert(name.clone(), loose(r, &child, &mut said));
                    code.push_str(&said);
                }
            }
        }
        Ok((code, outs, need))
    }
}

/// The expression of a reference a container ends with (what it carries, collects, gives, its end): `None` when it
/// is not translated (a node of its body left as a comment), said in a comment, the container kept.
fn loose(r: &str, sc: &Scope, said: &mut String) -> String {
    reference(r, sc).unwrap_or_else(|why| {
        said.push_str(&format!("# ({why}: None here)\n"));
        "None".into()
    })
}

/// Code inside a block (a loop's, a branch's): four spaces in; `pass` when it has no statement.
fn indent(code: &str) -> String {
    let statement = code.lines().any(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let mut out: String =
        code.lines().map(|l| if l.trim().is_empty() { "\n".to_string() } else { format!("    {l}\n") }).collect();
    while out.ends_with("\n\n") {
        out.pop();
    }
    if !statement {
        out.push_str("    pass\n");
    }
    out
}

/// One line on a script: the nodes translated, and those left as comments with why.
pub fn summary(s: &Script) -> String {
    let total = s.translated + s.left.len();
    if s.left.is_empty() {
        return format!("{} of {total} nodes translated", s.translated);
    }
    let left: Vec<String> = s.left.iter().map(|(id, op, why)| format!("{id} ({op}): {why}")).collect();
    format!("{} of {total} nodes translated; left as comments: {}", s.translated, left.join(", "))
}

/// Where a model's script is written beside it: its path with the extension `.py`.
pub fn beside(model: &Path) -> std::path::PathBuf {
    model.with_extension("py")
}

/// Write the model's script beside the model's file. The script is made with the file's name alone, so its
/// `MODEL_DIR` is the script's own folder: it stays portable, beside the model.
pub fn write_beside(m: &Model, r: &Registry, model: &Path) -> Result<(std::path::PathBuf, Script), String> {
    let out = beside(model);
    write_to(m, r, model, &out).map(|s| (out, s))
}

/// Write the model's script to the file `py`: in the model's folder, the script's `MODEL_DIR` is its own folder
/// (portable); elsewhere, the model's folder by its absolute path.
pub fn write_to(m: &Model, r: &Registry, model: &Path, py: &Path) -> Result<Script, String> {
    let name = model.file_name().ok_or_else(|| format!("{}: not a file", model.display()))?;
    let folder = |p: &Path| {
        let d = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        std::fs::canonicalize(d).unwrap_or_else(|_| d.to_path_buf())
    };
    let s = if folder(model) == folder(py) {
        script(m, r, Some(Path::new(name)))
    } else {
        script(m, r, Some(&folder(model).join(name)))
    };
    std::fs::write(py, &s.text).map_err(|e| format!("writing {}: {e}", py.display()))?;
    Ok(s)
}

/// The model as a Python script of terraflux.
pub fn script(m: &Model, r: &Registry, model_path: Option<&Path>) -> Script {
    // the submodels as groups (their files read beside the model; unread, they stay comments saying so)
    let expanded;
    let m = match model_path.and_then(Path::parent) {
        Some(dir) if terraflux_graph::submodel::has_submodels(m) => {
            let mut copy = m.clone();
            match terraflux_graph::submodel::expand(&mut copy, dir) {
                Ok(()) => {
                    expanded = copy;
                    &expanded
                }
                Err(_) => m,
            }
        }
        _ => m,
    };
    let mut w = Writer {
        r,
        out: Script::default(),
        calc: false,
        flow: false,
        swat: false,
        tools: false,
        names: HashSet::new(),
    };
    for taken in ["np", "tf", "Path", "MODEL_DIR", "OUT"] {
        w.names.insert(taken.into());
    }
    let mut body = String::new();
    let mut inputs: BTreeMap<String, String> = BTreeMap::new();
    // the model's inputs
    for (name, input) in &m.inputs {
        let v = w.fresh(&variable(name));
        let line = match input {
            Input::Map { path: p, band, nodata, .. } => {
                let mut a = vec![path(p)];
                match band.as_deref().map(|b| b.parse::<usize>()) {
                    Some(Ok(b)) => a.push(format!("band={}", b + 1)),
                    Some(Err(_)) => {
                        a.push(format!("band=1  # the band named {:?}: its number here", band.as_deref().unwrap_or("")))
                    }
                    None => {}
                }
                let n = nodata.map_or(String::new(), |d| format!("  # no data: {d}"));
                format!("{v} = tf.load_raster({}){n}", a.join(", "))
            }
            Input::Stack { path: p, .. } => format!("{v} = tf.load_raster({})", path(p)),
            Input::Value { value, .. } => format!("{v} = {}", literal(value)),
        };
        if let Some(n) = input.note() {
            body.push_str(&format!("# {}\n", one_line(n)));
        }
        body.push_str(&line);
        body.push('\n');
        inputs.insert(name.clone(), v);
    }
    if !m.inputs.is_empty() {
        body.push('\n');
    }
    let mut sc = Scope::top(&inputs, model_path.and_then(Path::parent));
    body.push_str(&w.nodes(&m.nodes, &mut sc, ""));
    // the Plots: what each shows, by matplotlib (left as comments: a window would stop the script)
    for p in &m.plots {
        let name = p.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| p.id.clone());
        let shown =
            crate::document::plotted(m, r, p).and_then(|(node, port)| reference(&format!("{node}.{port}"), &sc).ok());
        body.push_str(&match shown {
            Some(v) => format!("# tf.plot({v})  # the Plot {:?} (matplotlib)\n", one_line(&name)),
            None => format!("# (the Plot {:?}: a value not translated)\n", one_line(&name)),
        });
    }
    // the model's outputs
    if !m.outputs.is_empty() {
        body.push_str("# the model's outputs\nOUT.mkdir(parents=True, exist_ok=True)\n");
        for (name, o) in &m.outputs {
            let file = text(&o.path.clone().unwrap_or_else(|| name.clone()));
            body.push_str(&match reference(&o.from, &sc) {
                Ok(value) => format!("tf.save({value}, OUT / {file})\n"),
                Err(e) => format!("# tf.save(..., OUT / {file})  # {e}\n"),
            });
        }
    }
    let mut out = w.out;
    // the header
    let title = m
        .name
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| model_path.and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "a model".into());
    // (a raw docstring: the texts' backslashes as they are)
    let clean = |t: &str| t.replace("\"\"\"", "'''").trim_end_matches('\\').to_string();
    let mut head = format!("r\"\"\"{} as a Python script of terraflux.\n\n", clean(&one_line(&title)));
    for t in [&m.description, &m.request].into_iter().flatten().filter(|t| !t.trim().is_empty()) {
        head.push_str(&wrap(&clean(t), 100));
        head.push_str("\n\n");
    }
    head.push_str(&wrap(
        &format!(
            "Written by Terraflux {} from the model{}: each node a call of terraflux's function of the same \
             method, in the order the model runs them ({} of {} nodes translated).",
            env!("CARGO_PKG_VERSION"),
            model_path.map_or(String::new(), |p| format!(" {}", p.to_string_lossy().replace('\\', "/"))),
            out.translated,
            out.translated + out.left.len()
        ),
        100,
    ));
    head.push('\n');
    if !out.left.is_empty() {
        head.push_str("Left as comments (to write by hand):\n");
        for (id, op, why) in &out.left {
            head.push_str(&format!("  - {id} ({op}): {why}\n"));
        }
    }
    head.push_str("\"\"\"\n\n");
    // pandas, imported once here when a node's code uses it (the nodes' own `import pandas as pd` lines taken out)
    let (body, pandas) = hoist_pandas(&body);
    head.push_str("from pathlib import Path\n\nimport numpy as np\n");
    if pandas {
        head.push_str("import pandas as pd\n");
    }
    head.push_str("\nimport terraflux as tf\n\n");
    let dir = model_path.and_then(|p| p.parent()).filter(|d| !d.as_os_str().is_empty());
    head.push_str(&match dir {
        Some(d) => format!(
            "MODEL_DIR = Path({})  # the model's folder: its paths are relative to it\n",
            text(&d.to_string_lossy().replace('\\', "/"))
        ),
        None => "MODEL_DIR = Path(__file__).parent  # the model's paths are relative to its folder\n".into(),
    });
    head.push_str("OUT = MODEL_DIR / \"output\"\n\n");
    // (the tools run the calculator's expressions: its helper first)
    w.calc |= w.tools;
    // (the table of features, which the nodes of the library's functions do not ask for themselves)
    w.flow |= body.contains("_attributes(");
    if w.calc {
        head.push_str("\n# --- Terraflux's calculator (raster.calc, and the expressions over rows) in numpy ---\n\n");
        head.push_str(CALC_HELPER.trim_end());
        head.push_str("\n\n");
    }
    if w.flow {
        head.push_str("\n# --- Terraflux's stacks, tables, features and containers ---\n\n");
        head.push_str(FLOW_HELPER.trim_end());
        head.push_str("\n\n");
    }
    if w.tools {
        head.push_str("\n# --- Terraflux's statistics, windows, checks and agents (numpy, pandas) ---\n\n");
        head.push_str(TOOLS_HELPER.trim_end());
        head.push_str("\n\n");
    }
    if w.swat {
        head.push_str("\n# --- Terraflux's SWAT+: the tables of the weather and of the results, swat.set ---\n\n");
        head.push_str(&swat_helper());
        head.push_str("\n\n");
    }
    if w.calc || w.flow || w.swat || w.tools {
        head.push_str("# --- the model ---\n\n");
    }
    out.text = format!("{head}\n{}", body.trim_end()) + "\n";
    out
}

/// The script's body without the nodes' own top-level `import pandas as pd` (or `as _pd`, renamed `pd`), and whether
/// it uses pandas (then imported once in the header).
fn hoist_pandas(body: &str) -> (String, bool) {
    let mut out = String::with_capacity(body.len());
    let mut renamed = false;
    for line in body.split_inclusive('\n') {
        // (a node's code inside a loop or a branch too: its import is followed by the code that uses it)
        match line.trim() {
            "import pandas as pd" => {}
            "import pandas as _pd" => renamed = true,
            _ => out.push_str(line),
        }
    }
    if renamed {
        out = rename_word(&out, "_pd.", "pd.");
    }
    let uses = out
        .match_indices("pd.")
        .any(|(i, _)| out[..i].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.')));
    (out, uses)
}

/// `from` replaced by `to` where it starts a name (not inside a longer one, as `my_pd.`).
fn rename_word(s: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(from) {
        out.push_str(&rest[..i]);
        let before = out.chars().next_back();
        if before.is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.')) {
            out.push_str(to);
        } else {
            out.push_str(from);
        }
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

fn one_line(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A text in lines of at most `width` characters.
fn wrap(t: &str, width: usize) -> String {
    let mut lines = Vec::new();
    let mut line = String::new();
    for w in t.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + w.len() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(w);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines.join("\n")
}

/// The expression of a reference: `$input`, `@name` (a container's), `node.port`.
fn reference(r: &str, sc: &Scope) -> Result<String, String> {
    match Ref::parse(r).map_err(|e| e.to_string())? {
        Ref::Input(name) => sc.inputs.get(&name).cloned().ok_or_else(|| format!("${name}: not an input of the model")),
        Ref::Carried(name) => {
            sc.carried(&name).cloned().ok_or_else(|| format!("@{name}: no value of a container here"))
        }
        Ref::Port { node, port } => {
            let m = sc.made(&node).ok_or_else(|| format!("{node}: not a node before"))?;
            m.outs.get(&port).cloned().ok_or_else(|| format!("{node}.{port}: not translated"))
        }
    }
}

/// The value of a node's input or setting.
fn value_of(n: &Node, name: &str, sc: &Scope) -> Result<Option<String>, String> {
    if let Some(s) = n.inputs.get(name) {
        return match s {
            Source::Ref(x) => reference(x, sc).map(Some),
            Source::Literal(v) => Ok(Some(literal(v))),
        };
    }
    setting(n, name, sc)
}

/// The value of a node's setting (not an input of the same name).
fn setting(n: &Node, name: &str, sc: &Scope) -> Result<Option<String>, String> {
    match n.params.get(name) {
        None => Ok(None),
        Some(v) => match terraflux_graph::setting_ref(v) {
            Some(x) => reference(x, sc).map(Some),
            None if name == "path" => Ok(Some(v.as_str().map_or_else(|| literal(v), path))),
            None => Ok(Some(literal(v))),
        },
    }
}

/// Terraflux's cell types as numpy's.
fn dtype(t: &str) -> &str {
    match t {
        "u8" => "uint8",
        "i8" => "int8",
        "u16" => "uint16",
        "i16" => "int16",
        "u32" => "uint32",
        "i32" => "int32",
        "u64" => "uint64",
        "i64" => "int64",
        "f32" => "float32",
        "f64" => "float64",
        t => t,
    }
}

type Code = (String, HashMap<String, String>, Need);

/// A switch's branch: its condition (none: otherwise), its code, its outputs' expressions, its id.
type Branch = (Option<String>, String, HashMap<String, String>, String);

/// A node's code, and the expression of each output; or why it is not translated.
fn node(n: &Node, r: &Registry, var: &str, sc: &Scope) -> Result<Code, String> {
    if n.op.starts_with("view.") {
        // a chart: what it draws, by matplotlib (left as a comment: a window would stop the script)
        let shown = ["value", "table", "features"].iter().find_map(|k| value_of(n, k, sc).ok().flatten());
        let code = match shown {
            Some(v) => format!("# tf.plot({v})  # the chart (matplotlib)\n"),
            None => "# (a chart of a value not translated)\n".to_string(),
        };
        return Ok((code, HashMap::new(), Need::Nothing));
    }
    if let Some(code) = special(n, var, sc)? {
        return Ok(code);
    }
    if let Some(code) = family_special(n, var, sc)? {
        return Ok(code);
    }
    if let Some(code) = tables_and_features(n, var, sc)? {
        return Ok(code);
    }
    let ports: Vec<String> = crate::editor::output_ports(n, r).into_iter().map(|(p, _)| p).collect();
    match n.op.as_str() {
        "raster.calc" => {
            let script = n.params.get("expression").and_then(Value::as_str).ok_or("no script")?;
            let mut args = Vec::new();
            for k in n.inputs.keys() {
                let v = value_of(n, k, sc)?.unwrap_or_else(|| "None".into());
                args.push(format!("{}={v}", k));
            }
            let quoted = if script.contains("\"\"\"") || script.contains('\\') {
                text(script)
            } else {
                format!("\"\"\"\n{}\n\"\"\"", script.trim_end())
            };
            let code = format!("{var} = _calc(\n    {quoted},\n    {},\n)\n", args.join(", "));
            // its outputs: the ports named by `out`, else `map`
            let outs = ports.iter().map(|p| (p.clone(), format!("{var}[{}]", text(p)))).collect();
            return Ok((code, outs, Need::Calc));
        }
        "raster.reclassify" => {
            let rules = n.params.get("rules").and_then(Value::as_str).ok_or("no rules")?;
            let (table, others) = reclassify_table(rules)?;
            let map = value_of(n, "map", sc)?.ok_or("its map is not connected")?;
            let others = others.map_or(String::new(), |o| format!(", others={o}"));
            let code = format!("{var} = tf.reclassify({map}, {table}{others})\n");
            return Ok((code, HashMap::from([("map".to_string(), var.to_string())]), Need::Nothing));
        }
        _ => {}
    }
    if let Some(py) = mapped().find(|p| p.op == n.op) {
        let mut args: Vec<String> = Vec::new();
        let mut given: Vec<&str> = Vec::new();
        let mut skipped: Vec<String> = Vec::new();
        let mut receiver: Option<String> = None;
        // a neutral landscape's size first: its `like`'s, else the settings', else 256
        if py.kind == Kind::Grid {
            let like = value_of(n, "like", sc)?;
            for (ours, theirs, dim) in [("columns", "ncol", "x"), ("rows", "nrow", "y")] {
                let v = match &like {
                    Some(l) => format!("{l}.sizes[\"{dim}\"]"),
                    None => value_of(n, ours, sc)?.unwrap_or_else(|| "256".into()),
                };
                args.push(format!("{theirs}={v}"));
                given.push(theirs);
            }
        }
        for (ours, theirs) in py.args {
            if !theirs.is_empty() && given.contains(theirs) {
                continue;
            }
            let Some(mut v) = value_of(n, ours, sc)? else { continue };
            if py.kind == Kind::Habitat && *ours == "map" {
                v = match value_of(n, "foreground", sc)? {
                    Some(fg) => format!("tf.reclassify({v}, foreground={fg})"),
                    // coded as GuidosToolbox's (0 missing, 1 background, 2 foreground): as bytes
                    None => format!("{v}.fillna(0).astype(\"uint8\")"),
                };
            }
            if n.op == "raster.write" && *ours == "type" {
                v = text(dtype(n.params.get("type").and_then(Value::as_str).unwrap_or("")));
            }
            if n.op == "raster.read"
                && *ours == "path"
                && let Some(b) = n.params.get("band")
            {
                match b.as_u64().or_else(|| b.as_str().and_then(|s| s.parse().ok())) {
                    Some(k) => v = format!("{v}, band={}", k + 1),
                    None => skipped.push(format!("band = {} (by name)", literal(b))),
                }
            }
            if py.kind == Kind::Method && theirs.is_empty() {
                receiver = Some(v);
                continue;
            }
            args.push(if theirs.is_empty() { v } else { format!("{theirs}={v}") });
            given.push(theirs);
        }
        for (k, v) in py.defaults {
            if !given.contains(k) {
                args.push(format!("{k}={v}"));
            }
        }
        // the settings not passed
        let known: Vec<&str> = py.args.iter().map(|(a, _)| *a).chain(["foreground", "like", "band"]).collect();
        for (k, v) in &n.params {
            let drawn = py.kind == Kind::Grid && (k == "crs" || GRID.iter().any(|(g, _)| g == k));
            if !known.contains(&k.as_str()) && !drawn {
                skipped.push(format!("{k} = {}", literal(v)));
            }
        }
        for k in n.inputs.keys().filter(|k| !known.contains(&k.as_str())) {
            skipped.push(format!("the input {k}"));
        }
        let mut code = String::new();
        for s in &skipped {
            code.push_str(&format!("# (not passed: {s})\n"));
        }
        if py.kind == Kind::Method {
            let recv = receiver.ok_or("its object is not connected")?;
            let name = py.call.rsplit('.').next().unwrap_or(py.call);
            code.push_str(&format!("{var} = {recv}.{name}({})\n", args.join(", ")));
        } else {
            code.push_str(&format!("{var} = {}({})\n", py.call, args.join(", ")));
        }
        // a drawn landscape's places and coordinate system (the library's models have none): `like`'s, else the setting's
        if py.kind == Kind::Grid {
            if let Some(like) = value_of(n, "like", sc)? {
                code.push_str(&format!(
                    "{var} = {var}.assign_coords(x={like}.x, y={like}.y)\nif {like}.rio.crs is not None:\n    {var} = {var}.rio.write_crs({like}.rio.crs)\n"
                ));
            } else if let Some(crs) = setting(n, "crs", sc)?.filter(|c| c != "\"\"") {
                code.push_str(&format!("{var} = {var}.rio.write_crs({crs})\n"));
            }
        }
        let mut outs: HashMap<String, String> = HashMap::new();
        for (port, field) in py.outs {
            outs.insert(port.to_string(), format!("{var}{field}"));
        }
        return Ok((code, outs, Need::Nothing));
    }
    if let Some((_, call)) = BY_NAME.iter().find(|(op, _)| *op == n.op) {
        let mut args = Vec::new();
        for k in n.inputs.keys().chain(n.params.keys()) {
            if let Some(v) = value_of(n, k, sc)? {
                args.push(format!("{k}={v}"));
            }
        }
        let code = format!("{var} = {call}({})  # its arguments by their names\n", args.join(", "));
        let outs = ports.iter().map(|p| (p.clone(), var.to_string())).collect();
        return Ok((code, outs, Need::Nothing));
    }
    Err(if r.sig(&n.op).is_some() {
        "no function of the Python library known for it yet".into()
    } else {
        "an operator unknown".into()
    })
}

/// The settings given among `names`, as `theirs=value` (a name each: ours, theirs).
fn given(n: &Node, names: &[(&str, &str)], sc: &Scope) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (ours, theirs) in names {
        if let Some(v) = setting(n, ours, sc)? {
            out.push(format!("{theirs}={v}"));
        }
    }
    Ok(out)
}

/// A setting's text as it is (a choice: `min_set`, `glm`...).
fn choice<'n>(n: &'n Node, name: &str) -> Option<&'n str> {
    n.params.get(name).and_then(Value::as_str)
}

/// The node's inputs and settings outside `known` refused: a setting the library is not given changes the result.
fn refuse_others(n: &Node, known: &[&str]) -> Result<(), String> {
    for (k, what) in n.inputs.keys().map(|k| (k, "input")).chain(n.params.keys().map(|k| (k, "setting"))) {
        if !known.contains(&k.as_str()) {
            return Err(format!("its {what} {k}: not in the script yet"));
        }
    }
    Ok(())
}

/// The swat.run whose tables are connected to `ports` of the node (the `result=` of the library's maps): `None` when
/// none is, an error when one is not a swat.run's or they come from different runs.
fn swat_result(n: &Node, ports: &[&str], sc: &Scope) -> Result<Option<String>, String> {
    let mut found: Option<String> = None;
    for p in ports {
        let Some(s) = n.inputs.get(*p) else { continue };
        let not_run = || format!("its table {p}: not a table of a swat.run");
        let Source::Ref(x) = s else { return Err(not_run()) };
        let Ref::Port { node, .. } = Ref::parse(x).map_err(|e| e.to_string())? else { return Err(not_run()) };
        let r = sc.made(&node).and_then(|m| m.outs.get("@result")).ok_or_else(not_run)?.clone();
        match &found {
            Some(f) if *f != r => return Err("its tables come from different runs".into()),
            _ => found = Some(r),
        }
    }
    Ok(found)
}

/// The run a map makes itself (no table connected) when it has the years to skip or the C factor to use, which
/// the library's `channel_map` and `reach_discharge` take only in a run of their own: the table at `step`.
fn own_run(n: &Node, project: &str, step: &str, sc: &Scope) -> Result<Option<String>, String> {
    let mut args = vec![project.to_string(), format!("tables={{\"channel_sd\": {}}}", text(step))];
    args.extend(given(n, &[("nyskip", "nyskip"), ("c_factor", "c_factor")], sc)?);
    Ok((args.len() > 2).then(|| format!("tf.hydro.swat.run({})", args.join(", "))))
}

/// The statistics of the weather generator given by station (`{"station": 4}`) are Terraflux's: the library takes a
/// value, twelve or a table of month and station.
fn monthly_by_station(n: &Node) -> Result<(), String> {
    match n.params.get("monthly") {
        Some(Value::Object(m)) if m.values().any(Value::is_object) => {
            Err("its monthly values by station: not in the script yet (a table of month and station there)".into())
        }
        _ => Ok(()),
    }
}

/// A class as Python writes the number (1, not 1.0).
fn class_number(c: f64) -> String {
    if c.fract() == 0.0 && c.abs() < 1e15 { format!("{}", c as i64) } else { format!("{c:?}") }
}

/// The seed of a random step as Terraflux makes it: `seed` (1) plus `step` times 0x9E3779B9, kept to `mask`.
fn step_seed(n: &Node, sc: &Scope, mask: Option<&str>) -> Result<String, String> {
    let int = |x: String| if x.parse::<i64>().is_ok() { x } else { format!("int({x})") };
    let seed = value_of(n, "seed", sc)?.map_or_else(|| "1".to_string(), int);
    let e = match value_of(n, "step", sc)? {
        Some(t) => format!("{seed} + {} * 0x9E3779B9", int(t)),
        None => seed,
    };
    Ok(match mask {
        Some(m) if e.parse::<u32>().is_err() => format!("({e}) & {m}"),
        _ => e,
    })
}

/// The operators translated by code of their own, not one call with the arguments mapped: stacks and tables
/// written in the model, the species distribution models (the library's prepare, fit and predict), the landscape
/// metrics, a prioritization (prioritizr's problem, as the library builds it), Zonation, weights of evidence's
/// probability, the logistic regressions (fitted, predicted, given), Dinamica's cost maps, destinations, pathways,
/// roads and continuous patcher (the seed of a step as Terraflux makes it), a demand given as a table; the
/// allocation of the land change models, which the library runs only as a whole model, said so.
fn special(n: &Node, var: &str, sc: &Scope) -> Result<Option<Code>, String> {
    let v = |k: &str| value_of(n, k, sc);
    let need =
        |k: &str, what: &str| -> Result<String, String> { v(k)?.ok_or_else(|| format!("{what} is not connected")) };
    let one = |port: &str| HashMap::from([(port.to_string(), var.to_string())]);
    // the settings and inputs given but not passed, as comments
    let unpassed = |names: &[&str]| -> String {
        names
            .iter()
            .filter_map(|k| match (n.inputs.get(*k), n.params.get(*k)) {
                (Some(_), _) => Some(format!("# (not passed: the input {k})\n")),
                (None, Some(x)) => Some(format!("# (not passed: {k} = {})\n", literal(x))),
                _ => None,
            })
            .collect()
    };
    let code = match n.op.as_str() {
        "stack.of" => {
            let mut entries = Vec::new();
            for k in n.inputs.keys() {
                entries.push(format!("{}: {}", text(k), v(k)?.unwrap_or_else(|| "None".into())));
            }
            (format!("{var} = _stack({{{}}})\n", entries.join(", ")), one("stack"), Need::Flow)
        }
        "table.of" => {
            let columns = setting(n, "columns", sc)?.unwrap_or_else(|| "[]".into());
            let rows = setting(n, "rows", sc)?.unwrap_or_else(|| "[]".into());
            (format!("{var} = _table({columns}, {rows})\n"), one("table"), Need::Flow)
        }
        "sdm.prepare" => {
            let occ = need("occurrences", "its occurrences")?;
            let env = need("env", "its predictors (env)")?;
            let mut args = vec![occ, env.clone()];
            args.extend(given(
                n,
                &[
                    ("species", "species"),
                    ("clean", "clean"),
                    ("one_per_cell", "one_per_cell"),
                    ("thin", "thin"),
                    ("predictors", "predictors"),
                    ("background", "background"),
                    ("folds", "folds"),
                    ("seed", "seed"),
                    ("x", "x"),
                    ("y", "y"),
                ],
                sc,
            )?);
            // the accessible area: polygons given, else its setting
            match n.inputs.get("area") {
                Some(_) => args.push(format!("area={}", need("area", "its area")?)),
                None => args.extend(given(n, &[("area", "area")], sc)?),
            }
            let mut code = String::new();
            for k in ["regions", "within"] {
                if n.inputs.contains_key(k) {
                    code.push_str(&format!("# (not passed: the input {k})\n"));
                }
            }
            if n.inputs.contains_key("background") {
                code.push_str("# (not passed: the input background; its points drawn by tf.sdm.background instead)\n");
            }
            code.push_str(&format!("{var} = tf.sdm.prepare({})\n", args.join(", ")));
            let outs = HashMap::from([
                ("records".to_string(), var.to_string()),
                ("env".to_string(), format!("{env}.sel(band={var}.predictors)")),
                ("area".to_string(), format!("{var}.area")),
                ("report".to_string(), format!("{var}.report")),
                ("settings".to_string(), format!("{var}.settings")),
            ]);
            (code, outs, Need::Nothing)
        }
        "sdm.fit" => {
            let records = need("records", "its records")?;
            let model = choice(n, "model").unwrap_or("maxnet");
            let mut code = unpassed(&["predictors", "presence", "fold", "weights"]);
            let estimator = match model {
                "maxnet" => format!(
                    "tf.sdm.MaxNet({})",
                    given(
                        n,
                        &[
                            ("classes", "classes"),
                            ("regmult", "regmult"),
                            ("add_samples_to_background", "add_samples_to_background"),
                            ("type", "type"),
                            ("clamp", "clamp"),
                            ("categorical", "categorical"),
                        ],
                        sc
                    )?
                    .join(", ")
                ),
                "glm" => {
                    code.push_str("from sklearn.linear_model import LogisticRegression\n");
                    let mut a = given(n, &[("C", "C")], sc)?;
                    a.push("max_iter=1000".into());
                    let glm = format!("LogisticRegression({})", a.join(", "));
                    if n.params.get("standardize").and_then(Value::as_bool) == Some(false) {
                        glm
                    } else {
                        code.push_str("from sklearn.pipeline import make_pipeline\n");
                        code.push_str("from sklearn.preprocessing import StandardScaler\n");
                        format!("make_pipeline(StandardScaler(), {glm})")
                    }
                }
                "random_forest" => {
                    code.push_str("from sklearn.ensemble import RandomForestClassifier\n");
                    let mut a = given(
                        n,
                        &[
                            ("n_estimators", "n_estimators"),
                            ("min_samples_leaf", "min_samples_leaf"),
                            ("min_samples_split", "min_samples_split"),
                            ("max_depth", "max_depth"),
                            ("bootstrap", "bootstrap"),
                        ],
                        sc,
                    )?;
                    match choice(n, "max_features") {
                        Some("all") => a.push("max_features=None".into()),
                        _ => a.extend(given(n, &[("max_features", "max_features")], sc)?),
                    }
                    let seed = setting(n, "random_state", sc)?.unwrap_or_else(|| "1".into());
                    a.push(format!("random_state={seed}"));
                    format!("RandomForestClassifier({})", a.join(", "))
                }
                other => return Err(format!("the model {other:?}: not in the script yet")),
            };
            let cv = given(n, &[("cv", "cv")], sc)?.into_iter().map(|c| format!(", {c}")).collect::<String>();
            code.push_str(&format!("{var} = tf.sdm.fit({records}, {{{}: {estimator}}}{cv})\n", text(model)));
            let outs = HashMap::from([
                ("model".to_string(), var.to_string()),
                ("metrics".to_string(), format!("{var}.metrics")),
                ("summary".to_string(), format!("{var}.summary")),
                ("threshold".to_string(), format!("{var}.thresholds")),
                ("predictions".to_string(), format!("{var}.predictions")),
            ]);
            (code, outs, Need::Nothing)
        }
        "sdm.maxnet_predict" if models::kind_of(n, "model", sc).as_deref() == Some("sdm.maxnet") => {
            sdm::maxnet_predict(n, var, sc)?
        }
        "sdm.maxnet_predict" => {
            let model = need("model", "its model")?;
            let env = need("env", "its predictors (env)")?;
            let mut code = unpassed(&["type"]);
            let clamp = given(n, &[("clamp", "clamp")], sc)?.into_iter().map(|c| format!(", {c}")).collect::<String>();
            code.push_str(&format!(
                "{var} = tf.sdm.predict({model}, {env}, ensemble=None, sd=False{clamp}).isel(band=0, drop=True)\n"
            ));
            (code, one("prediction"), Need::Nothing)
        }
        "metrics.class" | "metrics.landscape" | "metrics.patch" => {
            let map = need("map", "its map")?;
            let level = &n.op["metrics.".len()..];
            let mut args = vec![map, format!("level={}", text(level))];
            for (k, x) in &n.params {
                match k.as_str() {
                    "show" | "patches_path" => {}
                    "metrics" => args.push(format!("metric={}", setting(n, k, sc)?.unwrap_or_else(|| literal(x)))),
                    // (the library's types end in " metric": "diversity metric")
                    "type" if x.as_str().is_some_and(|t| !t.ends_with(" metric")) => {
                        args.push(format!("type={}", text(&format!("{} metric", x.as_str().unwrap_or("")))))
                    }
                    _ => args.push(format!("{k}={}", setting(n, k, sc)?.unwrap_or_else(|| literal(x)))),
                }
            }
            let code = format!("{var} = tf.landscape_metrics({})\n", args.join(", "));
            (code, one("table"), Need::Nothing)
        }
        "woe.probability" => {
            let model = need("model", "its model")?;
            let landscape = need("landscape", "its landscape")?;
            let drivers = need("drivers", "its drivers")?;
            (format!("{var} = {model}.probability({landscape}, {drivers})\n"), one("probability"), Need::Nothing)
        }
        "prioritize.zonation" => {
            let features = need("features", "its features")?;
            let mut args = vec![features];
            let mut skipped = Vec::new();
            for k in n.inputs.keys().chain(n.params.keys()).filter(|k| *k != "features") {
                if ZONATION.contains(&k.as_str()) {
                    args.push(format!("{k}={}", v(k)?.unwrap_or_else(|| "None".into())));
                } else {
                    skipped.push(k.as_str());
                }
            }
            let mut code = unpassed(&skipped);
            code.push_str(&format!("{var} = tf.prioritize.zonation({})\n", args.join(", ")));
            let outs = HashMap::from([
                ("rank".to_string(), format!("{var}.rank")),
                ("curves".to_string(), format!("{var}.summary_curves")),
                ("features".to_string(), format!("{var}.features")),
                ("auc".to_string(), format!("{var}.auc")),
                ("iterations".to_string(), format!("{var}.iterations")),
            ]);
            (code, outs, Need::Nothing)
        }
        "prioritize.optimize" => {
            for k in n.inputs.keys() {
                const INPUTS: &[&str] = &[
                    "features",
                    "cost",
                    "zone_costs",
                    "locked_in",
                    "locked_out",
                    "connectivity_data",
                    "asym_connectivity_data",
                    "corridor_terminals",
                    "corridor_resistance",
                ];
                if !INPUTS.contains(&k.as_str()) {
                    return Err(format!("its input {k}: not in the script yet"));
                }
            }
            const KNOWN: &[&str] = &[
                "objective",
                "budget",
                "relative_targets",
                "absolute_targets",
                "feature_weights",
                "boundary_penalty",
                "edge_factor",
                "connectivity_penalty",
                "asym_connectivity_penalty",
                "neighbors",
                "clamp",
                "contiguity",
                "decisions",
                "portfolio",
                "number_solutions",
                "pool_gap",
                "remove_duplicates",
                "seed",
                "solver",
                "gap",
                "time_limit",
                "threads",
                "contribution",
                "mandatory_allocation",
                "corridor_penalty",
                "num_reps",
                "num_iters",
                "start_temp",
                "cool_fac",
                "num_temp",
                "spf",
                "itimp_type",
            ];
            let other: Vec<&str> = n.params.keys().map(String::as_str).filter(|k| !KNOWN.contains(k)).collect();
            if !other.is_empty() {
                return Err(format!("its settings {}: not in the script yet", other.join(", ")));
            }
            // management zones: a cost a zone (a layer each, named by it), the features' contribution in each
            let zoned = n.inputs.contains_key("zone_costs");
            let cost = if zoned { need("zone_costs", "its zones' costs")? } else { need("cost", "its cost")? };
            let features = need("features", "its features")?;
            let contribution = match setting(n, "contribution", sc)? {
                Some(c) if zoned => format!(", contribution={c}"),
                Some(_) => return Err("contribution without zone_costs".into()),
                None => String::new(),
            };
            let mut chain = vec![format!("tf.prioritize.problem({cost}, {features}{contribution})")];
            let objective = choice(n, "objective").unwrap_or("min_set");
            match OBJECTIVES.iter().find(|(o, _)| *o == objective) {
                Some((o, false)) => chain.push(format!(".add_{o}_objective()")),
                Some((o, true)) => {
                    let budget = setting(n, "budget", sc)?.ok_or_else(|| format!("{o} needs a budget"))?;
                    chain.push(format!(".add_{o}_objective({budget})"));
                }
                None => return Err(format!("the objective {objective:?}: not in the script yet")),
            }
            for (k, method) in [
                ("relative_targets", "add_relative_targets"),
                ("absolute_targets", "add_absolute_targets"),
                ("feature_weights", "add_feature_weights"),
            ] {
                if let Some(x) = setting(n, k, sc)? {
                    chain.push(format!(".{method}({x})"));
                }
            }
            if let Some(p) = setting(n, "boundary_penalty", sc)? {
                let e = given(n, &[("edge_factor", "edge_factor")], sc)?.into_iter().map(|e| format!(", {e}"));
                chain.push(format!(".add_boundary_penalties({p}{})", e.collect::<String>()));
            }
            // the connectivity of pairs of units (a table i, j, x of every cell) as the library's units x units matrix
            let mut pairs = false;
            for (k, data, method) in [
                ("connectivity_penalty", "connectivity_data", "add_connectivity_penalties"),
                ("asym_connectivity_penalty", "asym_connectivity_data", "add_asym_connectivity_penalties"),
            ] {
                if let Some(p) = setting(n, k, sc)? {
                    let t = v(data)?.ok_or_else(|| format!("{k} needs {data}"))?;
                    chain.push(format!(".{method}({p}, _unit_pairs({t}, {cost}.size))"));
                    pairs = true;
                }
            }
            if let Some(k) = setting(n, "neighbors", sc)? {
                let c = given(n, &[("clamp", "clamp")], sc)?.into_iter().map(|e| format!(", {e}"));
                chain.push(format!(".add_neighbor_constraints({k}{})", c.collect::<String>()));
            }
            if n.params.get("contiguity").and_then(Value::as_bool) == Some(true) {
                chain.push(".add_contiguity_constraints()".into());
            }
            // corridors: a layer of terminals per network (the library's list of rasters), the resistance a map
            if let Some(t) = v("corridor_terminals")? {
                if zoned {
                    return Err("corridors with zones: not in the script yet".into());
                }
                let mut args = vec![format!("[{t}.isel(band=k) for k in range({t}.sizes[\"band\"])]")];
                if let Some(r) = v("corridor_resistance")? {
                    args.push(format!("resistance={r}"));
                }
                args.extend(given(n, &[("corridor_penalty", "penalty")], sc)?);
                chain.push(format!(".add_corridor_constraints({})", args.join(", ")));
            } else if n.inputs.contains_key("corridor_resistance") || n.params.contains_key("corridor_penalty") {
                return Err("corridor_resistance and corridor_penalty need corridor_terminals".into());
            }
            for (k, method) in
                [("locked_in", "add_locked_in_constraints"), ("locked_out", "add_locked_out_constraints")]
            {
                if let Some(x) = v(k)? {
                    chain.push(format!(".{method}({x})"));
                }
            }
            if n.params.get("mandatory_allocation").and_then(Value::as_bool) == Some(true) {
                chain.push(".add_mandatory_allocation_constraints()".into());
            }
            match choice(n, "decisions").unwrap_or("binary") {
                "binary" => chain.push(".add_binary_decisions()".into()),
                "proportion" => chain.push(".add_proportion_decisions()".into()),
                d => return Err(format!("the decisions {d:?}: not in the script yet")),
            }
            if let Some(p) = choice(n, "portfolio") {
                let names: &[(&str, &str)] = match p {
                    "gap" => &[("number_solutions", "number_solutions"), ("pool_gap", "pool_gap")],
                    "cuts" | "top" => &[("number_solutions", "number_solutions")],
                    "shuffle" => &[
                        ("number_solutions", "number_solutions"),
                        ("remove_duplicates", "remove_duplicates"),
                        ("seed", "seed"),
                    ],
                    p => return Err(format!("the portfolio {p:?}: not in the script yet")),
                };
                chain.push(format!(".add_{p}_portfolio({})", given(n, names, sc)?.join(", ")));
            }
            let solver = choice(n, "solver").unwrap_or("highs");
            // (Marxan's annealing has no gap, but its own settings)
            let mut s = if solver == "anneal" {
                let names = [
                    "num_reps",
                    "num_iters",
                    "start_temp",
                    "cool_fac",
                    "num_temp",
                    "spf",
                    "itimp_type",
                    "time_limit",
                    "seed",
                ];
                given(n, &names.map(|k| (k, k)), sc)?
            } else {
                given(n, &[("gap", "gap"), ("time_limit", "time_limit")], sc)?
            };
            if solver == "gurobi" {
                s.extend(given(n, &[("threads", "n_threads")], sc)?);
            }
            if !s.is_empty() || solver != "highs" {
                chain.push(format!(".add_{solver}_solver({})", s.join(", ")));
            }
            chain.push(".solve()".into());
            let code = format!("{var} = (\n    {}\n)\n", chain.join("\n    "));
            // the solution as a map (`selection`; `values` is one per unit); a portfolio's first, all and how often
            let outs = if zoned {
                if n.params.contains_key("portfolio") {
                    return Err("a portfolio of zones: not in the script yet".into());
                }
                // the zone of every unit (1.., 0 none), and the share of each zone
                HashMap::from([
                    ("solution".to_string(), format!("{var}.zones")),
                    ("allocation".to_string(), format!("{var}.selection.rename(zone=\"band\")")),
                    ("coverage".to_string(), format!("{var}.coverage")),
                ])
            } else if n.params.contains_key("portfolio") {
                HashMap::from([
                    ("solution".to_string(), format!("{var}[0].selection")),
                    ("solutions".to_string(), format!("{var}.selection")),
                    ("frequency".to_string(), format!("{var}.frequency")),
                    ("coverage".to_string(), format!("{var}[0].coverage")),
                ])
            } else {
                HashMap::from([
                    ("solution".to_string(), format!("{var}.selection")),
                    ("coverage".to_string(), format!("{var}.coverage")),
                ])
            };
            (code, outs, if pairs { Need::Flow } else { Need::Nothing })
        }
        "swat.load" => {
            refuse_others(n, &["path"])?;
            let p = v("path")?.ok_or("choose the TxtInOut folder (path)")?;
            (format!("{var} = tf.hydro.swat.load_txtinout({p})\n"), one("project"), Need::Nothing)
        }
        "swat.set" => {
            refuse_others(n, &["project", "parameter", "change", "value", "first_layer", "last_layer", "objects"])?;
            let project = need("project", "its project")?;
            let mut args = vec![project];
            args.extend(given(
                n,
                &[
                    ("parameter", "parameter"),
                    ("change", "change"),
                    ("value", "value"),
                    ("first_layer", "first_layer"),
                    ("last_layer", "last_layer"),
                    ("objects", "objects"),
                ],
                sc,
            )?);
            (format!("{var} = _swat_set({})\n", args.join(", ")), one("project"), Need::Swat)
        }
        "swat.run" => {
            refuse_others(n, &["project", "path", "step", "tables", "nyskip", "c_factor"])?;
            let project = match (n.inputs.contains_key("project"), v("path")?) {
                (true, Some(_)) => return Err("a project and a path, not both".into()),
                (true, None) => need("project", "its project")?,
                (false, Some(p)) => format!("tf.hydro.swat.load_txtinout({p})"),
                (false, None) => return Err("neither a project nor a path".into()),
            };
            let step = setting(n, "step", sc)?.unwrap_or_else(|| text("year"));
            let chosen: Vec<&str> = match n.params.get("tables") {
                None => terraflux_ops::swat_tables::TABLES.iter().map(|t| t.name).collect(),
                Some(Value::Array(a)) if a.iter().all(Value::is_string) => a.iter().filter_map(Value::as_str).collect(),
                Some(_) => return Err("its tables: not a list of names".into()),
            };
            // the tables chosen at the step, the others off (print.prt's rows)
            let print: Vec<String> = terraflux_ops::swat_tables::TABLES
                .iter()
                .map(|t| {
                    format!(
                        "{}: {}",
                        text(t.name),
                        if chosen.contains(&t.name) { format!("[{step}]") } else { "[]".into() }
                    )
                })
                .collect();
            let mut args = vec![project, format!("tables={{{}}}", print.join(", "))];
            args.extend(given(n, &[("nyskip", "nyskip"), ("c_factor", "c_factor")], sc)?);
            let code = format!("{var} = tf.hydro.swat.run({})\n", args.join(", "));
            let mut outs = HashMap::from([
                ("weather".to_string(), format!("_swat_weather({var})")),
                ("@result".to_string(), var.to_string()),
            ]);
            for t in &terraflux_ops::swat_tables::TABLES {
                outs.insert(t.name.to_string(), format!("_swat_table({var}, {}, {step})", text(t.name)));
            }
            (code, outs, Need::Swat)
        }
        "swat.watershed" => {
            refuse_others(
                n,
                &[
                    "dem",
                    "landuse",
                    "soils",
                    "landuse_lookup",
                    "soil_lookup",
                    "soil_table",
                    "outlets",
                    "stream_threshold",
                    "snap",
                    "slope_bands",
                    "hru_method",
                    "thresholds",
                    "min_area",
                    "area_in_ha",
                    "exempt",
                ],
            )?;
            let mut args = vec![need("dem", "its dem")?, need("landuse", "its landuse")?, need("soils", "its soils")?];
            for k in ["landuse_lookup", "soil_lookup", "soil_table"] {
                args.push(format!("{k}={}", need(k, &format!("its {k}"))?));
            }
            if n.inputs.contains_key("outlets") {
                args.push(format!("outlets={}", need("outlets", "its outlets")?));
            }
            args.extend(given(
                n,
                &[
                    ("stream_threshold", "stream_threshold"),
                    ("snap", "snap"),
                    ("slope_bands", "slope_bands"),
                    ("hru_method", "hru_method"),
                    ("thresholds", "thresholds"),
                    ("min_area", "min_area"),
                    ("area_in_ha", "area_in_ha"),
                    ("exempt", "exempt"),
                ],
                sc,
            )?);
            let outs = HashMap::from([
                ("watershed".to_string(), var.to_string()),
                ("subbasins".to_string(), format!("{var}.subbasins")),
                ("channels".to_string(), format!("{var}.channels")),
                ("hrus".to_string(), format!("{var}.hrus")),
                ("table".to_string(), format!("{var}.tables[\"gis_hrus\"]")),
            ]);
            (format!("{var} = tf.hydro.swat.watershed({})\n", args.join(", ")), outs, Need::Nothing)
        }
        "swat.wgn" => {
            refuse_others(n, &["pcp", "tmax", "tmin", "slr", "hmd", "wnd", "dewpoint", "monthly"])?;
            let mut args = Vec::new();
            for k in ["pcp", "tmax", "tmin"] {
                args.push(format!("_swat_series({})", need(k, &format!("its {k}"))?));
            }
            for k in ["slr", "hmd", "wnd", "dewpoint"] {
                if n.inputs.contains_key(k) {
                    args.push(format!("{k}=_swat_series({})", need(k, &format!("its {k}"))?));
                }
            }
            args.extend(given(n, &[("monthly", "monthly")], sc)?);
            monthly_by_station(n)?;
            let code = format!("{var} = tf.hydro.swat.wgn_from_series({})\n", args.join(", "));
            (code, HashMap::from([("wgn".to_string(), format!("_swat_wgn_table({var})"))]), Need::Swat)
        }
        "swat.from_tables" => {
            refuse_others(
                n,
                &[
                    "watershed",
                    "stations",
                    "pcp",
                    "tmax",
                    "tmin",
                    "slr",
                    "hmd",
                    "wnd",
                    "wgn",
                    "start",
                    "end",
                    "codes",
                    "name",
                    "monthly",
                ],
            )?;
            let mut weather = vec![format!("_swat_stations({})", need("stations", "its stations")?)];
            for k in ["pcp", "tmax", "tmin"] {
                weather.push(format!("{k}=_swat_series({})", need(k, &format!("its {k}"))?));
            }
            for k in ["slr", "hmd", "wnd"] {
                if n.inputs.contains_key(k) {
                    weather.push(format!("{k}=_swat_series({})", need(k, &format!("its {k}"))?));
                }
            }
            if n.inputs.contains_key("wgn") {
                // (the statistics of swat.wgn as it made them, not as a table and back)
                let w = need("wgn", "its wgn")?;
                let w = match w.strip_prefix("_swat_wgn_table(").and_then(|x| x.strip_suffix(')')) {
                    Some(made) => made.to_string(),
                    None => format!("_swat_wgn({w})"),
                };
                weather.push(format!("wgn={w}"));
            }
            weather.extend(given(n, &[("monthly", "monthly")], sc)?);
            monthly_by_station(n)?;
            let watershed = need("watershed", "its watershed")?;
            let mut args = vec![watershed.clone(), format!("tf.hydro.swat.climate({})", weather.join(", "))];
            args.extend(given(n, &[("start", "start"), ("end", "end"), ("codes", "codes"), ("name", "name")], sc)?);
            // the project keeps its division for the maps of the results, as the library's from_rasters sets it
            let code =
                format!("{var} = tf.hydro.swat.from_tables({})\n{var}.watershed = {watershed}\n", args.join(", "));
            (code, one("project"), Need::Swat)
        }
        "swat.hru_map" => {
            refuse_others(
                n,
                &["project", "values", "hru_wb", "hru_nb", "hru_ls", "hru_pw", "variable", "how", "nyskip", "c_factor"],
            )?;
            let mut project = need("project", "its project")?;
            let variable = match (n.inputs.contains_key("values"), setting(n, "variable", sc)?) {
                (true, _) => format!("_swat_values({})", need("values", "its values")?),
                (false, Some(x)) => x,
                (false, None) => return Err("neither a variable nor values".into()),
            };
            let result = swat_result(n, &["hru_wb", "hru_nb", "hru_ls", "hru_pw"], sc)?;
            let mut args = vec![variable];
            args.extend(given(n, &[("how", "how")], sc)?);
            match result {
                Some(r) => args.push(format!("result={r}")),
                None => {
                    if let Some(y) = setting(n, "nyskip", sc)? {
                        project = format!("_swat_nyskip({project}, {y})");
                    }
                    args.extend(given(n, &[("c_factor", "c_factor")], sc)?);
                }
            }
            let helper = project.starts_with("_swat_") || args[0].starts_with("_swat_");
            let code = format!("{var} = tf.hydro.swat.hru_map({project}, {})\n", args.join(", "));
            (code, one("map"), if helper { Need::Swat } else { Need::Nothing })
        }
        "swat.channel_map" => {
            refuse_others(n, &["project", "values", "channel_sd", "column", "how", "nyskip", "c_factor"])?;
            let project = need("project", "its project")?;
            let values = match (n.inputs.contains_key("values"), setting(n, "column", sc)?) {
                (true, _) => format!("_swat_values({})", need("values", "its values")?),
                (false, Some(c)) => c,
                (false, None) => text("flo_out"),
            };
            let how = setting(n, "how", sc)?;
            let mut args = vec![project, values];
            args.extend(how.iter().map(|h| format!("how={h}")));
            let annual = choice(n, "how") == Some("annual");
            match swat_result(n, &["channel_sd"], sc)? {
                Some(r) => args.push(format!("result={r}")),
                None => {
                    if let Some(r) = own_run(n, &args[0], if annual { "aa" } else { "day" }, sc)? {
                        args.push(format!("result={r}"));
                    }
                }
            }
            let helper = args[1].starts_with("_swat_");
            let code = format!("{var} = tf.hydro.swat.channel_map({})\n", args.join(", "));
            (code, one("map"), if helper { Need::Swat } else { Need::Nothing })
        }
        "swat.reach_discharge" => {
            refuse_others(n, &["project", "channel_sd", "nyskip", "c_factor"])?;
            let result = match swat_result(n, &["channel_sd"], sc)? {
                Some(r) => Some(r),
                None => {
                    let project = need("project", "its project")?;
                    own_run(n, &project, "day", sc)?
                }
            };
            let project = v("project")?.unwrap_or_else(|| "None".into());
            let mut args = vec![project];
            args.extend(result.map(|r| format!("result={r}")));
            let code = format!("{var} = tf.hydro.swat.reach_discharge({})\n", args.join(", "));
            (code, HashMap::from([("table".to_string(), format!("_swat_discharge({var})"))]), Need::Swat)
        }
        "glm.fit" => {
            refuse_others(n, &["landscape", "drivers", "formulas", "maxit", "epsilon"])?;
            let landscape = need("landscape", "its landscape")?;
            let drivers = need("drivers", "its drivers")?;
            // Terraflux fits the classes in their order, the library in the formulas'
            let mut args = Vec::new();
            match n.params.get("formulas") {
                None | Some(Value::Null) => {}
                Some(f) => match (terraflux_graph::setting_ref(f), f.as_object()) {
                    (Some(x), _) => {
                        let x = reference(x, sc)?;
                        args.push(format!("dict(sorted({x}.items(), key=lambda kv: float(kv[0])))"));
                    }
                    (None, Some(o)) => {
                        let mut classes = Vec::new();
                        for (k, d) in o {
                            let c = k.trim().parse::<f64>().map_err(|_| format!("formulas: {k:?} is not a class"))?;
                            classes.push((c, d));
                        }
                        classes.sort_by(|a, b| a.0.total_cmp(&b.0));
                        let entries: Vec<String> =
                            classes.iter().map(|(c, d)| format!("{}: {}", class_number(*c), literal(d))).collect();
                        args.push(format!("{{{}}}", entries.join(", ")));
                    }
                    (None, None) => return Err(format!("formulas {}: not a table of classes", literal(f))),
                },
            }
            args.extend(given(n, &[("maxit", "maxit"), ("epsilon", "epsilon")], sc)?);
            let code =
                format!("{var} = tf.simulate.LogisticRegression({}).fit({landscape}, {drivers})\n", args.join(", "));
            (code, one("model"), Need::Nothing)
        }
        "glm.predict" => {
            refuse_others(n, &["model", "drivers", "landscape"])?;
            let model = need("model", "its model")?;
            let drivers = need("drivers", "its drivers")?;
            let landscape = v("landscape")?.map(|l| format!(", landscape={l}")).unwrap_or_default();
            (format!("{var} = _by_class({model}.predict({drivers}{landscape}))\n"), one("suitability"), Need::Flow)
        }
        "glm.coefficients" => {
            refuse_others(n, &["fits"])?;
            let fits = n.params.get("fits").and_then(Value::as_array).ok_or("its fits are not written in the model")?;
            let mut classes = Vec::new();
            let mut seen = Vec::new();
            for f in fits {
                let class = f.get("class").and_then(Value::as_f64).ok_or("a fit without its class")?;
                let what = format!("class {}", class_number(class));
                let list = |k: &str| f.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
                let drivers: Vec<String> =
                    list("drivers").iter().filter_map(|d| d.as_str().map(String::from)).collect();
                let coefficients: Vec<f64> = list("coefficients").iter().filter_map(Value::as_f64).collect();
                let pivot: Vec<i64> = list("pivot").iter().filter_map(Value::as_i64).collect();
                let p = drivers.len() + 1;
                // the library's from_coefficients makes every driver count (pivot 1, 2..., full rank)
                if coefficients.len() != p
                    || pivot != (1..=p as i64).collect::<Vec<_>>()
                    || f.get("rank").and_then(Value::as_i64) != Some(p as i64)
                {
                    return Err(format!(
                        "{what}: an aliased driver or a pivot of its own (the Python library's \
                         LogisticRegression.from_coefficients takes models of full rank)"
                    ));
                }
                let mut names = drivers.clone();
                names.sort_unstable();
                names.dedup();
                if names.len() != drivers.len() || seen.contains(&class.to_bits()) {
                    return Err(format!("{what}: a driver or the class twice"));
                }
                seen.push(class.to_bits());
                let terms: Vec<String> = std::iter::once("\"(Intercept)\"".to_string())
                    .chain(drivers.iter().map(|d| text(d)))
                    .zip(&coefficients)
                    .map(|(t, b)| format!("{t}: {}", literal(&Value::from(*b))))
                    .collect();
                classes.push(format!("{}: {{{}}}", class_number(class), terms.join(", ")));
            }
            let code = format!(
                "{var} = tf.simulate.LogisticRegression.from_coefficients({{\n    {},\n}})\n",
                classes.join(",\n    ")
            );
            (code, one("model"), Need::Nothing)
        }
        "dinamica.cost_map" => {
            refuse_others(n, &["sources", "friction", "diagonal", "relative"])?;
            let mut args = vec![need("sources", "its sources")?, need("friction", "its friction")?];
            args.extend(given(n, &[("diagonal", "diagonal"), ("relative", "relative")], sc)?);
            let code = format!("{var} = tf.simulate.friction_cost({}, directions=True)\n", args.join(", "));
            let outs = HashMap::from([
                ("cost".to_string(), format!("{var}[0]")),
                ("direction".to_string(), format!("{var}[1]")),
            ]);
            (code, outs, Need::Nothing)
        }
        "dinamica.destinations" => {
            const SETTINGS: &[(&str, &str)] =
                &[("per_quadrant", "per_quadrant"), ("min_distance", "min_distance"), ("max_attempts", "max_attempts")];
            refuse_others(
                n,
                &["attraction", "seed", "step", "quadrants", "per_quadrant", "min_distance", "max_attempts"],
            )?;
            let mut args = vec![need("attraction", "its attraction")?];
            args.extend(setting(n, "quadrants", sc)?);
            args.extend(given(n, SETTINGS, sc)?);
            args.push(format!("seed={}", step_seed(n, sc, None)?));
            (format!("{var} = tf.simulate.destinations({})\n", args.join(", ")), one("map"), Need::Nothing)
        }
        "dinamica.pathways" => {
            refuse_others(
                n,
                &["network", "sources", "cost", "directions", "seed", "step", "lottery", "merge", "value"],
            )?;
            let mut args = vec![need("network", "its network")?, need("sources", "its sources")?];
            for k in ["cost", "directions"] {
                if let Some(x) = v(k)? {
                    args.push(format!("{k}={x}"));
                }
            }
            args.extend(given(n, &[("lottery", "lottery"), ("merge", "merge"), ("value", "value")], sc)?);
            args.push(format!("seed={}", step_seed(n, sc, None)?));
            (format!("{var} = tf.simulate.pathways({})\n", args.join(", ")), one("map"), Need::Nothing)
        }
        "dinamica.roads" => {
            const SETTINGS: &[(&str, &str)] = &[
                ("quadrants", "quadrants"),
                ("distance", "distance"),
                ("spacing", "spacing"),
                ("per_quadrant", "per_quadrant"),
                ("max_attempts", "max_attempts"),
                ("lottery", "lottery"),
                ("diagonal", "diagonal"),
                ("relative", "relative"),
            ];
            let mut known = vec!["network", "friction", "attraction", "mask", "step", "seed"];
            known.extend(SETTINGS.iter().map(|(k, _)| *k));
            refuse_others(n, &known)?;
            let network = need("network", "its network")?;
            let mut args = vec![need("friction", "its friction")?, need("attraction", "its attraction")?];
            args.extend(given(n, SETTINGS, sc)?);
            if let Some(m) = v("mask")? {
                args.push(format!("mask={m}"));
            }
            // Terraflux's seed of a step kept to 63 bits, as the library's run gives its steps
            let seed = step_seed(n, sc, Some("0x7FFFFFFFFFFFFFFF"))?;
            let code = format!("{var} = tf.simulate.RoadBuilder({}).step({network}, seed={seed})\n", args.join(", "));
            let outs = HashMap::from([
                ("network".to_string(), var.to_string()),
                ("distance".to_string(), format!("_road_distance({var})")),
            ]);
            (code, outs, Need::Flow)
        }
        "dinamica.continuous_patcher" => {
            const SETTINGS: &[(&str, &str)] = &[
                ("mean", "mean"),
                ("variance", "variance"),
                ("isometry", "isometry"),
                ("unit", "unit"),
                ("prune_factor", "prune_factor"),
                ("window", "window"),
            ];
            let mut known = vec!["stock", "probability", "quota", "step", "seed"];
            known.extend(SETTINGS.iter().map(|(k, _)| *k));
            refuse_others(n, &known)?;
            let stock = need("stock", "its stock")?;
            let probability = need("probability", "its probability")?;
            let quota = need("quota", "its quota")?;
            let seed = step_seed(n, sc, None)?;
            let code = format!(
                "{var} = tf.simulate.ContinuousPatcher({}).allocate({stock}, {probability}, {quota}, seed={seed})\n",
                given(n, SETTINGS, sc)?.join(", ")
            );
            let outs = HashMap::from([
                ("stock".to_string(), format!("{var}.stock")),
                ("probability".to_string(), format!("{var}.probability")),
                ("taken".to_string(), format!("{var}.taken")),
                ("patch".to_string(), format!("{var}.patches")),
                ("info".to_string(), format!("_stock_info({var}, {quota})")),
            ]);
            (code, outs, Need::Flow)
        }
        "demand.table" => {
            refuse_others(n, &["table"])?;
            let table = setting(n, "table", sc)?.ok_or("its table is not given")?;
            let outs =
                HashMap::from([("demand".to_string(), var.to_string()), ("steps".to_string(), format!("{var}.steps"))]);
            (format!("{var} = _demand_table({table})\n"), outs, Need::Flow)
        }
        op @ ("dinamica.step" | "lulcc.step" | "cars.step") => {
            let preset = match op {
                "dinamica.step" => "preset=\"dinamica\"",
                "cars.step" => "preset=\"plus\"",
                _ => "preset=tf.simulate.presets.clue_s",
            };
            return Err(format!(
                "the Python library allocates only within a whole model: tf.simulate.run(t0, t1, drivers, {preset}, \
                 until=...) fits, validates and projects it"
            ));
        }
        _ => return Ok(None),
    };
    Ok(Some(code))
}

/// What the outputs of a helper's call are.
#[derive(Clone, Copy)]
enum Gives {
    /// A table (`table`).
    Table,
    /// Features (`vector`), and their attributes as a table (`table`: the feature and those that are numbers).
    Features,
    /// One output, of this name.
    One(&'static str),
}

/// An operator of tables or of features translated as a call of a helper of the script (python_flow.py), which
/// does what Terraflux does, or of a function of the library (`call` starting with `tf.`: the script needs no
/// helper for it): the node's inputs or settings `first` by position (needed), then those of `named`
/// given, by their names there.
struct Frame {
    op: &'static str,
    call: &'static str,
    first: &'static [&'static str],
    named: &'static [(&'static str, &'static str)],
    gives: Gives,
}

const FRAMES: &[Frame] = &[
    Frame {
        op: "table.aggregate",
        call: "_aggregate",
        first: &["table"],
        named: &[("by", "by"), ("columns", "columns"), ("stats", "stats")],
        gives: Gives::Table,
    },
    Frame {
        op: "table.select",
        call: "_select",
        first: &["table"],
        named: &[("columns", "columns"), ("drop", "drop"), ("rename", "rename")],
        gives: Gives::Table,
    },
    Frame {
        op: "table.sort",
        call: "_sort",
        first: &["table", "by"],
        named: &[("descending", "descending"), ("top", "top")],
        gives: Gives::Table,
    },
    Frame {
        op: "table.join",
        call: "_join",
        first: &["left", "right", "on"],
        named: &[("right_on", "right_on"), ("how", "how"), ("suffix", "suffix")],
        gives: Gives::Table,
    },
    Frame {
        op: "table.pivot",
        call: "_pivot",
        first: &["table", "direction"],
        named: &[
            ("id", "id"),
            ("names", "names"),
            ("values", "values"),
            ("prefix", "prefix"),
            ("fill", "fill"),
            ("columns", "columns"),
            ("names_to", "names_to"),
            ("values_to", "values_to"),
        ],
        gives: Gives::Table,
    },
    Frame {
        op: "vector.extract",
        call: "_extract",
        first: &["map", "vector"],
        named: &[("method", "method"), ("buffer", "buffer"), ("stats", "stats"), ("all_touched", "all_touched")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.buffer",
        call: "tf.vector.buffer",
        first: &["vector", "distance"],
        named: &[("segments", "segments"), ("dissolve", "dissolve")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.clip",
        call: "tf.vector.clip",
        first: &["vector", "mask"],
        named: &[],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.split",
        call: "tf.vector.split",
        first: &["vector", "lines"],
        named: &[],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.dissolve",
        call: "tf.vector.dissolve",
        first: &["vector"],
        named: &[("by", "by")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.select_by_location",
        call: "tf.vector.select",
        first: &["vector", "other"],
        named: &[("predicate", "predicate"), ("distance", "distance"), ("invert", "invert")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.nearest",
        call: "tf.vector.nearest",
        first: &["vector", "other"],
        named: &[
            ("max_distance", "max_distance"),
            ("k", "k"),
            ("suffix", "suffix"),
            ("by", "by"),
            ("other_by", "other_by"),
        ],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.centroid",
        call: "tf.vector.centroid",
        first: &["vector"],
        named: &[("inside", "inside")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.hull",
        call: "tf.vector.hull",
        first: &["vector"],
        named: &[("kind", "kind"), ("ratio", "ratio"), ("allow_holes", "allow_holes"), ("by", "by"), ("dissolve", "dissolve")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.shape",
        call: "tf.vector.shape",
        first: &["vector"],
        named: &[("tolerance", "tolerance"), ("geometry", "geometry")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.simplify",
        call: "tf.vector.simplify",
        first: &["vector", "tolerance"],
        named: &[("preserve_topology", "preserve_topology")],
        gives: Gives::Features,
    },
    Frame { op: "vector.envelope", call: "tf.vector.envelope", first: &["vector"], named: &[], gives: Gives::Features },
    Frame {
        op: "vector.make_valid",
        call: "tf.vector.make_valid",
        first: &["vector"],
        named: &[],
        gives: Gives::Features,
    },
    Frame { op: "vector.explode", call: "tf.vector.explode", first: &["vector"], named: &[], gives: Gives::Features },
    Frame { op: "vector.boundary", call: "tf.vector.boundary", first: &["vector"], named: &[], gives: Gives::Features },
    Frame {
        op: "vector.points_along",
        call: "tf.vector.points_along",
        first: &["vector"],
        named: &[("spacing", "spacing"), ("n", "n"), ("start", "start")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.substring",
        call: "tf.vector.substring",
        first: &["vector", "start", "end"],
        named: &[("normalized", "normalized")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.split_lines",
        call: "tf.vector.split_lines",
        first: &["vector", "length"],
        named: &[],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.locate",
        call: "tf.vector.locate",
        first: &["vector", "lines"],
        named: &[],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.shortest_line",
        call: "tf.vector.shortest_line",
        first: &["vector", "other"],
        named: &[("suffix", "suffix")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.closest_point",
        call: "tf.vector.closest_point",
        first: &["vector", "other"],
        named: &[("max_distance", "max_distance")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.voronoi",
        call: "tf.vector.voronoi",
        first: &["vector"],
        named: &[("clip", "clip"), ("tolerance", "tolerance")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.delaunay",
        call: "tf.vector.delaunay",
        first: &["vector"],
        named: &[("edges", "edges"), ("tolerance", "tolerance")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.cluster",
        call: "tf.vector.cluster",
        first: &["vector", "distance"],
        named: &[("min_points", "min_points"), ("column", "column")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.smooth",
        call: "tf.vector.smooth",
        first: &["vector"],
        named: &[("iterations", "iterations"), ("preserve_ends", "preserve_ends")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.coverage_node",
        call: "tf.vector.coverage_node",
        first: &["vector"],
        named: &[("tolerance", "tolerance")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.coverage_simplify",
        call: "tf.vector.coverage_simplify",
        first: &["vector", "tolerance"],
        named: &[("preserve_boundary", "preserve_boundary")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.coverage_validate",
        call: "tf.vector.coverage_validate",
        first: &["vector"],
        named: &[("gap_width", "gap_width")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.reproject",
        call: "_reproject",
        first: &["vector"],
        named: &[("crs", "crs"), ("like", "like")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.join",
        call: "_join_features",
        first: &["vector", "table"],
        named: &[("on", "on"), ("key", "key")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.spatial_join",
        call: "tf.vector.join",
        first: &["vector", "other"],
        // (the mode is the library's how: attributes is first)
        named: &[
            ("predicate", "predicate"),
            ("mode", "how"),
            ("fields", "fields"),
            ("suffix", "suffix"),
            ("distance", "distance"),
        ],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.overlay",
        call: "tf.vector.overlay",
        first: &["vector", "other"],
        named: &[("how", "how"), ("suffix", "suffix")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.points",
        call: "_points_inside",
        first: &["vector"],
        named: &[("method", "method"), ("n", "n"), ("spacing", "spacing"), ("seed", "seed")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.from_table",
        call: "_points_from",
        first: &["table"],
        named: &[("x", "x"), ("y", "y"), ("crs", "crs")],
        gives: Gives::Features,
    },
    Frame {
        op: "vector.polygonize",
        call: "_polygonize",
        first: &["map"],
        named: &[("neighbours", "neighbours")],
        gives: Gives::Features,
    },
    Frame { op: "vector.geometry", call: "_measures", first: &["vector"], named: &[], gives: Gives::Features },
    Frame {
        op: "vector.distance",
        call: "_distance",
        first: &["vector", "like"],
        named: &[("all_touched", "all_touched")],
        gives: Gives::One("map"),
    },
    Frame {
        op: "vector.grid_zones",
        call: "_squares",
        first: &["map", "size"],
        named: &[],
        gives: Gives::One("zones"),
    },
];

/// A script's text as Python writes it: a script of several lines in triple quotes, as it is; else a string.
fn script_text(s: &str) -> String {
    if s.contains('\n') && !s.contains("\"\"\"") && !s.contains('\\') && !s.trim_end().ends_with('"') {
        format!("\"\"\"\n{}\n\"\"\"", s.trim_end())
    } else {
        text(s)
    }
}

/// The operators of tables (pandas' DataFrames) and of vector features (geopandas' GeoDataFrames): a call of
/// the library's (load_vector, rasterize, zonal_stats) or of a helper written into the script (python_flow.py) that
/// does what Terraflux does; the expressions of the filters and calculators as they are, run by the calculator's
/// helper over the columns. A setting with no counterpart that would change the result is refused.
fn tables_and_features(n: &Node, var: &str, sc: &Scope) -> Result<Option<Code>, String> {
    let v = |k: &str| value_of(n, k, sc);
    let need = |k: &str| -> Result<String, String> {
        v(k)?.ok_or_else(|| {
            if n.params.contains_key(k)
                || !["table", "vector", "map", "left", "right", "other", "mask", "like"].contains(&k)
            {
                format!("its {k} is not given")
            } else {
                format!("its {k} is not connected")
            }
        })
    };
    // the inputs and settings given among `names`, as `theirs=value`
    let named = |names: &[(&str, &str)]| -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for (ours, theirs) in names {
            if let Some(x) = v(ours)? {
                out.push(format!("{theirs}={x}"));
            }
        }
        Ok(out)
    };
    // the settings and inputs given but not among `known`, as comments
    let unpassed = |known: &[&str]| -> String {
        let mut said = String::new();
        for (k, x) in &n.params {
            if !known.contains(&k.as_str()) {
                said.push_str(&format!("# (not passed: {k} = {})\n", literal(x)));
            }
        }
        for k in n.inputs.keys().filter(|k| !known.contains(&k.as_str())) {
            said.push_str(&format!("# (not passed: the input {k})\n"));
        }
        said
    };
    let features = |var: &str| {
        HashMap::from([("vector".to_string(), var.to_string()), ("table".to_string(), format!("_attributes({var})"))])
    };
    let one = |port: &str| HashMap::from([(port.to_string(), var.to_string())]);
    let code = match n.op.as_str() {
        "vector.read" => {
            let path = setting(n, "path", sc)?.ok_or("its file (path) is not given")?;
            let layer = named(&[("layer", "layer")])?.into_iter().map(|l| format!(", {l}")).collect::<String>();
            let code = format!("{}{var} = tf.load_vector({path}{layer})\n", unpassed(&["path", "layer"]));
            (code, features(var), Need::Flow)
        }
        "vector.rasterize" => {
            let mut args = vec![need("vector")?, need("like")?];
            args.extend(named(&[("field", "field"), ("value", "value")])?);
            match n.params.get("fill") {
                // (no value: NaN where no feature is)
                Some(Value::Null) => args.push("fill=np.nan".into()),
                _ => args.extend(named(&[("fill", "fill")])?),
            }
            args.extend(named(&[("all_touched", "all_touched"), ("merge", "merge")])?);
            let mut code = unpassed(&["vector", "like", "field", "value", "fill", "all_touched", "merge"]);
            code.push_str(&format!("{var} = tf.rasterize({})\n", args.join(", ")));
            (code, one("map"), Need::Nothing)
        }
        "vector.zonal" => {
            // a row per feature (1..), a column per statistic
            let mut args = vec![need("map")?, format!("{}.geometry", need("vector")?)];
            args.extend(named(&[("stats", "stats"), ("all_touched", "all_touched")])?);
            let mut code = unpassed(&["vector", "map", "stats", "all_touched"]);
            code.push_str(&format!("{var} = _attributes(tf.zonal_stats({}))\n", args.join(", ")));
            (code, one("table"), Need::Flow)
        }
        op @ ("table.filter" | "table.calc" | "vector.filter" | "vector.calc") => {
            let (port, call) = match op {
                "table.filter" => ("table", "_table_filter"),
                "table.calc" => ("table", "_table_calc"),
                "vector.filter" => ("vector", "_features_filter"),
                _ => ("vector", "_features_calc"),
            };
            let mut args = vec![need(port)?];
            if op == "table.calc" {
                args.push(setting(n, "column", sc)?.ok_or("its column's name is not given")?);
            }
            // the expression as it is (map algebra, run by _calc over the columns)
            args.push(match n.params.get("expression") {
                Some(x) if terraflux_graph::setting_ref(x).is_some() => {
                    setting(n, "expression", sc)?.unwrap_or_default()
                }
                Some(Value::String(s)) => script_text(s),
                _ => return Err("no expression".into()),
            });
            if op == "vector.calc"
                && let Some(c) = setting(n, "column", sc)?
            {
                args.push(format!("column={c}"));
            }
            // the node's other inputs, numbers and texts by their names
            let mut others = Vec::new();
            for k in n.inputs.keys().filter(|k| k.as_str() != port) {
                others.push(format!("{}: {}", text(k), v(k)?.unwrap_or_else(|| "None".into())));
            }
            if !others.is_empty() {
                args.push(format!("inputs={{{}}}", others.join(", ")));
            }
            let mut known: Vec<&str> = n.inputs.keys().map(String::as_str).collect();
            known.extend(["expression", "column"]);
            let code = format!("{}{var} = {call}({})\n", unpassed(&known), args.join(", "));
            let outs = if port == "table" { one("table") } else { features(var) };
            (code, outs, Need::Both)
        }
        "vector.geometry" if n.params.get("geodesic").and_then(Value::as_bool) == Some(true) => {
            return Err("its geodesic areas (GDAL's, on the WGS84 ellipsoid): not in the script yet".into());
        }
        "vector.density" => {
            return Err(
                "no function of the Python library for it: a kernel density of points on a map's grid (ArcGIS's \
                        Kernel Density), to write by hand"
                    .into(),
            );
        }
        "vector.exact_sum" => {
            return Err("the Python library's exact sums (exactextract's) are internal to its prioritization \
                        (terraflux.prioritize._milp.exact_sums), not a function of its own"
                .into());
        }
        op => {
            let Some(f) = FRAMES.iter().find(|f| f.op == op) else { return Ok(None) };
            let mut args = Vec::new();
            for k in f.first {
                // (vector.nearest without `other`: the layer itself, `tf.vector.nearest(vector, k=...)`)
                if op == "vector.nearest" && *k == "other" {
                    args.extend(v(k)?);
                } else {
                    args.push(need(k)?);
                }
            }
            args.extend(named(f.named)?);
            if op == "vector.nearest" {
                args.retain(|a| a != "k=1");
                // (the library takes the attribute's two names as a pair)
                if let Some(at) = args.iter().position(|a| a.starts_with("other_by=")) {
                    let other = args.remove(at).replacen("other_by=", "", 1);
                    for a in &mut args {
                        if let Some(by) = a.strip_prefix("by=") {
                            *a = format!("by=({by}, {other})");
                        }
                    }
                }
            }
            // (the join's modes are the library's hows: attributes is first)
            if op == "vector.spatial_join" {
                for a in &mut args {
                    if let Some(m) = a.strip_prefix("how=") {
                        *a = match m {
                            "\"attributes\"" => "how=\"first\"".to_string(),
                            "\"all\"" | "\"summary\"" => a.clone(),
                            m => format!("how={{\"attributes\": \"first\"}}.get({m}, {m})"),
                        };
                    }
                }
            }
            let known: Vec<&str> = f.first.iter().copied().chain(f.named.iter().map(|(k, _)| *k)).collect();
            // (vector.geometry's geodesic false: the areas in the features' units, as here)
            let known = if op == "vector.geometry" { [known, vec!["geodesic"]].concat() } else { known };
            let code = format!("{}{var} = {}({})\n", unpassed(&known), f.call, args.join(", "));
            let outs = match f.gives {
                Gives::Table => one("table"),
                Gives::Features => features(var),
                Gives::One(port) => one(port),
            };
            // (a function of the library needs no helper; the table of its features does: see the script's head)
            (code, outs, if f.call.starts_with("tf.") { Need::Nothing } else { Need::Flow })
        }
    };
    Ok(Some(code))
}

/// The window of the script.
#[derive(Default)]
pub struct View {
    pub script: Script,
    pub said: Option<String>,
}

/// The script of the model open, shown to copy or save.
pub fn window(ctx: &egui::Context, s: &mut crate::app::Session) {
    let Some(v) = &mut s.python else { return };
    let mut open = true;
    egui::Window::new("Python script")
        .open(&mut open)
        .default_size([760.0, 560.0])
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            let total = v.script.translated + v.script.left.len();
            ui.label(
                egui::RichText::new(format!(
                    "The model as a script of terraflux, the Python library whose methods Terraflux runs: {} of \
                     {total} nodes translated. A calculator keeps its script, run in numpy by a helper at the top.",
                    v.script.translated
                ))
                .size(11.5)
                .weak(),
            );
            if !v.script.left.is_empty() {
                ui.label(
                    egui::RichText::new(format!(
                        "Left as comments: {}",
                        v.script.left.iter().map(|(id, op, _)| format!("{id} ({op})")).collect::<Vec<_>>().join(", ")
                    ))
                    .size(11.5)
                    .color(ui.visuals().warn_fg_color),
                );
            }
            ui.horizontal(|ui| {
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(v.script.text.clone());
                    v.said = Some("copied".into());
                }
                if ui.button("Save as...").clicked() {
                    let name = s
                        .path
                        .as_ref()
                        .and_then(|p| p.file_stem())
                        .map_or("model".to_string(), |f| f.to_string_lossy().into_owned());
                    let mut d =
                        rfd::FileDialog::new().add_filter("Python", &["py"]).set_file_name(format!("{name}.py"));
                    if let Some(dir) = s.path.as_ref().and_then(|p| p.parent()) {
                        d = d.set_directory(dir);
                    }
                    if let Some(p) = d.save_file() {
                        v.said = Some(match std::fs::write(&p, &v.script.text) {
                            Ok(()) => format!("saved: {}", p.display()),
                            Err(e) => format!("not saved: {e}"),
                        });
                    }
                }
                if let Some(t) = &v.said {
                    ui.label(egui::RichText::new(t).size(11.5));
                }
            });
            ui.separator();
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let mut t = v.script.text.as_str();
                ui.add(egui::TextEdit::multiline(&mut t).code_editor().desired_width(f32::INFINITY));
            });
        });
    if !open {
        s.python = None;
    }
}

/// The script of the session's model, its window opened.
pub fn open(s: &mut crate::app::Session, r: &Registry) {
    let script = script(&s.source, r, s.path.as_deref());
    s.python = Some(View { script, said: None });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pandas_imported_once_in_the_header() {
        let body = "import pandas as pd\na = pd.DataFrame(x)\nimport pandas as _pd\nb = _pd.Series(my_pd.y)\nfor i in r:\n    import pandas as pd\n    c = pd.Series(i)\n";
        let (out, uses) = hoist_pandas(body);
        assert!(uses);
        assert_eq!(out, "a = pd.DataFrame(x)\nb = pd.Series(my_pd.y)\nfor i in r:\n    c = pd.Series(i)\n");
        assert!(!hoist_pandas("x = np.zeros(3)\ny = gpd.read_file(p)\n").1);
    }

    #[test]
    fn literals_names_and_rules() {
        assert_eq!(
            literal(&serde_json::json!({"a": [1, 2.5, null, true], "b": "x\"y"})),
            "{\"a\": [1, 2.5, None, True], \"b\": \"x\\\"y\"}"
        );
        assert_eq!(variable("raster_read"), "raster_read");
        assert_eq!(variable("class"), "class_");
        assert_eq!(variable("map"), "map_");
        assert_eq!(variable("2nd-step"), "n_2nd_step");
        let (t, o) = reclassify_table("1 2 -> 10\n3..5 -> 20; 6 9 30\n* -> nan").unwrap();
        assert_eq!(t, "{1: 10, 2: 10, (3, np.nextafter(5, np.inf)): 20, (6, np.nextafter(9, np.inf)): 30}");
        assert_eq!(o.as_deref(), Some("np.nan"));
        assert!(reclassify_table("1 => 2").is_err());
    }

    #[test]
    fn every_counterpart_names_ports_of_its_operator() {
        let r = Registry::standard();
        for p in mapped() {
            let sig = r.sig(p.op).unwrap_or_else(|| panic!("{}", p.op));
            let names: Vec<&str> = sig.inputs.iter().chain(&sig.params).map(|x| x.name.as_str()).collect();
            for (ours, _) in p.args {
                assert!(names.contains(ours), "{}: {ours}", p.op);
            }
            for (port, _) in p.outs {
                assert!(sig.outputs.iter().any(|o| o.name == *port), "{}: {port}", p.op);
            }
        }
        for (op, _) in BY_NAME {
            assert!(r.sig(op).is_some(), "{op}");
        }
        for f in FRAMES {
            let sig = r.sig(f.op).unwrap_or_else(|| panic!("{}", f.op));
            let names: Vec<&str> = sig.inputs.iter().chain(&sig.params).map(|x| x.name.as_str()).collect();
            for k in f.first.iter().chain(f.named.iter().map(|(k, _)| k)) {
                assert!(names.contains(k), "{}: {k}", f.op);
            }
            let ports: &[&str] = match f.gives {
                Gives::Table => &["table"],
                Gives::Features => &["vector"],
                Gives::One(p) => &[p],
            };
            for port in ports {
                assert!(sig.outputs.iter().any(|o| o.name == *port), "{}: {port}", f.op);
            }
        }
    }

    /// The parameters of a signature text (`f(\n a,\n *,\n b: int = 1) -> x`): their names, and whether it has `**kw`.
    fn sig_params(sig: &str) -> (Vec<String>, bool) {
        let open = sig.find('(').expect("a sig has a (");
        let (mut depth, mut quote, mut start) = (0i32, None::<char>, open + 1);
        let mut parts: Vec<&str> = Vec::new();
        let mut prev = ' ';
        for (i, c) in sig.char_indices().skip_while(|(i, _)| *i <= open) {
            if let Some(q) = quote {
                if c == q && prev != '\\' {
                    quote = None;
                }
            } else {
                match c {
                    '"' | '\'' => quote = Some(c),
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' if depth == 0 => {
                        parts.push(&sig[start..i]);
                        break;
                    }
                    ')' | ']' | '}' => depth -= 1,
                    ',' if depth == 0 => {
                        parts.push(&sig[start..i]);
                        start = i + 1;
                    }
                    _ => {}
                }
            }
            prev = c;
        }
        let (mut names, mut kw) = (Vec::new(), false);
        for p in parts {
            let p = p.trim();
            let name = p.split([':', '=']).next().unwrap_or("").trim();
            if name.starts_with("**") {
                kw = true;
            }
            let name = name.trim_start_matches('*');
            if !name.is_empty() && name != "/" && name != "self" && name != "cls" {
                names.push(name.to_string());
            }
        }
        (names, kw)
    }

    /// The object of the library a dotted name is: through the aliases (of the name or of a prefix, as a method of an
    /// aliased class), as many hops as it takes. A name bound in a package comes first: `tf.circuit.omniscape` is the
    /// function the package imports, not its module of the same name.
    fn api_object<'a>(api: &'a Value, name: &str) -> Option<&'a Value> {
        let mut name = name.to_string();
        for _ in 0..10 {
            if let Some(to) = api["aliases"].get(&name).and_then(Value::as_str).filter(|to| *to != name) {
                name = to.to_string();
                continue;
            }
            if let Some(o) = api["objects"].get(&name) {
                return Some(o);
            }
            let parts: Vec<&str> = name.split('.').collect();
            let hop = (1..=parts.len()).rev().find_map(|n| {
                let head = parts[..n].join(".");
                api["aliases"].get(&head).and_then(Value::as_str).map(|to| (to.to_string(), n))
            })?;
            name = std::iter::once(hop.0.as_str()).chain(parts[hop.1..].iter().copied()).collect::<Vec<_>>().join(".");
        }
        None
    }

    /// The parameters of a library call (a class: its own sig, else its `__init__`'s), or why it has none.
    pub(super) fn api_params(api: &Value, call: &str) -> Result<(Vec<String>, bool), String> {
        let full = call.replacen("tf.", "terraflux.", 1);
        let o = api_object(api, &full).ok_or("not in the library")?;
        let sig = match o["sig"].as_str() {
            Some(s) => s.to_string(),
            None => {
                let init = api_object(api, &format!("{}.__init__", o["path"].as_str().unwrap_or(&full)))
                    .and_then(|i| i["sig"].as_str());
                init.ok_or(format!("a {} with no signature", o["kind"].as_str().unwrap_or("?")))?.to_string()
            }
        };
        Ok(sig_params(&sig))
    }

    #[test]
    fn calls_are_the_library_s() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../website/data/python_api.json");
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e} (it is tracked in git)"));
        let api: Value = serde_json::from_str(&text).unwrap();
        let r = Registry::standard();
        let mut bad: Vec<String> = Vec::new();
        for p in mapped() {
            match api_params(&api, p.call) {
                Err(e) => bad.push(format!("{} ({}): {e}", p.op, p.call)),
                Ok((names, kw)) if !kw => {
                    for k in p.args.iter().map(|(_, t)| t).chain(p.defaults.iter().map(|(k, _)| k)) {
                        if !k.is_empty() && !names.iter().any(|n| n == k) {
                            bad.push(format!("{} ({}): no argument {k} (has {})", p.op, p.call, names.join(", ")));
                        }
                    }
                }
                Ok(_) => {}
            }
        }
        for (op, call) in BY_NAME {
            match api_params(&api, call) {
                Err(e) => bad.push(format!("{op} ({call}): {e}")),
                Ok((names, false)) => {
                    let sig = r.sig(op).unwrap_or_else(|| panic!("{op}"));
                    for k in sig.inputs.iter().chain(&sig.params).map(|x| &x.name) {
                        if !names.contains(k) {
                            bad.push(format!("{op} ({call}): no argument {k} (has {})", names.join(", ")));
                        }
                    }
                }
                Ok(_) => {}
            }
        }
        assert!(bad.is_empty(), "{} calls the library does not have:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn a_method_is_called_on_its_object() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[inputs.g]
kind = "value"
value = 1

[[nodes]]
id = "cent"
op = "conn.centrality"
inputs = { graph = "$g" }
params = { distance = 500, binary = false }
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        assert!(s.text.contains("cent = g.centrality(distance=500, binary=False)"), "{}", s.text);
        parses(&s.text);
    }

    /// The script parses as Python (when there is a Python to ask).
    fn parses(t: &str) {
        if let Ok(o) = std::process::Command::new("python")
            .args(["-I", "-c", "import ast, sys; ast.parse(sys.stdin.read())"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut c| {
                use std::io::Write;
                c.stdin.take().unwrap().write_all(t.as_bytes())?;
                c.wait_with_output()
            })
        {
            assert!(o.status.success(), "{}\n{t}", String::from_utf8_lossy(&o.stderr));
        }
    }

    #[test]
    fn tables_as_pandas() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[inputs.least]
kind = "value"
value = 10

[[nodes]]
id = "patches"
op = "table.of"
params = { columns = ["class", "area", "edge"], rows = [[1, 12, 4], [3, 20, 9], [3, 5, 2], [3, 40, 11]] }

[[nodes]]
id = "big"
op = "table.filter"
inputs = { table = "patches.table", least = "$least" }
params = { expression = "class == 3 and area >= least" }

[[nodes]]
id = "ratio"
op = "table.calc"
inputs = { table = "patches.table" }
params = { column = "ratio", expression = "edge / area if area > 0 else None" }

[[nodes]]
id = "sums"
op = "table.aggregate"
inputs = { table = "ratio.table" }
params = { by = "class", stats = "sum, sd" }

[[nodes]]
id = "top"
op = "table.sort"
inputs = { table = "ratio.table" }
params = { by = "area", descending = true, top = 2 }

[[nodes]]
id = "costs"
op = "table.of"
params = { columns = ["id", "cost"], rows = [[1, 100], [3, 10]] }

[[nodes]]
id = "joined"
op = "table.join"
inputs = { left = "top.table", right = "costs.table" }
params = { on = "class", right_on = "id", how = "full" }

[[nodes]]
id = "wide"
op = "table.pivot"
inputs = { table = "patches.table" }
params = { direction = "wider", id = "class", names = "edge", values = "area", fill = 0 }

[[nodes]]
id = "kept"
op = "table.select"
inputs = { table = "joined.table" }
params = { columns = ["edge", "class"], rename = { edge = "perimeter" } }

[outputs.kept]
from = "kept.table"
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        let t = &s.text;
        assert!(s.left.is_empty(), "{:?}", s.left);
        assert!(
            t.contains("big = _table_filter(patches, \"class == 3 and area >= least\", inputs={\"least\": least})\n"),
            "{t}"
        );
        assert!(t.contains("ratio = _table_calc(patches, \"ratio\", \"edge / area if area > 0 else None\")\n"), "{t}");
        assert!(t.contains("sums = _aggregate(ratio, by=\"class\", stats=\"sum, sd\")\n"), "{t}");
        assert!(t.contains("top = _sort(ratio, \"area\", descending=True, top=2)\n"), "{t}");
        assert!(t.contains("joined = _join(top, costs, \"class\", right_on=\"id\", how=\"full\")\n"), "{t}");
        assert!(
            t.contains("wide = _pivot(patches, \"wider\", id=\"class\", names=\"edge\", values=\"area\", fill=0)\n"),
            "{t}"
        );
        assert!(
            t.contains("kept = _select(joined, columns=[\"edge\", \"class\"], rename={\"edge\": \"perimeter\"})\n")
        );
        assert!(t.contains("tf.save(kept, OUT / \"kept\")"), "{t}");
        // the expressions need both helpers: the tables' and the calculator's
        assert!(t.contains("def _calc(script, **inputs):") && t.contains("def _evaluate(frame, script"), "{t}");
        parses(t);
    }

    #[test]
    fn calculator_spatial_calls_over_other_layers() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[[nodes]]
id = "plots"
op = "vector.read"
params = { path = "data/plots.gpkg" }

[[nodes]]
id = "parks"
op = "vector.read"
params = { path = "data/parks.gpkg" }

[[nodes]]
id = "trees"
op = "vector.read"
params = { path = "data/trees.gpkg" }

[[nodes]]
id = "in_parks"
op = "vector.filter"
inputs = { vector = "plots.vector", parks = "parks.vector" }
params = { expression = "within(parks) and geometry.area > 1e4" }

[[nodes]]
id = "counted"
op = "vector.calc"
inputs = { vector = "plots.vector", trees = "trees.vector", parks = "parks.vector", reach = 500 }
params = { expression = "out n_trees = count(trees, \"contains\")\nout near = dwithin(parks, reach)\nout d = distance(parks)" }
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        let t = &s.text;
        // the other vectors go as inputs: the helper turns the calls into tf.vector.relate, count and distance
        assert!(
            t.contains(
                "in_parks = _features_filter(plots, \"within(parks) and geometry.area > 1e4\", \
                 inputs={\"parks\": parks})\n"
            ),
            "{t}"
        );
        assert!(
            t.contains(
                "counted = _features_calc(plots, \"\"\"\nout n_trees = count(trees, \"contains\")\nout near = \
                 dwithin(parks, reach)\nout d = distance(parks)\n\"\"\", inputs={\"parks\": parks, \"reach\": 500, \
                 \"trees\": trees})\n"
            ),
            "{t}"
        );
        assert!(s.left.is_empty(), "{:?}", s.left);
        for f in ["tf.vector.relate(a, b, predicate, distance=d)", "tf.vector.count(a, b, predicate, distance=d)"] {
            assert!(t.contains(f), "{f}");
        }
        assert!(t.contains("tf.vector.distance(a, b)") && t.contains("def _spatial_calls(frame, script, inputs):"));
        parses(t);
    }

    #[test]
    fn features_as_geopandas() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[[nodes]]
id = "plots"
op = "vector.read"
params = { path = "data/plots.gpkg", layer = "plots" }

[[nodes]]
id = "forest"
op = "vector.filter"
inputs = { vector = "plots.vector" }
params = { expression = 'uso == "forest" and geometry.area > 100' }

[[nodes]]
id = "dense"
op = "vector.calc"
inputs = { vector = "plots.vector" }
params = { expression = "d = pop / geometry.area\nout dense = d > 1" }

[[nodes]]
id = "ring"
op = "vector.buffer"
inputs = { vector = "plots.vector" }
params = { distance = 50, segments = 8 }

[[nodes]]
id = "land"
op = "nlm.random"
params = { columns = 20, rows = 10 }

[[nodes]]
id = "at"
op = "vector.extract"
inputs = { vector = "plots.vector", map = "land.map" }
params = { method = "bilinear", block_rows = 64 }

[[nodes]]
id = "zones"
op = "vector.zonal"
inputs = { vector = "ring.vector", map = "land.map" }
params = { stats = ["mean", "max"] }

[[nodes]]
id = "burnt"
op = "vector.rasterize"
inputs = { vector = "plots.vector", like = "land.map" }
params = { field = "pop", merge = "add" }

[[nodes]]
id = "counted"
op = "vector.spatial_join"
inputs = { vector = "ring.vector", other = "at.vector" }
params = { mode = "summary", fields = "value" }

[[nodes]]
id = "joined"
op = "vector.join"
inputs = { vector = "plots.vector", table = "zones.table" }

[[nodes]]
id = "inside"
op = "vector.select_by_location"
inputs = { vector = "at.vector", other = "ring.vector" }
params = { predicate = "within", invert = true }

[[nodes]]
id = "close"
op = "vector.select_by_location"
inputs = { vector = "at.vector", other = "ring.vector" }
params = { predicate = "dwithin", distance = 25.5 }

[[nodes]]
id = "nearest"
op = "vector.nearest"
inputs = { vector = "at.vector", other = "ring.vector" }
params = { max_distance = 300 }

[[nodes]]
id = "three"
op = "vector.nearest"
inputs = { vector = "at.vector", other = "ring.vector" }
params = { k = 3 }

[[nodes]]
id = "enn"
op = "vector.nearest"
inputs = { vector = "at.vector" }

[[nodes]]
id = "twin"
op = "vector.nearest"
inputs = { vector = "at.vector" }
params = { k = 2, max_distance = 40 }

[[nodes]]
id = "within"
op = "vector.nearest"
inputs = { vector = "at.vector" }
params = { by = "class" }

[[nodes]]
id = "across"
op = "vector.nearest"
inputs = { vector = "at.vector", other = "ring.vector" }
params = { by = "class", other_by = "kind" }

[[nodes]]
id = "pairs"
op = "vector.spatial_join"
inputs = { vector = "ring.vector", other = "at.vector" }
params = { mode = "all", predicate = "contains" }

[[nodes]]
id = "first"
op = "vector.spatial_join"
inputs = { vector = "at.vector", other = "ring.vector" }

[[nodes]]
id = "pieces"
op = "vector.overlay"
inputs = { vector = "ring.vector", other = "plots.vector" }
params = { how = "symmetric_difference" }

[[nodes]]
id = "cut"
op = "vector.clip"
inputs = { vector = "ring.vector", mask = "plots.vector" }

[[nodes]]
id = "lots"
op = "vector.split"
inputs = { vector = "ring.vector", lines = "edges.vector" }

[[nodes]]
id = "form"
op = "vector.shape"
inputs = { vector = "ring.vector" }
params = { tolerance = 0.5, geometry = "inscribed" }

[[nodes]]
id = "merged"
op = "vector.dissolve"
inputs = { vector = "ring.vector" }
params = { by = "uso" }

[[nodes]]
id = "mid"
op = "vector.centroid"
inputs = { vector = "ring.vector" }
params = { inside = true }

[[nodes]]
id = "hulls"
op = "vector.hull"
inputs = { vector = "ring.vector" }
params = { kind = "concave", ratio = 0.5, by = "uso" }

[[nodes]]
id = "coarse"
op = "vector.simplify"
inputs = { vector = "ring.vector" }
params = { tolerance = 10, preserve_topology = false }

[[nodes]]
id = "box"
op = "vector.envelope"
inputs = { vector = "ring.vector" }

[[nodes]]
id = "fixed"
op = "vector.make_valid"
inputs = { vector = "ring.vector" }

[[nodes]]
id = "singles"
op = "vector.explode"
inputs = { vector = "ring.vector" }

[[nodes]]
id = "edges"
op = "vector.boundary"
inputs = { vector = "ring.vector" }

[[nodes]]
id = "stops"
op = "vector.points_along"
inputs = { vector = "edges.vector" }
params = { spacing = 25, start = 5 }

[[nodes]]
id = "piece"
op = "vector.substring"
inputs = { vector = "edges.vector" }
params = { start = 0.25, end = 0.75, normalized = true }

[[nodes]]
id = "cuts"
op = "vector.split_lines"
inputs = { vector = "edges.vector" }
params = { length = 100 }

[[nodes]]
id = "along"
op = "vector.locate"
inputs = { vector = "at.vector", lines = "edges.vector" }

[[nodes]]
id = "link"
op = "vector.shortest_line"
inputs = { vector = "at.vector", other = "ring.vector" }
params = { suffix = "_ring" }

[[nodes]]
id = "snap"
op = "vector.closest_point"
inputs = { vector = "at.vector", other = "edges.vector" }
params = { max_distance = 40 }

[[nodes]]
id = "cells"
op = "vector.voronoi"
inputs = { vector = "at.vector", clip = "ring.vector" }
params = { tolerance = 0.5 }

[[nodes]]
id = "mesh"
op = "vector.delaunay"
inputs = { vector = "at.vector" }
params = { edges = true }

[[nodes]]
id = "groups"
op = "vector.cluster"
inputs = { vector = "at.vector" }
params = { distance = 30, min_points = 3, column = "grp" }

[[nodes]]
id = "soft"
op = "vector.smooth"
inputs = { vector = "edges.vector" }
params = { iterations = 3, preserve_ends = false }

[[nodes]]
id = "noded"
op = "vector.coverage_node"
inputs = { vector = "ring.vector" }
params = { tolerance = 0.01 }

[[nodes]]
id = "lighter"
op = "vector.coverage_simplify"
inputs = { vector = "ring.vector" }
params = { tolerance = 15, preserve_boundary = true }

[[nodes]]
id = "checked"
op = "vector.coverage_validate"
inputs = { vector = "ring.vector" }
params = { gap_width = 2 }

[[nodes]]
id = "near"
op = "vector.distance"
inputs = { vector = "plots.vector", like = "land.map" }

[[nodes]]
id = "squares"
op = "vector.grid_zones"
inputs = { map = "land.map" }
params = { size = 5 }

[[nodes]]
id = "heat"
op = "vector.density"
inputs = { vector = "plots.vector", map = "land.map" }

[[nodes]]
id = "sums"
op = "vector.exact_sum"
inputs = { vector = "plots.vector", map = "land.map" }

[[nodes]]
id = "areas"
op = "vector.geometry"
inputs = { vector = "plots.vector" }
params = { geodesic = true }

[outputs.counted]
from = "counted.table"
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        let t = &s.text;
        assert!(t.contains("plots = tf.load_vector(MODEL_DIR / \"data/plots.gpkg\", layer=\"plots\")\n"), "{t}");
        assert!(
            t.contains("forest = _features_filter(plots, \"uso == \\\"forest\\\" and geometry.area > 100\")\n"),
            "{t}"
        );
        // a script of several lines as it is
        assert!(
            t.contains("dense = _features_calc(plots, \"\"\"\nd = pop / geometry.area\nout dense = d > 1\n\"\"\")\n")
        );
        assert!(t.contains("ring = tf.vector.buffer(plots, 50, segments=8)\n"), "{t}");
        assert!(
            t.contains("# (not passed: block_rows = 64)\nat = _extract(land, plots, method=\"bilinear\")\n"),
            "{t}"
        );
        assert!(t.contains("zones = _attributes(tf.zonal_stats(land, ring.geometry, stats=[\"mean\", \"max\"]))\n"));
        assert!(t.contains("burnt = tf.rasterize(plots, land, field=\"pop\", merge=\"add\")\n"), "{t}");
        // features' table: their attributes
        assert!(t.contains("counted = tf.vector.join(ring, at, how=\"summary\", fields=\"value\")\n"), "{t}");
        // the functions of the library, called as they are
        assert!(t.contains("inside = tf.vector.select(at, ring, predicate=\"within\", invert=True)\n"), "{t}");
        assert!(t.contains("close = tf.vector.select(at, ring, predicate=\"dwithin\", distance=25.5)\n"), "{t}");
        assert!(t.contains("nearest = tf.vector.nearest(at, ring, max_distance=300)\n"), "{t}");
        assert!(t.contains("three = tf.vector.nearest(at, ring, k=3)\n"), "{t}");
        assert!(t.contains("enn = tf.vector.nearest(at)\n"), "{t}");
        assert!(t.contains("twin = tf.vector.nearest(at, max_distance=40, k=2)\n"), "{t}");
        assert!(t.contains("within = tf.vector.nearest(at, by=\"class\")\n"), "{t}");
        assert!(t.contains("across = tf.vector.nearest(at, ring, by=(\"class\", \"kind\"))\n"), "{t}");
        assert!(t.contains("pairs = tf.vector.join(ring, at, predicate=\"contains\", how=\"all\")\n"), "{t}");
        assert!(t.contains("first = tf.vector.join(at, ring)\n"), "{t}");
        assert!(t.contains("pieces = tf.vector.overlay(ring, plots, how=\"symmetric_difference\")\n"), "{t}");
        assert!(t.contains("cut = tf.vector.clip(ring, plots)\n"), "{t}");
        assert!(t.contains("lots = tf.vector.split(ring, edges)\n"), "{t}");
        assert!(t.contains("form = tf.vector.shape(ring, tolerance=0.5, geometry=\"inscribed\")\n"), "{t}");
        assert!(t.contains("merged = tf.vector.dissolve(ring, by=\"uso\")\n"), "{t}");
        assert!(t.contains("mid = tf.vector.centroid(ring, inside=True)
"), "{t}");
        assert!(t.contains("hulls = tf.vector.hull(ring, kind=\"concave\", ratio=0.5, by=\"uso\")
"), "{t}");
        assert!(t.contains("coarse = tf.vector.simplify(ring, 10, preserve_topology=False)
"), "{t}");
        assert!(t.contains("box = tf.vector.envelope(ring)
"), "{t}");
        assert!(t.contains("fixed = tf.vector.make_valid(ring)
"), "{t}");
        assert!(t.contains("singles = tf.vector.explode(ring)
"), "{t}");
        assert!(t.contains("edges = tf.vector.boundary(ring)
"), "{t}");
        assert!(t.contains("stops = tf.vector.points_along(edges, spacing=25, start=5)
"), "{t}");
        assert!(t.contains("piece = tf.vector.substring(edges, 0.25, 0.75, normalized=True)
"), "{t}");
        assert!(t.contains("cuts = tf.vector.split_lines(edges, 100)
"), "{t}");
        assert!(t.contains("along = tf.vector.locate(at, edges)
"), "{t}");
        assert!(t.contains("link = tf.vector.shortest_line(at, ring, suffix=\"_ring\")
"), "{t}");
        assert!(t.contains("snap = tf.vector.closest_point(at, edges, max_distance=40)
"), "{t}");
        assert!(t.contains("cells = tf.vector.voronoi(at, clip=ring, tolerance=0.5)\n"), "{t}");
        assert!(t.contains("mesh = tf.vector.delaunay(at, edges=True)\n"), "{t}");
        assert!(t.contains("groups = tf.vector.cluster(at, 30, min_points=3, column=\"grp\")\n"), "{t}");
        assert!(t.contains("soft = tf.vector.smooth(edges, iterations=3, preserve_ends=False)\n"), "{t}");
        assert!(
            t.contains("lighter = tf.vector.coverage_simplify(ring, 15, preserve_boundary=True)\n"),
            "{t}"
        );
        assert!(t.contains("noded = tf.vector.coverage_node(ring, tolerance=0.01)\n"), "{t}");
        assert!(t.contains("checked = tf.vector.coverage_validate(ring, gap_width=2)\n"), "{t}");
        for gone in ["def _spatial_join", "def _overlay", "def _buffer", "def _clip", "def _dissolve", "def _meets"] {
            assert!(!t.contains(gone), "{gone}");
        }
        assert!(t.contains("tf.save(_attributes(counted), OUT / \"counted\")"), "{t}");
        assert!(t.contains("joined = _join_features(plots, zones)\n"), "{t}");
        assert!(t.contains("near = _distance(plots, land)\n"), "{t}");
        assert!(t.contains("squares = _squares(land, 5)\n"), "{t}");
        // no counterpart, or a setting that would change the result: left, said why
        let left: Vec<&str> = s.left.iter().map(|(id, _, _)| id.as_str()).collect();
        assert_eq!(left, ["heat", "sums", "areas"], "{:?}", s.left);
        assert!(s.left[0].2.contains("kernel density") && s.left[2].2.contains("geodesic"), "{:?}", s.left);
        assert!(t.contains("def _evaluate(frame, script") && t.contains("def _calc(script, **inputs):"));
        parses(t);
        // no value where no feature is; a table's missing values
        let m = Model::from_json(
            r#"{"format": "terraflux/1", "nodes": [
                {"id": "plots", "op": "vector.read", "params": {"path": "C:/data/plots.gpkg"}},
                {"id": "land", "op": "nlm.random"},
                {"id": "burnt", "op": "vector.rasterize", "inputs": {"vector": "plots.vector", "like": "land.map"},
                 "params": {"fill": null, "all_touched": true}},
                {"id": "t", "op": "table.of", "params": {"columns": ["a"], "rows": [[1], [null]]}},
                {"id": "pts", "op": "vector.from_table", "inputs": {"table": "t.table"}, "params": {"x": "a", "y": "a"}}
            ]}"#,
        )
        .unwrap();
        let t = script(&m, &r, None).text;
        assert!(t.contains("plots = tf.load_vector(Path(\"C:/data/plots.gpkg\"))\n"), "{t}");
        assert!(t.contains("burnt = tf.rasterize(plots, land, fill=np.nan, all_touched=True)\n"), "{t}");
        assert!(t.contains("t = _table([\"a\"], [[1], [None]])\n"), "{t}");
        assert!(t.contains("pts = _points_from(t, x=\"a\", y=\"a\")\n"), "{t}");
        // only the helpers of features: not the calculator's
        assert!(!t.contains("def _calc("), "{t}");
        parses(&t);
        // a table with text: its names are strings in the pandas frame (the table's labels, as texts)
        let m = Model::from_json(
            r#"{"format": "terraflux/1", "nodes": [
                {"id": "t", "op": "table.of", "params": {"columns": ["cover", "ha"],
                 "rows": [["forest, dense", 1.5], ["pasture", null], ["forest, dense", 2]]}},
                {"id": "pts", "op": "vector.from_table", "inputs": {"table": "t.table"}, "params": {"x": "ha", "y": "ha"}}
            ]}"#,
        )
        .unwrap();
        let t = script(&m, &r, None).text;
        assert!(
            t.contains("t = _table([\"cover\", \"ha\"], [[\"forest, dense\", 1.5], [\"pasture\", None], [\"forest, dense\", 2]])\n"),
            "{t}"
        );
        parses(&t);
    }

    #[test]
    fn land_change_as_terraflux() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[[nodes]]
id = "a"
op = "nlm.random"

[[nodes]]
id = "b"
op = "nlm.random"

[[nodes]]
id = "drivers"
op = "stack.of"
inputs = { slope = "a.map", dist = "b.map" }

[[nodes]]
id = "glm"
op = "glm.fit"
inputs = { landscape = "a.map", drivers = "drivers.stack" }
params = { formulas = { "10" = ["slope"], "2" = ["slope", "dist"] }, maxit = 30 }

[[nodes]]
id = "suitability"
op = "glm.predict"
inputs = { model = "glm.model", drivers = "drivers.stack", landscape = "a.map" }

[[nodes]]
id = "given"
op = "glm.coefficients"
params = { fits = [{ class = 1, drivers = ["slope"], coefficients = [-1.5, 0.25], pivot = [1, 2], rank = 2 }] }

[[nodes]]
id = "aliased"
op = "glm.coefficients"
params = { fits = [{ class = 1, drivers = ["slope", "dist"], coefficients = [-1.5, 0.25, 0], pivot = [1, 3, 2], rank = 2 }] }

[[nodes]]
id = "cost"
op = "dinamica.cost_map"
inputs = { sources = "a.map", friction = "b.map" }
params = { diagonal = false }

[[nodes]]
id = "ends"
op = "dinamica.destinations"
inputs = { attraction = "b.map", seed = 3, step = 2 }
params = { quadrants = [2, 3], min_distance = 50 }

[[nodes]]
id = "paths"
op = "dinamica.pathways"
inputs = { network = "a.map", sources = "ends.map", directions = "cost.direction" }
params = { merge = false }

[[nodes]]
id = "roads"
op = "dinamica.roads"
inputs = { network = "a.map", friction = "b.map", attraction = "b.map", step = 4 }
params = { distance = [100, 500], spacing = 200 }

[[nodes]]
id = "logged"
op = "dinamica.continuous_patcher"
inputs = { stock = "a.map", probability = "b.map", quota = 500 }
params = { mean = 4, unit = "cells", window = [5, 5] }

[[nodes]]
id = "wanted"
op = "demand.table"
params = { table = { classes = [1, 2], rows = [[5, 5], [4, 6]] } }

[[nodes]]
id = "observed"
op = "demand.from_maps"
inputs = { maps = "drivers.stack" }
params = { times = [2000, 2010] }

[[nodes]]
id = "pairs"
op = "table.of"
params = { columns = ["i", "j", "x"], rows = [[1, 2, 0.5], [2, 1, 0.5]] }

[[nodes]]
id = "plan"
op = "prioritize.optimize"
inputs = { cost = "a.map", features = "drivers.stack", connectivity_data = "pairs.table" }
params = { boundary_penalty = 0.1, connectivity_penalty = 2, relative_targets = 0.2 }

[[nodes]]
id = "zoned"
op = "prioritize.optimize"
inputs = { zone_costs = "drivers.stack", features = "drivers.stack" }
params = { contribution = { slope = 1, dist = 0.5 }, mandatory_allocation = true, relative_targets = 0.2 }

[[nodes]]
id = "zoned_many"
op = "prioritize.optimize"
inputs = { zone_costs = "drivers.stack", features = "drivers.stack" }
params = { portfolio = "top" }

[[nodes]]
id = "annealed"
op = "prioritize.optimize"
inputs = { cost = "a.map", features = "drivers.stack" }
params = { solver = "anneal", relative_targets = 0.3, seed = 7, num_reps = 6, gap = 0.1, time_limit = 5 }

[[nodes]]
id = "joined"
op = "prioritize.optimize"
inputs = { cost = "a.map", features = "drivers.stack", corridor_terminals = "drivers.stack", corridor_resistance = "a.map" }
params = { relative_targets = 0.2, corridor_penalty = 0.5 }

[outputs.near]
from = "roads.distance"
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        let t = &s.text;
        // the classes in their order, as Terraflux fits them
        assert!(
            t.contains("glm = tf.simulate.LogisticRegression({2: [\"slope\", \"dist\"], 10: [\"slope\"]}, maxit=30).fit(a, drivers)\n"),
            "{t}"
        );
        assert!(t.contains("suitability = _by_class(glm.predict(drivers, landscape=a))\n"), "{t}");
        assert!(
            t.contains("given = tf.simulate.LogisticRegression.from_coefficients({\n    1: {\"(Intercept)\": -1.5, \"slope\": 0.25},\n})\n"),
            "{t}"
        );
        assert!(t.contains("cost = tf.simulate.friction_cost(a, b, diagonal=False, directions=True)\n"), "{t}");
        // the seed of a step as Terraflux makes it
        assert!(
            t.contains("ends = tf.simulate.destinations(b, [2, 3], min_distance=50, seed=3 + 2 * 0x9E3779B9)\n"),
            "{t}"
        );
        assert!(t.contains("paths = tf.simulate.pathways(a, ends, directions=cost[1], merge=False, seed=1)\n"), "{t}");
        assert!(
            t.contains("roads = tf.simulate.RoadBuilder(b, b, distance=[100, 500], spacing=200).step(a, seed=(1 + 4 * 0x9E3779B9) & 0x7FFFFFFFFFFFFFFF)\n"),
            "{t}"
        );
        assert!(t.contains("tf.save(_road_distance(roads), OUT / \"near\""), "{t}");
        assert!(
            t.contains("logged = tf.simulate.ContinuousPatcher(mean=4, unit=\"cells\", window=[5, 5]).allocate(a, b, 500, seed=1)\n"),
            "{t}"
        );
        assert!(
            t.contains(
                "    .add_binary_decisions()\n    .add_anneal_solver(num_reps=6, time_limit=5, seed=7)\n    .solve()\n"
            ),
            "{t}"
        );
        assert!(
            t.contains("    .add_corridor_constraints([drivers.isel(band=k) for k in range(drivers.sizes[\"band\"])], resistance=a, penalty=0.5)\n"),
            "{t}"
        );
        assert!(t.contains("wanted = _demand_table({\"classes\": [1, 2], \"rows\": [[5, 5], [4, 6]]})\n"), "{t}");
        assert!(t.contains("observed = tf.simulate.AreaDemand.from_maps(drivers, times=[2000, 2010])\n"), "{t}");
        assert!(
            t.contains(
                "    .add_boundary_penalties(0.1)\n    .add_connectivity_penalties(2, _unit_pairs(pairs, a.size))\n"
            ),
            "{t}"
        );
        // management zones: a cost a zone, the features' contribution in each
        assert!(
            t.contains(
                "tf.prioritize.problem(drivers, drivers, contribution={\"dist\": 0.5, \"slope\": 1})
    .add_min_set_objective()
"
            ),
            "{t}"
        );
        assert!(
            t.contains(
                ".add_mandatory_allocation_constraints()
"
            ),
            "{t}"
        );
        // a model of not full rank, and a portfolio of zones: left, said why
        let left: Vec<&str> = s.left.iter().map(|(id, _, _)| id.as_str()).collect();
        assert_eq!(left, ["aliased", "zoned_many"], "{:?}", s.left);
        assert!(s.left[0].2.contains("full rank") && s.left[1].2.contains("portfolio of zones"), "{:?}", s.left);
        parses(t);
    }

    /// The counterparts as JSON (to check them against the library's functions: TERRAFLUX_PY_DUMP=file).
    #[test]
    #[ignore]
    fn dump_counterparts() {
        let all: Vec<serde_json::Value> = mapped()
            .map(|p| {
                let mut args: Vec<&str> = p.args.iter().map(|(_, t)| *t).filter(|t| !t.is_empty()).collect();
                args.extend(p.defaults.iter().map(|(k, _)| *k));
                if p.kind == Kind::Grid {
                    args.extend(["ncol", "nrow"]);
                }
                let fields: Vec<&str> = p.outs.iter().filter_map(|(_, f)| f.strip_prefix('.')).collect();
                serde_json::json!({"op": p.op, "call": p.call, "args": args, "fields": fields})
            })
            .chain(
                BY_NAME.iter().map(|(op, call)| serde_json::json!({"op": op, "call": call, "args": [], "fields": []})),
            )
            .collect();
        let Ok(file) = std::env::var("TERRAFLUX_PY_DUMP") else { return };
        std::fs::write(file, serde_json::to_string(&all).unwrap()).unwrap();
    }

    /// SWAT+ as the library's `tf.hydro.swat`: a project loaded and changed, one made from maps and the weather, run,
    /// the results on the map; the template of the project from rasters is all translated.
    #[test]
    fn swat_as_terraflux() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[inputs.cn2_change]
kind = "value"
value = 5

[[nodes]]
id = "base"
op = "swat.load"
params = { path = "hubbard/TxtInOut" }

[[nodes]]
id = "curve"
op = "swat.set"
inputs = { project = "base.project" }
params = { parameter = "cn2", change = "pctchg", value = "$cn2_change" }

[[nodes]]
id = "layer"
op = "swat.set"
inputs = { project = "curve.project" }
params = { parameter = "awc", value = 0.2, first_layer = 1, last_layer = 2, objects = [1, 3] }

[[nodes]]
id = "run"
op = "swat.run"
inputs = { project = "layer.project" }
params = { step = "day", tables = ["basin_wb", "channel_sd"], nyskip = 0, c_factor = "plant" }

[[nodes]]
id = "by_path"
op = "swat.run"
params = { path = "hubbard.zip", step = "aa", tables = ["hru_wb"] }
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        let t = &s.text;
        assert!(s.left.is_empty(), "{:?}", s.left);
        assert!(t.contains("base = tf.hydro.swat.load_txtinout(MODEL_DIR / \"hubbard/TxtInOut\")\n"), "{t}");
        assert!(t.contains("curve = _swat_set(base, parameter=\"cn2\", change=\"pctchg\", value=cn2_change)\n"), "{t}");
        assert!(
            t.contains(
                "layer = _swat_set(curve, parameter=\"awc\", value=0.2, first_layer=1, last_layer=2, objects=[1, 3])\n"
            ),
            "{t}"
        );
        assert!(t.contains("run = tf.hydro.swat.run(layer, tables={\"hru_wb\": [], "), "{t}");
        assert!(t.contains("\"basin_wb\": [\"day\"]") && t.contains("\"channel_sd\": [\"day\"]"), "{t}");
        assert!(t.contains("nyskip=0, c_factor=\"plant\")\n"), "{t}");
        assert!(
            t.contains("tf.hydro.swat.run(tf.hydro.swat.load_txtinout(MODEL_DIR / \"hubbard.zip\"), tables={"),
            "{t}"
        );
        // the helpers, with the parameters the port calibrates
        assert!(
            t.contains("def _swat_set(") && t.contains("_SWAT_PARAMETERS = {\n    \"cn2\": (\"hru\", 35.0, 95.0),"),
            "{t}"
        );
        parses(t);

        // the project from rasters: the template, whole
        let template = crate::templates::TEMPLATES.iter().find(|t| t.name == "SWAT+ from rasters").unwrap().model();
        let s = script(&template, &r, None);
        let t = &s.text;
        assert!(s.left.is_empty(), "{:?}", s.left);
        assert!(t.contains(".rio.write_crs(\"+proj=tmerc "), "{t}");
        assert!(t.contains("watershed = tf.hydro.swat.watershed(dem[\"map\"], cover, soils[\"map\"], landuse_lookup=landuse_lookup, soil_lookup=soil_lookup, soil_table=soil_table, stream_threshold=0.3)\n"), "{t}");
        assert!(t.contains("wgn = tf.hydro.swat.wgn_from_series(_swat_series(pcp), _swat_series(tmax), _swat_series(tmin), monthly={"), "{t}");
        assert!(
            t.contains("project = tf.hydro.swat.from_tables(watershed, tf.hydro.swat.climate(_swat_stations(stations), pcp=_swat_series(pcp)"),
            "{t}"
        );
        assert!(t.contains(", wgn=wgn))\n"), "{t}");
        assert!(
            t.contains("sediment = tf.hydro.swat.hru_map(soil_water, \"sedyld\", how=\"annual\", result=yearly)\n"),
            "{t}"
        );
        assert!(
            t.contains("flow = tf.hydro.swat.channel_map(soil_water, \"flo_out\", how=\"mean\", result=daily)\n"),
            "{t}"
        );
        assert!(t.contains("discharge = tf.hydro.swat.reach_discharge(soil_water, result=daily)\n"), "{t}");
        parses(t);
    }

    /// Every template as a model and its script (TERRAFLUX_PY_TEMPLATES=folder), to run both and compare.
    #[test]
    #[ignore]
    fn dump_templates() {
        let Ok(dir) = std::env::var("TERRAFLUX_PY_TEMPLATES") else { return };
        let dir = std::path::PathBuf::from(dir);
        let r = Registry::standard();
        let mut lines = Vec::new();
        // other models too (TERRAFLUX_PY_MODELS: paths separated by ;), their script beside them
        for p in std::env::var("TERRAFLUX_PY_MODELS").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
            let m = Model::load(p).unwrap();
            std::fs::write(Path::new(p).with_extension("py"), script(&m, &r, Some(Path::new(p))).text).unwrap();
        }
        for (k, t) in crate::templates::TEMPLATES.iter().enumerate() {
            let m = t.model();
            let model = dir.join(format!("t{k:02}.toml"));
            std::fs::create_dir_all(&dir).unwrap();
            m.save(&model).unwrap();
            let s = script(&m, &r, Some(&model));
            std::fs::write(dir.join(format!("t{k:02}.py")), &s.text).unwrap();
            lines.push(format!("t{k:02}\t{}\t{}\t{}", t.name, s.translated, s.left.len()));
        }
        std::fs::write(dir.join("index.tsv"), lines.join("\n")).unwrap();
    }

    #[test]
    fn a_model_as_a_script() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"
name = "Forest patterns"
request = "the forest's MSPA"

[inputs.land]
kind = "map"
path = "data/land.tif"

[[nodes]]
id = "forest"
op = "raster.calc"
inputs = { land = "$land" }
params = { expression = "out forest = land == 3" }
note = "the forest"

[[nodes]]
id = "mspa"
op = "landscape.mspa"
inputs = { map = "forest.forest" }
params = { foreground = 1, edge_width = 2 }

[[nodes]]
id = "noise"
op = "nlm.gaussian_field"
inputs = { like = "$land" }
params = { range = 20 }

[[nodes]]
id = "classes"
op = "raster.reclassify"
inputs = { map = "noise.map" }
params = { rules = "0..0.5 -> 1\n* -> 2" }

[[nodes]]
id = "flows"
op = "raster.sieve"
inputs = { map = "classes.map" }

[outputs.mspa]
from = "mspa.map"
"#,
        )
        .unwrap();
        let s = script(&m, &r, Some(Path::new("C:/models/forest.toml")));
        let t = &s.text;
        assert!(t.contains("land = tf.load_raster(MODEL_DIR / \"data/land.tif\")"), "{t}");
        assert!(t.contains("forest = _calc("), "{t}");
        assert!(t.contains("land=land"), "{t}");
        assert!(t.contains("mspa = tf.mspa(tf.reclassify(forest[\"forest\"], foreground=1), edge_width=2)"), "{t}");
        assert!(t.contains("noise = tf.nlm.gaussian_field(ncol=land.sizes[\"x\"], nrow=land.sizes[\"y\"], autocorr_range=20, seed=1)"), "{t}");
        assert!(t.contains("classes = tf.reclassify(noise, {(0, np.nextafter(0.5, np.inf)): 1}, others=2)"), "{t}");
        assert!(t.contains("tf.save(mspa, OUT / \"mspa\")"), "{t}");
        assert!(t.contains("MODEL_DIR = Path(\"C:/models\")"), "{t}");
        assert_eq!(s.translated, 4);
        assert_eq!(s.left.len(), 1);
        assert_eq!(s.left[0].0, "flows");
        assert!(t.contains("flows = None"), "{t}");
        assert!(t.contains("def _calc(script, **inputs):"));
    }

    #[test]
    fn containers_as_python() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[inputs.method]
kind = "value"
value = "near"

[[nodes]]
id = "land"
op = "nlm.random"
params = { columns = 20, rows = 10 }

[[nodes]]
id = "growth"
op = "control.repeat"
inputs = { times = 5, city = "land.map" }

[[nodes.body.nodes]]
id = "grow"
op = "raster.calc"
inputs = { c = "@city", s = "@step" }
params = { expression = "c + s" }

[[nodes.body.nodes]]
id = "full"
op = "value.calc"
params = { expression = "1 > 2" }

[nodes.body]
carry = { city = "grow.map" }
collect = { maps = "grow.map" }
until = "full.value"

[[nodes]]
id = "per"
op = "control.each"
inputs = { over = "growth.maps" }

[[nodes.body.nodes]]
id = "twice"
op = "raster.calc"
inputs = { m = "@item" }
params = { expression = "m * 2" }

[nodes.body]
collect = { doubled = "twice.map" }

[[nodes]]
id = "pick"
op = "control.switch"
inputs = { case = "$method", map = "growth.city" }

[[nodes.body.nodes]]
id = "near"
op = "control.group"
inputs = { m = "@map" }

[[nodes.body.nodes.body.nodes]]
id = "half"
op = "raster.calc"
inputs = { m = "@m" }
params = { expression = "m / 2" }

[nodes.body.nodes.body]
outputs = { map = "half.map" }

[[nodes.body.nodes]]
id = "case_3"
op = "control.group"
inputs = { m = "@map" }

[nodes.body.nodes.body]
outputs = { map = "@m" }

[[nodes.body.nodes]]
id = "otherwise"
op = "control.group"
inputs = { m = "@map" }

[nodes.body.nodes.body]
outputs = { map = "@m" }

[outputs.picked]
from = "pick.map"
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        let t = &s.text;
        // a loop: its first value, a list of what it collects, the steps, its end, what it carries
        assert!(t.contains("growth_city = land\n"), "{t}");
        assert!(t.contains("growth_maps = []\nfor step in range(1, int(5) + 1):\n"), "{t}");
        assert!(t.contains("    grow = _calc(") && t.contains("c=growth_city, s=step,"), "{t}");
        // its end, of a value.calc (a helper): the value it gives
        assert!(
            t.contains("    full = _value_calc(expression=\"1 > 2\")\n\n    if full[\"value\"]:  # the loop's end"),
            "{t}"
        );
        assert!(t.contains("    growth_maps.append(grow[\"map\"])\n    growth_city = grow[\"map\"]\n"), "{t}");
        // over a collection: its elements, gathered
        assert!(t.contains("per_elements = _elements(growth_maps)\n"), "{t}");
        assert!(t.contains("for index, (name, item) in enumerate(per_elements, start=1):\n"), "{t}");
        assert!(t.contains("per_doubled = _gather(per_doubled, [k for k, _ in per_elements], \"item\")"), "{t}");
        // a switch: a branch each, its outputs the switch's
        assert!(t.contains("pick_case = _case(method)\n"), "{t}");
        assert!(t.contains("if pick_case == \"near\":\n"), "{t}");
        assert!(t.contains("elif pick_case in (\"case_3\", \"3\"):\n"), "{t}");
        assert!(t.contains("else:\n    # otherwise (control.group)"), "{t}");
        assert!(t.contains("    pick = half[\"map\"]\n    pick_branch = \"near\"\n"), "{t}");
        assert!(t.contains("    otherwise_m = pick_map\n    pick = otherwise_m\n"), "{t}");
        assert!(t.contains("tf.save(pick, OUT / \"picked\")"), "{t}");
        assert!(t.contains("def _elements(v):") && t.contains("def _gather(values, names, column):"));
        // every node translated, the containers too
        assert!(s.left.is_empty(), "{:?}", s.left);
        parses(t);
    }

    #[test]
    fn models_of_species_plans_metrics_and_change() {
        let r = Registry::standard();
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[[nodes]]
id = "a"
op = "nlm.random"

[[nodes]]
id = "b"
op = "nlm.random"

[[nodes]]
id = "env"
op = "stack.of"
inputs = { temp = "a.map", "1_to_2" = "b.map" }

[[nodes]]
id = "occ"
op = "sdm.background"
inputs = { env = "env.stack" }
params = { n = 50 }

[[nodes]]
id = "data"
op = "sdm.prepare"
inputs = { occurrences = "occ.points", env = "env.stack" }
params = { clean = false, folds = 4 }

[[nodes]]
id = "fit"
op = "sdm.fit"
inputs = { records = "data.records" }
params = { model = "glm", C = 0.5 }

[[nodes]]
id = "map"
op = "sdm.maxnet_predict"
inputs = { model = "fit.model", env = "data.env" }

[[nodes]]
id = "plan"
op = "prioritize.optimize"
inputs = { cost = "a.map", features = "env.stack" }
params = { objective = "max_utility", budget = 100, boundary_penalty = 0.1, gap = 0.01 }

[[nodes]]
id = "metrics"
op = "metrics.landscape"
inputs = { map = "a.map" }
params = { type = "diversity", directions = 4 }

[[nodes]]
id = "markov"
op = "markov.fit"
inputs = { t0 = "a.map", t1 = "b.map", steps = 5 }

[[nodes]]
id = "step"
op = "dinamica.step"
"#,
        )
        .unwrap();
        let s = script(&m, &r, None);
        let t = &s.text;
        assert!(t.contains("env = _stack({\"1_to_2\": b, \"temp\": a})"), "{t}");
        assert!(t.contains("occ = tf.sdm.background(env, n=50, seed=1)"), "{t}");
        assert!(
            t.contains("data = tf.sdm.prepare(occ, env, clean=false, folds=4)".replace("false", "False").as_str()),
            "{t}"
        );
        assert!(t.contains("fit = tf.sdm.fit(data, {\"glm\": make_pipeline(StandardScaler(), LogisticRegression(C=0.5, max_iter=1000))})"), "{t}");
        assert!(t.contains("map_ = tf.sdm.predict(fit, env.sel(band=data.predictors), ensemble=None, sd=False).isel(band=0, drop=True)"), "{t}");
        assert!(t.contains("    tf.prioritize.problem(a, env)\n    .add_max_utility_objective(100)\n    .add_boundary_penalties(0.1)\n    .add_binary_decisions()\n    .add_highs_solver(gap=0.01)\n    .solve()\n"), "{t}");
        assert!(
            t.contains(
                "metrics = tf.landscape_metrics(a, level=\"landscape\", directions=4, type=\"diversity metric\")"
            ),
            "{t}"
        );
        assert!(t.contains("markov = tf.simulate.Markov.from_maps(a, b, steps=5)"), "{t}");
        // the allocation: the library runs it as a whole model
        let step = s.left.iter().find(|(id, _, _)| id == "step").unwrap();
        assert!(step.2.contains("tf.simulate.run(t0, t1, drivers, preset=\"dinamica\""), "{}", step.2);
    }
}
