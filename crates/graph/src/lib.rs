//! The model graph of Terraflux.
//!
//! A [`Model`] is a graph of operators: each [`Node`] runs one operator
//! (`op`) on its inputs, which come from the model's [`Input`]s (`$name`),
//! from the outputs of other nodes (`node.port`), from values carried along
//! a loop (`@name`), or are literal numbers; `params` hold the operator's
//! settings and `note` says why they were chosen (Use my data, the templates
//! and the other front-ends write it, so that every automatic decision can be
//! read and changed).
//!
//! Containers hold a [`Body`] of nodes: `control.repeat` runs it once per
//! step, carrying values from one step to the next and collecting others
//! into series.
//!
//! The same graph is written by every front-end (Use my data and the node
//! editor of the application, the library's Python API, a text editor) and
//! run by every engine (one machine or many). It is saved as TOML or JSON
//! ([`Model::load`], [`Model::save`]); [`check`] validates it against the
//! operators' signatures before anything runs.

pub mod bookmarks;
mod check;
mod located;
pub mod old_algebra;
pub mod plots;
mod plugin;
pub mod submodel;
mod types;
pub mod user_node;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

pub use bookmarks::{Place, PlaceView};
pub use check::{Catalog, Issue, Severity, check, script_types};
pub use located::{Located, is_inner, locate, plot_port};
pub use plots::{PLOT_OP, Plot, PlotChart, PlotCompare, PlotGroup, PlotLayer, PlotRgb, PlotShade, PlotView};
pub use plugin::{MAX_FUEL, MAX_RADIUS, plugin_problems};
pub use types::{Access, OpSignature, PortSpec, Type, declared_outputs};
pub use user_node::{UserInput, UserNode, UserOutput, Uses};

/// The container that runs its body once: a group of nodes with its own inputs (`@name` inside) and outputs
/// (`body.outputs`), as submodels become.
pub const GROUP: &str = "control.group";

/// The container that runs its body once for each element of a collection (`over`: the layers of a stack, the
/// items of a series, the rows of a table, the features of vectors, the values of a list): `@item`, `@index` and
/// `@name` inside, its other inputs `@name` as a group's; what it collects gathered (maps a stack of the elements'
/// names, tables one table, the rest a series).
pub const EACH: &str = "control.each";

/// The container that runs one of its branches: groups in its body, the one whose id is its case's value (or
/// `case_<value>` for a number; `otherwise` for the rest); its outputs the branch's, every branch giving the same.
pub const SWITCH: &str = "control.switch";

/// A node that stands for another model file (`params.path`), expanded into a group before a run
/// ([`submodel::expand`]).
pub const SUBMODEL: &str = "control.submodel";

/// A WebAssembly plugin (`params.path`, relative to the model's folder until the model is expanded).
pub const PLUGIN: &str = "plugin.wasm";

/// The operators whose `params.path` is a file: relative to the model's folder in the model file, absolute
/// once the model is expanded to run ([`submodel::expand`]).
pub const FILE_OPS: [&str; 13] = [
    PLUGIN,
    "ml.read",
    "ml.write",
    "raster.read",
    "raster.write",
    "landscape.mspa_tiled",
    "vector.read",
    "vector.write",
    "table.read",
    "table.write",
    "swat.run",
    "swat.load",
    "move.read_tracks",
];

/// Other settings that may name a file (a text naming one; other values are left alone), treated as `path` is.
pub const FILE_SETTINGS: [(&str, &str); 3] = [
    ("services.coastal_vulnerability", "habitats"),
    ("services.habitat_quality", "threats"),
    ("services.pollination", "guilds"),
];

/// The settings of a node that name files: `path` of the [`FILE_OPS`], and the [`FILE_SETTINGS`].
pub fn file_settings(n: &mut Node) -> impl Iterator<Item = &mut String> {
    let op = n.op.clone();
    n.params.iter_mut().filter_map(move |(k, v)| {
        let named =
            (k == "path" && FILE_OPS.contains(&op.as_str())) || FILE_SETTINGS.iter().any(|(o, s)| *o == op && k == s);
        match v {
            serde_json::Value::String(p) if named && !is_sent(p) => Some(p),
            _ => None,
        }
    })
}

/// Whether a path names data that is not a file of this computer's disk: sent to a coordinator
/// (`bundle:<hash>/...`, `blob:<hash>`), or on the web ([`is_remote`]). Such a path is never made relative to the
/// model's folder, nor checked to exist.
pub fn is_sent(path: &str) -> bool {
    path.starts_with("bundle:") || path.starts_with("blob:") || is_remote(path)
}

/// The prefixes of GDAL's virtual file systems that read over the network.
const REMOTE_PREFIXES: [&str; 6] = ["/vsicurl/", "/vsicurl_streaming/", "/vsis3/", "/vsigs/", "/vsiaz/", "/vsiadls/"];

/// Whether a path is data on the web, read by GDAL's network file systems (`/vsicurl/https://...`, `/vsis3/...`),
/// or an address (`https://...`, `s3://...`) that [`remote_path`] makes one.
pub fn is_remote(path: &str) -> bool {
    let p = path.trim();
    REMOTE_PREFIXES.iter().any(|x| p.starts_with(x)) || remote_path(p).is_some()
}

/// The web service a path names in GDAL's own syntax, `WMTS:https://host/WMTSCapabilities.xml,layer=name` (map
/// tiles: a raster), `WFS:https://host/wfs` or `OAPIF:https://host/collections` (features: a vector): "WMTS", "WFS"
/// or "OAPIF" (any case); None for any other path.
pub fn service_of(path: &str) -> Option<&'static str> {
    let p = path.trim();
    ["WMTS", "WFS", "OAPIF"].into_iter().find(|name| {
        let n = name.len();
        let Some(head) = p.get(..n + 1) else { return false };
        let rest = &p[n + 1..];
        head[..n].eq_ignore_ascii_case(name)
            && head.ends_with(':')
            && ["http://", "https://"]
                .iter()
                .any(|s| rest.get(..s.len()).is_some_and(|h| h.eq_ignore_ascii_case(s)) && rest.len() > s.len())
    })
}

/// Whether a path is a web map tile service in GDAL's WMTS syntax (see [`service_of`]).
pub fn is_wmts(path: &str) -> bool {
    service_of(path) == Some("WMTS")
}

/// The path GDAL reads an address by: `https://host/a.tif` as `/vsicurl/https://host/a.tif`, `s3://bucket/a.tif` as
/// `/vsis3/bucket/a.tif`, `gs://bucket/a.tif` as `/vsigs/bucket/a.tif`; a path of GDAL's network file systems as it
/// is. A web service by GDAL's own syntax (`WMTS:https://host/WMTSCapabilities.xml,layer=name`, `WFS:https://...`,
/// `OAPIF:https://...`) is its own path. None for anything else (a file of the disk).
pub fn remote_path(address: &str) -> Option<String> {
    let a = address.trim();
    if service_of(a).is_some() {
        return Some(a.to_string());
    }
    let after = |scheme: &str| {
        let head = a.get(..scheme.len())?;
        (head.eq_ignore_ascii_case(scheme) && a.len() > scheme.len()).then(|| &a[scheme.len()..])
    };
    if REMOTE_PREFIXES.iter().any(|x| a.starts_with(x)) {
        return Some(a.to_string());
    }
    if let Some(rest) = after("https://") {
        return Some(format!("/vsicurl/https://{rest}"));
    }
    if let Some(rest) = after("http://") {
        return Some(format!("/vsicurl/http://{rest}"));
    }
    if let Some(rest) = after("ftp://") {
        return Some(format!("/vsicurl/ftp://{rest}"));
    }
    if let Some(rest) = after("s3://") {
        return Some(format!("/vsis3/{rest}"));
    }
    if let Some(rest) = after("gs://") {
        return Some(format!("/vsigs/{rest}"));
    }
    None
}

/// Make the file paths of the nodes ([`FILE_OPS`]) relative to `dir` (the folder a model is saved in).
pub fn relative_paths(nodes: &mut [Node], dir: &Path) {
    for n in nodes.iter_mut() {
        for p in file_settings(n) {
            if Path::new(p.as_str()).is_absolute() {
                *p = relative_path(Path::new(p.as_str()), dir);
            }
        }
        if let Some(b) = &mut n.body {
            relative_paths(&mut b.nodes, dir);
        }
    }
}

