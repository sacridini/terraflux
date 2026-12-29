//! The model builder: the operators to add (a library by subject, with a search), the canvas of the graph, the
//! node selected in an inspector, and under the canvas what a node gives (a map, the maps of a stack or of a
//! loop's steps, a table, a value).
//!
//! A model is run as it is built: a run stops at the node shown and takes what did not change from the cache
//! (ctrl+enter, or by itself after every edit), so that changing a setting shows its result at once. What
//! takes long is never done in a frame: the colours and areas of a map are worked out in a thread, the maps
//! coloured in another.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use egui::{Color32, Margin, Rect, RichText, Ui, Vec2};
use terraflux_graph::{Node, Type};
use terraflux_ops::landscape::Product;
use terraflux_ops::{Map, Registry, Value};

use crate::app::{Look, Session};
use crate::editor_view::{Action, NodeStatus};
use crate::map_view::{Hover, Source, SourceKey, class_counts, legend};
use crate::palette::{Coloring, Ramp};
use crate::reproject::Link;
use crate::theme;

/// The subjects of the library: the library's (the sections of its reference, in its order), then the
/// model's own (map algebra, the flow of a model); with the operators' prefixes in each and, within a subject,
/// the groups of its operators.
/// The subjects of the library and the operators of each: by the prefix of their names, or by name (before the
/// prefixes).
pub(crate) const SUBJECTS: [(&str, &[&str]); 34] = [
    ("IO", &[]),
    ("Data preparation", &["raster", "vector", "data"]),
    (
        "Raster analysis",
        &[
            "raster.stats",
            "stack.reduce",
            "raster.zonal",
            "raster.tabulate",
            "raster.correlation",
            "raster.local_correlation",
            "raster.standardize",
            "raster.focal",
            "raster.majority",
            "raster.sieve",
            "raster.label",
            "raster.expand",
            "raster.shrink",
            "raster.contour",
            "raster.viewshed",
            "raster.cell_area",
            "raster.classify",
        ],
    ),
    (
        "Vector analysis",
        &[
            "vector.polygonize",
            "vector.filter",
            "vector.calc",
            "vector.geometry",
            "vector.overlay",
            "vector.split",
            "vector.spatial_join",
            "vector.select_by_location",
            "vector.nearest",
            "vector.locate",
            "vector.shortest_line",
            "vector.closest_point",
            "vector.voronoi",
            "vector.delaunay",
            "vector.cluster",
            "vector.reproject",
            "vector.from_table",
            "vector.points",
            "vector.density",
        ],
    ),
    (
        "Vector geometry",
        &[
            "vector.centroid",
            "vector.hull",
            "vector.simplify",
            "vector.envelope",
            "vector.shape",
            "vector.make_valid",
            "vector.explode",
            "vector.boundary",
            "vector.points_along",
            "vector.substring",
            "vector.split_lines",
            "vector.smooth",
            "vector.coverage_node",
            "vector.coverage_simplify",
            "vector.coverage_validate",
        ],
    ),
    ("Objects (OBIA)", &["segment", "objects"]),
    ("Habitat patterns", &["landscape", "patterns"]),
    ("Fragmentation", &["fragmentation"]),
    ("Landscape metrics", &["metrics"]),
    ("Habitat networks", &["networks", "conn", "linkage"]),
    ("Circuit connectivity", &["circuit"]),
    ("Surface metrics", &["surface"]),
    ("Terrain hydrology", &["hydro", "swat"]),
    ("Grid distances", &["cost"]),
    ("Distance & restoration", &["distance", "restoration"]),
    ("Change detection", &["change"]),
    ("Map accuracy and area", &["accuracy"]),
    ("Spatial statistics", &["stats"]),
    ("Large data & batch", &["batch"]),
    ("Neutral landscape models", &["nlm"]),
    ("Biodiversity analysis", &["bio"]),
    ("Spatial prioritization", &["prioritize"]),
    ("Species distributions", &["sdm"]),
    ("Animal movement", &["move"]),
    ("Ecosystem services", &["services"]),
    ("Carbon and REDD+", &["carbon", "redd"]),
    ("Forest Code (Brazil)", &["forest_code"]),
    ("Machine learning", &["ml"]),
    (
        "Land change simulation",
        &[
            "markov", "woe", "patches", "dinamica", "glm", "lulcc", "demand", "plus", "cars", "dynamic", "agents",
            "crafty", "validate", "clumondo", "molusce", "futures",
        ],
    ),
    ("Uncertainty", &["uncertainty", "sensitivity"]),
    ("Map algebra", &["map", "stack"]),
    ("Tables", &["table"]),
    ("Plot", &["view"]),
    ("Model flow", &["control", "rng", "plugin", "check", "value"]),
];

/// The operators that read and write files: the subject IO.
pub(crate) const IO: [&str; 6] =
    ["raster.read", "raster.write", "vector.read", "vector.write", "table.read", "table.write"];

/// The subject of an operator: IO for what reads and writes files, else the subject that names it, else the one
/// that has its prefix; "Other" for none.
pub(crate) fn subject_of(op: &str) -> &'static str {
    if IO.contains(&op) {
        return "IO";
    }
    let prefix = op.split('.').next().unwrap_or("");
    let named = SUBJECTS.iter().find(|(_, p)| p.contains(&op));
    named.or_else(|| SUBJECTS.iter().find(|(_, p)| p.contains(&prefix))).map_or("Other", |(s, _)| s)
}

/// The subjects open when the library is first shown (the others closed until opened).
const OPEN: [&str; 2] = ["IO", "Plot"];

/// The groups of the operators of a subject, by prefix (land change simulation's models).
fn group(prefix: &str) -> Option<&'static str> {
    Some(match prefix {
        "markov" | "woe" | "patches" | "dinamica" => "Dinamica EGO",
        "glm" | "lulcc" | "demand" => "lulcc and CLUE-S",
        "plus" | "cars" => "PLUS",
        "dynamic" => "Dynamic variables",
        "agents" | "crafty" => "Agents",
        "validate" => "Validation",
        _ => return None,
    })
}

/// An operator of the library.
pub struct Entry {
    pub name: String,
    pub doc: String,
    pub subject: &'static str,
    pub group: Option<&'static str>,
}

impl Entry {
    /// The family of its subject (its icon and colour).
    pub fn family(&self) -> crate::family::Family {
        crate::family::Family::of_subject(self.subject).unwrap_or(crate::family::Family::ModelFlow)
    }
}

/// The operators by subject, made once.
pub struct Library {
    pub entries: Vec<Entry>,
}

impl Library {
    pub fn new(r: &Registry) -> Library {
        let mut entries: Vec<Entry> = r
            .signatures()
            .into_iter()
            // (the view.plot: a Plot of the Viewer now)
            .filter(|g| g.name != terraflux_graph::PLOT_OP)
            .map(|g| {
                let prefix = g.name.split('.').next().unwrap_or("");
                let subject = subject_of(&g.name);
                Entry { group: group(prefix), name: g.name, doc: g.doc, subject }
            })
            .collect();
        let rank = |s: &str| SUBJECTS.iter().position(|(x, _)| *x == s).unwrap_or(SUBJECTS.len());
        entries.sort_by(|a, b| (rank(a.subject), a.group, &a.name).cmp(&(rank(b.subject), b.group, &b.name)));
        Library { entries }
    }

    /// The operators a search finds, the best first: every word of it in the name or in what the operator does;
    /// those whose name starts with it, then whose name has it, before those whose description has it.
    pub fn find(&self, query: &str) -> Vec<&Entry> {
        let query = crate::search::fold(query.trim());
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut found: Vec<(u8, &Entry)> = self
            .entries
            .iter()
            .filter_map(|e| {
                // (a shortcut by its key, not its prefix: "set" does not find them all)
                let bare = e.name.strip_prefix(crate::op_presets::PREFIX).unwrap_or(&e.name);
                let (name, doc) = (crate::search::fold(bare), crate::search::fold(&e.doc));
                let extra = crate::search::keywords(&e.name);
                let short = name.split_once('.').map_or(name.as_str(), |(_, b)| b);
                if !words.iter().all(|w| name.contains(w) || doc.contains(w) || extra.contains(w)) {
                    return None;
                }
                let rank = if short.starts_with(&query) || name.starts_with(&query) {
                    0
                } else if name.contains(&query) {
                    1
                } else if words.iter().all(|w| name.contains(w)) {
                    2
                } else if words.iter().all(|w| name.contains(w) || extra.contains(w)) {
                    // (the words it is also found by say what it is: before a mention in a description)
                    3
                } else {
                    4
                };
                Some((rank, e))
            })
            .collect();
        // (the library's order within a rank)
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, e)| e).collect()
    }
}

/// The search of the operators from the keyboard: "/" opens it, typing searches, the arrows choose, enter adds
/// the operator chosen (connected to the node selected, as a click in the library), escape closes it.
#[derive(Debug, Default)]
pub struct Quick {
    pub query: String,
    /// The operator chosen among those found.
    pub at: usize,
    /// Whether the search was given the keyboard's focus.
    focused: bool,
    /// The folder to process (Process a folder...): the operators that take a map, the one chosen run on every
    /// raster of it ([`process_folder`]).
    pub folder: Option<String>,
    /// A connection let go on the empty canvas: the operators that take it, the one chosen born there, connected.
    pub wire: Option<Wire>,
    /// A free input's wire let go on the empty canvas: the operators that give what it takes, the one chosen born
    /// there, connected into it.
    pub feed: Option<Feed>,
}

/// A free input's wire let go on the empty canvas, waiting for the operator that gives what it takes.
#[derive(Debug, Clone)]
pub struct Feed {
    /// The input (node, port) and its type.
    pub node: String,
    pub port: String,
    pub ty: terraflux_graph::Type,
    /// Where it was let go: in the graph's units, and on the screen.
    pub at: [f32; 2],
    pub screen: egui::Pos2,
}

/// Connections let go on the empty canvas, waiting for the operator that takes them.
#[derive(Debug, Clone)]
pub struct Wire {
    /// What they read (the one dragged first, then the other nodes selected, top to bottom) and its type, if known.
    pub refs: Vec<(String, Option<terraflux_graph::Type>)>,
    /// Where they were let go: in the graph's units, and on the screen.
    pub at: [f32; 2],
    pub screen: egui::Pos2,
}

impl Quick {
    /// The search for the operator that takes connections let go on the empty canvas.
    pub fn for_wire(wire: Wire) -> Quick {
        Quick { wire: Some(wire), ..Default::default() }
    }

    /// The search for the operator that gives what a free input takes, its wire let go on the empty canvas.
    pub fn for_feed(feed: Feed) -> Quick {
        Quick { feed: Some(feed), ..Default::default() }
    }
}

impl Feed {
    /// What the search is for, as its title says: "that gives a raster".
    fn title(&self) -> String {
        let name = self.ty.name();
        let what = match self.ty {
            terraflux_graph::Type::Any => "any value".to_string(),
            _ => format!("{} {name}", if name.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }),
        };
        format!("an operator that gives {what} for {}.{}", self.node, self.port)
    }
}

impl Wire {
    /// What the search is for, as its title says: "that takes a raster".
    fn title(&self) -> String {
        let what = match self.refs.first().and_then(|(_, t)| *t) {
            None | Some(terraflux_graph::Type::Any) => "any value".to_string(),
            Some(t) => {
                let name = t.name();
                format!("{} {name}", if name.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" })
            }
        };
        match self.refs.len() {
            1 => format!("an operator that takes {what}"),
            n => format!("an operator that takes these {n} connections ({what}...)"),
        }
    }
}

/// Add the operator a connection let go on the empty canvas asked for, at the place it was let go, connected: one
/// step of undo. The node is left selected.
fn add_wired(s: &mut Session, r: &Registry, op: &str, wire: &Wire) -> Result<String, String> {
    let path = s.editor.path.clone();
    let (op, preset) = crate::op_presets::resolve(op);
    let op = op.as_str();
    let id = match crate::my_nodes::named(op) {
        Some((name, v)) => {
            let u = crate::my_nodes::get(name, v)?;
            crate::editor::add_user_node(&mut s.source, &path, &u, wire.at)?
        }
        None => crate::editor::add_node(&mut s.source, r, &path, op, wire.at)?,
    };
    fill(s, &path, &id, &preset)?;
    let node = s.source.scope(&path).and_then(|v| v.iter().find(|n| n.id == id)).cloned();
    let links = node.map(|n| crate::editor::wire_links(&n, r, &wire.refs)).unwrap_or_default();
    if !links.is_empty()
        && let Err(e) = crate::editor::connect_many(&mut s.source, r, &path, &id, &links)
    {
        // (nothing half done: the node taken away)
        let _ = crate::editor::remove_node(&mut s.source, &path, &id);
        return Err(e);
    }
    s.edited();
    select(s, r, &id);
    s.editor.chosen = [id.clone()].into();
    Ok(id)
}

/// Add the operator a free input's wire let go on the empty canvas asked for, its box ending at the place it was let
/// go, its output that fits wired into the input: one step of undo. The node is left selected.
fn add_fed(s: &mut Session, r: &Registry, op: &str, feed: &Feed) -> Result<String, String> {
    let path = s.editor.path.clone();
    let at = [feed.at[0] - crate::editor_view::WIDTH, feed.at[1]];
    let (op, preset) = crate::op_presets::resolve(op);
    let op = op.as_str();
    let id = match crate::my_nodes::named(op) {
        Some((name, v)) => {
            let u = crate::my_nodes::get(name, v)?;
            crate::editor::add_user_node(&mut s.source, &path, &u, at)?
        }
        None => crate::editor::add_node(&mut s.source, r, &path, op, at)?,
    };
    fill(s, &path, &id, &preset)?;
    let node = s.source.scope(&path).and_then(|v| v.iter().find(|n| n.id == id)).cloned();
    let linked = match node.and_then(|n| crate::editor::feeding_port(&n, r, feed.ty)) {
        Some(port) => crate::editor::connect(&mut s.source, r, &path, &format!("{id}.{port}"), &feed.node, &feed.port),
        None => Err(format!("{op} gives nothing that {}.{} takes", feed.node, feed.port)),
    };
    if let Err(e) = linked {
        // (nothing half done: the node taken away)
        let _ = crate::editor::remove_node(&mut s.source, &path, &id);
        return Err(e);
    }
    s.edited();
    select(s, r, &id);
    s.editor.chosen = [id.clone()].into();
    Ok(id)
}

/// Process a folder...: choose the folder of the rasters, then the operator (the quick search, [`Quick::folder`]).
pub fn process_folder_dialog(s: &mut Session) {
    if let Some(folder) = rfd::FileDialog::new().set_title("The folder of the rasters to process").pick_folder() {
        s.editor.quick = Some(Quick { folder: Some(folder.to_string_lossy().into_owned()), ..Default::default() });
    }
}

/// Every raster of a folder through an operator, written beside the folder ([`crate::editor::process_folder`]),
/// the operator's node selected to choose its settings. Only the nodes are made: not shown in the preview, so
/// nothing runs (on every file of the folder) until a run is asked for.
pub fn process_folder(s: &mut Session, r: &Registry, folder: &str, op: &str) -> Result<String, String> {
    let path = s.editor.path.clone();
    let nodes = s.source.scope(&path).cloned().unwrap_or_default();
    let at = beside(&nodes, None);
    let id = crate::editor::process_folder(&mut s.source, r, &path, folder, op, at)?;
    s.edited();
    s.fields.clear();
    s.selected = Some(id.clone());
    s.editor.reveal(&id);
    Ok(id)
}

/// A node of the user's libraries as the quick search offers it: `my:name`, what it does and takes.
fn mine_entry((name, u): &(String, terraflux_graph::UserNode)) -> Entry {
    let mut doc = u.description.clone().unwrap_or_else(|| format!("{}: a node of your libraries", u.label()));
    let takes: Vec<String> = u.inputs.iter().map(|(k, i)| format!("{k}: {}", i.summary())).collect();
    if !takes.is_empty() {
        doc.push_str(&format!(" (takes {})", takes.join(", ")));
    }
    Entry { name: format!("{}{name}", crate::my_nodes::PREFIX), doc, subject: "My nodes", group: None }
}

/// The settings of a preset put in a node just added (as text).
fn fill(s: &mut Session, path: &[String], id: &str, params: &[(&str, serde_json::Value)]) -> Result<(), String> {
    for (k, v) in params {
        let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
        crate::editor::set_text_param(&mut s.source, path, id, k, &text)?;
    }
    Ok(())
}

/// The shortcuts of the search ([`crate::op_presets`]) as entries, named `preset:key`.
pub fn presets_library() -> Library {
    let entries = crate::op_presets::PRESETS
        .iter()
        .map(|p| Entry {
            name: format!("{}{}", crate::op_presets::PREFIX, p.key),
            doc: p.doc.to_string(),
            subject: subject_of(p.op),
            group: None,
        })
        .collect();
    Library { entries }
}

/// What a preset's row of the lists reads: the family's icon, its title strong and its operator weak after it
/// ("Within  · select by location"); on the colour of a row `selected`, in the selection's.
fn preset_name(
    ui: &Ui,
    p: &crate::op_presets::Preset,
    family: crate::family::Family,
    selected: bool,
) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let v = ui.visuals();
    let (weak, strong) = if selected {
        (v.selection.stroke.color.gamma_multiply(0.75), v.selection.stroke.color)
    } else {
        (v.weak_text_color(), v.strong_text_color())
    };
    let ink = if selected { v.selection.stroke.color } else { family.colour(v.dark_mode) };
    let icon = egui::TextFormat {
        valign: egui::Align::Center,
        ..egui::TextFormat::simple(crate::family::icon_font(ui.ctx(), font.size), ink)
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(family.icon(), 0.0, icon);
    job.append(p.title, 6.0, egui::TextFormat::simple(font.clone(), strong));
    job.append(
        &format!("  · {}", crate::op_label::label(p.op).to_lowercase()),
        0.0,
        egui::TextFormat::simple(font, weak),
    );
    job
}

/// An entry's row text: a preset's by [`preset_name`], an operator's or node's by [`op_name`].
fn entry_name(ui: &Ui, e: &Entry, selected: bool) -> egui::text::LayoutJob {
    match crate::op_presets::named(&e.name) {
        Some(p) => preset_name(ui, p, e.family(), selected),
        None => op_name(ui, &e.name, e.family(), selected),
    }
}

/// What Process a folder... does.
pub const PROCESS_HELP: &str = "Choose a folder, then an operator (MSPA, a metric, a reclassification...): it runs on \
     every raster of the folder, file by file, each written beside the folder by its name (a table of all of them \
     for the metrics). Choose its settings, then run.";

/// The search of the operators from the keyboard, over the panes, while it is open.
pub fn quick_add(ctx: &egui::Context, s: &mut Session, r: &Registry, lib: &Library) {
    let Some(mut q) = s.editor.quick.take() else { return };
    // the nodes of the user's libraries first (`my:name`), then the operators
    // (a connection let go on the canvas: only those with an input that takes its type)
    let ty = q.wire.as_ref().and_then(|w| w.refs.first()).and_then(|(_, t)| *t);
    // (a free input's wire let go: only those with an output that fits what it takes)
    let gives = q.feed.as_ref().map(|f| f.ty);
    let mine = Library {
        entries: crate::my_nodes::reachable()
            .iter()
            .filter(|(_, u)| ty.is_none_or(|t| u.inputs.values().any(|i| t.fits(i.ty))))
            .filter(|(_, u)| gives.is_none_or(|t| u.outputs.values().any(|o| o.ty.fits(t))))
            .map(mine_entry)
            .collect(),
    };
    let lib_presets = presets_library();
    let mut found = mine.find(&q.query);
    let mut rest = lib.find(&q.query);
    if let Some(t) = gives {
        rest.retain(|e| crate::editor::gives(r, &e.name, t));
        // (before anything is typed: those that give its very type first)
        if q.query.trim().is_empty() {
            rest.sort_by_key(|e| !r.sig(&e.name).is_some_and(|s| s.outputs.iter().any(|p| p.ty == t)));
        }
    }
    if let Some(t) = ty {
        rest.retain(|e| crate::editor::takes(r, &e.name, t));
        // (before anything is typed: those that take its very type first)
        if q.query.trim().is_empty() {
            rest.sort_by_key(|e| !r.sig(&e.name).is_some_and(|s| s.inputs.iter().any(|p| p.ty == t)));
        }
    }
    // the shortcuts (a preset of an operator, `preset:key`) once something is typed, with the operators' filters
    let mut presets = if q.query.trim().is_empty() { Vec::new() } else { lib_presets.find(&q.query) };
    presets.retain(|e| {
        let op = crate::op_presets::named(&e.name).map_or("", |p| p.op);
        gives.is_none_or(|t| crate::editor::gives(r, op, t)) && ty.is_none_or(|t| crate::editor::takes(r, op, t))
    });
    if q.folder.is_some() {
        presets.clear();
    }
    found.extend(presets);
    found.extend(rest);
    // a folder to process: the operators that take a map
    if q.folder.is_some() {
        found.retain(|e| crate::editor::folder_port(&terraflux_graph::Node::new("x", &e.name), r).is_some());
    }
    let (down, up, enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
        )
    });
    if down {
        q.at = (q.at + 1).min(found.len().saturating_sub(1));
    }
    if up {
        q.at = q.at.saturating_sub(1);
    }
    let mut chosen = (enter && !found.is_empty()).then(|| found[q.at.min(found.len() - 1)].name.clone());
    let mut close = escape || chosen.is_some();
    let screen = ctx.content_rect();
    let width = 520.0_f32.min(screen.width() - 40.0);
    // (a connection let go on the canvas: where it was let go, within the window)
    let dropped = q.wire.as_ref().map(|w| w.screen).or(q.feed.as_ref().map(|f| f.screen));
    let place = match dropped {
        Some(at) => egui::pos2(
            at.x.min(screen.right() - width - 12.0).max(screen.left() + 8.0),
            at.y.min(screen.bottom() - 330.0).max(screen.top() + 8.0),
        ),
        None => egui::pos2(screen.center().x - width / 2.0, screen.top() + 90.0),
    };
    let area =
        egui::Area::new(egui::Id::new("quick add")).order(egui::Order::Foreground).fixed_pos(place).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(width);
                match (&q.folder, &q.wire) {
                    (None, Some(w)) => {
                        ui.label(RichText::new(format!("Add {}", w.title())).strong());
                    }
                    (None, None) if q.feed.is_some() => {
                        ui.label(RichText::new(format!("Add {}", q.feed.as_ref().unwrap().title())).strong());
                    }
                    (Some(f), _) => {
                        let name =
                            std::path::Path::new(f).file_name().map_or(f.clone(), |n| n.to_string_lossy().into());
                        ui.label(
                            RichText::new(format!("Process the folder {name} · the operator for every raster"))
                                .strong(),
                        )
                        .on_hover_text(f);
                    }
                    (None, None) => {
                        let to = s.selected.as_ref().map_or("a new node".to_string(), |id| format!("after {id}"));
                        ui.label(RichText::new(format!("Add an operator · {to}")).strong());
                    }
                }
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut q.query)
                        .hint_text("its name or what it does (mspa, reclassify, distance...)")
                        .desired_width(f32::INFINITY),
                );
                if !q.focused {
                    edit.request_focus();
                    q.focused = true;
                }
                if edit.changed() {
                    q.at = 0;
                }
                ui.add_space(4.0);
                if found.is_empty() {
                    ui.label(RichText::new("no operator has it").weak());
                }
                let at = q.at.min(found.len().saturating_sub(1));
                egui::ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (k, e) in found.iter().enumerate() {
                        let resp = ui.add(
                            egui::Button::selectable(k == at, entry_name(ui, e, k == at))
                                .min_size(Vec2::new(ui.available_width(), 22.0)),
                        );
                        if k == at && (up || down) {
                            resp.scroll_to_me(None);
                        }
                        if resp.on_hover_text(&e.doc).clicked() {
                            chosen = Some(e.name.clone());
                            close = true;
                        }
                    }
                });
                // what the operator chosen does
                if let Some(e) = found.get(at) {
                    ui.separator();
                    ui.label(RichText::new(&e.doc).size(11.5).color(ui.visuals().weak_text_color()));
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new("up, down: choose · enter: add · esc: close")
                        .size(10.5)
                        .color(ui.visuals().weak_text_color()),
                );
            });
        });
    // a click elsewhere closes it
    if ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() {
        close = true;
    }
    if let (Some(op), Some(folder)) = (&chosen, &q.folder) {
        if let Err(e) = process_folder(s, r, folder, op) {
            s.editor.message = Some(e);
        }
    } else if let (Some(op), Some(w)) = (&chosen, &q.wire) {
        if let Err(e) = add_wired(s, r, op, w) {
            s.editor.message = Some(e);
        }
    } else if let (Some(op), Some(f)) = (&chosen, &q.feed) {
        if let Err(e) = add_fed(s, r, op, f) {
            s.editor.message = Some(e);
        }
    } else if let Some(op) = chosen {
        let added = match crate::my_nodes::named(&op) {
            Some((name, v)) => crate::my_nodes::get(name, v).and_then(|u| crate::my_nodes::add(s, r, &u)).map(|_| ()),
            None => {
                let (op, params) = crate::op_presets::resolve(&op);
                add(s, r, &op, &params).map(|_| ())
            }
        };
        if let Err(e) = added {
            s.editor.message = Some(e);
        }
    }
    if close {
        ctx.memory_mut(|m| {
            if let Some(f) = m.focused() {
                m.surrender_focus(f);
            }
        });
    } else {
        s.editor.quick = Some(q);
    }
}

/// What the values shown are, as far as their colours go (as the library's plot tells): from the operator that
/// made them (through the plots that show them) and the names of the nodes, files and bands they come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    /// By the values: classes in order, or a ramp (centred on 0 for values on both sides of it).
    Auto,
    /// What GuidosToolbox gives (MSPA's classes, FAD's densities...) in its colours, with the names of its values
    /// (when the values are the product's).
    Product(Product),
    /// Elevations: a ramp from lowlands to peaks.
    Elevation,
    /// A hillshade: black to white.
    Shade,
    /// NDVI, EVI: red to green.
    Vegetation,
    /// A priority rank (Zonation's): dark to red.
    Rank,
    /// Circuit currents (Circuitscape's maps, flow potential): a ramp on a scale of logarithms, as the library's.
    Current,
    /// Chosen by hand: a ramp, on a scale of logarithms or not.
    Chosen(Ramp, bool),
    /// Chosen by hand: colour-blind safe colours for the classes (Okabe & Ito's), a ramp by the values otherwise.
    Safe,
}

/// The ramps a map can be shown in by hand, by name.
pub const RAMPS: [(&str, Ramp); 8] = [
    ("viridis", Ramp::Viridis),
    ("cividis (for colour-blind readers)", Ramp::Cividis),
    ("blue to red, centred on 0", Ramp::Diverging),
    ("orange to purple, centred on 0 (for colour-blind readers)", Ramp::PurpleOrange),
    ("terrain", Ramp::Terrain),
    ("grey", Ramp::Grey),
    ("red to green", Ramp::Vegetation),
    ("rank", Ramp::Rank),
];

/// A palette chosen by hand as a Plot keeps it: the ramp's name in the Viewer, ", logarithmic" when it is.
pub fn palette_name(p: Palette) -> Option<String> {
    if p == Palette::Safe {
        return Some(SAFE.into());
    }
    let Palette::Chosen(r, log) = p else { return None };
    let name = RAMPS.iter().find(|(_, x)| *x == r)?.0;
    Some(if log { format!("{name}, logarithmic") } else { name.to_string() })
}

/// The name in a Plot of the colour-blind safe classes (Okabe and Ito's).
const SAFE: &str = "colour-blind safe";

#[test]
fn the_safe_classes_are_kept_by_name() {
    assert_eq!(palette_named(&palette_name(Palette::Safe).unwrap()), Some(Palette::Safe));
}

/// A palette by its name in a Plot: a ramp's name in the Viewer or its first word ("cividis", "blue"), then
/// ", logarithmic" (or " log") when on a scale of logarithms; none when no ramp is called so.
pub fn palette_named(text: &str) -> Option<Palette> {
    let t = text.trim().to_lowercase();
    if t == SAFE || t == "safe" {
        return Some(Palette::Safe);
    }
    let (name, log) = match t.strip_suffix("logarithmic").or_else(|| t.strip_suffix("log")) {
        Some(n) => (n.trim_end().trim_end_matches(',').trim_end(), true),
        None => (t.as_str(), false),
    };
    let first = |n: &str| n.split([' ', '(']).next().unwrap_or("").to_string();
    RAMPS
        .iter()
        .find(|(n, _)| *n == name)
        .or_else(|| RAMPS.iter().find(|(n, _)| !name.is_empty() && first(n) == name))
        .map(|(_, r)| Palette::Chosen(*r, log))
}

impl Palette {
    /// The palette of what an operator gives, when it is one that tells: a product of GuidosToolbox, or numbers of
    /// things (species, visits), which are values and no classes, however few they are.
    fn made(op: &str, port: &str, params: &serde_json::Map<String, serde_json::Value>) -> Option<Palette> {
        Product::of(op, port, params).map(Palette::Product).or_else(|| {
            matches!((op, port), ("bio.spatial" | "bio.randomise", "maps")).then_some(Palette::Chosen(Ramp::Viridis, false))
        })
    }

    /// The palette of what an operator gives (`made`, when it is one that tells), `names` those of the nodes, files and
    /// bands it comes from.
    pub fn of(made: Option<Palette>, names: &str) -> Palette {
        let names = names.to_lowercase();
        // whole words of the names (so that "demand" is no "dem")
        let words: Vec<&str> = names.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let has = |w: &str| words.contains(&w);
        let starts = |w: &str| words.iter().any(|x| x.starts_with(w));
        if let Some(p) = made {
            p
        } else if starts("mspa") {
            Palette::Product(Product::Mspa)
        // GTB's names of its files: x_fad_27.tif, x_fos_fad_6class.tif, x_spa5.tif, x_acc.tif
        } else if starts("fad") || has("fos") {
            Palette::Product(Product::Density { five: has("5class") })
        } else if has("spa") || ["spa2", "spa3", "spa5", "spa6"].iter().any(|w| has(w)) {
            Palette::Product(Product::Spa)
        } else if has("acc") || has("accounting") {
            Palette::Product(Product::Accounting)
        } else if has("rank") || starts("priorit") {
            Palette::Rank
        } else if !starts("voltage")
            && (starts("current") || starts("curmap") || starts("currmap") || names.contains("flow_potential"))
        {
            Palette::Current
        } else if starts("hillshade") || has("shade") {
            Palette::Shade
        } else if has("dem")
            || has("dtm")
            || has("dsm")
            || starts("elev")
            || has("height")
            || starts("altitud")
            || has("srtm")
            || has("topography")
        {
            Palette::Elevation
        } else if has("ndvi") || has("evi") || has("savi") {
            Palette::Vegetation
        } else {
            Palette::Auto
        }
    }

    pub fn look(self, values: &[f64]) -> Look {
        let auto = Look::of(values, None);
        let ramp = |r| Look { coloring: auto.coloring.clone().with_ramp(r), ..auto.clone() };
        match self {
            Palette::Auto => auto,
            Palette::Elevation => ramp(Ramp::Terrain),
            Palette::Shade => ramp(Ramp::Grey),
            Palette::Vegetation => ramp(Ramp::Vegetation),
            Palette::Rank => ramp(Ramp::Rank),
            Palette::Safe => match &auto.coloring {
                Coloring::Classes(c) => {
                    let c =
                        c.iter().enumerate().map(|(i, (v, _))| (*v, crate::palette::safe_class_colour(i))).collect();
                    Look { coloring: Coloring::Classes(c), ..auto }
                }
                _ => auto,
            },
            Palette::Current => {
                Look { coloring: Coloring::continuous(values, Ramp::Viridis, true), counts: Vec::new(), product: None }
            }
            Palette::Chosen(r, log) => {
                // centred on 0 for the diverging ramp, over the percentiles for the others
                let coloring = match (r, log, &auto.coloring) {
                    (r, false, Coloring::Continuous { ramp: Ramp::Diverging, .. }) if r.diverging() => {
                        auto.coloring.clone().with_ramp(r)
                    }
                    _ => Coloring::continuous(values, r, log),
                };
                Look { coloring, counts: Vec::new(), product: None }
            }
            Palette::Product(p) => {
                let counts = class_counts(values);
                // a file named so that is not the product's values: by its values
                let colours: Option<Vec<(f64, egui::Color32)>> = counts
                    .iter()
                    .map(|(v, _)| p.colour(*v).map(|[r, g, b]| (*v, egui::Color32::from_rgb(r, g, b))))
                    .collect();
                match colours {
                    Some(c) if !c.is_empty() => Look { coloring: Coloring::Classes(c), counts, product: Some(p) },
                    _ => auto,
                }
            }
        }
    }
}

/// The name of a value in a legend: its name in the product shown, or the value.
pub fn class_name(look: &Look, v: f64) -> String {
    match look.product.and_then(|p| p.name(v)) {
        Some(n) => n,
        None => terraflux_ops::value::class_label(v),
    }
}

/// What a node gives at a port, through the plots that show it (they give what they are given): the product of
/// GuidosToolbox it is, if one, and the ids of the nodes on the way.
/// The palette of a node's output as the viewer shows it: the one chosen by hand (in the Viewer, else by a Plot
/// that shows it, the one open first), else by what made it.
pub fn palette_of(s: &Session, node: &str, port: &str) -> Palette {
    if let Some(p) = s.palettes.get(&(node.to_string(), port.to_string())) {
        return *p;
    }
    let from = format!("{node}.{port}");
    let open = s.plot_open.as_deref().and_then(|id| s.source.plot(id));
    if let Some(p) = open
        .into_iter()
        .chain(&s.source.plots)
        .flat_map(|p| &p.layers)
        .filter(|l| l.from == from)
        .find_map(|l| l.palette.as_deref().and_then(palette_named))
    {
        return p;
    }
    let (made, mut hint) = producer(s, node, port);
    hint.push_str(port);
    Palette::of(made, &hint)
}

/// The range of the colours of a node's output chosen by hand (least, most): in the Viewer, else by a Plot that
/// shows it (the one open first); none: over the values' 2nd to 98th percentiles.
pub fn range_of(s: &Session, node: &str, port: &str) -> Option<(f64, f64)> {
    if let Some(r) = s.ranges.get(&(node.to_string(), port.to_string())) {
        return Some(*r);
    }
    let from = format!("{node}.{port}");
    let open = s.plot_open.as_deref().and_then(|id| s.source.plot(id));
    open.into_iter()
        .chain(&s.source.plots)
        .flat_map(|p| &p.layers)
        .filter(|l| l.from == from)
        .find_map(|l| l.range.map(|[a, b]| (a, b)))
}

/// A look with the range of its colours chosen by hand, when it is of values (a look of classes stays).
pub fn ranged(mut look: Look, range: Option<(f64, f64)>) -> Look {
    if let (Some((a, b)), Coloring::Continuous { min, max, .. }) = (range, &mut look.coloring)
        && a.is_finite()
        && b.is_finite()
        && b > a
    {
        (*min, *max) = (a, b);
    }
    look
}

/// The look of a map of a node's output as the viewer gives it (the document's pictures): its palette, the range
/// of its colours and the classes' colours of the model's legend.
pub fn output_look(s: &Session, node: &str, port: &str, map: &terraflux_ops::Map) -> Look {
    let look = ranged(palette_of(s, node, port).look(&map.data), range_of(s, node, port));
    match crate::legend_view::legend_of(s, node, port, &Source::Map(map.clone())) {
        Some(c) => crate::legend_view::apply(&look, &c),
        None => look,
    }
}

fn producer(s: &Session, node: &str, port: &str) -> (Option<Palette>, String) {
    producer_in(&s.model.nodes, node, port)
}

/// The palette an output gets when nothing chooses one: by what made it (the operator, through the plots that
/// show it), the names on the way and the output's own, and, for rasters on disk, what they say they are and
/// where they are from. `shown` is the map drawn (none: not known).
pub fn default_palette(nodes: &[terraflux_graph::Node], node: &str, port: &str, shown: Option<&Source>) -> Palette {
    let (mut made, mut hint) = producer_in(nodes, node, port);
    // rasters on disk that say what product they are (terraflux_product, or the old landschaft_product)
    if made.is_none()
        && let Some(Source::Rasters(r, l)) = shown
    {
        made = r.grid_of(*l).geo.product().and_then(Product::from_tag).map(Palette::Product);
    }
    hint.push_str(port);
    if let Some(Source::Rasters(r, l)) = shown {
        hint.push(' ');
        hint.push_str(&r.layers[*l].name);
        hint.push(' ');
        hint.push_str(&r.images[r.layers[*l].image].path().to_string_lossy());
    }
    Palette::of(made, &hint)
}

fn producer_in(nodes: &[terraflux_graph::Node], node: &str, port: &str) -> (Option<Palette>, String) {
    let (mut id, mut port) = (node.to_string(), port.to_string());
    let mut names = String::new();
    for _ in 0..32 {
        let Some(n) = nodes.iter().find(|n| n.id == id) else { break };
        names.push_str(&n.id);
        names.push(' ');
        let from = match n.inputs.get("value") {
            Some(terraflux_graph::Source::Ref(r)) if n.op == "view.plot" => terraflux_graph::Ref::parse(r).ok(),
            _ => None,
        };
        match from {
            Some(terraflux_graph::Ref::Port { node, port: p }) => (id, port) = (node, p),
            _ => return (Palette::made(&n.op, &port, &n.params), names),
        }
    }
    (None, names)
}

type Worked = (SourceKey, Palette, Look);
/// A source's key, the source (held so that its key stays its own), its palette, its look once worked out and
/// the pass of the context it was last asked for in.
type Kept = (SourceKey, Source, Palette, Option<Look>, u64);

/// The cells a look of rasters on disk is worked out from (a sample of the whole, as a thumbnail).
const LOOK_SAMPLE: usize = 1024;

/// The look of a source: of all its cells (a map in memory), or of a sample of about a million cells (rasters
/// on disk, of any size), its counts scaled to the whole.
pub(crate) fn look_of(source: &Source, palette: Palette) -> Look {
    match source {
        Source::Map(m) => palette.look(&m.data),
        Source::Rasters(r, l) => {
            let (w, h) = (r.grid_of(*l).width, r.grid_of(*l).height);
            let step = w.max(h).div_ceil(LOOK_SAMPLE).max(1);
            let win = terraflux_raster::tiff::Window { x0: 0, y0: 0, width: w, height: h };
            let values: Vec<f64> =
                r.sample(*l, win, step).map(|v| v.into_iter().map(f64::from).collect()).unwrap_or_default();
            let mut look = palette.look(&values);
            for (_, n) in look.counts.iter_mut() {
                *n *= step * step;
            }
            look
        }
        Source::Blank(_) => palette.look(&[]),
        // (a colour composite has no ramp: the look of its first band)
        Source::Rgb(r) => look_of(&r.bands[0], palette),
        Source::Shade(s) => look_of(&s.base, palette),
    }
}

/// The threads that work out looks, at most (each reads a sample of its map, the overview of a large file made
/// then: a folder of 40 rasters dropped is worked out a few at a time, the map shown first).
const LOOK_WORKERS: usize = 4;

/// A look to work out: the source's key, the palette, the source, and the context to wake.
type LookJob = (SourceKey, Palette, Source, egui::Context);

/// The looks of the maps shown, each worked out once by a few threads (the map shown first).
#[derive(Default)]
pub struct Looks {
    kept: Vec<Kept>,
    channel: Option<(Sender<Worked>, Receiver<Worked>)>,
    queue: Arc<(std::sync::Mutex<std::collections::VecDeque<LookJob>>, std::sync::Condvar)>,
    workers: usize,
}

impl Looks {
    /// The look of a source worked out already (of any palette), without asking for one.
    pub fn peek(&self, source: &Source) -> Option<&Look> {
        let key = source.key();
        self.kept.iter().find(|e| e.0 == key && e.3.is_some()).and_then(|e| e.3.as_ref())
    }

    /// Whether a look asked for is still being worked out (what has come is taken in first).
    pub fn busy(&mut self) -> bool {
        if let Some((_, rx)) = &self.channel {
            while let Ok((key, p, look)) = rx.try_recv() {
                if let Some(e) = self.kept.iter_mut().find(|e| e.0 == key && e.2 == p) {
                    e.3 = Some(look);
                }
            }
        }
        self.kept.iter().any(|e| e.3.is_none())
    }

    /// The look of a source, or none while it is worked out.
    pub fn get(&mut self, ctx: &egui::Context, source: &Source, palette: Palette) -> Option<Look> {
        self.ask(ctx, source, palette, false)
    }

    /// [`Looks::get`], worked out before those asked for already (the map shown, over the layers' looks).
    pub fn get_first(&mut self, ctx: &egui::Context, source: &Source, palette: Palette) -> Option<Look> {
        self.ask(ctx, source, palette, true)
    }

    fn ask(&mut self, ctx: &egui::Context, source: &Source, palette: Palette, first: bool) -> Option<Look> {
        let (tx, rx) = self.channel.get_or_insert_with(channel);
        while let Ok((key, p, look)) = rx.try_recv() {
            if let Some(e) = self.kept.iter_mut().find(|e| e.0 == key && e.2 == p) {
                e.3 = Some(look);
            }
        }
        let tx = tx.clone();
        let pass = ctx.cumulative_pass_nr();
        let key = source.key();
        if let Some(e) = self.kept.iter_mut().find(|e| e.0 == key && e.2 == palette) {
            e.4 = pass;
            // (still to come: before the others)
            if first && e.3.is_none() {
                let mut q = self.queue.0.lock().unwrap();
                if let Some(at) = q.iter().position(|j| j.0 == key && j.1 == palette)
                    && let Some(job) = q.remove(at)
                {
                    q.push_front(job);
                }
            }
            return e.3.clone();
        }
        {
            let mut q = self.queue.0.lock().unwrap();
            let job = (key, palette, source.clone(), ctx.clone());
            if first {
                q.push_front(job);
            } else {
                q.push_back(job);
            }
        }
        self.queue.1.notify_one();
        if self.workers < LOOK_WORKERS {
            self.workers += 1;
            let queue = self.queue.clone();
            let _ = std::thread::Builder::new().name("terraflux-looks".into()).spawn(move || {
                loop {
                    let job = {
                        let (lock, cv) = &*queue;
                        let mut q = lock.lock().unwrap();
                        loop {
                            if let Some(j) = q.pop_front() {
                                break j;
                            }
                            // (the looks let go with their session: the thread ends)
                            if Arc::strong_count(&queue) == 1 {
                                return;
                            }
                            q = cv.wait_timeout(q, std::time::Duration::from_secs(1)).unwrap().0;
                        }
                    };
                    let (key, palette, src, c) = job;
                    let look = look_of(&src, palette);
                    if tx.send((key, palette, look)).is_err() {
                        return;
                    }
                    c.request_repaint();
                }
            });
        }
        self.kept.push((key, source.clone(), palette, None, pass));
        // the sources are held while their looks are: keep a few, and all those asked for at this pass or the last
        // (40 layers in view: those let go would be asked again at once, worked out again without end)
        while self.kept.len() > 24 {
            let Some(i) = (0..self.kept.len())
                .filter(|&i| self.kept[i].3.is_some() && self.kept[i].4 + 1 < pass)
                .min_by_key(|&i| self.kept[i].4)
            else {
                break;
            };
            self.kept.swap_remove(i);
        }
        None
    }
}

// The panes of the builder, each in a tab of the dock (see `app::Pane`).

/// The operators' library.
pub fn operators_pane(ui: &mut Ui, s: &mut Session, r: &Registry, lib: &Library) {
    egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| library(ui, s, r, lib));
}

/// The node selected: what it does, its inputs and settings.
pub fn node_pane(ui: &mut Ui, s: &mut Session, r: &Registry) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| crate::node_view::panel(ui, s, r));
    });
}

/// The model's graph: where in it, run up to the node, and the canvas (or the model as text).
pub fn model_pane(ui: &mut Ui, s: &mut Session, r: &Registry) {
    egui::Panel::top("builder_bar")
        .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::symmetric(8, 5)))
        .show(ui, |ui| {
            theme::quiet(ui);
            bar(ui, s, r)
        });
    if s.editor.classes && !s.editor.text {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui.visuals().panel_fill))
            .show(ui, |ui| crate::class_view::pane(ui, s, r));
    } else if s.editor.text {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::same(8)))
            .show(ui, |ui| text_view(ui, s));
    } else {
        // (the modern look: its corners rounded)
        let radius = if theme::modern() { 6 } else { 0 };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::canvas()).corner_radius(radius))
            .show(ui, |ui| canvas(ui, s, r));
    }
    rename_box(ui.ctx(), s, r);
    settings_panel(ui.ctx(), s, r);
    batch_rename(ui.ctx(), s, r);
    crate::my_nodes::dialog(ui.ctx(), s, r);
}

/// How wide the panel of a node's settings is, and the space between it and the box.
const PANEL_W: f32 = 340.0;
const PANEL_GAP: f32 = 8.0;

/// The settings of the node selected (the Node pane's own content) in a panel beside its box, at its right or, with
/// no room there, at its left, inside the canvas; placed again each frame from the box's place on the screen, so it
/// follows the view and the box. It shows the node selected (the first of those chosen, when there are several: the
/// pane then edits them together), and closes with its x, with Esc (the canvas sees to it), with a click on the empty
/// canvas, and when the scope changes or nothing is selected. Closed, it costs nothing.
fn settings_panel(ctx: &egui::Context, s: &mut Session, r: &Registry) {
    let Some(scope) = s.editor.panel.clone() else { return };
    let canvas = s.editor.canvas().filter(|_| scope == s.editor.path && !s.editor.text);
    let anchor = s.selected.clone().or_else(|| s.editor.chosen.iter().next().cloned());
    let (Some(canvas), Some(id)) = (canvas, anchor) else {
        s.editor.panel = None;
        return;
    };
    // (the box scrolled out of the canvas: nothing drawn, the panel stays open for when it is back)
    let Some(at) = s.editor.drawn_rect_of(&id).filter(|b| b.intersects(canvas)) else { return };
    let many = s.editor.chosen.iter().filter(|k| !crate::editor::is_source(k)).count();
    let title = if many >= 2 { format!("{many} nodes") } else { id };
    let right = at.right() + PANEL_GAP + PANEL_W + 24.0 <= canvas.right();
    let left = at.left() - PANEL_GAP - PANEL_W - 24.0 >= canvas.left();
    let (pos, pivot) = if right || !left {
        (egui::pos2(at.right() + PANEL_GAP, at.top()), egui::Align2::LEFT_TOP)
    } else {
        (egui::pos2(at.left() - PANEL_GAP, at.top()), egui::Align2::RIGHT_TOP)
    };
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::new("node settings panel"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(pivot)
        .fixed_pos(pos)
        .constrain_to(canvas)
        .show(ctx, |ui| {
            ui.set_width(PANEL_W);
            egui::ScrollArea::vertical()
                .id_salt("node settings scroll")
                .max_height((canvas.height() * 0.75 - 40.0).max(120.0))
                .auto_shrink([false, true])
                .show(ui, |ui| crate::node_view::panel(ui, s, r));
        });
    if !open {
        s.editor.panel = None;
    }
}

/// The model as text, with its problems above: only the lines in view are laid out (a model of many thousands
/// of nodes is a long text); the text made when it is first shown after an edit.
fn text_view(ui: &mut Ui, s: &mut Session) {
    use terraflux_exec::lint::Level;
    use terraflux_graph::Severity;
    if s.toml.is_none() {
        s.toml = Some(s.model.to_toml().unwrap_or_else(|e| e.to_string()));
    }
    let s = &*s;
    egui::Panel::top("model_problems").frame(egui::Frame::new()).show(ui, |ui| {
        if let Some(p) = &s.path {
            ui.label(RichText::new(p.display().to_string()).monospace());
        }
        if s.loading() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading and checking the data...");
            });
        }
        if let Some(e) = &s.load_error {
            ui.colored_label(ui.visuals().error_fg_color, format!("the inputs could not be read: {e}"));
        }
        let problems = s.shown_issues().count() + s.findings.len();
        ui.label(
            RichText::new(if problems == 0 {
                "No problem found in the model or its data.".to_string()
            } else {
                format!("{problems} problems found")
            })
            .strong(),
        );
        egui::ScrollArea::vertical().id_salt("problems").max_height(200.0).show(ui, |ui| {
            for i in s.shown_issues() {
                let c = if i.severity == Severity::Error {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().warn_fg_color
                };
                ui.colored_label(c, i.to_string());
            }
            for f in &s.findings {
                let c = match f.level {
                    Level::Error => ui.visuals().error_fg_color,
                    Level::Warning => ui.visuals().warn_fg_color,
                    Level::Info => ui.visuals().text_color(),
                };
                ui.colored_label(c, f.to_string());
            }
        });
        ui.separator();
    });
    let text = s.toml.as_deref().unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let height = ui.text_style_height(&egui::TextStyle::Monospace);
    egui::ScrollArea::both().auto_shrink([false, false]).show_rows(ui, height, lines.len(), |ui, range| {
        for l in &lines[range] {
            ui.label(RichText::new(*l).monospace());
        }
    });
}

/// The box to rename the node selected (ctrl+R): enter renames it, escape or a click elsewhere leaves it. A group
/// just made: its name asked for, with a tick to save it as a node of the user's library then.
fn rename_box(ctx: &egui::Context, s: &mut Session, r: &Registry) {
    let Some((id, mut name, focused)) = s.editor.renaming.take() else {
        s.editor.naming_group = None;
        return;
    };
    let mut mine = s.editor.naming_group;
    let (enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
        )
    });
    let at = s.editor.screen_of(&id).unwrap_or(ctx.content_rect().center());
    let area = egui::Area::new(egui::Id::new("rename node"))
        .order(egui::Order::Foreground)
        .fixed_pos(at - Vec2::new(120.0, 30.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(Margin::same(8)).show(ui, |ui| {
                let title = if mine.is_some() { "Name the new group".to_string() } else { format!("Rename {id}") };
                ui.label(RichText::new(title).strong());
                let out = egui::TextEdit::singleline(&mut name).desired_width(240.0).show(ui);
                // at first: the focus, and the whole name selected (typing replaces it)
                if !focused {
                    out.response.request_focus();
                    let mut state = out.state;
                    let all = egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(name.chars().count()),
                    );
                    state.cursor.set_char_range(Some(all));
                    state.store(ui.ctx(), out.response.id);
                }
                if let Some(save) = &mut mine {
                    ui.checkbox(save, "Also save it as my node")
                        .on_hover_text("a node of your library, to use in any model as one operator");
                }
                let hint = if mine.is_some() {
                    format!("enter: name it · esc: keep \"{id}\"")
                } else {
                    "enter: rename · esc: leave".to_string()
                };
                ui.label(RichText::new(hint).size(10.5).color(ui.visuals().weak_text_color()));
            });
        });
    s.editor.naming_group = mine;
    let away = ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    if enter {
        let path = s.editor.path.clone();
        let new = name.trim().to_string();
        if new != id {
            match crate::editor::rename_node(&mut s.source, &path, &id, &new) {
                Ok(()) => {
                    if path.is_empty() {
                        preview_follow(s, Some((&id, &new)));
                    }
                    if s.selected.as_deref() == Some(id.as_str()) {
                        select(s, r, &new);
                    }
                    if s.editor.chosen.remove(&id) {
                        s.editor.chosen.insert(new.clone());
                    }
                    s.fields.clear();
                    s.editor.message = None;
                    s.edited();
                }
                Err(e) => {
                    s.editor.message = Some(e);
                    s.editor.renaming = Some((id, name, true));
                    return;
                }
            }
        }
        // the group named: saved as a node of the user's too, when ticked (its dialog)
        if s.editor.naming_group.take() == Some(true) {
            crate::my_nodes::begin(s, r, &new);
        }
    } else if !escape && !away {
        s.editor.renaming = Some((id, name, true));
        return;
    }
    s.editor.naming_group = None;
    ctx.memory_mut(|m| {
        if let Some(f) = m.focused() {
            m.surrender_focus(f);
        }
    });
}

/// What the node shown gives; the cell under the pointer.
pub fn viewer_pane(ui: &mut Ui, s: &mut Session, r: &Registry) -> Option<Hover> {
    // files of the Files pane let go over the Viewer: a node each, and all of them layers of it
    let over = ui.max_rect();
    // a check run's results: said at the top, whichever map is shown
    if let Some(c) = &s.check {
        crate::runs_view::check_mark(ui, c);
    }
    let hover = preview(ui, s, r);
    if egui::DragAndDrop::has_payload_of_type::<DraggedFile>(ui.ctx())
        && ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| over.contains(p))
    {
        ui.painter().rect_stroke(over.shrink(2.0), 4.0, (2.0, theme::accent()), egui::StrokeKind::Inside);
        if ui.input(|i| i.pointer.any_released())
            && let Some(f) = egui::DragAndDrop::take_payload::<DraggedFile>(ui.ctx())
        {
            drop_on_viewer(s, r, &f.0);
        }
    }
    hover
}

/// Run up to a node (none: the whole model).
pub(crate) fn run_to(ui: &Ui, s: &mut Session, target: Option<String>) {
    let ctx = ui.ctx().clone();
    s.start_to(target, Box::new(move || ctx.request_repaint()));
}

/// Run up to the node selected, when it is a top-level node.
pub fn run_selected(ctx: &egui::Context, s: &mut Session) {
    if let Some(target) = runnable(s)
        && s.can_run_to()
    {
        let ctx = ctx.clone();
        s.start_to(Some(target), Box::new(move || ctx.request_repaint()));
    }
}

/// The selected node, when it is a top-level node (those run on their own).
fn runnable(s: &Session) -> Option<String> {
    s.selected.clone().filter(|id| s.editor.path.is_empty() && s.model.nodes.iter().any(|n| &n.id == id))
}

/// ctrl+Z undoes an edit (ctrl+shift+Z, ctrl+Y: does it again), ctrl+enter runs up to the node selected, del
/// deletes the nodes selected, ctrl+D duplicates them, ctrl+C and ctrl+V copy and paste them, ctrl+L arranges the
/// nodes, ctrl+R
/// renames the node selected, "/" searches the operators to add one; with the model's canvas in focus and the
/// pointer over it the arrows go to the node beside the one selected (kept in view) and enter shows its output:
/// whether to show the viewer.
pub fn keys(ui: &Ui, s: &mut Session, r: &Registry, canvas: bool) -> bool {
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    let mut show = false;
    // ctrl+Z undoes the last edit of the model, ctrl+shift+Z or ctrl+Y does it again (a field typed in undoes its
    // own text)
    s.history.tick(&s.source, ui.input(|i| i.pointer.any_down()));
    let (undo, redo) = ui.input_mut(|i| {
        if typing {
            return (false, false);
        }
        let redo = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z)
            || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
        (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), redo)
    });
    if undo || redo {
        undo_redo(s, redo);
    }
    // (the pointer over the canvas: elsewhere the arrows go through the maps shown)
    let over = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| s.editor.canvas().is_some_and(|r| r.contains(p)));
    if over {
        // (the canvas' keys come before the everywhere ones the same, in the next frame)
        crate::keymap::over(ui.ctx(), crate::keymap::Scope::Canvas);
    }
    // ctrl+F finds a node of the model (with the pointer over the canvas or the canvas in focus)
    let finding = !typing
        && (canvas || over)
        && s.editor.quick.is_none()
        && s.editor.renaming.is_none()
        && !s.editor.text
        && ui.input_mut(|i| crate::keymap::pressed(i, "canvas_find"));
    if finding && s.editor.find.is_none() {
        s.editor.find = Some(Default::default());
    }
    // (the keys of the canvas below read it too)
    let here = canvas
        && !typing
        && s.editor.quick.is_none()
        && s.editor.find.is_none()
        && s.editor.renaming.is_none()
        && !s.editor.text;
    // alt+shift and the arrows, C, M, H, V, K, R: the Align menu's entries, each one step of undo (distributing needs three)
    if here {
        let ids: Vec<&str> = crate::editor_view::ALIGN_KEYS.iter().map(|(id, _)| *id).collect();
        let hit = ui.input_mut(|i| crate::keymap::consume(i, &ids));
        if let Some((_, how)) = crate::editor_view::ALIGN_KEYS.iter().find(|(id, _)| hit.contains(id)) {
            use crate::editor_view::Align;
            let least = if matches!(how, Align::SpreadX | Align::SpreadY) { 3 } else { 2 };
            let few = chosen_ids(s).len() < least;
            if !few {
                match align_chosen(s, *how) {
                    Ok(true) => {
                        s.editor.message = None;
                        s.edited();
                    }
                    Ok(false) => {}
                    Err(e) => s.editor.message = Some(e),
                }
            }
        }
    }
    if canvas
        && over
        && !typing
        && s.editor.quick.is_none()
        && s.editor.find.is_none()
        && s.editor.renaming.is_none()
        && !s.editor.text
    {
        let (left, right, up, down, enter, settings) = ui.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            // (shift+Enter first: the Enter below would take it too)
            let settings = crate::keymap::pressed(i, "canvas_settings");
            (
                i.consume_key(none, egui::Key::ArrowLeft),
                i.consume_key(none, egui::Key::ArrowRight),
                i.consume_key(none, egui::Key::ArrowUp),
                i.consume_key(none, egui::Key::ArrowDown),
                i.consume_key(none, egui::Key::Enter),
                settings,
            )
        });
        // the settings of the node selected open beside its box
        if settings && let Some(id) = s.selected.clone().filter(|id| !crate::editor::is_source(id)) {
            select(s, r, &id);
            s.editor.chosen = [id].into();
            s.editor.panel = Some(s.editor.path.clone());
            s.editor.panel_focus = None;
        }
        let dir = [
            (left, egui::vec2(-1.0, 0.0)),
            (right, egui::vec2(1.0, 0.0)),
            (up, egui::vec2(0.0, -1.0)),
            (down, egui::vec2(0.0, 1.0)),
        ]
        .into_iter()
        .find(|(k, _)| *k)
        .map(|(_, d)| d);
        if let Some(d) = dir
            && let Some(id) = s.editor.neighbour(s.selected.as_deref(), d)
        {
            select(s, r, &id);
            s.editor.chosen = [id.clone()].into();
            s.editor.reveal(&id);
        }
        show = enter && s.selected.is_some();
    }
    let rename = !typing && ui.input_mut(|i| crate::keymap::pressed(i, "canvas_rename"));
    if rename && let Some(id) = s.selected.clone() {
        s.editor.text = false;
        s.editor.renaming = Some((id.clone(), id, false));
    }
    // (in the calculator's script ctrl+enter is its own, which gives the script to the node first)
    let calculator = crate::calc_view::editing(ui.ctx());
    let (run, delete, tidy, search) = ui.input_mut(|i| {
        // "/" as typed, whatever the keyboard's layout puts it on (taken away, so that it is not typed in the
        // search it opens)
        let slash = !typing && i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == "/"));
        if slash {
            i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == "/"));
        }
        (
            !calculator && crate::keymap::pressed(i, "canvas_run_to"),
            // delete, or backspace (the key macOS deletes with)
            !typing && crate::keymap::pressed(i, "canvas_delete"),
            !typing && crate::keymap::pressed(i, "canvas_arrange"),
            slash,
        )
    });
    // ctrl+D duplicates the nodes selected; ctrl+C copies them (as text, to the system's clipboard: to another
    // scope, model or window) and ctrl+V pastes them, with the model's tab in focus (the events taken, so that no
    // label copies its text then)
    // ctrl+G groups the nodes selected, ctrl+shift+G takes the group selected apart
    let (group, ungroup) = ui.input_mut(|i| {
        if !here {
            return (false, false);
        }
        // (the most specific first, as the table does)
        let hit = crate::keymap::consume(i, &["canvas_group", "canvas_ungroup"]);
        (hit.contains(&"canvas_group"), hit.contains(&"canvas_ungroup"))
    });
    if group {
        group_selected(s, r);
    }
    // B turns the nodes selected off (bypassed: their inputs passed on) or on again
    if here && ui.input_mut(|i| crate::keymap::pressed(i, "canvas_bypass")) {
        bypass_selected(s);
    }
    if ungroup {
        ungroup_selected(s, r);
    }
    // 1 to 9 over the canvas: the place of that slot; with ctrl: where the canvas looks kept in it
    if here
        && over
        && let Some(k) = ui.input_mut(crate::places::read_key)
    {
        crate::places::canvas_key(s, k);
    }
    let (duplicate, copy, paste) = ui.input_mut(|i| {
        if !here {
            return (false, false, None);
        }
        let duplicate = crate::keymap::pressed(i, "canvas_duplicate");
        let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
        let paste = i.events.iter().find_map(|e| match e {
            egui::Event::Paste(t) => crate::editor::clip_nodes(t),
            _ => None,
        });
        if copy && (!chosen(s).is_empty() || s.editor.note_chosen.is_some()) {
            i.events.retain(|e| !matches!(e, egui::Event::Copy));
        }
        if paste.is_some() {
            i.events.retain(|e| !matches!(e, egui::Event::Paste(_)));
        }
        (duplicate, copy, paste)
    });
    if duplicate {
        // (the boxes of what the scope reads chosen get copies of their own, one step of undo each)
        let boxes: Vec<String> = s.editor.chosen.iter().filter(|k| crate::editor::is_source(k)).cloned().collect();
        let boxes = if boxes.is_empty() {
            s.selected.iter().filter(|k| crate::editor::is_source(k)).cloned().collect()
        } else {
            boxes
        };
        let (nodes, notes) = chosen_with_notes(s);
        if nodes.is_empty() && notes.is_empty() {
            duplicate_sources(s, &boxes);
        } else {
            put(s, r, &nodes, &notes, None, true);
        }
    }
    if copy {
        let (nodes, notes) = chosen_with_notes(s);
        if !nodes.is_empty() || !notes.is_empty() {
            ui.ctx().copy_text(crate::editor::clip_text(&nodes, &notes));
        }
    }
    if let Some((nodes, notes)) = paste {
        // where the pointer is on the canvas, else beside where they were
        let at = ui.input(|i| i.pointer.latest_pos()).and_then(|p| s.editor.graph_at(p));
        put(s, r, &nodes, &notes, at.map(|p| [p.x, p.y]), false);
    }
    if search && s.editor.quick.is_none() {
        s.editor.quick = Some(Quick::default());
    }
    if run && s.can_run_to() {
        let target = runnable(s);
        if target.is_some() {
            run_to(ui, s, target);
        }
    }
    if tidy {
        arrange(s, r);
    }
    if delete {
        // a note or a frame selected: it, not the nodes
        match s.editor.note_chosen.take() {
            Some(id) => note_action(ui, s, Action::RemoveNote(id)),
            None => delete_chosen(s),
        }
    }
    show
}

/// What the canvas asked of its notes and frames ([`crate::notes`]): in the model, a step of undo each (a drag one
/// step), named. Not an edit of the graph: the nodes' results stay up to date.
fn note_action(ui: &Ui, s: &mut Session, a: Action) {
    let path = s.editor.path.clone();
    let at = ui.ctx().pointer_latest_pos().unwrap_or_default() + Vec2::new(16.0, 16.0);
    let open = |s: &mut Session, id: &str| {
        let text = s.source.notes.iter().find(|n| n.id == id).map(|n| n.text.clone()).unwrap_or_default();
        s.editor.note_editing = Some((id.to_string(), text, false));
        s.editor.note_window_at = at;
    };
    let name = match a {
        Action::AddNote(p) => {
            let id = s.source.new_note_id(false);
            s.source.notes.push(terraflux_graph::Note {
                id: id.clone(),
                scope: path,
                at: Some(p),
                ..Default::default()
            });
            s.editor.note_chosen = Some(id.clone());
            open(s, &id);
            "added a note"
        }
        Action::FrameChosen => {
            let nodes: Vec<String> = chosen_ids(s).into_iter().filter(|k| !crate::editor::is_source(k)).collect();
            if nodes.is_empty() {
                return;
            }
            // (out of the frames they were in)
            for n in s.source.notes.iter_mut().filter(|n| n.scope == path) {
                n.nodes.retain(|k| !nodes.contains(k));
            }
            let id = s.source.new_note_id(true);
            let text = "A frame".to_string();
            s.source.notes.push(terraflux_graph::Note {
                id: id.clone(),
                scope: path,
                text,
                nodes,
                ..Default::default()
            });
            s.source.tidy_notes();
            s.editor.note_chosen = Some(id.clone());
            open(s, &id);
            "added a frame"
        }
        Action::EditNote(id) => {
            open(s, &id);
            return;
        }
        Action::MoveNote(id, p) => {
            let Some(n) = s.source.notes.iter_mut().find(|n| n.id == id) else { return };
            n.at = Some(p);
            "a note moved"
        }
        Action::SetNote(id, text) => {
            let Some(n) = s.source.notes.iter_mut().find(|n| n.id == id) else { return };
            if n.text == text {
                return;
            }
            n.text = text;
            if n.is_frame() { "the title of a frame" } else { "the text of a note" }
        }
        Action::NoteColour(id, c) => {
            let Some(n) = s.source.notes.iter_mut().find(|n| n.id == id) else { return };
            n.colour = c;
            if n.is_frame() { "the colour of a frame" } else { "the colour of a note" }
        }
        Action::RemoveNote(id) => {
            let Some(k) = s.source.notes.iter().position(|n| n.id == id) else { return };
            let gone = s.source.notes.remove(k);
            if s.editor.note_editing.as_ref().is_some_and(|(e, _, _)| *e == id) {
                s.editor.note_editing = None;
            }
            if gone.is_frame() { "deleted a frame" } else { "deleted a note" }
        }
        Action::JoinFrame(f, id) => {
            let Some(n) = s.source.notes.iter_mut().find(|n| n.id == f) else { return };
            if n.nodes.contains(&id) {
                return;
            }
            n.nodes.push(id);
            "a node into a frame"
        }
        Action::LeaveFrame(f, id) => {
            let Some(n) = s.source.notes.iter_mut().find(|n| n.id == f) else { return };
            n.nodes.retain(|k| *k != id);
            s.source.tidy_notes();
            "a node out of a frame"
        }
        _ => return,
    };
    s.history.name(name);
    s.history.changed(&s.source);
    s.dirty = true;
}

/// Delete the nodes selected (those chosen, else the one in the inspector): one step of undo.
fn delete_chosen(s: &mut Session) {
    let mut gone: Vec<String> = s.editor.chosen.iter().cloned().collect();
    if gone.is_empty() {
        gone.extend(s.selected.clone());
    }
    let path = s.editor.path.clone();
    // (the boxes of one input together, so the order of the selection does not matter)
    let (removed, result) = crate::editor::remove_boxes(&mut s.source, &path, &gone);
    if let Err(e) = result {
        s.editor.message = Some(e);
    }
    if removed {
        if s.selected.as_ref().is_some_and(|x| gone.contains(x)) {
            s.selected = None;
        }
        if s.preview.as_ref().is_some_and(|(n, _)| gone.contains(n)) {
            s.preview = None;
        }
        s.editor.chosen.clear();
        s.edited();
    }
}

/// Another box of the reference of each box of what the scope reads in `keys` (a copy: `$land#2`...), a step below
/// it; the copies become the boxes selected (one: the one in the pane). One step of undo.
fn duplicate_sources(s: &mut Session, keys: &[String]) {
    let path = s.editor.path.clone();
    let mut made = Vec::new();
    for key in keys {
        // (the box as the scene has it, else none to copy)
        let Some((_, rect)) = s.editor.rects_of(std::slice::from_ref(key)).into_iter().next() else { continue };
        made.push(crate::editor::duplicate_source(&mut s.source, &path, key, [rect.min.x, rect.max.y + 16.0]));
    }
    if made.is_empty() {
        return;
    }
    if let [one] = made.as_slice() {
        s.selected = Some(one.clone());
    }
    s.editor.chosen = made.into_iter().collect();
    s.editor.message = None;
    s.edited();
}

/// Copies of the nodes `ids` (they keep what they read, the links among them go to the copies; selected after),
/// where they were moved by `by` (graph units), else a step down and to the right.
fn copy_nodes(s: &mut Session, r: &Registry, ids: &[String], by: Option<[f32; 2]>) {
    let ids: Vec<&String> = ids.iter().collect();
    let nodes = placed(s, &ids);
    let at = by.and_then(|d| nodes.first().and_then(|n| n.pos).map(|p| [p[0] + d[0], p[1] + d[1]]));
    let notes = frames_of(s, &nodes);
    put(s, r, &nodes, &notes, at, true);
}

/// The frames of the scope shown around nodes that are all among `nodes`.
fn frames_of(s: &Session, nodes: &[Node]) -> Vec<terraflux_graph::Note> {
    let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    crate::editor::frames_around(&s.source, &s.editor.path, &ids)
}

/// What a copy or a duplicate takes: the note or the frame selected (a frame with its nodes), else the nodes chosen
/// with the frames around them all.
fn chosen_with_notes(s: &Session) -> (Vec<Node>, Vec<terraflux_graph::Note>) {
    if let Some(id) = &s.editor.note_chosen
        && let Some(n) = s.source.notes_of(&s.editor.path).find(|n| &n.id == id)
    {
        let ids: Vec<&String> = n.nodes.iter().collect();
        return (placed(s, &ids), vec![n.clone()]);
    }
    let nodes = chosen(s);
    let notes = frames_of(s, &nodes);
    (nodes, notes)
}

/// The nodes chosen of the scope shown, by id (the boxes of what the scope reads left out).
fn chosen_ids(s: &Session) -> Vec<String> {
    let Some(nodes) = s.source.scope(&s.editor.path) else { return Vec::new() };
    nodes.iter().filter(|n| s.editor.chosen.contains(&n.id)).map(|n| n.id.clone()).collect()
}

/// Put the nodes chosen in line as `how` says, by their boxes' real sizes (one step of undo). The model's inputs
/// shown in a group's scope are not nodes: they stay. Whether anything moved.
fn align_chosen(s: &mut Session, how: crate::editor_view::Align) -> Result<bool, String> {
    let path = s.editor.path.clone();
    let ids = chosen_ids(s);
    let boxes = s.editor.rects_of(&ids);
    if boxes.len() < 2 {
        return Ok(false);
    }
    let at: std::collections::HashMap<String, [f32; 2]> =
        placed(s, &ids.iter().collect::<Vec<_>>()).into_iter().filter_map(|n| n.pos.map(|p| (n.id, p))).collect();
    let moves = crate::editor_view::aligned(how, &boxes);
    for (id, d) in &moves {
        if let Some(p) = at.get(id) {
            crate::editor::move_node(&mut s.source, &path, id, [p[0] + d.x, p[1] + d.y])?;
        }
    }
    Ok(!moves.is_empty())
}

/// Freeze (`on`) or thaw the nodes chosen that are not so yet: the first one refused (the model not saved) stops it.
fn freeze_chosen(s: &mut Session, on: bool) -> Result<bool, String> {
    let path = s.editor.path.clone();
    let mut any = false;
    for id in chosen_ids(s) {
        let was = s.source.scope(&path).and_then(|v| v.iter().find(|n| n.id == id)).is_some_and(|n| n.frozen);
        if was != on {
            s.freeze(&path, &id, on)?;
            any = true;
        }
    }
    Ok(any)
}

/// The model as it was before its last edit (`redo`: the edit undone last made again); the nodes selected or shown
/// that are no more, let go.
pub fn undo_redo(s: &mut Session, redo: bool) {
    let done = if redo { s.history.redo(&mut s.source) } else { s.history.undo(&mut s.source) };
    if !done {
        return;
    }
    forget_missing(s);
    s.edited();
}

/// After the model was replaced (undone, read again from its file): the nodes selected or shown that are no more,
/// and the containers entered that are no more, let go.
pub fn forget_missing(s: &mut Session) {
    s.editor.renaming = None;
    s.editor.message = None;
    while s.source.scope(&s.editor.path).is_none() {
        s.editor.path.pop();
    }
    let ids: std::collections::HashSet<String> =
        s.source.scope(&s.editor.path).map(|n| n.iter().map(|n| n.id.clone()).collect()).unwrap_or_default();
    // (the box of something the scope reads: kept, unless it is an input of the model no more)
    let inputs = &s.source.inputs;
    let here = |id: &String| match crate::editor::base_ref(id).strip_prefix('$') {
        Some(name) => inputs.contains_key(name),
        None => ids.contains(id) || crate::editor::is_source(id),
    };
    s.editor.chosen.retain(here);
    if s.selected.as_ref().is_some_and(|id| !here(id)) {
        s.selected = None;
    }
    if s.preview.as_ref().is_some_and(|(n, _)| s.source.node(n).is_none()) {
        s.preview = None;
    }
}

/// The nodes selected in the scope shown (else the node selected), each with its place on the canvas.
fn chosen(s: &Session) -> Vec<Node> {
    let mut ids: Vec<&String> = s.editor.chosen.iter().collect();
    if ids.is_empty() {
        ids.extend(s.selected.as_ref());
    }
    placed(s, &ids)
}

/// The nodes `ids` of the scope shown (the boxes of what the scope reads left out), each with its place on the
/// canvas.
fn placed(s: &Session, ids: &[&String]) -> Vec<Node> {
    let Some(nodes) = s.source.scope(&s.editor.path) else { return Vec::new() };
    let mut ids = ids.to_vec();
    ids.retain(|id| !crate::editor::is_source(id));
    let auto = crate::editor_view::auto_positions(nodes);
    nodes
        .iter()
        .filter(|n| ids.contains(&&n.id))
        .map(|n| {
            let mut c = n.clone();
            c.pos = Some(n.pos.unwrap_or(auto[&n.id]));
            c
        })
        .collect()
}

/// Add nodes copied to the scope shown, as new nodes (new ids; their connections from outside them kept when
/// `outside`), with the notes and frames copied with them: the first of them at `at` (graph units) and the others
/// as they were around it, else a step down and to the right of where they were (more steps while a node is
/// there). They become the nodes selected (a note pasted alone, the note selected).
fn put(
    s: &mut Session,
    r: &Registry,
    copies: &[Node],
    notes: &[terraflux_graph::Note],
    at: Option<[f32; 2]>,
    outside: bool,
) {
    let from = match copies.first() {
        Some(first) => first.pos.unwrap_or([0.0, 0.0]),
        None => match notes.iter().find_map(|n| n.at) {
            Some(p) => p,
            None => return,
        },
    };
    let path = s.editor.path.clone();
    let offset = match at {
        Some(p) => [p[0] - from[0], p[1] - from[1]],
        None => {
            let places: Vec<[f32; 2]> =
                s.source.scope(&path).map(|n| n.iter().filter_map(|n| n.pos).collect()).unwrap_or_default();
            let mut d = [40.0, 40.0];
            while places.iter().any(|q| (q[0] - from[0] - d[0]).abs() < 5.0 && (q[1] - from[1] - d[1]).abs() < 5.0) {
                d = [d[0] + 40.0, d[1] + 40.0];
            }
            d
        }
    };
    match crate::editor::paste_nodes(&mut s.source, &path, copies, offset, outside) {
        Ok(ids) => {
            let new = copies.iter().map(|n| n.id.clone()).zip(ids.iter().cloned()).collect();
            let pasted = crate::editor::paste_notes(&mut s.source, &path, notes, &new, offset);
            s.editor.chosen = ids.iter().cloned().collect();
            s.editor.note_chosen = if ids.is_empty() { pasted.into_iter().next() } else { None };
            if let [id] = ids.as_slice() {
                select(s, r, id);
            }
            s.editor.message = None;
            s.edited();
        }
        Err(e) => s.editor.message = Some(e),
    }
}

/// The chart a plot's settings ask of a table: its kind (`chart`: bars, lines, points, boxes; else lines along a
/// date, layer, step or year when the table has one, bars when not), the columns drawn (`y`, comma-separated),
/// along `x`, a group by `by`; what is not given as the kind suggests.
pub fn plot_chart(c: &terraflux_graph::PlotChart, t: &terraflux_ops::Table) -> crate::charts::Chart {
    use crate::charts::{Chart, Kind};
    let text = |k: &str| {
        let v = match k {
            "chart" => &c.kind,
            "x" => &c.x,
            "y" => &c.y,
            _ => &c.by,
        };
        v.as_deref().map(str::trim).filter(|v| !v.is_empty())
    };
    let column = |name: &str| t.columns.iter().position(|c| c.eq_ignore_ascii_case(name.trim()));
    let along = ["date", "year", "step", "layer"].iter().any(|c| column(c).is_some());
    let kinds = Kind::of(t);
    let kind = match text("chart") {
        Some(c) => kinds.iter().copied().find(|k| k.name().eq_ignore_ascii_case(c)),
        None => Some(if along { Kind::Lines } else { Kind::Bars }).filter(|k| kinds.contains(k)),
    };
    let Some(kind) = kind else { return Chart::default() };
    let mut chart = Chart::suggested(t, kind);
    if let Some(x) = text("x").and_then(column) {
        chart.x = Some(x);
    }
    if let Some(y) = text("y") {
        let ys: Vec<usize> = y.split(',').filter_map(column).collect();
        if !ys.is_empty() {
            chart.columns = ys;
        }
    }
    if let Some(by) = text("by").and_then(column) {
        chart.by = Some(by);
    }
    chart
}

/// The output of a node to show first: a map, a stack or a series, else the first.
pub(crate) fn first_output(n: &Node, r: &Registry) -> Option<String> {
    let outs = crate::editor::output_ports(n, r);
    outs.iter()
        .find(|(_, t)| matches!(t, Type::Raster | Type::Map | Type::Stack | Type::Series))
        .or(outs.first())
        .map(|(p, _)| p.clone())
}

/// Where the viewer finds an output of a node of the scope `path`: the node itself at the top level; inside groups
/// the top-level container, which gives what its body's nodes gave as `node.port` (`inner.node.port` for a group in
/// it): a group's, a switch's branch that ran (`branch.node.port`), a loop's last step, a `control.each`'s last
/// element.
pub fn shown_at(s: &Session, path: &[String], id: &str, port: &str) -> Option<(String, String)> {
    crate::trace::shown_key(&s.source, path, id, port)
}

/// The step of a loop whose body is shown (its last, or one chosen): kept by the next run when it was not.
fn step_chooser(ui: &mut Ui, s: &mut Session, node: &str, op: &str, times: Option<usize>, named: bool) {
    let each = op == "control.each";
    ui.separator();
    // (the loop's name when there are several on the way: `outer step`, `inner step`)
    let word = if each { "element" } else { "step" };
    match (named, node.rsplit('/').next()) {
        (true, Some(id)) => ui.label(format!("{id} {word}")),
        _ => ui.label(word),
    };
    let chosen = s.loop_step.get(node).copied();
    if ui.selectable_label(chosen.is_none(), "last").on_hover_text("what the loop gives").clicked() {
        s.choose_step(node, None);
    }
    let mut k = chosen.unwrap_or(1);
    let drag = egui::DragValue::new(&mut k).range(1..=times.unwrap_or(100_000).max(1));
    let r = ui.add(drag).on_hover_text(if each { "an element of the loop" } else { "a step of the loop" });
    if r.changed() || (r.clicked() && chosen.is_none()) {
        s.choose_step(node, Some(k));
    }
    if !s.step_kept(node) {
        let r = ui.add_enabled(!s.running(), egui::Button::new("Run to see it").small());
        if r.on_hover_text("the run keeps what the body gives at that step").clicked() {
            // (the top-level node that holds the loop run again, not taken from the cache: its body sends that step;
            // a frozen one stays)
            let top = node.split('/').next().unwrap_or(node);
            {
                let mut c = s.cache.lock().unwrap();
                if !c.holds(top) {
                    c.forget(top);
                }
            }
            let ctx = ui.ctx().clone();
            s.start_to(Some(top.to_string()), Box::new(move || ctx.request_repaint()));
        }
    }
}

/// The node of a group's body an output shown is of (`inner.node.port` of the group `node`), and the place of its
/// outputs there (`inner.node`); none for a node's own output.
pub fn inner_of(s: &Session, node: &str, port: &str) -> Option<(Node, String)> {
    let (place, _) = port.rsplit_once('.')?;
    let mut nodes = &s.source.nodes;
    let mut n = nodes.iter().find(|n| n.id == node)?;
    for id in place.split('.') {
        nodes = &n.body.as_ref()?.nodes;
        n = nodes.iter().find(|n| n.id == id)?;
    }
    Some((n.clone(), place.to_string()))
}

/// Select a node and show its first output.
pub fn select(s: &mut Session, r: &Registry, id: &str) {
    if s.selected.as_deref() != Some(id) {
        s.fields.clear();
    }
    s.selected = Some(id.to_string());
    let path = s.editor.path.clone();
    if let Some(n) = s.source.scope(&path).and_then(|ns| ns.iter().find(|n| n.id == id))
        && let Some(port) = first_output(n, r)
        && let Some((node, port)) = shown_at(s, &path, id, &port)
    {
        // (another node: its first band, not the one chosen for the last)
        let place = |q: &str| q.rsplit_once('.').map(|(a, _)| a.to_string());
        if s.preview.as_ref().is_none_or(|(p, q)| *p != node || place(q) != place(&port)) {
            s.preview_band = 0;
            s.preview_chosen = false;
        }
        s.preview = Some((node, port));
    }
}

/// The bands of the file a `raster.read` of the top level reads: from its last run, else from the file's header
/// (relative to the model's folder); none when neither is known.
fn bands_of(s: &Session, id: &str) -> Option<usize> {
    if let Some(Value::Raster(r)) = s.outputs.get(id).and_then(|o| o.get("raster")) {
        return Some(r.layers.len());
    }
    let n = s.source.nodes.iter().find(|n| n.id == id)?;
    // (not a file on the web: its header is not read in the window's thread)
    let path = std::path::PathBuf::from(n.params.get("path")?.as_str().filter(|p| !terraflux_graph::is_sent(p))?);
    let path = match (&s.path, path.is_relative()) {
        (Some(model), true) => model.parent()?.join(path),
        _ => path,
    };
    terraflux_ops::files::Rasters::open(&path.to_string_lossy(), None, None).ok().map(|r| r.layers.len())
}

/// Where a new node goes: to the right of the node `from` (below what is there already), else below every node.
pub fn beside(nodes: &[Node], from: Option<&str>) -> [f32; 2] {
    let auto = crate::editor_view::auto_positions(nodes);
    let at = |n: &Node| n.pos.unwrap_or(auto[&n.id]);
    match from.and_then(|id| nodes.iter().find(|n| n.id == id)) {
        Some(n) => {
            let p = at(n);
            let right = [p[0] + crate::editor_view::node_width(n, crate::editor_view::standard()) + 70.0, p[1]];
            // below what is there already
            let taken =
                |q: [f32; 2]| nodes.iter().any(|m| (at(m)[0] - q[0]).abs() < 100.0 && (at(m)[1] - q[1]).abs() < 90.0);
            let mut q = right;
            while taken(q) {
                q[1] += 110.0;
            }
            q
        }
        None => [0.0, nodes.iter().map(|n| at(n)[1] + 130.0).fold(0.0, f32::max)],
    }
}

/// Add a node of an operator next to the one selected, its first input fed by the selected node's first output
/// that fits; it becomes the node selected.
pub fn add(s: &mut Session, r: &Registry, op: &str, params: &[(&str, serde_json::Value)]) -> Result<String, String> {
    add_at(s, r, op, params, None)
}

/// The operators that read a file, a node of one named by its file when added with it.
const READERS: [&str; 3] = ["raster.read", "vector.read", "table.read"];

/// Add a node of an operator: at a place of the graph, if given (nothing connected to it), else as [`add`] does.
pub fn add_at(
    s: &mut Session,
    r: &Registry,
    op: &str,
    params: &[(&str, serde_json::Value)],
    at: Option<[f32; 2]>,
) -> Result<String, String> {
    add_named_at(s, r, op, params, at, None)
}

/// [`add_at`], the node named `name` (made unique) when given.
fn add_named_at(
    s: &mut Session,
    r: &Registry,
    op: &str,
    params: &[(&str, serde_json::Value)],
    at: Option<[f32; 2]>,
    name: Option<&str>,
) -> Result<String, String> {
    let path = s.editor.path.clone();
    let nodes = s.source.scope(&path).cloned().unwrap_or_default();
    let from = match at {
        Some(_) => None,
        None => s.selected.as_ref().and_then(|id| nodes.iter().find(|n| &n.id == id)).cloned(),
    };
    let pos = at.unwrap_or_else(|| beside(&nodes, from.as_ref().map(|n| n.id.as_str())));
    // (a node that reads a file named by it: landuse_1997, not raster_read_2)
    let name = match params.iter().find(|(k, _)| *k == "path") {
        _ if name.is_some() => name.map(str::to_string),
        Some((_, serde_json::Value::String(p))) if READERS.contains(&op) => crate::editor::id_of_file(p),
        _ => None,
    };
    let id = crate::editor::add_node_named(&mut s.source, r, &path, op, name.as_deref(), pos)?;
    if s.source.scope(&path).is_some_and(|v| v.iter().any(|n| n.id == id)) {
        for (k, v) in params {
            crate::editor::set_param(
                &mut s.source,
                &path,
                &id,
                k,
                &match v {
                    serde_json::Value::String(t) => t.clone(),
                    v => v.to_string(),
                },
            )?;
        }
        if let Some(f) = &from {
            feed(s, r, &path, &id, f);
        }
    }
    s.edited();
    select(s, r, &id);
    Ok(id)
}

/// Connect a node just added to the node `from`: the first input it must have, else the first a value of `from`
/// fits, fed by the first output of `from` that fits it.
pub fn feed(s: &mut Session, r: &Registry, path: &[String], id: &str, from: &Node) {
    let Some(n) = s.source.scope(path).and_then(|v| v.iter().find(|n| n.id == id)).cloned() else { return };
    let outs = crate::editor::output_ports(from, r);
    let ins = crate::editor::input_ports(&n, r);
    let target = ins
        .iter()
        .find(|(_, _, req)| *req)
        .or_else(|| ins.iter().find(|(_, ty, _)| outs.iter().any(|(_, t)| t.fits(*ty))))
        .cloned();
    if let Some((port, ty, _)) = target
        && let Some((out, _)) = outs.iter().find(|(_, t)| t.fits(ty))
    {
        let _ = crate::editor::connect(&mut s.source, r, path, &format!("{}.{out}", from.id), id, &port);
    }
}

/// The files of vector features the dialogs offer (GDAL reads others too).
pub const VECTOR_EXTENSIONS: [&str; 8] = terraflux_ops::files::VECTOR_EXTENSIONS;

/// An operator's whole name as the lists write it: the icon of its `family`, its subject (`stack.`) in a weaker
/// colour than the rest (`of`); on the colour of a row `selected`, both in the selection's.
pub fn op_name(ui: &Ui, name: &str, family: crate::family::Family, selected: bool) -> egui::text::LayoutJob {
    let at = name.find('.').map_or(0, |k| k + 1);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let v = ui.visuals();
    let (weak, strong) = if selected {
        (v.selection.stroke.color.gamma_multiply(0.75), v.selection.stroke.color)
    } else {
        (v.weak_text_color(), v.strong_text_color())
    };
    let mut job = egui::text::LayoutJob::default();
    // (the family's icon before it, in the family's colour: the selection's on a row selected)
    let ink = if selected { v.selection.stroke.color } else { family.colour(v.dark_mode) };
    let icon = egui::TextFormat {
        valign: egui::Align::Center,
        ..egui::TextFormat::simple(crate::family::icon_font(ui.ctx(), font.size), ink)
    };
    job.append(family.icon(), 0.0, icon);
    job.append(&name[..at], 6.0, egui::TextFormat::simple(font.clone(), weak));
    job.append(&name[at..], 0.0, egui::TextFormat::simple(font, strong));
    job
}

/// "Open its documentation" in the right-click menu of an operator of the library: its page, in the browser. Whether
/// it was clicked.
fn docs_item(ui: &mut Ui, op: &str) -> bool {
    let help = "this operator's page in the operator reference, in the browser";
    let clicked = ui.button("Open its documentation").on_hover_text(help).clicked();
    if clicked {
        crate::docs::open(&crate::docs::page(&crate::docs::op_url(op)));
    }
    clicked
}

/// The operators as a classic menu (as Photoshop's): the favourites by colour, then a submenu per subject, its
/// groups a level below; an operator chosen is added after the node selected. Whether one was.
pub fn operators_menu(ui: &mut Ui, s: &mut Session, r: &Registry, lib: &Library) -> bool {
    let mut chosen: Option<String> = None;
    let item = |ui: &mut Ui, e: &Entry, chosen: &mut Option<String>| {
        let colls = crate::settings::collections_of(&e.name);
        let resp = ui
            .add(egui::Button::new(op_name(ui, &e.name, e.family(), false)).right_text(RichText::new(" ".repeat(3 * colls.len()))));
        for (i, c) in colls.iter().rev().enumerate() {
            let x = resp.rect.right() - 6.0 - i as f32 * 10.0;
            let sq = egui::Rect::from_center_size(egui::pos2(x - 3.5, resp.rect.center().y), Vec2::splat(7.0));
            ui.painter().rect_filled(sq, 1.0, crate::settings::COLLECTIONS[*c as usize].1);
        }
        resp.context_menu(|ui| {
            if docs_item(ui, &e.name) {
                ui.close();
            }
        });
        if resp.on_hover_text(&e.doc).clicked() {
            *chosen = Some(e.name.clone());
            ui.close();
        }
    };
    ui.set_min_width(200.0);
    if ui.button("Open a raster or vectors...    ctrl+O").clicked() {
        ui.close();
        open_data(s, r);
    }
    ui.separator();
    ui.menu_button("Favourites", |ui| {
        let mut any = false;
        for (k, (_, colour)) in crate::settings::COLLECTIONS.iter().enumerate() {
            let ops = crate::settings::in_collection(k as u8);
            if ops.is_empty() {
                continue;
            }
            any = true;
            let label = RichText::new(format!("■  {}", crate::settings::collection_name(k as u8))).color(*colour);
            ui.menu_button(label, |ui| {
                for e in lib.entries.iter().filter(|e| ops.contains(&e.name)) {
                    item(ui, e, &mut chosen);
                }
            });
        }
        if !any {
            ui.label(RichText::new("none yet: right-click an operator to put it in one").weak().size(11.0));
        }
    });
    ui.separator();
    for (subject, _) in SUBJECTS.iter().chain([("Other", &[][..])].iter()) {
        let in_it: Vec<&Entry> = lib.entries.iter().filter(|e| e.subject == *subject).collect();
        if in_it.is_empty() {
            continue;
        }
        ui.menu_button(*subject, |ui| {
            for e in in_it.iter().filter(|e| e.group.is_none()) {
                item(ui, e, &mut chosen);
            }
            let mut groups: Vec<&str> = in_it.iter().filter_map(|e| e.group).collect();
            groups.dedup();
            if !groups.is_empty() && in_it.iter().any(|e| e.group.is_none()) {
                ui.separator();
            }
            for g in groups {
                ui.menu_button(g, |ui| {
                    for e in in_it.iter().filter(|e| e.group == Some(g)) {
                        item(ui, e, &mut chosen);
                    }
                });
            }
        });
    }
    match chosen {
        Some(op) => {
            if let Err(e) = add(s, r, &op, &[]) {
                s.editor.message = Some(e);
            }
            true
        }
        None => false,
    }
}

/// Open a raster or vector features (ctrl+O): a node that reads the file chosen, after the node selected.
pub fn open_data(s: &mut Session, r: &Registry) {
    let mut both: Vec<&str> = terraflux_ops::files::RASTER_EXTENSIONS.to_vec();
    both.extend(VECTOR_EXTENSIONS);
    let Some(p) = rfd::FileDialog::new()
        .set_title("A raster or vector features")
        .add_filter("Rasters and vectors", &both)
        .add_filter("Rasters", &terraflux_ops::files::RASTER_EXTENSIONS)
        .add_filter("Vectors", &VECTOR_EXTENSIONS)
        .add_filter("Every file", &["*"])
        .pick_file()
    else {
        return;
    };
    let op = if is_vector(&p) { "vector.read" } else { "raster.read" };
    if let Err(e) = add(s, r, op, &[("path", p.to_string_lossy().into_owned().into())]) {
        s.editor.message = Some(e);
    }
}

/// Whether a file is of vector features, by its extension.
/// Whether a file is a table of values (`.csv`, `.tsv`).
pub fn is_table(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|e| ["csv", "tsv"].contains(&e.to_string_lossy().to_lowercase().as_str()))
}

pub fn is_vector(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|e| VECTOR_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// Whether a file is a raster, by its extension.
pub fn is_raster(p: &std::path::Path) -> bool {
    p.extension()
        .is_some_and(|e| terraflux_ops::files::RASTER_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// A node that reads a file (a raster's `raster.read`, vector features' `vector.read`), at a place of the graph or
/// after the node selected (a file of neither kind: read as a raster, GDAL knows many more).
pub fn add_file(s: &mut Session, r: &Registry, p: &Path, at: Option<[f32; 2]>) -> Result<String, String> {
    // a folder: its rasters as one stack (a time series of maps, a layer each, in the order of their names)
    if p.is_dir() {
        let rasters = std::fs::read_dir(p)
            .map(|d| d.flatten().filter(|e| e.path().is_file() && is_raster(&e.path())).count())
            .unwrap_or(0);
        if rasters == 0 {
            return Err(format!("{}: no raster in the folder", p.display()));
        }
        return add_at(s, r, "raster.read", &[("path", p.to_string_lossy().into_owned().into())], at);
    }
    add_at(s, r, read_op_of(p), &[("path", p.to_string_lossy().into_owned().into())], at)
}

/// Whether an operator reads a file of a kind that can be changed (a node's menu offers "Change file...").
pub fn reads_file(op: &str) -> bool {
    matches!(op, "raster.read" | "vector.read" | "table.read")
}

/// The operator that reads a file, by its kind (as [`add_file`] chooses it).
fn read_op_of(p: &Path) -> &'static str {
    if is_table(p) {
        "table.read"
    } else if is_vector(p) {
        "vector.read"
    } else {
        "raster.read"
    }
}

/// Whether a single file let go on a node would change the file that node reads: a data file (not a folder, not a
/// model) of the kind its operator reads.
pub fn fits_read(op: &str, p: &Path) -> bool {
    reads_file(op)
        && p.is_file()
        && !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml"))
        && read_op_of(p) == op
}

/// The dialog that picks the file of a read operator, with the filters of its kind.
fn file_dialog_for(op: &str) -> rfd::FileDialog {
    let d = rfd::FileDialog::new().set_title("The file to read");
    match op {
        "vector.read" => d.add_filter("Vectors", &VECTOR_EXTENSIONS),
        "table.read" => d.add_filter("Tables", &["csv", "tsv", "txt", "json"]),
        _ => d.add_filter("Rasters", &terraflux_ops::files::RASTER_EXTENSIONS),
    }
    .add_filter("Every file", &["*"])
}

/// A read node made to read another file, as a setting changed (one step of undo): its id, links and other
/// settings stay, and its result is read again at the next run. The path is kept as [`add_file`] keeps it. The id
/// follows the file, in the same step of undo, when it was the one the old file gave it ([`add_file`]'s); an id
/// chosen by hand stays.
pub fn change_file(s: &mut Session, r: &Registry, id: &str, p: &Path) {
    let path = s.editor.path.clone();
    let text = p.to_string_lossy().into_owned();
    let nodes = s.source.scope(&path).cloned().unwrap_or_default();
    let old = nodes.iter().find(|n| n.id == id).and_then(|n| n.params.get("path")?.as_str().map(str::to_string));
    match crate::editor::set_param_many(&mut s.source, r, &path, &[id.to_string()], "path", &text) {
        Ok(()) => {
            s.editor.message = None;
            let new = old.and_then(|o| crate::editor::id_after_file(&nodes, id, &o, &text));
            if let Some(new) = new {
                renamed(s, r, &[(id.to_string(), new)]);
            }
            s.edited();
        }
        Err(e) => s.editor.message = Some(e),
    }
}

/// Rename the nodes of the scope shown, (old, new) each, together (no step of undo: the caller's `edited`); the
/// selection, the layers shown and the settings typed follow. Whether it was done (else the message tells why).
fn renamed(s: &mut Session, r: &Registry, pairs: &[(String, String)]) -> bool {
    let path = s.editor.path.clone();
    match crate::editor::rename_many(&mut s.source, &path, pairs) {
        Ok(steps) => {
            if path.is_empty() {
                for (from, to) in &steps {
                    preview_follow(s, Some((from, to)));
                }
            }
            let to = |id: &String| pairs.iter().find(|(o, _)| o == id).map(|(_, n)| n.clone());
            s.editor.chosen = s.editor.chosen.iter().map(|id| to(id).unwrap_or_else(|| id.clone())).collect();
            if let Some(new) = s.selected.as_ref().and_then(to) {
                select(s, r, &new);
            }
            s.fields.clear();
            true
        }
        Err(e) => {
            s.editor.message = Some(e);
            false
        }
    }
}

/// The window of the selection's "Rename...": a pattern, and what each node would be named (`old -> new`, or why
/// not: that blocks the button). One step of undo.
fn batch_rename(ctx: &egui::Context, s: &mut Session, r: &Registry) {
    let Some((mut pattern, ids)) = s.editor.batch.take() else { return };
    let path = s.editor.path.clone();
    let nodes = s.source.scope(&path).cloned().unwrap_or_default();
    let names = crate::editor::batch_names(&nodes, &ids, &pattern);
    let ok = !names.is_empty() && names.iter().all(|(_, n)| n.is_ok());
    let (mut go, mut stay) = (false, true);
    egui::Window::new("Rename the nodes selected").collapsible(false).resizable(true).show(ctx, |ui| {
        ui.label("{n} their number on the canvas, {id} the id now, {op} the operator, {file} the name of its file");
        let out = ui.add(egui::TextEdit::singleline(&mut pattern).desired_width(280.0).hint_text("land_{n}"));
        let enter = out.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            for (old, new) in &names {
                match new {
                    Ok(new) => ui.label(format!("{old} -> {new}")),
                    Err(why) => ui.colored_label(ui.visuals().error_fg_color, format!("{old}: {why}")),
                };
            }
        });
        ui.horizontal(|ui| {
            go = ui.add_enabled(ok, egui::Button::new("OK")).clicked() || enter && ok;
            if ui.button("Cancel").clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                stay = false;
            }
        });
    });
    if go {
        let pairs: Vec<(String, String)> = names.into_iter().filter_map(|(o, n)| Some((o, n.ok()?))).collect();
        if renamed(s, r, &pairs) {
            s.editor.message = None;
            s.history.name(&format!("renamed {} by a pattern", pairs.len()));
            s.edited();
        }
    } else if stay {
        s.editor.batch = Some((pattern, ids));
    }
}

/// The files of vector features in a folder, in the order of their names (not `.json`: often of something else).
fn vectors_in(dir: &Path) -> Vec<PathBuf> {
    match terraflux_ops::vector::vector_files_of(&dir.to_string_lossy()) {
        Some(Ok(v)) => v,
        _ => Vec::new(),
    }
}

/// The nodes that read a file or a folder dropped ([`add_file`]): a folder's rasters as one stack, and its vector
/// features as one layer (a `vector.read` of the folder; of the file when it has one), under it.
pub fn add_path(s: &mut Session, r: &Registry, p: &Path, at: Option<[f32; 2]>) -> Result<Vec<String>, String> {
    if !p.is_dir() {
        return add_file(s, r, p, at).map(|id| vec![id]);
    }
    let vectors = vectors_in(p);
    let rasters =
        std::fs::read_dir(p).map(|d| d.flatten().any(|e| e.path().is_file() && is_raster(&e.path()))).unwrap_or(false);
    if !rasters && vectors.is_empty() {
        return Err(format!("{}: no raster nor vector features in the folder", p.display()));
    }
    let selected = s.selected.clone();
    let mut made = Vec::new();
    if rasters {
        made.push(add_file(s, r, p, at)?);
    }
    if !vectors.is_empty() {
        // (beside the node that was selected, under the stack)
        s.selected = selected;
        let at = at.map(|[x, y]| [x, y + 150.0 * made.len() as f32]);
        let read = if let [one] = vectors.as_slice() { one.as_path() } else { p };
        // (named by the folder; beside its stack, the folder's name and `_features`)
        let name = crate::editor::id_of_file(&read.to_string_lossy())
            .map(|n| if rasters && read == p { format!("{n}_features") } else { n });
        let path = [("path", read.to_string_lossy().into_owned().into())];
        made.push(add_named_at(s, r, "vector.read", &path, at, name.as_deref())?);
    }
    Ok(made)
}

/// Files dropped on a window (from the system's file manager): a node each that reads it, one under the other (a
/// folder: its rasters as one stack, its vector features as one layer); a model (`.toml`) is not data, it is given
/// back to be opened.
pub fn add_files(s: &mut Session, r: &Registry, files: &[PathBuf]) -> Option<PathBuf> {
    add_files_made(s, r, files).0
}

/// [`add_files`], and the nodes made too.
fn add_files_made(s: &mut Session, r: &Registry, files: &[PathBuf]) -> (Option<PathBuf>, Vec<String>) {
    let mut model = None;
    let mut made = Vec::new();
    let selected = s.selected.clone();
    for p in files.iter().filter(|p| p.is_file() || p.is_dir()) {
        if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml")) {
            model = Some(p.clone());
            continue;
        }
        // each beside the node that was selected, under the one before
        s.selected = selected.clone();
        match add_path(s, r, p, None) {
            Ok(ids) => made.extend(ids),
            Err(e) => s.editor.message = Some(e),
        }
    }
    (model, made)
}

/// Files dropped on the Viewer: [`add_files`], and the maps they read kept as layers (the features over them, in
/// the order dropped), the first map shown when the Viewer shows nothing yet; the model runs up to each, one run
/// after the other, to draw them.
pub fn drop_on_viewer(s: &mut Session, r: &Registry, files: &[PathBuf]) -> Option<PathBuf> {
    // (each node added is selected and shown: what the Viewer showed is kept)
    let before = (s.preview.clone(), s.preview_band, s.preview_chosen);
    let showing = before.0.is_some();
    let (model, made) = add_files_made(s, r, files);
    if showing {
        (s.preview, s.preview_band, s.preview_chosen) = before;
    }
    if made.is_empty() {
        return model;
    }
    s.ask_viewer = true;
    as_layers(s, r, &made, showing);
    model
}

/// Files read by nodes (as [`add_files`]) that run, one after the other, to give their maps, without becoming layers
/// of the Viewer. The nodes' ids.
pub fn read_to_show(s: &mut Session, r: &Registry, files: &[PathBuf]) -> Vec<String> {
    let (_, made) = add_files_made(s, r, files);
    s.show_queue.extend(made.iter().cloned());
    made
}

/// A raster or vector features on the web (`https://...`, `s3://...`, `/vsicurl/...`) made a layer of the Viewer, as
/// a file dropped on it is: a node that reads it (noted "read from <address>"), one step of undo, kept as a layer on
/// top of the others, the model run up to it to draw it. The node's id. The address is not opened here (the
/// window checks it in a thread first, see [`crate::remote`]); the run reads its header, the tiles its windows.
pub fn add_url(s: &mut Session, r: &Registry, address: &str) -> Result<String, String> {
    let address = address.trim();
    let path = terraflux_graph::remote_path(address).ok_or_else(|| {
        format!(
            "{address}: not an address on the web (https://..., s3://..., gs://..., /vsicurl/... or WMTS:https://...)"
        )
    })?;
    let op = match crate::remote::kind_of(&path) {
        crate::remote::Kind::Vector => "vector.read",
        crate::remote::Kind::Raster => "raster.read",
    };
    let before = (s.preview.clone(), s.preview_band, s.preview_chosen);
    let showing = before.0.is_some();
    let id = add_named_at(s, r, op, &[("path", path.into())], None, None)?;
    let scope = s.editor.path.clone();
    crate::editor::set_note(&mut s.source, &scope, &id, &format!("read from {address}"))?;
    s.edited();
    if showing {
        (s.preview, s.preview_band, s.preview_chosen) = before;
    }
    s.ask_viewer = true;
    as_layers(s, r, std::slice::from_ref(&id), showing);
    Ok(id)
}

/// Nodes that read files, made layers of the Viewer: the maps first, then the features over them, in the order
/// given; the first map shown unless the Viewer `showing` something already (kept: the layers go over it); the
/// model runs up to each, one run after the other, to draw them. Inside a container: none (the Viewer shows the
/// model's top level).
pub fn as_layers(s: &mut Session, r: &Registry, made: &[String], showing: bool) {
    if !s.editor.path.is_empty() {
        return;
    }
    // (id, port, features)
    let mut shown: Vec<(String, String, bool)> = Vec::new();
    for id in made {
        let Some(n) = s.source.nodes.iter().find(|n| n.id == *id) else { continue };
        let Some(port) = first_output(n, r) else { continue };
        let kind = crate::editor::output_ports(n, r).into_iter().find(|(p, _)| *p == port).map(|(_, t)| t);
        match kind {
            Some(Type::Vector) => shown.push((id.clone(), port, true)),
            Some(Type::Raster | Type::Map | Type::Stack | Type::Series) => shown.push((id.clone(), port, false)),
            _ => {}
        }
    }
    // (the map shown kept under them, else they would be under it)
    if showing && let Some((n, p)) = s.preview.clone() {
        pin(&mut s.preview_layers, &n, &p);
    }
    for vectors in [false, true] {
        for (id, port, _) in shown.iter().filter(|(_, _, v)| *v == vectors) {
            pin(&mut s.preview_layers, id, port);
        }
    }
    if !showing && let Some((id, _, _)) = shown.iter().find(|(_, _, v)| !v).or(shown.first()) {
        select(s, r, id);
    }
    // (two rasters or more read one by one: the Layers offer them as one stack)
    let rasters: Vec<String> = shown
        .iter()
        .filter(|(id, _, v)| !v && s.source.nodes.iter().any(|n| &n.id == id && n.op == "raster.read"))
        .map(|(id, _, _)| id.clone())
        .collect();
    if rasters.len() > 1 {
        s.dropped_rasters = rasters;
    }
    // (features on the web over a map shown are read for the view, not run whole: see [`crate::view_vector`])
    let by_view = |s: &Session, id: &str| {
        showing && s.source.nodes.iter().any(|n| n.id == id && crate::view_vector::source_of(n).is_some())
    };
    let queue: Vec<String> =
        shown.into_iter().filter(|(id, _, features)| !(*features && by_view(s, id))).map(|(id, _, _)| id).collect();
    s.show_queue.extend(queue);
}

/// The files dragged from the Files pane (`egui`'s drag and drop).
#[derive(Debug, Clone)]
pub struct DraggedFile(pub Vec<PathBuf>);

fn library(ui: &mut Ui, s: &mut Session, r: &Registry, lib: &Library) {
    // the collections of favourites that have operators, by name and count: one chosen shows its operators; a
    // right click names it
    theme::section(ui, "Favourites");
    let shown_id = egui::Id::new("collection shown");
    let mut shown: Option<u8> = ui.data(|d| d.get_temp(shown_id)).flatten();
    let filled: Vec<(u8, usize)> = (0..crate::settings::COLLECTIONS.len() as u8)
        .map(|k| (k, crate::settings::in_collection(k).len()))
        .filter(|(k, count)| *count > 0 || shown == Some(*k))
        .collect();
    if filled.is_empty() {
        ui.label(
            RichText::new(
                "Right-click an operator to put it in a collection of favourites, and a collection to name it.",
            )
            .size(11.0)
            .color(ui.visuals().weak_text_color()),
        );
    }
    ui.horizontal_wrapped(|ui| {
        for (k, count) in filled {
            let colour = crate::settings::COLLECTIONS[k as usize].1;
            let name = crate::settings::collection_name(k);
            let on = shown == Some(k);
            let mut job = egui::text::LayoutJob::default();
            let font = egui::TextStyle::Button.resolve(ui.style());
            job.append("■ ", 0.0, egui::TextFormat::simple(font.clone(), colour));
            let text = if on { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
            job.append(&format!("{name} {count}"), 0.0, egui::TextFormat::simple(font, text));
            let resp = ui.add(egui::Button::selectable(on, job)).on_hover_text(format!(
                "{name}: {count} operators (right-click an operator to put it here; right-click here to name it)"
            ));
            if resp.clicked() {
                shown = if on { None } else { Some(k) };
            }
            resp.context_menu(|ui| {
                ui.label(RichText::new("The collection's name").weak().size(11.0));
                let key = format!("collection name {k}");
                let mut text = s.fields.entry(key.clone()).or_insert_with(|| name.clone()).clone();
                let edit = ui.add(egui::TextEdit::singleline(&mut text).desired_width(160.0));
                s.fields.insert(key.clone(), text.clone());
                if edit.lost_focus() || ui.button("Rename").clicked() {
                    crate::settings::rename_collection(k, &text);
                    s.fields.remove(&key);
                    ui.close();
                }
                if ui.button("Its colour's name").clicked() {
                    crate::settings::rename_collection(k, "");
                    s.fields.remove(&key);
                    ui.close();
                }
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(shown_id, shown));
    ui.add_space(4.0);
    let query = s.editor.search.clone();
    crate::my_nodes::list(ui, s, r, &query);
    theme::section(ui, "Operators");
    ui.add(
        egui::TextEdit::singleline(&mut s.editor.search)
            .hint_text("search (or \"/\" anywhere)")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(2.0);
    let mut chosen = None;
    let query = s.editor.search.trim().to_lowercase();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let entry = |ui: &mut Ui, e: &Entry, chosen: &mut Option<String>| {
            // the name in one line (cut short where the pane is narrow), the squares of its collections at the right
            let colls = crate::settings::collections_of(&e.name);
            let room = " ".repeat(3 * colls.len());
            let resp = ui.add(
                egui::Button::selectable(false, entry_name(ui, e, false))
                    .wrap_mode(egui::TextWrapMode::Truncate)
                    .right_text(RichText::new(room).size(10.5))
                    .min_size(Vec2::new(ui.available_width(), 20.0)),
            );
            for (i, c) in colls.iter().rev().enumerate() {
                let x = resp.rect.right() - 6.0 - i as f32 * 10.0;
                let sq = egui::Rect::from_center_size(egui::pos2(x - 3.5, resp.rect.center().y), Vec2::splat(7.0));
                ui.painter().rect_filled(sq, 1.0, crate::settings::COLLECTIONS[*c as usize].1);
            }
            // (a preset has no favourites of its own: its operator's page, only)
            let docs_of = crate::op_presets::named(&e.name).map_or(e.name.as_str(), |p| p.op);
            resp.context_menu(|ui| {
                if docs_item(ui, docs_of) {
                    ui.close();
                }
                if docs_of != e.name {
                    return;
                }
                ui.separator();
                ui.label(RichText::new("Favourites").weak().size(11.0));
                for (k, (_, colour)) in crate::settings::COLLECTIONS.iter().enumerate() {
                    let mut on = colls.contains(&(k as u8));
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 1.0, *colour);
                        if ui.checkbox(&mut on, crate::settings::collection_name(k as u8)).changed() {
                            crate::settings::toggle(&e.name, k as u8);
                        }
                    });
                }
            });
            if resp.on_hover_text(&e.doc).clicked() {
                *chosen = Some(e.name.clone());
            }
        };
        if let (true, Some(k)) = (query.is_empty(), shown) {
            let ops = crate::settings::in_collection(k);
            if ops.is_empty() {
                ui.label(
                    RichText::new("none yet: right-click an operator to put it in this collection").weak().size(11.0),
                );
            }
            for e in lib.entries.iter().filter(|e| ops.contains(&e.name)) {
                entry(ui, e, &mut chosen);
            }
        } else if query.is_empty() {
            for (subject, _) in SUBJECTS.iter().chain([("Other", &[][..])].iter()) {
                let in_it: Vec<&Entry> = lib.entries.iter().filter(|e| e.subject == *subject).collect();
                if in_it.is_empty() {
                    // a subject of terraflux-py not here yet: its name, to see where things will be
                    if *subject != "Other" {
                        ui.add_enabled(
                            false,
                            egui::Button::new(RichText::new(format!("    {subject}")).size(12.5))
                                .frame(false)
                                .wrap_mode(egui::TextWrapMode::Truncate),
                        );
                    }
                    continue;
                }
                let id = ui.make_persistent_id(*subject);
                let family = crate::family::Family::of_subject(subject).unwrap_or(crate::family::Family::ModelFlow);
                let size = egui::TextStyle::Body.resolve(ui.style()).size;
                let title = crate::family::titled(ui.ctx(), family, subject, size, ui.visuals().strong_text_color(), ui.visuals().dark_mode);
                theme::fold(ui, id, title, OPEN.contains(subject), |ui| {
                    // the operators of no group, then each group a level below, closed until opened
                    for e in in_it.iter().filter(|e| e.group.is_none()) {
                        entry(ui, e, &mut chosen);
                    }
                    let mut groups: Vec<&str> = in_it.iter().filter_map(|e| e.group).collect();
                    groups.dedup();
                    for g in groups {
                        let id = ui.make_persistent_id((*subject, g));
                        theme::fold(ui, id, g, false, |ui| {
                            for e in in_it.iter().filter(|e| e.group == Some(g)) {
                                entry(ui, e, &mut chosen);
                            }
                        });
                    }
                });
            }
        } else {
            // (the shortcuts first, then the operators)
            let presets = presets_library();
            for e in presets.find(&query) {
                entry(ui, e, &mut chosen);
            }
            for e in lib.find(&query) {
                entry(ui, e, &mut chosen);
            }
        }
    });
    if let Some(op) = chosen {
        let (op, params) = crate::op_presets::resolve(&op);
        if let Err(e) = add(s, r, &op, &params) {
            s.editor.message = Some(e);
        }
    }
}

/// A node's output shown in the Viewer (a node double-clicked; no tab of its own): selected, the Viewer brought to
/// the front, and a top-level node that has not run yet run up to it, quietly, when it is ready.
pub fn show_in_viewer(ui: &Ui, s: &mut Session, r: &Registry, id: &str) {
    show_in_viewer_ctx(ui.ctx(), s, r, id);
}

/// [`show_in_viewer`] without a `Ui` (from a window).
pub fn show_in_viewer_ctx(ctx: &egui::Context, s: &mut Session, r: &Registry, id: &str) {
    // a node with nothing the Viewer can show (a random generator, a fitted model, a writer's path): nothing at all,
    // the Viewer is not brought up empty
    let path = s.editor.path.clone();
    let Some(n) = s.source.scope(&path).and_then(|ns| ns.iter().find(|n| n.id == id)).cloned() else { return };
    let Some(port) = viewable_output(&n, r) else { return };
    select(s, r, id);
    if !path.is_empty() {
        // inside a group: what its run gave, if it gave it (a group's body is not run to one of its nodes)
        if let Some((node, port)) = shown_at(s, &path, id, &port)
            && s.value_of(&node, &port).is_some()
        {
            s.preview = Some((node, port));
            s.ask_viewer = true;
        }
        return;
    }
    s.preview = Some((id.to_string(), port.clone()));
    // a map or features kept as a layer: they stay on the map as other nodes are clicked
    let mappable = crate::editor::output_ports(&n, r)
        .iter()
        .any(|(p, t)| *p == port && matches!(t, Type::Raster | Type::Map | Type::Stack | Type::Series | Type::Vector));
    if mappable {
        pin(&mut s.preview_layers, id, &port);
    }
    if s.value_of(id, &port).is_some() {
        s.ask_viewer = true;
    } else {
        // made first: the Viewer comes once the output is there ([`Session::view_when_made`]), not before
        let ctx = ctx.clone();
        if s.run_to_show(id, Box::new(move || ctx.request_repaint())) {
            s.view_when_made = Some((id.to_string(), port));
        }
    }
}

/// The first output of a node that the Viewer shows: a map, a stack, a series, rasters, features, objects or a
/// table, weights of evidence (its own views), a number, a yes or no or a text (shown as it is), or one of any type
/// (a container's).
/// None for a node that gives nothing it can show: a writer, whose only output is the path of the file it wrote, and
/// the types it cannot draw (a random generator, fitted models, rules...), which would leave it empty.
pub fn viewable_output(n: &Node, r: &Registry) -> Option<String> {
    let writer = n.op.ends_with(".write") || terraflux_dist::worker::WRITE_OPS.contains(&n.op.as_str());
    crate::editor::output_ports(n, r)
        .into_iter()
        .find(|(port, t)| match t {
            Type::Raster | Type::Map | Type::Stack | Type::Series | Type::Vector | Type::Objects | Type::Table => true,
            // (weights of evidence: edited in a view of their own there; a container's outputs: any)
            Type::Woe | Type::Any => true,
            // (a writer's `path`: where it wrote, not something to look at)
            Type::Number | Type::Integer | Type::Bool | Type::Text => !(writer && port == "path"),
            _ => false,
        })
        .map(|(port, _)| port)
}

/// Put the nodes of the scope shown in tidy places, and look at them all.
pub fn arrange(s: &mut Session, r: &Registry) {
    let path = s.editor.path.clone();
    let Some(nodes) = s.source.scope(&path).cloned() else { return };
    for (id, p) in crate::editor_view::arrange(&nodes, r) {
        let _ = crate::editor::move_node(&mut s.source, &path, &id, p);
    }
    // (the points of the wires were set for the old places: the wires are drawn plain again)
    if let Some(nodes) = s.source.scope_mut(&path) {
        nodes.iter_mut().for_each(|n| n.wires.clear());
    }
    s.dirty = true;
    s.revision += 1;
    s.editor.fit();
}

/// Put the nodes selected (those chosen, else the one in the inspector) into a new group of the scope shown
/// (ctrl+G), and select it.
/// The nodes selected (or the one) turned off, or on again when all of them were off.
pub fn bypass_selected(s: &mut Session) {
    let mut ids: Vec<String> = s.editor.chosen.iter().cloned().collect();
    if ids.is_empty() {
        ids.extend(s.selected.clone());
    }
    ids.retain(|id| !crate::editor::is_source(id));
    if ids.is_empty() {
        return;
    }
    let path = s.editor.path.clone();
    if crate::editor::toggle_bypass(&mut s.source, &path, &ids).is_ok() {
        s.edited();
    }
}

pub fn group_selected(s: &mut Session, r: &Registry) {
    let mut ids: Vec<String> = s.editor.chosen.iter().cloned().collect();
    if ids.is_empty() {
        ids.extend(s.selected.clone());
    }
    ids.retain(|id| !crate::editor::is_source(id));
    let path = s.editor.path.clone();
    let Some(scope) = s.source.scope(&path) else { return };
    // in the order of the scope
    ids.sort_by_key(|id| scope.iter().position(|n| &n.id == id));
    let id = (1..)
        .map(|k| if k == 1 { "group".to_string() } else { format!("group_{k}") })
        .find(|id| !scope.iter().any(|n| &n.id == id))
        .unwrap();
    match crate::editor::group_nodes(&mut s.source, r, &path, &ids, &id, None) {
        Ok(()) => {
            s.editor.chosen = [id.clone()].into();
            s.edited();
            s.selected = Some(id.clone());
            // its name asked for at once (escape: it keeps the one given)
            s.editor.text = false;
            s.editor.renaming = Some((id.clone(), id, false));
            s.editor.naming_group = Some(false);
        }
        Err(e) => s.editor.message = Some(e),
    }
}

/// Several nodes selected on the canvas: a bar at its bottom that tells how many, with the button to group them
/// (whether it was clicked).
fn selection_bar(ui: &mut Ui, s: &Session) -> bool {
    let n = s.editor.chosen.iter().filter(|k| !crate::editor::is_source(k)).count();
    let Some(rect) = s.editor.canvas().filter(|_| n >= 2 && s.editor.renaming.is_none() && !s.editor.text) else {
        return false;
    };
    let mut group = false;
    egui::Area::new(ui.id().with("selection bar"))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(rect.center_bottom() - Vec2::new(0.0, 14.0))
        .constrain_to(rect)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{n} nodes selected"));
                    let c = crate::commands::cmd();
                    group = ui
                        .add(crate::app::accent_button(&format!("Group them  {c}G"), true))
                        .on_hover_text(crate::editor_view::GROUP_HELP)
                        .clicked();
                    ui.label(
                        RichText::new("drag an output: all connected  ·  right-click a node: more")
                            .size(10.5)
                            .color(ui.visuals().weak_text_color()),
                    );
                });
            });
        });
    group
}

/// Take the nodes of the group selected out into the scope shown (ctrl+shift+G).
pub fn ungroup_selected(s: &mut Session, r: &Registry) {
    let Some(id) = s.selected.clone() else { return };
    let path = s.editor.path.clone();
    match crate::editor::ungroup(&mut s.source, r, &path, &id) {
        Ok(()) => {
            s.selected = None;
            s.editor.chosen.clear();
            s.edited();
        }
        Err(e) => s.editor.message = Some(e),
    }
}

/// Put the model's top level in a group per stage (data, preparation, model, validation, results), laid out again.
pub fn group_by_stage(s: &mut Session, r: &Registry) {
    match crate::document::group_by_stage(&mut s.source, r) {
        Ok(made) => {
            s.editor.path.clear();
            s.selected = None;
            s.editor.chosen.clear();
            s.edited();
            s.editor.fit();
            s.notice = Some((format!("grouped by stage: {}", made.join(", ")), std::time::Instant::now()));
        }
        Err(e) => s.editor.message = Some(e),
    }
}

/// Inside a container, the canvas framed in the accent's colour and told so at its top left: the nodes shown are
/// the container's, not the whole model's.
fn inside(ui: &Ui, rect: egui::Rect, name: &str, kind: &str) {
    let painter = ui.painter_at(rect);
    painter.rect_stroke(rect.shrink(1.0), 0.0, (2.0, theme::accent()), egui::StrokeKind::Inside);
    let text = format!("Inside {name}, {kind}  ·  Esc or ‹ Back: the level above");
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(13.0), theme::on_accent());
    let tag = egui::Rect::from_min_size(rect.min, galley.size() + Vec2::new(16.0, 8.0));
    painter.rect_filled(tag, egui::CornerRadius { se: 6, ..Default::default() }, theme::accent());
    painter.galley(tag.min + Vec2::new(8.0, 4.0), galley, theme::on_accent());
}

/// Back up to the level `depth` of the containers entered (0: the whole model), the container left selected.
pub fn go_up(s: &mut Session, depth: usize) {
    if depth >= s.editor.path.len() {
        return;
    }
    let left = s.editor.path.get(depth).cloned();
    s.editor.path.truncate(depth);
    s.editor.chosen.clear();
    s.selected = left;
    s.fields.clear();
}

/// What the container shown is: a group, a loop, a node of the user's... (none at the model's top level).
pub fn container_kind(s: &Session) -> Option<String> {
    let (last, above) = s.editor.path.split_last()?;
    let n = s.source.scope(above)?.iter().find(|n| &n.id == last)?;
    let kind = match n.op.as_str() {
        _ if n.uses.is_some() => "a node of your own",
        "control.group" => "a group",
        "control.repeat" => "a loop, each step",
        "control.each" => "a loop over a collection, each element",
        "control.switch" => "a switch, its branches",
        "control.submodel" => "a submodel",
        _ => "a container",
    };
    Some(kind.to_string())
}

/// The bar above the canvas: where in the model, run up to the node, the preview kept up to date.
fn bar(ui: &mut Ui, s: &mut Session, r: &Registry) {
    // the model's file written by another program while this one has edits not saved
    if s.on_disk.is_some() {
        ui.horizontal(|ui| {
            ui.colored_label(ui.visuals().warn_fg_color, "The model's file was changed by another program.");
            if ui.button("Read it").on_hover_text("the model as the file has it now (ctrl+Z goes back)").clicked()
                && let Some(m) = s.on_disk.take()
            {
                crate::watch::take(s, m);
            }
            if ui
                .button("Keep mine")
                .on_hover_text("keep the model as it is here (saving it replaces the file)")
                .clicked()
            {
                s.on_disk = None;
            }
        });
    }
    // files the model reads not found (a model from another computer, a folder moved)
    crate::relink::strip(ui, s);
    ui.horizontal_wrapped(|ui| {
        // where in the model: inside a container, a button back up and its kind; the levels above, each a button
        // back to it; the level shown, in bold (on a second line what a narrow pane has no room for)
        let depth = s.editor.path.len();
        if depth > 0 {
            let up =
                egui::Button::new(RichText::new("‹ Back").color(theme::on_accent()).strong()).fill(theme::accent());
            if ui.add(up).on_hover_text("back to the level above (Esc on the canvas)").clicked() {
                go_up(s, depth - 1);
            }
        }
        let crumb = |ui: &mut Ui, text: &str, here: bool| {
            if here {
                ui.label(RichText::new(text).strong());
                false
            } else {
                ui.button(text).on_hover_text("back up to this level").clicked()
            }
        };
        if crumb(ui, "Whole model", depth == 0) {
            go_up(s, 0);
        }
        for k in 0..depth {
            // (the path cut short by a click this frame)
            let Some(name) = s.editor.path.get(k).cloned() else { break };
            ui.label(RichText::new("›").color(ui.visuals().weak_text_color()));
            // (a container the app named shows as its operator's label, as on the canvas)
            let shown = s
                .source
                .scope(&s.editor.path[..k])
                .and_then(|v| v.iter().find(|n| n.id == name))
                .map_or_else(|| name.clone(), crate::editor_view::title);
            if crumb(ui, &shown, k + 1 == depth) {
                go_up(s, k + 1);
            }
        }
        if let Some(kind) = container_kind(s) {
            ui.label(RichText::new(format!("({kind})")).weak());
        }
        ui.separator();
        let target = runnable(s);
        let can = target.is_some() && s.can_run_to();
        if ui
            .add_enabled(can, egui::Button::new("Run to here"))
            .on_hover_text(
                "run the node selected and what it needs; what did not change comes from the cache (ctrl+enter)",
            )
            .clicked()
        {
            run_to(ui, s, target);
        }
        if ui.button("Arrange").on_hover_text("put the nodes in tidy columns, by what they read (ctrl+L)").clicked() {
            arrange(s, r);
        }
        if ui
            .add_enabled(s.history.can_undo(), egui::Button::new("Undo"))
            .on_hover_text("undo the last edit (ctrl+Z)")
            .clicked()
        {
            undo_redo(s, false);
        }
        if ui
            .add_enabled(s.history.can_redo(), egui::Button::new("Redo"))
            .on_hover_text("do the edit undone again (ctrl+shift+Z, ctrl+Y)")
            .clicked()
        {
            undo_redo(s, true);
        }
        if ui
            .add_enabled(s.history.can_undo() || s.history.can_redo(), egui::Button::new("History"))
            .on_hover_text("the edits by name: go back or forward to any of them")
            .clicked()
        {
            s.history_open = !s.history_open;
        }
        ui.checkbox(&mut s.auto, "update after every edit")
            .on_hover_text("run up to the node shown after every change of the model");
        let ran = !s.timings.is_empty();
        if ui
            .add_enabled(ran, egui::Button::new("Times").selected(s.editor.times_shown))
            .on_hover_text("the boxes coloured by their share of the last run's time, the slowest listed")
            .on_disabled_hover_text("how long each node took, once the model has run")
            .clicked()
        {
            s.editor.times_shown = !s.editor.times_shown;
        }
        let label = if s.editor.text { "Diagram" } else { "Text" };
        if ui
            .add(egui::Button::new(label).selected(s.editor.text))
            .on_hover_text("the model as text (TOML), with the problems found in it; again: the diagram")
            .clicked()
        {
            s.editor.text = !s.editor.text;
        }
        if ui
            .add(egui::Button::new("Classes").selected(s.editor.classes))
            .on_hover_text("the model as the tree of its classes: a branch for each, inside its mother's region")
            .clicked()
        {
            s.editor.classes = !s.editor.classes;
        }
        if let Some(m) = &s.editor.message {
            ui.colored_label(ui.visuals().warn_fg_color, m);
        }
        // how far the node running is, as its operator tells it: a bar when it can say, else its words moving
        if let (Some((at, p)), None) = (&s.task, s.stopping) {
            crate::theme::progress(ui, p.fraction.map(|f| f as f32), &format!("{at}: {}", p.text), 160.0);
        }
    });
}

/// What a port or a connection carries: what its output gave in the last run (a map's size, cells and system; a
/// table's rows and columns; a number...), or that it changed since, or has not run.
fn wire_text(s: &Session, a: &crate::editor_view::WireAsk) -> crate::editor_view::Carried {
    use crate::editor_view::Carried;
    if !a.carries || a.node.is_empty() {
        return Carried::Nothing;
    }
    let value =
        if a.source { s.inputs.as_ref().and_then(|i| i.get(&a.node)).cloned() } else { s.value_of(&a.node, &a.port) };
    match value {
        Some(v) if a.fresh => Carried::Shape(crate::value_shape::describe(&v)),
        Some(_) => Carried::Stale,
        None => Carried::Nothing,
    }
}

/// The pictures the boxes in view asked for this frame (`editor.thumb_asks`), sent to the thumbnail thread: the
/// generation of a picture is when its top-level node last gave a new result ([`Session::result_rev`]), so a node
/// taken from the cache keeps its picture and a new run makes it again; the value is cloned only when the thread
/// has not been asked of that generation (or has dropped the picture), and not at all while it makes it.
pub(crate) fn thumbs(s: &mut Session) {
    let asks = std::mem::take(&mut s.editor.thumb_asks);
    if asks.is_empty() {
        return;
    }
    let path = s.editor.path.clone();
    for a in asks {
        // (a node that has not given a result, or lost it: nothing to look for)
        if !matches!(s.status_at(&path, &a.node), Some(NodeStatus::Done { .. })) && !s.stale.contains(&a.key.0) {
            continue;
        }
        let top = a.key.0.split('/').next().unwrap_or(&a.key.0);
        let generation = s.result_rev.get(top).copied().unwrap_or(0);
        let Some(t) = s.editor.thumbs.as_ref() else { return };
        let sent = s.editor.thumb_sent.get(&a.key).copied();
        match sent {
            // (no picture for what it gave: not asked again until it gives something else)
            Some((g, false)) if g == generation => continue,
            Some((g, true)) if g == generation && (t.generation(&a.key) == Some(g) || t.busy()) => continue,
            _ => {}
        }
        let Some(value) = shown_at(s, &path, &a.node, &a.port).and_then(|(n, p)| s.value_of(&n, &p)) else {
            continue;
        };
        let picture = crate::thumbs::has_picture(&value);
        s.editor.thumb_sent.insert(a.key.clone(), (generation, picture));
        if picture && let Some(t) = s.editor.thumbs.as_ref() {
            t.request(a.key, generation, value);
        }
    }
}

fn canvas(ui: &mut Ui, s: &mut Session, r: &Registry) {
    let shown = s.preview.clone();
    // the node running's share done, drawn along its bottom
    s.editor.progress = s.task.as_ref().and_then(|(at, p)| {
        let top = at.split('/').next().unwrap_or(at).to_string();
        p.fraction.map(|f| (top, f as f32))
    });
    // a file of the Files pane let go over the canvas: a node that reads it, there
    let over = ui.max_rect();
    if egui::DragAndDrop::has_payload_of_type::<DraggedFile>(ui.ctx()) {
        let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|p| over.contains(*p));
        if let Some(p) = pointer {
            ui.painter().rect_stroke(over.shrink(2.0), 4.0, (2.0, theme::accent()), egui::StrokeKind::Inside);
            if ui.input(|i| i.pointer.any_released())
                && let Some(f) = egui::DragAndDrop::take_payload::<DraggedFile>(ui.ctx())
            {
                // a node each, one under the other from where they are let go; several: all of them layers of the
                // Viewer (not only the last one selected)
                let at = s.editor.graph_at(p).map(|q| [q.x - crate::editor_view::WIDTH / 2.0, q.y - 19.0]);
                let showing = s.preview.clone().map(|v| (v, s.preview_band, s.preview_chosen));
                let mut made = Vec::new();
                for file in &f.0 {
                    let at = at.map(|a| [a[0], a[1] + 150.0 * made.len() as f32]);
                    match add_path(s, r, file, at) {
                        Ok(ids) => made.extend(ids),
                        Err(e) => s.editor.message = Some(e),
                    }
                }
                if made.len() > 1 {
                    if let Some((v, band, chosen)) = showing.clone() {
                        (s.preview, s.preview_band, s.preview_chosen) = (Some(v), band, chosen);
                    }
                    as_layers(s, r, &made, showing.is_some());
                }
            }
        }
    }
    // how long each node of the scope took when it last ran (a container: its body summed), from the cache or not
    let prefix: String = s.editor.path.iter().map(|p| format!("{p}/")).collect();
    s.editor.times = s
        .timings
        .iter()
        .filter_map(|(at, (t, bytes))| {
            let id = at.strip_prefix(&prefix).filter(|id| !id.contains('/'))?;
            Some((id.to_string(), (*t, *bytes, false)))
        })
        .collect();
    if prefix.is_empty() {
        for (id, st) in &s.status {
            if matches!(st, crate::editor_view::NodeStatus::Done { cached: true }) {
                s.editor.times.entry(id.clone()).or_insert((0.0, 0, true)).2 = true;
            }
        }
    }
    // and how long those not run in this session took in the runs before (kept with the model)
    s.editor.times_before = s
        .times_before
        .iter()
        .filter_map(|(at, t)| {
            let id = at.strip_prefix(&prefix).filter(|id| !id.contains('/'))?;
            (!s.editor.times.contains_key(id)).then(|| (id.to_string(), *t))
        })
        .collect();
    let problems = problems(s);
    let bad_settings = bad_settings(s);
    let layers = per_layer(s, r);
    let checks = crate::checks::badges(&crate::checks::of(s), &s.editor.path);
    // the nodes of this scope with a breakpoint (by their ids)
    let prefix: String = s.editor.path.iter().map(|p| format!("{p}/")).collect();
    let breakpoints: std::collections::HashSet<String> = s
        .gate
        .breakpoints()
        .into_iter()
        .filter_map(|b| b.strip_prefix(&prefix).filter(|id| !id.contains('/')).map(String::from))
        .collect();
    // what the selection's menu cannot do now, and why
    s.editor.no_freeze = s.path.is_none().then_some("save the model first: a frozen result is kept next to its file");
    s.editor.no_run = if !s.can_run_to() { Some("a run is going on") } else { None };
    // escape on the canvas, nothing selected (escape lets the nodes selected go first): back up a level
    let nothing_chosen = s.editor.chosen.is_empty();
    // how the nodes of this scope did: the top level's, or those of a container's body by their place in it
    let top_level = s.editor.path.is_empty();
    let scoped: std::collections::BTreeMap<String, NodeStatus> = if top_level {
        Default::default()
    } else {
        // (and, under "/", the top-level container's, which says whether the wires inside it ran)
        let top = s.editor.path.first().and_then(|t| s.status.get(t)).map(|st| ("/".to_string(), *st));
        s.inner_status
            .iter()
            .filter_map(|(at, st)| {
                at.strip_prefix(&prefix).filter(|id| !id.contains('/')).map(|id| (id.to_string(), *st))
            })
            .chain(top)
            .collect()
    };
    // (a node whose result is out of date, or a container with such a node in its body, and no new status)
    let mut lights = if top_level { s.status.clone() } else { scoped };
    for at in s.outdated() {
        if let Some(id) = at.strip_prefix(&prefix).and_then(|rest| rest.split('/').next()) {
            lights.entry(id.to_string()).or_insert(NodeStatus::Outdated);
        }
    }
    let mut actions = crate::editor_view::show(
        ui,
        &s.source,
        r,
        &mut s.editor,
        s.selected.as_deref(),
        &lights,
        s.revision,
        s.status_rev,
        shown.as_ref().map(|(n, p)| (n.as_str(), p.as_str())),
        &problems,
        &bad_settings,
        &layers,
        &checks,
        &breakpoints,
    );
    thumbs(s);
    // the type and value of the connection the pointer rests on
    if let Some(ask) = s.editor.wire_ask.clone() {
        let key = (s.revision, s.status_rev);
        let text = match &s.editor.wire_text {
            Some((r, st, a, t)) if (*r, *st) == key && *a == ask => t.clone(),
            _ => {
                let t = wire_text(s, &ask);
                s.editor.wire_text = Some((key.0, key.1, ask.clone(), t.clone()));
                t
            }
        };
        s.editor.flow_tooltip(&ask, &text);
    }
    if let (Some((last, _)), Some(rect)) = (s.editor.path.split_last(), s.editor.canvas()) {
        inside(ui, rect, last, container_kind(s).as_deref().unwrap_or("a container"));
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        let over = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| rect.contains(p));
        if nothing_chosen
            && over
            && !typing
            && s.editor.quick.is_none()
            && s.editor.renaming.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            go_up(s, s.editor.path.len() - 1);
        }
    }
    if selection_bar(ui, s) {
        actions.push(crate::editor_view::Action::Group);
    }
    if s.source.nodes.is_empty() && s.editor.path.is_empty() {
        let c = ui.max_rect().center();
        ui.painter().text(
            c,
            egui::Align2::CENTER_CENTER,
            "Open a raster, click an operator of the library or press / to start; or begin from a template (Templates)",
            egui::FontId::proportional(15.0),
            ui.visuals().weak_text_color(),
        );
        let b = egui::Rect::from_center_size(c + Vec2::new(0.0, 36.0), Vec2::new(260.0, 26.0));
        if ui.put(b, egui::Button::new("Process a folder of rasters...")).on_hover_text(PROCESS_HELP).clicked() {
            process_folder_dialog(s);
        }
    }
    for a in actions {
        let path = s.editor.path.clone();
        let result = match a {
            Action::Select(id) => {
                select(s, r, &id);
                Ok(false)
            }
            // the panel of a node's settings opens beside its box (the node selected)
            Action::OpenSettings(id, setting) => {
                select(s, r, &id);
                s.editor.chosen = [id].into();
                s.editor.panel = Some(path.clone());
                s.editor.panel_focus = setting;
                Ok(false)
            }
            Action::Preview(id, port) => {
                s.selected = Some(id.clone());
                if let Some((id, port)) = shown_at(s, &path, &id, &port) {
                    if s.preview.as_ref().is_none_or(|(n, p)| *n != id || *p != port) {
                        s.preview_band = 0;
                        s.preview_chosen = false;
                    }
                    s.preview = Some((id, port));
                }
                Ok(false)
            }
            Action::Open(id) => {
                show_in_viewer(ui, s, r, &id);
                Ok(false)
            }
            Action::Enter(id) => {
                s.editor.path.push(id);
                s.selected = None;
                s.fields.clear();
                Ok(false)
            }
            // the canvas moved the node (or the box of something the scope reads) in its scene already: no new
            // layout
            Action::Move(id, p) if crate::editor::is_source(&id) => {
                crate::editor::place_source(&mut s.source, &path, &id, p);
                s.history.changed(&s.source);
                s.dirty = true;
                // (an input with copies: its readers' wires start at the nearest box now)
                if !crate::editor::copies_of(&s.source, &path, crate::editor::base_ref(&id)).is_empty() {
                    s.editor.rebuild();
                }
                Ok(false)
            }
            Action::Move(id, p) => crate::editor::move_node(&mut s.source, &path, &id, p).map(|_| {
                s.history.changed(&s.source);
                s.dirty = true;
                // (the same, when the scope has copies of an input's box)
                let scope = format!("{}|", path.join("/"));
                if s.source.places.keys().any(|k| k.starts_with(&scope) && k.contains('#')) {
                    s.editor.rebuild();
                }
                false
            }),
            // resized by its edge (in the scene already), or back to the width its texts need (laid out again)
            Action::Resize(id, w) => crate::editor::resize_node(&mut s.source, &path, &id, w).map(|_| {
                s.history.changed(&s.source);
                s.dirty = true;
                w.is_none()
            }),
            Action::Connect { reference, node, port } => {
                crate::editor::connect(&mut s.source, r, &path, &reference, &node, &port).map(|_| {
                    // a node of the user's given what lacks a layer it reads: told at once
                    if let Some(n) = s.source.scope(&path).and_then(|v| v.iter().find(|n| n.id == node)).cloned()
                        && let Some((_, why)) =
                            crate::my_nodes::lacking(s, &path, &n).into_iter().find(|(k, _)| *k == port)
                    {
                        s.notice = Some((format!("{node}.{port}: {why}"), std::time::Instant::now()));
                    }
                    true
                })
            }
            Action::ConnectMany { node, links } => {
                crate::editor::connect_many(&mut s.source, r, &path, &node, &links).map(|_| true)
            }
            Action::Insert { node, from, input, out, to, to_port } => {
                crate::editor::insert_between(&mut s.source, r, &path, &node, &from, &input, &out, &to, &to_port)
                    .map(|_| true)
            }
            Action::Lift { node, rewire } => {
                crate::editor::lift_out(&mut s.source, &path, &node, &rewire).map(|_| {
                    // the connections that fit nothing are cut: said which
                    let cut: Vec<String> =
                        rewire.iter().filter(|(_, _, src)| src.is_none()).map(|(n, p, _)| format!("{n}.{p}")).collect();
                    s.edited();
                    s.editor.message = (!cut.is_empty()).then(|| {
                        format!("{node} taken out; nothing it read fits {}: left unconnected", cut.join(", "))
                    });
                    false
                })
            }
            Action::Disconnect { node, port } => {
                crate::editor::disconnect(&mut s.source, &path, &node, &port).map(|_| true)
            }
            // a setting set on its box, as the Node pane sets it (what the pane keeps of its fields forgotten)
            Action::SetParam { node, name, text } => {
                crate::editor::set_param(&mut s.source, &path, &node, &name, &text).map(|_| {
                    s.fields.clear();
                    true
                })
            }
            // a setting made to read a value, checked as a connection is (what the pane keeps of its fields forgotten)
            Action::ConnectSetting { reference, node, name } => {
                crate::editor::connect_setting(&mut s.source, r, &path, &reference, &node, &name).map(|_| {
                    s.fields.clear();
                    true
                })
            }
            Action::ShowSetting { node, name, show } => {
                crate::editor::show_setting(&mut s.source, &path, &node, &name, show).map(|_| true)
            }
            Action::RunOnFolder(node) => match rfd::FileDialog::new()
                .set_title("The folder of the rasters")
                .pick_folder()
            {
                Some(folder) => crate::editor::run_on_folder(&mut s.source, r, &path, &node, &folder.to_string_lossy())
                    .map(|_| true),
                None => Ok(false),
            },
            Action::ChangeFile(node) => {
                if let Some(op) =
                    s.source.scope(&path).and_then(|v| v.iter().find(|n| n.id == node)).map(|n| n.op.clone())
                    && let Some(p) = file_dialog_for(&op).pick_file()
                {
                    change_file(s, r, &node, &p);
                }
                Ok(false)
            }
            // a node's `path` chosen in a dialog (its row, its file or the place of its picture), set as an edit of
            // the setting is
            Action::ChoosePath { node, name, folder } => {
                select(s, r, &node);
                let op = s.source.scope(&path).and_then(|v| v.iter().find(|n| n.id == node)).map(|n| n.op.clone());
                let picked = match op {
                    Some(_) if folder => crate::node_view::choose_folder(s),
                    Some(op) => crate::node_view::choose_path(s, &op),
                    None => None,
                };
                match picked {
                    Some(p) => crate::editor::set_param(&mut s.source, &path, &node, &name, &p).map(|_| {
                        s.fields.clear();
                        true
                    }),
                    None => Ok(false),
                }
            }
            Action::SetFile(node, p) => {
                change_file(s, r, &node, &p);
                Ok(false)
            }
            Action::InputToNode(name) => crate::editor::input_to_node(&mut s.source, r, &name).map(|id| {
                s.selected = Some(id.clone());
                s.editor.chosen = [id].into();
                true
            }),
            Action::NodeToInput(id) => {
                let name = crate::editor::input_name(&s.source, &id);
                let bands = bands_of(s, &id);
                crate::editor::node_to_input(&mut s.source, r, &id, &name, bands).map(|_| {
                    let key = format!("${name}");
                    s.selected = Some(key.clone());
                    s.editor.chosen = [key].into();
                    true
                })
            }
            Action::RemoveSource(key) => crate::editor::remove_box(&mut s.source, &path, &key).map(|_| {
                s.selected = None;
                s.editor.chosen.clear();
                true
            }),
            Action::RemoveInput(name) => crate::editor::remove_input(&mut s.source, &name).map(|_| {
                s.selected = None;
                s.editor.chosen.clear();
                true
            }),
            Action::DuplicateSource(key) => {
                duplicate_sources(s, &[key]);
                Ok(false)
            }
            // (each edits and tells its error itself)
            Action::Group => {
                group_selected(s, r);
                Ok(false)
            }
            // the selection's menu: each one step of undo
            Action::DeleteChosen => {
                delete_chosen(s);
                Ok(false)
            }
            Action::RenameChosen => {
                s.editor.batch = Some(("{id}".to_string(), chosen_ids(s)));
                Ok(false)
            }
            Action::DuplicateChosen => {
                let (nodes, notes) = chosen_with_notes(s);
                put(s, r, &nodes, &notes, None, true);
                Ok(false)
            }
            Action::DuplicateNodes(ids) => {
                copy_nodes(s, r, &ids, None);
                Ok(false)
            }
            Action::DragCopy { ids, by } => {
                copy_nodes(s, r, &ids, Some(by));
                Ok(false)
            }
            Action::DisconnectChosen => {
                let ids = chosen_ids(s);
                crate::editor::disconnect_all(&mut s.source, &path, &ids).map(|k| k > 0)
            }
            Action::DisconnectAll(id) => crate::editor::disconnect_all(&mut s.source, &path, &[id]).map(|k| k > 0),
            Action::AddWirePoint { node, port, index, at } => {
                crate::editor::add_wire_point(&mut s.source, &path, &node, &port, index, at).map(|_| true)
            }
            // (the canvas moved the point in its scene already: no new layout, as a node dragged)
            Action::MoveWirePoint { node, port, index, to } => {
                crate::editor::move_wire_point(&mut s.source, &path, &node, &port, index, to).map(|_| {
                    s.history.changed(&s.source);
                    s.dirty = true;
                    false
                })
            }
            Action::RemoveWirePoint { node, port, index } => {
                crate::editor::remove_wire_point(&mut s.source, &path, &node, &port, index).map(|_| true)
            }
            // (the connection was taken off its input when picked up: the swap puts it where it goes and what was
            // there where it came from; when the swap is refused, as any connection let go on that input)
            Action::Swap { reference, from, node, port } => {
                let before = s.source.clone();
                let swapped =
                    crate::editor::swap_wires(&mut s.source, r, &path, &reference, (&from.0, &from.1), (&node, &port));
                let done =
                    swapped.or_else(|_| crate::editor::connect(&mut s.source, r, &path, &reference, &node, &port));
                // (with the connection's taking off, one step of undo)
                done.map(|_| {
                    s.edited();
                    s.history.join(&before);
                    false
                })
            }
            Action::FreezeChosen(on) => freeze_chosen(s, on),
            Action::BypassChosen => {
                bypass_selected(s);
                Ok(false)
            }
            Action::AlignChosen(how) => align_chosen(s, how),
            Action::RunToChosen => {
                let ids = chosen_ids(s);
                if path.is_empty() && s.can_run_to() {
                    s.start_to_many(&ids, ui.ctx());
                }
                Ok(false)
            }
            Action::Ungroup(id) => {
                s.selected = Some(id);
                ungroup_selected(s, r);
                Ok(false)
            }
            Action::SaveMine(id) => {
                crate::my_nodes::begin(s, r, &id);
                Ok(false)
            }
            Action::Figure(group) => {
                let mut path = s.editor.path.clone();
                match group {
                    Some(id) => {
                        path.push(id);
                        crate::graph_figure::open(s, path, None);
                    }
                    None => {
                        let only = chosen_ids(s).into_iter().filter(|k| !crate::editor::is_source(k)).collect();
                        crate::graph_figure::open(s, path, Some(only));
                    }
                }
                Ok(false)
            }
            Action::Place(ask) => {
                crate::places::canvas_ask(s, ask);
                Ok(false)
            }
            a @ (Action::AddNote(_)
            | Action::FrameChosen
            | Action::MoveNote(..)
            | Action::EditNote(_)
            | Action::SetNote(..)
            | Action::NoteColour(..)
            | Action::RemoveNote(_)
            | Action::JoinFrame(..)
            | Action::LeaveFrame(..)) => {
                note_action(ui, s, a);
                Ok(false)
            }
            Action::ExposeOutput(reference) => match reference.split_once('.') {
                None => Err(format!("{reference} is not a node's output: only those can be outputs of the group")),
                Some((node, port)) => match crate::editor::exposed_as(&s.source, &path, node, port) {
                    Some(name) => {
                        s.notice = Some((
                            format!("{reference} is an output of the group already ({name})"),
                            std::time::Instant::now(),
                        ));
                        Ok(false)
                    }
                    None => crate::editor::expose_output(&mut s.source, r, &path, node, port).map(|_| true),
                },
            },
            Action::ExposeLast(id) => match crate::editor::expose_last(&mut s.source, r, &path, &id) {
                Ok(0) => {
                    s.notice = Some((format!("{id}: its last nodes are outputs already"), std::time::Instant::now()));
                    Ok(false)
                }
                Ok(_) => Ok(true),
                Err(e) => Err(e),
            },
        };
        match result {
            Ok(true) => {
                s.editor.message = None;
                s.edited();
            }
            Ok(false) => {}
            Err(e) => s.editor.message = Some(e),
        }
    }
}

/// The problems of the boxes of the scope shown, by box: the checks' errors and warnings of each node (of its
/// body's too, for a container), those of the data of the model's inputs, and the run's error at the node that
/// failed. Whether each is an error, and what it says.
/// The top-level nodes that ran once per layer in the last run, with the number of layers: an output of one value
/// (a map, a number...) that gave a stack or a series.
fn per_layer(s: &Session, r: &Registry) -> std::collections::HashMap<String, usize> {
    if !s.editor.path.is_empty() {
        return Default::default();
    }
    s.source
        .nodes
        .iter()
        .filter_map(|n| {
            let (sig, out) = (r.sig(&n.op)?, s.outputs.get(&n.id)?);
            let many =
                sig.outputs.iter().filter(|p| !matches!(p.ty, Type::Stack | Type::Series | Type::Raster | Type::Any));
            many.into_iter()
                .find_map(|p| match out.get(&p.name)? {
                    Value::Stack(st) => Some(st.layers.len()),
                    Value::Series(v) => Some(v.len()),
                    _ => None,
                })
                .map(|k| (n.id.clone(), k))
        })
        .collect()
}

/// The settings of the nodes of the scope shown that the check has a problem with (`node.setting`, as the check
/// names them): whether it is an error, else a warning.
fn bad_settings(s: &Session) -> std::collections::HashMap<String, bool> {
    let prefix = if s.editor.path.is_empty() { String::new() } else { format!("{}/", s.editor.path.join("/")) };
    let mut out = std::collections::HashMap::new();
    for i in s.shown_issues() {
        let Some(rest) = i.at.strip_prefix(&prefix).filter(|r| !r.contains('/')) else { continue };
        if rest.contains('.') {
            let error = i.severity == terraflux_graph::Severity::Error;
            *out.entry(rest.to_string()).or_insert(false) |= error;
        }
    }
    out
}

fn problems(s: &Session) -> std::collections::HashMap<String, Vec<(bool, String)>> {
    use terraflux_exec::lint::Level;
    let mut out: std::collections::HashMap<String, Vec<(bool, String)>> = Default::default();
    let prefix = if s.editor.path.is_empty() { String::new() } else { format!("{}/", s.editor.path.join("/")) };
    for i in s.shown_issues() {
        let head = i.at.split('.').next().unwrap_or("");
        if let Some(rest) = head.strip_prefix(&prefix) {
            let id = rest.split('/').next().unwrap_or(rest);
            let error = i.severity == terraflux_graph::Severity::Error;
            out.entry(id.to_string()).or_default().push((error, i.message.clone()));
        }
    }
    for f in s.findings.iter().filter(|f| f.level != Level::Info) {
        let input = f.at.split('/').next().unwrap_or(&f.at);
        out.entry(input.to_string()).or_default().push((f.level == Level::Error, f.message.clone()));
    }
    if s.editor.path.is_empty() {
        for (id, st) in &s.status {
            if *st == NodeStatus::Failed {
                let e = s.error.clone().unwrap_or_else(|| "it failed in the last run".into());
                out.entry(id.clone()).or_default().push((true, e));
            }
        }
    }
    out
}

/// What the node shown gives: a map (with its legend), the maps of a stack or of a loop's steps one at a time,
/// a table, or a value.
fn preview(ui: &mut Ui, s: &mut Session, r: &Registry) -> Option<Hover> {
    if let Some(id) = s.plot_to_open.take() {
        open_plot(s, r, &id);
    }
    let Some((node, port)) = s.preview.clone() else {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Select a node to see what it gives").color(ui.visuals().weak_text_color()));
        });
        return None;
    };
    let mut shown = Shown {
        node,
        port,
        band: s.preview_band,
        chosen: s.preview_chosen,
        view: std::mem::take(&mut s.preview_view),
        layers: {
            let mut layers = std::mem::take(&mut s.preview_layers);
            layers_follow(&mut layers, &s.source, None);
            layers
        },
        groups: std::mem::take(&mut s.preview_groups),
        compare: std::mem::take(&mut s.preview_compare),
        playing: s.preview_playing,
        attributes: s.preview_attributes.take(),
        kept: std::mem::take(&mut s.preview_kept),
        objects: std::mem::take(&mut s.preview_objects),
    };
    let cmp = &mut shown.compare;
    for l in cmp.layers.iter_mut().chain(cmp.more.iter_mut().filter_map(|b| b.layers.as_mut())) {
        layers_follow(l, &s.source, None);
    }
    // (the frame of a Plot just opened, or asked for: the view goes to it when the map is drawn)
    if let Some(e) = s.plot_frame.take() {
        shown.view.show_extent(e);
    }
    let before = s.preview.clone();
    let hover = output(ui, s, r, &mut shown, "viewer");
    // a digit over the map: the place of that slot gone to, or the view kept in it (ctrl)
    if let Some(k) = shown.view.place_key.take() {
        crate::places::map_key(s, &mut shown.view, &mut shown.layers, k);
    }
    shown.view.rest_unless_drawn(ui.ctx());
    // (a node selected meanwhile, by what the viewer shows: that node's output shown now)
    if s.preview == before {
        s.preview = Some((shown.node, shown.port));
        s.preview_band = shown.band;
        s.preview_chosen = shown.chosen;
    }
    s.preview_view = shown.view;
    s.preview_layers = shown.layers;
    s.preview_groups = shown.groups;
    s.preview_compare = shown.compare;
    s.preview_playing = shown.playing;
    s.preview_attributes = shown.attributes;
    s.preview_kept = shown.kept;
    s.preview_objects = shown.objects;
    hover
}

/// An output of a node shown: which, the map of a stack or series shown, whether the band chosen of rasters
/// was shown first already, and the view.
#[derive(Default)]
pub struct Shown {
    pub node: String,
    pub port: String,
    pub band: usize,
    pub chosen: bool,
    pub view: crate::map_view::MapView,
    /// The layers drawn with the map shown, the first at the bottom (see [`Layer`]).
    pub layers: Vec<Layer>,
    /// The groups the layers are in (see [`Group`]), in the order of their rows.
    pub groups: Vec<Group>,
    /// Another map compared with this one.
    pub compare: Compare,
    /// Playing the layers (a series' steps, a stack's maps): when the last one came.
    pub playing: Option<std::time::Instant>,
    /// The table of attributes open under the map: of a vector layer, with the feature selected.
    pub attributes: Option<crate::attribute_table::Open>,
    /// The features selected of each vector layer (node, port), by their rows from 0, kept while its table is closed.
    pub kept: Selections,
    /// The objects selected on the map and the samples given by clicking.
    pub objects: crate::objects_inspect::ObjectsUi,
}

/// The features selected of vector layers (node, port), by their rows from 0.
pub type Selections = std::collections::HashMap<(String, String), std::collections::BTreeSet<usize>>;

impl Shown {
    /// The table of the layer `node.port` opened, with the features kept selected of it.
    pub fn open_table(&self, node: &str, port: &str) -> crate::attribute_table::Open {
        Self::open_with(&self.kept, node, port)
    }

    /// The same, from the selections kept alone (while other fields of the Viewer are borrowed).
    fn open_with(kept: &Selections, node: &str, port: &str) -> crate::attribute_table::Open {
        let mut open = crate::attribute_table::Open::of(node, port);
        if let Some(rows) = kept.get(&(node.to_string(), port.to_string())) {
            open.pick.area(&rows.iter().copied().collect::<Vec<_>>(), false);
        }
        open
    }

    /// The rows selected of the layer `node.port`: those of its table when open, else the ones kept.
    fn selection_of(&self, node: &str, port: &str) -> Vec<usize> {
        match self.attributes.as_ref().filter(|o| o.is(node, port)) {
            Some(o) => o.pick.rows.iter().copied().collect(),
            None => self.kept.get(&(node.to_string(), port.to_string())).into_iter().flatten().copied().collect(),
        }
    }
}

#[path = "class_legend.rs"]
mod class_legend;
#[path = "layers_panel.rs"]
mod layers_panel;
use layers_panel::layers_section;
pub(crate) use layers_panel::takes_arrows;

/// The vector layers drawn over a map as a figure or a picture keeps them: those of the Plot and the Layers shown,
/// on the map's grid, with their colours, fills, widths and labels (in the figure's points, 0.6 of the Viewer's
/// pixels).
fn figure_vectors(
    s: &Session,
    plot_vectors: &[Arc<terraflux_raster::vector::Vector>],
    layers: &[Layer],
    grid: &terraflux_raster::Grid,
) -> Vec<crate::figure::Vectors> {
    let styled = plot_vectors.iter().map(|v| (v.clone(), crate::vector_tiles::Style::default())).chain(
        layers.iter().filter(|l| l.visible).filter_map(|l| match s.value_of(&l.node, &l.port) {
            Some(Value::Vector(v)) => Some((v, l.style.clone())),
            _ => None,
        }),
    );
    styled.filter_map(|(v, style)| figure_vector(&v, &style, grid)).collect()
}

/// Features drawn over a map as a figure or a picture keeps them: on the map's grid, with their colours, fill,
/// width and labels (see [`figure_vectors`]).
pub(crate) fn figure_vector(
    v: &Arc<terraflux_raster::vector::Vector>,
    style: &crate::vector_tiles::Style,
    grid: &terraflux_raster::Grid,
) -> Option<crate::figure::Vectors> {
    let v = terraflux_ops::vector::on_grid(v, grid).ok()?;
    let look = crate::vector_tiles::look(&v, style);
    Some(crate::figure::Vectors::of(v, look, style))
}

/// What a Plot shows first, its legend and settings in the Viewer: its top map (a layer not hidden that is not
/// vector features), else its top layer; an output (`node.port`).
pub fn plot_figure(m: &terraflux_graph::Model, r: &Registry, p: &terraflux_graph::Plot) -> Option<(String, String)> {
    // (the Document's figure of it)
    crate::document::plotted(m, r, p)
}

/// A Plot opened in the Viewer: its layers, the map it shows (its band), its comparison; the Viewer brought to the
/// front, and the model run when what it shows has not run yet.
pub fn open_plot(s: &mut Session, r: &Registry, id: &str) {
    let Some(p) = s.source.plot(id).cloned() else { return };
    show_plot(s, r, &p);
}

/// What the Viewer shows now, as a Plot (what *Update the plot* would keep, with the frame of the map in view): none
/// when it shows nothing.
pub fn view_plot(s: &mut Session) -> Option<terraflux_graph::Plot> {
    let (node, port) = s.preview.clone()?;
    let sh = Shown {
        node,
        port,
        band: s.preview_band,
        chosen: s.preview_chosen,
        layers: s.preview_layers.clone(),
        groups: s.preview_groups.clone(),
        compare: std::mem::take(&mut s.preview_compare),
        kept: s.preview_kept.clone(),
        ..Default::default()
    };
    let mut p = plot_of(&sh, (&s.palettes, &s.ranges), None, "view", None);
    s.preview_compare = sh.compare;
    p.view = s.preview_view.visible().and_then(|(g, c)| {
        let e = crate::frame::extent_of(g, c);
        terraflux_graph::PlotView::new(e[0], e[1], e[2], e[3])
    });
    Some(p)
}

/// A Plot shown in the Viewer (one of the model's, or a view kept): as [`open_plot`].
pub fn show_plot(s: &mut Session, r: &Registry, p: &terraflux_graph::Plot) {
    let p = p.clone();
    // (a node inside a container too: `g.inner.port`, `g/inner.port`, as the Viewer keeps it)
    let port_of = terraflux_graph::plot_port;
    s.preview_layers = layers_of_plot(&p.layers);
    s.preview_groups = p.groups.iter().map(Group::of_plot).collect();
    // the features selected (one layer has a selection at a time: the first): its table of attributes open with them
    // (all the layers' selections are kept, the table closed or not)
    s.preview_kept = p
        .layers
        .iter()
        .filter_map(|l| {
            let key = port_of(&l.from)?;
            let rows: std::collections::BTreeSet<usize> =
                l.selected.iter().filter(|&&k| k > 0).map(|k| k - 1).collect();
            (!rows.is_empty()).then_some((key, rows))
        })
        .collect();
    s.preview_attributes = p.layers.iter().find_map(|l| {
        let (node, port) = port_of(&l.from)?;
        let rows: std::collections::BTreeSet<usize> = l.selected.iter().filter(|&&k| k > 0).map(|k| k - 1).collect();
        (!rows.is_empty()).then(|| {
            let mut open = crate::attribute_table::Open::of(&node, &port);
            open.pick.area(&rows.into_iter().collect::<Vec<_>>(), false);
            open
        })
    });
    // the palettes the Plot asks for (none: by what the maps are)
    for l in &p.layers {
        let Some(key) = port_of(&l.from) else { continue };
        match l.range {
            Some([a, b]) => s.ranges.insert(key.clone(), (a, b)),
            None => s.ranges.remove(&key),
        };
        match l.palette.as_deref().and_then(palette_named) {
            Some(pal) => s.palettes.insert(key, pal),
            None => s.palettes.remove(&key),
        };
    }
    if let Some((node, port)) = plot_figure(&s.source, r, &p) {
        let band = p
            .layers
            .iter()
            .find(|l| port_of(&l.from).is_some_and(|(n, q)| n == node && q == port))
            .and_then(|l| l.band);
        if s.source.nodes.iter().any(|n| n.id == node) {
            s.selected = Some(node.clone());
            s.fields.clear();
        }
        s.preview = Some((node, port));
        s.preview_band = band.unwrap_or(0);
        s.preview_chosen = band.is_some();
    }
    s.preview_compare.with = p.compare.as_ref().and_then(|c| port_of(&c.with)).map(|(n, q)| CompareWith::Output(n, q));
    s.preview_compare.how = match p.compare.as_ref().and_then(|c| c.how.as_deref()) {
        Some("curtain") => How::Curtain,
        Some("difference") => How::Difference,
        _ => How::SideBySide,
    };
    // (the layers of the views side by side: the compared one's first, an empty list is the Viewer's)
    let view = |v: usize| {
        let list = p.compare.as_ref().and_then(|c| c.layers.get(v)).filter(|l| !l.is_empty());
        list.map(|l| layers_of_plot(l))
    };
    s.preview_compare.layers = view(0);
    s.preview_compare.band = p.compare.as_ref().and_then(|c| c.band);
    s.preview_compare.more = p
        .compare
        .iter()
        .flat_map(|c| &c.also)
        .enumerate()
        .filter_map(|(i, a)| {
            let (n, q) = port_of(a)?;
            // (0: the first, as when none is chosen)
            let band = p.compare.as_ref().and_then(|c| c.also_bands.get(i).copied()).filter(|b| *b > 0);
            Some(Beside { layers: view(1 + i), band, ..Beside::new(CompareWith::Output(n, q)) })
        })
        .collect();
    // (its saved view: the Viewer is brought to that frame when it is drawn)
    s.plot_frame = p.view.as_ref().map(|v| v.extent);
    s.plot_open = Some(p.id.clone());
    s.ask_viewer = true;
}

/// A layer of the Viewer as a Plot keeps it (its `band`, `palette` and range of colours given).
fn plot_layer(
    l: &Layer,
    band: Option<usize>,
    palette: Option<String>,
    range: Option<(f64, f64)>,
) -> terraflux_graph::PlotLayer {
    let style = l.style != crate::vector_tiles::Style::default();
    terraflux_graph::PlotLayer {
        from: format!("{}.{}", l.node, l.port),
        opacity: (l.opacity != 1.0).then_some(l.opacity as f64),
        palette,
        range: range.map(|(a, b)| [a, b]),
        band,
        style: style.then(|| l.style.to_json()),
        hidden: !l.visible,
        minus: l.minus.as_ref().map(|(n, p)| format!("{n}.{p}")),
        minus_band: l.minus.as_ref().and(l.minus_band),
        rgb: l.rgb.as_ref().filter(|_| l.minus.is_none()).map(crate::rgb::Rgb::to_plot),
        selected: Vec::new(),
        blend: l.blend.to_plot(),
        shade: l.shade.as_ref().filter(|_| l.minus.is_none() && l.rgb.is_none()).map(crate::shade::Shade::to_plot),
        name: l.name.clone(),
        group: l.group.clone(),
    }
}

/// The layers a Plot keeps, as the Viewer has them (those with a reference that is no output are left out).
fn layers_of_plot(list: &[terraflux_graph::PlotLayer]) -> Vec<Layer> {
    let port_of = terraflux_graph::plot_port;
    list.iter()
        .filter_map(|l| {
            let (node, port) = port_of(&l.from)?;
            Some(Layer {
                node,
                port,
                visible: !l.hidden,
                opacity: l.opacity.unwrap_or(1.0) as f32,
                style: l.style.as_ref().map(crate::vector_tiles::Style::from_json).unwrap_or_default(),
                band: l.band,
                minus: l.minus.as_deref().and_then(port_of),
                minus_band: l.minus_band,
                rgb: l.rgb.as_ref().map(crate::rgb::Rgb::of_plot),
                blend: crate::blend::Blend::of_plot(l.blend.as_deref()),
                shade: l.shade.as_ref().map(crate::shade::Shade::of_plot),
                name: l.name.clone(),
                group: l.group.clone(),
            })
        })
        .collect()
}

/// The palettes chosen by hand, of outputs (node, port).
type Palettes = std::collections::HashMap<(String, String), Palette>;
/// The ranges of colours chosen by hand (least, most), of outputs (node, port).
type Ranges = std::collections::HashMap<(String, String), (f64, f64)>;

/// What the Viewer shows, as a Plot: the layers (the map shown on top when it is not one of them, its band), the
/// comparison; the title, chart and record of the Plot it updates.
fn plot_of(
    sh: &Shown,
    (palettes, ranges): (&Palettes, &Ranges),
    was: Option<&terraflux_graph::Plot>,
    id: &str,
    chart: Option<terraflux_graph::PlotChart>,
) -> terraflux_graph::Plot {
    use terraflux_graph::{PlotCompare, PlotLayer};
    // (the map shown: the band of the Viewer; another layer: its own)
    let shown_band = (sh.band > 0 || sh.chosen).then_some(sh.band);
    let palette =
        |node: &str, port: &str| palettes.get(&(node.to_string(), port.to_string())).and_then(|p| palette_name(*p));
    let range = |node: &str, port: &str| ranges.get(&(node.to_string(), port.to_string())).copied();
    let mut layers: Vec<PlotLayer> = sh
        .layers
        .iter()
        .map(|l| {
            let band = if l.is(&sh.node, &sh.port) { shown_band } else { l.band };
            plot_layer(l, band, palette(&l.node, &l.port), range(&l.node, &l.port))
        })
        .collect();
    // (the features selected in the table of attributes: kept with their layer, by their numbers from 1)
    // (also while the table is closed: the ones kept)
    for (pl, l) in layers.iter_mut().zip(&sh.layers) {
        pl.selected = sh.selection_of(&l.node, &l.port).iter().map(|k| k + 1).collect();
    }
    if !sh.layers.iter().any(|l| l.is(&sh.node, &sh.port)) {
        layers.push(PlotLayer {
            band: shown_band,
            palette: palette(&sh.node, &sh.port),
            range: range(&sh.node, &sh.port).map(|(a, b)| [a, b]),
            ..PlotLayer::new(&format!("{}.{}", sh.node, sh.port))
        });
    }
    let compare = match &sh.compare.with {
        Some(CompareWith::Output(n, p)) => {
            // (side by side, the views more of other outputs, each with the layers of its own, those of the
            // compared view first)
            let own = |l: &Option<Vec<Layer>>| -> Vec<PlotLayer> {
                // (a view's layers are in no group: the groups are the Viewer's list's)
                l.iter().flatten().map(|l| PlotLayer { group: None, ..plot_layer(l, l.band, None, None) }).collect()
            };
            let (mut also, mut views) = (Vec::new(), vec![own(&sh.compare.layers)]);
            let mut also_bands = Vec::new();
            if sh.compare.how == How::SideBySide {
                for b in &sh.compare.more {
                    if let Some(CompareWith::Output(n, p)) = &b.with {
                        also.push(format!("{n}.{p}"));
                        also_bands.push(b.band.unwrap_or(0));
                        views.push(own(&b.layers));
                    }
                }
            } else {
                views.clear();
            }
            while also_bands.last() == Some(&0) {
                also_bands.pop();
            }
            while views.last().is_some_and(|v| v.is_empty()) {
                views.pop();
            }
            Some(PlotCompare {
                with: format!("{n}.{p}"),
                how: Some(
                    match sh.compare.how {
                        How::Curtain => "curtain",
                        How::SideBySide => "side by side",
                        How::Difference => "difference",
                    }
                    .into(),
                ),
                also,
                band: sh.compare.band,
                also_bands,
                layers: views,
            })
        }
        _ => None,
    };
    terraflux_graph::Plot {
        id: id.to_string(),
        title: was.and_then(|p| p.title.clone()),
        layers,
        compare,
        chart: chart.or_else(|| was.and_then(|p| p.chart.clone())),
        note: was.and_then(|p| p.note.clone()),
        why: was.and_then(|p| p.why.clone()),
        // (the frame is kept by its own buttons, not by updating the layers)
        view: was.and_then(|p| p.view.clone()),
        groups: sh.groups.iter().map(Group::to_plot).collect(),
    }
}

/// A chart of the Viewer as a Plot keeps it: its kind, its columns by name (the inverse of [`plot_chart`]).
pub fn chart_names(c: &crate::charts::Chart, t: &terraflux_ops::Table) -> terraflux_graph::PlotChart {
    let name = |i: usize| t.columns.get(i).cloned();
    let y: Vec<String> = c.columns.iter().filter_map(|&i| name(i)).collect();
    terraflux_graph::PlotChart {
        kind: Some(c.kind.name().to_string()),
        x: c.x.and_then(name),
        y: (!y.is_empty()).then(|| y.join(", ")),
        by: c.by.and_then(name),
    }
}

/// An id for a new Plot of what a node gives: `plot_<node>`, numbered when taken (by a Plot or a node).
fn new_plot_id(m: &terraflux_graph::Model, node: &str) -> String {
    let base: String =
        format!("plot_{node}").chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    let taken = |id: &str| m.plots.iter().any(|p| p.id == id) || m.nodes.iter().any(|n| n.id == id);
    (1..).map(|k| if k == 1 { base.clone() } else { format!("{base}_{k}") }).find(|id| !taken(id)).unwrap_or(base)
}

/// The Plots of the Viewer's header: the model's, one a click away; what is shown kept as a new one, or in the one
/// open (its title too), or that one taken away.
fn plots_menu(ui: &mut Ui, s: &mut Session, sh: &Shown, top: bool, salt: &str) {
    // (a table's chart as the Viewer draws it now, by the names of its columns)
    let chart_now = |ui: &Ui, s: &Session| -> Option<terraflux_graph::PlotChart> {
        let Some(Value::Table(t)) = s.value_of(&sh.node, &sh.port) else { return None };
        let id = egui::Id::new(("table", salt, &sh.node, &sh.port));
        let st: crate::table_view::TableState = ui.data(|d| d.get_temp(id))?;
        Some(chart_names(&st.chart, &t))
    };
    let open = s.plot_open.clone().filter(|id| s.source.plot(id).is_some());
    let name =
        |p: &terraflux_graph::Plot| p.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| p.id.clone());
    let text = match open.as_deref().and_then(|id| s.source.plot(id)) {
        Some(p) => format!("Plot: {}", name(p)),
        None => "Plots".to_string(),
    };
    ui.menu_button(text, |ui| {
        let plots: Vec<(String, String)> = s.source.plots.iter().map(|p| (p.id.clone(), name(p))).collect();
        for (id, title) in &plots {
            if ui.selectable_label(open.as_deref() == Some(id), title).clicked() {
                s.plot_to_open = Some(id.clone());
                ui.close();
            }
        }
        if !plots.is_empty() {
            ui.separator();
        }
        if let Some(id) = &open {
            // its title, edited in place
            let mut title = s.source.plot(id).and_then(|p| p.title.clone()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(RichText::new("title").weak());
                let edit = ui.add(egui::TextEdit::singleline(&mut title).hint_text(id.as_str()).desired_width(160.0));
                if edit.changed()
                    && let Some(p) = s.source.plots.iter_mut().find(|p| &p.id == id)
                {
                    p.title = Some(title.clone()).filter(|t| !t.trim().is_empty());
                    s.edited();
                }
            });
            if ui
                .button("Update the plot")
                .on_hover_text("keep in it what the Viewer shows now: the layers, the map shown, the comparison")
                .clicked()
            {
                if let Some(k) = s.source.plots.iter().position(|p| &p.id == id) {
                    s.source.plots[k] = plot_of(sh, (&s.palettes, &s.ranges), Some(&s.source.plots[k]), id, chart_now(ui, s));
                    s.edited();
                }
                ui.close();
            }
            // its saved view: the frame of the map (a box in its coordinates) that the Viewer opens on and the figure,
            // the export and the Document show
            let saved = s.source.plot(id).and_then(|p| p.view.clone());
            let now = sh.view.visible().and_then(|(g, c)| {
                let e = crate::frame::extent_of(g, c);
                terraflux_graph::PlotView::new(e[0], e[1], e[2], e[3])
            });
            let keep = if saved.is_some() { "Update the saved view" } else { "Keep this view in the plot" };
            if ui
                .add_enabled(now.is_some(), egui::Button::new(keep))
                .on_hover_text(
                    "keep the frame of the map now in view (its centre and zoom, as a box of the map's coordinates) in the plot: the plot opens on it, and its figure, export and Document picture show only that part",
                )
                .clicked()
            {
                if let Some(p) = s.source.plots.iter_mut().find(|p| &p.id == id) {
                    p.view = now.clone();
                    s.edited();
                }
                ui.close();
            }
            if let Some(v) = &saved {
                if ui.button("Go to the saved view").on_hover_text("bring the map back to the plot's frame").clicked() {
                    s.plot_frame = Some(v.extent);
                    ui.close();
                }
                if ui
                    .button("Forget the saved view")
                    .on_hover_text("the plot shows the whole map again")
                    .clicked()
                {
                    if let Some(p) = s.source.plots.iter_mut().find(|p| &p.id == id) {
                        p.view = None;
                        s.edited();
                    }
                    ui.close();
                }
            }
            if ui.button("Remove the plot").on_hover_text("the plot goes; the layers stay in the Viewer").clicked() {
                s.source.plots.retain(|p| &p.id != id);
                s.plot_open = None;
                s.edited();
                ui.close();
            }
        }
        if ui
            .add_enabled(top, egui::Button::new("Save as a new plot"))
            .on_hover_text(
                "what the Viewer shows (its layers, the map shown, the comparison) kept with the model: the Document, \
                 the report and the QGIS project show it",
            )
            .clicked()
        {
            let id = new_plot_id(&s.source, &sh.node);
            let p = plot_of(sh, (&s.palettes, &s.ranges), None, &id, chart_now(ui, s));
            s.source.plots.push(p);
            s.plot_open = Some(id);
            s.edited();
            ui.close();
        }
    });
}

/// A layer of the Viewer: an output of the run kept in its list (pinned), drawn with the map shown whatever node is
/// clicked, the first at the bottom: a map (or a stack's first layer), as opaque as asked, or vector features in
/// their style (over the maps). The map shown is drawn at its place in the list when it is one of them, else over
/// them all; the layers under it before it, those over it after.
#[derive(Debug, Clone)]
pub struct Layer {
    pub node: String,
    pub port: String,
    pub visible: bool,
    pub opacity: f32,
    pub style: crate::vector_tiles::Style,
    /// The map of a stack, a series or rasters on disk it shows (default: the first, or a raster's chosen band).
    pub band: Option<usize>,
    /// Drawn as a difference: this output (`node.port`) minus the map `minus` (node, port) for maps of values, the
    /// transitions from `minus` to it for maps of classes (made in a thread, see [`layer_difference`]).
    pub minus: Option<(String, String)>,
    /// The map of `minus` it subtracts: a band of its stack or a step of its series (default the first), so that
    /// two layers of one stack make a difference.
    pub minus_band: Option<usize>,
    /// Drawn as colour, a composite of three of its maps (see [`crate::rgb`]); only a layer of three maps or more.
    pub rgb: Option<crate::rgb::Rgb>,
    /// How it is mixed with the layers under it (see [`crate::blend`]); the map shown is the base and takes none.
    pub blend: crate::blend::Blend,
    /// Shaded with its own relief, a hillshade of its values multiplied under its colours (see [`crate::shade`]);
    /// only a layer of values.
    pub shade: Option<crate::shade::Shade>,
    /// The name the Viewer gives it instead of its output's (the node keeps its own); none: the output's.
    pub name: Option<String>,
    /// The id of the [`Group`] it is in, among the Viewer's groups.
    pub group: Option<String>,
}

/// A group of the Viewer's layers, as a GIS has them (one level): its layers are shown or hidden and made more or
/// less opaque together. Kept in a Plot as a `PlotGroup`.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// Its layers folded under its row in the list.
    pub collapsed: bool,
    pub visible: bool,
    pub opacity: f32,
}

impl Group {
    pub fn new(id: &str, name: &str) -> Group {
        Group { id: id.into(), name: name.into(), collapsed: false, visible: true, opacity: 1.0 }
    }

    /// As a Plot keeps it.
    pub fn to_plot(&self) -> terraflux_graph::PlotGroup {
        terraflux_graph::PlotGroup {
            id: self.id.clone(),
            name: self.name.clone(),
            collapsed: self.collapsed,
            hidden: !self.visible,
            opacity: (self.opacity != 1.0).then_some(self.opacity as f64),
        }
    }

    pub fn of_plot(g: &terraflux_graph::PlotGroup) -> Group {
        Group {
            id: g.id.clone(),
            name: g.name.clone(),
            collapsed: g.collapsed,
            visible: !g.hidden,
            opacity: g.opacity.unwrap_or(1.0).clamp(0.0, 1.0) as f32,
        }
    }
}

/// The layers as they are drawn: those of a hidden group hidden, the opacity of a group multiplied into its layers'
/// (the same places in the list, no longer in a group; a layer of a group that is none of `groups` is as if in none).
pub fn drawn_layers(layers: &[Layer], groups: &[Group]) -> Vec<Layer> {
    layers
        .iter()
        .map(|l| {
            let mut l = l.clone();
            if let Some(g) = l.group.take().and_then(|id| groups.iter().find(|g| g.id == id)) {
                l.visible &= g.visible;
                l.opacity *= g.opacity;
            }
            l
        })
        .collect()
}

/// The maps a difference is of: the one subtracted (node, port, band), then the other.
pub type DifferenceKey = (String, String, Option<usize>, String, String, Option<usize>);

impl Layer {
    pub fn new(node: &str, port: &str) -> Layer {
        Layer {
            node: node.into(),
            port: port.into(),
            visible: true,
            opacity: 1.0,
            style: Default::default(),
            band: None,
            minus: None,
            minus_band: None,
            rgb: None,
            blend: Default::default(),
            shade: None,
            name: None,
            group: None,
        }
    }

    /// The difference of `node.port` from `minus` (node, port) as a layer.
    pub fn difference(node: &str, port: &str, minus: (&str, &str)) -> Layer {
        Layer { minus: Some((minus.0.into(), minus.1.into())), ..Layer::new(node, port) }
    }

    /// The difference of the band `band` of `node.port` from the band `minus.2` of `minus` (node, port, band).
    pub fn difference_of_bands(
        node: &str,
        port: &str,
        band: Option<usize>,
        minus: (&str, &str, Option<usize>),
    ) -> Layer {
        Layer { band, minus_band: minus.2, ..Layer::difference(node, port, (minus.0, minus.1)) }
    }

    /// Whether it is the output `node.port` (not a difference of it).
    pub fn is(&self, node: &str, port: &str) -> bool {
        self.minus.is_none() && self.node == node && self.port == port
    }

    /// The maps it is the difference of, when it is one.
    pub fn difference_key(&self) -> Option<DifferenceKey> {
        let (n, p) = self.minus.clone()?;
        Some((n, p, self.minus_band, self.node.clone(), self.port.clone(), self.band))
    }

    /// Its name in the Viewer: the output's, or of a difference "b minus a" (values) or "a to b" (classes, once
    /// made); the bands of a difference as "band 5" (see [`Layer::name_by`]).
    pub fn name(&self, made: Option<&crate::difference::Made>) -> String {
        self.name_by(made, |_, _, b| format!("band {}", b + 1))
    }

    /// [`Layer::name`] with the names of the bands of an output (node, port, band) given by `band_name`: of two
    /// layers of one stack "x.map step 5 minus step 1", the output named once.
    pub fn name_by(
        &self,
        made: Option<&crate::difference::Made>,
        band_name: impl Fn(&str, &str, usize) -> String,
    ) -> String {
        // (the name it was given: the list, the legend, the figure and the compared views say it)
        if let Some(n) = &self.name {
            return n.clone();
        }
        let side = |n: &str, p: &str, band: Option<usize>, short: bool| match band {
            Some(i) if short => band_name(n, p, i),
            Some(i) => format!("{} {}", output_name(n, p), band_name(n, p, i)),
            None => output_name(n, p),
        };
        let Some((n, p)) = &self.minus else { return side(&self.node, &self.port, None, false) };
        // (one output on both sides: its name once, on the first)
        let same = (n, p) == (&self.node, &self.port) && self.band.is_some() && self.minus_band.is_some();
        if made.is_some_and(|d| !d.names.is_empty()) {
            format!("{} to {}", side(n, p, self.minus_band, false), side(&self.node, &self.port, self.band, same))
        } else {
            format!("{} minus {}", side(&self.node, &self.port, self.band, false), side(n, p, self.minus_band, same))
        }
    }
}

/// A layer that is a difference (see [`Layer::minus`]): the one made (or why not), else made in a thread and kept
/// in the session by the maps it is of; none while their colours are being made or one of them has not run.
pub fn layer_difference(
    s: &mut Session,
    ctx: &egui::Context,
    l: &Layer,
) -> Option<Result<Arc<crate::difference::Made>, String>> {
    let key = l.difference_key()?;
    let (a, b) = (output_map(s, ctx, &key.0, &key.1, key.2)?, output_map(s, ctx, &key.3, &key.4, key.5)?);
    let (Some(la), Some(lb)) = (&a.2, &b.2) else { return None };
    let classes = match (&la.coloring, &lb.coloring) {
        (Coloring::Classes(ca), Coloring::Classes(cb)) => {
            let na = class_names(ca.as_slice(), la, crate::legend_view::legend_of(s, &key.0, &key.1, &a.0).as_deref());
            let nb = class_names(cb.as_slice(), lb, crate::legend_view::legend_of(s, &key.3, &key.4, &b.0).as_deref());
            Some((na, nb))
        }
        _ => None,
    };
    let d = s.layer_differences.entry(key).or_default();
    d.want(ctx, &a.0, &b.0, classes);
    d.made.clone()
}

/// The name of a band of an output (a stack's key, a series' "step 5"), else "band 5".
fn band_name(s: &Session, node: &str, port: &str, band: usize) -> String {
    let names = s.value_of(node, port).map(|v| maps_of(&v).1).unwrap_or_default();
    names.get(band).cloned().unwrap_or_else(|| format!("band {}", band + 1))
}

/// A map drawn with the one shown: its source, opacity, node and port, when it is a difference (or a shade) its
/// colouring and name, and how it is mixed with the ones under it.
type LayerMap = (Source, f32, String, String, Option<(Coloring, String)>, crate::blend::Blend);

/// The shade of a layer as a layer of its own, drawn right over it: black as dark as the relief is, at the layer's
/// opacity (see [`crate::shade`]); none for a layer without a shade or whose map is not of values.
fn shade_layer(l: &Layer, src: &Source) -> Option<LayerMap> {
    let shade = l.shade.as_ref()?;
    let shaded = crate::shade::ShadeSource::of(src, shade)?;
    Some((
        shaded,
        l.opacity,
        l.node.clone(),
        l.port.clone(),
        Some((shade.coloring(), String::new())),
        Default::default(),
    ))
}

/// The level of the objects at `key` drawn set: in the layer's style, or (the output shown, no layer) in the style kept
/// for it.
fn set_level(
    sh: &mut Shown,
    ui: &Ui,
    key: &(String, String),
    shown: (&str, &str),
    style_id: egui::Id,
    shown_style: &crate::vector_tiles::Style,
    level: usize,
) {
    if let Some(l) = sh.layers.iter_mut().find(|l| l.is(&key.0, &key.1)) {
        l.style.level = level;
    } else if (key.0.as_str(), key.1.as_str()) == shown {
        let mut style = shown_style.clone();
        style.level = level;
        ui.data_mut(|d| d.insert_temp(style_id, style));
    }
}

/// The objects the pointer works on in the Viewer: their place (node, output), the objects of the node and the level
/// of them shown (`level` up the chain of parents, `o`), and their place among the objects drawn.
struct ActiveObjects {
    key: (String, String),
    base: Arc<terraflux_ops::objects::Objects>,
    level: usize,
    o: Arc<terraflux_ops::objects::Objects>,
    draw: usize,
}

/// What a view draws of a list of layers: the maps (under and over the map of the view), the vector features, and
/// the place among them of the layer whose attributes are open.
struct Drawn {
    rasters: Vec<crate::map_view::RasterLayer>,
    overlays: Vec<crate::vector_tiles::Overlay>,
    /// The objects whose outlines are drawn over them all (their fill is among the rasters).
    objects: Vec<crate::map_view::ObjectsDraw>,
    table_at: Option<usize>,
}

/// The `layers` of a view drawn with its map (the first at the bottom): the one at `at` is the map itself; those
/// under it come before it, those over it after (`over` first, the maps a plot stacks), the vectors on top of all.
/// `overlays` are vectors drawn before the layers' own, `attributes` the table open (its layer's place noted); `main`
/// the map the view shows, whose shade (when its layer has one) goes right over it. `view` is the part of the map in
/// view (its box and coordinate system): a vector layer on the web that has not run is read for it, see
/// [`crate::view_vector`].
#[allow(clippy::too_many_arguments)]
fn draw_layers(
    s: &mut Session,
    ctx: &egui::Context,
    layers: &[Layer],
    at: Option<usize>,
    attributes: Option<&crate::attribute_table::Open>,
    mut overlays: Vec<crate::vector_tiles::Overlay>,
    mut over: Vec<LayerMap>,
    main: Option<&Source>,
    view: Option<&([f64; 4], Option<String>)>,
) -> Drawn {
    // (the place of the layer whose attributes are in the table among the features drawn)
    let mut table_at: Option<usize> = None;
    let mut objects: Vec<crate::map_view::ObjectsDraw> = Vec::new();
    let mut under: Vec<LayerMap> = Vec::new();
    let mut above: Vec<LayerMap> = Vec::new();
    // (the names the layers were given, for the legend of the map: the output's otherwise)
    let given: std::collections::HashMap<(String, String), String> = layers
        .iter()
        .filter(|l| l.minus.is_none())
        .filter_map(|l| Some(((l.node.clone(), l.port.clone()), l.name.clone()?)))
        .collect();
    let named =
        |n: &str, p: &str| given.get(&(n.to_string(), p.to_string())).cloned().unwrap_or_else(|| output_name(n, p));
    for (i, l) in layers.iter().enumerate() {
        if l.visible && Some(i) == at && l.minus.is_none() && l.rgb.is_none() {
            // (the map shown: its shade goes first of those over it)
            if let Some(shaded) = main.and_then(|m| shade_layer(l, m)) {
                over.insert(0, shaded);
            }
        }
        if !l.visible || Some(i) == at {
            continue;
        }
        if l.minus.is_some() {
            if let Some(Ok(d)) = layer_difference(s, ctx, l) {
                let item = (
                    d.source.clone(),
                    l.opacity,
                    l.node.clone(),
                    l.port.clone(),
                    Some((d.coloring.clone(), l.name_by(Some(&d), |n, p, b| band_name(s, n, p, b)))),
                    l.blend,
                );
                if at.is_none_or(|a| i < a) { under.push(item) } else { above.push(item) }
            }
            continue;
        }
        let value = s.value_of(&l.node, &l.port).or_else(|| {
            // (a layer on the web that was not run: the features of the view)
            let source = s.source.nodes.iter().find(|n| n.id == l.node).and_then(crate::view_vector::source_of)?;
            (l.port == "vector").then_some(())?;
            s.view_vectors.get(ctx, &source, view?).map(Value::Vector)
        });
        match value {
            Some(Value::Vector(v)) => {
                if attributes.is_some_and(|o| o.is(&l.node, &l.port)) {
                    table_at = Some(overlays.len());
                }
                overlays.push(crate::vector_tiles::Overlay {
                    vector: v,
                    style: l.style.clone(),
                    name: named(&l.node, &l.port),
                });
            }
            Some(Value::Objects(o)) => {
                // (the fill through the tiles as a map in the colours of the objects; the outlines over everything;
                // the level above them when the layer is set to it)
                let o = crate::objects_view::at_level(&o, l.style.level);
                let f = objects_fill(&o, Some(&l.style));
                if !matches!(&f.coloring, Coloring::Classes(c) if c.is_empty()) {
                    let item = (
                        Source::from(&f.map),
                        l.opacity,
                        l.node.clone(),
                        l.port.clone(),
                        Some((f.coloring.clone(), String::new())),
                        l.blend,
                    );
                    if at.is_none_or(|a| i < a) { under.push(item) } else { above.push(item) }
                }
                objects.push(crate::map_view::ObjectsDraw {
                    objects: o,
                    colour: crate::objects_view::outline_colour(&l.style),
                    width: l.style.width,
                    name: named(&l.node, &l.port),
                    shown: false,
                    picked: None,
                    key: (l.node.clone(), l.port.clone()),
                    selected: Vec::new(),
                    sampling: false,
                    marks: Vec::new(),
                });
            }
            Some(v) => {
                // (a composite of three of its maps: drawn from the three, packed in colours; not at all while the
                // ranges of its bands are worked out)
                let rgb = l.rgb.as_ref().and_then(|rgb| {
                    let (maps, names) = maps_of(&v);
                    crate::rgb::Rgb::applicable(&maps).then(|| rgb.source(ctx, &s.rgb_ranges, &maps, &names))
                });
                if let Some(src) = rgb {
                    if let Some(src) = src {
                        let name = named(&l.node, &l.port);
                        let item =
                            (src, l.opacity, l.node.clone(), l.port.clone(), Some((Coloring::Packed, name)), l.blend);
                        if at.is_none_or(|a| i < a) { under.push(item) } else { above.push(item) }
                    }
                } else if let Some(src) = layer_source(&v, l.band) {
                    let shaded = shade_layer(l, &src);
                    let item = (src, l.opacity, l.node.clone(), l.port.clone(), None, l.blend);
                    let list = if at.is_none_or(|a| i < a) { &mut under } else { &mut above };
                    list.push(item);
                    // (its shade right over it)
                    list.extend(shaded);
                }
            }
            None => {}
        }
    }
    over.extend(above);
    let below = under.len();
    let rasters: Vec<crate::map_view::RasterLayer> = under
        .into_iter()
        .chain(over)
        .enumerate()
        .filter_map(|(i, (src, opacity, n, p, difference, blend))| {
            if let Some((coloring, name)) = difference {
                let below = i < below;
                return Some(crate::map_view::RasterLayer { source: src, coloring, opacity, below, name, blend });
            }
            // (in the colours of its legend in the Layers: as it is shown)
            let key = (n.clone(), p.clone());
            let palette =
                s.palettes.get(&key).copied().unwrap_or_else(|| default_palette(&s.model.nodes, &n, &p, Some(&src)));
            let look = ranged(s.looks.get(ctx, &src, palette)?, s.ranges.get(&key).copied());
            let look = match crate::legend_view::legend_of(s, &n, &p, &src) {
                Some(c) => crate::legend_view::apply(&look, &c),
                None => look,
            };
            let name = named(&n, &p);
            let below = i < below;
            Some(crate::map_view::RasterLayer { source: src, coloring: look.coloring, opacity, below, name, blend })
        })
        .collect();
    Drawn { rasters, overlays, objects, table_at }
}

/// The difference a layer is, when made.
fn made_of(s: &Session, l: &Layer) -> Option<Arc<crate::difference::Made>> {
    match s.layer_differences.get(&l.difference_key()?)?.made.as_ref()? {
        Ok(d) => Some(d.clone()),
        Err(_) => None,
    }
}

/// The names of the classes of a map's colouring, by its legend (as a difference names its transitions).
pub(crate) fn class_names(
    c: &[(f64, Color32)],
    lk: &Look,
    legend: Option<&[terraflux_ops::legend::Class]>,
) -> crate::difference::Names {
    c.iter().map(|(v, _)| (*v as i64, crate::legend_view::name(lk, legend, *v))).collect()
}

/// An output kept as a layer of the Viewer (on top of the others; nothing when it is one already).
pub fn pin(layers: &mut Vec<Layer>, node: &str, port: &str) {
    if !layers.iter().any(|l| l.is(node, port)) {
        layers.push(Layer::new(node, port));
    }
}

/// *Filter the selection* of a table of attributes: a `vector.filter` node after the layer (`total` features) that
/// keeps the features selected, by their numbers ([`crate::attribute_table::filter_expression`]), with a note of
/// what it keeps and why. It is one step of undo, becomes the node selected, is run and drawn as a layer over the
/// others; the map shown stays. The node's id.
fn filter_selection(
    s: &mut Session,
    r: &Registry,
    layers: &mut Vec<Layer>,
    open: &crate::attribute_table::Open,
    total: usize,
) -> Result<String, String> {
    let top: &[String] = &[];
    if !s.source.nodes.iter().any(|n| n.id == open.node) {
        return Err(format!("{} is not a node of the model's top level: no filter can follow it", open.node));
    }
    let from = format!("{}.{}", open.node, open.port);
    let n = open.pick.rows.iter().filter(|&&k| k < total).count();
    let expression = crate::attribute_table::filter_expression(&open.pick.rows, total);
    let pos = beside(&s.source.nodes, Some(&open.node));
    let id = crate::editor::add_node(&mut s.source, r, top, "vector.filter", pos)?;
    let made = (|| {
        crate::editor::connect(&mut s.source, r, top, &from, &id, "vector")?;
        crate::editor::set_param(&mut s.source, top, &id, "expression", &expression)?;
        let note =
            format!("The {n} feature{} selected in the attribute table of {from}.", if n == 1 { "" } else { "s" });
        crate::editor::set_note(&mut s.source, top, &id, &note)?;
        let why = "Chosen on the map or in the table and kept by their number in that layer: if its features change \
                   (another input or setting upstream), choose them again.";
        crate::editor::set_why(&mut s.source, top, &id, why)
    })();
    if let Err(e) = made {
        s.source.nodes.retain(|x| x.id != id);
        return Err(e);
    }
    s.edited();
    // (selected, but the map shown stays: the features go over it)
    let shown = (s.preview.clone(), s.preview_band, s.preview_chosen);
    select(s, r, &id);
    (s.preview, s.preview_band, s.preview_chosen) = shown;
    pin(layers, &id, "vector");
    s.show_queue.push(id.clone());
    Ok(id)
}

/// The layers kept for outputs of the model as it is now: those of nodes no longer there taken away, those of a node
/// renamed (`from` to `to`) following it.
pub fn layers_follow(layers: &mut Vec<Layer>, m: &terraflux_graph::Model, renamed: Option<(&str, &str)>) {
    if let Some((from, to)) = renamed {
        for l in layers.iter_mut() {
            if l.node == from {
                l.node = to.to_string();
            }
            if let Some((n, _)) = &mut l.minus
                && n == from
            {
                *n = to.to_string();
            }
        }
    }
    let here = |id: &str| m.nodes.iter().any(|n| n.id == id);
    layers.retain(|l| here(&l.node) && l.minus.as_ref().is_none_or(|(n, _)| here(n)));
}

/// The layers of the Viewer and those of the views side by side that have their own, following the model (see
/// [`layers_follow`]).
pub fn preview_follow(s: &mut Session, renamed: Option<(&str, &str)>) {
    layers_follow(&mut s.preview_layers, &s.source, renamed);
    let cmp = &mut s.preview_compare;
    for l in cmp.layers.iter_mut().chain(cmp.more.iter_mut().filter_map(|b| b.layers.as_mut())) {
        layers_follow(l, &s.source, renamed);
    }
}

/// A comparison of the map shown with another: which, and how (by a curtain, side by side, the other in a view of
/// its own following this one's, or their difference, in that view too).
#[derive(Default)]
pub struct Compare {
    pub with: Option<CompareWith>,
    /// The band of the output compared (a stack's, a series' step; none: the first).
    pub band: Option<usize>,
    pub how: How,
    pub view: crate::map_view::MapView,
    pub difference: Difference,
    /// Side by side, more maps beside the two (up to four views), each in a view of its own following the others.
    pub more: Vec<Beside>,
    /// Side by side, the layers the view of the map compared draws instead of the Viewer's (none: the Viewer's).
    pub layers: Option<Vec<Layer>>,
}

/// The most views side by side: the map shown, the one compared and two more.
pub const MOST_VIEWS: usize = 4;

/// A map more side by side (see [`Compare::more`]): which (none: not chosen yet), and its view.
#[derive(Default)]
pub struct Beside {
    pub with: Option<CompareWith>,
    /// The band of the output when it has several (none: the first).
    pub band: Option<usize>,
    pub view: crate::map_view::MapView,
    /// The layers this view draws instead of the Viewer's (none: the Viewer's).
    pub layers: Option<Vec<Layer>>,
}

impl Beside {
    pub fn new(with: CompareWith) -> Beside {
        Beside { with: Some(with), band: None, view: Default::default(), layers: None }
    }
}

/// How two maps are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum How {
    #[default]
    Curtain,
    SideBySide,
    Difference,
}

/// A difference made, or why it could not be; as it comes from the thread making it.
pub type DifferenceMade = Result<Arc<crate::difference::Made>, String>;
type Making = Result<crate::difference::Made, String>;

/// The difference of the maps compared, made in a thread: of which maps (their sources, and the names of their
/// classes when of classes) and those maps, the one made or why not, the one being made, the cell last picked on
/// it.
#[derive(Default)]
pub struct Difference {
    of: Option<(SourceKey, SourceKey, Option<u64>)>,
    held: Option<(Source, Source)>,
    pub made: Option<Result<Arc<crate::difference::Made>, String>>,
    making: Option<Receiver<Result<crate::difference::Made, String>>>,
    picked: Option<(usize, usize)>,
    /// Of maps of classes, a transition (from, to) singled out on the map (a cell of the matrix clicked); the
    /// difference with only it, of which transition, made in a thread.
    pub focus: Option<(i64, i64)>,
    pub focused: Option<((i64, i64), DifferenceMade)>,
    focusing: Option<((i64, i64), Receiver<Making>)>,
    classes: Option<(crate::difference::Names, crate::difference::Names)>,
    /// The window of the matrix of the transitions.
    pub matrix: crate::transition_view::State,
}

impl Difference {
    /// The difference of `b` from `a` (of classes, by these names): the one made, else made in a thread (the view
    /// drawn again when it comes).
    fn want(
        &mut self,
        ctx: &egui::Context,
        a: &Source,
        b: &Source,
        classes: Option<(crate::difference::Names, crate::difference::Names)>,
    ) {
        let names = classes.as_ref().map(|c| {
            use std::hash::{Hash, Hasher};
            let mut h = std::hash::DefaultHasher::new();
            c.hash(&mut h);
            h.finish()
        });
        let of = (a.key(), b.key(), names);
        if self.of != Some(of) {
            self.of = Some(of);
            // (the maps held, so that their keys are no other's while the difference is theirs)
            self.held = Some((a.clone(), b.clone()));
            self.made = None;
            (self.focus, self.focused, self.focusing) = (None, None, None);
            self.classes = classes.clone();
            let (tx, rx) = channel();
            let (a, b, ctx) = (a.clone(), b.clone(), ctx.clone());
            let _ = std::thread::Builder::new().name("terraflux-difference".into()).spawn(move || {
                let made = crate::difference::make(&a, &b, classes.as_ref().map(|(x, y)| (x, y)));
                let _ = tx.send(made);
                ctx.request_repaint();
            });
            self.making = Some(rx);
        }
        if let Some(made) = self.making.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.made = Some(made.map(Arc::new));
            self.making = None;
        }
        // the transition singled out: the difference with only it, made in a thread when another is asked for
        match (self.focus, &self.classes) {
            (Some(f), Some(names)) => {
                let made = self.focused.as_ref().is_some_and(|(g, _)| *g == f);
                let making = self.focusing.as_ref().is_some_and(|(g, _)| *g == f);
                if !made && !making {
                    let (tx, rx) = channel();
                    let (a, b, ctx, names) = (a.clone(), b.clone(), ctx.clone(), names.clone());
                    let _ = std::thread::Builder::new().name("terraflux-transition".into()).spawn(move || {
                        let _ = tx.send(crate::difference::focused(&a, &b, (&names.0, &names.1), f));
                        ctx.request_repaint();
                    });
                    self.focusing = Some((f, rx));
                }
                if let Some((g, rx)) = &self.focusing
                    && let Ok(made) = rx.try_recv()
                {
                    self.focused = Some((*g, made.map(Arc::new)));
                    self.focusing = None;
                }
            }
            _ => (self.focused, self.focusing) = (None, None),
        }
    }

    /// The difference to draw: the one with the transition singled out once made, else the whole one.
    pub fn shown(&self) -> Option<&Result<Arc<crate::difference::Made>, String>> {
        match (&self.focus, &self.focused) {
            (Some(f), Some((g, made))) if f == g => Some(made),
            _ => self.made.as_ref(),
        }
    }
}

/// The map compared: another output of the run (node, port), or another layer of the one shown (of a stack, of
/// the steps of a loop, of rasters on disk).
#[derive(Debug, Clone, PartialEq)]
pub enum CompareWith {
    Output(String, String),
    Layer(usize),
}

/// How an output is named in the viewer: a raster read by its node's name, else `node.port`.
pub(crate) fn output_name(node: &str, port: &str) -> String {
    if port == "raster" { node.to_string() } else { format!("{node}.{port}") }
}

/// Two views side by side following each other: the one that moved since the last frame (`before`) moves the
/// other, through the place of the right one's grid on the left one's; the pointer over one marked in the other.
pub fn follow(
    left: &mut crate::map_view::MapView,
    right: &mut crate::map_view::MapView,
    place: impl Into<Link>,
    before: [(f32, Vec2); 2],
) {
    follow_all(&mut [left, right], &[SAME_PLACE.into(), place.into()], &before);
}

/// A grid on itself.
const SAME_PLACE: crate::map_view::Place = crate::map_view::Place { offset: Vec2::ZERO, scale: Vec2::splat(1.0) };

/// Views following each other (side by side, up to four): the first one that moved since the last frame
/// (`before`) moves the others, unless the first view moved (it leads then); each view's grid put on the first
/// one's by its link (`places`, the first's on itself): a place when the grids are of one coordinate system, else
/// the cells carried through the systems' transformation (the centre, and the scale from a cell's displacement).
/// The pointer over one marked in the others.
pub fn follow_all(
    views: &mut [&mut crate::map_view::MapView],
    places: &[crate::reproject::Link],
    before: &[(f32, Vec2)],
) {
    let n = views.len().min(places.len()).min(before.len());
    if n == 0 {
        return;
    }
    let finite = |c: Vec2| c.x.is_finite() && c.y.is_finite();
    let moved = |i: usize, v: &crate::map_view::MapView| v.camera() != before[i];
    let lead = if moved(0, views[0]) { 0 } else { (1..n).find(|&i| moved(i, views[i])).unwrap_or(0) };
    // the leader's camera on the first view's grid, then on each one's
    let (zoom, own) = views[lead].camera();
    let center = places[lead].to_base(own);
    if finite(center) {
        let zoom = zoom / places[lead].scale_at(own);
        for i in (0..n).filter(|&i| i != lead) {
            let at = places[i].to_own(center);
            if finite(at) {
                views[i].set_camera(zoom * places[i].scale_at(at), at);
            }
        }
    }
    // (the pointer, on the first view's grid: from the view it is over)
    let pointers: Vec<Option<Vec2>> =
        (0..n).map(|i| views[i].pointer().map(|c| places[i].to_base(c)).filter(|c| finite(*c))).collect();
    for i in 0..n {
        let other = (0..n).filter(|&j| j != i).find_map(|j| pointers[j]);
        views[i].ghost = other.map(|c| places[i].to_own(c)).filter(|c| finite(*c));
    }
}

/// A layer a plot stacks: a map (its reference and opacity) or vector features.
#[derive(Debug, Clone, PartialEq)]
pub enum PlotLayer {
    Map(String, String, f32),
    Features(String, String),
}

/// The layers of a plot, the lowest first: those of the plots down its `under` chain, then its own map and
/// features. An `under` fed by another node than a plot is a map at the bottom.
pub fn plot_stack(m: &terraflux_graph::Model, id: &str) -> Vec<PlotLayer> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    stack_of(m, id, &mut out, &mut seen);
    out
}

fn stack_of(m: &terraflux_graph::Model, id: &str, out: &mut Vec<PlotLayer>, seen: &mut Vec<String>) {
    if seen.iter().any(|s| s == id) {
        return;
    }
    seen.push(id.to_string());
    let Some(n) = m.nodes.iter().find(|n| n.id == id && n.op == "view.plot") else { return };
    let port_of = |name: &str| match n.inputs.get(name) {
        Some(terraflux_graph::Source::Ref(r)) => match terraflux_graph::Ref::parse(r) {
            Ok(terraflux_graph::Ref::Port { node, port }) => Some((node, port)),
            _ => None,
        },
        _ => None,
    };
    if let Some((node, port)) = port_of("under") {
        if m.nodes.iter().any(|x| x.id == node && x.op == "view.plot") {
            stack_of(m, &node, out, seen);
        } else {
            out.push(PlotLayer::Map(node, port, 1.0));
        }
    }
    let opacity = n.params.get("opacity").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
    if let Some((node, port)) = port_of("value") {
        out.push(PlotLayer::Map(node, port, opacity));
    }
    if let Some((node, port)) = port_of("features") {
        out.push(PlotLayer::Features(node, port));
    }
}

/// The first map of a value as a source (a stack's first layer, rasters' chosen one).
/// The maps of a value to show one of (a stack's, a series', rasters on disk) and their names (none for one map).
pub(crate) fn maps_of(value: &Value) -> (Vec<Source>, Vec<String>) {
    match value {
        Value::Map(m) => (vec![Source::from(m)], vec![]),
        Value::Stack(st) => (
            st.layers.iter().map(|l| Source::Map(Map { grid: st.grid.clone(), data: l.clone() })).collect(),
            by_year(st.keys.iter().map(|k| k.to_string()).collect()),
        ),
        Value::Series(items) if items.iter().all(|v| matches!(v, Value::Map(_))) && !items.is_empty() => (
            items.iter().filter_map(|v| if let Value::Map(m) = v { Some(Source::from(m)) } else { None }).collect(),
            (1..=items.len()).map(|k| format!("step {k}")).collect(),
        ),
        Value::Raster(r) => (
            (0..r.layers.len()).map(|l| Source::Rasters(r.clone(), l)).collect(),
            by_year(r.layers.iter().map(|l| l.name.clone()).collect()),
        ),
        // (the fill of objects: by class when they have classes, else nothing; the Viewer draws it by their style)
        Value::Objects(o) => (vec![Source::from(&objects_fill(o, None).map)], vec![]),
        _ => (vec![], vec![]),
    }
}

/// The fill of objects as the Viewer draws it, in the way their layer's style says (none: by class when they have
/// classes, else not at all).
pub(crate) fn objects_fill(
    o: &Arc<terraflux_ops::objects::Objects>,
    style: Option<&crate::vector_tiles::Style>,
) -> Arc<crate::objects_view::Filled> {
    let how = match style {
        Some(s) => crate::objects_view::fill_of(s, o),
        None => crate::objects_view::fill_of(&Default::default(), o),
    };
    crate::objects_view::fill(o, how)
}

/// The names of a stack's maps shown as their years (`landuse_1997`, `landuse_2011`: `1997`, `2011`) when each has
/// one, a different one, and the rest of their names is the same; else as they are.
pub(crate) fn by_year(names: Vec<String>) -> Vec<String> {
    let years: Option<Vec<(i64, String)>> = names
        .iter()
        .map(|n| {
            let y = crate::advice::year_in(n)?;
            Some((y, n.replacen(&y.to_string(), "", 1)))
        })
        .collect();
    let Some(years) = years else { return names };
    let distinct: std::collections::HashSet<i64> = years.iter().map(|(y, _)| *y).collect();
    if names.len() < 2 || distinct.len() < names.len() || years.iter().any(|(_, rest)| *rest != years[0].1) {
        return names;
    }
    years.into_iter().map(|(y, _)| y.to_string()).collect()
}

/// Where a layer is on the map shown (a grid): the box of its cells (`[x0, y0, x1, y1]`); none when it is not
/// placed on it (its coordinate system is unknown or cannot be carried to the map's) or has nothing.
fn layer_cells(s: &Session, l: &Layer, shown: &terraflux_raster::Grid) -> Option<[f32; 4]> {
    let cells_of = |g: &terraflux_raster::Grid| {
        match Link::between(g, shown)? {
            Link::Place(p) => {
                let end = p.offset + egui::Vec2::new(g.width as f32 * p.scale.x, g.height as f32 * p.scale.y);
                Some([p.offset.x.min(end.x), p.offset.y.min(end.y), p.offset.x.max(end.x), p.offset.y.max(end.y)])
            }
            // (another coordinate system: the layer's edges carried to the cells of the map shown)
            Link::Warp(re) => re.box_on_view([0.0, 0.0, g.width as f64, g.height as f64]),
        }
    };
    // (a difference: of the cells of its own map)
    if l.minus.is_some() {
        return cells_of(made_of(s, l)?.source.grid());
    }
    match s.value_of(&l.node, &l.port)? {
        Value::Vector(v) => {
            let b = crate::vector_tiles::prepare(&v, shown).ok()?.bounds?;
            Some([b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32])
        }
        v => cells_of(layer_source(&v, l.band)?.grid()),
    }
}

/// The map a layer shows of a value: its band (the last when there are fewer), else the first.
pub(crate) fn layer_source(v: &Value, band: Option<usize>) -> Option<Source> {
    match band {
        Some(b) => {
            let mut maps = maps_of(v).0;
            if maps.is_empty() { first_source(v) } else { Some(maps.swap_remove(b.min(maps.len() - 1))) }
        }
        None => first_source(v),
    }
}

pub fn first_source(v: &Value) -> Option<Source> {
    match v {
        Value::Map(m) => Some(Source::from(m)),
        Value::Stack(st) => st.layers.first().map(|l| Source::Map(Map { grid: st.grid.clone(), data: l.clone() })),
        Value::Raster(r) => Some(Source::Rasters(r.clone(), r.chosen)),
        Value::Series(items) => items.iter().find_map(first_source),
        Value::Objects(o) => Some(Source::from(&objects_fill(o, None).map)),
        _ => None,
    }
}

/// The map outputs of a session's run but one: (node, port), in the model's order.
fn map_values(s: &Session, r: &Registry, except: (&str, &str)) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for n in &s.model.nodes {
        for (p, ty) in crate::editor::output_ports(n, r) {
            if (n.id.as_str(), p.as_str()) == except || !matches!(ty, Type::Map | Type::Raster | Type::Stack) {
                continue;
            }
            if s.value_of(&n.id, &p).as_ref().and_then(first_source).is_some() {
                out.push((n.id.clone(), p));
            }
        }
    }
    out
}

/// The objects outputs of a session's run: (node, port), in the model's order.
pub fn objects_values(s: &Session, r: &Registry) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for n in &s.model.nodes {
        for (p, ty) in crate::editor::output_ports(n, r) {
            if ty == Type::Objects && matches!(s.value_of(&n.id, &p), Some(Value::Objects(_))) {
                out.push((n.id.clone(), p));
            }
        }
    }
    out
}

/// The vector values of a session's run: (node, port, features), in the model's order.
pub fn vector_values(
    s: &Session,
    r: &Registry,
) -> Vec<(String, String, std::sync::Arc<terraflux_raster::vector::Vector>)> {
    let mut out = Vec::new();
    for n in &s.model.nodes {
        let Some(op) = r.get(&n.op) else { continue };
        for p in op.signature().outputs.iter().filter(|p| p.ty == terraflux_graph::Type::Vector) {
            if let Some(Value::Vector(v)) = s.value_of(&n.id, &p.name) {
                out.push((n.id.clone(), p.name.clone(), v));
            }
        }
    }
    out
}

/// Where to save an output: a GeoTIFF for maps, a GeoPackage for vectors, else what the value is written as (CSV,
/// JSON).
fn save_dialog(node: &str, maps: bool, vector: bool) -> Option<PathBuf> {
    let d = rfd::FileDialog::new().set_title("Save");
    let d = if vector {
        d.add_filter("GeoPackage", &["gpkg"])
            .add_filter("GeoJSON", &["geojson"])
            .add_filter("Shapefile", &["shp"])
            .set_file_name(format!("{node}.gpkg"))
    } else if maps {
        d.add_filter("GeoTIFF", &["tif"]).set_file_name(format!("{node}.tif"))
    } else {
        d.add_filter("Table or value", &["csv", "json"]).set_file_name(node)
    };
    d.save_file()
}

/// A `raster.write` of a node's output in the model (beside the node), writing to `path` at every run.
pub fn add_write(s: &mut Session, r: &Registry, node: &str, port: &str, path: &Path) -> Result<String, String> {
    let from = s.source.nodes.iter().find(|n| n.id == node);
    let at = from.and_then(|n| n.pos).unwrap_or([0.0, 0.0]);
    let width = from.map_or(crate::editor_view::WIDTH, |n| crate::editor_view::node_width(n, r));
    let pos = [at[0] + width + 70.0, at[1] + 140.0];
    let id = crate::editor::add_node(&mut s.source, r, &[], "raster.write", pos)?;
    crate::editor::set_param(&mut s.source, &[], &id, "path", &path.to_string_lossy())?;
    crate::editor::connect(&mut s.source, r, &[], &format!("{node}.{port}"), &id, "value")?;
    s.edited();
    Ok(id)
}

/// What a node's output is: a map (with its legend), the maps of a stack or of a loop's steps one at a time, a
/// table, or a value; with a header to show its other outputs. `salt` tells apart the panes that show outputs.
/// Features drawn on the map shown (a study area, plots, a transect): the kind drawn, what to do, and the
/// features written beside the model (`drawn/<name>.gpkg`) and read into it by a `vector.read` node, then drawn
/// over the map.
/// The attributes of the features drawn, typed: a column each (its name above), a row per feature (its id).
fn attributes(ui: &mut Ui, d: &mut crate::draw::Sketch, salt: &str) {
    let n = d.features.len();
    d.values.resize(n, Vec::new());
    for row in &mut d.values {
        row.resize(d.columns.len(), String::new());
    }
    let mut drop = None;
    egui::CollapsingHeader::new(format!("Attributes ({})", d.columns.len()))
        .id_salt(("drawn attributes", salt))
        .default_open(true)
        .show(ui, |ui| {
            if !d.columns.is_empty() {
                egui::ScrollArea::both().max_height(180.0).id_salt(("drawn table", salt)).show(ui, |ui| {
                    egui::Grid::new(("drawn grid", salt)).spacing([4.0, 2.0]).striped(true).show(ui, |ui| {
                        ui.label(RichText::new("id").weak());
                        for (k, c) in d.columns.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(c).hint_text("name").desired_width(70.0));
                                if ui.small_button("×").on_hover_text("this attribute taken away").clicked() {
                                    drop = Some(k);
                                }
                            });
                        }
                        ui.end_row();
                        for (f, row) in d.values.iter_mut().enumerate() {
                            ui.label(RichText::new(format!("{}", f + 1)).weak());
                            for v in row.iter_mut() {
                                ui.add(egui::TextEdit::singleline(v).desired_width(88.0));
                            }
                            ui.end_row();
                        }
                    });
                });
            }
            if ui
                .small_button("+ an attribute")
                .on_hover_text("a column typed for each feature: numbers when every value is one, else texts")
                .clicked()
            {
                let names = ["name", "class", "value"];
                let next = names.iter().find(|m| !d.columns.iter().any(|c| c == *m)).copied().unwrap_or("");
                d.columns.push(next.to_string());
                for row in &mut d.values {
                    row.push(String::new());
                }
            }
        });
    if let Some(k) = drop {
        d.columns.remove(k);
        for row in &mut d.values {
            row.remove(k);
        }
    }
}

fn draw_section(
    ui: &mut Ui,
    s: &mut Session,
    r: &Registry,
    sh: &mut Shown,
    grid: &terraflux_raster::Grid,
    objects: Option<&(String, String)>,
    salt: &str,
) {
    use crate::draw::{Kind, Sketch};
    theme::section(ui, "Draw on the map");
    ui.horizontal_wrapped(|ui| {
        for kind in Kind::ALL {
            let on = sh.view.drawing.as_ref().is_some_and(|d| d.kind == kind);
            // (a layer is of one kind of geometry: another kind once some are drawn, after Add or Clear)
            let free = sh.view.drawing.as_ref().is_none_or(|d| d.features.is_empty() && d.current.is_empty());
            if ui.add_enabled(on || free, egui::Button::selectable(on, kind.name())).clicked() && !on {
                sh.view.drawing = Some(Sketch::new(kind));
            }
        }
    });
    let Some(d) = &mut sh.view.drawing else {
        ui.label(
            RichText::new("a study area, plots, a transect: drawn on the map, kept in the model").weak().size(11.0),
        );
        return;
    };
    ui.label(RichText::new(d.kind.how()).weak().size(11.0));
    ui.label(RichText::new("Backspace takes back a vertex, Escape the feature being drawn").weak().size(11.0));
    let n = d.features.len();
    let mut stop = false;
    ui.horizontal(|ui| {
        ui.label(format!("{n} drawn"));
        if ui.small_button("Undo").clicked() {
            d.undo();
        }
        if ui.small_button("Clear").clicked() {
            *d = Sketch::new(d.kind);
        }
        if ui.small_button("Stop").on_hover_text("stop drawing; what is drawn is lost").clicked() {
            stop = true;
        }
    });
    if stop {
        sh.view.drawing = None;
    }
    let Some(d) = &mut sh.view.drawing else { return };
    if n > 0 {
        ui.label(
            RichText::new("drag a vertex to move it, the dot amid an edge to add one; a right click takes one away")
                .weak()
                .size(11.0),
        );
        attributes(ui, d, salt);
    }
    let Some(d) = &sh.view.drawing else { return };
    let id = egui::Id::new(("drawn name", salt));
    let mut name = ui.data(|m| m.get_temp::<String>(id)).unwrap_or_else(|| "study_area".into());
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.add(egui::TextEdit::singleline(&mut name).desired_width(140.0));
    });
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    ui.data_mut(|m| m.insert_temp(id, name.clone()));
    let area = matches!(d.kind, Kind::Polygon | Kind::Rectangle);
    let (add, fetch, reference) = ui
        .horizontal(|ui| {
            let add = ui
                .add_enabled(n > 0 && !name.is_empty(), egui::Button::new("Add to the model"))
                .on_hover_text("written as a GeoPackage beside the model (drawn/), read by a vector.read node");
            // (the objects shown measured against what is drawn: a polygon is a reference object)
            let reference = area
                && objects.is_some()
                && ui
                    .add_enabled(n > 0 && !name.is_empty(), egui::Button::new("Add as reference objects"))
                    .on_hover_text(
                        "the polygons are the reference of the objects shown: a segment.evaluate measures them against it \
                         (one step of undo)",
                    )
                    .clicked();
            let fetch = area
                && ui
                    .add_enabled(n > 0 && !name.is_empty(), egui::Button::new("Add, and data for it..."))
                    .on_hover_text(
                        "added, then the data catalog opened to download data cut to it (no data outside the area)",
                    )
                    .clicked();
            (add.clicked(), fetch, reference)
        })
        .inner;
    if !add && !fetch && !reference {
        return;
    }
    // beside the model (a name not taken), or where asked when it is not saved yet
    let path = match s.path.as_ref().and_then(|p| p.parent()) {
        Some(dir) => {
            let mut p = dir.join("drawn").join(format!("{name}.gpkg"));
            let mut k = 2;
            while p.exists() {
                p = dir.join("drawn").join(format!("{name}_{k}.gpkg"));
                k += 1;
            }
            Some(p)
        }
        None => rfd::FileDialog::new()
            .set_title("Save the features drawn")
            .add_filter("GeoPackage", &["gpkg"])
            .set_file_name(format!("{name}.gpkg"))
            .save_file(),
    };
    let Some(path) = path else { return };
    let result = crate::draw::write(d, grid, &path).and_then(|()| match (reference, objects) {
        (true, Some(key)) => crate::reference_link::add(s, r, key, &path),
        _ => add_file(s, r, &path, None),
    });
    match result {
        Ok(node) => {
            s.notice = Some((
                format!(
                    "{n} {} drawn: {} (node {node})",
                    if n == 1 { d.kind.name().trim_end_matches('s') } else { d.kind.name() },
                    path.display()
                ),
                std::time::Instant::now(),
            ));
            // drawn over the map once it is read
            pin(&mut sh.layers, &node, "vector");
            sh.view.drawing = None;
            if fetch {
                // the catalog, its data cut to the area and on a grid spanning it
                let c = &mut s.catalog;
                (c.open, c.seen, c.said, c.to_grid) = (true, true, None, true);
                c.choices.area = Some(format!("{node}.vector"));
                (c.choices.like, c.choices.on_area) = (None, true);
            }
        }
        Err(e) => s.notice = Some((format!("not added: {e}"), std::time::Instant::now())),
    }
}

pub fn output(ui: &mut Ui, s: &mut Session, r: &Registry, sh: &mut Shown, salt: &str) -> Option<Hover> {
    let (node, port) = (sh.node.clone(), sh.port.clone());
    // (the objects drawn over the map are set again at every frame that shows it)
    sh.view.objects.clear();
    // a node of a group's body: named by its place in the group, its own outputs to choose from (the group's
    // `inner.node.port`)
    let inner = inner_of(s, &node, &port);
    // a node of the body of a loop, at any depth (in a group, in another loop): the step shown can be chosen, in
    // each loop on the way (its times, when written)
    let loops: Vec<(String, String, Option<usize>)> = inner.as_ref().map_or_else(Vec::new, |_| {
        let ids: Vec<&str> = std::iter::once(node.as_str()).chain(port.split('.')).collect();
        s.loops_of(&node, &port)
            .into_iter()
            .filter_map(|(place, i)| {
                let ids: Vec<String> = ids[..=i].iter().map(|x| x.to_string()).collect();
                let n = s.source.scope(&ids[..i])?.iter().find(|n| n.id == ids[i])?;
                let times = match n.inputs.get("times") {
                    Some(terraflux_graph::Source::Literal(v)) => v.as_u64().map(|t| t as usize),
                    _ => None,
                };
                Some((place, n.op.clone(), times))
            })
            .collect()
    });
    let (title, op, ports): (String, String, Vec<(String, String)>) = match &inner {
        Some((n, place)) => (
            {
                // in a loop's body: what its last step gave
                let path: Vec<String> =
                    std::iter::once(node.clone()).chain(place.split('.').map(String::from)).collect();
                // (each loop with a step chosen, outermost first; none chosen: the last)
                let chosen: Vec<String> = loops
                    .iter()
                    .filter_map(|(place, op, _)| {
                        let k = s.loop_step.get(place)?;
                        Some(format!("{} {k}", if op == "control.each" { "element" } else { "step" }))
                    })
                    .collect();
                let when = match (crate::trace::loop_on(&s.source, &path[..path.len() - 1]), chosen.is_empty()) {
                    (Some(_), false) => format!(" ({})", chosen.join(", ")),
                    (Some("control.each"), _) => " (the last element)".into(),
                    (Some(_), _) => " (the last step)".into(),
                    (None, _) => String::new(),
                };
                format!("{node}/{}{when}", place.replace('.', "/"))
            },
            n.op.clone(),
            crate::editor::output_ports(n, r).into_iter().map(|(p, _)| (format!("{place}.{p}"), p)).collect(),
        ),
        None => (
            node.clone(),
            s.model.nodes.iter().find(|n| n.id == node).map(|n| n.op.clone()).unwrap_or_default(),
            s.source
                .nodes
                .iter()
                .find(|n| n.id == node)
                .map(|n| crate::editor::output_ports(n, r))
                .unwrap_or_default()
                .into_iter()
                .map(|(p, _)| (p.clone(), p))
                .collect(),
        ),
    };
    let value = s.value_of(&node, &port);
    // the header: the node, its outputs, how it did; its buttons on a row of their own (wrapped) when the Viewer is
    // too narrow for one row (by the width they needed in one row last time), never over the panes beside it
    let need_id = egui::Id::new(("viewer header width", salt));
    let need: f32 = ui.data(|d| d.get_temp(need_id)).unwrap_or(0.0);
    egui::Frame::new().fill(theme::bar()).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
        let two_rows = need > ui.available_width();
        let outer = if two_rows {
            egui::Layout::top_down(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Center)
        };
        // (a row high, as `horizontal` is: grown by what is in it)
        let row = |ui: &Ui| egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(row(ui), outer, |ui| {
            let left = ui.allocate_ui_with_layout(row(ui), egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(two_rows), |ui| {
            ui.label(RichText::new(&title).strong());
            ui.label(RichText::new(&op).monospace().weak());
            for (place, lop, times) in &loops {
                step_chooser(ui, s, place, lop, *times, loops.len() > 1);
            }
            // the node's outputs to choose from, when it has several
            if ports.len() > 1 {
                ui.separator();
                for (p, label) in &ports {
                    if ui.selectable_label(*p == port, label).clicked() {
                        sh.port = p.clone();
                        sh.band = 0;
                        sh.chosen = false;
                    }
                }
            }
            });
            let buttons = ui.allocate_ui_with_layout(row(ui), egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(two_rows), |ui| {
                // the Viewer out of the dock into a window of its own (for another screen), and back
                if salt == "viewer" {
                    let (label, tip) = if s.viewer_out {
                        ("Back into the window", "the Viewer back into the dock, where it was")
                    } else {
                        ("Pop out", "the Viewer in a window of its own, to take to another screen")
                    };
                    if ui.button(label).on_hover_text(tip).clicked() {
                        s.viewer_toggle = true;
                    }
                }
                // what the rasters or features are (their coordinate system, cells, extent...)
                let has = value.as_ref().is_some_and(|v| !crate::metadata::facts(v).is_empty());
                let id = egui::Id::new(("metadata open", salt, &node, &port));
                let mut open: bool = ui.data(|d| d.get_temp(id)).unwrap_or(false);
                if ui
                    .add_enabled(has, egui::Button::new("Metadata").selected(open))
                    .on_hover_text("the coordinate system, the cells, the extent, the bands...")
                    .clicked()
                {
                    open = !open;
                }
                if open && let Some(v) = &value {
                    crate::metadata::window(ui.ctx(), &format!("{node}.{port}"), &crate::metadata::facts(v), &mut open);
                }
                ui.data_mut(|d| d.insert_temp(id, open));
                // the panel of the layers at the map's left, hidden or shown
                let id = egui::Id::new(("layers open", salt));
                let mut layers: bool = ui.data(|d| d.get_temp(id)).unwrap_or(true);
                let drawn = matches!(
                    &value,
                    Some(Value::Map(_) | Value::Stack(_) | Value::Raster(_) | Value::Vector(_) | Value::Objects(_))
                )
                        || matches!(&value, Some(Value::Series(v)) if v.iter().all(|x| matches!(x, Value::Map(_))));
                if drawn
                    && ui
                        .add(egui::Button::new("Layers").selected(layers))
                        .on_hover_text("the layers drawn with this map, at its left: hidden or shown")
                        .clicked()
                {
                    layers = !layers;
                    ui.data_mut(|d| d.insert_temp(id, layers));
                }
                if drawn
                    && ui
                        .add_enabled(
                            sh.view.drawing.is_none(),
                            egui::Button::new("Measure").selected(sh.view.measuring.is_some()),
                        )
                        .on_hover_text("lengths, area and perimeter of a line clicked on the map (M)")
                        .clicked()
                {
                    sh.view.set_measuring(sh.view.measuring.is_none());
                    // (views side by side stop with it)
                    sh.view.measure_stopped = sh.view.measuring.is_none();
                }
                // a layer from the web: the dialog of the layers panel's *A URL...* (shown in the Viewer's own window too)
                if drawn
                    && ui
                        .add_enabled(s.url_layer.is_none(), egui::Button::new("A URL..."))
                        .on_hover_text(crate::remote::URL_HELP)
                        .clicked()
                {
                    s.url_layer = Some(crate::remote::Dialog::default());
                }
                // finding one's way: a place by its coordinates; back and forward along the views (the arrows left
                // of it, back first)
                if drawn {
                    let c = crate::commands::cmd();
                    if ui
                        .add(egui::Button::new("Go to...").selected(sh.view.goto.is_some()))
                        .on_hover_text(format!(
                            "a coordinate (degrees, or the map's units) found on the map and marked ({c}G over the map)"
                        ))
                        .clicked()
                    {
                        sh.view.toggle_goto();
                    }
                    if ui
                        .add_enabled(sh.view.can_forward(), egui::Button::new("›").small())
                        .on_hover_text("the view after (alt+right, the mouse's forward button)")
                        .clicked()
                    {
                        sh.view.forward();
                    }
                    if ui
                        .add_enabled(sh.view.can_back(), egui::Button::new("‹").small())
                        .on_hover_text("the view before (alt+left, the mouse's back button)")
                        .clicked()
                    {
                        sh.view.back();
                    }
                    // the views kept by name in the model, to go back to (1 to 9 over the map)
                    let mut asks = Vec::new();
                    let can_save = sh.view.view_extent().is_some();
                    let at = crate::places::menu_button(ui, &s.source, true, can_save, &mut asks);
                    at.on_hover_text(format!(
                        "views of the map kept by name in the model; {c}1 to {c}9 over the map keep the view in a slot, 1 to 9 go to it"
                    ));
                    for a in asks {
                        crate::places::map_ask(s, &mut sh.view, &mut sh.layers, a);
                    }
                }
                plots_menu(ui, s, sh, inner.is_none(), salt);
                // what is shown, saved: a file only, or a file and a node that writes it at every run
                let maps = matches!(&value, Some(Value::Map(_) | Value::Stack(_) | Value::Raster(_)))
                    || matches!(&value, Some(Value::Series(v)) if v.iter().all(|x| matches!(x, Value::Map(_))));
                let can = value.as_ref().is_some_and(|v| !matches!(v, Value::Rng(_) | Value::NumpyRng(_)));
                ui.add_enabled_ui(can, |ui| {
                    ui.menu_button("Save output", |ui| {
                        if ui.button("As a file...").clicked() {
                            if let Some(p) = save_dialog(&node, maps, matches!(&value, Some(Value::Vector(_)))) {
                                s.save_output(&node, &port, &p);
                            }
                            ui.close();
                        }
                        // (a node of a group's body is not read from outside it: no write node)
                        if maps
                            && inner.is_none()
                            && ui
                                .button("As a file, and a write node in the model...")
                                .on_hover_text("the model writes it again at every run")
                                .clicked()
                        {
                            if let Some(p) = save_dialog(&node, maps, matches!(&value, Some(Value::Vector(_)))) {
                                s.save_output(&node, &port, &p);
                                if let Err(e) = add_write(s, r, &node, &port, &p) {
                                    s.editor.message = Some(e);
                                }
                            }
                            ui.close();
                        }
                        // the window of the export to QGIS, this output chosen (with the others chosen there)
                        if inner.is_none()
                            && value.as_ref().is_some_and(crate::qgis::exportable)
                            && ui
                                .button("In a QGIS project...")
                                .on_hover_text("in its colours, with the run's other maps if you like")
                                .clicked()
                        {
                            s.qgis.open = true;
                            if s.qgis.chosen.is_none() {
                                s.qgis.chosen = Some(Default::default());
                            }
                            if let Some(c) = &mut s.qgis.chosen {
                                c.insert((node.clone(), port.clone()));
                            }
                            ui.close();
                        }
                    });
                });
                // the cell clicked: why it has its value
                if let (Some((row, col)), Some(grid)) = (sh.view.picked, value.as_ref().and_then(crate::trace::grid_of))
                    && ui
                        .button("Trace this cell")
                        .on_hover_text(format!(
                            "why the cell at row {row}, column {col} has its value: the chain of values that made it"
                        ))
                        .clicked()
                {
                    s.trace_asked =
                        Some((node.clone(), port.clone(), grid, (row, col), crate::trace_view::Explain::Here));
                }
                // asked for from the map's menu (a right click on a cell)
                if let Some(explain) = sh.view.trace_request.take()
                    && let (Some(cell), Some(grid)) = (sh.view.picked, value.as_ref().and_then(crate::trace::grid_of))
                {
                    s.trace_asked = Some((node.clone(), port.clone(), grid, cell, explain));
                }
                // the other cell of a comparison of traces: the click after the Trace pane asked for it, or the
                // map's menu; the two cells compared marked, A and B
                let grid = value.as_ref().and_then(crate::trace::grid_of);
                let chosen = s.trace_choosing.is_some_and(|base| sh.view.clicks > base);
                if (chosen || std::mem::take(&mut sh.view.compare_request))
                    && let (Some(cell), Some(grid)) = (sh.view.picked, grid.clone())
                {
                    s.trace_choosing = None;
                    s.trace_compare_asked =
                        Some((node.clone(), port.clone(), grid, cell, crate::trace_view::Explain::Here));
                }
                sh.view.compare_offer = !s.trace_marks.is_empty();
                sh.view.marks = match (&grid, s.trace_marks.as_slice()) {
                    (Some(g), [a, b]) => [(a, crate::theme::accent(), "A"), (b, crate::theme::second(), "B")]
                        .into_iter()
                        .filter_map(|(&(x, y), colour, letter)| Some((crate::trace::cell_of(g, x, y)?, colour, letter)))
                        .collect(),
                    _ => Vec::new(),
                };
                let before_status = ui.min_rect().width();
                ui.separator();
                let weak = ui.visuals().weak_text_color();
                match s.status.get(&node) {
                    Some(NodeStatus::Running) => {
                        ui.label(RichText::new("running").color(theme::accent()));
                        ui.spinner();
                    }
                    Some(NodeStatus::Done { cached: true }) => {
                        ui.label(RichText::new("nothing changed: from the cache").color(weak));
                    }
                    Some(NodeStatus::Done { cached: false }) => {
                        ui.label(RichText::new("run").color(weak));
                    }
                    Some(NodeStatus::Failed) => {
                        ui.label(RichText::new("failed").color(ui.visuals().error_fg_color));
                    }
                    // (never in the session's statuses: told by the canvas)
                    Some(NodeStatus::Outdated) => {}
                    None if value.is_some() && s.is_outdated(&[], &node) => {
                        ui.label(RichText::new("out of date").color(ui.visuals().warn_fg_color)).on_hover_text(
                            "An edit upstream changed what this node computes: run to update it (this output is the \
                             one it gave before).",
                        );
                    }
                    None if value.is_some() => {
                        ui.label(RichText::new("from an earlier run").color(weak));
                    }
                    None => {}
                }
                // (the width without the status, which changes as the node runs and is done: running, then the
                // cache's note, then "run"; the choice of one row or two must not change with it, or the map jumps
                // by a row when a run ends)
                let font = egui::TextStyle::Body.resolve(ui.style());
                let widest = ["nothing changed: from the cache", "from an earlier run"]
                    .iter()
                    .map(|t| ui.painter().layout_no_wrap(t.to_string(), font.clone(), weak).size().x)
                    .fold(0.0, f32::max);
                let room = widest + ui.spacing().item_spacing.x * 2.0 + 6.0;
                before_status + room
            });
            // (measured in one row only: the width the two parts take side by side)
            if !two_rows {
                let need = left.response.rect.width() + ui.spacing().item_spacing.x + buttons.inner;
                ui.data_mut(|d| d.insert_temp(need_id, need));
            }
        });
    });
    let Some(value) = value else {
        ui.centered_and_justified(|ui| {
            let text = match (&s.error, s.status.get(&node)) {
                (Some(e), Some(NodeStatus::Failed)) => RichText::new(e).color(ui.visuals().error_fg_color),
                _ if s.running() => RichText::new("running...").color(ui.visuals().weak_text_color()),
                _ => RichText::new("Not run yet: ctrl+enter runs it, and what it needs")
                    .color(ui.visuals().weak_text_color()),
            };
            ui.label(text);
        });
        return None;
    };
    // a plot over other plots: the lowest map shown, the others over it, the features over them all
    let stack = if op == "view.plot" { plot_stack(&s.model, &node) } else { Vec::new() };
    let mut over: Vec<LayerMap> = Vec::new();
    let mut plot_vectors: Vec<Arc<terraflux_raster::vector::Vector>> = Vec::new();
    let mut value = value;
    if stack.len() > 1 {
        let mut base = None;
        for l in &stack {
            match l {
                PlotLayer::Map(n, p, o) => match s.value_of(n, p) {
                    Some(v) if base.is_none() && first_source(&v).is_some() => base = Some(v),
                    Some(v) => {
                        if let Some(src) = first_source(&v) {
                            over.push((src, *o, n.clone(), p.clone(), None, Default::default()));
                        }
                    }
                    None => {}
                },
                PlotLayer::Features(n, p) => {
                    if let Some(Value::Vector(v)) = s.value_of(n, p) {
                        plot_vectors.push(v);
                    }
                }
            }
        }
        if let Some(b) = base {
            value = b;
        }
    }
    // objects: their fill is the map shown (in the colours of their classes, or of their ids, or none), their outlines
    // are drawn over it, their summary and table under it; the style is the layer's, or one kept here while the
    // output is no layer
    let style_id = egui::Id::new(("objects style", salt, &node, &port));
    let objects_style: crate::vector_tiles::Style = {
        let own = ui.data(|d| d.get_temp::<crate::vector_tiles::Style>(style_id));
        sh.layers.iter().find(|l| l.is(&node, &port)).map(|l| l.style.clone()).or(own).unwrap_or_default()
    };
    // (the objects of the node, and those of the level shown: the layer's `level` up their chain of parents)
    let shown_base: Option<Arc<terraflux_ops::objects::Objects>> =
        if let Value::Objects(o) = &value { Some(o.clone()) } else { None };
    let shown_objects: Option<(Arc<terraflux_ops::objects::Objects>, Arc<crate::objects_view::Filled>)> =
        shown_base.as_ref().map(|b| {
            let o = crate::objects_view::at_level(b, objects_style.level);
            let f = objects_fill(&o, Some(&objects_style));
            (o, f)
        });
    if let Some((_, f)) = &shown_objects {
        value = Value::Map(f.map.clone());
    }
    // a map to show, of the maps of a stack, a series or rasters on disk
    let (maps, names) = maps_of(&value);
    // a raster's chosen band is shown first
    if let Value::Raster(r) = &value
        && sh.band == 0
        && r.chosen > 0
        && !sh.chosen
    {
        sh.band = r.chosen;
        sh.chosen = true;
    }
    if maps.is_empty() {
        if let Value::Vector(v) = &value {
            crate::vector_view::show(ui, v, &mut sh.view, egui::Id::new(("vector", salt, &node, &port)));
            return None;
        }
        if let Value::Woe(m) = &value {
            let m = m.clone();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                crate::woe_view::show(ui, s, &node, &m, salt);
            });
            return None;
        }
        if let Value::Table(t) = &value {
            // sorted, filtered and drawn as bars, the rows scrolled within
            let id = egui::Id::new(("table", salt, &node, &port));
            // a Plot's table: drawn as its chart asks, from the start and whenever it changes
            let from = format!("{node}.{port}");
            let plot = s
                .plot_open
                .as_deref()
                .and_then(|id| s.source.plot(id))
                .filter(|p| p.layers.iter().any(|l| l.from == from))
                .or_else(|| s.source.plots.iter().find(|p| p.layers.iter().any(|l| l.from == from)));
            if let Some(c) = plot.and_then(|p| p.chart.as_ref()) {
                let asked = format!("{c:?}");
                let key = id.with("plot settings");
                if ui.data(|d| d.get_temp::<String>(key)).as_ref() != Some(&asked) {
                    let st = crate::table_view::TableState { chart: plot_chart(c, t), ..Default::default() };
                    ui.data_mut(|d| {
                        d.insert_temp(id, st);
                        d.insert_temp(key, asked);
                    });
                }
            }
            // an ml.som codebook's SOM view: its pick is the node's link with the maps (the pick of the map's click
            // is shown in it, and the one made in it kept for the map)
            let som = crate::charts::is_som(t);
            if som {
                crate::charts::set_picked(ui.ctx(), id, crate::som_link::linked(ui.ctx(), &node));
            }
            // an objects.accuracy's confusion matrix: its pick is the node's link with the objects on the map
            let confusion = port == "matrix"
                && crate::charts::is_confusion(t)
                && crate::confusion_link::classified_by(s, &node).is_some();
            if confusion {
                crate::charts::set_confusion_picked(ui.ctx(), id, crate::confusion_link::linked(ui.ctx(), &node));
                crate::confusion_link::panel(ui, s, &node);
            }
            // a segment.optimize's scores: its best value and *Apply to...* above the chart
            let scores = port == "scores" && crate::charts::is_scores(t);
            // (the SOM view's way to the node's map: its groups when the view colours by them, else its nodes)
            if som {
                let by_group = ui
                    .data(|d| d.get_temp::<crate::table_view::TableState>(id))
                    .is_some_and(|st| st.chart.som == crate::charts::SomView::Groups);
                let (out, label) = if by_group && s.value_of(&node, "groups").is_some() {
                    ("groups", "Show the map of groups")
                } else {
                    ("nodes", "Show the map of nodes")
                };
                if s.value_of(&node, out).is_some() {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        if ui.button(label).clicked() {
                            s.preview = Some((node.clone(), out.to_string()));
                        }
                    });
                }
            }
            egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                if scores {
                    crate::optimize_view::panel(ui, s, r, &node, salt, Some(id.with("chart")));
                }
                crate::table_view::show(ui, t, id)
            });
            if som {
                crate::som_link::set_linked(ui.ctx(), &node, crate::charts::picked(ui.ctx(), id));
            }
            if confusion {
                crate::confusion_link::set_linked(ui.ctx(), &node, crate::charts::confusion_picked(ui.ctx(), id));
            }
            return None;
        }
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| other(ui, &value));
        });
        return None;
    }
    let k = sh.band.min(maps.len() - 1);
    // the map shown, when it is a layer: its band is the Viewer's
    if let Some(l) = sh.layers.iter_mut().find(|l| l.is(&node, &port)) {
        l.band = (sh.band > 0 || sh.chosen).then_some(sh.band);
    }
    // the colours by what the values are: the operator that made them, the names they come by
    // a palette chosen by hand for this output, else by what it is
    let palette = s
        .palettes
        .get(&(node.clone(), port.clone()))
        .copied()
        .unwrap_or_else(|| default_palette(&s.model.nodes, &node, &port, Some(&maps[k])));
    // (objects have their own colours: no look is worked out for their fill)
    let look = if shown_objects.is_some() { None } else { s.looks.get_first(ui.ctx(), &maps[k], palette) };
    // while the look of another layer (a series' next step) is worked out, the last one: the map and its legend
    // stay, not a spinner in their place
    let held = egui::Id::new(("look held", salt, &node, &port));
    let look = match look {
        Some(l) => {
            ui.data_mut(|d| d.insert_temp(held, l.clone()));
            Some(l)
        }
        None => ui.data(|d| d.get_temp::<Look>(held)),
    };
    // the names and colours of the classes the model or the map gives
    let legend_classes = match &shown_objects {
        Some((_, f)) => Some(f.legend.clone()).filter(|l| !l.is_empty()),
        None => crate::legend_view::legend_of(s, &node, &port, &maps[k]),
    };
    let look = match (&look, &legend_classes) {
        (Some(l), Some(c)) => Some(crate::legend_view::apply(l, c)),
        _ => look,
    };
    let look = match &shown_objects {
        Some((_, f)) => Some(Look { coloring: f.coloring.clone(), counts: f.counts.clone(), product: None }),
        None => look,
    };
    // the range of the colours chosen by hand (the one by the values kept: the span of the histogram)
    let range = s.ranges.get(&(node.clone(), port.clone())).copied();
    let first_range = look.as_ref().and_then(|l| match l.coloring {
        Coloring::Continuous { min, max, .. } => Some((min, max)),
        Coloring::Classes(_) | Coloring::Packed | Coloring::Shade { .. } => None,
    });
    let look = look.map(|l| ranged(l, range));
    // the map compared with it: its source, its name and its look; the two in one colouring (the same value the
    // same colour on both sides), the legend that colouring's
    // (the name its layer was given, when it is a layer that has one)
    let given_name = sh.layers.iter().find(|l| l.is(&node, &port)).and_then(|l| l.name.clone());
    let main_name = match given_name {
        Some(n) => n,
        None if maps.len() > 1 => format!("{title} {}", names[k]),
        None => title.clone(),
    };
    let (cw, cb) = (sh.compare.with.clone(), sh.compare.band);
    let compared = cw.and_then(|w| compared_map(s, ui.ctx(), &w, cb, &maps, &names, &title, palette));
    // side by side, the maps of the views more (none: not chosen, or not run)
    let beside: Vec<Option<Compared>> = if sh.compare.how == How::SideBySide && compared.is_some() {
        let withs: Vec<(Option<CompareWith>, Option<usize>)> =
            sh.compare.more.iter().map(|b| (b.with.clone(), b.band)).collect();
        withs
            .into_iter()
            .map(|(w, b)| w.and_then(|w| compared_map(s, ui.ctx(), &w, b, &maps, &names, &title, palette)))
            .collect()
    } else {
        Vec::new()
    };
    // (all of them in one colouring)
    let shared = match (&look, &compared) {
        (Some(a), Some((_, _, Some(b)))) => {
            let both = a.coloring.shared(&b.coloring);
            Some(beside.iter().flatten().filter_map(|(_, _, l)| l.as_ref()).fold(both, |c, l| c.shared(&l.coloring)))
        }
        _ => None,
    };
    let look = match (look, &shared) {
        (Some(l), Some(c)) => Some(crate::app::Look { coloring: c.clone(), ..l }),
        (l, _) => l,
    };
    // their difference (made in a thread): the transitions when both are maps of classes, named by the legends
    // of both, else the other's values minus this one's
    if sh.compare.how == How::Difference
        && let (Some(l), Some((src, _, Some(ol)))) = (&look, &compared)
    {
        let classes = match (&l.coloring, &ol.coloring) {
            (Coloring::Classes(ca), Coloring::Classes(cb)) => {
                let other_legend = match &sh.compare.with {
                    Some(CompareWith::Output(n, p)) => crate::legend_view::legend_of(s, n, p, src),
                    _ => legend_classes.clone(),
                };
                let names = |c: &[(f64, Color32)], lk: &Look, legend: Option<&[terraflux_ops::legend::Class]>| {
                    c.iter().map(|(v, _)| (*v as i64, crate::legend_view::name(lk, legend, *v))).collect()
                };
                Some((names(ca, l, legend_classes.as_deref()), names(cb, ol, other_legend.as_deref())))
            }
            _ => None,
        };
        sh.compare.difference.want(ui.ctx(), &maps[k], src, classes);
    }
    let overlays: Vec<crate::vector_tiles::Overlay> = plot_vectors
        .iter()
        .map(|v| crate::vector_tiles::Overlay { vector: v.clone(), style: Default::default(), name: String::new() })
        .collect();
    // (before the side panel: its figure and animation draw them too)
    // the layers kept (the first at the bottom): those under the map shown drawn before it, those over it after (the
    // plot's own maps over it first); the map shown over them all when it is not one of them
    let at = sh.layers.iter().position(|l| l.is(&node, &port));
    // the map shown as colour when its layer is a composite of three maps (none while the ranges of the bands are
    // worked out: the map is drawn as it is meanwhile)
    let shown_rgb: Option<Source> = sh
        .layers
        .iter()
        .find(|l| l.is(&node, &port))
        .and_then(|l| l.rgb.as_ref())
        .filter(|_| crate::rgb::Rgb::applicable(&maps))
        .and_then(|rgb| rgb.source(ui.ctx(), &s.rgb_ranges, &maps, &names));
    // (the differences no layer, of the Viewer or of a view, is any longer let go)
    {
        let own = sh.compare.layers.iter().chain(sh.compare.more.iter().filter_map(|b| b.layers.as_ref()));
        let own: Vec<&Layer> = own.flatten().collect();
        s.layer_differences
            .retain(|k, _| sh.layers.iter().chain(own.iter().copied()).any(|l| l.difference_key().as_ref() == Some(k)));
    }
    // (a hidden group's layers not drawn, a group's opacity in its layers')
    let drawn_list = drawn_layers(&sh.layers, &sh.groups);
    let view_box = sh.view.view_box();
    let Drawn { mut rasters, overlays, objects: layer_objects, table_at } = draw_layers(
        s,
        ui.ctx(),
        &drawn_list,
        at,
        sh.attributes.as_ref(),
        overlays,
        over,
        Some(&maps[k]),
        view_box.as_ref(),
    );
    // (the hypotheses of the classes of an objects.resolve, over the map when asked for)
    rasters.extend(crate::hypotheses::layers(ui.ctx(), s, &node, &port, salt));
    // (the node or group picked in an ml.som node's SOM view, lit on its map of nodes or groups)
    rasters.extend(crate::som_link::layers(ui.ctx(), s, &node, &port));
    // (the cell picked in an objects.accuracy's confusion matrix, lit on the objects it judges)
    rasters.extend(crate::confusion_link::layers(ui.ctx(), s, &node, &port));
    // (where a segment.evaluate of the objects shown says they err, os less us)
    rasters.extend(crate::reference_link::layers(ui.ctx(), s, &node, &port));
    if let Some(e) = s.view_vectors.take_error() {
        s.editor.message = Some(e);
    }
    // the layers of the views side by side that have layers of their own (the compared one first, then the views
    // more), drawn on the map of each
    let own_layers: Vec<Option<Drawn>> = if sh.compare.how == How::SideBySide && compared.is_some() {
        let views: Vec<(Option<CompareWith>, Option<Vec<Layer>>)> =
            std::iter::once((&sh.compare.with, &sh.compare.layers))
                .chain(sh.compare.more.iter().map(|b| (&b.with, &b.layers)))
                .map(|(w, l)| (w.clone(), l.clone()))
                .collect();
        views
            .into_iter()
            .map(|(w, l)| {
                let l = l?;
                // (a view's own map among them is drawn as its map, at its place)
                let at = match &w {
                    Some(CompareWith::Output(n, p)) => l.iter().position(|x| x.is(n, p)),
                    _ => None,
                };
                Some(draw_layers(s, ui.ctx(), &l, at, None, Vec::new(), Vec::new(), None, view_box.as_ref()))
            })
            .collect()
    } else {
        Vec::new()
    };
    // the objects the pointer works on (selects, inspects, gives samples to): the output shown when it is objects, else
    // the topmost layer of objects
    let active: Option<ActiveObjects> = match (&shown_objects, &shown_base) {
        (Some((o, _)), Some(base)) => Some(ActiveObjects {
            key: (node.clone(), port.clone()),
            base: base.clone(),
            level: objects_style.level,
            o: o.clone(),
            draw: 0,
        }),
        _ => layer_objects.last().and_then(|d| {
            let Some(Value::Objects(base)) = s.value_of(&d.key.0, &d.key.1) else { return None };
            let level = sh.layers.iter().find(|l| l.is(&d.key.0, &d.key.1)).map_or(0, |l| l.style.level);
            Some(ActiveObjects { key: d.key.clone(), base, level, o: d.objects.clone(), draw: layer_objects.len() - 1 })
        }),
    };
    if let Some(a) = &active {
        sh.objects.target(&a.key, &a.o);
    } else {
        sh.objects = Default::default();
    }
    let mut apply_samples = false;
    let mut space_action = crate::feature_space::SpaceAction::default();
    // (the node whose objects the live segmentation previews: the objects the pointer works on, else the output's)
    let seg_node: String = active.as_ref().map_or_else(|| node.clone(), |a| a.key.0.clone());
    // (the panels beside the map narrower in a narrow Viewer: the map keeps room)
    egui::Panel::right(egui::Id::new(("output side", salt)))
        .resizable(true)
        .default_size(300.0)
        .max_size((ui.available_width() * 0.35).max(200.0))
        .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::same(8)))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let (gw, gh) = maps[k].size();
                ui.label(RichText::new(format!("{gw} x {gh} cells")).weak());
                if gw * gh > 100_000_000 {
                    ui.label(RichText::new("on disk: read where it is shown").weak().size(11.0));
                }
                // objects: what they are, and (while the output is no layer, whose row has them) how they are drawn
                if let (Some((o, _)), Some(base)) = (&shown_objects, &shown_base) {
                    ui.label(RichText::new(o.describe()).weak().size(11.0));
                    if !sh.layers.iter().any(|l| l.is(&node, &port)) {
                        let mut style = objects_style.clone();
                        crate::objects_view::controls(ui, &mut style, base, egui::Id::new(("objects controls", salt)));
                        if style != objects_style {
                            ui.data_mut(|d| d.insert_temp(style_id, style));
                        }
                    }
                }
                // the objects selected, inspected, and given samples
                if let Some(a) = &active {
                    ui.separator();
                    let below = (a.level > 0).then(|| crate::objects_view::at_level(&a.base, a.level - 1));
                    apply_samples = sh.objects.samples_ui(ui, s, &a.o);
                    sh.objects.space_button(ui);
                    sh.objects.inspector(ui, s, &a.o, below.as_deref());
                    space_action = sh.objects.space_window(ui.ctx(), s, &a.o);
                    let can = crate::sam_tool::can(s, &a.key.0, &sh.objects.sam);
                    crate::sam_tool::panel(ui, &mut sh.objects, can, &a.key.0);
                }
                // the objects of a segment.multiresolution segmented live in the part in view
                if crate::live_segment::is_target(s, &seg_node) {
                    ui.separator();
                    crate::live_segment::panel(ui, s, &seg_node, &sh.view, salt);
                }
                // the comparisons opened from the layers' menus (no segmenter shown)
                crate::segment_compare::layer_windows(ui.ctx(), s, &sh.view, salt);
                // the hypotheses of the classes of an objects.resolve (or of the stack it reads)
                crate::hypotheses::panel(ui, s, &node, &port, salt);
                // the map as a figure for a paper (alone, with the one compared, or every layer of it), or as the
                // picture the Viewer shows (a file for QGIS or a slide)
                let (figure, export) = ui
                    .horizontal(|ui| {
                        let f = look.is_some()
                            && ui
                                .button("Figure...")
                                .on_hover_text(
                                    "this map as a figure for a paper: legend, scale bar, north arrow, coordinates; PNG or SVG",
                                )
                                .clicked();
                        let e = look.is_some()
                            && ui
                                .button("Export the view...")
                                .on_hover_text(
                                    "the map as the Viewer shows it, with its layers, vectors and labels, as a PNG or a GeoTIFF placed on the map",
                                )
                                .clicked();
                        (f, e)
                    })
                    .inner;
                if let Some(l) = &look
                    && (figure || export)
                {
                    let vectors = figure_vectors(s, &plot_vectors, &drawn_list, maps[k].grid());
                    // the Plot open: its saved view, the part of the map the figure and the export show
                    let frame = s
                        .plot_open
                        .as_deref()
                        .and_then(|id| s.source.plot(id))
                        .and_then(|p| p.view.as_ref())
                        .map(|v| v.extent);
                    // (the panels are cut to it after, off this thread: rasters on disk are read for the part)
                    let mut export_parts = None;
                    let mut beside_views = Vec::new();
                    // (the map shown as colour: its picture is the composite)
                    let (shown_src, shown_col) = match &shown_rgb {
                        Some(src) => (src.clone(), Coloring::Packed),
                        None => (maps[k].clone(), l.coloring.clone()),
                    };
                    if export {
                        let panel = crate::figure::Panel {
                            source: shown_src.clone(),
                            coloring: shown_col.clone(),
                            names: Vec::new(),
                            caption: String::new(),
                            vectors: vectors.clone(),
                            rasters: rasters.clone(),
                        };
                        // (the basemap under the map, the data as opaque over it as the Viewer shows it)
                        // (data hidden over no basemap would be a blank picture: it is kept)
                        let hidden = sh.view.hide_data && sh.view.basemap != crate::map_view::Basemap::None;
                        let opacity = if hidden { 0.0 } else { 1.0 - sh.view.transparency.clamp(0.0, 1.0) };
                        export_parts = Some((panel, opacity));
                    }
                    let panel =
                        |src: &Source, lk: &Look, legend: Option<&[terraflux_ops::legend::Class]>, caption: String| {
                            let names = match &lk.coloring {
                                Coloring::Classes(c) => {
                                    c.iter().map(|(v, _)| (*v, crate::legend_view::name(lk, legend, *v))).collect()
                                }
                                Coloring::Continuous { .. } | Coloring::Packed | Coloring::Shade { .. } => Vec::new(),
                            };
                            crate::figure::Panel {
                                source: src.clone(),
                                coloring: lk.coloring.clone(),
                                names,
                                caption,
                                vectors: vectors.clone(),
                                rasters: rasters.clone(),
                            }
                        };
                    let legend = legend_classes.as_deref();
                    let shown_look = Look { coloring: shown_col.clone(), ..l.clone() };
                    let mut choices =
                        vec![("this map".to_string(), vec![panel(&shown_src, &shown_look, legend, String::new())])];
                    if let Some((src, name, Some(cl))) = &compared {
                        // (in the colours they share)
                        let other = Look { coloring: l.coloring.clone(), ..cl.clone() };
                        choices.push((
                            "this map and the one compared".into(),
                            vec![panel(&maps[k], l, legend, main_name.clone()), panel(src, &other, None, name.clone())],
                        ));
                        // (side by side, with the views more)
                        let more: Vec<crate::figure::Panel> = beside
                            .iter()
                            .flatten()
                            .filter_map(|(src, name, bl)| {
                                let bl = Look { coloring: l.coloring.clone(), ..bl.clone()? };
                                Some(panel(src, &bl, None, name.clone()))
                            })
                            .collect();
                        // (the export may put the views side by side in its picture)
                        if export && sh.compare.how == How::SideBySide {
                            beside_views = vec![panel(src, &other, None, name.clone())];
                            beside_views.extend(more.iter().cloned());
                        }
                        if sh.compare.how == How::SideBySide && !more.is_empty() {
                            let mut all = vec![
                                panel(&maps[k], l, legend, main_name.clone()),
                                panel(src, &other, None, name.clone()),
                            ];
                            all.extend(more);
                            choices.push((format!("the {} views side by side", all.len()), all));
                        }
                        // (their difference, as the view shows it)
                        if sh.compare.how == How::Difference
                            && let Some(Ok(d)) = &sh.compare.difference.made
                        {
                            let caption = if d.names.is_empty() {
                                format!("{name} minus {main_name}")
                            } else {
                                format!("from {main_name} to {name}")
                            };
                            let p = crate::figure::Panel {
                                source: d.source.clone(),
                                coloring: d.coloring.clone(),
                                names: d.names.clone(),
                                caption,
                                vectors: vectors.clone(),
                                rasters: rasters.clone(),
                            };
                            choices.push(("the difference of the two".into(), vec![p]));
                        }
                    }
                    if maps.len() > 1 && maps.len() <= 12 {
                        // a series' steps in one colouring; a stack's layers each in its own
                        let mut looks: Vec<Look> = maps
                            .iter()
                            .map(|m| {
                                let lk = ranged(look_of(m, palette), range);
                                legend.map_or(lk.clone(), |c| crate::legend_view::apply(&lk, c))
                            })
                            .collect();
                        if matches!(value, Value::Series(_))
                            && let Some(one) = looks.iter().map(|x| x.coloring.clone()).reduce(|a, b| a.shared(&b))
                        {
                            for x in &mut looks {
                                x.coloring = one.clone();
                            }
                        }
                        let all =
                            maps.iter().zip(&looks).zip(&names).map(|((m, lk), n)| panel(m, lk, legend, n.clone()));
                        choices.push((format!("every layer ({})", maps.len()), all.collect()));
                    }
                    let parts = crate::frame::Parts {
                        export: export_parts.map(|(p, opacity)| (p, beside_views, opacity)),
                        choices: figure.then_some(choices),
                    };
                    crate::frame::open(ui.ctx(), s, parts, frame, sh.view.basemap);
                }
                if maps.len() > 1 {
                    ui.add_space(4.0);
                    let mut b = k;
                    let series = matches!(value, Value::Series(_));
                    let default = if series { 200 } else { 600 };
                    ui.horizontal(|ui| {
                        if ui.button("<").clicked() {
                            b = b.saturating_sub(1);
                            sh.playing = None;
                        }
                        let play = if sh.playing.is_some() { "Pause" } else { "Play" };
                        if ui
                            .add(egui::Button::selectable(sh.playing.is_some(), play))
                            .on_hover_text("go through the layers, again and again, at the speed below")
                            .clicked()
                        {
                            sh.playing = if sh.playing.is_some() { None } else { Some(std::time::Instant::now()) };
                        }
                        if ui.button(">").clicked() {
                            b = (b + 1).min(maps.len() - 1);
                            sh.playing = None;
                        }
                        ui.label(&names[k]);
                    });
                    ui.spacing_mut().slider_width = ui.available_width() - 8.0;
                    if ui.add(egui::Slider::new(&mut b, 0..=maps.len() - 1).show_value(false)).dragged() {
                        sh.playing = None;
                    }
                    // playing: the next layer at every tick, from the last to the first again
                    if let Some(tick) = sh.playing {
                        let period = std::time::Duration::from_millis(u64::from(s.animations.delay(default)));
                        if tick.elapsed() >= period {
                            b = (b + 1) % maps.len();
                            sh.playing = Some(std::time::Instant::now());
                            step_together(&mut sh.compare, maps.len());
                        }
                        ui.ctx().request_repaint_after(period);
                    }
                    s.animations.speed(ui, default);
                    // the layers as an animation: the steps of a series in one colouring (a value the same colour
                    // at every step), the layers of a stack or of rasters each in its own, as shown
                    let file = title.replace(['/', '\\', ':', ' '], "_");
                    s.animations.button(ui, &file, default, || {
                        let (maps, legend, rasters) = (maps.clone(), legend_classes.clone(), rasters.clone());
                        let captions: Vec<String> = names.iter().map(|n| format!("{title} {n}")).collect();
                        move || {
                            let mut looks: Vec<Coloring> = maps
                                .iter()
                                .map(|m| {
                                    let l = ranged(look_of(m, palette), range);
                                    legend.as_ref().map_or(l.clone(), |c| crate::legend_view::apply(&l, c)).coloring
                                })
                                .collect();
                            if series && let Some(one) = looks.iter().cloned().reduce(|a, b| a.shared(&b)) {
                                looks = vec![one; maps.len()];
                            }
                            maps.into_iter()
                                .zip(looks)
                                .zip(captions)
                                .map(|((source, coloring), caption)| crate::animation::Frame {
                                    source,
                                    coloring,
                                    caption,
                                    rasters: rasters.clone(),
                                })
                                .collect()
                        }
                    });
                    // the cell clicked: its values along the layers (a click on the chart shows that layer)
                    if let Some((row, col)) = sh.view.picked {
                        let id = egui::Id::new(("series at", salt, &node, &port, row, col, maps.len()));
                        let values = match ui.data(|d| d.get_temp::<Arc<Vec<f64>>>(id)) {
                            Some(v) => v,
                            None => {
                                let v = Arc::new(series_at(&maps, row, col));
                                ui.data_mut(|d| d.insert_temp(id, v.clone()));
                                v
                            }
                        };
                        if let Some(at) = series_chart(ui, &values, &names, k, row, col, salt) {
                            b = at;
                        }
                    }
                    // of classes: the area of each along the steps, and the transitions from the first to the last
                    if let Some(l) = &look
                        && let Some(at) = steps_section(ui, s, &maps, &names, k, l, legend_classes.as_deref(), salt)
                    {
                        b = at;
                        sh.playing = None;
                    }
                    sh.band = b;
                }
                ui.add_space(4.0);
                match &look {
                    // objects not filled by class: nothing to count or draw a histogram of
                    Some(l) if shown_objects.is_some() && !matches!(&l.coloring, Coloring::Classes(c) if !c.is_empty()) => {}
                    // (the legend is in the Layers, under the map's row) of classes: the area of each in the part
                    // chosen
                    Some(l) if matches!(l.coloring, Coloring::Classes(_)) => {
                        let named = legend_classes.as_deref();
                        class_legend::section(ui, s, sh, &maps[k], l, named, salt);
                    }
                    Some(l) => {
                        // of values: their histogram, the range of the colours set on it
                        theme::section(ui, "Histogram");
                        let key = (node.clone(), port.clone());
                        let id = egui::Id::new(("histogram", salt, &node, &port));
                        layers_panel::range_histogram(ui, s, &key, &maps[k], &l.coloring, first_range, id);
                    }
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("its colours...").weak());
                        });
                    }
                }
                // the area of each class or the values' statistics, of the map or a part of it; the profile along
                // the line measured
                if let Some(l) = look.as_ref().filter(|_| shown_objects.is_none()) {
                    ui.add_space(8.0);
                    if !matches!(l.coloring, Coloring::Classes(_)) {
                        region_section(ui, s, sh, &maps[k], l, legend_classes.as_deref(), salt);
                    }
                    profile_section(ui, s, sh, &maps[k], l, legend_classes.as_deref(), salt);
                }
                // the cell clicked in every map of the run (at the same place, by their coordinates); a name
                // clicked shows that map
                if let Some((row, col)) = sh.view.picked {
                    ui.add_space(8.0);
                    theme::section(ui, "This cell in every map");
                    let mut all = vec![(node.clone(), port.clone())];
                    all.extend(map_values(s, r, (&node, &port)));
                    let rows = cell_everywhere(s, &all, &maps[k], row, col, salt, ui);
                    let mut show = None;
                    // (a row each: the value at the right, the name in what is left, cut short when long)
                    for (i, (name, v)) in rows.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(v).monospace().size(11.5));
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    let text = RichText::new(name).size(11.5);
                                    let text = if i == 0 { text.strong() } else { text };
                                    if i == 0 {
                                        ui.add(egui::Label::new(text).truncate());
                                    } else if ui
                                        .add(egui::Button::new(text).frame(false).truncate())
                                        .on_hover_text("show this map")
                                        .clicked()
                                    {
                                        show = Some(all[i].clone());
                                    }
                                });
                            });
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("Copy").on_hover_text("the names and values, a line each").clicked() {
                            let text: Vec<String> = rows.iter().map(|(n, v)| format!("{n}\t{v}")).collect();
                            ui.ctx().copy_text(format!("map\tvalue at row {row}, column {col}\n{}", text.join("\n")));
                        }
                        ui.label(RichText::new("click a name to show its map").weak().size(10.5));
                    });
                    if let Some((n, p)) = show {
                        sh.node = n;
                        sh.port = p;
                        sh.band = 0;
                        sh.chosen = false;
                    }
                }
                // the world under the data (web maps, by GDAL), the data over it
                ui.add_space(8.0);
                ui.add_space(8.0);
                theme::section(ui, "Basemap");
                let v = &mut sh.view;
                egui::ComboBox::from_id_salt(("basemap", salt)).selected_text(v.basemap.name()).width(150.0).show_ui(
                    ui,
                    |ui| crate::basemap::choices(ui, egui::Id::new(("basemap", salt)), &mut v.basemap),
                );
                crate::basemap::custom_window(ui.ctx(), egui::Id::new(("basemap", salt)), &mut v.basemap);
                // (the map hidden by space: here too, to show it again)
                if v.basemap == crate::map_view::Basemap::None && v.hide_data {
                    let mut show = false;
                    ui.checkbox(&mut show, "show the data").on_hover_text("space over the map: hide it, or show it");
                    v.hide_data = !show;
                }
                if v.basemap != crate::map_view::Basemap::None {
                    let mut show = !v.hide_data;
                    ui.checkbox(&mut show, "show the data").on_hover_text("space over the map: hide it, or show it");
                    v.hide_data = !show;
                    let mut opacity = 1.0 - v.transparency;
                    // (a slider no wider than the panel, its value and name beside it)
                    ui.spacing_mut().slider_width = (ui.available_width() - 110.0).clamp(40.0, 160.0);
                    ui.add_enabled(show, egui::Slider::new(&mut opacity, 0.0..=1.0).text("opacity"));
                    v.transparency = 1.0 - opacity;
                }
                // what is drawn over the map to find one's way (kept in the settings)
                ui.add_space(8.0);
                theme::section(ui, "On the map");
                let aids = v.aids;
                ui.checkbox(&mut v.aids.scale_bar, "Scale bar")
                    .on_hover_text("a round length in metres or kilometres (cells, with no coordinate system)");
                ui.checkbox(&mut v.aids.grid, "Coordinate grid")
                    .on_hover_text("lines at round values of the map's own coordinates, their values at the edges");
                if v.aids != aids {
                    let now = v.aids;
                    crate::settings::update(|st| (st.scale_bar, st.map_grid) = (now.scale_bar, now.grid));
                }
                // another map compared with this one: another output of the run, or another layer of this one
                ui.add_space(8.0);
                theme::section(ui, "Compare");
                // (the layers kept first, from the top: the map shown compared with another of its layers)
                let mut others = map_values(s, r, (&node, &port));
                // (objects too: two levels, two classifications, two dates compared as they are drawn)
                others.extend(objects_values(s, r).into_iter().filter(|(n, p)| (n.as_str(), p.as_str()) != (&*node, &*port)));
                let rank = |(n, p): &(String, String)| {
                    sh.layers.iter().rev().position(|l| l.is(n, p)).unwrap_or(sh.layers.len())
                };
                others.sort_by_key(rank);
                let cmp = &mut sh.compare;
                // (the difference kept as a layer: of which output)
                // (the difference to keep as a layer: the output compared and its band)
                let mut keep: Option<(String, String, Option<usize>)> = None;
                let shown = match &cmp.with {
                    None => "nothing".to_string(),
                    Some(CompareWith::Layer(_)) => "another layer of this one".to_string(),
                    Some(CompareWith::Output(n, p)) => output_name(n, p),
                };
                let was = cmp.with.clone();
                egui::ComboBox::from_id_salt(("compare", salt))
                    .selected_text(shown)
                    .width((ui.available_width() - 8.0).clamp(80.0, 200.0))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut cmp.with, None, "nothing");
                        if maps.len() > 1 {
                            let first = if k == 0 { maps.len() - 1 } else { 0 };
                            let layer = matches!(cmp.with, Some(CompareWith::Layer(_)));
                            if ui.selectable_label(layer, "another layer of this one").clicked() && !layer {
                                cmp.with = Some(CompareWith::Layer(first));
                            }
                        }
                        for (mn, mp) in &others {
                            let with = Some(CompareWith::Output(mn.clone(), mp.clone()));
                            ui.selectable_value(&mut cmp.with, with, output_name(mn, mp));
                        }
                    })
                    .response
                    .on_hover_text("another map beside this one: a scenario, another date, the observed...");
                // (an output gone from the run, or a layer of a map that has fewer now: nothing compared)
                match &cmp.with {
                    Some(CompareWith::Layer(j)) if *j >= maps.len() || maps.len() < 2 => cmp.with = None,
                    Some(CompareWith::Output(n, p)) if !others.iter().any(|(a, b)| a == n && b == p) => cmp.with = None,
                    _ => {}
                }
                // (another output: its first band again; one of a stack or series: the band to compare)
                if cmp.with != was {
                    cmp.band = None;
                }
                band_choice(ui, egui::Id::new(("compare band", salt)), &compared_names(s, &cmp.with), &mut cmp.band);
                if let Some(CompareWith::Layer(j)) = &mut cmp.with {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("with").weak());
                        ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(40.0, 160.0);
                        ui.add(egui::Slider::new(j, 0..=maps.len() - 1).show_value(false));
                        ui.label(&names[*j]);
                    });
                }
                if cmp.with.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut cmp.how, How::Curtain, "Curtain")
                            .on_hover_text("the other map right of a line dragged across the map");
                        ui.selectable_value(&mut cmp.how, How::SideBySide, "Side by side")
                            .on_hover_text("two maps that move together, the pointer marked in both");
                        ui.selectable_value(&mut cmp.how, How::Difference, "Difference").on_hover_text(
                            "values: the other map minus this one; classes: what each cell changed from and to",
                        );
                    });
                    if cmp.how == How::SideBySide {
                        beside_controls(ui, s, r, cmp, &drawn_list, &others, &names, k, salt);
                    }
                    if cmp.how == How::Difference {
                        match cmp.difference.made.clone() {
                            None => {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(RichText::new("the difference...").weak());
                                });
                            }
                            Some(Err(e)) => {
                                ui.label(RichText::new(e).color(ui.visuals().error_fg_color).size(11.0));
                            }
                            Some(Ok(d)) => {
                                ui.label(RichText::new(&d.summary).weak().size(11.0));
                                ui.add_space(4.0);
                                legend(ui, &d.coloring, &d.counts, &|v| d.name(v));
                                // the matrix of every transition, in a window; one singled out on the map
                                if let Some(m) = &d.matrix {
                                    transition_controls(ui, &mut cmp.difference, m);
                                    if cmp.difference.matrix.open {
                                        let colours =
                                            shared.clone().or_else(|| look.as_ref().map(|l| l.coloring.clone()));
                                        let colour =
                                            |v: i64| colours.as_ref().map_or(Color32::GRAY, |c| c.colour(v as f64));
                                        let other = compared.as_ref().map_or(String::new(), |(_, n, _)| n.clone());
                                        crate::transition_view::window(
                                            ui.ctx(),
                                            egui::Id::new(("transition matrix", salt)),
                                            m,
                                            (&main_name, &other),
                                            &colour,
                                            &mut cmp.difference.matrix,
                                            Some(&mut cmp.difference.focus),
                                            None,
                                        );
                                    }
                                }
                            }
                        }
                        let of = match &cmp.with {
                            Some(CompareWith::Output(n, p)) => Some((n.clone(), p.clone(), cmp.band)),
                            // (two layers of one stack or series, by their bands)
                            Some(CompareWith::Layer(j)) if *j != k => Some((node.clone(), port.clone(), Some(*j))),
                            _ => None,
                        };
                        let hint = if of.is_some() {
                            "the difference as a layer of its own: drawn over the map, at an opacity, with the other \
                             layers, kept in a Plot"
                        } else {
                            "the same layer is no difference: choose another"
                        };
                        if ui
                            .add_enabled(of.is_some(), egui::Button::new("📌 Keep as a layer"))
                            .on_hover_text(hint)
                            .clicked()
                        {
                            keep = of;
                        }
                    } else if shared.is_some() {
                        ui.label(
                            RichText::new("both in the same colours: the classes of both, or one range")
                                .weak()
                                .size(11.0),
                        );
                    }
                }
                // the difference kept: a layer over the others, the map shown again in place of the comparison
                if let Some((n, p, band)) = keep {
                    // (the band shown is the one subtracted; the first when not chosen)
                    let shown = (sh.band > 0 || sh.chosen || band.is_some()).then_some(k);
                    let l = Layer::difference_of_bands(&n, &p, band, (&node, &port, shown));
                    if !sh.layers.iter().any(|x| x.difference_key() == l.difference_key()) {
                        sh.layers.push(l);
                    }
                    sh.compare.with = None;
                }
                ui.add_space(8.0);
                // the objects shown: their reference objects (the numbers of their evaluation, their errors on the map)
                let reference_key = active.as_ref().map(|a| a.key.clone());
                if let Some(key) = &reference_key {
                    crate::reference_link::section(ui, s, r, key);
                }
                draw_section(ui, s, r, sh, maps[k].grid(), reference_key.as_ref(), salt);
            });
        });
    // the layers, in a panel of their own at the map's left (its button in the header hides it)
    let id = egui::Id::new(("layers open", salt));
    let mut layers_open: bool = ui.data(|d| d.get_temp(id)).unwrap_or(true);
    let others = {
        let mut o = map_values(s, r, (&node, &port));
        let rank =
            |(n, p): &(String, String)| sh.layers.iter().rev().position(|l| l.is(n, p)).unwrap_or(sh.layers.len());
        o.sort_by_key(rank);
        o
    };
    egui::Panel::left(egui::Id::new(("layers side", salt)))
        .resizable(true)
        .default_size(270.0)
        .max_size((ui.available_width() * 0.4).max(170.0))
        .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::same(8)))
        .show_collapsible(ui, &mut layers_open, |ui| {
            // (the panel as wide as it is, by default or dragged: what it holds never widens it; egui keeps a panel
            // as wide as its contents, so a line a little too wide for it, a slider sized by the room left, widened
            // it a little more at every frame, up to its widest; a line too wide is cut at its edge instead)
            let room = ui.max_rect();
            let mut inside =
                ui.new_child(egui::UiBuilder::new().max_rect(room).layout(*ui.layout()).id_salt("layers inside"));
            egui::ScrollArea::vertical().id_salt(("layers scroll", salt)).show(&mut inside, |ui| {
                let shown =
                    look.as_ref().map(|l| layers_panel::ShownLegend { r, look: l, names: legend_classes.as_deref() });
                layers_section(ui, s, r, sh, &others, &main_name, shown.as_ref(), salt);
            });
            let height = inside.min_rect().height();
            ui.advance_cursor_after_rect(Rect::from_min_size(room.min, Vec2::new(room.width(), height)));
        });
    ui.data_mut(|d| d.insert_temp(id, layers_open));
    sh.view.name = main_name.clone();
    // the map shown as opaque as its layer is (hidden when its layer is)
    // (the one that is no layer, hidden by its box in the Layers: not drawn)
    sh.view.opacity = match drawn_list.iter().find(|l| l.is(&node, &port)) {
        Some(l) => Some(if l.visible { l.opacity } else { 0.0 }),
        None => layers_panel::shown_off(ui, salt, &node, &port).then_some(0.0),
    };
    let mut hover = None;
    // the map compared, in the colouring of both (none while its look is being made)
    let other = match (&compared, &shared) {
        (Some((src, name, Some(_))), Some(c)) => Some((src.clone(), name.clone(), c.clone())),
        (Some((src, name, Some(l))), None) => Some((src.clone(), name.clone(), l.coloring.clone())),
        _ => None,
    };
    // the table of a layer's attributes under the map (closed with the layer): its feature selected outlined on
    // the map, the view brought to it
    let mut table = sh.attributes.take();
    let mut table_v: Option<Arc<terraflux_raster::vector::Vector>> = None;
    if let Some(open) = &mut table {
        let value = s.value_of(&open.node, &open.port);
        match value {
            Some(Value::Vector(v)) if sh.layers.iter().any(|l| l.is(&open.node, &open.port)) => {
                let id = egui::Id::new(("attributes", salt, &open.node, &open.port));
                let name = output_name(&open.node, &open.port);
                if crate::attribute_table::panel(ui, id, &v, &name, open) {
                    crate::attribute_table::link(open, &mut sh.view, ui.ctx(), &v, table_at);
                    table_v = Some(v);
                } else {
                    sh.view.selected = None;
                    table = None;
                }
            }
            _ => {
                sh.view.selected = None;
                table = None;
            }
        }
    } else {
        sh.view.selected = None;
    }
    // (only views side by side share the box of numbers of a measure out)
    if other.is_none() || sh.compare.how != How::SideBySide {
        sh.view.hide_measure_box = false;
    }
    // the objects: their summary and attribute table under the map (the row picked outlined on it), their outlines
    // over the map (the layers' over the one shown)
    let mut draws = layer_objects;
    if let Some((o, _)) = &shown_objects {
        let pick_id = egui::Id::new(("objects pick", salt, &node, &port));
        let mut pick: crate::table_view::Pick = ui.data(|d| d.get_temp(pick_id)).unwrap_or_default();
        // (the objects selected on the map are the rows picked, and the other way)
        sh.objects.sync(&mut pick, o.count);
        egui::Panel::bottom(egui::Id::new(("objects table", salt)))
            .resizable(true)
            .default_size(190.0)
            .max_size((ui.available_height() * 0.6).max(120.0))
            .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::same(6)))
            // (its own line, over its own width: the panel's ran across the side panel too, over what is in it)
            .show_separator_line(false)
            .show(ui, |ui| {
                let edge = ui.max_rect().expand(6.0);
                let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
                ui.painter().with_clip_rect(edge.expand(2.0)).hline(edge.x_range(), edge.top(), stroke);
                let table_id = egui::Id::new(("objects attributes", salt, &node, &port));
                crate::objects_view::table_panel(ui, o, &output_name(&node, &port), table_id, &mut pick);
            });
        let picked = pick.row.map(|r| r as u32 + 1).filter(|&id| id as usize <= o.count);
        ui.data_mut(|d| d.insert_temp(pick_id, pick));
        draws.insert(
            0,
            crate::map_view::ObjectsDraw {
                objects: o.clone(),
                colour: crate::objects_view::outline_colour(&objects_style),
                width: objects_style.width,
                name: main_name.clone(),
                shown: true,
                picked,
                key: (node.clone(), port.clone()),
                selected: Vec::new(),
                sampling: false,
                marks: Vec::new(),
            },
        );
    }
    // (the selection, the samples and the mode, drawn on the objects the pointer works on)
    if let Some(d) = active.as_ref().and_then(|a| draws.get_mut(a.draw)) {
        d.selected = sh.objects.selected.iter().copied().chain(sh.objects.lit()).collect();
        d.sampling = sh.objects.sampling;
        d.marks = sh.objects.marks();
    }
    // (the live segmentation's preview, over them all: its outlines in their own colour)
    {
        let live = crate::live_segment::state(ui.ctx(), salt, &seg_node);
        draws.extend(crate::live_segment::draw(&live.lock().unwrap_or_else(|e| e.into_inner()), &seg_node));
    }
    sh.view.objects = draws;
    // (the SAM tool's masks, points and box, over the map; while it is on a click does not pick)
    sh.view.sam = sh.objects.sam.on.then(|| sh.objects.sam.paint());
    egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::well())).show(ui, |ui| {
        let Some(l) = &look else {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        match other {
            None => {
                hover = match &shown_rgb {
                    Some(src) => sh.view.show_stacked(ui, src, &Coloring::Packed, &rasters, &overlays),
                    None => sh.view.show_stacked(ui, &maps[k], &l.coloring, &rasters, &overlays),
                };
            }
            Some(_) if sh.compare.how == How::Difference => {
                hover = show_difference(ui, sh, &maps[k], &rasters, &overlays);
            }
            Some((src, name, coloring)) if sh.compare.how == How::Curtain => {
                let layer = crate::map_view::RasterLayer {
                    source: src,
                    coloring,
                    opacity: 1.0,
                    below: false,
                    name: String::new(),
                    blend: Default::default(),
                };
                let curtain = crate::map_view::Curtain { layer, names: [main_name.clone(), name] };
                hover = sh.view.show_compared(ui, &maps[k], &l.coloring, &rasters, &overlays, Some(&curtain));
            }
            Some((src, name, coloring)) => {
                // the views more: their maps in the colouring of all (a spinner while one's look is made)
                let more: Vec<Result<(Source, Coloring, String), String>> = beside
                    .iter()
                    .map(|b| match b {
                        None => Err("choose its map under Compare (or it has not run)".to_string()),
                        Some((_, _, None)) => Err(String::new()),
                        Some((src, name, Some(bl))) => {
                            Ok((src.clone(), shared.clone().unwrap_or_else(|| bl.coloring.clone()), name.clone()))
                        }
                    })
                    .collect();
                hover = side_by_side(
                    ui,
                    sh,
                    (&maps[k], &l.coloring, &main_name),
                    (&src, &coloring, &name),
                    &more,
                    (&rasters, &overlays),
                    &own_layers,
                );
            }
        }
    });
    // the live segmentation's preview is marked on the map; the cell under the pointer is the hypotheses'
    if let Some(rect) = sh.view.rect() {
        let live = crate::live_segment::state(ui.ctx(), salt, &seg_node);
        crate::live_segment::badge(ui.ctx(), rect, &live.lock().unwrap_or_else(|e| e.into_inner()));
    }
    crate::hypotheses::set_cursor(ui.ctx(), salt, &node, &port, hover.map(|h| (h.row, h.col)));
    // (a cell clicked on an ml.som node's map of nodes or groups picks its node or group in the SOM view)
    crate::som_link::clicked(ui.ctx(), s, salt, &node, &port, sh.view.picked, sh.view.clicks);
    // what the pointer did on the objects (selected, or gave samples), and the keys over them (a level to go to)
    let events = std::mem::take(&mut sh.view.object_events);
    let sam_events = std::mem::take(&mut sh.view.sam_events);
    if let Some(a) = &active {
        crate::sam_tool::frame(ui, s, r, &mut sh.objects, &sam_events, &a.key.0, sh.view.visible());
        let mut changed = sh.objects.pointer(&events, a.draw, &a.o);
        // (a layer made by a node that has a `below` output: its objects are the children's level)
        let below_out = (a.level == 0 && a.key.1 != "below" && sh.layers.iter().any(|l| l.is(&a.key.0, &a.key.1)))
            .then(|| match s.value_of(&a.key.0, "below") {
                Some(Value::Objects(b)) if b.parent.as_ref().is_some_and(|p| p.count == a.base.count) => Some(b),
                _ => None,
            })
            .flatten();
        match sh.objects.keys(ui, &a.base, a.level, below_out.as_ref()) {
            Some(crate::objects_inspect::Go::Level(level)) => {
                set_level(sh, ui, &a.key, (&node, &port), style_id, &objects_style, level);
                changed = true;
            }
            Some(crate::objects_inspect::Go::Below) => {
                if let Some(l) = sh.layers.iter_mut().find(|l| l.is(&a.key.0, &a.key.1)) {
                    l.port = "below".into();
                }
                changed = true;
            }
            None => {}
        }
        if changed {
            ui.ctx().request_repaint();
        }
        if apply_samples || std::mem::take(&mut sh.objects.write_now) {
            sh.objects.changed = None;
            match crate::objects_inspect::apply(s, r, &sh.objects, &a.o) {
                Ok(m) => s.notice = Some((m, std::time::Instant::now())),
                Err(e) => sh.objects.message = Some(e),
            }
        }
        // the objects edited: a merge or a delete asked in the inspector, a cut by the line drawn on the map
        if sh.objects.cutting {
            use crate::draw::{Kind, Sketch};
            match &sh.view.drawing {
                None => {
                    sh.view.drawing = Some(Sketch::new(Kind::Line));
                    sh.objects.cut_sketch = true;
                }
                Some(d) if d.kind != Kind::Line => {
                    sh.objects.cutting = false;
                    sh.objects.message = Some("stop drawing the other kind of feature first".into());
                }
                Some(_) => {}
            }
            let line = sh.view.drawing.as_ref().filter(|d| d.kind == Kind::Line).and_then(|d| d.features.first());
            if let Some(line) = line {
                let t = maps[k].grid().transform;
                let world = line.iter().map(|c| [t[0] + c[0] * t[1] + c[1] * t[2], t[3] + c[0] * t[4] + c[1] * t[5]]);
                sh.objects.pending = Some(crate::objects_edit::Edit::Cut(world.collect()));
                sh.objects.cutting = false;
            }
        }
        if !sh.objects.cutting && sh.objects.cut_sketch {
            sh.objects.cut_sketch = false;
            sh.view.drawing = None;
        }
        if let Some(edit) = sh.objects.pending.take() {
            match crate::objects_edit::apply(s, r, &a.key, &a.o, &edit) {
                Ok(m) => {
                    sh.objects.message = None;
                    s.notice = Some((m, std::time::Instant::now()));
                }
                Err(e) => sh.objects.message = Some(e),
            }
        }
        // the feature space: a rule made from a range, an object gone to
        if let Some((class, text)) = space_action.rule.take() {
            match crate::feature_space::make_rule(s, r, &a.key, &class, &text) {
                Ok(m) => {
                    sh.objects.space.message = None;
                    s.notice = Some((m, std::time::Instant::now()));
                }
                Err(e) => sh.objects.space.message = Some(e),
            }
        }
        if let Some(e) = space_action.go.and_then(|id| crate::feature_space::extent_of_object(&a.o, id, 30.0)) {
            sh.view.go_extent(e);
        }
        // an object chosen in the list under a confusion matrix
        if let Some(e) = crate::confusion_link::take_go(ui.ctx(), &node)
            .and_then(|id| crate::feature_space::extent_of_object(&a.o, id, 30.0))
        {
            sh.view.go_extent(e);
        }
    }
    // a feature clicked on the map selects its row (a click with no table open only picks the cell); so does one
    // clicked in a view side by side that draws the Viewer's layers (not one with layers of its own)
    let side = sh.compare.how == How::SideBySide && compared.is_some();
    let Compare { view: compared_view, layers: compared_own, more: views, .. } = &mut sh.compare;
    let mut beside_views: Vec<(&mut crate::map_view::MapView, bool)> = vec![(compared_view, compared_own.is_some())];
    beside_views.extend(views.iter_mut().map(|b| (&mut b.view, b.layers.is_some())));
    // a shape dragged on a map (shift+drag) with no table open: the table of the topmost visible vector layer
    // opens, to hold the selection
    let mut table_at = table_at;
    if table.is_none()
        && (sh.view.area_done.is_some() || beside_views.iter().any(|(v, own)| side && !own && v.area_done.is_some()))
        && let Some((n, p, v)) = sh.layers.iter().rev().find_map(|l| match s.value_of(&l.node, &l.port) {
            Some(Value::Vector(v)) if l.visible && l.minus.is_none() => Some((l.node.clone(), l.port.clone(), v)),
            _ => None,
        })
    {
        table = Some(Shown::open_with(&sh.kept, &n, &p));
        table_v = Some(v);
        // (it was the last of the vectors drawn)
        table_at = overlays.len().checked_sub(1);
    }
    match (&mut table, &table_v) {
        (Some(open), Some(v)) => {
            let ctx = ui.ctx().clone();
            crate::attribute_table::clicked(open, &mut sh.view, table_at);
            crate::attribute_table::area(open, &mut sh.view, &ctx, v, table_at);
            for (view, own) in beside_views {
                if side && !own {
                    crate::attribute_table::clicked(open, view, table_at);
                    crate::attribute_table::area(open, view, &ctx, v, table_at);
                } else {
                    view.feature_clicked.clear();
                    view.area_done = None;
                }
            }
            if std::mem::take(&mut open.filter)
                && let Err(e) = filter_selection(s, r, &mut sh.layers, open, v.len())
            {
                s.editor.message = Some(e);
            }
        }
        _ => {
            sh.view.feature_clicked.clear();
            sh.view.area_done = None;
            for (v, _) in beside_views {
                v.feature_clicked.clear();
                v.area_done = None;
            }
        }
    }
    // (the selection of the table open is the one kept; a table closed leaves what it had selected)
    if let Some(o) = &table {
        let key = (o.node.clone(), o.port.clone());
        if o.pick.rows.is_empty() {
            sh.kept.remove(&key);
        } else {
            sh.kept.insert(key, o.pick.rows.clone());
        }
    }
    sh.attributes = table;
    // the cell of the map compared side by side, traced from its menu: of the output it is, or of the layer
    if let Some(explain) = sh.compare.view.trace_request.take()
        && let Some(cell) = sh.compare.view.picked
    {
        let (n, p) = match &sh.compare.with {
            Some(CompareWith::Output(n, p)) => (n.clone(), p.clone()),
            _ => (node.clone(), port.clone()),
        };
        if let Some(grid) = s.value_of(&n, &p).as_ref().and_then(crate::trace::grid_of) {
            s.trace_asked = Some((n, p, grid, cell, explain));
        }
    }
    // (and of a view more)
    for b in &mut sh.compare.more {
        if let Some(explain) = b.view.trace_request.take()
            && let Some(cell) = b.view.picked
        {
            let (n, p) = match &b.with {
                Some(CompareWith::Output(n, p)) => (n.clone(), p.clone()),
                _ => (node.clone(), port.clone()),
            };
            if let Some(grid) = s.value_of(&n, &p).as_ref().and_then(crate::trace::grid_of) {
                s.trace_asked = Some((n, p, grid, cell, explain));
            }
        }
    }
    hover
}

/// The key of some maps (the steps of a series, the layers of a stack), to keep what is worked out of them by.
fn maps_key(maps: &[Source]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    maps.iter().for_each(|m| m.key().hash(&mut h));
    h.finish()
}

/// Of the steps of a map of classes (a series, a stack): the area of each class at every step as lines, the step
/// shown marked (a click on the chart shows that step); and the transitions from the first step to the last, in the
/// window of the transitions (the flows, the matrix, the gains and losses). Returns the step clicked.
#[allow(clippy::too_many_arguments)]
fn steps_section(
    ui: &mut Ui,
    s: &mut Session,
    maps: &[Source],
    names: &[String],
    shown: usize,
    l: &Look,
    legend: Option<&[terraflux_ops::legend::Class]>,
    salt: &str,
) -> Option<usize> {
    use egui_plot::{Line, Plot, VLine};
    if !matches!(l.coloring, Coloring::Classes(_)) || maps.len() < 2 {
        return None;
    }
    ui.add_space(6.0);
    theme::section(ui, "Area of the classes along the steps");
    let key = maps_key(maps);
    let all = maps.to_vec();
    let Some(steps) = s.steps_areas.get(ui.ctx(), &maps[0], key, move |_| {
        all.iter().map(|m| crate::region::of(m, &crate::region::Part::Map, true)).collect::<Vec<_>>()
    }) else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("counting the classes of every step...").weak());
        });
        return None;
    };
    // (the steps by their names when they are numbers, as years are; else their order)
    let numbers: Option<Vec<f64>> = names.iter().map(|n| n.trim().parse::<f64>().ok()).collect();
    let xs: Vec<f64> = match numbers {
        Some(x) if x.len() == maps.len() => x,
        _ => (0..maps.len()).map(|i| i as f64).collect(),
    };
    let area = steps.iter().all(|st| st.area.is_some());
    let mut classes: Vec<f64> = steps.iter().flat_map(|st| st.classes.iter().map(|c| c.value)).collect();
    classes.sort_by(f64::total_cmp);
    classes.dedup();
    let amount = |st: &crate::region::Stats, v: f64| {
        st.classes
            .iter()
            .find(|c| c.value == v)
            .map_or(0.0, |c| if area { c.area.unwrap_or(0.0) / 1e4 } else { c.cells })
    };
    let mut clicked = None;
    let weak = ui.visuals().weak_text_color();
    let resp = crate::theme::plot(Plot::new(("class areas", salt)))
        .height(160.0)
        .allow_scroll(false)
        .allow_drag(false)
        .allow_zoom(false)
        .show_background(false)
        .y_axis_label(if area { "ha" } else { "cells" })
        .show(ui, |p| {
            for v in &classes {
                let pts: Vec<[f64; 2]> = xs.iter().zip(steps.iter()).map(|(x, st)| [*x, amount(st, *v)]).collect();
                let name = crate::legend_view::name(l, legend, *v);
                p.line(Line::new(name, pts).color(l.coloring.colour(*v)).width(1.8));
            }
            if let Some(x) = xs.get(shown) {
                p.vline(VLine::new("shown", *x).color(weak));
            }
            if p.response().clicked()
                && let Some(c) = p.pointer_coordinate()
            {
                clicked = xs
                    .iter()
                    .enumerate()
                    .min_by(|a, b| (a.1 - c.x).abs().total_cmp(&(b.1 - c.x).abs()))
                    .map(|(i, _)| i);
            }
        });
    resp.response.on_hover_text("the area of each class at every step; click to show a step");
    ui.horizontal(|ui| {
        if ui.small_button("Copy").on_hover_text("the area of each class at every step, tab-separated").clicked() {
            let unit = if area { "ha" } else { "cells" };
            let mut t = format!(
                "step\t{}\n",
                classes
                    .iter()
                    .map(|v| format!("{} ({unit})", crate::legend_view::name(l, legend, *v)))
                    .collect::<Vec<_>>()
                    .join("\t")
            );
            for (n, st) in names.iter().zip(steps.iter()) {
                let row: Vec<String> = classes.iter().map(|v| format!("{:.4}", amount(st, *v))).collect();
                t.push_str(&format!("{n}\t{}\n", row.join("\t")));
            }
            ui.ctx().copy_text(t);
        }
        let last = maps.len() - 1;
        if ui
            .add(egui::Button::new(format!("{} to {}...", names[0], names[last])).selected(s.steps_window.open))
            .on_hover_text(
                "the transitions from the first step to the last: the flows, the matrix, the gains and losses",
            )
            .clicked()
        {
            s.steps_window.open = !s.steps_window.open;
            // (the flows first: what changed along the steps reads best so)
            if s.steps_window.open {
                s.steps_window.tab = crate::transition_view::Tab::Sankey;
            }
        }
    });
    if s.steps_window.open {
        let names_of: crate::difference::Names =
            classes.iter().map(|v| (*v as i64, crate::legend_view::name(l, legend, *v))).collect();
        let (first, last) = (maps[0].clone(), maps[maps.len() - 1].clone());
        let each = names_of.clone();
        let made = s.steps_matrix.get(ui.ctx(), &maps[0], key, move |_| {
            crate::difference::make(&first, &last, Some((&names_of, &names_of))).map(|d| d.matrix)
        });
        // (the matrix of each pair of steps, a job each, only when the flows are shown step by step)
        let n = maps.len();
        let mut pairs = Vec::new();
        let mut waiting = 0;
        if (3..=crate::transition_view::MAX_CHAIN).contains(&n) && crate::transition_view::every(&s.steps_window, n) {
            for i in 0..n - 1 {
                let (next, nm) = (maps[i + 1].clone(), each.clone());
                let job = move |a: &Source| crate::difference::make(a, &next, Some((&nm, &nm))).map(|d| d.matrix);
                match s.steps_pairs.get(ui.ctx(), &maps[i], key.wrapping_add(i as u64 + 1), job) {
                    Some(r) => pairs.push(r),
                    None => waiting += 1,
                }
            }
        }
        let error = pairs.iter().find_map(|r| match r.as_ref() {
            Err(e) => Some(e.as_str()),
            Ok(None) => Some("a step has no classes to compare"),
            Ok(Some(_)) => None,
        });
        let matrices: Vec<&crate::difference::Matrix> =
            pairs.iter().filter_map(|r| r.as_ref().as_ref().ok().and_then(|m| m.as_ref())).collect();
        let chain = (3..=crate::transition_view::MAX_CHAIN).contains(&n).then_some(crate::transition_view::Chain {
            names,
            matrices,
            waiting,
            error,
        });
        match made.as_deref() {
            Some(Ok(Some(m))) => {
                let colour = |v: i64| l.coloring.colour(v as f64);
                let ends = (names[0].as_str(), names[n - 1].as_str());
                let id = egui::Id::new(("steps transitions", salt));
                crate::transition_view::window(
                    ui.ctx(),
                    id,
                    m,
                    ends,
                    &colour,
                    &mut s.steps_window,
                    None,
                    chain.as_ref(),
                );
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(ui.visuals().error_fg_color).size(11.0));
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("the transitions...").weak());
                });
            }
        }
    }
    clicked
}

/// Which part of the map the area and statistics are of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Map,
    View,
    /// The polygon of the line measured (three points or more).
    Drawn,
    /// The polygons selected in the table of attributes.
    Selected,
}

/// How areas are told in the side panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AreaUnit {
    #[default]
    Hectares,
    SquareKm,
    Cells,
}

/// The polygons of the features selected in the table of attributes, as rings of cells of the map's grid (none
/// while the layer is prepared, or when no polygon is selected).
fn selected_rings(
    s: &Session,
    sh: &mut Shown,
    ctx: &egui::Context,
    grid: &terraflux_raster::Grid,
) -> Option<Vec<Vec<[f64; 2]>>> {
    let open = sh.attributes.as_ref().filter(|o| !o.pick.rows.is_empty())?;
    let Some(Value::Vector(v)) = s.value_of(&open.node, &open.port) else { return None };
    let layer = sh.view.vectors.layer(ctx, &v, grid).ok().flatten()?;
    let mut rings = Vec::new();
    for &k in &open.pick.rows {
        if let Some((crate::vector_tiles::Kind::Polygon, parts)) = layer.shape(k) {
            rings.extend(parts.into_iter().map(|p| p.to_vec()));
        }
    }
    (!rings.is_empty()).then_some(rings)
}

/// The part in view once the view has rested a moment (none before it was drawn): panning does not ask for the
/// statistics of every place it passes.
fn settled_view(ui: &Ui, view: &crate::map_view::MapView, salt: &str) -> Option<[f64; 4]> {
    let b = view.visible().map(|(_, b)| b.map(f64::from))?;
    let id = egui::Id::new(("view settled", salt));
    let now = ui.input(|i| i.time);
    let (last, since, used): ([f64; 4], f64, Option<[f64; 4]>) =
        ui.data(|d| d.get_temp(id)).unwrap_or(([f64::NAN; 4], now, None));
    let (since, used) = if last != b {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(350));
        (now, used)
    } else if now - since >= 0.3 || used.is_none() {
        (since, Some(b))
    } else {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        (since, used)
    };
    ui.data_mut(|d| d.insert_temp(id, (b, since, used)));
    used
}

/// An area in square metres (or cells) in a unit, as text.
fn area_in(m2: Option<f64>, cells: f64, unit: AreaUnit) -> String {
    match (unit, m2) {
        (AreaUnit::Hectares, Some(a)) => format!("{:.2} ha", a / 1e4),
        (AreaUnit::SquareKm, Some(a)) => format!("{:.3} km²", a / 1e6),
        _ => format!("{} cells", cells.round()),
    }
}

/// The area of each class of the map (or its values' statistics) in a part of it: the whole map, the part in view,
/// the polygon drawn with the Measure tool, or the polygons selected in the table of attributes; in hectares, km²
/// or cells, and a share of the cells with a value.
#[allow(clippy::too_many_arguments)]
fn region_section(
    ui: &mut Ui,
    s: &mut Session,
    sh: &mut Shown,
    src: &Source,
    l: &Look,
    legend: Option<&[terraflux_ops::legend::Class]>,
    salt: &str,
) {
    let classes = matches!(l.coloring, Coloring::Classes(_));
    theme::section(ui, if classes { "Area of the classes" } else { "Statistics" });
    let id = egui::Id::new(("region scope", salt));
    let mut scope: Scope = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let drawn = sh.view.measuring.as_ref().filter(|m| m.points.len() >= 3).map(|m| vec![m.points.clone()]);
    let selected = selected_rings(s, sh, ui.ctx(), src.grid());
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut scope, Scope::Map, "map").on_hover_text("the whole map");
        ui.selectable_value(&mut scope, Scope::View, "view").on_hover_text("the part of the map in view");
        ui.add_enabled_ui(drawn.is_some(), |ui| {
            ui.selectable_value(&mut scope, Scope::Drawn, "polygon")
                .on_hover_text("the polygon of the line measured (Measure, three points or more)")
                .on_disabled_hover_text("draw a polygon with Measure (M): three points or more");
        });
        ui.add_enabled_ui(selected.is_some(), |ui| {
            ui.selectable_value(&mut scope, Scope::Selected, "selected")
                .on_hover_text("the polygons selected in the table of attributes")
                .on_disabled_hover_text("select polygons in the table of attributes of a vector layer");
        });
    });
    ui.data_mut(|d| d.insert_temp(id, scope));
    let part = match scope {
        Scope::Map => Some(crate::region::Part::Map),
        Scope::View => settled_view(ui, &sh.view, salt).map(crate::region::Part::Window),
        Scope::Drawn => drawn.map(crate::region::Part::Polygons),
        Scope::Selected => selected.map(crate::region::Part::Polygons),
    };
    let Some(part) = part else {
        let why = match scope {
            Scope::View => "the map not drawn yet",
            Scope::Drawn => "no polygon drawn: Measure (M), three points or more",
            _ => "no polygon selected in the table of attributes",
        };
        ui.label(RichText::new(why).weak().size(11.0));
        return;
    };
    let Some(st) = s.regions.get(ui.ctx(), src, &part, classes) else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("counting...").weak());
        });
        return;
    };
    let uid = egui::Id::new(("region unit", salt));
    let mut unit: AreaUnit = ui.data(|d| d.get_temp(uid)).unwrap_or_default();
    if st.area.is_none() {
        unit = AreaUnit::Cells;
    }
    let mut text = String::new();
    if st.cells == 0.0 {
        ui.label(RichText::new("no cell with a value here").weak());
    } else if classes {
        ui.horizontal(|ui| {
            if st.area.is_some() {
                ui.selectable_value(&mut unit, AreaUnit::Hectares, "ha");
                ui.selectable_value(&mut unit, AreaUnit::SquareKm, "km²");
            }
            ui.selectable_value(&mut unit, AreaUnit::Cells, "cells");
            ui.data_mut(|d| d.insert_temp(uid, unit));
        });
        text.push_str("class\tcells\tm2\tha\tkm2\tpercent\n");
        for c in &st.classes {
            let name = crate::legend_view::name(l, legend, c.value);
            let share = st.share(c);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 2.0, l.coloring.colour(c.value));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("{share:5.1}%")).monospace().size(11.0));
                    ui.label(RichText::new(area_in(c.area, c.cells, unit)).monospace().size(11.0));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&name).truncate());
                    });
                });
            });
            let (m2, ha, km2) = match c.area {
                Some(a) => (format!("{a:.1}"), format!("{:.4}", a / 1e4), format!("{:.6}", a / 1e6)),
                None => Default::default(),
            };
            text.push_str(&format!("{name}\t{}\t{m2}\t{ha}\t{km2}\t{share:.3}\n", c.cells.round()));
        }
        ui.label(RichText::new(format!("all: {} with a value", area_in(st.area, st.cells, unit))).weak().size(11.0));
    } else {
        let c = crate::map_view::cell_text;
        let rows = [
            ("cells", format!("{}", st.cells.round())),
            ("area", area_in(st.area, st.cells, if unit == AreaUnit::Cells { AreaUnit::Hectares } else { unit })),
            ("average", c(st.mean)),
            ("minimum", c(st.min)),
            ("maximum", c(st.max)),
            ("sum", c(st.sum)),
            ("standard deviation", c(st.sd)),
        ];
        egui::Grid::new(("region values", salt)).num_columns(2).spacing([12.0, 2.0]).show(ui, |ui| {
            for (k, v) in &rows {
                if *k == "area" && st.area.is_none() {
                    continue;
                }
                ui.label(RichText::new(*k).weak().size(11.0));
                ui.label(RichText::new(v).monospace().size(11.0));
                ui.end_row();
            }
        });
        text = rows.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
    }
    ui.horizontal(|ui| {
        if st.cells > 0.0 && ui.small_button("Copy").on_hover_text("the numbers, tab-separated").clicked() {
            ui.ctx().copy_text(text);
        }
        if st.empty > 0.0 {
            ui.label(RichText::new(format!("{} cells without a value", st.empty.round())).weak().size(10.5));
        }
    });
    if st.step > 1 {
        ui.label(
            RichText::new(format!("from a sample: a cell in every {} rows and columns", st.step)).weak().size(10.5),
        );
    }
}

/// The profile of the map along the line measured (two points or more): its values by the distance, or the classes
/// crossed; the place under the pointer on the chart marked on the map.
fn profile_section(
    ui: &mut Ui,
    s: &mut Session,
    sh: &mut Shown,
    src: &Source,
    l: &Look,
    legend: Option<&[terraflux_ops::legend::Class]>,
    salt: &str,
) {
    let marked = egui::Id::new(("profile marks", salt));
    let line = sh.view.measuring.as_ref().filter(|m| m.points.len() >= 2).map(|m| m.points.clone());
    let mut mark = None;
    if let Some(line) = line {
        ui.add_space(8.0);
        theme::section(ui, "Profile along the line");
        let key = crate::profile::key(&line);
        match s.profiles.get(ui.ctx(), src, key, move |src| crate::profile::of(src, &line)) {
            Some(p) => {
                let name = |v: f64| crate::legend_view::name(l, legend, v);
                mark = crate::profile::show(ui, &p, &l.coloring, &name, egui::Id::new(("profile", salt)));
            }
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("the profile...").weak());
                });
            }
        }
    }
    // (the cross on the map only while the pointer is over the chart; let go once when it leaves)
    let was: bool = ui.data(|d| d.get_temp(marked)).unwrap_or(false);
    match mark {
        Some(c) => sh.view.ghost = Some(Vec2::new(c[0] as f32, c[1] as f32)),
        None if was => sh.view.ghost = None,
        None => {}
    }
    ui.data_mut(|d| d.insert_temp(marked, mark.is_some()));
}

/// The maps compared that are other layers of the one shown (another step of a series...) one layer on with it,
/// from the last to the first again: playing, every view keeps its distance from the map shown.
pub fn step_together(cmp: &mut Compare, layers: usize) {
    let on = |w: &mut Option<CompareWith>| {
        if let Some(CompareWith::Layer(j)) = w {
            *j = (*j + 1) % layers.max(1);
        }
    };
    on(&mut cmp.with);
    for b in &mut cmp.more {
        on(&mut b.with);
    }
}

/// Side by side, the views more (up to [`MOST_VIEWS`] in all): the map of each (another output of the run, or
/// another layer of the map shown, of its `names`), taken away; another view added, with a map not shown yet. The
/// layers of each view (the compared one too): the Viewer's `main`, or a list of its own.
#[allow(clippy::too_many_arguments)]
fn beside_controls(
    ui: &mut Ui,
    s: &Session,
    r: &Registry,
    cmp: &mut Compare,
    main: &[Layer],
    others: &[(String, String)],
    names: &[String],
    k: usize,
    salt: &str,
) {
    view_layers(ui, s, r, &mut cmp.layers, main, "view 2", salt);
    // (a view's map gone from the run, or a layer the map no longer has: to be chosen again)
    for b in &mut cmp.more {
        match &b.with {
            Some(CompareWith::Layer(j)) if *j >= names.len() || names.len() < 2 => b.with = None,
            Some(CompareWith::Output(n, p)) if !others.iter().any(|(a, c)| a == n && c == p) => b.with = None,
            _ => {}
        }
    }
    let shown = |w: &Option<CompareWith>| match w {
        None => "choose its map".to_string(),
        Some(CompareWith::Layer(j)) => names.get(*j).cloned().unwrap_or_default(),
        Some(CompareWith::Output(n, p)) => output_name(n, p),
    };
    let mut gone = None;
    for (i, b) in cmp.more.iter_mut().enumerate() {
        let was = b.with.clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("view {}", i + 3)).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("x").on_hover_text("this view no longer").clicked() {
                    gone = Some(i);
                }
                egui::ComboBox::from_id_salt(("beside", salt, i))
                    .selected_text(shown(&b.with))
                    .width((ui.available_width() - 4.0).clamp(60.0, 180.0))
                    .truncate()
                    .show_ui(ui, |ui| {
                        if names.len() > 1 {
                            for (j, name) in names.iter().enumerate() {
                                ui.selectable_value(&mut b.with, Some(CompareWith::Layer(j)), name);
                            }
                            ui.separator();
                        }
                        for (n, p) in others {
                            ui.selectable_value(
                                &mut b.with,
                                Some(CompareWith::Output(n.clone(), p.clone())),
                                output_name(n, p),
                            );
                        }
                    });
            });
        });
        if b.with != was {
            b.band = None;
        }
        band_choice(ui, egui::Id::new(("beside band", salt, i)), &compared_names(s, &b.with), &mut b.band);
        view_layers(ui, s, r, &mut b.layers, main, &format!("view {}", i + 3), salt);
    }
    if let Some(i) = gone {
        cmp.more.remove(i);
    }
    if 2 + cmp.more.len() < MOST_VIEWS {
        // (a map not in a view yet: another output, else another layer)
        let taken = |w: &CompareWith| {
            *w == CompareWith::Layer(k)
                || cmp.with.as_ref() == Some(w)
                || cmp.more.iter().any(|b| b.with.as_ref() == Some(w))
        };
        let next = others
            .iter()
            .map(|(n, p)| CompareWith::Output(n.clone(), p.clone()))
            .chain((0..names.len()).filter(|_| names.len() > 1).map(CompareWith::Layer))
            .find(|w| !taken(w));
        if ui
            .add_enabled(next.is_some(), egui::Button::new("Another view"))
            .on_hover_text("one more map side by side, up to four views that move together")
            .clicked()
            && let Some(w) = next
        {
            cmp.more.push(Beside::new(w));
        }
    }
}

/// The layers a view side by side draws, compactly: the Viewer's (`main`, the default), or a list of its own
/// (started as a copy of the Viewer's): shown or hidden, opacity, taken away, and the run's maps and features to add.
fn view_layers(
    ui: &mut Ui,
    s: &Session,
    r: &Registry,
    own: &mut Option<Vec<Layer>>,
    main: &[Layer],
    view: &str,
    salt: &str,
) {
    let text = match own {
        None => format!("{view}: the layers of the map shown"),
        Some(l) => format!("{view}: its own layers ({})", l.len()),
    };
    egui::CollapsingHeader::new(RichText::new(text).size(11.5)).id_salt(("view layers", salt, view)).show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui.selectable_label(own.is_none(), "same as the map shown").clicked() {
                *own = None;
            }
            if ui
                .selectable_label(own.is_some(), "its own")
                .on_hover_text("this view draws a list of layers of its own, started as a copy of the map shown's")
                .clicked()
                && own.is_none()
            {
                *own = Some(main.to_vec());
            }
        });
        let Some(list) = own else { return };
        let vectors = vector_values(s, r);
        let mut gone = None;
        for i in (0..list.len()).rev() {
            let vector = vectors.iter().any(|(n, p, _)| list[i].is(n, p));
            let name = list[i].name_by(made_of(s, &list[i]).as_deref(), |n, p, b| band_name(s, n, p, b));
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("x").on_hover_text("no longer a layer of this view").clicked() {
                        gone = Some(i);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.checkbox(&mut list[i].visible, "").on_hover_text("shown in this view, or hidden");
                        ui.add(egui::Label::new(name).truncate());
                    });
                });
            });
            if list[i].visible && !vector {
                ui.indent(("view layer", salt, view, i), |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 110.0).clamp(40.0, 160.0);
                    ui.add(egui::Slider::new(&mut list[i].opacity, 0.0..=1.0).text("opacity"));
                });
            }
        }
        if let Some(i) = gone {
            list.remove(i);
        }
        // the run's maps and features not in the list yet
        let more: Vec<(String, String)> = map_values(s, r, ("", ""))
            .into_iter()
            .chain(vectors.iter().map(|(n, p, _)| (n.clone(), p.clone())))
            .filter(|(n, p)| !list.iter().any(|l| l.is(n, p)))
            .collect();
        ui.add_enabled_ui(!more.is_empty(), |ui| {
            ui.menu_button("Add a layer", |ui| {
                for (n, p) in &more {
                    if ui.button(output_name(n, p)).clicked() {
                        list.push(Layer::new(n, p));
                        ui.close();
                    }
                }
            });
        });
    });
}

/// A map compared with the one shown: its source, its name, its look (none while it is being made).
type Compared = (Source, String, Option<crate::app::Look>);

/// The maps (a stack's bands, a series' steps) of the output `with` is, by name (none for a map or another layer).
fn compared_names(s: &Session, with: &Option<CompareWith>) -> Vec<String> {
    match with {
        Some(CompareWith::Output(n, p)) => s.value_of(n, p).map(|v| maps_of(&v).1).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The band of an output compared, to choose among its maps' `names` (nothing drawn for one map): the first when
/// none is chosen.
fn band_choice(ui: &mut Ui, id: egui::Id, names: &[String], band: &mut Option<usize>) {
    if names.len() < 2 {
        return;
    }
    let at = band.unwrap_or(0).min(names.len() - 1);
    ui.horizontal(|ui| {
        ui.label(RichText::new("band").weak());
        egui::ComboBox::from_id_salt(id)
            .selected_text(names[at].as_str())
            .width((ui.available_width() - 8.0).clamp(60.0, 180.0))
            .truncate()
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    if ui.selectable_label(i == at, name).clicked() {
                        *band = Some(i);
                    }
                }
            })
            .response
            .on_hover_text("the band of the stack (or the step of the series) compared");
    });
}

/// The map `with` compared with the one shown (a layer of its `maps`, named by `names` after its `title`, in its
/// `palette`; or another output of the run, in its own colours and legend, its `band` when it has several).
#[allow(clippy::too_many_arguments)]
fn compared_map(
    s: &mut Session,
    ctx: &egui::Context,
    with: &CompareWith,
    band: Option<usize>,
    maps: &[Source],
    names: &[String],
    title: &str,
    palette: Palette,
) -> Option<Compared> {
    match with {
        CompareWith::Layer(j) if *j < maps.len() => {
            let src = maps[*j].clone();
            let l = s.looks.get(ctx, &src, palette);
            Some((src, format!("{title} {}", names[*j]), l))
        }
        CompareWith::Output(n, p) => {
            let (src, name, look) = output_map(s, ctx, n, p, band)?;
            // (the band named when the output has several)
            let name = match band {
                Some(b) if s.value_of(n, p).is_some_and(|v| maps_of(&v).0.len() > 1) => {
                    format!("{name} {}", band_name(s, n, p, b))
                }
                _ => name,
            };
            Some((src, name, look))
        }
        _ => None,
    }
}

/// An output of the run as a map: its source (a stack's first layer...), its name, its look in its own colours
/// and legend (none while it is being made).
fn output_map(s: &mut Session, ctx: &egui::Context, n: &str, p: &str, band: Option<usize>) -> Option<Compared> {
    // objects compared: their fill in the colours of their classes (a colour each when they have none), no look to
    // work out; two classified ones make a difference of classes, the cells whose class changed
    if let Some(Value::Objects(o)) = s.value_of(n, p) {
        let f = if o.classes.is_empty() {
            crate::objects_view::fill(&o, crate::objects_view::Fill::Random)
        } else {
            objects_fill(&o, None)
        };
        let look = Look { coloring: f.coloring.clone(), counts: f.counts.clone(), product: None };
        return Some((Source::from(&f.map), output_name(n, p), Some(look)));
    }
    let src = s.value_of(n, p).as_ref().and_then(|v| layer_source(v, band))?;
    let (made, mut hint) = producer(s, n, p);
    hint.push_str(p);
    let pal = s.palettes.get(&(n.to_string(), p.to_string())).copied().unwrap_or_else(|| Palette::of(made, &hint));
    let l = s.looks.get(ctx, &src, pal).map(|l| ranged(l, s.ranges.get(&(n.to_string(), p.to_string())).copied()));
    let l = match (l, crate::legend_view::legend_of(s, n, p, &src)) {
        (Some(l), Some(c)) => Some(crate::legend_view::apply(&l, &c)),
        (l, _) => l,
    };
    Some((src, output_name(n, p), l))
}

/// The difference of the maps compared, drawn in the view of the map compared, which follows the map shown's (the
/// place kept, also when the difference is of fewer cells than the map); what is under the pointer and the cell
/// picked (traced) as cells of the map shown.
fn show_difference(
    ui: &mut Ui,
    sh: &mut Shown,
    main: &Source,
    rasters: &[crate::map_view::RasterLayer],
    overlays: &[crate::vector_tiles::Overlay],
) -> Option<Hover> {
    let d = match sh.compare.difference.shown() {
        Some(Ok(d)) => d.clone(),
        Some(Err(e)) => {
            let e = e.clone();
            ui.centered_and_justified(|ui| ui.label(RichText::new(e).color(ui.visuals().error_fg_color)));
            return None;
        }
        None => {
            ui.centered_and_justified(|ui| ui.spinner());
            return None;
        }
    };
    let Some(link) = Link::between(d.source.grid(), main.grid()) else {
        let e = crate::reproject::refusal(d.source.grid(), main.grid());
        ui.centered_and_justified(|ui| ui.label(RichText::new(e).color(ui.visuals().error_fg_color)));
        return None;
    };
    // (the world under it as the map shown has it; the view where that one's is, before it is drawn)
    let (basemap, transparency, hide) = (sh.view.basemap, sh.view.transparency, sh.view.hide_data);
    let (zoom, center) = sh.view.camera();
    let v = &mut sh.compare.view;
    (v.basemap, v.transparency, v.hide_data) = (basemap, transparency, hide);
    v.aids = sh.view.aids;
    v.hold(d.source.size());
    let at = link.to_own(center);
    // (the map shown never drawn yet, as when the Viewer opens on the difference: this view fits itself, and the
    // map's follows it)
    if zoom > 0.0 && at.x.is_finite() && at.y.is_finite() {
        v.set_camera(zoom * link.scale_at(at), at);
    }
    let before = [sh.view.camera(), v.camera()];
    let mut hover = v.show_stacked(ui, &d.source, &d.coloring, rasters, overlays);
    follow(&mut sh.view, &mut sh.compare.view, link, before);
    (sh.view.ghost, sh.compare.view.ghost) = (None, None);
    let step = d.step;
    if let Some(h) = &mut hover {
        (h.row, h.col) = (h.row * step, h.col * step);
    }
    let picked = sh.compare.view.picked;
    if picked != sh.compare.difference.picked {
        sh.compare.difference.picked = picked;
        sh.view.picked = picked.map(|(r, c)| (r * step, c * step));
    }
    if let Some(t) = sh.compare.view.trace_request.take() {
        sh.view.trace_request = Some(t);
    }
    hover
}

/// Under the legend of a difference of classes: the button of the window of the matrix, and the transition singled
/// out on the map (with a button to show them all again).
fn transition_controls(ui: &mut Ui, d: &mut Difference, m: &crate::difference::Matrix) {
    if ui
        .add(egui::Button::new("Transition matrix...").selected(d.matrix.open))
        .on_hover_text(
            "every class before to every class after, in hectares or %, with the gains, losses, net change and swap \
             of each; a cell clicked shows only that transition on the map",
        )
        .clicked()
    {
        d.matrix.open = !d.matrix.open;
    }
    if let Some((p, q)) = d.focus {
        let name = |list: &[(i64, String)], v: i64| {
            list.iter().find(|(k, _)| *k == v).map_or(v.to_string(), |(_, n)| n.clone())
        };
        ui.horizontal_wrapped(|ui| {
            if !matches!(&d.focused, Some((g, _)) if *g == (p, q)) {
                ui.spinner();
            }
            ui.label(RichText::new(format!("only {} -> {}", name(&m.from, p), name(&m.to, q))).size(11.0));
            if ui.small_button("Show all").clicked() {
                d.focus = None;
            }
        });
    }
}

/// Two maps side by side, each in a view of its own, and up to two more (`more`: a map, or why there is none; an
/// empty why while its colours are made): the views moving together (the pointer over one marked in the others),
/// each named at its top; two or three in a row, four in two rows. What is under the pointer, over any. The views
/// draw the layers of the Viewer (`shared`: maps, then vector features) unless they have layers of their own
/// (`own`: the compared view's, then the views more's).
fn side_by_side(
    ui: &mut Ui,
    sh: &mut Shown,
    left: (&Source, &Coloring, &str),
    right: (&Source, &Coloring, &str),
    more: &[Result<(Source, Coloring, String), String>],
    shared: (&[crate::map_view::RasterLayer], &[crate::vector_tiles::Overlay]),
    own: &[Option<Drawn>],
) -> Option<Hover> {
    let Some(place) = Link::between(right.0.grid(), left.0.grid()) else {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(crate::reproject::refusal(right.0.grid(), left.0.grid()))
                    .color(ui.visuals().error_fg_color),
            );
        });
        return None;
    };
    let more = &more[..more.len().min(sh.compare.more.len()).min(MOST_VIEWS - 2)];
    let full = ui.available_rect_before_wrap();
    let gap = 4.0;
    let n = 2 + more.len();
    let (cols, rows) = if n == 4 { (2, 2) } else { (n, 1) };
    let w = (full.width() - gap * (cols - 1) as f32) / cols as f32;
    let h = (full.height() - gap * (rows - 1) as f32) / rows as f32;
    let rects: Vec<Rect> = (0..n)
        .map(|i| {
            let at = Vec2::new((i % cols) as f32 * (w + gap), (i / cols) as f32 * (h + gap));
            Rect::from_min_size(full.min + at, Vec2::new(w, h))
        })
        .collect();
    // (the others see the world under them as this one does; a view more starts where this one is)
    let (basemap, transparency, hide) = (sh.view.basemap, sh.view.transparency, sh.view.hide_data);
    let (zoom, center) = sh.view.camera();
    let Compare { view: compared, more: views, .. } = &mut sh.compare;
    (compared.basemap, compared.transparency, compared.hide_data) = (basemap, transparency, hide);
    compared.aids = sh.view.aids;
    // (the views that draw the Viewer's vector layers outline the features selected; one with layers of its own
    // draws other vectors)
    let has_own = |i: usize| own.get(i).is_some_and(|o| o.is_some());
    compared.selected = if has_own(0) { None } else { sh.view.selected.clone() };
    // (each view's grid on this map's: a place, or carried when of another coordinate system)
    let mut places: Vec<Link> = vec![SAME_PLACE.into(), place];
    // the views more drawn (their links to this map's grid), or why not
    let mut drawn: Vec<Result<Link, String>> = Vec::new();
    for (i, (m, b)) in more.iter().zip(views.iter_mut()).enumerate() {
        let p = match m {
            Ok((src, _, _)) => Link::between(src.grid(), left.0.grid())
                .ok_or_else(|| crate::reproject::refusal(src.grid(), left.0.grid()).to_string()),
            Err(e) => Err(e.clone()),
        };
        if let (Ok(p), Ok((src, _, _))) = (&p, m) {
            let v = &mut b.view;
            (v.basemap, v.transparency, v.hide_data) = (basemap, transparency, hide);
            v.aids = sh.view.aids;
            v.selected = if has_own(1 + i) { None } else { sh.view.selected.clone() };
            v.hold(src.size());
            let at = p.to_own(center);
            if at.x.is_finite() && at.y.is_finite() {
                v.set_camera(zoom * p.scale_at(at), at);
            }
            places.push(p.clone());
        }
        drawn.push(p);
    }
    // measuring: every view measures on its own (a click in one makes its line there), the box of numbers only in the
    // one worked on last
    {
        let mut all: Vec<&mut crate::map_view::MapView> = vec![&mut sh.view, &mut *compared];
        all.extend(views.iter_mut().zip(&drawn).filter(|(_, p)| p.is_ok()).map(|(b, _)| &mut b.view));
        crate::measure::together(&mut all);
        // (the place *Go to* found: in one view at a time, drawn in the others)
        crate::goto::together(&mut all);
    }
    let mut before = vec![sh.view.camera(), compared.camera()];
    before.extend(views.iter().zip(&drawn).filter(|(_, p)| p.is_ok()).map(|(b, _)| b.view.camera()));
    let named = |ui: &mut Ui, rect: Rect, name: &str| {
        let painter = ui.painter_at(rect);
        let galley = painter.layout_no_wrap(name.to_string(), egui::FontId::proportional(12.0), Color32::WHITE);
        let at = rect.left_top() + Vec2::new(10.0, 8.0);
        painter.rect_filled(
            Rect::from_min_size(at, galley.size()).expand2(Vec2::new(5.0, 2.0)),
            3.0,
            Color32::from_black_alpha(160),
        );
        painter.galley(at, galley, Color32::WHITE);
    };
    let mut hover = None;
    let mut draw = |ui: &mut Ui,
                    rect: Rect,
                    i: usize,
                    (src, coloring, name): (&Source, &Coloring, &str),
                    view: &mut crate::map_view::MapView,
                    // (the lines measured in the other views, drawn over this one, each carried by a link)
                    lines: &[(&crate::measure::Measure, Link)],
                    // (the places found by *Go to* in the other views, carried the same way)
                    marks: &[(crate::map_view::Mark, Link)]| {
        // (view 0 is the map shown, the layers of the Viewer's; the next ones the compared and the views more)
        let (rasters, overlays) = match i.checked_sub(1).and_then(|j| own.get(j)).and_then(|o| o.as_ref()) {
            Some(d) => (&d.rasters[..], &d.overlays[..]),
            None => shared,
        };
        let h = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(("side by side", i)), |ui| {
                let h = view.show_stacked(ui, src, coloring, rasters, overlays);
                for (l, link) in lines {
                    view.paint_measure(ui, l, link);
                }
                for (m, link) in marks {
                    view.paint_mark_beside(ui, m, link);
                }
                named(ui, rect, name);
                h
            })
            .inner;
        hover = hover.take().or(h);
    };
    // the lines measured, one per view that has points (as the view's own: cells of its grid), followed into the
    // others by the link between their grids
    let grids: Vec<Option<&terraflux_raster::Grid>> = [Some(left.0.grid()), Some(right.0.grid())]
        .into_iter()
        .chain(more.iter().map(|m| m.as_ref().ok().map(|(s, _, _)| s.grid())))
        .collect();
    let measured: Vec<(usize, crate::measure::Measure)> = std::iter::once(&sh.view)
        .chain(std::iter::once(&*compared))
        .chain(views.iter().map(|b| &b.view))
        .enumerate()
        .filter_map(|(i, v)| v.measuring.clone().filter(|l| !l.points.is_empty()).map(|l| (i, l)))
        .collect();
    let lines_for = |i: usize| -> Vec<(&crate::measure::Measure, Link)> {
        let Some(own) = grids.get(i).copied().flatten() else { return Vec::new() };
        measured
            .iter()
            .filter(|(from, _)| *from != i)
            .filter_map(|(from, l)| {
                let link = Link::between(own, grids.get(*from).copied().flatten()?)?;
                Some((l, link))
            })
            .collect()
    };
    let marked: Vec<(usize, crate::map_view::Mark)> = std::iter::once(&sh.view)
        .chain(std::iter::once(&*compared))
        .chain(views.iter().map(|b| &b.view))
        .enumerate()
        .filter_map(|(i, v)| v.mark.clone().map(|m| (i, m)))
        .collect();
    let marks_for = |i: usize| -> Vec<(crate::map_view::Mark, Link)> {
        let Some(own) = grids.get(i).copied().flatten() else { return Vec::new() };
        marked
            .iter()
            .filter(|(from, _)| *from != i)
            .filter_map(|(from, m)| {
                let link = Link::between(own, grids.get(*from).copied().flatten()?)?;
                Some((m.clone(), link))
            })
            .collect()
    };
    draw(ui, rects[0], 0, left, &mut sh.view, &lines_for(0), &marks_for(0));
    draw(ui, rects[1], 1, right, compared, &lines_for(1), &marks_for(1));
    for (i, ((m, p), b)) in more.iter().zip(&drawn).zip(views.iter_mut()).enumerate() {
        let rect = rects[2 + i];
        match (m, p) {
            (Ok((src, coloring, name)), Ok(_)) => {
                draw(ui, rect, 2 + i, (src, coloring, name), &mut b.view, &lines_for(2 + i), &marks_for(2 + i))
            }
            (_, Err(e)) => {
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(("side by side", 2 + i)), |ui| {
                    ui.centered_and_justified(|ui| {
                        if e.is_empty() {
                            ui.spinner();
                        } else {
                            ui.label(RichText::new(e).color(ui.visuals().weak_text_color()));
                        }
                    });
                });
                let name = match m {
                    Ok((_, _, name)) => name.clone(),
                    Err(_) => format!("view {}", 3 + i),
                };
                named(ui, rect, &name);
            }
            (Err(_), Ok(_)) => {}
        }
    }
    // the gaps between the views
    for c in 1..cols {
        let x = full.left() + c as f32 * (w + gap) - gap;
        let gap_rect = Rect::from_min_size(egui::pos2(x, full.top()), Vec2::new(gap, full.height()));
        ui.painter().rect_filled(gap_rect, 0.0, theme::bar());
    }
    for r in 1..rows {
        let y = full.top() + r as f32 * (h + gap) - gap;
        let gap_rect = Rect::from_min_size(egui::pos2(full.left(), y), Vec2::new(full.width(), gap));
        ui.painter().rect_filled(gap_rect, 0.0, theme::bar());
    }
    let mut all: Vec<&mut crate::map_view::MapView> = vec![&mut sh.view, compared];
    all.extend(views.iter_mut().zip(&drawn).filter(|(_, p)| p.is_ok()).map(|(b, _)| &mut b.view));
    follow_all(&mut all, &places, &before);
    hover
}

/// A cell of the map shown (`base`, its row and column) in every map of `all` (node, port), at the same place by
/// their coordinates: each map's name and the value there ("no value", "outside", "another coordinate system").
/// Kept while the cell and the maps are the same (a raster on disk is read a cell at a time).
fn cell_everywhere(
    s: &Session,
    all: &[(String, String)],
    base: &Source,
    row: usize,
    col: usize,
    salt: &str,
    ui: &Ui,
) -> Arc<Vec<(String, String)>> {
    // each map's source (a stack's first layer, rasters' chosen one), which layer it is and of how many
    let sources: Vec<Option<(Source, usize, usize)>> = all
        .iter()
        .map(|(n, p)| {
            let v = s.value_of(n, p)?;
            let (layer, layers) = match &v {
                Value::Stack(st) => (0, st.layers.len()),
                Value::Raster(r) => (r.chosen, r.layers.len()),
                Value::Series(items) => (0, items.len()),
                _ => (0, 1),
            };
            Some((first_source(&v)?, layer, layers))
        })
        .collect();
    let id = egui::Id::new((
        "cell everywhere",
        salt,
        row,
        col,
        base.key(),
        sources.iter().map(|x| x.as_ref().map(|(src, _, _)| src.key())).collect::<Vec<_>>(),
    ));
    if let Some(rows) = ui.data(|d| d.get_temp::<Arc<Vec<(String, String)>>>(id)) {
        return rows;
    }
    let at = Vec2::new(col as f32 + 0.5, row as f32 + 0.5);
    let rows: Vec<(String, String)> = all
        .iter()
        .zip(&sources)
        .map(|((n, p), src)| {
            let mut name = output_name(n, p);
            let value = match src {
                None => "not run".to_string(),
                Some((src, layer, layers)) => {
                    if *layers > 1 {
                        name.push_str(&format!(" (layer {} of {layers})", layer + 1));
                    }
                    match Link::between(src.grid(), base.grid()) {
                        None => "another coordinate system".to_string(),
                        Some(link) => {
                            // (a rotated grid, or another coordinate system: the cell carried through the link)
                            let c = link.to_own(at);
                            let (w, h) = src.size();
                            if !(c.x >= 0.0 && c.y >= 0.0 && c.x < w as f32 && c.y < h as f32) {
                                "outside".to_string()
                            } else {
                                let v = series_at(std::slice::from_ref(src), c.y as usize, c.x as usize)[0];
                                if v.is_nan() { "no value".to_string() } else { terraflux_ops::value::class_label(v) }
                            }
                        }
                    }
                }
            };
            (name, value)
        })
        .collect();
    let rows = Arc::new(rows);
    ui.data_mut(|d| d.insert_temp(id, rows.clone()));
    rows
}

/// A cell's values along maps (NaN where it has none): of maps in memory at once, of rasters on disk a cell's
/// window of each layer.
pub fn series_at(maps: &[Source], row: usize, col: usize) -> Vec<f64> {
    maps.iter()
        .map(|m| match m {
            Source::Map(map) => {
                let w = map.grid.width;
                if col < w && row < map.grid.height { map.data[row * w + col] } else { f64::NAN }
            }
            Source::Rasters(r, l) => {
                let win = terraflux_raster::tiff::Window { x0: col as i64, y0: row as i64, width: 1, height: 1 };
                r.window(*l, win).ok().and_then(|v| v.first().copied()).unwrap_or(f64::NAN)
            }
            Source::Blank(_) => f64::NAN,
            Source::Rgb(r) => series_at(&r.bands[..1], row, col)[0],
            Source::Shade(s) => series_at(std::slice::from_ref(&s.base), row, col)[0],
        })
        .collect()
}

/// The chart of a cell's values along the layers (by their names when they are numbers, as years are; else
/// their order), the layer shown marked; the layer clicked on it.
fn series_chart(
    ui: &mut Ui,
    values: &[f64],
    names: &[String],
    shown: usize,
    row: usize,
    col: usize,
    salt: &str,
) -> Option<usize> {
    use egui_plot::{Line, Plot, Points, VLine};
    ui.add_space(6.0);
    theme::section(ui, &format!("row {row}, column {col}"));
    let numbers: Option<Vec<f64>> = names.iter().map(|n| n.trim().parse::<f64>().ok()).collect();
    let xs: Vec<f64> = match numbers {
        Some(x) if x.len() == values.len() => x,
        _ => (0..values.len()).map(|i| i as f64).collect(),
    };
    let pts: Vec<[f64; 2]> = xs.iter().zip(values).filter(|(_, v)| !v.is_nan()).map(|(x, v)| [*x, *v]).collect();
    let mut clicked = None;
    let weak = ui.visuals().weak_text_color();
    let resp = crate::theme::plot(Plot::new(("series", salt)))
        .height(150.0)
        .allow_scroll(false)
        .show_background(false)
        .show(ui, |p| {
            let accent = crate::palette::seen(theme::accent());
            p.line(Line::new("values", pts.clone()).color(accent).width(1.8));
            p.points(Points::new("", pts.clone()).color(accent).radius(2.5));
            if let Some(x) = xs.get(shown) {
                p.vline(VLine::new("shown", *x).color(weak));
            }
            if p.response().clicked()
                && let Some(c) = p.pointer_coordinate()
            {
                clicked = xs
                    .iter()
                    .enumerate()
                    .min_by(|a, b| (a.1 - c.x).abs().total_cmp(&(b.1 - c.x).abs()))
                    .map(|(i, _)| i);
            }
        });
    resp.response.on_hover_text("the cell's value in every layer; click to show a layer");
    clicked
}

/// A value that is not a map: a table, a number, a text, or what it is.
fn other(ui: &mut Ui, v: &Value) {
    match v {
        Value::Number(x) => {
            ui.label(RichText::new(format!("{x}")).size(20.0).strong());
        }
        Value::Integer(x) => {
            ui.label(RichText::new(format!("{x}")).size(20.0).strong());
        }
        Value::Bool(x) => {
            ui.label(RichText::new(format!("{x}")).size(20.0).strong());
        }
        Value::Text(t) => {
            ui.label(RichText::new(t).monospace());
        }
        Value::Json(j) => {
            ui.label(RichText::new(serde_json::to_string_pretty(j).unwrap_or_default()).monospace());
        }
        v => {
            ui.label(RichText::new(format!("a {:?}", v.ty())).weak());
        }
    }
}

/// A rule of a reclassification as the table shows it: the values it takes (`from`: a value, values, `*`, or
/// where a range starts), where the range ends (`to`, empty for values), the value they get (`becomes`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RuleRow {
    pub from: String,
    pub to: String,
    pub becomes: String,
}

impl RuleRow {
    pub fn new(from: &str, to: &str, becomes: &str) -> Self {
        RuleRow { from: from.into(), to: to.into(), becomes: becomes.into() }
    }

    fn is_empty(&self) -> bool {
        self.from.trim().is_empty() && self.to.trim().is_empty() && self.becomes.trim().is_empty()
    }
}

/// The rules of a reclassification as rows, from its text (a rule per line or `;`): `from -> becomes`, a range
/// `a..b` its own `from` and `to`; a line of three fields without `->` (`0 10 2`) is from, to, becomes. Lines
/// of tabs are rows as they are being written ([`rule_draft`]), their fields as typed.
pub fn rule_rows(text: &str) -> Vec<RuleRow> {
    let mut rows = Vec::new();
    for line in text.split('\n') {
        if line.contains('\t') {
            let mut f = line.splitn(3, '\t');
            let mut next = || f.next().unwrap_or("").to_string();
            rows.push(RuleRow { from: next(), to: next(), becomes: next() });
            continue;
        }
        for l in line.split(';').map(str::trim).filter(|l| !l.is_empty()) {
            let fields: Vec<&str> = l.split([' ', ',']).map(str::trim).filter(|f| !f.is_empty()).collect();
            rows.push(match l.split_once("->") {
                Some((a, b)) => {
                    let (a, b) = (a.trim(), b.trim());
                    match a.split_once("..") {
                        Some((x, y)) if !a.contains([' ', ',']) => RuleRow::new(x, y, b),
                        _ => RuleRow::new(a, "", b),
                    }
                }
                None if fields.len() == 3 => RuleRow::new(fields[0], fields[1], fields[2]),
                None => RuleRow::new(l, "", ""),
            });
        }
    }
    rows
}

/// The text of rows of rules (rows with nothing in them left out): `from -> becomes`, or `from..to -> becomes`
/// when the row has a `to` (`-inf..to` without a `from`: every value up to it).
pub fn rule_text(rows: &[RuleRow]) -> String {
    rows.iter()
        .filter(|r| !r.is_empty())
        .map(|r| {
            let (from, to, becomes) = (r.from.trim(), r.to.trim(), r.becomes.trim());
            match (from.is_empty(), to.is_empty()) {
                (_, true) => format!("{from} -> {becomes}"),
                (true, false) => format!("-inf..{to} -> {becomes}"),
                (false, false) => format!("{from}..{to} -> {becomes}"),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Rows as they are being written (empty ones too, their fields as typed): a line of tabs each.
fn rule_draft(rows: &[RuleRow]) -> String {
    rows.iter().map(|r| format!("{}\t{}\t{}", r.from, r.to, r.becomes)).collect::<Vec<_>>().join("\n")
}

/// A number as rules write it (whole numbers without a decimal point).
fn number(v: f64) -> String {
    let t = format!("{v:.6}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The rules of a `raster.reclassify` as a table: the values a rule takes, the value they get; the values of
/// the map it reads (its classes and their cells, or its range) to start from. What to change, if anything.
pub(crate) fn reclassify_rules(ui: &mut Ui, s: &mut Session, n: &Node, path: &[String]) -> Option<Result<(), String>> {
    let committed = match n.params.get("rules") {
        Some(serde_json::Value::String(t)) => t.clone(),
        Some(v) => v.to_string(),
        None => String::new(),
    };
    let key = "param.rules".to_string();
    let text = s.fields.entry(key.clone()).or_insert(committed.clone()).clone();
    let mut rows = rule_rows(&text);
    let mut commit = false;
    let weak = ui.visuals().weak_text_color();
    ui.label(RichText::new("Rules").strong());
    ui.label(
        RichText::new(
            "Each rule gives a new value to the values it takes; the first rule that takes a value gives it, and \
             values no rule takes stay as they are.",
        )
        .size(11.5)
        .color(weak),
    );
    // the values of the map read, to start from
    let input = match n.inputs.get("map") {
        Some(terraflux_graph::Source::Ref(reference)) => match terraflux_graph::Ref::parse(reference) {
            Ok(terraflux_graph::Ref::Port { node, port }) if path.is_empty() => s.value_of(&node, &port),
            _ => None,
        },
        _ => None,
    };
    let source = match &input {
        Some(Value::Map(m)) => Some(Source::from(m)),
        Some(Value::Raster(r)) => Some(Source::Rasters(r.clone(), r.chosen)),
        _ => None,
    };
    let look = source.as_ref().and_then(|src| s.looks.get(ui.ctx(), src, Palette::Auto));
    egui::Frame::new()
        .fill(theme::well())
        .corner_radius(crate::theme::rounded(4.0))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            match (&source, &look) {
                (None, _) => {
                    ui.label(
                        RichText::new("Connect a map and run it (ctrl+enter) to see its values here.")
                            .size(11.5)
                            .color(weak),
                    );
                }
                (Some(_), None) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("the values of the map...").size(11.5).color(weak));
                    });
                }
                (Some(_), Some(l)) => match &l.coloring {
                    Coloring::Classes(classes) => {
                        let total: usize = l.counts.iter().map(|(_, c)| c).sum::<usize>().max(1);
                        ui.label(RichText::new(format!("The map has {} classes:", classes.len())).size(11.5));
                        ui.horizontal_wrapped(|ui| {
                            for (v, col) in classes {
                                let cells = l.counts.iter().find(|(k, _)| k == v).map_or(0, |(_, c)| *c);
                                let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                                ui.painter().rect_filled(rect, 2.0, *col);
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({:.1}%)",
                                        number(*v),
                                        100.0 * cells as f64 / total as f64
                                    ))
                                    .size(11.5)
                                    .monospace(),
                                );
                                ui.add_space(4.0);
                            }
                        });
                        if ui
                        .small_button("A rule per class")
                        .on_hover_text(
                            "a row for every class of the map no rule takes yet, giving it its own value: then change \
                             the new values you want changed",
                        )
                        .clicked()
                    {
                        let taken: Vec<String> =
                            rows.iter().filter(|r| r.to.trim().is_empty()).map(|r| r.from.trim().to_string()).collect();
                        for (v, _) in classes {
                            let t = number(*v);
                            if !taken.contains(&t) {
                                rows.push(RuleRow::new(&t, "", &t));
                            }
                        }
                        commit = true;
                    }
                    }
                    Coloring::Continuous { min, max, .. } => {
                        ui.label(
                            RichText::new(format!(
                                "The map's values go from {} to {}: take them by ranges (from, to).",
                                number(*min),
                                number(*max)
                            ))
                            .size(11.5),
                        );
                        if ui
                            .small_button("4 equal ranges")
                            .on_hover_text("four rules of ranges of the same width, giving 1 to 4")
                            .clicked()
                        {
                            let w = (max - min) / 4.0;
                            rows.retain(|r| !r.is_empty());
                            for k in 0..4 {
                                let (a, b) = (min + w * k as f64, if k == 3 { *max } else { min + w * (k + 1) as f64 });
                                rows.push(RuleRow::new(&number(a), &number(b), &(k + 1).to_string()));
                            }
                            commit = true;
                        }
                    }
                    Coloring::Packed | Coloring::Shade { .. } => {}
                },
            }
        });
    ui.add_space(4.0);
    // the rules, a row each
    let mut gone = None;
    // the three fields share the pane's width ("->", the button and the gaps aside)
    let w = ((ui.available_width() - 70.0) / 3.4).clamp(40.0, 110.0);
    egui::Grid::new(("rules", &n.id)).num_columns(5).spacing([6.0, 4.0]).show(ui, |ui| {
        ui.label(RichText::new("from").size(11.0).color(weak)).on_hover_text(
            "the value the rule takes (1 2 3: several; *: every other value), or where its range starts",
        );
        ui.label(RichText::new("to").size(11.0).color(weak))
            .on_hover_text("where the range ends (both ends in); empty: only the values in from");
        ui.label("");
        ui.label(RichText::new("becomes").size(11.0).color(weak)).on_hover_text("the new value (nan: no data)");
        ui.end_row();
        for (k, r) in rows.iter_mut().enumerate() {
            let a = ui.add(egui::TextEdit::singleline(&mut r.from).desired_width(w * 1.4).hint_text("1 2 3 or *"));
            let b = ui.add(egui::TextEdit::singleline(&mut r.to).desired_width(w).hint_text("end"));
            ui.label("->");
            let c = ui.add(egui::TextEdit::singleline(&mut r.becomes).desired_width(w).hint_text("value"));
            if ui.small_button("x").on_hover_text("take this rule away").clicked() {
                gone = Some(k);
            }
            commit |= a.lost_focus() || b.lost_focus() || c.lost_focus();
            ui.end_row();
        }
    });
    if let Some(k) = gone {
        rows.remove(k);
        commit = true;
    }
    ui.horizontal(|ui| {
        if ui.button("+ a rule").clicked() {
            rows.push(RuleRow::default());
        }
        if ui.button("+ every other value").on_hover_text("a rule `* -> 0`: what no rule above takes").clicked() {
            rows.push(RuleRow::new("*", "", "0"));
            commit = true;
        }
    });
    egui::CollapsingHeader::new(RichText::new("How to write the values").size(11.5))
        .id_salt(("rules help", &n.id))
        .show(ui, |ui| {
            egui::Grid::new(("rules examples", &n.id)).num_columns(2).spacing([12.0, 2.0]).show(ui, |ui| {
                ui.label(RichText::new("from | to | becomes").size(11.0).color(weak));
                ui.label("");
                ui.end_row();
                for (rule, says) in [
                    ("3 |    | 1", "3 becomes 1"),
                    ("1 2 3 |    | 1", "1, 2 and 3 become 1"),
                    ("0 | 10 | 2", "from 0 to 10 (both in, decimals too) become 2"),
                    ("700 | inf | 3", "700 and above become 3"),
                    ("* |    | 0", "every value no rule above takes becomes 0"),
                    ("5 |    | nan", "5 becomes no data"),
                ] {
                    ui.label(RichText::new(rule).monospace());
                    ui.label(RichText::new(says).size(11.5));
                    ui.end_row();
                }
            });
            ui.label(
                RichText::new(
                    "For MSPA, say: the forest's classes become 2 and * becomes 1 (the background); cells without a \
                     value stay missing. In the model's file a range is written 0..10 -> 2.",
                )
                .size(11.0)
                .color(weak),
            );
        });
    // the rows as they are being written (empty ones too), until the next change of the model
    s.fields.insert(key, rule_draft(&rows));
    let new = rule_text(&rows);
    (commit && new != committed).then(|| crate::editor::set_param(&mut s.source, path, &n.id, "rules", &new))
}

/// A setting of a few values in a list: the default (when it may be left out), then its values (yes or no for a
/// setting of that type).
pub fn choice_param(
    ui: &mut Ui,
    s: &mut Session,
    n: &Node,
    path: &[String],
    spec: &terraflux_graph::PortSpec,
    current: &str,
) -> Option<Result<(), String>> {
    let options: Vec<String> =
        if spec.choices.is_empty() { vec!["true".into(), "false".into()] } else { spec.choices.clone() };
    let mut out = None;
    let shown = if current.is_empty() { "default".to_string() } else { current.to_string() };
    egui::ComboBox::from_id_salt(("param", &n.id, &spec.name))
        .selected_text(shown)
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            if !spec.required
                && ui.selectable_label(current.is_empty(), "default").on_hover_text(&spec.doc).clicked()
                && !current.is_empty()
            {
                out = Some(crate::editor::set_param(&mut s.source, path, &n.id, &spec.name, ""));
            }
            for o in &options {
                if ui.selectable_label(current == o, o).clicked() && current != o {
                    out = Some(crate::editor::set_param(&mut s.source, path, &n.id, &spec.name, o));
                }
            }
        })
        .response
        .on_hover_text(&spec.doc);
    out
}

/// The metrics of a landscape metrics node (its setting `param`): all of its level (the default), or some, chosen
/// by type (area and edge, shape, core area...) or one by one. The signatures' lists of landscape and class
/// metrics are none by default.
pub fn metrics_param(
    ui: &mut Ui,
    s: &mut Session,
    n: &Node,
    path: &[String],
    param: &str,
) -> Option<Result<(), String>> {
    use terraflux_ops::lsm_catalog::METRICS;
    let level = match (n.op.as_str(), param) {
        (_, "landscape_metrics") => "landscape",
        (_, "class_metrics") => "class",
        ("metrics.patch", _) => "patch",
        ("metrics.class", _) => "class",
        ("metrics.sample" | "metrics.series", _) => {
            n.params.get("level").and_then(|v| v.as_str()).unwrap_or("landscape")
        }
        _ => "landscape",
    };
    // "all" when none is chosen, but for the signatures' lists
    let empty = if param == "metrics" { "all" } else { "none" };
    let named: Vec<String> = match n.params.get(param) {
        Some(serde_json::Value::String(m)) => vec![m.clone()],
        Some(serde_json::Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        _ => Vec::new(),
    };
    // the names as the catalogue has them (lsm_c_ca is ca)
    let chosen: Vec<&'static str> =
        named.iter().filter_map(|m| terraflux_ops::metrics::find(level, m).map(|x| x.metric)).collect();
    let of_level: Vec<_> = METRICS.iter().filter(|m| m.level == level).collect();
    let mut kinds: Vec<&str> = Vec::new();
    for m in &of_level {
        if !kinds.contains(&m.kind) {
            kinds.push(m.kind);
        }
    }
    let shown = match chosen.len() {
        0 => empty.to_string(),
        1..=4 => chosen.join(", "),
        k => format!("{k} metrics"),
    };
    let mut set: Vec<&'static str> = chosen.clone();
    let mut changed = false;
    egui::ComboBox::from_id_salt((param, &n.id))
        .selected_text(shown)
        .width(ui.available_width() - 8.0)
        .height(460.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut all = set.is_empty();
            let hint = if param == "metrics" { "every metric of the level" } else { "no metric of the level" };
            if ui.checkbox(&mut all, RichText::new(empty).strong()).on_hover_text(hint).changed() && all {
                set.clear();
                changed = true;
            }
            ui.separator();
            for kind in &kinds {
                let of: Vec<&'static str> = of_level.iter().filter(|m| m.kind == *kind).map(|m| m.metric).collect();
                let k = of.iter().filter(|m| set.contains(m)).count();
                let id = ui.make_persistent_id(("metrics kind", &n.id, param, kind));
                egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
                    .show_header(ui, |ui| {
                        let mut on = k == of.len();
                        let label = format!("{} ({k}/{})", kind.trim_end_matches(" metric"), of.len());
                        if ui.add(egui::Checkbox::new(&mut on, label).indeterminate(k > 0 && k < of.len())).changed() {
                            set.retain(|m| !of.contains(m));
                            if on {
                                set.extend(&of);
                            }
                            changed = true;
                        }
                    })
                    .body(|ui| {
                        for m in of_level.iter().filter(|m| m.kind == *kind) {
                            let mut on = set.contains(&m.metric);
                            let extra = if m.extra { " (FRAGSTATS)" } else { "" };
                            if ui.checkbox(&mut on, format!("{} · {}{extra}", m.metric, m.name)).changed() {
                                set.retain(|x| *x != m.metric);
                                if on {
                                    set.push(m.metric);
                                }
                                changed = true;
                            }
                        }
                    });
            }
        });
    if !changed {
        return None;
    }
    // in the catalogue's order
    let ordered: Vec<&str> = of_level.iter().map(|m| m.metric).filter(|m| set.contains(m)).collect();
    let text = if ordered.is_empty() { String::new() } else { serde_json::to_string(&ordered).unwrap_or_default() };
    Some(crate::editor::set_param(&mut s.source, path, &n.id, param, &text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_species_are_values_and_no_classes() {
        let none = serde_json::Map::new();
        let richness = [1.0, 2.0, 3.0, 5.0, 8.0, 11.0];
        let look = |op: &str| Palette::of(Palette::made(op, "maps", &none), "maps").look(&richness);
        assert!(matches!(look("bio.spatial").coloring, Coloring::Continuous { .. }));
        assert!(matches!(look("raster.reclassify").coloring, Coloring::Classes(_)));
    }

    #[test]
    fn the_maps_of_a_stack_named_by_their_years() {
        let v = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(by_year(v(&["landuse_1997", "landuse_2011", "landuse_2020"])), v(&["1997", "2011", "2020"]));
        assert_eq!(by_year(v(&["2010_forest", "2020_forest"])), v(&["2010", "2020"]));
        // (other names around the years, a year twice, a name without one: as they are)
        assert_eq!(by_year(v(&["forest_2010", "roads_2020"])), v(&["forest_2010", "roads_2020"]));
        assert_eq!(by_year(v(&["a_2010 b1", "a_2010 b2"])), v(&["a_2010 b1", "a_2010 b2"]));
        assert_eq!(by_year(v(&["landuse_2010", "landuse"])), v(&["landuse_2010", "landuse"]));
        assert_eq!(by_year(v(&["landuse_2010"])), v(&["landuse_2010"]));
    }

    #[test]
    fn the_library_finds_the_spatial_predicates_by_other_words() {
        let lib = Library::new(&Registry::standard());
        for q in ["dentro", "localização", "Localizacao", "within"] {
            let found: Vec<&str> = lib.find(q).iter().take(10).map(|e| e.name.as_str()).collect();
            assert!(found.contains(&"vector.select_by_location"), "{q}: {found:?}");
        }
        // (by its curated words, before the operators whose description only mentions it)
        assert_eq!(lib.find("within").first().map(|e| e.name.as_str()), Some("vector.select_by_location"));
        assert!(lib.find("juntar atributos por localizacao").iter().any(|e| e.name == "vector.spatial_join"));
    }

    #[test]
    fn a_preset_is_found_first_and_adds_its_operator_with_its_settings() {
        let presets = presets_library();
        assert_eq!(presets.find("within").first().map(|e| e.name.as_str()), Some("preset:within"));
        assert!(presets.find("dentro").iter().any(|e| e.name == "preset:within"));
        assert!(presets.find("preset").is_empty(), "not by the prefix");
        let r = Registry::standard();
        let mut s = Session::blank();
        let (op, params) = crate::op_presets::resolve("preset:within");
        let id = add(&mut s, &r, &op, &params).unwrap();
        let n = s.source.scope(&[]).unwrap().iter().find(|n| n.id == id).unwrap();
        assert_eq!(n.op, "vector.select_by_location");
        assert_eq!(n.params.get("predicate"), Some(&serde_json::json!("within")));
        // (a plain operator: as it is)
        assert_eq!(crate::op_presets::resolve("raster.read").0, "raster.read");
        // (wired: the node made and its setting filled, as the plain add does)
        let id = fill_test(&mut s, &r);
        let n = s.source.scope(&[]).unwrap().iter().find(|n| n.id == id).unwrap();
        assert_eq!(n.params.get("predicate"), Some(&serde_json::json!("dwithin")));
    }

    /// A preset added by the path of a wire let go on the canvas (no node selected to read).
    fn fill_test(s: &mut Session, r: &Registry) -> String {
        let wire = Wire { refs: Vec::new(), at: [0.0, 0.0], screen: egui::Pos2::ZERO };
        add_wired(s, r, "preset:dwithin", &wire).unwrap()
    }

    #[test]
    fn a_folder_to_process_is_only_built_not_run() {
        let r = Registry::standard();
        let mut s = Session::blank();
        let folder = std::path::Path::new("data").join("tiles");
        let id = process_folder(&mut s, &r, &folder.to_string_lossy(), "landscape.mspa").unwrap();
        // its settings in the Node pane, but nothing in the preview: the run up to it does not start by itself
        assert_eq!(s.selected.as_deref(), Some(id.as_str()));
        assert!(s.preview.is_none());
        assert!(!s.run_when_ready);
        let ctx = egui::Context::default();
        std::thread::sleep(std::time::Duration::from_millis(300));
        s.auto_run(&ctx);
        assert!(!s.running());
    }

    /// The run going on followed to its end.
    fn finish(s: &mut Session) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while s.running() && std::time::Instant::now() < until {
            s.poll();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!s.running(), "the run did not end");
    }

    /// A node of a loop's body shown at a step chosen: its last by itself; a step chosen kept by the next run (the
    /// loop run again, not taken from the cache), and the last again when the choice is let go.
    #[test]
    fn a_step_of_a_loop_is_shown_when_chosen() {
        let m = terraflux_graph::Model::from_toml(
            r#"format = "terraflux/1"
[[nodes]]
id = "land"
op = "nlm.random"
params = { rows = 4, columns = 4 }

[[nodes]]
id = "loop"
op = "control.repeat"
inputs = { times = 3, m = "land.map" }
[nodes.body]
carry = { m = "calc.map" }
[[nodes.body.nodes]]
id = "calc"
op = "raster.calc"
inputs = { x = "@m", k = "@step" }
params = { expression = "x * 0 + k" }
"#,
        )
        .unwrap();
        let mut s = Session::from_model(m).unwrap();
        let first = |s: &Session| match s.value_of("loop", "calc.map") {
            Some(Value::Map(m)) => m.data[0],
            v => panic!("{:?}", v.map(|v| v.ty())),
        };
        s.start(Box::new(|| {}));
        finish(&mut s);
        assert_eq!(first(&s), 3.0, "the last step");
        assert!(s.step_kept("loop"));
        // step 2 chosen: not kept by the run before; a run keeps it
        s.choose_step("loop", Some(2));
        assert!(!s.step_kept("loop"));
        assert_eq!(first(&s), 3.0);
        s.cache.lock().unwrap().forget("loop");
        s.start_to(Some("loop".into()), Box::new(|| {}));
        finish(&mut s);
        assert!(s.step_kept("loop"));
        assert_eq!(first(&s), 2.0, "the step chosen");
        // the loop from the cache: the step kept by the run before
        s.start(Box::new(|| {}));
        finish(&mut s);
        assert_eq!(s.status.get("loop"), Some(&NodeStatus::Done { cached: true }));
        assert_eq!(first(&s), 2.0);
        s.choose_step("loop", None);
        assert_eq!(first(&s), 3.0);
    }

    /// An edit with "update after every edit" off: the node it changes and those that read it are out of date (not
    /// what it reads, nor the unrelated), until they run again; a node taken away leaves nothing behind.
    #[test]
    fn an_edit_marks_what_it_reaches_out_of_date_until_it_runs() {
        let m = terraflux_graph::Model::from_toml(
            r#"format = "terraflux/1"
[[nodes]]
id = "up"
op = "nlm.random"
params = { rows = 4, columns = 4 }

[[nodes]]
id = "mid"
op = "raster.calc"
inputs = { x = "up.map" }
params = { expression = "x + 1" }

[[nodes]]
id = "down"
op = "raster.calc"
inputs = { x = "mid.map" }
params = { expression = "x + 1" }

[[nodes]]
id = "other"
op = "nlm.random"
params = { rows = 4, columns = 4 }
"#,
        )
        .unwrap();
        let mut s = Session::from_model(m).unwrap();
        s.auto = false;
        s.start(Box::new(|| {}));
        finish(&mut s);
        assert!(s.stale.is_empty() && s.outdated().is_empty());
        // the middle node edited: it and what reads it, not what it reads, nor the unrelated
        crate::editor::set_param(&mut s.source, &[], "mid", "expression", "x + 2").unwrap();
        s.edited();
        let stale: Vec<&str> = s.stale.iter().map(String::as_str).collect();
        assert_eq!(stale, ["down", "mid"]);
        assert!(s.is_outdated(&[], "mid") && !s.is_outdated(&[], "up") && !s.is_outdated(&[], "other"));
        // (their statuses are gone, their outputs kept)
        assert!(!s.status.contains_key("mid") && s.outputs.contains_key("mid"));
        // a second edit upstream reaches more
        crate::editor::set_param(&mut s.source, &[], "up", "rows", "5").unwrap();
        s.edited();
        assert_eq!(s.stale.len(), 3, "{:?}", s.stale);
        // a run to a node brings it and what it needs up to date, not the rest
        s.start_to(Some("mid".into()), Box::new(|| {}));
        finish(&mut s);
        let stale: Vec<&str> = s.stale.iter().map(String::as_str).collect();
        assert_eq!(stale, ["down"]);
        // a node taken away leaves no entry
        crate::editor::remove_node(&mut s.source, &[], "down").unwrap();
        s.edited();
        assert!(s.stale.is_empty(), "{:?}", s.stale);
        // with "update after every edit" on, a run about to start shows nothing out of date
        s.auto = true;
        crate::editor::set_param(&mut s.source, &[], "mid", "expression", "x + 3").unwrap();
        s.edited();
        assert!(s.stale.contains("mid") && s.outdated().is_empty());
    }

    /// A node just added (a raster.read whose file is not chosen yet) is not run by itself, and nothing is told
    /// of what it lacks; once its file is chosen, a run by itself that fails tells nothing either: a run asked
    /// for tells it.
    #[test]
    fn a_node_just_added_tells_nothing_until_a_run_is_asked_for() {
        let r = Registry::standard();
        let mut s = Session::blank();
        s.wait();
        let ctx = egui::Context::default();
        let id = add(&mut s, &r, "raster.read", &[]).unwrap();
        assert!(s.preview.as_ref().is_some_and(|(n, _)| *n == id), "{:?}", s.preview);
        std::thread::sleep(std::time::Duration::from_millis(300));
        s.auto_run(&ctx);
        assert!(!s.running(), "a node whose file is not chosen is not run");
        assert!(!s.unfilled_shown && s.error.is_none() && s.quiet_failed.is_none());
        // a file that is not there: its run by itself fails, quietly
        let missing = std::env::temp_dir().join("terraflux-not-there").join("none.tif");
        crate::editor::set_param(&mut s.source, &[], &id, "path", &missing.to_string_lossy()).unwrap();
        s.edited();
        std::thread::sleep(std::time::Duration::from_millis(300));
        s.auto_run(&ctx);
        assert!(s.running(), "a node filled in is run by itself");
        finish(&mut s);
        assert_eq!(s.quiet_failed.as_deref(), Some(id.as_str()));
        assert!(s.error.is_none(), "{:?}", s.error);
        assert!(!s.status.values().any(|st| *st == NodeStatus::Failed), "{:?}", s.status);
        // a run asked for: its failure told
        s.start_to(Some(id.clone()), Box::new(|| {}));
        finish(&mut s);
        assert!(s.error.is_some());
        assert_eq!(s.status.get(&id), Some(&NodeStatus::Failed));
        assert!(s.quiet_failed.is_none());
    }

    /// The nodes selected grouped: the group selected, its name asked for at once; named, it is renamed.
    #[test]
    fn a_group_made_asks_for_its_name() {
        let r = Registry::standard();
        let mut s = Session::blank();
        let a = add(&mut s, &r, "nlm.random", &[]).unwrap();
        let b = add(&mut s, &r, "nlm.random", &[]).unwrap();
        s.editor.chosen = [a, b].into();
        group_selected(&mut s, &r);
        assert_eq!(s.selected.as_deref(), Some("group"));
        assert_eq!(s.editor.renaming, Some(("group".into(), "group".into(), false)));
        assert_eq!(s.editor.naming_group, Some(false));
        // enter: the name typed
        s.editor.renaming = Some(("group".into(), "landscapes".into(), true));
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let mut out = ctx.run_ui(input, |ui| rename_box(&ui.ctx().clone(), &mut s, &r));
        out.textures_delta.clear();
        assert!(s.source.nodes.iter().any(|n| n.id == "landscapes" && n.op == terraflux_graph::GROUP));
        assert_eq!(s.selected.as_deref(), Some("landscapes"));
        assert!(s.editor.chosen.contains("landscapes"));
        assert!(s.editor.renaming.is_none() && s.editor.naming_group.is_none());
    }

    #[test]
    fn rules_as_rows_from_to_becomes() {
        let rows = rule_rows("1 2 -> 10\n0..10 -> 2; * -> 0\n700 inf 3\n-5..-1 -> nan");
        assert_eq!(rows[0], RuleRow::new("1 2", "", "10"));
        assert_eq!(rows[1], RuleRow::new("0", "10", "2"));
        assert_eq!(rows[2], RuleRow::new("*", "", "0"));
        assert_eq!(rows[3], RuleRow::new("700", "inf", "3"));
        assert_eq!(rows[4], RuleRow::new("-5", "-1", "nan"));
        assert_eq!(rule_text(&rows), "1 2 -> 10\n0..10 -> 2\n* -> 0\n700..inf -> 3\n-5..-1 -> nan");
        // no from: every value up to the end; empty rows left out
        let rows = [RuleRow::new("", "10", "1"), RuleRow::default()];
        assert_eq!(rule_text(&rows), "-inf..10 -> 1");
        // the rows being written come back as typed, empty ones and spaces too
        let rows = vec![RuleRow::new("1 ", "", ""), RuleRow::default(), RuleRow::new("0", "5", "2")];
        assert_eq!(rule_rows(&rule_draft(&rows)), rows);
    }

    /// Playing, the views of other layers of the map shown go on with it; those of other outputs stay.
    #[test]
    fn views_play_together() {
        let mut cmp = Compare { with: Some(CompareWith::Layer(2)), ..Default::default() };
        cmp.more.push(Beside::new(CompareWith::Layer(4)));
        cmp.more.push(Beside::new(CompareWith::Output("a".into(), "map".into())));
        step_together(&mut cmp, 5);
        assert_eq!(cmp.with, Some(CompareWith::Layer(3)));
        assert_eq!(cmp.more[0].with, Some(CompareWith::Layer(0)), "from the last to the first again");
        assert_eq!(cmp.more[1].with, Some(CompareWith::Output("a".into(), "map".into())));
    }

    /// A layer that is a difference: kept in a Plot as `minus`, following its nodes renamed, gone with one removed.
    #[test]
    fn a_difference_is_a_layer() {
        let mut sh = Shown { node: "a".into(), port: "map".into(), ..Default::default() };
        sh.layers.push(Layer::difference("b", "map", ("a", "map")));
        let l = &sh.layers[0];
        assert!(!l.is("b", "map"), "a difference is not the map it is of");
        assert_eq!(l.name(None), "b.map minus a.map");
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        assert_eq!(p.layers[0].from, "b.map");
        assert_eq!(p.layers[0].minus.as_deref(), Some("a.map"));
        assert_eq!((p.layers[1].from.as_str(), p.layers[1].minus.as_deref()), ("a.map", None));
        // the nodes renamed and removed
        let mut m = terraflux_graph::Model::new("m");
        m.nodes.push(terraflux_graph::Node::new("c", "nlm.random"));
        m.nodes.push(terraflux_graph::Node::new("b", "nlm.random"));
        layers_follow(&mut sh.layers, &m, Some(("a", "c")));
        assert_eq!(sh.layers[0].minus, Some(("c".to_string(), "map".to_string())));
        m.nodes.retain(|n| n.id != "c");
        layers_follow(&mut sh.layers, &m, None);
        assert!(sh.layers.is_empty());
    }

    /// The features selected in the table of attributes: kept in the Plot by their numbers (from 1), back in the
    /// table when the Plot is opened; an older Plot (no `selected`) loads with none.
    #[test]
    fn the_selection_is_kept_in_the_plot() {
        use terraflux_graph::{Model, Node, Plot, PlotLayer};
        let mut m = Model::new("m");
        m.nodes.push(Node::new("a", "nlm.random"));
        m.nodes.push(Node::new("v", "vector.read"));
        m.plots.push(Plot {
            id: "p".into(),
            layers: vec![
                PlotLayer::new("a.map"),
                PlotLayer { selected: vec![3, 1, 2, 7, 0], ..PlotLayer::new("v.vector") },
            ],
            ..Default::default()
        });
        // (the file: `selected` written only when there is one, and an older Plot reads)
        let json = serde_json::to_value(&m.plots[0]).unwrap();
        assert!(json["layers"][0].get("selected").is_none());
        assert_eq!(json["layers"][1]["selected"], serde_json::json!([3, 1, 2, 7, 0]));
        let back: Plot = serde_json::from_value(json).unwrap();
        assert_eq!(back, m.plots[0]);
        let old: PlotLayer = serde_json::from_str(r#"{ "from": "v.vector" }"#).unwrap();
        assert!(old.selected.is_empty());
        // opened: the table of the layer open, rows (from 0) selected, the zeros that are no feature left out
        let r = Registry::standard();
        let mut s = Session::from_model(m).unwrap();
        open_plot(&mut s, &r, "p");
        let open = s.preview_attributes.clone().expect("the table opens");
        assert!(open.is("v", "vector"));
        assert_eq!(open.pick.rows.iter().copied().collect::<Vec<_>>(), [0, 1, 2, 6]);
        assert!(!open.zoom && !open.pick.clicked, "the view stays");
        // kept again from the Viewer: the numbers of the rows
        let mut sh = Shown { node: "a".into(), port: "map".into(), ..Default::default() };
        sh.layers = layers_of_plot(&s.source.plots[0].layers);
        sh.attributes = Some(open);
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        assert!(p.layers[0].selected.is_empty());
        assert_eq!(p.layers[1].selected, [1, 2, 3, 7]);
        // no table open and nothing kept: no selection
        sh.attributes = None;
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        assert!(p.layers.iter().all(|l| l.selected.is_empty()));
        // the table closed, the selection kept: still in the Plot, and the table opens with it again
        sh.kept = s.preview_kept.clone();
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        assert_eq!(p.layers[1].selected, [1, 2, 3, 7]);
        let again = sh.open_table("v", "vector");
        assert_eq!(again.pick.rows.iter().copied().collect::<Vec<_>>(), [0, 1, 2, 6]);
        assert!(sh.open_table("a", "map").pick.rows.is_empty());
    }

    /// A layer's own name and its group are kept in the Plot and back, with the groups (their name, fold, box and
    /// opacity); an older Plot, without them, loads with none; a layer's name is the name the list says.
    #[test]
    fn the_names_and_the_groups_of_layers_are_kept_in_the_plot() {
        let mut sh = Shown { node: "a".into(), port: "map".into(), ..Default::default() };
        sh.layers = vec![
            Layer { name: Some("Forest, 2020".into()), group: Some("g1".into()), ..Layer::new("a", "map") },
            Layer::new("b", "map"),
        ];
        sh.groups = vec![Group { collapsed: true, visible: false, opacity: 0.5, ..Group::new("g1", "Cover") }];
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        assert_eq!(p.layers[0].name.as_deref(), Some("Forest, 2020"));
        assert_eq!(p.layers[0].group.as_deref(), Some("g1"));
        assert_eq!((p.layers[1].name.as_deref(), p.layers[1].group.as_deref()), (None, None));
        let g = &p.groups[0];
        assert_eq!(
            (g.id.as_str(), g.name.as_str(), g.collapsed, g.hidden, g.opacity),
            ("g1", "Cover", true, true, Some(0.5))
        );
        // back as the Viewer has them
        let back = layers_of_plot(&p.layers);
        assert_eq!(back[0].name.as_deref(), Some("Forest, 2020"));
        assert_eq!(back[0].group.as_deref(), Some("g1"));
        assert_eq!(sh.groups, p.groups.iter().map(Group::of_plot).collect::<Vec<_>>());
        // the name is what the list says, the node's output otherwise
        assert_eq!(back[0].name(None), "Forest, 2020");
        assert_eq!(back[1].name(None), "b.map");
        // the group's box and opacity as the layers are drawn
        let drawn = drawn_layers(&sh.layers, &sh.groups);
        assert_eq!((drawn[0].visible, drawn[0].opacity, drawn[1].visible), (false, 0.5, true));
        // none given: the Plot has none
        sh.layers = vec![Layer::new("a", "map")];
        sh.groups.clear();
        let plain = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        assert!(plain.groups.is_empty() && plain.layers[0].name.is_none() && plain.layers[0].group.is_none());
    }

    /// A layer's blend mode and its relief are kept in the Plot and back (the defaults written as nothing); an older
    /// Plot, without them, loads as `normal` and unshaded.
    #[test]
    fn the_blend_and_the_shade_are_kept_in_the_plot() {
        use crate::blend::Blend;
        use crate::shade::Shade;
        let shade = Shade { azimuth: 200.0, altitude: 35.0, z: 3.0, strength: 0.5 };
        let mut sh = Shown { node: "a".into(), port: "map".into(), ..Default::default() };
        sh.layers = vec![
            Layer { blend: Blend::Multiply, shade: Some(shade), ..Layer::new("a", "map") },
            Layer { blend: Blend::Screen, ..Layer::new("b", "map") },
            Layer::new("c", "map"),
        ];
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        assert_eq!(p.layers[0].blend.as_deref(), Some("multiply"));
        assert_eq!(p.layers[1].blend.as_deref(), Some("screen"));
        assert_eq!((p.layers[2].blend.clone(), p.layers[2].shade.clone()), (None, None));
        // (the file: written only when set)
        let json = serde_json::to_value(&p).unwrap();
        assert!(json["layers"][2].get("blend").is_none() && json["layers"][2].get("shade").is_none());
        assert_eq!(json["layers"][0]["shade"]["z"], 3.0);
        let back: terraflux_graph::Plot = serde_json::from_value(json).unwrap();
        // back in the Viewer's layers
        let layers = layers_of_plot(&back.layers);
        assert_eq!((layers[0].blend, layers[0].shade), (Blend::Multiply, Some(shade)));
        assert_eq!((layers[1].blend, layers[1].shade), (Blend::Screen, None));
        assert_eq!((layers[2].blend, layers[2].shade), (Blend::Normal, None));
        // an older Plot
        let old: terraflux_graph::PlotLayer = serde_json::from_str(r#"{ "from": "a.map", "opacity": 0.5 }"#).unwrap();
        let l = layers_of_plot(&[old]);
        assert_eq!((l[0].blend, l[0].shade, l[0].opacity), (Blend::Normal, None, 0.5));
    }

    /// Two layers of one stack make a difference: kept apart by their bands, named once, kept in a Plot and back.
    #[test]
    fn two_bands_of_a_stack_are_a_difference() {
        let mut sh = Shown { node: "x".into(), port: "map".into(), ..Default::default() };
        let (a, b) = (
            Layer::difference_of_bands("x", "map", Some(4), ("x", "map", Some(0))),
            Layer::difference_of_bands("x", "map", Some(4), ("x", "map", Some(2))),
        );
        assert_ne!(a.difference_key(), b.difference_key(), "other bands, another difference");
        assert_ne!(a.difference_key(), Layer::difference("x", "map", ("x", "map")).difference_key());
        assert_eq!(a.name(None), "x.map band 5 minus band 1");
        let steps = |_: &str, _: &str, i: usize| format!("step {}", i + 1);
        assert_eq!(a.name_by(None, steps), "x.map step 5 minus step 1");
        sh.layers = vec![a, b];
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        let kept: Vec<_> =
            p.layers.iter().take(2).map(|l| (l.from.as_str(), l.band, l.minus.as_deref(), l.minus_band)).collect();
        assert_eq!(kept, [("x.map", Some(4), Some("x.map"), Some(0)), ("x.map", Some(4), Some("x.map"), Some(2))]);
        assert!(p.layers[2].minus_band.is_none(), "the map shown has none");
        // (back from the Plot: see the UI test of the difference of two steps)
    }

    /// A view side by side with layers of its own: kept in the Plot (the views that draw the Viewer's layers none),
    /// back from it, following the nodes renamed and removed.
    #[test]
    fn a_view_has_layers_of_its_own() {
        use terraflux_graph::{Model, Node};
        let r = Registry::standard();
        let mut m = Model::new("m");
        for id in ["a", "b", "c", "d"] {
            m.nodes.push(Node::new(id, "nlm.random"));
        }
        let mut s = Session::from_model(m).unwrap();
        let out = |n: &str| Some(CompareWith::Output(n.into(), "map".into()));
        let mut sh = Shown { node: "a".into(), port: "map".into(), ..Default::default() };
        sh.layers.push(Layer::new("a", "map"));
        sh.compare.with = out("b");
        sh.compare.how = How::SideBySide;
        sh.compare.layers =
            Some(vec![Layer::new("c", "map"), Layer { opacity: 0.5, visible: false, ..Layer::new("d", "map") }]);
        // (a view more that draws the Viewer's layers, and one with a difference of its own)
        sh.compare.more.push(Beside::new(CompareWith::Output("c".into(), "map".into())));
        let diff = Layer::difference("c", "map", ("a", "map"));
        sh.compare
            .more
            .push(Beside { layers: Some(vec![diff]), ..Beside::new(CompareWith::Output("d".into(), "map".into())) });
        let p = plot_of(&sh, (&Default::default(), &Default::default()), None, "p", None);
        let c = p.compare.as_ref().unwrap();
        assert_eq!(c.also, ["c.map", "d.map"]);
        assert_eq!(c.layers.len(), 3);
        assert_eq!(
            c.layers[0].iter().map(|l| (l.from.as_str(), l.opacity, l.hidden)).collect::<Vec<_>>(),
            [("c.map", None, false), ("d.map", Some(0.5), true)]
        );
        assert!(c.layers[1].is_empty(), "the Viewer's layers: none kept");
        assert_eq!((c.layers[2][0].from.as_str(), c.layers[2][0].minus.as_deref()), ("c.map", Some("a.map")));
        // by a curtain the views have no use for them
        let mut curtain = Shown { node: "a".into(), port: "map".into(), ..Default::default() };
        curtain.compare.with = out("b");
        curtain.compare.how = How::Curtain;
        curtain.compare.layers = sh.compare.layers.clone();
        assert!(
            plot_of(&curtain, (&Default::default(), &Default::default()), None, "p", None)
                .compare
                .unwrap()
                .layers
                .is_empty()
        );
        // back from the Plot
        s.source.plots.push(p);
        open_plot(&mut s, &r, "p");
        let names = |l: &Option<Vec<Layer>>| l.iter().flatten().map(|l| l.name(None)).collect::<Vec<_>>();
        assert_eq!(names(&s.preview_compare.layers), ["c.map", "d.map"]);
        assert_eq!(s.preview_compare.layers.as_ref().unwrap()[1].opacity, 0.5);
        assert!(!s.preview_compare.layers.as_ref().unwrap()[1].visible);
        assert!(s.preview_compare.more[0].layers.is_none(), "an empty list is the Viewer's layers");
        assert_eq!(names(&s.preview_compare.more[1].layers), ["c.map minus a.map"]);
        // a node renamed: the Plot and the Viewer's lists follow it
        crate::editor::rename_node(&mut s.source, &[], "c", "z").unwrap();
        preview_follow(&mut s, Some(("c", "z")));
        let c = s.source.plot("p").unwrap().compare.clone().unwrap();
        assert_eq!(c.also, ["z.map", "d.map"]);
        assert_eq!(c.layers[0][0].from, "z.map");
        assert_eq!(names(&s.preview_compare.layers), ["z.map", "d.map"]);
        assert_eq!(names(&s.preview_compare.more[1].layers), ["z.map minus a.map"]);
        // a node removed: its layers go, and the view it was the map of with them
        crate::editor::remove_node(&mut s.source, &[], "z").unwrap();
        preview_follow(&mut s, None);
        let c = s.source.plot("p").unwrap().compare.clone().unwrap();
        assert_eq!(c.also, ["d.map"]);
        assert_eq!(c.layers.len(), 1, "the view of z went with its list, the difference of z with its own");
        assert_eq!(c.layers[0].iter().map(|l| l.from.as_str()).collect::<Vec<_>>(), ["d.map"]);
        assert_eq!(names(&s.preview_compare.layers), ["d.map"]);
    }

    #[test]
    fn views_side_by_side_follow_each_other() {
        use crate::map_view::{MapView, Place};
        // the right map's cells twice as large, starting 10 cells right of the left one's
        let place = Place { offset: Vec2::new(10.0, 0.0), scale: Vec2::splat(2.0) };
        let (mut l, mut r) = (MapView::default(), MapView::default());
        // the left one moved: the right one follows (the same place, its cells shown twice as large)
        let before = [l.camera(), r.camera()];
        l.set_camera(4.0, Vec2::new(30.0, 20.0));
        follow(&mut l, &mut r, place, before);
        assert_eq!(r.camera(), (8.0, Vec2::new(10.0, 10.0)));
        // the right one moved: the left one follows
        let before = [l.camera(), r.camera()];
        r.set_camera(2.0, Vec2::new(0.0, 0.0));
        follow(&mut l, &mut r, place, before);
        assert_eq!(l.camera(), (1.0, Vec2::new(10.0, 0.0)));
        // nothing moved: as they were
        let before = [l.camera(), r.camera()];
        follow(&mut l, &mut r, place, before);
        assert_eq!([l.camera(), r.camera()], before);
        // four views: the fourth (its cells half as large, at the first one's corner) moved, the others follow
        let quarter = Place { offset: Vec2::ZERO, scale: Vec2::splat(0.5) };
        let (mut c, mut d) = (MapView::default(), MapView::default());
        let places = [SAME_PLACE, place, SAME_PLACE, quarter].map(Link::from);
        let before = [l.camera(), r.camera(), c.camera(), d.camera()];
        follow_all(&mut [&mut l, &mut r, &mut c, &mut d], &places, &before);
        let before = [l.camera(), r.camera(), c.camera(), d.camera()];
        d.set_camera(8.0, Vec2::new(40.0, 20.0));
        follow_all(&mut [&mut l, &mut r, &mut c, &mut d], &places, &before);
        assert_eq!(l.camera(), (16.0, Vec2::new(20.0, 10.0)));
        assert_eq!(c.camera(), l.camera());
        assert_eq!(r.camera(), (32.0, Vec2::new(5.0, 5.0)));
        assert_eq!(d.camera(), (8.0, Vec2::new(40.0, 20.0)));
        // the first one moved too: it leads
        let before = [l.camera(), r.camera(), c.camera(), d.camera()];
        l.set_camera(1.0, Vec2::new(2.0, 2.0));
        d.set_camera(3.0, Vec2::ZERO);
        follow_all(&mut [&mut l, &mut r, &mut c, &mut d], &places, &before);
        assert_eq!(d.camera(), (0.5, Vec2::new(4.0, 4.0)));
    }

    #[test]
    fn views_of_two_coordinate_systems_follow_each_other() {
        use crate::map_view::MapView;
        if terraflux_gdal::gdal().is_err() {
            return;
        }
        // the map shown in UTM 51N (10 m cells), the one compared in WGS 84 (0.0001 degree cells) around the same place
        let mut utm = terraflux_raster::Grid::new(400, 300);
        utm.transform = [450_000.0, 10.0, 0.0, 1_300_000.0, 0.0, -10.0];
        utm.geo.geokeys = Some(vec![1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, 32651]);
        let mut geo = terraflux_raster::Grid::new(1000, 800);
        geo.transform = [122.5, 0.0001, 0.0, 11.8, 0.0, -0.0001];
        geo.geo.geokeys = Some(vec![1, 1, 0, 2, 1024, 0, 1, 2, 2048, 0, 1, 4326]);
        let link = Link::between(&geo, &utm).expect("a link");
        assert!(matches!(link, Link::Warp(_)));
        assert!(matches!(Link::between(&utm, &utm), Some(Link::Place(_))));
        let places = [SAME_PLACE.into(), link.clone()];
        let (mut l, mut r) = (MapView::default(), MapView::default());
        // the left one moved: the right one is at the same place, its cells (about 11 m) a little larger
        let before = [l.camera(), r.camera()];
        l.set_camera(4.0, Vec2::new(200.0, 150.0));
        follow_all(&mut [&mut l, &mut r], &places, &before);
        let (zoom, c) = r.camera();
        let back = link.to_base(c);
        assert!((back - Vec2::new(200.0, 150.0)).length() < 0.05, "{back:?}");
        assert!((4.0..5.0).contains(&zoom), "{zoom}");
        // the right one moved, twice as close: the left one follows
        let before = [l.camera(), r.camera()];
        r.set_camera(zoom * 2.0, Vec2::new(500.0, 400.0));
        follow_all(&mut [&mut l, &mut r], &places, &before);
        let (lz, lc) = l.camera();
        let again = link.to_own(lc);
        assert!((again - Vec2::new(500.0, 400.0)).length() < 0.05, "{again:?}");
        assert!((lz - 8.0).abs() < 0.2, "twice as close: {lz}");
    }

    /// The Viewer is for the nodes that give something to look at: a map, features, a table, a value; not for a
    /// random generator or a fitted model (it cannot draw them) nor a writer, whose only output is its file's path.
    #[test]
    fn only_a_node_with_something_to_see_has_an_output_for_the_viewer() {
        let r = Registry::standard();
        let port = |op: &str| viewable_output(&Node::new("n", op), &r);
        let shown = ["raster.read", "raster.calc", "nlm.random", "vector.read", "table.read", "landscape.mspa_tiled"];
        for op in shown.into_iter().chain(["woe.fit"]) {
            assert!(port(op).is_some(), "{op}");
        }
        for op in ["rng.numpy", "raster.write", "vector.write", "table.write", "ml.write", "no.such.operator"] {
            assert_eq!(port(op), None, "{op}");
        }
    }
}