/// Operators renamed, their old names and new ones: a model written with an old name reads with the new.
pub const RENAMED: [(&str, &str); 2] = [("stack.layer", "stack.extract_layer"), ("map.calc", "raster.calc")];

/// The version of the model format this crate reads and writes.
pub const FORMAT: &str = "terraflux/1";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("TOML: {0}")]
    TomlWrite(#[from] toml::ser::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Model(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// A land change model: its inputs, its graph of operators and what it writes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// The format version (`terraflux/1`).
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The request the model answers, in the words of whoever asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// A summary of the conversation that led to the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Who made it: a person, an agent, or both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// The data the model reads, by name (`$name` in the nodes).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, Input>,
    /// The operators, in any order (they run in the order of their dependencies).
    #[serde(default)]
    pub nodes: Vec<Node>,
    /// What the model writes, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outputs: BTreeMap<String, Output>,
    /// The values offered in a form to change a scenario without touching the graph, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    /// Sets of the parameters' values kept by name, to run and compare.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenarios: Vec<Scenario>,
    /// What `terraflux test` checks: outputs against the files of what they should be.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<ModelTest>,
    /// The views of its results kept with it ([`plots`]): what the Viewer shows saved, read by the Document,
    /// the report, the QGIS project and the Python script.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plots: Vec<Plot>,
    /// Where the canvas draws the boxes of what a scope reads besides its nodes (a model's input, a container's
    /// value, a node outside it), moved there: by the scope and the reference ([`place_key`]: `|$land`,
    /// `loop|@step`). Those not given are drawn in a column at the scope's left.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<String, [f32; 2]>,
    /// The notes and frames of the canvas ([`Note`]): for whoever reads the model, never checked nor run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// The places kept by name ([`bookmarks`]): views of the Viewer's map and of the canvas, to go back to (the digit
    /// of a slot goes to one). (Not `places`: that is where the canvas draws boxes.)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<Place>,
}

/// A note of the canvas: a text put somewhere (`at`, graph units), or a frame around nodes (`nodes`: the frame is
/// their boxes' rectangle, so it follows them), its text the frame's title. Of a scope (`scope`: the containers' ids
/// from the top; none, the top level), in a colour (`amber`, `blue`, `green`, `red`, `purple`, `grey`; none: the
/// note's own). Outside the graph: the checks and the runs never see them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Note {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
}

/// The colours a note may have, by name.
pub const NOTE_COLOURS: [&str; 6] = ["amber", "blue", "green", "red", "purple", "grey"];

impl Note {
    /// A frame (around nodes), not a note put somewhere.
    pub fn is_frame(&self) -> bool {
        !self.nodes.is_empty()
    }

    /// The first line of its text: a frame's title.
    pub fn title(&self) -> &str {
        self.text.lines().next().unwrap_or("").trim()
    }
}

impl Model {
    /// The notes and frames of a scope.
    pub fn notes_of<'a>(&'a self, scope: &'a [String]) -> impl Iterator<Item = &'a Note> + 'a {
        self.notes.iter().filter(move |n| n.scope == scope)
    }

    /// A new id for a note: `note1`, `note2`... (`frame1`... for a frame), not taken.
    pub fn new_note_id(&self, frame: bool) -> String {
        let stem = if frame { "frame" } else { "note" };
        (1..).map(|k| format!("{stem}{k}")).find(|id| !self.notes.iter().any(|n| &n.id == id)).unwrap()
    }

    /// A node of a scope renamed: the frames around it follow.
    pub fn notes_renamed(&mut self, scope: &[String], old: &str, new: &str) {
        for n in self.notes.iter_mut().filter(|n| n.scope == scope) {
            for id in n.nodes.iter_mut().filter(|id| *id == old) {
                *id = new.to_string();
            }
        }
    }

    /// The frames' nodes that are no longer in their scope taken off them, the frames left empty taken away (and
    /// the notes of a scope that is gone).
    pub fn tidy_notes(&mut self) {
        let mut notes = std::mem::take(&mut self.notes);
        notes.retain_mut(|n| {
            let Some(nodes) = self.scope(&n.scope) else { return false };
            if n.nodes.is_empty() {
                return true;
            }
            n.nodes.retain(|id| nodes.iter().any(|x| &x.id == id));
            !n.nodes.is_empty()
        });
        self.notes = notes;
    }
}

/// The key of the place of a box of what a scope reads ([`Model::places`]): the scope's containers joined by `/`,
/// `|`, the reference.
pub fn place_key(scope: &[String], reference: &str) -> String {
    format!("{}|{reference}", scope.join("/"))
}

/// A test of a model: a value it gives (`node.port`) against a file of what it should be (relative to the model's
/// folder: a raster, a table, a JSON value, a text), within a tolerance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelTest {
    pub from: String,
    pub expected: String,
    /// The largest difference of a number allowed (default 1e-9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A value of the model offered in a form: an input of a value (`$name`), or a node's setting or literal input
/// (`node.setting`, `container/node.setting`), with what the form needs to show
/// and bound it. None of it changes what the model gives.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    /// What it changes: `$name` or `node.setting` (as [`Model::apply`] takes it).
    pub key: String,
    /// Its name in the form (default: the key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The range a number is chosen in (a slider when both are given), and its step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// The values it takes, when they are a few.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<serde_json::Value>,
    /// What it is and how it acts on the model, for whoever changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

/// A named set of values of the model's parameters (by key, as [`Model::apply`] takes them).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub values: BTreeMap<String, serde_json::Value>,
}

/// Data a model reads: a raster file (one band, or every band), a table, or a value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Input {
    /// One band of a raster file: a map.
    Map {
        path: String,
        /// The band, by name or 0-based index (default: the first).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        band: Option<String>,
        /// A no-data value replacing the file's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nodata: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// What the file stands for, when the model read it in place of a drawn data of a template ("Use my data").
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<Data>,
    },
    /// Every band of a raster file (or the bands named): a stack of maps, e.g. the drivers.
    Stack {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bands: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nodata: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// As the map's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data: Option<Data>,
    },
    /// A number or any structured value (e.g. the seed, a table of demands).
    Value {
        value: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
}

impl Input {
    /// What the input is, as its maker wrote it.
    pub fn note(&self) -> Option<&str> {
        match self {
            Input::Map { note, .. } | Input::Stack { note, .. } | Input::Value { note, .. } => note.as_deref(),
        }
    }

    /// What the file stands for, when it was chosen in place of a data a template draws.
    pub fn data(&self) -> Option<&Data> {
        match self {
            Input::Map { data, .. } | Input::Stack { data, .. } => data.as_ref(),
            Input::Value { .. } => None,
        }
    }

    pub fn set_note(&mut self, text: Option<String>) {
        match self {
            Input::Map { note, .. } | Input::Stack { note, .. } | Input::Value { note, .. } => *note = text,
        }
    }
}

/// Where a node input comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Source {
    /// `$input`, `@carried` or `node.port`.
    Ref(String),
    /// A literal value.
    Literal(serde_json::Value),
}

/// The reference a setting reads instead of holding a value: `"$input"` or `"@carried"` written as the setting,
/// or `{ from = "node.port" }` (any reference: a text such as `"a.b"` stays a text).
pub fn setting_ref(v: &serde_json::Value) -> Option<&str> {
    match v {
        serde_json::Value::String(s) if s.starts_with(['$', '@']) && Ref::parse(s).is_ok() => Some(s),
        serde_json::Value::Object(o) if o.len() == 1 => o.get("from")?.as_str(),
        _ => None,
    }
}

/// [`setting_ref`], to change the reference (a node renamed, a submodel's inputs).
pub fn setting_ref_mut(v: &mut serde_json::Value) -> Option<&mut String> {
    setting_ref(v)?;
    match v {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Object(o) => match o.get_mut("from") {
            Some(serde_json::Value::String(s)) => Some(s),
            _ => None,
        },
        _ => None,
    }
}

/// A reference parsed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ref {
    /// `$name`: an input of the model.
    Input(String),
    /// `@name`: a value carried along the loop of the enclosing container (or `@step`).
    Carried(String),
    /// `node.port`: an output of a node.
    Port { node: String, port: String },
}

impl Ref {
    pub fn parse(s: &str) -> Result<Ref> {
        let bad = || Error::Model(format!("{s:?} is not a reference ($input, @carried or node.port)"));
        if let Some(name) = s.strip_prefix('$') {
            return if valid_id(name) { Ok(Ref::Input(name.to_string())) } else { Err(bad()) };
        }
        if let Some(name) = s.strip_prefix('@') {
            return if valid_id(name) { Ok(Ref::Carried(name.to_string())) } else { Err(bad()) };
        }
        let (node, port) = s.split_once('.').ok_or_else(bad)?;
        if valid_id(node) && valid_id(port) {
            Ok(Ref::Port { node: node.to_string(), port: port.to_string() })
        } else {
            Err(bad())
        }
    }
}

impl std::fmt::Display for Ref {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ref::Input(n) => write!(f, "${n}"),
            Ref::Carried(n) => write!(f, "@{n}"),
            Ref::Port { node, port } => write!(f, "{node}.{port}"),
        }
    }
}

/// Names of inputs, nodes and ports: a letter or `_`, then letters, digits, `_` or `-`.
pub fn valid_id(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(x) if x.is_ascii_alphabetic() || x == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '-')
}

/// Names of the inputs an operator takes by any name (a stack's layers, map algebra's variables): letters,
/// digits, `_` or `-`, a digit first too (`1_to_2`, a transition's layer).
pub fn valid_port(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|x| x.is_ascii_alphanumeric() || x == '_' || x == '-')
}

/// One operator of the graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    /// The operator (`markov.fit`, `woe.probability`, `control.repeat`...).
    pub op: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, Source>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub params: serde_json::Map<String, serde_json::Value>,
    /// Why the node is there or why its settings (written by Use my data, the templates and the assistants).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The record of the choice, beside the note: why this operator and these settings, the references it rests
    /// on (papers, methods, the operator's documentation), its assumptions, and the alternatives considered and
    /// set aside (and why). None of them changes what the node gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<String>,
    /// This node stands for a data of the user's (the template draws it, a `raster.read` of the user's file
    /// takes its place). Part of the record: none of it changes what the node gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Data>,
    /// The nodes of a container.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Body>,
    /// Where the node editor draws it (its scope's coordinates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f32; 2]>,
    /// Reroute points of the wires this node reads, by input port: where the node editor draws each wire through
    /// (its scope's coordinates, from the output to the input). Drawing only: the engine ignores them, and they
    /// go with the connection (none when the port reads nothing).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wires: BTreeMap<String, Vec<[f32; 2]>>,
    /// The width its box was given in the node editor (dragged by its right edge); never narrower than its
    /// texts need. None: as wide as they need.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    /// Turned off without being taken away: it does not run, each of its outputs the first of its inputs of the
    /// same type (a filter left out passes its map on), the others missing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
    /// Its result frozen: its outputs kept on disk next to the model (`<model>.frozen/<id>/`) and used instead of
    /// running it, in later sessions too, until it is thawed (a top-level node). What only it reads does not run
    /// either.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub frozen: bool,
    /// Settings its box in the node editor always shows (beyond those it chooses itself), and those it never shows
    /// folded (they stay in the settings panel). Drawing only: the engine ignores them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// A group that is a node of the user's library: the name and version it was made from, what it takes and
    /// gives (its body a copy of that version's: see [`user_node`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<Uses>,
}

impl Node {
    pub fn new(id: &str, op: &str) -> Self {
        Node {
            id: id.to_string(),
            op: op.to_string(),
            inputs: BTreeMap::new(),
            params: serde_json::Map::new(),
            note: None,
            why: None,
            refs: Vec::new(),
            assumptions: Vec::new(),
            alternatives: Vec::new(),
            data: None,
            body: None,
            pos: None,
            wires: BTreeMap::new(),
            width: None,
            bypass: false,
            frozen: false,
            shown: Vec::new(),
            hidden: Vec::new(),
            uses: None,
        }
    }

    /// The node with an input from a reference.
    pub fn input(mut self, port: &str, reference: &str) -> Self {
        self.inputs.insert(port.to_string(), Source::Ref(reference.to_string()));
        self
    }

    /// The node with a literal input.
    pub fn literal(mut self, port: &str, value: impl Into<serde_json::Value>) -> Self {
        self.inputs.insert(port.to_string(), Source::Literal(value.into()));
        self
    }

    pub fn param(mut self, name: &str, value: impl Into<serde_json::Value>) -> Self {
        self.params.insert(name.to_string(), value.into());
        self
    }

    pub fn note(mut self, note: &str) -> Self {
        self.note = Some(note.to_string());
        self
    }

    pub fn why(mut self, why: &str) -> Self {
        self.why = Some(why.to_string());
        self
    }

    /// The node without its record (the note, why, references, assumptions, alternatives, data): what counts for
    /// its outputs.
    pub fn unrecorded(&self) -> Node {
        let mut n = self.clone();
        n.note = None;
        n.why = None;
        n.refs.clear();
        n.assumptions.clear();
        n.alternatives.clear();
        n.data = None;
        n
    }

    /// The node standing for a data of the user's.
    pub fn data(mut self, data: Data) -> Self {
        self.data = Some(data);
        self
    }

    pub fn body(mut self, body: Body) -> Self {
        self.body = Some(body);
        self
    }
}

/// What a data of the user's is, for the node that stands for it:
/// `data = { what = "a land use map, the first date", kind = "classes", classes = { 1 = "forest", 2 = "agriculture" } }`.
/// The classes are written with the code as the key (a bare `1 = "forest"` in TOML, `"1": "forest"` in JSON: both
/// formats name keys with text, so the code is parsed back to a whole number when read).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Data {
    /// The data in a phrase ("a map of forest (1) and the rest (0)").
    pub what: String,
    pub kind: DataKind,
    /// The classes the method expects, by code, with their names (empty: not given).
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        serialize_with = "classes_out",
        deserialize_with = "classes_in"
    )]
    pub classes: BTreeMap<i64, String>,
    /// For values: what they are expected to be ("1 or more", "metres").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<String>,
}

/// The kinds of data a node can stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DataKind {
    /// A map of whole class codes (a land use map).
    Classes,
    /// A map of values (a cost, an elevation, a probability).
    Values,
    /// A map of yes and no (1 and 0).
    Mask,
    /// A stack of layers (the drivers).
    Stack,
    /// A multispectral image (a stack of bands: blue, green, red, nir, swir1, swir2): the bands' roles and the
    /// reflectance's scale are set by Use my data.
    Image,
    /// Points with a class each (the samples a classifier learns from): a file of features with a column of the
    /// class, or a table of x, y and the class. Use my data reads them; they have no grid.
    Points,
    /// Polygons (parcels, reference objects): a file of features GDAL reads. Use my data reads them; they have no
    /// grid, and are put on the image's coordinate system by what reads them.
    Polygons,
}

impl DataKind {
    pub const ALL: [DataKind; 7] = [
        DataKind::Classes,
        DataKind::Values,
        DataKind::Mask,
        DataKind::Stack,
        DataKind::Image,
        DataKind::Points,
        DataKind::Polygons,
    ];

    /// The kind as it is written in the model file.
    pub fn name(self) -> &'static str {
        match self {
            DataKind::Classes => "classes",
            DataKind::Values => "values",
            DataKind::Mask => "mask",
            DataKind::Stack => "stack",
            DataKind::Image => "image",
            DataKind::Points => "points",
            DataKind::Polygons => "polygons",
        }
    }

    pub fn parse(s: &str) -> Option<DataKind> {
        Self::ALL.into_iter().find(|k| k.name() == s.trim().to_lowercase())
    }
}

impl Data {
    pub fn new(what: &str, kind: DataKind) -> Data {
        Data { what: what.to_string(), kind, classes: BTreeMap::new(), expect: None }
    }

    /// The data with the classes it expects, by code.
    pub fn classes(mut self, classes: &[(i64, &str)]) -> Data {
        self.classes = classes.iter().map(|(k, v)| (*k, v.to_string())).collect();
        self
    }

    /// The data with what its values are expected to be.
    pub fn expect(mut self, expect: &str) -> Data {
        self.expect = Some(expect.to_string());
        self
    }

    /// The data in a line: `a land use map (classes, 1 forest · 2 agriculture)`.
    pub fn summary(&self) -> String {
        let mut parts = vec![self.kind.name().to_string()];
        if !self.classes.is_empty() {
            parts.push(self.classes_line());
        }
        parts.extend(self.expect.clone());
        format!("{} ({})", self.what, parts.join(", "))
    }

    /// The classes in a line: `1 forest · 2 agriculture`.
    pub fn classes_line(&self) -> String {
        self.classes.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(" \u{b7} ")
    }

    /// The classes a line each, `1 = forest` (what the Node pane edits).
    pub fn classes_lines(&self) -> String {
        self.classes.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join("\n")
    }

    /// The classes of lines `1 = forest` (or `1 forest`, or `1: forest`); a line that is no code and name is an
    /// error naming it.
    pub fn parse_classes(text: &str) -> std::result::Result<BTreeMap<i64, String>, String> {
        let mut out = BTreeMap::new();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (code, name) = line
                .split_once(['=', ':'])
                .or_else(|| line.split_once(char::is_whitespace))
                .ok_or_else(|| format!("{line:?}: write a code and a name, `1 = forest`"))?;
            let code: i64 = code.trim().parse().map_err(|_| format!("{line:?}: the code is a whole number"))?;
            let name = name.trim();
            if name.is_empty() {
                return Err(format!("{line:?}: the class has no name"));
            }
            out.insert(code, name.to_string());
        }
        Ok(out)
    }

    /// What is wrong with it, in words (the model check's warnings).
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.what.trim().is_empty() {
            out.push("`data` says nothing of what it is (`what` is empty)".to_string());
        }
        if !self.classes.is_empty() && !matches!(self.kind, DataKind::Classes | DataKind::Mask) {
            out.push(format!("`data` of kind {:?} has classes: only classes and mask have them", self.kind.name()));
        }
        if self.classes.values().any(|v| v.trim().is_empty()) {
            out.push("a class of `data` has no name".to_string());
        }
        out
    }
}

fn classes_out<S: serde::Serializer>(c: &BTreeMap<i64, String>, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.collect_map(c.iter().map(|(k, v)| (k.to_string(), v)))
}

fn classes_in<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<BTreeMap<i64, String>, D::Error> {
    let text: BTreeMap<String, String> = BTreeMap::deserialize(d)?;
    text.into_iter()
        .map(|(k, v)| {
            k.trim()
                .parse::<i64>()
                .map(|k| (k, v))
                .map_err(|_| serde::de::Error::custom(format!("the class code {k:?} is not a whole number")))
        })
        .collect()
}

/// The nodes of a container and the values it carries along its loop.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Body {
    #[serde(default)]
    pub nodes: Vec<Node>,
    /// `@name` -> the reference giving its value for the next step (its first value is the container's input
    /// of the same name).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub carry: BTreeMap<String, String>,
    /// Output name -> the reference whose value at every step is collected into a series.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub collect: BTreeMap<String, String>,
    /// Output name -> the reference giving it (a group's outputs).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outputs: BTreeMap<String, String>,
    /// The order a group's outputs are shown in (its box's ports, the panel): output names; those not listed come
    /// after, by name. Only for show: a file without it (or an older version, which ignores it) reads the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// A loop's end (control.repeat): a reference to a yes-or-no value; when it is true at the end of a step, the
    /// loop ends there, that step neither collected nor carried (a model that stops, as CLUMondo when a year has
    /// no solution).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
}

/// A value the model writes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Output {
    /// The reference written (`node.port`).
    pub from: String,
    /// The file (relative to the output folder; default: the output's name and the usual extension).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The cell type of rasters (`u8`, `i32`, `f32`...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dtype: Option<String>,
    /// One layer of a stack (or of rasters, or a step of a series) written alone: its name or 0-based number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

impl Body {
    /// The names of the outputs in the order they are shown: those of `order` that exist, then the others by name.
    pub fn output_names(&self) -> Vec<&String> {
        let mut names: Vec<&String> = Vec::with_capacity(self.outputs.len());
        for k in &self.order {
            if let Some((k, _)) = self.outputs.get_key_value(k)
                && !names.contains(&k)
            {
                names.push(k);
            }
        }
        names.extend(self.outputs.keys().filter(|k| !names.contains(k)).collect::<Vec<_>>());
        names
    }

    /// The outputs (name, reference) in the order they are shown ([`Body::output_names`]).
    pub fn outputs_in_order(&self) -> Vec<(&String, &String)> {
        self.output_names().into_iter().map(|k| (k, &self.outputs[k])).collect()
    }
}

impl Model {
    pub fn new(name: &str) -> Self {
        Model {
            format: FORMAT.to_string(),
            name: Some(name.to_string()),
            description: None,
            request: None,
            summary: None,
            author: None,
            inputs: BTreeMap::new(),
            nodes: Vec::new(),
            outputs: BTreeMap::new(),
            parameters: Vec::new(),
            scenarios: Vec::new(),
            tests: Vec::new(),
            plots: Vec::new(),
            places: BTreeMap::new(),
            notes: Vec::new(),
            bookmarks: Vec::new(),
        }
    }

    /// The model with a scenario's values (by its name).
    pub fn with_scenario(&self, name: &str) -> Result<Model> {
        let s = self.scenarios.iter().find(|s| s.name == name).ok_or_else(|| {
            let known: Vec<&str> = self.scenarios.iter().map(|s| s.name.as_str()).collect();
            Error::Model(format!("no scenario {name:?} (the model's: {})", known.join(", ")))
        })?;
        let mut m = self.clone();
        m.apply(&s.values)?;
        Ok(m)
    }

    /// Read a model from TOML (`.toml`) or JSON (any other extension).
    pub fn load(path: impl AsRef<Path>) -> Result<Model> {
        Ok(Model::load_noting(path)?.0)
    }

    /// Read a model, and what of it written by an older Terraflux was brought up to date ([`Model::upgrade`]).
    pub fn load_noting(path: impl AsRef<Path>) -> Result<(Model, Vec<String>)> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)?;
        let toml = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml"));
        let mut m: Model = if toml { toml::from_str(&text)? } else { serde_json::from_str(&text)? };
        m.check_format()?;
        let notes = m.upgrade();
        Ok((m, notes))
    }

    /// Read a model and expand its submodels (to run it).
    pub fn load_expanded(path: impl AsRef<Path>) -> Result<Model> {
        let path = path.as_ref();
        let mut m = Model::load(path)?;
        submodel::expand(&mut m, path.parent().unwrap_or(Path::new("")))?;
        Ok(m)
    }

    /// Write a model as TOML (`.toml`) or JSON (any other extension).
    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let text = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml")) {
            self.to_toml()?
        } else {
            self.to_json()?
        };
        std::fs::write(path, text)?;
        Ok(())
    }

    pub fn from_toml(text: &str) -> Result<Model> {
        let mut m: Model = toml::from_str(text)?;
        m.check_format()?;
        m.upgrade();
        Ok(m)
    }

    pub fn from_json(text: &str) -> Result<Model> {
        let mut m: Model = serde_json::from_str(text)?;
        m.check_format()?;
        m.upgrade();
        Ok(m)
    }

    /// A model written by an older Terraflux brought up to date (done when a model is read): the operators
    /// renamed by their new names; map algebra in the language's one syntax ([`old_algebra`]), told in the notes
    /// returned; what read a `raster.read`'s `map` or `stack` (the same rasters on disk as its `raster`, which
    /// feeds what takes a map, its band chosen, or a stack) reads its `raster`; the `view.plot` nodes are Plots
    /// ([`Model::plots_from_nodes`]).
    pub fn upgrade(&mut self) -> Vec<String> {
        // the operators renamed: their new names
        fn rename(nodes: &mut [Node]) {
            for n in nodes {
                if let Some((_, new)) = RENAMED.iter().find(|(old, _)| *old == n.op) {
                    n.op = new.to_string();
                }
                if let Some(b) = &mut n.body {
                    rename(&mut b.nodes);
                }
            }
        }
        rename(&mut self.nodes);
        fn algebra(nodes: &mut [Node], notes: &mut Vec<String>) {
            for n in nodes {
                for (op, setting, script) in old_algebra::SETTINGS {
                    if n.op != op {
                        continue;
                    }
                    let Some(serde_json::Value::String(text)) = n.params.get_mut(setting) else { continue };
                    let new =
                        if script { old_algebra::upgrade_script(text) } else { old_algebra::upgrade_expression(text) };
                    if let Some(new) = new {
                        notes.push(format!(
                            "node {:?}: its {setting} was in map algebra's old syntax, written now as Python's: {}",
                            n.id,
                            new.trim()
                        ));
                        *text = new;
                    }
                }
                if let Some(b) = &mut n.body {
                    algebra(&mut b.nodes, notes);
                }
            }
        }
        let mut notes = Vec::new();
        algebra(&mut self.nodes, &mut notes);
        self.read_raster();
        // the view.plot nodes: Plots
        notes.extend(self.plots_from_nodes());
        notes
    }

    /// What read a `raster.read`'s `map` or `stack` reads its `raster`.
    fn read_raster(&mut self) {
        fn ids(nodes: &[Node], read: &mut BTreeSet<String>, other: &mut BTreeSet<String>) {
            for n in nodes {
                if n.op == "raster.read" {
                    read.insert(n.id.clone())
                } else {
                    other.insert(n.id.clone())
                };
                if let Some(b) = &n.body {
                    ids(&b.nodes, read, other);
                }
            }
        }
        fn fix(r: &mut String, read: &BTreeSet<String>) {
            if let Some((node, port)) = r.split_once('.')
                && (port == "map" || port == "stack")
                && read.contains(node)
            {
                *r = format!("{node}.raster");
            }
        }
        fn walk(nodes: &mut [Node], read: &BTreeSet<String>) {
            for n in nodes {
                for s in n.inputs.values_mut() {
                    if let Source::Ref(r) = s {
                        fix(r, read);
                    }
                }
                if let Some(b) = &mut n.body {
                    walk(&mut b.nodes, read);
                    b.carry
                        .values_mut()
                        .chain(b.collect.values_mut())
                        .chain(b.outputs.values_mut())
                        .for_each(|r| fix(r, read));
                    if let Some(u) = &mut b.until {
                        fix(u, read);
                    }
                }
            }
        }
        let (mut read, mut other) = (BTreeSet::new(), BTreeSet::new());
        ids(&self.nodes, &mut read, &mut other);
        // (an id of a raster.read here and of another node there: left as it is)
        read.retain(|id| !other.contains(id));
        if read.is_empty() {
            return;
        }
        walk(&mut self.nodes, &read);
        for o in self.outputs.values_mut() {
            fix(&mut o.from, &read);
        }
    }

    pub fn to_toml(&self) -> Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    fn check_format(&self) -> Result<()> {
        if self.format != FORMAT {
            return Err(Error::Model(format!(
                "this model is in format {:?}; this version of Terraflux reads {FORMAT:?}",
                self.format
            )));
        }
        Ok(())
    }

    /// The node of an id at the top level.
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The nodes of a scope: the top level (an empty path) or the body of the container at a path of ids.
    pub fn scope(&self, path: &[String]) -> Option<&Vec<Node>> {
        let mut nodes = &self.nodes;
        for id in path {
            nodes = &nodes.iter().find(|n| &n.id == id)?.body.as_ref()?.nodes;
        }
        Some(nodes)
    }

    pub fn scope_mut(&mut self, path: &[String]) -> Option<&mut Vec<Node>> {
        let mut nodes = &mut self.nodes;
        for id in path {
            nodes = &mut nodes.iter_mut().find(|n| &n.id == id)?.body.as_mut()?.nodes;
        }
        Some(nodes)
    }

    /// The value a key of `apply` has now: a value input (`$name`), or a node's setting or literal input
    /// (`node.setting`, `container/node.setting`).
    pub fn setting(&self, key: &str) -> Option<&serde_json::Value> {
        if let Some(name) = key.strip_prefix('$') {
            return match self.inputs.get(name)? {
                Input::Value { value, .. } => Some(value),
                _ => None,
            };
        }
        let (path, name) = key.rsplit_once('.')?;
        let mut parts = path.split('/');
        let first = parts.next()?;
        let mut node = self.nodes.iter().find(|n| n.id == first)?;
        for id in parts {
            node = node.body.as_ref()?.nodes.iter().find(|n| n.id == id)?;
        }
        match node.inputs.get(name) {
            Some(Source::Literal(v)) => Some(v),
            _ => node.params.get(name),
        }
    }

    /// The node of a path of ids (`simulation/allocate`: a node of a container's body).
    pub fn node_mut(&mut self, path: &str) -> Option<&mut Node> {
        let mut parts = path.split('/');
        let mut node = self.nodes.iter_mut().find(|n| Some(n.id.as_str()) == parts.clone().next())?;
        parts.next();
        for id in parts {
            node = node.body.as_mut()?.nodes.iter_mut().find(|n| n.id == id)?;
        }
        Some(node)
    }

    /// Change the model for one run of a batch: `$input` sets a value input (or the path of a file input);
    /// `node.name` (`node/inner.name` in a body) sets the literal input of that name, else the setting.
    pub fn apply(&mut self, overrides: &BTreeMap<String, serde_json::Value>) -> Result<()> {
        for (key, value) in overrides {
            if let Some(name) = key.strip_prefix('$') {
                let input = self.inputs.get_mut(name).ok_or_else(|| Error::Model(format!("no input ${name}")))?;
                match input {
                    Input::Value { value: v, .. } => *v = value.clone(),
                    Input::Map { path, .. } | Input::Stack { path, .. } => {
                        *path = value
                            .as_str()
                            .ok_or_else(|| Error::Model(format!("${name} is a file: give its path")))?
                            .to_string();
                    }
                }
                continue;
            }
            let (path, name) =
                key.rsplit_once('.').ok_or_else(|| Error::Model(format!("{key:?}: give $input or node.setting")))?;
            let node = self.node_mut(path).ok_or_else(|| Error::Model(format!("{key:?}: no node {path:?}")))?;
            match node.inputs.get_mut(name) {
                Some(Source::Literal(v)) => *v = value.clone(),
                Some(Source::Ref(r)) => {
                    return Err(Error::Model(format!("{key:?}: the input comes from {r}, not a value")));
                }
                None => {
                    node.params.insert(name.to_string(), value.clone());
                }
            }
        }
        Ok(())
    }
}

/// `path` relative to `dir` when they share a root (with `..` where needed), else as it is; with forward
/// slashes, as the model file stores paths. On Windows the comparison ignores case.
pub fn relative_path(path: &Path, dir: &Path) -> String {
    let p: Vec<_> = path.components().collect();
    let d: Vec<_> = dir.components().collect();
    let same = |a: &std::path::Component, b: &std::path::Component| {
        if cfg!(windows) {
            a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
        } else {
            a == b
        }
    };
    let common = p.iter().zip(&d).take_while(|(a, b)| same(a, b)).count();
    let s = if common == 0 {
        path.to_string_lossy().into_owned()
    } else {
        let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), d.len() - common).collect();
        parts.extend(p[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
        parts.join("/")
    };
    s.replace('\\', "/")
}

/// The order to run nodes in: each after the nodes it depends on in the same scope (an error on a cycle).
///
/// `deps(node)` gives the ids, in the same scope, that the node depends on.
pub fn order(nodes: &[Node], deps: impl Fn(&Node) -> Vec<String>) -> Result<Vec<&Node>> {
    let index: std::collections::HashMap<&str, usize> =
        nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let mut state = vec![0u8; nodes.len()]; // 0 new, 1 visiting, 2 done
    let mut out = Vec::with_capacity(nodes.len());
    // depth first without recursion (chains of any length): each node with its dependencies left to visit
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();
    for start in 0..nodes.len() {
        if state[start] != 0 {
            continue;
        }
        let deps_of = |i: usize| -> Vec<usize> {
            let mut d: Vec<usize> = deps(&nodes[i]).iter().filter_map(|d| index.get(d.as_str()).copied()).collect();
            d.reverse();
            d
        };
        state[start] = 1;
        stack.push((start, deps_of(start)));
        while let Some((i, todo)) = stack.last_mut() {
            match todo.pop() {
                Some(j) => match state[j] {
                    2 => {}
                    1 => return Err(Error::Model(format!("the graph has a cycle through node {:?}", nodes[j].id))),
                    _ => {
                        state[j] = 1;
                        let d = deps_of(j);
                        stack.push((j, d));
                    }
                },
                None => {
                    let i = *i;
                    state[i] = 2;
                    out.push(&nodes[i]);
                    stack.pop();
                }
            }
        }
    }
    Ok(out)
}

/// Every reference a node uses, its body's included (those to the body's own nodes and carried values too).
pub fn references(node: &Node) -> Vec<String> {
    let mut out: Vec<String> = node
        .inputs
        .values()
        .filter_map(|s| match s {
            Source::Ref(r) => Some(r.clone()),
            Source::Literal(_) => None,
        })
        .collect();
    out.extend(node.params.values().filter_map(setting_ref).map(String::from));
    if let Some(b) = &node.body {
        for n in &b.nodes {
            out.extend(references(n));
        }
        out.extend(b.carry.values().cloned());
        out.extend(b.collect.values().cloned());
        out.extend(b.outputs.values().cloned());
    }
    out
}

/// The ids of the nodes of `scope` that a node depends on: the nodes its references (its body's
/// included) name, when they are in that scope and not in its own body.
pub fn dependencies(node: &Node, scope: &[Node]) -> Vec<String> {
    dependencies_among(node, &ids(scope))
}

/// The ids of a scope's nodes, to find the dependencies of many of its nodes ([`dependencies_among`]) in time
/// proportional to their references.
pub fn ids(scope: &[Node]) -> std::collections::HashSet<&str> {
    scope.iter().map(|n| n.id.as_str()).collect()
}

/// [`dependencies`], the scope given by its ids.
pub fn dependencies_among(node: &Node, scope: &std::collections::HashSet<&str>) -> Vec<String> {
    let own: std::collections::HashSet<&str> =
        node.body.as_ref().map(|b| b.nodes.iter().map(|n| n.id.as_str()).collect()).unwrap_or_default();
    let mut out = Vec::new();
    for r in references(node) {
        if let Ok(Ref::Port { node: id, .. }) = Ref::parse(&r)
            && !own.contains(id.as_str())
            && scope.contains(id.as_str())
            && !out.contains(&id)
        {
            out.push(id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_of_a_groups_outputs_is_kept_in_the_file_and_optional() {
        let mut b = Body {
            nodes: vec![Node::new("a", "nlm.random")],
            outputs: [("x", "a.map"), ("y", "a.map"), ("z", "a.map")].map(|(k, v)| (k.into(), v.into())).into(),
            ..Default::default()
        };
        let names = |b: &Body| b.output_names().into_iter().cloned().collect::<Vec<_>>();
        assert_eq!(names(&b), ["x", "y", "z"], "by name without an order");
        // an order that lists some: those first, the others by name; an unknown name and a repeat left out
        b.order = vec!["z".into(), "gone".into(), "z".into()];
        assert_eq!(names(&b), ["z", "x", "y"]);
        let mut m = Model::new("ordered");
        m.nodes.push(Node::new("g", GROUP).body(b));
        let text = m.to_toml().unwrap();
        assert!(text.contains("order = ["), "{text}");
        let back: Model = toml::from_str(&text).unwrap();
        assert_eq!(names(back.node("g").unwrap().body.as_ref().unwrap()), ["z", "x", "y"]);
        // a file without it (every file before, every older version's) reads the same, and none is written
        m.nodes[0].body.as_mut().unwrap().order.clear();
        let text = m.to_toml().unwrap();
        assert!(!text.contains("order = "), "{text}");
        let back: Model = toml::from_str(&text).unwrap();
        assert_eq!(names(back.node("g").unwrap().body.as_ref().unwrap()), ["x", "y", "z"]);
    }

    #[test]
    fn the_notes_and_frames_are_kept_with_the_model() {
        let mut m = Model::new("noted");
        m.nodes.push(Node::new("a", "nlm.random"));
        m.nodes.push(Node::new("b", "nlm.random"));
        m.notes.push(Note {
            id: m.new_note_id(false),
            text: "Read me first\nthen run".into(),
            at: Some([10.0, -20.0]),
            ..Default::default()
        });
        m.notes.push(Note {
            id: m.new_note_id(true),
            text: "Inputs".into(),
            colour: Some("blue".into()),
            nodes: vec!["a".into(), "b".into()],
            ..Default::default()
        });
        let text = m.to_toml().unwrap();
        assert!(text.contains("[[notes]]"), "{text}");
        let back = Model::from_toml(&text).unwrap();
        assert_eq!(back.notes, m.notes);
        assert_eq!(back.notes[0].id, "note1");
        assert_eq!(back.notes[1].id, "frame1");
        assert!(back.notes[1].is_frame() && back.notes[1].title() == "Inputs");
        assert_eq!(back.notes_of(&[]).count(), 2);
        // a node renamed: its frame follows; one deleted: taken off it; the last deleted: the frame gone
        m.notes_renamed(&[], "a", "land");
        assert_eq!(m.notes[1].nodes, ["land", "b"]);
        m.nodes.retain(|n| n.id == "b");
        m.tidy_notes();
        assert_eq!(m.notes[1].nodes, ["b"]);
        m.nodes.clear();
        m.tidy_notes();
        assert_eq!(m.notes.len(), 1, "the note put somewhere stays");
    }

    #[test]
    fn addresses_are_read_by_gdals_network_file_systems() {
        for (given, path) in [
            ("https://host.org/a/b.tif", "/vsicurl/https://host.org/a/b.tif"),
            ("  http://127.0.0.1:80/b.tif?x=1 ", "/vsicurl/http://127.0.0.1:80/b.tif?x=1"),
            ("HTTPS://Host.org/b.tif", "/vsicurl/https://Host.org/b.tif"),
            ("ftp://host/b.tif", "/vsicurl/ftp://host/b.tif"),
            ("s3://bucket/dir/b.tif", "/vsis3/bucket/dir/b.tif"),
            ("gs://bucket/b.tif", "/vsigs/bucket/b.tif"),
            ("/vsicurl/https://host/b.tif", "/vsicurl/https://host/b.tif"),
            ("/vsis3/bucket/b.tif", "/vsis3/bucket/b.tif"),
            (
                " WMTS:https://host.org/WMTSCapabilities.xml,layer=a,tilematrixset=b ",
                "WMTS:https://host.org/WMTSCapabilities.xml,layer=a,tilematrixset=b",
            ),
            ("wmts:http://127.0.0.1:80/c.xml", "wmts:http://127.0.0.1:80/c.xml"),
            ("WFS:https://host.org/wfs?SERVICE=WFS", "WFS:https://host.org/wfs?SERVICE=WFS"),
            ("OAPIF:https://host.org/collections", "OAPIF:https://host.org/collections"),
        ] {
            assert_eq!(remote_path(given).as_deref(), Some(path), "{given}");
            assert!(is_remote(given) && is_sent(given), "{given}");
        }
        // files of the disk, and addresses with nothing after the scheme
        for local in [
            "data/b.tif",
            "C:\\data\\b.tif",
            "/home/me/b.tif",
            "https://",
            "s3://",
            "",
            "bundle:ab/c.tif",
            "WMTS:",
            "WMTS:c.xml",
            "WMTS:https://",
            "WFS:data.gml",
            "OAPIF:",
        ] {
            assert_eq!(remote_path(local), None, "{local}");
            assert!(!is_remote(local), "{local}");
        }
        assert!(is_sent("bundle:ab/c.tif") && is_sent("blob:ab") && !is_sent("data/b.tif"));
    }

    #[test]
    fn the_path_of_a_fitted_model_file_is_a_file_of_the_model() {
        for op in ["ml.write", "ml.read"] {
            let mut n = Node::new("m", op).param("path", "scene_model.json");
            assert_eq!(file_settings(&mut n).count(), 1, "{op}'s path is a file");
        }
        let dir = std::env::temp_dir().join("tf_ml_files");
        let mut nodes = vec![Node::new("w", "ml.write").param("path", "scene_model.json")];
        for p in file_settings(&mut nodes[0]) {
            *p = dir.join(p.as_str()).to_string_lossy().into_owned();
        }
        relative_paths(&mut nodes, &dir);
        assert_eq!(nodes[0].params["path"], "scene_model.json");
    }

    #[test]
    fn a_remote_path_is_left_as_it_is_by_the_model() {
        let url = "/vsicurl/https://host.org/b.tif";
        let mut nodes = vec![Node::new("r", "raster.read").param("path", url)];
        let dir = Path::new("models");
        relative_paths(&mut nodes, dir);
        assert_eq!(nodes[0].params["path"], url);
        assert_eq!(file_settings(&mut nodes[0]).count(), 0, "not a file to move");
    }

    #[test]
    fn a_raster_reads_map_and_stack_as_raster() {
        let m = Model::from_toml(
            r#"
format = "terraflux/1"

[[nodes]]
id = "land"
op = "raster.read"
params = { path = "land.tif", band = "1997" }

[[nodes]]
id = "calc"
op = "map.calc"
inputs = { a = "land.map", b = "land.stack", c = "other.map" }

[[nodes]]
id = "other"
op = "map.calc"

[outputs.out]
from = "land.map"
"#,
        )
        .unwrap();
        let calc = m.node("calc").unwrap();
        assert_eq!(calc.inputs["a"], Source::Ref("land.raster".into()));
        assert_eq!(calc.inputs["b"], Source::Ref("land.raster".into()));
        assert_eq!(calc.inputs["c"], Source::Ref("other.map".into()), "another node's map is its own");
        assert_eq!(m.outputs["out"].from, "land.raster");
    }

    #[test]
    fn a_map_calc_of_before_is_a_raster_calc_in_python_s_syntax() {
        let mut m: Model = toml::from_str(
            r#"
format = "terraflux/1"

[[nodes]]
id = "calc"
op = "map.calc"
params = { expression = "if a > 2 then 1 else null" }

[[nodes]]
id = "loop"
op = "control.repeat"
[nodes.body]
[[nodes.body.nodes]]
id = "keep"
op = "table.filter"
params = { expression = "area > 10 && class != 3" }

[[nodes]]
id = "new"
op = "raster.calc"
params = { expression = "out x = a ** 2" }
"#,
        )
        .unwrap();
        let notes = m.upgrade();
        let calc = m.node("calc").unwrap();
        assert_eq!(calc.op, "raster.calc");
        assert_eq!(calc.params["expression"], "1 if a > 2 else None");
        let keep = &m.node("loop").unwrap().body.as_ref().unwrap().nodes[0];
        assert_eq!(keep.params["expression"], "area > 10 and class != 3");
        assert_eq!(m.node("new").unwrap().params["expression"], "out x = a ** 2");
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].starts_with("node \"calc\": its expression was in map algebra's old syntax"), "{notes:?}");
    }

    #[test]
    fn a_data_of_kind_polygons_round_trips() {
        let mut m = Model::new("parcels");
        let d = Data::new("parcels: polygons of the lots", DataKind::Polygons);
        m.nodes.push(Node::new("parcels", "vector.grid_zones").input("map", "$c").data(d.clone()));
        assert_eq!(DataKind::parse(" Polygons"), Some(DataKind::Polygons));
        assert!(DataKind::ALL.contains(&DataKind::Polygons));
        let toml = m.to_toml().unwrap();
        assert!(toml.contains("kind = \"polygons\""), "{toml}");
        assert_eq!(Model::from_toml(&toml).unwrap().nodes[0].data, Some(d));
    }

    #[test]
    fn a_data_of_kind_image_round_trips() {
        let mut m = Model::new("img");
        let d = Data::new("a multispectral image", DataKind::Image);
        m.nodes.push(Node::new("image", "nlm.image").input("classes", "$c").data(d.clone()));
        assert_eq!(DataKind::parse("Image"), Some(DataKind::Image));
        assert!(DataKind::ALL.contains(&DataKind::Image));
        let toml = m.to_toml().unwrap();
        assert!(toml.contains("kind = \"image\""), "{toml}");
        assert_eq!(Model::from_toml(&toml).unwrap().nodes[0].data, Some(d.clone()));
        let json = m.to_json().unwrap();
        assert!(json.contains("\"kind\": \"image\""), "{json}");
        assert_eq!(Model::from_json(&json).unwrap().nodes[0].data, Some(d));
    }

    fn sample() -> Model {
        let mut m = Model::new("sample");
        m.inputs.insert(
            "t0".into(),
            Input::Map {
                path: "lu.tif".into(),
                band: Some("1997".into()),
                nodata: None,
                note: None,
                data: Some(Data::new("a land use map, the first date", DataKind::Classes).classes(&[(1, "forest")])),
            },
        );
        m.inputs.insert("seed".into(), Input::Value { value: 7.into(), note: None });
        m.nodes.push(Node::new("b", "x.op").input("a", "a.out").literal("k", 3));
        let mut a = Node::new("a", "x.op").input("t", "$t0").param("steps", 14).note("what").why("because");
        a.refs = vec!["Soares-Filho et al. (2002)".into()];
        a.assumptions = vec!["the drivers do not change".into()];
        a.alternatives = vec!["CLUE-S: no demand by class".into()];
        a.data = Some(
            Data::new("a land use map, the first date", DataKind::Classes)
                .classes(&[(1, "forest"), (2, "agriculture")]),
        );
        m.nodes.push(a);
        m.request = Some("a model of the deforestation".into());
        m.author = Some("an agent".into());
        m.nodes.push(Node::new("loop", "control.repeat").input("land", "$t0").literal("times", 3).body(Body {
            nodes: vec![Node::new("step", "x.op").input("land", "@land").input("p", "b.out")],
            carry: [("land".to_string(), "step.out".to_string())].into(),
            collect: [("maps".to_string(), "step.out".to_string())].into(),
            ..Default::default()
        }));
        m.outputs.insert(
            "maps".into(),
            Output { from: "loop.maps".into(), path: None, dtype: Some("u8".into()), layer: None },
        );
        m.parameters.push(Parameter {
            key: "a.steps".into(),
            label: Some("Steps".into()),
            unit: Some("years".into()),
            min: Some(1.0),
            max: Some(50.0),
            step: Some(1.0),
            help: Some("how long the simulation runs".into()),
            ..Default::default()
        });
        m.parameters.push(Parameter { key: "$seed".into(), choices: vec![7.into(), 8.into()], ..Default::default() });
        m.scenarios.push(Scenario {
            name: "long".into(),
            note: Some("forty steps".into()),
            values: [("a.steps".to_string(), serde_json::json!(40))].into(),
        });
        m
    }

    #[test]
    fn renamed_operators_read_with_their_new_names() {
        let m = Model::from_toml(
            r#"
format = "terraflux/1"
[[nodes]]
id = "one"
op = "stack.layer"
params = { layer = "a" }
[[nodes]]
id = "loop"
op = "control.repeat"
[[nodes.body.nodes]]
id = "inner"
op = "stack.layer"
"#,
        )
        .unwrap();
        assert_eq!(m.nodes[0].op, "stack.extract_layer");
        assert_eq!(m.nodes[1].body.as_ref().unwrap().nodes[0].op, "stack.extract_layer");
    }

    #[test]
    fn scenarios_change_the_model() {
        let m = sample();
        let long = m.with_scenario("long").unwrap();
        assert_eq!(long.node("a").unwrap().params["steps"], 40);
        assert_eq!(m.node("a").unwrap().params["steps"], 14);
        assert!(m.with_scenario("short").is_err());
    }

    #[test]
    fn references_parse() {
        assert_eq!(Ref::parse("$t0").unwrap(), Ref::Input("t0".into()));
        assert_eq!(Ref::parse("@land").unwrap(), Ref::Carried("land".into()));
        assert_eq!(Ref::parse("woe.model").unwrap(), Ref::Port { node: "woe".into(), port: "model".into() });
        for bad in ["", "$", "woe", "a.b.c", "1a.b", "a. b", "@x y"] {
            assert!(Ref::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn toml_and_json_round_trip() {
        let m = sample();
        let t = m.to_toml().unwrap();
        assert_eq!(Model::from_toml(&t).unwrap(), m, "{t}");
        let j = m.to_json().unwrap();
        assert_eq!(Model::from_json(&j).unwrap(), m);
    }

    #[test]
    fn data_is_written_and_read_by_hand_in_toml_and_json() {
        // by hand: an inline table, the class codes as bare keys
        let m = Model::from_toml(
            r#"
format = "terraflux/1"
[[nodes]]
id = "lu"
op = "x.op"
data = { what = "a land use map", kind = "classes", classes = { 1 = "forest", 20 = "water" } }
[[nodes]]
id = "cost"
op = "x.op"
data = { what = "a resistance", kind = "values", expect = "1 or more" }
[[nodes]]
id = "plain"
op = "x.op"
"#,
        )
        .unwrap();
        let d = m.nodes[0].data.as_ref().unwrap();
        assert_eq!(d.kind, DataKind::Classes);
        assert_eq!(d.classes, BTreeMap::from([(1, "forest".to_string()), (20, "water".to_string())]));
        assert_eq!(d.classes_line(), "1 forest \u{b7} 20 water");
        assert_eq!(m.nodes[1].data.as_ref().unwrap().expect.as_deref(), Some("1 or more"));
        assert!(m.nodes[2].data.is_none());
        let t = m.to_toml().unwrap();
        assert_eq!(Model::from_toml(&t).unwrap(), m, "{t}");
        assert_eq!(t.matches("[nodes.data]").count(), 2, "only the nodes that have it: {t}");
        let j = m.to_json().unwrap();
        assert!(j.contains("\"1\": \"forest\"") && j.contains("\"kind\": \"classes\""), "{j}");
        assert_eq!(Model::from_json(&j).unwrap(), m);
        // a code that is no whole number is refused
        let bad = t.replace("1 = \"forest\"", "one = \"forest\"");
        assert!(Model::from_toml(&bad).is_err());
        // the lines the Node pane edits
        let lines = d.classes_lines();
        assert_eq!(lines, "1 = forest\n20 = water");
        assert_eq!(Data::parse_classes(&lines).unwrap(), d.classes);
        assert_eq!(Data::parse_classes("3 water\n4: urban area\n").unwrap().len(), 2);
        assert!(Data::parse_classes("forest").is_err() && Data::parse_classes("x = forest").is_err());
        assert!(Data::parse_classes("2 =").is_err());
        // not part of what the node gives
        assert!(m.nodes[0].unrecorded().data.is_none());
    }

    #[test]
    fn an_input_carries_the_data_it_stands_for_only_when_it_has_it() {
        let mut m = sample();
        let t = m.to_toml().unwrap();
        assert!(t.contains("[inputs.t0.data]"), "{t}");
        assert_eq!(Model::from_toml(&t).unwrap().inputs["t0"].data().unwrap().classes[&1], "forest");
        let j = m.to_json().unwrap();
        assert!(j.contains("\"1\": \"forest\""), "{j}");
        assert_eq!(Model::from_json(&j).unwrap(), m);
        // a model without it (and every older file) is written as before, with no `data`
        m.inputs.insert(
            "drivers".into(),
            Input::Stack { path: "d.tif".into(), bands: None, nodata: None, note: None, data: None },
        );
        let t = m.to_toml().unwrap();
        assert!(t.contains("inputs.t0.data]") && !t.contains("inputs.drivers.data"), "{t}");
        let old = Model::from_toml(
            "format = \"terraflux/1\"
[inputs.x]
kind = \"map\"
path = \"x.tif\"
",
        )
        .unwrap();
        assert!(old.inputs["x"].data().is_none());
        assert!(Input::Value { value: 1.into(), note: None }.data().is_none());
    }

    #[test]
    fn reroute_points_are_saved_only_when_there_are_some() {
        let mut m = sample();
        let before = m.to_toml().unwrap();
        assert!(!before.contains("wires"), "{before}");
        // an old model (no `wires`) loads with none, and serialises as it was
        let old = Model::from_toml(&before).unwrap();
        assert!(old.nodes.iter().all(|n| n.wires.is_empty()));
        assert_eq!(old.to_toml().unwrap(), before);
        m.nodes[1].wires.insert("raster".into(), vec![[10.0, 20.5], [30.0, -4.0]]);
        let t = m.to_toml().unwrap();
        assert!(t.contains("wires"), "{t}");
        assert_eq!(Model::from_toml(&t).unwrap(), m, "{t}");
        assert_eq!(Model::from_json(&m.to_json().unwrap()).unwrap(), m);
    }

    #[test]
    fn settings_shown_and_hidden_on_a_box_are_saved_only_when_there_are_some() {
        let mut m = sample();
        let before = m.to_toml().unwrap();
        assert!(!before.contains("shown") && !before.contains("hidden"), "{before}");
        // an old model loads with none, and serialises as it was
        let old = Model::from_toml(&before).unwrap();
        assert!(old.nodes.iter().all(|n| n.shown.is_empty() && n.hidden.is_empty()));
        assert_eq!(old.to_toml().unwrap(), before);
        m.nodes[1].shown.push("radius".into());
        m.nodes[1].hidden.push("seed".into());
        let t = m.to_toml().unwrap();
        assert!(t.contains("shown") && t.contains("hidden"), "{t}");
        assert_eq!(Model::from_toml(&t).unwrap(), m, "{t}");
        let j = m.to_json().unwrap();
        assert_eq!(Model::from_json(&j).unwrap(), m);
        m.nodes[1].shown.clear();
        m.nodes[1].hidden.clear();
        assert_eq!(m.to_toml().unwrap(), before);
    }

    #[test]
    fn literals_and_references() {
        let t = r#"
format = "terraflux/1"
[[nodes]]
id = "n"
op = "x.op"
inputs = { a = "m.out", k = 14, f = 0.5, flag = true }
"#;
        let m = Model::from_toml(t).unwrap();
        let n = &m.nodes[0];
        assert_eq!(n.inputs["a"], Source::Ref("m.out".into()));
        assert_eq!(n.inputs["k"], Source::Literal(14.into()));
        assert_eq!(n.inputs["flag"], Source::Literal(true.into()));
    }

    #[test]
    fn other_formats_are_refused() {
        assert!(Model::from_toml("format = \"terraflux/9\"").is_err());
    }

    #[test]
    fn order_follows_dependencies() {
        let m = sample();
        let o = order(&m.nodes, |n| dependencies(n, &m.nodes)).unwrap();
        let ids: Vec<&str> = o.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "b", "loop"]);
    }

    #[test]
    fn overrides() {
        let mut m = sample();
        let o: BTreeMap<String, serde_json::Value> = [
            ("$seed".to_string(), serde_json::json!(9)),
            ("$t0".to_string(), serde_json::json!("other.tif")),
            ("a.steps".to_string(), serde_json::json!(3)),
            ("b.k".to_string(), serde_json::json!(5)),
            ("loop/step.new".to_string(), serde_json::json!(true)),
        ]
        .into();
        m.apply(&o).unwrap();
        assert!(matches!(&m.inputs["seed"], Input::Value { value, .. } if value == 9));
        assert!(matches!(&m.inputs["t0"], Input::Map { path, .. } if path == "other.tif"));
        assert_eq!(m.node("a").unwrap().params["steps"], 3);
        assert_eq!(m.node("b").unwrap().inputs["k"], Source::Literal(5.into()));
        assert_eq!(m.node("loop").unwrap().body.as_ref().unwrap().nodes[0].params["new"], true);
        for bad in ["$nope", "zz.x", "b.a", "plain"] {
            let o: BTreeMap<String, serde_json::Value> = [(bad.to_string(), serde_json::json!(1))].into();
            assert!(m.clone().apply(&o).is_err(), "{bad}");
        }
    }

    #[test]
    fn cycles_are_errors() {
        let nodes = vec![Node::new("a", "x").input("i", "b.out"), Node::new("b", "x").input("i", "a.out")];
        assert!(order(&nodes, |n| dependencies(n, &nodes)).is_err());
    }
}
