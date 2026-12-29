//! The application: a model open (its graph, its data checked), its run with the maps drawn as they come, the
//! maps of its inputs (a stack's one after the other), the area of each class along the steps, and the
//! validation against an observed map.
//!
//! What takes long is done in threads: the data is read and its colours and areas worked out while the window
//! keeps answering, the areas of the simulated maps are counted in the run's thread, and the maps' textures are
//! kept to be shown again at once.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Color32, Margin, RichText, Ui, Vec2};
use egui_dock::{DockState, NodeIndex};
use egui_plot::{Legend, Line, Plot};
use terraflux_exec::Cache;
use terraflux_exec::lint::{Finding, Level, lint};
use terraflux_graph::{Input, Issue, Model, Severity, Source, check};
use terraflux_ops::validate::{Agreement, agreement, similarity_of_differences};
use terraflux_ops::{Map, Registry, Table, Value};
use terraflux_raster::Raster;

use crate::builder::{Library, Looks};
use crate::editor_view::{EditorState, NodeStatus};
use crate::map_view::{Hover, MapView, Thumbs, class_counts, legend};
use crate::palette::Coloring;
use crate::runner::{Gate, Message, Record, Run};
use crate::theme;

/// A pane of the application: a tab of the dock, moved, split, closed (the Panels menu brings it back) or taken
/// to a window of its own (another screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Pane {
    /// The model's graph.
    Model,
    /// The model read as a document: its stages and steps, in words, with the maps of the last run.
    Document,
    /// The operators' library.
    Operators,
    /// The computer's folders: data dragged to the model.
    Files,
    /// The node selected.
    Node,
    /// The data of the node selected put on the reference grid, or made drivers, in a click.
    Prepare,
    /// What the node selected gives.
    Viewer,
    /// The run's maps, step by step, and the inputs' maps.
    Simulation,
    /// The area of each class along the steps.
    Areas,
    Validation,
    /// The model run many times: replicates, scenarios, calibration.
    Batch,
    /// Other computers helping this one, this one helping another.
    Computers,
    /// A chat with a model that explains, changes and runs the model open.
    Assistant,
    /// The review of the model's changes (an assistant's, or the differences with another version).
    Review,
    /// The model's parameters as a form, and its scenarios saved, applied and compared.
    Parameters,
    /// Why a cell of a result has its value: the chain of values that made it.
    Trace,
    /// What is wrong with the model: a run's failure explained, the graph's checks, the data's.
    Problems,
    /// The script of the map algebra node selected: written with its names completed, its outputs previewed, and
    /// anything computed in its scope.
    Calculator,
    /// The runs of the model, kept beside it: when, how long, how they ended, what they changed and wrote.
    Runs,
}

impl Pane {
    pub const ALL: [Pane; 19] = [
        Pane::Model,
        Pane::Document,
        Pane::Operators,
        Pane::Files,
        Pane::Node,
        Pane::Prepare,
        Pane::Viewer,
        Pane::Simulation,
        Pane::Areas,
        Pane::Validation,
        Pane::Batch,
        Pane::Computers,
        Pane::Assistant,
        Pane::Review,
        Pane::Parameters,
        Pane::Trace,
        Pane::Problems,
        Pane::Calculator,
        Pane::Runs,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Pane::Model => "Model",
            Pane::Document => "Document",
            Pane::Operators => "Operators",
            Pane::Files => "Files",
            Pane::Node => "Node",
            Pane::Prepare => "Prepare",
            Pane::Viewer => "Viewer",
            Pane::Simulation => "Simulation",
            Pane::Areas => "Areas",
            Pane::Validation => "Validation",
            Pane::Batch => "Many runs",
            Pane::Computers => "Computers",
            Pane::Assistant => "Assistant",
            Pane::Review => "Changes",
            Pane::Parameters => "Parameters",
            Pane::Trace => "Trace",
            Pane::Problems => "Problems",
            Pane::Calculator => "Calculator",
            Pane::Runs => "Runs",
        }
    }
}

/// The panes as they first are: the model in the whole window, nothing at the sides (the assistant goes at the
/// right when it opens); the others from the View menu.
/// The panes that only make sense with something in the model open when it comes: the node selected at the
/// model's left as an inspector and the model's document in a tab behind the model's with the first node (a node
/// added, a model or a template opened), the preparation of the data in a tab behind it with the first data, the viewer in a tab behind the model's with
/// the first data (a raster or vectors read, a template); the calculator under the model when a script is opened
/// in it. A node's output shows in the viewer (no tab of its own). The files are in a drawer at the window's left edge, the operators
/// too when the settings ask for it (the operators also in the Operators menu, behind "/" and in the commands, ctrl+K); their panes, shown, take
/// the left edge.
pub fn default_layout() -> DockState<Pane> {
    DockState::new(vec![Pane::Model])
}

/// The panes that come when they make sense (see [`default_layout`]), not kept from a session to the next.
fn comes_when_due(p: &Pane) -> bool {
    matches!(p, Pane::Viewer | Pane::Node | Pane::Document | Pane::Prepare | Pane::Calculator)
}

/// The panes kept that `keep` says to keep, and the floating windows left with none taken away (egui_dock's
/// own `retain_tabs` leaves such a window, a tree of one empty node, and panics drawing it). A leaf whose tab in
/// front was taken away shows its last (egui_dock leaves the index past its tabs: nothing is drawn there).
fn retain_panes(dock: &mut DockState<Pane>, keep: impl FnMut(&mut Pane) -> bool) {
    dock.retain_tabs(keep);
    for (_, leaf) in dock.iter_leaves_mut() {
        let n = leaf.tabs().len();
        if n > 0 && leaf.active.0 >= n {
            leaf.active = egui_dock::TabIndex(n - 1);
        }
    }
    let empty: Vec<_> = dock
        .iter_surfaces_indexed()
        .filter(|(i, s)| !i.is_main() && s.node_tree().is_some_and(|t| t.num_tabs() == 0))
        .map(|(i, _)| i)
        .collect();
    for i in empty.into_iter().rev() {
        dock.remove_surface(i);
    }
}

/// The version of the layout kept (a layout of another version is let go).
const LAYOUT_VERSION: u32 = 12;

/// The oldest version of the layout still read (12 added `viewer_out`, which an older one reads as false).
const OLDEST_LAYOUT: u32 = 11;

/// A window of its own (another screen): its panes in a dock.
pub struct Detached {
    pub id: egui::ViewportId,
    pub dock: DockState<Pane>,
    /// Where it opens on the screen (where its tab was dropped), the first time.
    pub at: Option<egui::Pos2>,
    /// How big it opens.
    pub size: egui::Vec2,
}

/// What the settings of the copies of a run's outputs tell when the pointer is over them.
const KEEP_HOVER: &str = "the small outputs of each run are copied into the .terraflux folder beside the model, so \
     the Runs pane can still show and compare them after a later run writes over the files; the oldest copies go \
     first; 0 copies nothing";

/// How big a window of its own opens, and the Viewer's (when nothing is remembered of it).
const WINDOW_SIZE: egui::Vec2 = egui::vec2(960.0, 720.0);
const VIEWER_SIZE: egui::Vec2 = egui::vec2(1100.0, 750.0);

/// The layout kept between sessions: the main dock, and the panes of each window of their own.
#[derive(serde::Serialize, serde::Deserialize)]
struct Layout {
    #[serde(default)]
    version: u32,
    main: DockState<Pane>,
    windows: Vec<Vec<Pane>>,
    /// The Viewer is in a window of its own (it opens there when it comes).
    #[serde(default)]
    viewer_out: bool,
}

/// A layout read from its text: none when it is not one, or of a version too old or too new.
fn read_layout(text: &str) -> Option<Layout> {
    let l: Layout = serde_json::from_str(text).ok()?;
    (OLDEST_LAYOUT..=LAYOUT_VERSION).contains(&l.version).then_some(l)
}

/// The place and size the Viewer's window opens with, from what was kept (x, y, width, height): the size
/// (at least a small window, at most the screen's) and the place, when the window's top-left corner is on a screen
/// (`screen`: the virtual screen's rectangle in points, if known).
fn viewer_window_at(kept: Option<[f32; 4]>, screen: Option<egui::Rect>) -> (egui::Vec2, Option<egui::Pos2>) {
    let Some([x, y, w, h]) = kept.filter(|k| k.iter().all(|v| v.is_finite())) else { return (VIEWER_SIZE, None) };
    let size = match screen {
        Some(s) => egui::vec2(w.clamp(320.0, s.width().max(320.0)), h.clamp(240.0, s.height().max(240.0))),
        None => egui::vec2(w.max(320.0), h.max(240.0)),
    };
    // (a corner of its title bar on a screen: the window can be taken by it)
    let corner = egui::pos2(x + 60.0, y + 12.0);
    let seen = screen.is_none_or(|s| s.contains(corner));
    (size, seen.then_some(egui::pos2(x, y)))
}

/// The screens together (all the monitors), in points, as the system tells; none where it is not asked.
fn virtual_screen(ctx: &egui::Context) -> Option<egui::Rect> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        };
        // SAFETY: GetSystemMetrics only reads a number of the system.
        let (x, y, w, h) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        if w <= 0 || h <= 0 {
            return None;
        }
        let k = ctx.pixels_per_point();
        Some(egui::Rect::from_min_size(egui::pos2(x as f32, y as f32) / k, egui::vec2(w as f32, h as f32) / k))
    }
    #[cfg(not(windows))]
    {
        let _ = ctx;
        None
    }
}

/// Where the layout is kept (the user's application data; on macOS `~/Library/Application Support`).
pub fn layout_file() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("HOME")?);
            Some(if cfg!(target_os = "macos") {
                home.join("Library").join("Application Support")
            } else {
                home.join(".config")
            })
        })
        .map(|d| d.join("Terraflux").join("layout.json"))
}

/// The application's keys pressed in a window.
#[derive(Default)]
struct Keys {
    run: bool,
    save: bool,
    save_as: bool,
    version: bool,
    replace: bool,
    open: bool,
    open_model: bool,
    new: bool,
    commands: bool,
    shortcuts: bool,
    op_docs: bool,
    tab: bool,
    close: bool,
}

impl Keys {
    /// The keys of the window `ui` is in, taken.
    fn read(ui: &mut Ui) -> Keys {
        // (the shortcuts are the table's: see `keymap`, which takes the most specific first)
        let hit = crate::keymap::take(ui.ctx(), crate::keymap::APP);
        let has = |id: &str| hit.contains(&id);
        Keys {
            version: has("version"),
            replace: has("find_replace"),
            run: has("run"),
            save_as: has("save_as"),
            save: has("save"),
            open_model: has("open_model"),
            open: has("open_data"),
            new: has("new"),
            commands: has("commands"),
            shortcuts: has("shortcuts"),
            op_docs: has("op_docs"),
            tab: has("to_model"),
            close: has("close_pane"),
        }
    }
}

/// What the panes asked of the dock in a frame.
#[derive(Default)]
struct Moves {
    /// to a window of their own
    detach: Vec<Pane>,
    /// back to the main window
    attach: Vec<Pane>,
}

/// The dock's view of the application: each pane drawn by the application.
struct Panes<'a> {
    app: &'a mut TerrafluxApp,
    moves: &'a mut Moves,
    /// whether these panes are in a window of their own
    detached: bool,
}

impl egui_dock::TabViewer for Panes<'_> {
    type Tab = Pane;

    fn id(&mut self, tab: &mut Pane) -> egui::Id {
        egui::Id::new(("pane", *tab))
    }

    fn title(&mut self, tab: &mut Pane) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Pane) {
        // (what a pane draws stays in it: never over the panes beside it, however narrow it is)
        ui.shrink_clip_rect(ui.max_rect());
        self.app.pane(ui, *tab);
    }

    fn scroll_bars(&self, tab: &Pane) -> [bool; 2] {
        // (the panes that scroll by themselves: the Files pane's list, what is chosen described at its bottom; the
        // texts of the assistant, the document, a trace, the parameters and the changes, which wrap at the pane's
        // sides only without a scroll of the dock around them)
        let own = [
            Pane::Files,
            Pane::Assistant,
            Pane::Document,
            Pane::Trace,
            Pane::Parameters,
            Pane::Review,
            Pane::Problems,
            Pane::Calculator,
            Pane::Runs,
        ];
        [!own.contains(tab); 2]
    }

    fn context_menu(&mut self, ui: &mut Ui, tab: &mut Pane, _path: egui_dock::NodePath) {
        if self.detached {
            if ui.button(t!("Back to the main window")).clicked() {
                self.moves.attach.push(*tab);
                ui.close();
            }
        } else if ui.button(t!("Open in a window of its own")).on_hover_text(t!("to take it to another screen")).clicked() {
            self.moves.detach.push(*tab);
            ui.close();
        }
    }
}

/// The tabs of a dock's floating windows (tabs dragged out of it), taken out of it: a list per window.
fn floating_tabs(dock: &mut DockState<Pane>) -> Vec<Vec<Pane>> {
    let surfaces: Vec<egui_dock::SurfaceIndex> =
        dock.iter_surfaces_indexed().filter(|(i, s)| !i.is_main() && !s.is_empty()).map(|(i, _)| i).collect();
    let mut out = Vec::new();
    for i in surfaces.into_iter().rev() {
        let tabs: Vec<Pane> = dock[i].tabs().copied().collect();
        dock.remove_surface(i);
        if !tabs.is_empty() {
            out.push(tabs);
        }
    }
    out
}

/// The dock's look: the theme's greys, the tab shown in the panel's grey, the bar a shade darker.
fn dock_style(ui: &Ui) -> egui_dock::Style {
    let mut st = egui_dock::Style::from_egui(ui.style().as_ref());
    st.tab_bar.bg_fill = theme::bar();
    st.tab_bar.hline_color = theme::bar();
    st.tab_bar.height = 21.0;
    st.tab.active.bg_fill = ui.visuals().panel_fill;
    st.tab.focused.bg_fill = ui.visuals().panel_fill;
    st.tab.focused.text_color = theme::accent();
    st.tab.active.text_color = ui.visuals().strong_text_color();
    st.main_surface_border_stroke = egui::Stroke::NONE;
    if theme::modern() {
        modern_dock(&mut st);
    }
    st
}

/// The modern look of the dock: each pane a rounded card on the bar's colour, its tabs rounded at the top, the
/// others' text weak until the pointer is over them.
fn modern_dock(st: &mut egui_dock::Style) {
    let p = theme::current();
    let top = egui::CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 };
    st.tab_bar.height = 25.0;
    st.tab.spacing = 2.0;
    let t = &mut st.tab;
    for s in [
        &mut t.active,
        &mut t.inactive,
        &mut t.focused,
        &mut t.hovered,
        &mut t.active_with_kb_focus,
        &mut t.inactive_with_kb_focus,
        &mut t.focused_with_kb_focus,
    ] {
        s.corner_radius = top;
        s.outline_color = Color32::TRANSPARENT;
    }
    t.inactive.bg_fill = p.bar;
    t.inactive.text_color = p.weak;
    t.inactive_with_kb_focus.bg_fill = p.bar;
    t.hovered.bg_fill = p.panel.lerp_to_gamma(p.bar, 0.5);
    t.hovered.text_color = p.text;
    t.tab_body.corner_radius = egui::CornerRadius { nw: 0, ne: 8, sw: 8, se: 8 };
    t.tab_body.stroke = egui::Stroke::NONE;
    t.tab_body.bg_fill = p.panel;
    // the gutters between the panes, in the bar's colour
    st.separator.width = 6.0;
    st.separator.color_idle = p.bar;
    st.separator.color_hovered = p.hover;
    st.separator.color_dragged = p.accent;
    st.buttons.close_tab_color = p.weak;
    st.buttons.close_tab_active_color = p.text;
    st.buttons.close_tab_bg_fill = p.hover;
    st.dock_area_padding = Some(Margin { left: 6, right: 6, top: 0, bottom: 6 });
}

/// Comparing the last simulated map with an observed one.
#[derive(Default)]
pub struct Validation {
    pub observed: Option<PathBuf>,
    pub bands: Vec<String>,
    pub band: usize,
    pub windows: String,
    pub agreement: Option<Agreement>,
    pub similarity: Option<Table>,
    pub error: Option<String>,
}

/// What a map looks like: its colours and, for classes, the cells of each.
#[derive(Debug, Clone)]
pub struct Look {
    pub coloring: Coloring,
    pub counts: Vec<(f64, usize)>,
    /// The product of GuidosToolbox the classes are (named so in the legend).
    pub product: Option<terraflux_ops::landscape::Product>,
}

impl Look {
    /// The look of a map's cells; its classes in the colours of `base` when `base` has them all (a map of the
    /// same classes, as the land use of another date).
    pub fn of(values: &[f64], base: Option<&Coloring>) -> Look {
        let mut coloring = Coloring::for_values(values);
        if let (Some(b @ Coloring::Classes(known)), Coloring::Classes(own)) = (base, &coloring)
            && own.iter().all(|(v, _)| known.iter().any(|(k, _)| k == v))
        {
            coloring = coloring.like(b);
        }
        let counts = if matches!(coloring, Coloring::Classes(_)) { class_counts(values) } else { Vec::new() };
        Look { coloring, counts, product: None }
    }
}

/// An input the map tab shows: one map, or the maps of a stack to go through.
pub struct Layer {
    /// `$name`
    pub name: String,
    pub stack: bool,
    /// The name of each map, the map and its look.
    pub bands: Vec<(String, Map, Look)>,
    /// The map shown.
    pub shown: usize,
}

/// A model's data, read in a thread: its values, what is wrong with them, the map the simulation starts from
/// and the maps of the inputs, with their looks.
pub struct Loaded {
    /// The model's inputs the values are of.
    pub of: BTreeMap<String, Input>,
    pub inputs: Result<BTreeMap<String, Value>, String>,
    pub findings: Vec<Finding>,
    pub start: Option<(Map, Look)>,
    pub layers: Vec<Layer>,
}

impl Loaded {
    pub fn read(model: &Model, base: &Path) -> Loaded {
        let of = model.inputs.clone();
        let inputs = match terraflux_exec::load_inputs(model, base, &BTreeMap::new()) {
            Ok(i) => i,
            Err(e) => {
                return Loaded {
                    of,
                    inputs: Err(e.to_string()),
                    findings: Vec::new(),
                    start: None,
                    layers: Vec::new(),
                };
            }
        };
        let findings = lint(model, &inputs);
        let start = start_map(model, &inputs).map(|m| {
            let look = Look::of(&m.data, None);
            (m, look)
        });
        let classes = start.as_ref().map(|(_, l)| &l.coloring);
        let layers = inputs
            .iter()
            .filter_map(|(name, v)| {
                let bands = match v {
                    Value::Map(m) => {
                        let band = match model.inputs.get(name) {
                            Some(Input::Map { band: Some(b), .. }) => b.clone(),
                            _ => "band 1".into(),
                        };
                        vec![(band, m.clone(), Look::of(&m.data, classes))]
                    }
                    // (its maps by their years when their names differ only by one: 1997, 2011)
                    Value::Stack(st) => crate::builder::by_year(st.keys.iter().map(|k| k.to_string()).collect())
                        .into_iter()
                        .zip(&st.layers)
                        .map(|(k, d)| (k, Map { grid: st.grid.clone(), data: d.clone() }, Look::of(d, classes)))
                        .collect(),
                    _ => return None,
                };
                Some(Layer { name: format!("${name}"), stack: matches!(v, Value::Stack(_)), bands, shown: 0 })
            })
            .collect();
        Loaded { of, inputs: Ok(inputs), findings, start, layers }
    }
}

/// The map a simulation starts from: the first value of a loop's carried `landscape`, else `$start` or `$t0`.
pub fn start_map(model: &Model, inputs: &BTreeMap<String, Value>) -> Option<Map> {
    for n in &model.nodes {
        if n.body.is_some()
            && let Some(Source::Ref(r)) = n.inputs.get("landscape")
            && let Some(Value::Map(m)) = r.strip_prefix('$').and_then(|k| inputs.get(k))
        {
            return Some(m.clone());
        }
    }
    ["start", "t0"].iter().find_map(|k| match inputs.get(*k) {
        Some(Value::Map(m)) => Some(m.clone()),
        _ => None,
    })
}

/// A sensitivity analysis the assistant set up: the factors with their ranges, and the settings.
pub type AskedSensitivity = (Vec<(String, f64, f64)>, crate::tools::SensitivityAsk);

/// The estimate of the memory a run needs, worked out in a thread of its own (the headers of many files take a
/// while): on its way, or done with the memory the computer had when it was.
enum MemoryJob {
    Running(std::sync::mpsc::Receiver<crate::memory::Estimate>),
    Done(crate::memory::Estimate, Option<crate::memory::Ram>),
}

/// What the estimate of the memory was worked out for: the model's revision, the journal's, the data read.
type MemoryKey = (u64, u64, u64);

/// A model open.
pub struct Session {
    /// The model as written (what the editor changes and saves).
    pub source: Model,
    /// The model run: its submodels expanded.
    pub model: Model,
    /// The model run as text (the model tab).
    pub toml: Option<String>,
    /// The editor's state; whether the model changed since it was saved.
    pub editor: EditorState,
    pub dirty: bool,
    /// The texts being typed in the side panel, by field.
    pub fields: BTreeMap<String, String>,
    /// The model's file (none: not saved yet).
    pub path: Option<PathBuf>,
    pub issues: Vec<Issue>,
    /// Whether the nodes not filled in yet are told among the problems: once a run is asked for, until every node is
    /// filled in.
    pub unfilled_shown: bool,
    pub findings: Vec<Finding>,
    pub inputs: Option<BTreeMap<String, Value>>,
    /// The model's inputs `inputs` are of (a run reads them again when they changed).
    inputs_of: BTreeMap<String, Input>,
    pub load_error: Option<String>,
    loading: Option<Receiver<Loaded>>,
    pub run: Option<Run>,
    pub progress: Option<(String, usize, usize)>,
    /// The top-level nodes the run goes through, and those done (run or taken from the cache).
    pub run_total: usize,
    pub run_done: usize,
    /// A cell's trace asked for (a map's cell clicked, then Trace this cell).
    pub trace_asked: Option<crate::trace_view::Ask>,
    /// The other cell of a comparison of traces asked for: the Trace pane's Compare with another cell then a click
    /// in the viewer, or a right click's Compare with the traced cell.
    pub trace_compare_asked: Option<crate::trace_view::Ask>,
    /// The viewer's clicks when the Trace pane asked for the other cell: the next click picks it.
    pub trace_choosing: Option<u64>,
    /// The places (x, y) of the cells traced: the one traced, or the two compared (A, B), marked on the maps the
    /// viewer shows while compared.
    pub trace_marks: Vec<(f64, f64)>,
    /// The window of the model's methods and citations open.
    pub methods_open: bool,
    /// The window of the export of the run's maps to a QGIS project.
    pub qgis: crate::qgis::Export,
    /// The window of the export of the model's graph as a figure.
    pub graph_figure: crate::graph_figure::Window,
    /// The data catalog's window (the datasets data.download fetches).
    pub catalog: crate::catalog::Catalog,
    /// The window of the model as a Python script of terraflux.
    pub python: Option<crate::python::View>,
    /// A figure being composed of the map shown (the Viewer's Figure...).
    pub figure: Option<crate::figure::Composer>,
    /// The map shown being exported as a picture (the Viewer's Export the view...).
    pub export: Option<crate::export_view::Export>,
    /// The saved view's part of a map on disk being read for the figure or the export ([`crate::frame::open`]).
    pub cutting: Option<crate::frame::Cutting>,
    /// The window that adds a layer from an address on the web (the Layers' add menu).
    pub url_layer: Option<crate::remote::Dialog>,
    /// The vector layers on the web read by the view (see [`crate::view_vector`]).
    pub view_vectors: crate::view_vector::ViewVectors,
    /// The Problems pane asked for (why a node failed).
    pub ask_problems: bool,
    /// The calculator asked for (the script of the node selected).
    pub ask_calculator: bool,
    /// The Viewer asked for (a node double-clicked: its output shown there).
    pub ask_viewer: bool,
    /// A node double-clicked whose output is being made: the Viewer comes to the front when it is there, not
    /// before (an empty Viewer is never shown), and not at all when the run gives nothing.
    pub view_when_made: Option<(String, String)>,
    /// Factors asked for a sensitivity analysis (a setting's or a parameter's menu): the key (`node.setting`,
    /// `$input`) and its range (none: 20 % either side). Many runs takes them and comes to the front.
    pub ask_vary: Vec<(String, Option<(f64, f64)>)>,
    /// A whole sensitivity analysis the assistant set up (the tool `sensitivity`): the factors with their ranges
    /// and the settings. Many runs takes it and comes to the front; the user presses Run.
    pub ask_sensitivity: Option<AskedSensitivity>,
    /// The canvas asked for (a layer's node shown: the model's pane to the front, the main window too).
    pub ask_model: bool,
    /// The Viewer is in a window of its own (told by the application each frame), and the Viewer's button asked to
    /// take it out of the dock or back into it.
    pub viewer_out: bool,
    pub viewer_toggle: bool,
    /// The nodes to run up to, one after the other, to show their outputs (files dropped on the Viewer).
    pub show_queue: Vec<String>,
    /// A path the next file or folder dialog of a node's `path` gives without opening (tests: no dialog can open).
    pub path_answer: Option<String>,
    /// The nodes still to run up to, one run each, after the one going on (the selection's "Run to them").
    pub run_queue: Vec<String>,
    /// The nodes of rasters dropped at once (two or more), a layer each, that the Layers offer to join as one
    /// stack (see `series_drop`).
    pub dropped_rasters: Vec<String>,
    /// How far the node running is, as its operator tells it (a solver's gap...).
    pub task: Option<(String, terraflux_ops::Progress)>,
    /// When Stop was pressed, while the run stops.
    pub stopping: Option<Instant>,
    pub node: String,
    /// The map the simulation starts from, then the map of every step; the cells of each class of each.
    pub maps: Vec<Map>,
    pub counts: Vec<Vec<(f64, usize)>>,
    pub tables: Vec<Table>,
    pub shown: usize,
    pub follow: bool,
    pub warnings: Vec<String>,
    /// The files of a folder that failed in the last run, by the chain of nodes they ran through (its first node's
    /// path): each file's name and why.
    pub failures: BTreeMap<String, Vec<(String, String)>>,
    pub error: Option<String>,
    pub elapsed: Option<Duration>,
    /// What the last whole run wrote: its manifest (`output/manifest.json`, with the outputs), or why not.
    pub recorded: Option<Result<PathBuf, String>>,
    /// The run asked for that is going, for the journal: the model as it ran and the node it runs up to.
    pub journal_run: Option<(Model, Option<String>, Option<String>)>,
    /// A run asked for started with the model's file known: its script of terraflux is due beside it (written by
    /// the application, which has the registry, when the setting is on).
    pub python_due: bool,
    /// The scenario the Parameters pane applied last, with the values it set: runs record its name while those
    /// values stand in the model (see [`Session::scenario_now`]).
    pub scenario_applied: Option<(String, BTreeMap<String, serde_json::Value>)>,
    /// Two maps of past runs read, to be compared in the Viewer once both have run: the nodes that read them (the
    /// one shown, the other) and how.
    pub compare_asked: Option<(String, String, crate::builder::How)>,
    /// How many runs this session has written to the journal (the Runs pane reads it again when it changes).
    pub journal_rev: u64,
    /// The window of *Save a version...*, while it is open.
    pub version_dialog: Option<crate::versions_view::Dialog>,
    /// The window of *Clean outputs...*, while it is open.
    pub clean: Option<crate::clean_view::State>,
    /// A run held back because its outputs may not fit the disk (see [`crate::disk`]); the window asks.
    pub disk_ask: Option<crate::disk::Ask>,
    /// The disk's space, instead of the real one: for tests, to make a disk too small.
    pub disk_space: Option<crate::disk::Space>,
    /// A run held back because it may need more memory than the computer has (see [`crate::memory`]).
    pub memory_ask: Option<crate::memory::Ask>,
    /// A run held back because a `segment.sam` would download its weights for the first time (see
    /// [`crate::sam_view`]); the window asks.
    pub sam_ask: Option<crate::sam_view::Ask>,
    pub started: Option<Instant>,
    pub view: MapView,
    pub thumbs: Thumbs,
    /// The colours of the simulated maps.
    pub coloring: Option<Coloring>,
    /// The inputs' maps; the one shown (none: the simulation).
    pub layers: Vec<Layer>,
    pub layer: Option<usize>,
    /// Going through the steps or maps of the layer by itself.
    pub playing: bool,
    tick: Instant,
    pub selected: Option<String>,
    pub validation: Validation,
    /// The outputs of the nodes run, kept between runs (a run only runs what changed).
    pub cache: Arc<Mutex<Cache>>,
    /// The check run whose results are on show (or that is running): the model on a part of the map or at a coarser
    /// resolution, marked as such until the next normal run (see [`Session::start_check`]).
    pub check: Option<terraflux_ops::check::Check>,
    /// The cache of the normal runs, kept aside while a check run's own is the one in use, so the two never mix and a
    /// long run's results are still there afterwards.
    real_cache: Option<Arc<Mutex<Cache>>>,
    /// Step by step: the runs pause after each step of a loop (Step in the status bar), until Next or Continue.
    pub gate: Arc<Gate>,
    /// How each top-level node did in the last run.
    pub status: BTreeMap<String, NodeStatus>,
    /// How the nodes inside containers did in the last run, by their full place (`group/node`, `outer/inner/node`):
    /// running when they began, done when they ran or, when their container ended, taken from the cache.
    pub inner_status: BTreeMap<String, NodeStatus>,
    /// The model as the statuses know it (as the last run began): an edit is told against it, to take the status
    /// of only the nodes it reaches ([`crate::stale`]).
    pub ran_model: Option<Model>,
    /// The places (`node`, `group/inner`) whose last result is out of date: an edit reached them after they gave
    /// it, and they have not run since. Their statuses are gone, their outputs still there.
    pub stale: BTreeSet<String>,
    /// How long each node took when it last ran (its place: `node`, `container/inner`; a loop's body summed over its
    /// steps), and about how much memory what it gave holds.
    pub timings: BTreeMap<String, (f64, usize)>,
    /// Counters of the changes of the model and of the nodes' states (the canvas is laid out again then).
    pub revision: u64,
    pub status_rev: u64,
    /// When each top-level node last gave a new result (a counter's value: a node taken from the cache keeps its
    /// number): the generation of the picture of what it gave on the canvas.
    pub result_rev: BTreeMap<String, u64>,
    result_clock: u64,
    /// The times the data was read, and the advice on the method worked out for a revision and a reading
    /// ([`Session::advice`]).
    loads: u64,
    advice_of: Mutex<Option<(u64, u64, Vec<crate::advice::Advice>)>>,
    /// What a whole run is expected to write, for the model's revision and the count of runs in the journal.
    disk_of: Mutex<Option<((u64, u64), u64)>>,
    /// The memory a whole run is expected to need, for the same.
    memory_of: Mutex<Option<(MemoryKey, MemoryJob)>>,
    /// The node a run stops at (none: the whole model).
    pub target: Option<String>,
    /// What every top-level node gave in the runs so far (the cache keeps only what may be used again).
    pub outputs: BTreeMap<String, terraflux_ops::Outputs>,
    /// The step of a loop chosen to be shown, by the loop's place (`loop`, `group/loop`, `outer/inner`; none: its
    /// last step, its last element), and what the nodes of its body gave at a step, as the run sent it (kept from the
    /// run before for a loop taken from the cache).
    pub loop_step: BTreeMap<String, usize>,
    pub bodies: BTreeMap<String, (usize, BTreeMap<String, terraflux_ops::Outputs>)>,
    bodies_before: BTreeMap<String, (usize, BTreeMap<String, terraflux_ops::Outputs>)>,
    /// The output shown under the canvas: node and port; the band or step of a stack or series.
    pub preview: Option<(String, String)>,
    pub preview_band: usize,
    /// Whether the band chosen of the rasters shown was shown first already.
    pub preview_chosen: bool,
    pub preview_view: MapView,
    /// The palettes chosen by hand for outputs shown: (node, port).
    pub palettes: std::collections::HashMap<(String, String), crate::builder::Palette>,
    /// The ranges of the colours chosen by hand for outputs of values shown (least, most): (node, port).
    pub ranges: std::collections::HashMap<(String, String), (f64, f64)>,
    /// The Viewer's layers: outputs kept on the map as other nodes are shown, the first at the bottom.
    pub preview_layers: Vec<crate::builder::Layer>,
    /// The groups of the Viewer's layers (see [`crate::builder::Group`]).
    pub preview_groups: Vec<crate::builder::Group>,
    /// The differences the Viewer's layers are (see [`crate::builder::Layer::minus`]), by the maps they are of.
    pub layer_differences: std::collections::HashMap<crate::builder::DifferenceKey, crate::builder::Difference>,
    /// The Plot open in the Viewer (what *Update the plot* keeps), and one asked for (opened when the Viewer is
    /// drawn next).
    pub plot_open: Option<String>,
    pub plot_to_open: Option<String>,
    /// A box (west, south, east, north) the Viewer is to be brought to when it is drawn next: the saved view of the
    /// Plot just opened.
    pub plot_frame: Option<[f64; 4]>,
    /// The map compared with the map shown (by a curtain or side by side).
    pub preview_compare: crate::builder::Compare,
    /// Playing the layers of the output shown in the viewer: when the last one came.
    pub preview_playing: Option<Instant>,
    /// The table of a vector layer's attributes open under the Viewer's map, with the feature selected.
    pub preview_attributes: Option<crate::attribute_table::Open>,
    /// The features selected of each vector layer (node, port), by their rows from 0, kept while its table is closed.
    pub preview_kept: std::collections::HashMap<(String, String), std::collections::BTreeSet<usize>>,
    /// The objects selected in the Viewer and the samples given by clicking (see [`crate::objects_inspect`]).
    pub preview_objects: crate::objects_inspect::ObjectsUi,
    /// The animations (GIF) of steps or of a stack's maps being made, and what the last one said.
    pub animations: crate::animation::Animations,
    pub looks: Looks,
    /// The histograms of the maps shown.
    pub histograms: crate::histogram::Histograms,
    /// The area and statistics of parts of the maps shown, and the profiles along the lines measured on them.
    pub regions: crate::region::Regions,
    pub profiles: crate::region::Jobs<crate::profile::Profile>,
    /// Of the steps of a map of classes shown: the area of each class at every step, the transitions from the first
    /// step to the last, and their window.
    pub steps_areas: crate::region::Jobs<Vec<crate::region::Stats>>,
    /// The ranges of the bands of the layers shown as colour (2nd to 98th percentiles), worked out by threads.
    pub rgb_ranges: crate::rgb::Ranges,
    pub steps_matrix: crate::region::Jobs<Result<Option<crate::difference::Matrix>, String>>,
    /// The same for each consecutive pair of steps (a job a pair), for the flows of every step.
    pub steps_pairs: crate::region::Jobs<Result<Option<crate::difference::Matrix>, String>>,
    pub steps_window: crate::transition_view::State,
    /// Outputs being saved (in threads): where, and what came of it; a word for the status bar and since when.
    saving: Vec<(PathBuf, Receiver<Result<PathBuf, String>>)>,
    pub notice: Option<(String, Instant)>,
    /// Run up to the node shown after every edit; when the last edit was.
    pub auto: bool,
    /// Run the whole model once its data is read.
    pub run_when_ready: bool,
    edited_at: Option<Instant>,
    /// The run going on was started by the application itself (after an edit): its failure is not told.
    quiet_run: bool,
    /// The address and code of the application's pool while other computers work for it (set every frame).
    cluster: Option<(String, terraflux_dist::secure::Code)>,
    /// Where such a run failed (the node), until the next edit or run: its pane says a run tells why.
    pub quiet_failed: Option<String>,
    /// The output whose grid the model's maps are put on (node, port).
    pub reference: Option<(String, String)>,
    /// What the values of nodes' rasters are, as chosen in the preparation (else guessed from their type).
    pub kinds: BTreeMap<String, crate::prepare::Kind>,
    /// The edits of the source, to undo and do again.
    pub history: crate::undo::History,
    /// The model's file followed ([`crate::watch`]); the model another program wrote to it while this one had
    /// edits not saved (to read it or not).
    pub watch: Option<crate::watch::Watch>,
    pub on_disk: Option<Model>,
    /// The model as its file has it (read or saved last).
    pub saved: Option<Model>,
    /// The review of the changes going on (an assistant's, or the differences with another version).
    pub review: Option<crate::review::Review>,
    /// The copy kept of the edits not saved ([`crate::recovery`]): its name and the revision copied, when it was
    /// written; the number of a model never saved (its copy's name).
    pub copy: Option<(String, u64)>,
    pub copied_at: Option<Instant>,
    pub untitled: u64,
    /// A run that just ended, until the application takes it (to tell it when it was long).
    pub ended: Option<Ended>,
    /// The History window of the edits open.
    pub history_open: bool,
    /// The files the model reads that are not found, and the window that finds them again.
    pub relink: crate::relink::Relink,
    /// The window of find and replace in the whole model.
    pub replace: crate::replace::Dialog,
    /// What the model draws that the user's files can replace, kept for a revision ([`crate::my_data_view`]).
    pub my_data: crate::my_data_view::Cache,
    /// How long each node took in the runs of the sessions before (kept per model, [`crate::eta`]), and when the
    /// top-level node running began.
    pub times_before: BTreeMap<String, f64>,
    node_began: Option<Instant>,
}

/// A run that ended: how long it took, why it failed (none: it did its work), whether the application started it
/// itself (a run after an edit).
#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    pub seconds: f64,
    pub failed: Option<String>,
    pub quiet: bool,
}

/// With the setting on, write the session's script of terraflux beside its model's file (`<model>.py`); a failure
/// is told as a save's, a success is quiet.
pub fn python_beside(s: &mut Session, r: &Registry) {
    if !crate::settings::get().python_beside {
        return;
    }
    let Some(path) = s.path.clone() else { return };
    if let Err(e) = crate::python::write_beside(&s.source, r, &path) {
        s.editor.message = Some(format!("the Python script was not written beside the model: {e}"));
    }
}

/// The user's Documents folder: `TERRAFLUX_DOCUMENTS` (for the tests), else `Documents` of the home folder when it
/// is there, else the folder of the application's data.
pub fn documents_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("TERRAFLUX_DOCUMENTS").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    // (the unit tests never write into the user's Documents)
    if cfg!(test) {
        return std::env::temp_dir().join("terraflux-test-documents");
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    home.map(|h| h.join("Documents")).filter(|d| d.is_dir()).unwrap_or_else(crate::settings::data_dir)
}

/// A model's title as a folder name: the characters a file name cannot hold replaced, no dots or spaces at the end.
pub fn folder_name(title: &str) -> String {
    let clean: String =
        title.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let clean = clean.trim().trim_end_matches('.').trim_end();
    if clean.is_empty() { "Untitled".into() } else { clean.to_string() }
}

/// Where the relative paths of a model not saved yet (a template just opened) go: a folder the user can see and
/// write, `<Documents>/Terraflux/<the model's name>`, not the folder the program happens to run in. Not made here.
pub fn unsaved_base(name: Option<&str>) -> PathBuf {
    documents_dir().join("Terraflux").join(folder_name(name.unwrap_or("Untitled")))
}

/// The folder paths are relative to: the model file's, else that of a model not saved ([`unsaved_base`]).
fn base_of(path: Option<&Path>, name: Option<&str>) -> PathBuf {
    match path {
        Some(p) => p.parent().map(Path::to_path_buf).unwrap_or_default(),
        None => unsaved_base(name),
    }
}

impl Session {
    /// Read a model and check it; its data is read in a thread (see [`Session::loading`]).
    pub fn open(path: &Path) -> Result<Session, String> {
        let (source, notes) = Model::load_noting(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut s = Session::new(source, Some(path.to_path_buf()))?;
        s.times_before = crate::eta::times_of(path);
        // map algebra of the old syntax, rewritten: told, and to be saved
        if !notes.is_empty() {
            s.dirty = true;
            s.editor.message = Some(format!(
                "{} written in map algebra's old syntax, rewritten in Python's (save the model to keep it): {}",
                if notes.len() == 1 { "A setting was".to_string() } else { format!("{} settings were", notes.len()) },
                notes.join("; ")
            ));
        }
        Ok(s)
    }

    /// A model without nodes, not saved yet.
    pub fn blank() -> Session {
        let mut m = Model::new("Untitled");
        m.name = Some("Untitled".into());
        Session::new(m, None).expect("an empty model")
    }

    /// A model to start from, not saved yet.
    pub fn template(t: &crate::templates::Template) -> Result<Session, String> {
        Session::from_model(t.model())
    }

    /// A model's edits not saved recovered from a copy ([`crate::recovery`]): its file as it was (`path`), the
    /// edits not saved, a step of undo back to the file as it is on disk.
    pub fn recovered(m: Model, path: Option<PathBuf>) -> Result<Session, String> {
        let disk = path.as_deref().filter(|p| p.is_file()).and_then(|p| Model::load(p).ok());
        let mut s = Session::new(m, path)?;
        if let Some(d) = disk {
            s.history = crate::undo::History::new(&d);
            s.history.changed(&s.source);
            s.saved = Some(d);
        }
        s.dirty = true;
        Ok(s)
    }

    /// Whether the model has edits worth asking about before it is put aside, and keeping a copy of: edits not
    /// saved of a model with a file, or of a new one the user edited (a template only started is not).
    pub fn worth_keeping(&self) -> bool {
        self.dirty && (self.path.is_some() || self.history.can_undo())
    }

    /// A session of a model not saved yet (a template's).
    pub fn from_model(m: Model) -> Result<Session, String> {
        let mut s = Session::new(m, None)?;
        s.dirty = true;
        Ok(s)
    }

    fn new(mut source: Model, path: Option<PathBuf>) -> Result<Session, String> {
        // (a model made in code, as a template's, brought up to date as a model read is)
        source.upgrade();
        let base = base_of(path.as_deref(), source.name.as_deref());
        let shown = path.as_ref().map_or("the model".into(), |p| p.display().to_string());
        let mut model = source.clone();
        terraflux_graph::submodel::expand(&mut model, &base).map_err(|e| format!("{shown}: {e}"))?;
        let issues = check(&model, &Registry::standard());
        let (tx, rx) = std::sync::mpsc::channel();
        let m = model.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Loaded::read(&m, &base));
        });
        let reference = crate::prepare::reference_of(&source);
        let saved = path.as_ref().map(|_| source.clone());
        Ok(Session {
            saved,
            history: crate::undo::History::new(&source),
            toml: None,
            reference,
            kinds: BTreeMap::new(),
            source,
            model,
            editor: EditorState::default(),
            dirty: false,
            fields: BTreeMap::new(),
            path,
            issues,
            unfilled_shown: false,
            findings: Vec::new(),
            inputs: None,
            inputs_of: BTreeMap::new(),
            load_error: None,
            loading: Some(rx),
            run: None,
            progress: None,
            run_total: 0,
            run_done: 0,
            trace_asked: None,
            trace_compare_asked: None,
            trace_choosing: None,
            trace_marks: Vec::new(),
            methods_open: false,
            qgis: Default::default(),
            graph_figure: Default::default(),
            catalog: Default::default(),
            python: None,
            figure: None,
            export: None,
            cutting: None,
            url_layer: None,
            view_vectors: Default::default(),
            ask_problems: false,
            ask_calculator: false,
            ask_viewer: false,
            view_when_made: None,
            ask_vary: Vec::new(),
            ask_sensitivity: None,
            ask_model: false,
            viewer_out: false,
            viewer_toggle: false,
            show_queue: Vec::new(),
            path_answer: None,
            run_queue: Vec::new(),
            dropped_rasters: Vec::new(),
            task: None,
            stopping: None,
            node: String::new(),
            maps: Vec::new(),
            counts: Vec::new(),
            tables: Vec::new(),
            shown: 0,
            follow: true,
            warnings: Vec::new(),
            failures: BTreeMap::new(),
            error: None,
            elapsed: None,
            recorded: None,
            journal_run: None,
            python_due: false,
            scenario_applied: None,
            compare_asked: None,
            journal_rev: 0,
            version_dialog: None,
            clean: None,
            disk_ask: None,
            disk_space: None,
            memory_ask: None,
            sam_ask: None,
            started: None,
            view: MapView::default(),
            thumbs: Thumbs::default(),
            coloring: None,
            layers: Vec::new(),
            layer: None,
            playing: false,
            tick: Instant::now(),
            selected: None,
            validation: Validation { windows: "1, 3, 5, 7, 9, 11".into(), ..Default::default() },
            cache: Arc::new(Mutex::new(Cache::default())),
            check: None,
            real_cache: None,
            gate: Arc::new(Gate::default()),
            loop_step: BTreeMap::new(),
            inner_status: BTreeMap::new(),
            ran_model: None,
            stale: BTreeSet::new(),
            bodies: BTreeMap::new(),
            bodies_before: BTreeMap::new(),
            status: BTreeMap::new(),
            timings: BTreeMap::new(),
            revision: 0,
            status_rev: 0,
            result_rev: BTreeMap::new(),
            result_clock: 0,
            loads: 0,
            advice_of: Mutex::new(None),
            disk_of: Mutex::new(None),
            memory_of: Mutex::new(None),
            target: None,
            outputs: BTreeMap::new(),
            preview: None,
            preview_band: 0,
            preview_chosen: false,
            preview_view: MapView::default(),
            preview_layers: Vec::new(),
            preview_groups: Vec::new(),
            layer_differences: Default::default(),
            plot_open: None,
            plot_to_open: None,
            plot_frame: None,
            preview_compare: Default::default(),
            preview_playing: None,
            preview_attributes: None,
            preview_kept: Default::default(),
            preview_objects: Default::default(),
            animations: Default::default(),
            palettes: Default::default(),
            ranges: Default::default(),
            looks: Looks::default(),
            histograms: Default::default(),
            regions: Default::default(),
            profiles: Default::default(),
            steps_areas: Default::default(),
            rgb_ranges: Default::default(),
            steps_matrix: Default::default(),
            steps_pairs: Default::default(),
            steps_window: Default::default(),
            auto: true,
            edited_at: None,
            run_when_ready: false,
            quiet_run: false,
            cluster: None,
            quiet_failed: None,
            saving: Vec::new(),
            notice: None,
            watch: None,
            on_disk: None,
            review: None,
            copy: None,
            copied_at: None,
            untitled: crate::recovery::next_untitled(),
            ended: None,
            history_open: false,
            relink: Default::default(),
            replace: Default::default(),
            my_data: Default::default(),
            times_before: BTreeMap::new(),
            node_began: None,
        })
    }

    /// Read the model's data again, in a thread (its inputs changed).
    pub fn read_data(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (m, base) = (self.model.clone(), self.base());
        std::thread::spawn(move || {
            let _ = tx.send(Loaded::read(&m, &base));
        });
        self.loading = Some(rx);
    }

    /// The files the model reads that are not found, worked out again after an edit or a reading of the data.
    pub fn follow_files(&mut self) {
        let base = self.base();
        let saved = self.path.is_some();
        self.relink.follow(&self.source, &base, (self.revision, self.loads), saved);
    }

    /// The folder the model's paths are relative to: its file's, else (not saved yet) the model's folder in the
    /// user's Documents ([`unsaved_base`]).
    pub fn base(&self) -> PathBuf {
        base_of(self.path.as_deref(), self.model.name.as_deref())
    }

    /// Make the folder of a model not saved yet, before a run that writes files (a saved model's folder is there).
    fn make_base(&self) {
        fn writes(nodes: &[terraflux_graph::Node]) -> bool {
            nodes.iter().any(|n| {
                terraflux_dist::worker::WRITE_OPS.contains(&n.op.as_str())
                    || n.op == "ml.write"
                    || n.body.as_ref().is_some_and(|b| writes(&b.nodes))
            })
        }
        if self.path.is_none() && writes(&self.model.nodes) {
            let _ = std::fs::create_dir_all(self.base());
        }
    }

    /// The model's name, else its file's.
    pub fn title(&self) -> String {
        self.model
            .name
            .clone()
            .unwrap_or_else(|| self.path.as_ref().map_or("Untitled".into(), |p| p.display().to_string()))
    }

    /// Whether the data is still being read.
    pub fn loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Wait for the data.
    pub fn wait(&mut self) {
        if let Some(rx) = self.loading.take() {
            match rx.recv() {
                Ok(l) => self.loaded(l),
                Err(_) => self.load_error = Some("the data could not be read".into()),
            }
        }
    }

    fn loaded(&mut self, l: Loaded) {
        self.loads += 1;
        self.inputs_of = l.of;
        match l.inputs {
            Ok(i) => {
                self.inputs = Some(i);
                self.load_error = None;
            }
            Err(e) => {
                self.inputs = None;
                self.load_error = Some(e);
            }
        }
        self.findings = l.findings;
        if let Some((m, look)) = l.start {
            self.coloring = Some(look.coloring);
            self.maps = vec![m];
            self.counts = vec![look.counts];
        }
        self.layers = l.layers;
        if self.maps.is_empty() && !self.layers.is_empty() {
            self.layer = Some(0);
        }
    }

    /// The advice on the model's method ([`crate::advice`]: what a reviewer would ask), worked out again when the
    /// model or its data changed.
    pub fn advice(&self) -> Vec<crate::advice::Advice> {
        let mut a = self.advice_method();
        // the memory a run needs, once worked out (in the background): not part of what is kept above
        if let Some((e, Some(ram))) = self.memory_poll()
            && let Some(m) = crate::memory::advice_for(&e, ram)
        {
            a.push(m);
            a.sort_by_key(|x| std::cmp::Reverse(x.level));
        }
        a
    }

    fn advice_method(&self) -> Vec<crate::advice::Advice> {
        let mut held = self.advice_of.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((rev, loads, a)) = held.as_ref()
            && *rev == self.revision
            && *loads == self.loads
        {
            return a.clone();
        }
        let a = crate::advice::advise(&self.model, &Registry::standard(), &self.base(), self.inputs.as_ref());
        *held = Some((self.revision, self.loads, a.clone()));
        a
    }

    /// The folder a whole run writes its outputs to.
    pub fn output_dir(&self) -> PathBuf {
        self.base().join("output")
    }

    /// The bytes a whole run is expected to write (about): those of the latest run in the journal, the model's own
    /// when it has none, else worked out from its maps. Kept until the model or the journal changes.
    pub fn run_bytes(&self) -> u64 {
        let key = (self.revision, self.journal_rev);
        let mut held = self.disk_of.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, bytes)) = held.as_ref()
            && *k == key
        {
            return *bytes;
        }
        let kept = self.path.as_deref().and_then(terraflux_exec::journal::Journal::of).and_then(|j| {
            crate::disk::from_journal(&j.entries(), terraflux_exec::journal::hash_of(&self.source).as_deref())
        });
        let bytes = kept.unwrap_or_else(|| crate::disk::from_model(&self.model, &Registry::standard(), &self.base()));
        *held = Some((key, bytes));
        bytes
    }

    /// Whether a run asked for may start as far as the disk goes: when its outputs may not fit it, the window asks
    /// first ([`Session::disk_ask`]); when they leave little, that is told. Only for a run that writes outputs (the
    /// whole model, saved).
    pub fn disk_ok(&mut self) -> bool {
        if self.path.is_none() || self.dirty {
            return true;
        }
        match crate::disk::plan(self.run_bytes(), &self.output_dir(), self.disk_space) {
            crate::disk::Plan::Go => true,
            crate::disk::Plan::Warn(text) => {
                self.notice = Some((text, Instant::now()));
                true
            }
            crate::disk::Plan::Ask(text) => {
                self.disk_ask = Some(crate::disk::Ask { text });
                false
            }
        }
    }

    /// The memory a whole run is expected to need (about), from the model with what the nodes' outputs held in the last
    /// run of the same model in the journal in place of its own estimate of them, and the memory the computer had when
    /// it was worked out. It is worked out in a thread of its own (the headers of many files take a while), once for
    /// each state of the model, the journal and the data read; none until it is there ([`Session::memory_wait`]).
    pub fn memory_poll(&self) -> Option<(crate::memory::Estimate, Option<crate::memory::Ram>)> {
        // (not while the model is being edited: half a second after the last edit)
        let quiet = self.edited_at.is_none_or(|t| t.elapsed() > Duration::from_millis(500));
        self.memory_job(quiet)
    }

    fn memory_job(&self, start: bool) -> Option<(crate::memory::Estimate, Option<crate::memory::Ram>)> {
        let key = (self.revision, self.journal_rev, self.loads);
        let mut held = self.memory_of.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().is_none_or(|(k, _)| *k != key) {
            if !start {
                return None;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let (model, dir) = (self.model.clone(), self.base());
            let (path, source) = (self.path.clone(), self.source.clone());
            std::thread::spawn(move || {
                let mut e = crate::memory::estimate(&model, &Registry::standard(), &dir);
                let kept = path.as_deref().and_then(terraflux_exec::journal::Journal::of).and_then(|j| {
                    crate::memory::from_journal(&j.entries(), terraflux_exec::journal::hash_of(&source).as_deref())
                });
                if let Some(k) = kept {
                    e = e.with_measure(k);
                }
                let _ = tx.send(e);
            });
            *held = Some((key, MemoryJob::Running(rx)));
        }
        let (_, job) = held.as_mut()?;
        if let MemoryJob::Running(rx) = job {
            match rx.try_recv() {
                Ok(e) => *job = MemoryJob::Done(e, crate::memory::ram()),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    *job = MemoryJob::Done(crate::memory::Estimate::default(), None)
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        match job {
            MemoryJob::Done(e, r) => Some((e.clone(), *r)),
            MemoryJob::Running(_) => None,
        }
    }

    /// Whether the estimate of the memory is still being worked out.
    pub fn memory_pending(&self) -> bool {
        self.memory_poll().is_none()
    }

    /// [`Session::memory_poll`], waited for up to `ms` milliseconds (a run asked for does not go on without it for
    /// longer than that).
    pub fn memory_wait(&self, ms: u64) -> Option<(crate::memory::Estimate, Option<crate::memory::Ram>)> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            if let Some(r) = self.memory_job(true) {
                return Some(r);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The estimate of the memory, waited for (as long as it takes): for the tests and what must have it.
    pub fn run_memory(&self) -> crate::memory::Estimate {
        self.memory_wait(60_000).map(|(e, _)| e).unwrap_or_default()
    }

    /// Whether a run asked for may start as far as the memory goes: when it may need more than the computer has
    /// available, the window asks first ([`Session::memory_ask`]); when it leaves little, that is told. The memory of
    /// the computer is read now, and the estimate waited for two seconds at most (a run goes on without it after).
    pub fn memory_ok(&mut self) -> bool {
        let Some((e, _)) = self.memory_wait(2000) else {
            self.notice = Some(("the memory the run needs is not worked out yet: not checked".into(), Instant::now()));
            return true;
        };
        match crate::memory::plan(&e, crate::memory::ram(), 1) {
            crate::memory::Plan::Go => true,
            crate::memory::Plan::Warn(text) => {
                self.notice = Some((text, Instant::now()));
                true
            }
            crate::memory::Plan::Ask(ask) => {
                self.memory_ask = Some(ask);
                false
            }
        }
    }

    /// The first `segment.sam` a run to `target` (none: the whole model) needs that would download its weights: no
    /// encoder and decoder given, the weights not in the cache, and the machine not agreed to that download yet.
    pub fn sam_need(&self, target: Option<&str>) -> Option<String> {
        let needed = target.map(|t| self.needed(t));
        let cache = terraflux_ops::cache::root();
        let agreed = crate::settings::get().sam_agreed;
        let text = |n: &terraflux_graph::Node, k: &str| {
            n.params.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from)
        };
        self.model
            .nodes
            .iter()
            .find(|n| {
                if n.op != "segment.sam" || needed.as_ref().is_some_and(|s| !s.contains(&n.id)) {
                    return false;
                }
                // (paths given, or a wire to give them: nothing is downloaded, or it is not known)
                if ["encoder", "decoder", "weights"].iter().any(|k| n.inputs.contains_key(*k)) {
                    return false;
                }
                if text(n, "encoder").is_some() || text(n, "decoder").is_some() {
                    return false;
                }
                let w = text(n, "weights").unwrap_or_else(|| "quant".into());
                // (a name the operator refuses: it says so when it runs)
                let Ok(src) = terraflux_ops::objects::weights::source(&w) else { return false };
                !terraflux_ops::objects::weights::cached(&cache, src) && !agreed.contains(&w)
            })
            .map(|n| n.id.clone())
    }

    /// Whether a run to `target` (none: the whole model) needs no question about SAM's weights first.
    pub fn sam_ok(&self, target: Option<&str>) -> bool {
        self.sam_need(target).is_none()
    }

    /// Open the window of *Clean outputs...*.
    pub fn open_clean(&mut self) {
        match &self.path {
            Some(p) => self.clean = Some(crate::clean_view::State::open(p)),
            None => {
                self.notice = Some(("save the model first: its runs are kept beside its file".into(), Instant::now()))
            }
        }
    }

    /// After an edit of the source: the model run and its checks follow.
    pub fn edited(&mut self) {
        // (a view.plot added, by the assistant or an agent: a Plot)
        self.source.plots_from_nodes();
        // (the frames of nodes deleted, grouped, taken away with them)
        self.source.tidy_notes();
        self.history.changed(&self.source);
        self.dirty = true;
        self.fields.clear();
        self.edited_at = Some(Instant::now());
        self.revision += 1;
        let mut m = self.source.clone();
        let expanded = terraflux_graph::submodel::expand(&mut m, &self.base());
        // what the nodes gave is out of date where the edit reaches, until they run again
        if !self.running() {
            let stale = match (&expanded, &self.ran_model) {
                (Ok(()), Some(ran)) => Some(crate::stale::between(ran, &m)),
                _ => None,
            };
            let before = self.status.len() + self.inner_status.len();
            let stale_before = self.stale.clone();
            // (what had a result, a status or its outputs, and is reached: out of date, not "never run")
            let reached = |at: &str| stale.as_ref().is_none_or(|s| s.hits(at));
            let had: Vec<String> = self
                .status
                .keys()
                .chain(self.outputs.keys())
                .chain(self.inner_status.keys())
                .filter(|at| reached(at))
                .cloned()
                .collect();
            self.stale.extend(had);
            match &stale {
                Some(s) => {
                    self.status.retain(|id, _| !s.hits(id));
                    self.inner_status.retain(|at, _| !s.hits(at));
                    // (a failure kept quiet goes with the node's place, or the container's)
                    if self
                        .quiet_failed
                        .as_deref()
                        .is_some_and(|at| s.hits(at) || s.hits(at.split('/').next().unwrap_or(at)))
                    {
                        self.quiet_failed = None;
                    }
                }
                None => {
                    self.status.clear();
                    self.inner_status.clear();
                    self.quiet_failed = None;
                }
            }
            // (a node taken away has no result to be out of date)
            self.stale.retain(|at| crate::stale::exists(&m, at));
            if self.status.len() + self.inner_status.len() != before || stale.is_none() || self.stale != stale_before {
                self.status_rev += 1;
            }
            if expanded.is_ok() {
                self.ran_model = Some(m.clone());
            }
        }
        match expanded {
            Ok(()) => {
                self.issues = check(&m, &Registry::standard());
                self.unfilled_shown &= self.issues.iter().any(|i| i.unfilled);
                self.toml = None;
                self.model = m;
            }
            Err(e) => self.editor.message = Some(e.to_string()),
        }
    }

    /// Write the model where it was read.
    pub fn save(&mut self) -> Result<(), String> {
        let path = self.path.clone().ok_or("the model has no file yet")?;
        self.save_as(&path)
    }

    /// Write the model to a file, the paths of its files relative to the file's folder; the model is that
    /// file's from then on.
    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        let dir = path.parent().unwrap_or(Path::new(""));
        terraflux_graph::relative_paths(&mut self.source.nodes, dir);
        if self.path.is_none() && self.source.name.as_deref() == Some("Untitled") {
            self.source.name = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        }
        self.source.save(path).map_err(|e| e.to_string())?;
        self.revision += 1;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        self.saved = Some(self.source.clone());
        self.on_disk = None;
        let mut m = self.source.clone();
        if terraflux_graph::submodel::expand(&mut m, dir).is_ok() {
            self.toml = None;
            self.model = m;
        }
        Ok(())
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    pub fn can_run(&self) -> bool {
        !self.running()
            && !self.loading()
            && self.load_error.is_none()
            && !self.issues.iter().any(|i| i.severity == Severity::Error)
            && !self.findings.iter().any(|f| f.level == Level::Error)
    }

    /// The problems told: those of the nodes not filled in yet (a node just added) only once a run was asked for.
    pub fn shown_issues(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|i| !i.unfilled || self.unfilled_shown)
    }

    /// Whether a run may be asked for: it runs ([`Session::can_run`]), or it tells what the nodes not filled in
    /// need ([`Session::ask_run`]).
    pub fn can_ask_run(&self) -> bool {
        self.can_run() || (!self.running() && !self.loading() && self.load_error.is_none() && self.unfilled_only())
    }

    /// A run asked for: whether it may start; when the nodes not filled in stop it, they are told from then on.
    pub fn ask_run(&mut self) -> bool {
        if self.can_run() {
            return true;
        }
        if self.issues.iter().any(|i| i.unfilled) {
            self.unfilled_shown = true;
        }
        false
    }

    /// Whether the only errors are of nodes not filled in (some at least).
    fn unfilled_only(&self) -> bool {
        let mut errors = self.issues.iter().filter(|i| i.severity == Severity::Error).peekable();
        errors.peek().is_some() && errors.all(|i| i.unfilled) && !self.findings.iter().any(|f| f.level == Level::Error)
    }

    /// Whether a run may stop at a node: only the errors of the nodes it needs count, and the engine checks
    /// them.
    pub fn can_run_to(&self) -> bool {
        !self.running() && !self.loading() && self.load_error.is_none()
    }

    /// The folder of the model's frozen results, next to its file (none: not saved).
    pub fn frozen_folder(&self) -> Option<PathBuf> {
        self.path.as_deref().map(terraflux_exec::frozen::folder)
    }

    /// Freeze a node's result (its outputs of the last run written next to the model and used instead of running
    /// it, in later sessions too; not run yet: frozen when it runs) or thaw it: a top-level node's, or one of a
    /// group's body (`path` the groups it is in). The flag is an edit of the model (`edited` follows).
    pub fn freeze(&mut self, path: &[String], id: &str, on: bool) -> Result<(), String> {
        let folder = self.frozen_folder();
        // its place: `group/node` in a group's body
        let at = path.iter().map(String::as_str).chain([id]).collect::<Vec<_>>().join("/");
        if on {
            if self.check.is_some() {
                return Err("the result on show is a check run's, not the model's: run the model, then freeze".into());
            }
            let folder = folder.ok_or("save the model first: a frozen result is kept next to its file")?;
            let outputs = self.cache.lock().unwrap().outputs(&at).cloned();
            if let Some(outputs) = outputs {
                terraflux_exec::frozen::freeze(&folder, &at, &outputs).map_err(|e| format!("{at}: {e}"))?;
                self.cache.lock().unwrap().hold(&at, None, 0);
            }
        } else {
            if let Some(f) = &folder {
                terraflux_exec::frozen::thaw(f, &at).map_err(|e| e.to_string())?;
            }
            self.cache.lock().unwrap().release(&at);
        }
        crate::editor::set_frozen(&mut self.source, path, id, on).map_err(|e| e.to_string())
    }

    /// The frozen results held for the run as the model says: read from disk when not held yet (a new session),
    /// let go of when thawed (an undo).
    fn hold_frozen(&mut self) {
        let folder = self.frozen_folder();
        let mut c = self.cache.lock().unwrap();
        // (a node of a group's body by its place, group/node)
        let frozen = terraflux_exec::frozen_places(&self.model);
        for at in &frozen {
            if !c.holds(at)
                && let Some(f) = &folder
                && let Ok((outputs, when)) = terraflux_exec::frozen::read(f, at)
            {
                c.hold(at, Some(outputs), when);
            }
        }
        let thawed: Vec<String> = c
            .nodes()
            .chain(c.inner_nodes())
            .filter(|at| c.holds(at) && !frozen.iter().any(|f| f == at))
            .map(String::from)
            .collect();
        for at in thawed {
            c.release(&at);
        }
    }

    /// The nodes frozen without a result kept (frozen before they ran, or their files gone): what they gave in
    /// this run written next to the model, and held.
    fn freeze_new(&mut self) {
        let Some(folder) = self.frozen_folder() else { return };
        let mut c = self.cache.lock().unwrap();
        for at in terraflux_exec::frozen_places(&self.model) {
            if c.holds(&at) {
                continue;
            }
            let Some(outputs) = c.outputs(&at).cloned() else { continue };
            match terraflux_exec::frozen::freeze(&folder, &at, &outputs) {
                Ok(()) => {
                    c.hold(&at, None, 0);
                }
                Err(e) => self.warnings.push(format!("{at}: its result could not be frozen: {e}")),
            }
        }
    }

    /// Run the whole model.
    pub fn start(&mut self, repaint: Box<dyn Fn() + Send>) {
        self.start_to(None, repaint);
    }

    /// Run what a node needs (none: the whole model); what did not change since the last run comes from the
    /// cache.
    pub fn start_to(&mut self, target: Option<String>, repaint: Box<dyn Fn() + Send>) {
        self.start_with(target, repaint, false);
    }

    /// Run up to several top-level nodes: the engine stops at one target, so those that no other of them needs (the
    /// last ones) run one after the other, in the model's order; what they share comes from the cache. The first
    /// starts now, the others from `auto_run` as each run ends (a failure drops them).
    pub fn start_to_many(&mut self, targets: &[String], ctx: &egui::Context) {
        let mut last: Vec<String> = targets
            .iter()
            .filter(|t| self.model.nodes.iter().any(|n| &n.id == *t))
            .filter(|t| !targets.iter().any(|o| o != *t && self.needed(o).contains(*t)))
            .cloned()
            .collect();
        last.sort_by_key(|t| self.model.nodes.iter().position(|n| &n.id == t));
        last.dedup();
        if last.is_empty() {
            return;
        }
        let first = last.remove(0);
        self.run_queue = last;
        let c = ctx.clone();
        self.start_to(Some(first), Box::new(move || c.request_repaint()));
    }

    /// The top-level nodes a node needs to run, itself among them.
    fn needed(&self, target: &str) -> std::collections::BTreeSet<String> {
        let among = terraflux_graph::ids(&self.model.nodes);
        let mut seen = std::collections::BTreeSet::new();
        let mut todo = vec![target.to_string()];
        while let Some(id) = todo.pop() {
            if let Some(n) = self.model.nodes.iter().find(|n| n.id == id)
                && seen.insert(id)
            {
                todo.extend(terraflux_graph::dependencies_among(n, &among));
            }
        }
        seen
    }

    /// Whether a node, or one it needs, is not ready to run: an error of the checks (an input it needs not
    /// given), or a setting it needs not filled in (a file to read not chosen yet), in it or in a body.
    fn not_ready(&self, target: &str, r: &Registry) -> bool {
        let needed = self.needed(target);
        let errs = self.issues.iter().any(|i| {
            let top = i.at.split(['.', '/']).next().unwrap_or("");
            i.severity == Severity::Error && needed.contains(top)
        });
        fn unset(n: &terraflux_graph::Node, r: &Registry) -> bool {
            let missing = r.sig(&n.op).is_some_and(|sig| {
                sig.params
                    .iter()
                    .any(|p| p.required && !n.params.contains_key(&p.name) && !n.inputs.contains_key(&p.name))
            });
            missing || n.body.as_ref().is_some_and(|b| b.nodes.iter().any(|m| unset(m, r)))
        }
        errs || self.model.nodes.iter().any(|n| needed.contains(&n.id) && unset(n, r))
    }

    /// Start a run; `quiet`: one the application started by itself (after an edit, to show the node selected),
    /// which tells neither the nodes not filled in nor its failure (they are told when a run is asked for).
    fn start_with(&mut self, target: Option<String>, repaint: Box<dyn Fn() + Send>, quiet: bool) {
        self.start_run(target, repaint, quiet, None);
    }

    /// Run the whole model as a check run (see [`terraflux_ops::check::Check`]): the rasters it reads cut to the
    /// window and coarser, the ones it draws smaller. Its results are marked ([`Session::check`]) until the next normal
    /// run, and kept apart from the normal runs'. Its outputs and manifest go to `<model> runs/check` next to the
    /// model (replaced each time), never over the real outputs; the disk check does not apply (they are small).
    /// Whether it started (the model needs a file to put them beside).
    pub fn start_check(&mut self, check: terraflux_ops::check::Check, repaint: Box<dyn Fn() + Send>) -> bool {
        let Some(path) = self.path.as_deref() else {
            self.notice = Some(("save the model first: a check run writes its files beside it".into(), Instant::now()));
            return false;
        };
        let out = terraflux_exec::journal::check_dir(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
        let _ = std::fs::remove_dir_all(&out);
        self.start_run(None, repaint, false, Some(check.writing_to(out)));
        true
    }

    /// The Viewer's extent as a window for a check run: `[xmin, ymin, xmax, ymax]` of the map shown and its
    /// coordinate system (none when it has none); none when the Viewer shows no map.
    pub fn view_window(&self) -> Option<([f64; 4], Option<String>)> {
        let (g, b) = self.preview_view.visible()?;
        let t = g.transform;
        let at = |c: f32, r: f32| (t[0] + c as f64 * t[1] + r as f64 * t[2], t[3] + c as f64 * t[4] + r as f64 * t[5]);
        let corners = [at(b[0], b[1]), at(b[2], b[1]), at(b[0], b[3]), at(b[2], b[3])];
        let fold =
            |f: fn(f64, f64) -> f64, init: f64, pick: fn(&(f64, f64)) -> f64| corners.iter().map(pick).fold(init, f);
        let window = [
            fold(f64::min, f64::INFINITY, |p| p.0),
            fold(f64::min, f64::INFINITY, |p| p.1),
            fold(f64::max, f64::NEG_INFINITY, |p| p.0),
            fold(f64::max, f64::NEG_INFINITY, |p| p.1),
        ];
        Some((window, crate::map_view::crs_of(g)))
    }

    /// The run, a normal one or (`check`) a check run, with the cache of its own kind: a check run's is a fresh one
    /// (its results are not the model's), the normal one kept aside; the next normal run takes it back, the check's
    /// results and mark gone.
    pub(crate) fn start_run(
        &mut self,
        target: Option<String>,
        repaint: Box<dyn Fn() + Send>,
        quiet: bool,
        check: Option<terraflux_ops::check::Check>,
    ) {
        // (SAM's weights not downloaded yet, and not agreed to: the window asks first; a run the application
        // started by itself only tells it, and is not tried again until the next edit)
        if let Some(node) = self.sam_need(target.as_deref()) {
            if quiet {
                self.edited_at = None;
                if self.sam_ask.is_none() {
                    let text = "a run asks first before it downloads the weights of SAM (segment.sam)";
                    self.notice = Some((text.into(), Instant::now()));
                }
            } else {
                self.sam_ask = Some(crate::sam_view::Ask { node, target, check });
            }
            return;
        }
        // (a run asked for: the nodes not filled in told)
        if !quiet {
            self.unfilled_shown = self.issues.iter().any(|i| i.unfilled);
        }
        self.quiet_run = quiet;
        self.quiet_failed = None;
        match &check {
            Some(_) => {
                let fresh = Arc::new(Mutex::new(Cache::default()));
                let real = std::mem::replace(&mut self.cache, fresh);
                self.real_cache.get_or_insert(real);
            }
            None => {
                if let Some(real) = self.real_cache.take() {
                    self.cache = real;
                    self.outputs.clear();
                    self.stale.clear();
                }
                // (the frozen results are of the whole map: a check run runs those nodes)
                self.hold_frozen();
            }
        }
        self.check = check.clone();
        self.make_base();
        let base = self.base();
        self.edited_at = None;
        // (the statuses this run sets are of the model as it is now)
        self.ran_model = Some(self.model.clone());
        match &target {
            None => {
                self.status.clear();
                self.inner_status.clear();
            }
            Some(t) => {
                self.status.remove(t);
                let within = format!("{t}/");
                self.inner_status.retain(|at, _| !at.starts_with(&within));
            }
        }
        self.status.retain(|_, st| *st != NodeStatus::Failed);
        self.inner_status.retain(|_, st| *st != NodeStatus::Failed);
        self.status_rev += 1;
        self.target = target.clone();
        // how far the run is: none of its nodes done
        self.progress = None;
        self.run_done = 0;
        self.node.clear();
        self.run_total = match &target {
            None => self.model.nodes.len(),
            Some(t) => self.needed(t).len(),
        };
        self.maps.truncate(1);
        self.counts.truncate(1);
        self.tables.clear();
        // the loops' bodies sent again by this run (kept for a loop the cache gives)
        self.bodies_before = std::mem::take(&mut self.bodies);
        self.warnings.clear();
        self.failures.clear();
        self.error = None;
        self.elapsed = None;
        self.shown = 0;
        self.layer = None;
        self.playing = false;
        self.validation.agreement = None;
        self.validation.similarity = None;
        self.started = Some(Instant::now());
        // the data read already, unless the model's inputs changed since
        // (a check run reads its own, cut and coarser)
        let inputs = self.inputs.clone().filter(|_| self.inputs_of == self.model.inputs && check.is_none());
        // a whole run of the model as saved: its outputs and its manifest written next to it, as `terraflux run`
        let record = match &self.path {
            Some(p) if target.is_none() && !self.dirty => Some(Record {
                model_file: std::path::absolute(p).unwrap_or_else(|_| p.clone()),
                out: check.as_ref().and_then(|c| c.out.clone()).unwrap_or_else(|| base.join("output")),
            }),
            _ => None,
        };
        self.recorded = None;
        // (a run asked for goes in the journal when it ends; the application's own runs do not)
        self.journal_run =
            (!quiet && self.path.is_some()).then(|| (self.source.clone(), target.clone(), self.scenario_now()));
        self.python_due = !quiet && check.is_none() && self.path.is_some();
        let (cache, gate) = (self.cache.clone(), self.gate.clone());
        // other computers working for this one's pool take the tiles and the feature groups of the objects
        let cluster = self.cluster.clone();
        self.run = Some(Run::start_checked(
            self.model.clone(),
            inputs,
            base,
            cache,
            target,
            record,
            gate,
            repaint,
            check,
            cluster,
        ));
    }

    /// After an edit, run up to the node shown (when the edits paused a moment and nothing runs).
    pub fn auto_run(&mut self, ctx: &egui::Context) {
        // a whole run asked for before the data was read (a template)
        if self.run_when_ready && !self.loading() {
            self.run_when_ready = false;
            if self.can_run() {
                let c = ctx.clone();
                self.start(Box::new(move || c.request_repaint()));
                return;
            }
        }
        // the next node of "Run to them" (the last run failed: none)
        if self.can_run_to() && !self.run_queue.is_empty() {
            let next = self.run_queue.remove(0);
            if self.error.is_some() || !self.failures.is_empty() {
                self.run_queue.clear();
            } else {
                let c = ctx.clone();
                self.start_to(Some(next), Box::new(move || c.request_repaint()));
                return;
            }
        }
        // the outputs of files dropped on the Viewer, one run each
        if self.can_run_to()
            && let Some(n) = self.show_queue.first().cloned()
        {
            self.show_queue.remove(0);
            let c = ctx.clone();
            self.run_to_show(&n, Box::new(move || c.request_repaint()));
            return;
        }
        self.compare_when_shown();
        let Some(at) = self.edited_at else { return };
        if !self.auto || self.preview.is_none() || !self.can_run_to() {
            return;
        }
        let wait = Duration::from_millis(250);
        if at.elapsed() < wait {
            ctx.request_repaint_after(wait - at.elapsed());
            return;
        }
        let target =
            self.preview.as_ref().map(|(n, _)| n.clone()).filter(|n| self.model.nodes.iter().any(|m| m.id == *n));
        // (a node not ready, as one just added whose file is not chosen yet: no run, nothing to tell until a run
        // is asked for)
        if target.as_ref().is_none_or(|t| self.not_ready(t, &Registry::standard())) {
            self.edited_at = None;
            return;
        }
        let c = ctx.clone();
        self.start_with(target, Box::new(move || c.request_repaint()), true);
    }

    /// The two maps read to be compared (see [`Session::compare_asked`]), in the Viewer's comparison once both have
    /// run; left alone while they are still to run, given up when one did not give its map.
    fn compare_when_shown(&mut self) {
        let Some((a, b, how)) = self.compare_asked.clone() else { return };
        if !self.can_run_to() || !self.show_queue.is_empty() {
            return;
        }
        self.compare_asked = None;
        if self.value_of(&a, "raster").is_none() || self.value_of(&b, "raster").is_none() {
            self.notice = Some(("the maps of the runs could not be read to compare them".into(), Instant::now()));
            return;
        }
        crate::builder::select(self, &Registry::standard(), &a);
        self.preview_compare = crate::builder::Compare {
            with: Some(crate::builder::CompareWith::Output(b, "raster".into())),
            how,
            ..Default::default()
        };
        self.ask_viewer = true;
    }

    /// Run up to a top-level node to show its output (a node double-clicked), as a run after an edit: only when it
    /// is ready, and quiet (what it lacks, or its failure, told by a run asked for). Whether it started.
    pub fn run_to_show(&mut self, target: &str, repaint: Box<dyn Fn() + Send>) -> bool {
        let top = self.model.nodes.iter().any(|n| n.id == target);
        if !top || !self.can_run_to() || self.not_ready(target, &Registry::standard()) {
            return false;
        }
        self.start_with(Some(target.to_string()), repaint, true);
        true
    }

    /// Save an output to a file in a thread (a map, a stack, a series or rasters: GeoTIFF, copied in blocks
    /// whatever its size; a table: CSV; others: JSON); the status bar says when it is done.
    pub fn save_output(&mut self, node: &str, port: &str, path: &Path) {
        let Some(value) = self.value_of(node, port) else {
            self.notice = Some((format!("{node}.{port} has not run: nothing to save"), Instant::now()));
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let p = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(terraflux_exec::write_value(&value, &p, None).map_err(|e| e.to_string()));
        });
        self.saving.push((path.to_path_buf(), rx));
        self.notice = Some((format!("saving {}...", path.display()), Instant::now()));
    }

    /// Whether outputs are being saved.
    pub fn saving(&self) -> bool {
        !self.saving.is_empty()
    }

    /// The output shown in the viewer.
    pub fn preview_value(&self) -> Option<Value> {
        let (node, port) = self.preview.as_ref()?;
        self.value_of(node, port)
    }

    /// An output of a node: from the cache while a run goes on, else from the last run; a node of a loop's body at
    /// the step chosen ([`Session::choose_step`]) when the run kept it.
    pub fn value_of(&self, node: &str, port: &str) -> Option<Value> {
        if let Some(v) = self.at_step(node, port) {
            return Some(v);
        }
        if let Some(v) = self.outputs.get(node).and_then(|o| o.get(port)).filter(|_| !self.running()) {
            return Some(v.clone());
        }
        let kept = self.cache.lock().unwrap().outputs(node).and_then(|o| o.get(port)).cloned();
        kept.or_else(|| self.outputs.get(node)?.get(port).cloned())
    }

    /// The loops a value shown goes through (`node`, the top-level container, and `port`, `inner.node.port`): their
    /// places and the index of each in the chain of ids (`node`, then the ports' ids, the port last), outermost first.
    /// A loop is on the way when the node shown is in its body, at any depth (a group's, a loop's in a loop's).
    pub fn loops_of(&self, node: &str, port: &str) -> Vec<(String, usize)> {
        let ids: Vec<&str> = std::iter::once(node).chain(port.split('.')).collect();
        let shown = ids.len().saturating_sub(2);
        let mut loops = Vec::new();
        let mut nodes = &self.source.nodes;
        for (i, id) in ids[..shown + 1].iter().enumerate() {
            let Some(n) = nodes.iter().find(|n| n.id == *id) else { break };
            if i < shown && matches!(n.op.as_str(), "control.repeat" | "control.each") {
                loops.push((ids[..=i].join("/"), i));
            }
            let Some(b) = &n.body else { break };
            nodes = &b.nodes;
        }
        loops
    }

    /// A node of the body of a loop on the way to what is shown (`node`, `inner.node.port`) at the step chosen of the
    /// innermost loop with one (the loops inside it at their last step), when it was kept.
    fn at_step(&self, node: &str, port: &str) -> Option<Value> {
        let loops = self.loops_of(node, port);
        // (none chosen, a run going step by step: the step it is at, of the innermost loop that sent one)
        let stepping = self.running() && self.gate.stepping.load(std::sync::atomic::Ordering::Relaxed);
        let (place, i) =
            loops.iter().rev().find(|(p, _)| self.loop_step.contains_key(p)).or_else(|| {
                if stepping { loops.iter().rev().find(|(p, _)| self.bodies.contains_key(p)) } else { None }
            })?;
        let (step, results) = self.bodies.get(place)?;
        if self.loop_step.get(place).is_some_and(|k| k != step) {
            return None;
        }
        let ids: Vec<&str> = std::iter::once(node).chain(port.split('.')).collect();
        let (id, p) = (ids.get(i + 1)?, ids[i + 2..].join("."));
        results.get(*id)?.get(&p).cloned()
    }

    /// Show the body of the loop at a place (`loop`, `group/loop`, `outer/inner`) at a step (none: its last), kept from
    /// the next run on. What was kept of the loops inside it is let go: it was kept for another step of this one.
    pub fn choose_step(&mut self, place: &str, step: Option<usize>) {
        match step {
            Some(k) => self.loop_step.insert(place.to_string(), k),
            None => self.loop_step.remove(place),
        };
        let within = format!("{place}/");
        self.bodies.retain(|at, _| !at.starts_with(&within));
        self.gate.want_step(place, step);
    }

    /// Whether the step chosen of the loop at a place was kept by a run (none chosen: the last, always kept).
    pub fn step_kept(&self, place: &str) -> bool {
        self.loop_step.get(place).is_none_or(|k| self.bodies.get(place).is_some_and(|(s, _)| s == k))
    }

    /// How a node did in the last run, by its scope's path and its id.
    pub fn status_at(&self, path: &[String], id: &str) -> Option<NodeStatus> {
        if path.is_empty() {
            self.status.get(id).copied()
        } else {
            self.inner_status.get(&format!("{}/{id}", path.join("/"))).copied()
        }
    }

    /// The places whose result is out of date and to be shown so: with "update after every edit" on, none while a
    /// run is about to start or going on (it brings them up to date a moment later; no flicker).
    pub fn outdated(&self) -> BTreeSet<&str> {
        if self.auto && (self.edited_at.is_some() || self.running()) {
            return BTreeSet::new();
        }
        self.stale.iter().map(String::as_str).collect()
    }

    /// Whether the result of a node (in the scope `path`) is out of date and shown so.
    pub fn is_outdated(&self, path: &[String], id: &str) -> bool {
        let at = if path.is_empty() { id.to_string() } else { format!("{}/{id}", path.join("/")) };
        self.outdated().contains(at.as_str())
    }

    /// Take what the data's reading, the savings and the run sent.
    pub fn poll(&mut self) {
        let mut left = Vec::new();
        for (path, rx) in self.saving.drain(..) {
            match rx.try_recv() {
                Ok(Ok(p)) => self.notice = Some((format!("saved {}", p.display()), Instant::now())),
                Ok(Err(e)) => self.notice = Some((format!("{} not saved: {e}", path.display()), Instant::now())),
                Err(TryRecvError::Empty) => left.push((path, rx)),
                Err(TryRecvError::Disconnected) => {}
            }
        }
        self.saving = left;
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(l) => {
                    self.loading = None;
                    self.loaded(l);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.loading = None;
                    self.load_error = Some("the data could not be read".into());
                }
            }
        }
        let Some(run) = &self.run else { return };
        let mut done = None;
        while let Ok(m) = run.rx.try_recv() {
            match m {
                Message::Node(at) => {
                    let top = at.split('/').next().unwrap_or(&at).to_string();
                    self.stale.remove(&top);
                    self.stale.remove(&at);
                    if self.status.insert(top, NodeStatus::Running) != Some(NodeStatus::Running) {
                        self.status_rev += 1;
                        self.node_began = Some(Instant::now());
                    }
                    // (a node of a body: by its full place)
                    if at.contains('/')
                        && self.inner_status.insert(at.clone(), NodeStatus::Running) != Some(NodeStatus::Running)
                    {
                        self.status_rev += 1;
                    }
                    self.task = None;
                    self.node = at;
                }
                Message::Progress { at, progress } => self.task = Some((at, progress)),
                Message::Timed { at, seconds, bytes } => {
                    self.stale.remove(&at);
                    if at.contains('/')
                        && self.inner_status.insert(at.clone(), NodeStatus::Done { cached: false })
                            != Some(NodeStatus::Done { cached: false })
                    {
                        self.status_rev += 1;
                    }
                    crate::time_estimate::learn(self, &at, seconds);
                    self.timings.insert(at, (seconds, bytes));
                }
                Message::Finished { at, cached } => {
                    // the nodes of its body that did not run (kept: no time told) are done, from the cache
                    let within = format!("{at}/");
                    self.stale.retain(|p| *p != at && !p.starts_with(&within));
                    for (p, st) in self.inner_status.iter_mut() {
                        if p.starts_with(&within) && *st == NodeStatus::Running {
                            *st = NodeStatus::Done { cached: true };
                        }
                    }
                    // a loop taken from the cache: its body as the run before kept it
                    if cached && let Some(b) = self.bodies_before.remove(&at) {
                        self.bodies.entry(at.clone()).or_insert(b);
                    }
                    if !cached {
                        self.result_clock += 1;
                        self.result_rev.insert(at.clone(), self.result_clock);
                    }
                    self.status.insert(at, NodeStatus::Done { cached });
                    self.status_rev += 1;
                    self.run_done += 1;
                }
                // (a run the application started by itself: its failure kept quiet, told by a run asked for)
                Message::Failed(at) if self.quiet_run => self.quiet_failed = Some(at),
                Message::Failed(at) => {
                    self.stale.remove(&at);
                    self.status.insert(at, NodeStatus::Failed);
                    self.status_rev += 1;
                }
                Message::FailedIn(at) => {
                    self.stale.remove(&at);
                    self.inner_status.insert(at, NodeStatus::Failed);
                    self.status_rev += 1;
                }
                Message::Step { at, step, of, values, counts } => {
                    if let Some(Value::Map(m)) = values.get("maps") {
                        self.counts.push(counts.unwrap_or_else(|| class_counts(&m.data)));
                        self.maps.push(m.clone());
                        if self.follow {
                            self.shown = self.maps.len() - 1;
                        }
                    }
                    if let Some(Value::Table(t)) = values.get("info") {
                        self.tables.push(t.clone());
                    }
                    self.progress = Some((at, step, of));
                }
                Message::Body { at, step, results } => {
                    // (stepping: every step sent; the one chosen kept, else the latest)
                    let chosen = self.loop_step.get(&at).copied();
                    if chosen.is_none_or(|k| k == step) || self.bodies.get(&at).is_none_or(|(s, _)| Some(*s) != chosen)
                    {
                        self.bodies.insert(at, (step, results));
                    }
                }
                Message::Warning(w) => self.warnings.push(w),
                Message::Failures { at, failed } => {
                    self.failures.insert(at, failed);
                }
                Message::Recorded(r) => self.recorded = Some(r),
                Message::Done(r) => done = Some(r),
            }
        }
        // stopped, and still busy in a node that cannot stop in the middle a second later: let it end in the
        // background, its results not shown
        if done.is_none() && self.stopping.is_some_and(|t| t.elapsed() > Duration::from_secs(1)) {
            done = Some(Err(format!("stopped (the node {} goes on in the background until it ends)", self.node)));
            if let Some(run) = self.run.take() {
                run.detach();
            }
        }
        if let Some(r) = done {
            self.run = None;
            self.task = None;
            self.progress = None;
            self.stopping = None;
            self.elapsed = self.started.map(|t| t.elapsed());
            self.status.retain(|_, st| *st != NodeStatus::Running);
            self.inner_status.retain(|_, st| *st != NodeStatus::Running);
            self.status_rev += 1;
            // the nodes' times kept for the next sessions (a model with a file)
            if let Some(p) = &self.path
                && !self.timings.is_empty()
            {
                for (at, (secs, _)) in &self.timings {
                    self.times_before.insert(at.clone(), *secs);
                }
                crate::eta::keep(p, self.times_before.clone());
            }
            self.node_began = None;
            self.ended = Some(Ended {
                seconds: self.elapsed.map_or(0.0, |e| e.as_secs_f64()),
                failed: r.as_ref().err().cloned(),
                quiet: self.quiet_run,
            });
            self.journal_ended(&r);
            match r {
                Ok(results) => {
                    self.outputs.extend(results.values);
                    // (a check run's results are not the model's: not frozen)
                    if self.check.is_none() {
                        self.freeze_new();
                    }
                }
                Err(_) if self.quiet_run => {}
                Err(e) => self.error = Some(e),
            }
            self.quiet_run = false;
            self.outputs.retain(|id, _| self.model.nodes.iter().any(|n| n.id == *id));
            self.stale.retain(|at| crate::stale::exists(&self.model, at));
        }
    }

    /// The name of the scenario applied from the Parameters pane while the values it set stand in the model.
    pub fn scenario_now(&self) -> Option<String> {
        let (name, set) = self.scenario_applied.as_ref()?;
        let now = terraflux_exec::journal::values_of(&self.source);
        // (a value of the scenario that is no parameter nor input of values is not told by the journal's values)
        set.iter().all(|(k, v)| now.get(k).is_none_or(|n| n == v)).then(|| name.clone())
    }

    /// A run asked for that ended, written to the model's journal (with the outputs and the manifest a whole run
    /// of the model as saved wrote), its small outputs copied (Settings, Runs: 50 MB at most by default, a
    /// moment's copy).
    fn journal_ended(&mut self, ended: &Result<terraflux_exec::Results, String>) {
        use terraflux_exec::journal::{Entry, Journal, Kind, Status, values_of};
        let Some((model, target, scenario)) = self.journal_run.take() else { return };
        let Some(journal) = self.path.as_deref().and_then(Journal::of) else { return };
        let seconds = self.elapsed.map_or(0.0, |e| e.as_secs_f64());
        let kind = match (&self.check, target) {
            (Some(c), _) => Kind::Check(c.clone()),
            (None, t) => t.map_or(Kind::Run, Kind::To),
        };
        let mut entry = Entry::new(kind, "app", seconds);
        entry.status = match ended {
            Ok(_) => Status::Done,
            Err(e) if e.contains("was stopped") || e.starts_with("stopped") => Status::Stopped,
            Err(e) => Status::Failed(e.clone()),
        };
        entry.values = values_of(&model);
        // the cells of the images it read, for the settings measured in cells (check_model, [`crate::cells`])
        if ended.is_ok() && matches!(entry.kind, Kind::Run | Kind::To(_)) {
            entry.cells = crate::cells::sizes(&model, &self.base());
        }
        entry.scenario = scenario;
        entry.warnings = self.warnings.clone();
        // what the nodes' outputs hold, to tell the memory of the next run of this model ([`crate::memory`])
        if ended.is_ok() && matches!(entry.kind, Kind::Run) {
            entry.memory = self.timings.iter().filter(|(at, _)| !at.contains('/')).map(|(_, (_, b))| *b as u64).sum();
        }
        if let Some(Ok(file)) = &self.recorded
            && let Ok(text) = std::fs::read_to_string(file)
            && let Ok(manifest) = serde_json::from_str::<terraflux_exec::testing::Manifest>(&text)
        {
            entry = entry.with_manifest(&manifest, file);
        }
        if journal.keeping(crate::settings::keep()).record(entry, &model).is_ok() {
            self.journal_rev += 1;
        }
    }

    /// How far the run is (0 to 1) and in words: the top-level nodes done, with the share of the one running (a
    /// loop's steps, or what its operator tells), and what runs.
    pub fn run_progress(&self) -> (f32, String) {
        let (frac, text, _) = self.run_going();
        (frac, text)
    }

    /// How far the run is (0 to 1), in words, and the share of the top-level node running when it tells it.
    fn run_going(&self) -> (f32, String, Option<f32>) {
        let top = |at: &str| at.split('/').next().unwrap_or(at).to_string();
        let running = top(&self.node);
        let mut told = None;
        let mut part = 0.0;
        let mut text = if self.node.is_empty() { "starting".to_string() } else { self.node.clone() };
        if let Some((at, step, of)) = &self.progress
            && top(at) == running
        {
            part = *step as f32 / (*of).max(1) as f32;
            told = Some(part);
            text = format!("{at}: step {step} of {of}");
        }
        if let Some((at, p)) = &self.task
            && top(at) == running
        {
            if let Some(f) = p.fraction {
                part = f as f32;
                told = Some(part);
            }
            if !p.text.is_empty() {
                text = format!("{at}: {}", p.text);
            }
        }
        let total = self.run_total.max(1) as f32;
        let done = (self.run_done as f32 + part.clamp(0.0, 1.0)).min(total);
        (done / total, format!("{text} ({} of {} nodes)", self.run_done.min(self.run_total), self.run_total), told)
    }

    /// The time the run has left ([`crate::eta`]): by how long its nodes took before (in this session, else in the
    /// ones before), else guessed from how far it is.
    pub fn time_left(&self) -> Option<crate::eta::Left> {
        if !self.running() {
            return None;
        }
        let (fraction, _, told) = self.run_going();
        let running = self.node.split('/').next().unwrap_or(&self.node).to_string();
        let all: Vec<String> = match &self.target {
            None => self.model.nodes.iter().map(|n| n.id.clone()).collect(),
            Some(t) => self.needed(t).into_iter().collect(),
        };
        let waiting: Vec<&str> = all
            .iter()
            .map(String::as_str)
            .filter(|n| *n != running && !matches!(self.status.get(*n), Some(NodeStatus::Done { .. })))
            .collect();
        let mut times = self.times_before.clone();
        times.extend(self.timings.iter().map(|(at, (s, _))| (at.clone(), *s)));
        let since = self.node_began.map_or(0.0, |t| t.elapsed().as_secs_f64());
        let g = crate::eta::Going {
            waiting,
            running: (!running.is_empty()).then_some((running.as_str(), told, since)),
            fraction,
            elapsed: self.started.map_or(0.0, |t| t.elapsed().as_secs_f64()),
        };
        crate::eta::left(&g, &times)
    }

    /// The cells of each class at each step (rows: steps).
    pub fn areas(&self) -> &[Vec<(f64, usize)>] {
        &self.counts
    }

    /// The maps of the layer shown.
    pub fn frames(&self) -> usize {
        match self.layer {
            None => self.maps.len(),
            Some(i) => self.layers.get(i).map_or(0, |l| l.bands.len()),
        }
    }

    /// The map of the layer shown.
    pub fn frame(&self) -> usize {
        match self.layer {
            None => self.shown.min(self.maps.len().saturating_sub(1)),
            Some(i) => self.layers.get(i).map_or(0, |l| l.shown),
        }
    }

    pub fn set_frame(&mut self, k: usize) {
        let k = k.min(self.frames().saturating_sub(1));
        match self.layer {
            None => {
                self.shown = k;
                self.follow = k + 1 == self.maps.len();
            }
            Some(i) => {
                if let Some(l) = self.layers.get_mut(i) {
                    l.shown = k;
                }
            }
        }
    }

    /// The map shown, its look and its name.
    pub fn current(&self) -> Option<(Map, Look, String)> {
        match self.layer {
            None => {
                let k = self.frame();
                let m = self.maps.get(k)?;
                let name = if k == 0 { "the start".to_string() } else { format!("step {k}") };
                let coloring = self.coloring.clone().unwrap_or(Coloring::Continuous {
                    min: 0.0,
                    max: 1.0,
                    ramp: Default::default(),
                    log: false,
                });
                Some((
                    m.clone(),
                    Look { coloring, counts: self.counts.get(k).cloned().unwrap_or_default(), product: None },
                    name,
                ))
            }
            Some(i) => {
                let l = self.layers.get(i)?;
                let (name, m, look) = l.bands.get(l.shown)?;
                let name = if l.stack { format!("{} / {name}", l.name) } else { format!("{} ({name})", l.name) };
                Some((m.clone(), look.clone(), name))
            }
        }
    }

    pub fn validate(&mut self) {
        let v = &mut self.validation;
        v.error = None;
        let result = (|| -> Result<(Agreement, Table), String> {
            let path = v.observed.as_ref().ok_or("choose the observed map")?;
            let r = Raster::read(path).map_err(|e| e.to_string())?;
            let start = self.maps.first().ok_or("no start map")?;
            let last = self.maps.last().filter(|_| self.maps.len() > 1).ok_or("run the model first")?;
            if r.grid.width != start.grid.width || r.grid.height != start.grid.height {
                return Err("the observed map is on another grid".into());
            }
            let obs = Map::new(start.grid.clone(), r.bands[v.band.min(r.bands.len() - 1)].masked(r.nodata));
            let windows: Vec<i32> = v
                .windows
                .split(',')
                .map(|s| s.trim().parse::<i32>().map_err(|_| format!("{:?} is not a window", s.trim())))
                .collect::<Result<_, _>>()?;
            if windows.iter().any(|w| *w < 1 || w % 2 == 0) {
                return Err("windows are odd sides: 1, 3, 5...".into());
            }
            let a = agreement(&obs, last, start).map_err(|e| e.to_string())?;
            let s = similarity_of_differences(start, &obs, last, &windows, true).map_err(|e| e.to_string())?;
            Ok((a, s))
        })();
        match result {
            Ok((a, s)) => {
                v.agreement = Some(a);
                v.similarity = Some(s);
            }
            Err(e) => v.error = Some(e),
        }
    }
}

/// The application.
pub struct TerrafluxApp {
    pub session: Option<Session>,
    /// The other models open, behind the one in front ([`crate::tabs`]), and the place of the one in front among
    /// the tabs.
    pub others: Vec<crate::tabs::Parked>,
    pub front: usize,
    /// Where each model's view and the models open last are kept ([`crate::restore`]; the application's only), and
    /// when they were last.
    pub restore: Option<crate::restore::Store>,
    remembered: Instant,
    /// The window of *Pack for sharing...* or *Open package...*.
    pub pack: Option<crate::pack_view::State>,
    /// The panes of the main window, and the windows of their own.
    pub dock: Option<DockState<Pane>>,
    pub windows: Vec<Detached>,
    window_count: u64,
    /// Where each pane in a window of its own was in the main window (to go back there).
    homes: HashMap<Pane, egui_dock::TabPath>,
    /// Where the layout is kept, its text kept last and when.
    layout_file: Option<PathBuf>,
    layout_text: String,
    layout_saved: Instant,
    pub message: Option<String>,
    /// The name typed for a template of the user's.
    pub template_name: String,
    /// The operators, made once.
    pub registry: Registry,
    pub library: Library,
    pub(crate) hover: Option<Hover>,
    /// Where the Viewer was drawn last (none: not shown), to tell files dropped over it.
    pub viewer_rect: Option<egui::Rect>,
    /// The read node lit while a file hovers over it (its id), as the last frame drew it.
    pub drop_lit: Option<String>,
    /// The window (viewport) the Viewer was drawn in last.
    viewer_viewport: Option<egui::ViewportId>,
    /// The Viewer is to be in a window of its own: kept between sessions, and where it opens.
    pub viewer_out: bool,
    /// A window of its own to bring to the front (a pane asked for in it).
    raise: Option<egui::ViewportId>,
    /// The window brought to the front last, and how many times one was.
    pub raised: (Option<egui::ViewportId>, u32),
    /// The Viewer's window where it is now (x, y, width, height), kept in the settings once it stays still.
    viewer_geometry: Option<[f32; 4]>,
    viewer_geometry_kept: Option<[f32; 4]>,
    /// The place of the Viewer's window seen last, and since when it has been there.
    viewer_geometry_seen: Option<[f32; 4]>,
    viewer_geometry_at: Instant,
    /// All the screens together, in points (none: not known).
    screen: Option<egui::Rect>,
    /// The style applied: the theme, the text's size and the zoom it was made for.
    styled: Option<(String, u32, u32)>,
    /// The settings' window is open.
    pub settings_open: bool,
    /// The About window (Help > About Terraflux) is open.
    pub about_open: bool,
    /// The QGIS plugin's window, and its offer.
    pub qgis_plugin: crate::qgis_plugin::Window,
    /// The window of *Help > Tutorials with a model...*.
    pub tutorial_models: Option<crate::tutorial_models::State>,
    /// The window of *File > Use my data...*.
    pub my_data: Option<crate::my_data_view::State>,
    /// The settings' section shown.
    pub settings_section: SettingsSection,
    /// The Keyboard section's state ([`crate::keymap::Panel`]).
    pub keyboard: crate::keymap::Panel,
    /// The updates of Terraflux: the latest release asked, its installer downloaded ([`crate::update`]).
    pub updater: crate::update::Updater,
    /// The window asking to update (the release), and the user's word given: installed once downloaded.
    update_asked: Option<crate::update::Release>,
    update_go: bool,
    /// The updates' failures told in the toolbar (the user asked), not those of the check at the start.
    pub update_told: bool,
    /// Terraflux was updated since it ran last: from which version, told in the toolbar for a while.
    pub updated_from: Option<(String, Instant)>,
    /// The bytes in the caches (rasters made, data downloaded), measured when (counted again every few seconds
    /// while the settings show it).
    cache_used: Option<(Instant, u64)>,
    /// The map seen last (the viewer): Tab goes from the model to it and back.
    tab_back: Option<Pane>,
    /// Tab was taken this frame: the keyboard's focus it may have given a field is let go at the frame's end.
    tabbed: bool,
    /// The drawer out (the operators' or the files', its pane closed: the pointer went to its tab at the window's
    /// left edge).
    pub drawer: Option<Pane>,
    /// The viewer was opened when the first data came (not again, if it is closed after).
    viewer_opened: bool,
    /// The node's pane was opened when the first node came (not again, if it is closed after).
    node_opened: bool,
    /// The model's document was opened (behind the model's tab) when the first node came (not again, if it is
    /// closed after).
    document_opened: bool,
    /// The first data came: the Prepare drawer is there (its pane does not open by itself).
    prepare_due: bool,
    /// The window to be maximized, at its third frame (the frames drawn so far): on Windows the window shown
    /// after its first frame loses the maximized state it was made with.
    pub maximize: Option<u32>,
    /// The Files pane's folder.
    pub files: crate::files_view::Files,
    /// The model run many times (replicates, scenarios, calibration).
    pub batch: crate::batch_view::BatchState,
    /// The Parameters pane's state.
    pub params: crate::params_view::State,
    /// The runs of the model in front (the Runs pane).
    pub runs: crate::runs_view::State,
    /// The Trace pane's state.
    pub trace: crate::trace_view::State,
    /// The dock is being drawn (taken out of the application meanwhile): the panes asked for then, brought to the
    /// front once it is back.
    in_dock: bool,
    deferred: Vec<Pane>,
    /// The application's pool of workers, shared or not, and this computer lent to another.
    pub computers: crate::computers::Computers,
    /// The assistant: its conversation and its server.
    pub chat: crate::chat::Chat,
    /// The calculator's script, its preview and its console.
    pub calculator: crate::calc_view::Calculator,
    /// The palette of commands, while it is open (ctrl+K).
    pub commands: Option<crate::commands::Commands>,
    /// The window of the keyboard's shortcuts is open (F1).
    pub shortcuts_open: bool,
    /// The main window's title, as last given to it.
    window_title: String,
    /// The models handed by `terraflux mcp` (open_in_app) come here.
    pub handoff: Option<crate::handoff::Listener>,
    /// The copies of the edits not saved, kept from a crash (the application's window has it, not the tests unless
    /// they ask).
    pub recovery: Option<crate::recovery::Keeper>,
    /// What waits for the user's word on the model's edits not saved (the question shown), and the window closing
    /// with the user's word given.
    pub confirm: Option<Then>,
    quitting: bool,
    /// The computer kept from sleeping while Terraflux works (the application's window has it, not the tests).
    pub awake: Option<crate::awake::Awake>,
    /// The system's notifications sent (the application's window; the tests keep them to themselves), what was told
    /// (title, text), and when the batch going on began.
    pub notifications: bool,
    pub told: Vec<(String, String)>,
    batch_began: Option<Instant>,
}

/// What waits for the user's word on the edits not saved of the model open: done once they are saved or thrown away.
#[derive(Debug, Clone, PartialEq)]
pub enum Then {
    Quit,
    New,
    Open(PathBuf),
    Start(Box<Model>),
    Recover(crate::recovery::Found),
    /// The tab in front closed.
    Close,
}

/// The answers to the question on the edits not saved (and to the offer of a copy recovered: Recover, Discard,
/// Later).
#[derive(Clone, Copy)]
enum Answer {
    Save,
    Discard,
    Cancel,
}

/// A row of a list: a name, selected or not, and a note on the right.
fn row(ui: &mut Ui, selected: bool, name: &str, note: &str) -> egui::Response {
    let note = RichText::new(note).size(11.0).color(if selected {
        ui.visuals().selection.stroke.color
    } else {
        ui.visuals().weak_text_color()
    });
    ui.add(egui::Button::selectable(selected, name).right_text(note).min_size(Vec2::new(ui.available_width(), 22.0)))
}

/// The sections of the settings' window, in the order of its column.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SettingsSection {
    #[default]
    Appearance,
    ModelBuilder,
    Runs,
    Performance,
    Cloud,
    Libraries,
    Keyboard,
    About,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 8] = [
        SettingsSection::Appearance,
        SettingsSection::ModelBuilder,
        SettingsSection::Runs,
        SettingsSection::Performance,
        SettingsSection::Cloud,
        SettingsSection::Libraries,
        SettingsSection::Keyboard,
        SettingsSection::About,
    ];

    /// The name in the column and over the section.
    pub fn title(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::ModelBuilder => "Model builder",
            SettingsSection::Runs => "Runs",
            SettingsSection::Performance => "Performance",
            SettingsSection::Cloud => "Cloud storage",
            SettingsSection::Libraries => "Node libraries",
            SettingsSection::Keyboard => "Keyboard",
            SettingsSection::About => "About & updates",
        }
    }
}

/// A group of the settings: a small strong name and its controls under it, a gap after.
fn settings_group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong());
    ui.add_space(2.0);
    add(ui);
    ui.add_space(8.0);
    ui.separator();
}

/// A weak note under the control it explains.
fn settings_note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).weak().size(11.0));
}

/// A button in the accent when it may be pressed.
pub(crate) fn accent_button(text: &str, on: bool) -> egui::Button<'_> {
    if on {
        egui::Button::new(RichText::new(text).color(theme::on_accent()).strong()).fill(theme::accent())
    } else {
        egui::Button::new(text)
    }
}

impl TerrafluxApp {
    /// The application with a model, else with a new model in the builder.
    pub fn new(model: Option<PathBuf>) -> Self {
        let registry = Registry::standard();
        let library = Library::new(&registry);
        terraflux_ops::cache::set_limit(crate::settings::get().cache_gb);
        let mut app = TerrafluxApp {
            template_name: String::new(),
            session: Some(Session::blank()),
            pack: None,
            dock: Some(default_layout()),
            windows: Vec::new(),
            window_count: 0,
            homes: HashMap::new(),
            layout_file: None,
            layout_text: String::new(),
            layout_saved: Instant::now(),
            message: None,
            registry,
            library,
            hover: None,
            viewer_rect: None,
            drop_lit: None,
            viewer_viewport: None,
            viewer_out: false,
            raise: None,
            raised: (None, 0),
            viewer_geometry: None,
            viewer_geometry_kept: crate::settings::get().viewer_window,
            viewer_geometry_seen: None,
            viewer_geometry_at: Instant::now(),
            screen: None,
            styled: None,
            settings_open: false,
            about_open: false,
            qgis_plugin: Default::default(),
            tutorial_models: None,
            my_data: None,
            settings_section: SettingsSection::default(),
            keyboard: Default::default(),
            updater: crate::update::Updater::default(),
            update_asked: None,
            update_go: false,
            update_told: false,
            updated_from: None,
            cache_used: None,
            tab_back: None,
            tabbed: false,
            drawer: None,
            viewer_opened: false,
            node_opened: false,
            document_opened: false,
            prepare_due: false,
            maximize: None,
            files: crate::files_view::Files::default(),
            batch: crate::batch_view::BatchState::new(),
            params: crate::params_view::State::default(),
            runs: crate::runs_view::State::default(),
            trace: crate::trace_view::State::default(),
            in_dock: false,
            deferred: Vec::new(),
            computers: crate::computers::Computers::new(),
            chat: crate::chat::Chat::default(),
            calculator: crate::calc_view::Calculator::default(),
            commands: None,
            shortcuts_open: false,
            window_title: String::new(),
            handoff: None,
            recovery: None,
            confirm: None,
            quitting: false,
            awake: None,
            notifications: false,
            told: Vec::new(),
            batch_began: None,
            others: Vec::new(),
            front: 0,
            restore: None,
            remembered: Instant::now(),
        };
        if let Some(p) = model {
            app.open(&p);
        }
        app
    }

    pub fn open(&mut self, path: &Path) {
        if let Some(k) = self.tab_of(path) {
            self.switch_to(k);
            self.message = None;
            self.focus(Pane::Model);
            return;
        }
        match Session::open(path) {
            Ok(s) => {
                crate::settings::opened_model(path);
                self.put_in_front(s);
                self.message = None;
                self.focus(Pane::Model);
                // a model of data: its viewer beside it, the graph in front; its nodes in the node's pane
                self.panes_due_again();
                self.open_due();
                // its view as it was left
                let kept = self.restore.as_ref().and_then(|st| st.view_of(path));
                if let (Some(v), Some(s)) = (kept, &mut self.session)
                    && let Some(p) = crate::restore::apply(s, &self.registry, &v)
                {
                    self.focus(p);
                }
            }
            Err(e) => self.message = Some(e),
        }
    }

    /// A template in the builder, its graph arranged, its last plot shown in the Viewer (else its last node), and
    /// run.
    pub fn start_template(&mut self, ctx: &egui::Context, t: &crate::templates::Template) {
        self.start_model(ctx, t.model());
    }

    /// A model to start from in the builder (a template's), its graph arranged, its last plot shown in the Viewer
    /// (else its last node), and run.
    pub fn start_model(&mut self, ctx: &egui::Context, model: Model) {
        let mut s = match Session::from_model(model) {
            Ok(s) => s,
            Err(e) => {
                self.message = Some(e);
                return;
            }
        };
        crate::builder::arrange(&mut s, &self.registry);
        // (its last Plot in the Viewer, else what its last node gives)
        if let Some(last) = s.source.nodes.last().map(|n| n.id.clone()) {
            crate::builder::select(&mut s, &self.registry, &last);
        }
        if let Some(plot) = s.source.plots.last().map(|p| p.id.clone()) {
            crate::builder::open_plot(&mut s, &self.registry, &plot);
            // (in the Viewer behind the graph: the model in front)
            s.ask_viewer = false;
        }
        s.run_when_ready = true;
        // (laid out as it comes: not a step to undo, nor an edit to ask about)
        s.history = crate::undo::History::new(&s.source);
        ctx.request_repaint();
        self.put_in_front(s);
        self.message = None;
        self.focus(Pane::Model);
        // what it makes, in the viewer (behind the graph); the node selected in its pane
        self.panes_due_again();
        self.open_due_with(true);
    }

    /// Save the model (asking where when it has no file yet).
    fn save(&mut self, choose: bool) {
        let Some(s) = &mut self.session else { return };
        let path = match (&s.path, choose) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .set_title(t!("Save the model"))
                .add_filter(t!("Terraflux model"), &["toml", "json"])
                .set_file_name("model.toml")
                .save_file(),
        };
        if let Some(p) = path {
            match s.save_as(&p) {
                Ok(()) => {
                    crate::settings::opened_model(&p);
                    python_beside(s, &self.registry);
                }
                Err(e) => s.editor.message = Some(e),
            }
        }
    }

    /// A new model in the builder.
    fn new_model(&mut self) {
        self.put_in_front(Session::blank());
        self.panes_due_again();
        self.focus(Pane::Model);
    }

    /// Process a folder...: in the model open (a new one if none), the folder's rasters through an operator.
    fn process_folder(&mut self) {
        if self.session.is_none() {
            self.new_model();
        }
        self.focus(Pane::Model);
        if let Some(s) = &mut self.session {
            crate::builder::process_folder_dialog(s);
        }
    }

    /// The models handed by `terraflux mcp` (open_in_app): opened here in a tab (its tab when open already) and the
    /// window brought to the front.
    fn take_handoffs(&mut self, ctx: &egui::Context) {
        let Some(h) = &self.handoff else { return };
        let asked: Vec<_> = h.requests.try_iter().collect();
        for r in asked {
            if self.handle_handoff(r) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
        }
    }

    /// A model handed by `terraflux mcp`: opened in a tab (its tab when open already), the answer sent; whether it
    /// was.
    pub fn handle_handoff(&mut self, r: crate::handoff::Request) -> bool {
        let answer = match &r.path {
            // (a click on a notification: only to the front)
            None => Ok(()),
            Some(p) => {
                self.message = None;
                self.open(p);
                self.message.clone().map_or(Ok(()), Err)
            }
        };
        let ok = answer.is_ok();
        let _ = r.answer.send(answer);
        ok
    }

    /// Open a model chosen in a dialog.
    fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter(t!("Terraflux model"), &["toml", "json"]).pick_file() {
            self.ask_open(&p);
        }
    }

    /// The views of the models open, and which are open, kept ([`crate::restore`]).
    pub fn remember(&mut self) {
        self.remembered = Instant::now();
        let Some(st) = self.restore.clone() else { return };
        let pane = self.focused();
        let mut views = Vec::new();
        let mut models = Vec::new();
        let mut front = 0;
        for k in 0..self.tab_count() {
            let in_front = k == self.front;
            let s = if in_front {
                self.session.as_mut()
            } else {
                self.others.get_mut(k - (k > self.front) as usize).map(|p| &mut p.session)
            };
            let Some(s) = s else { continue };
            if let Some(v) = crate::restore::view(s, if in_front { pane } else { None }) {
                if in_front {
                    front = models.len();
                }
                models.push(v.path.clone());
                views.push(v);
            }
        }
        st.keep_views(views);
        st.keep_last(&crate::restore::Last { models, front });
    }

    /// The models open when Terraflux closed opened again, the one in front in front.
    /// At the start: each model's view kept in `store`, and the models open last opened again when no model was
    /// `given` and the setting `reopen` (Settings > Start) is on.
    pub fn start_restoring(&mut self, store: crate::restore::Store, given: bool, reopen: bool) {
        self.restore = Some(store);
        if !given && reopen {
            self.reopen_last();
        }
    }

    pub fn reopen_last(&mut self) {
        let Some(st) = self.restore.clone() else { return };
        let last = st.last();
        for p in &last.models {
            self.open(p);
        }
        self.message = None;
        self.switch_to(last.front);
    }

    /// Whether the model open may be put aside now (it has no edits worth keeping); else the user is asked, and
    /// `then` done after the answer (unless Cancel).
    pub fn may_leave(&mut self, then: Then) -> bool {
        if self.session.as_ref().is_some_and(Session::worth_keeping) {
            self.confirm = Some(then);
            false
        } else {
            true
        }
    }

    /// A new model, in a tab of its own (the one open stays in its tab: nothing to ask).
    pub fn ask_new(&mut self) {
        self.new_model();
    }

    /// A model opened, in a tab of its own.
    pub fn ask_open(&mut self, path: &Path) {
        self.open(path);
    }

    /// A model to start from (a template's), in a tab of its own.
    pub fn ask_start(&mut self, ctx: &egui::Context, model: Model) {
        self.start_model(ctx, model);
    }

    /// Do what waited for the user's word.
    fn go(&mut self, ctx: &egui::Context, then: Then) {
        match then {
            Then::Quit => {
                // (another model with edits not saved: asked about too)
                if !self.may_quit() {
                    return;
                }
                self.remember();
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Then::Close => self.drop_front(),
            Then::New => self.new_model(),
            Then::Open(p) => self.open(&p),
            Then::Start(m) => self.start_model(ctx, *m),
            Then::Recover(f) => self.recover(&f),
        }
    }

    /// The edits not saved of a Terraflux that ended without saving, opened (the file they are of, with them).
    pub fn recover(&mut self, f: &crate::recovery::Found) {
        let Some(k) = &self.recovery else { return };
        let dir = k.dir.clone();
        match crate::recovery::read(&dir, &f.key).and_then(|m| Session::recovered(m, f.note.path.clone())) {
            Ok(s) => {
                self.put_in_front(s);
                self.message = None;
                self.focus(Pane::Model);
                self.panes_due_again();
                self.open_due();
                if let Some(k) = &mut self.recovery {
                    k.answer(&f.key, true);
                }
            }
            Err(e) => self.message = Some(format!("the edits of {} could not be recovered: {e}", f.note.title)),
        }
    }

    /// The question on the edits not saved: Save (then what was asked), Don't save (thrown away, then what was
    /// asked), Cancel (nothing).
    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(then) = self.confirm.clone() else { return };
        let Some(s) = &self.session else {
            self.confirm = None;
            return;
        };
        let title = s.title();
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::new("edits not saved")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(t!("Save the changes to \"{title}\"?", title)).strong().size(15.0));
            ui.add_space(4.0);
            ui.label(RichText::new(t!("The edits not saved are lost if you don't save them.")).weak());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(accent_button("Save", true)).clicked() {
                    answer = Some(Answer::Save);
                }
                if ui.button(t!("Don't save")).clicked() {
                    answer = Some(Answer::Discard);
                }
                if ui.button(t!("Cancel")).clicked() {
                    answer = Some(Answer::Cancel);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(Answer::Cancel);
        }
        match answer {
            Some(Answer::Save) => {
                self.confirm = None;
                self.save(false);
                if self.session.as_ref().is_some_and(|s| !s.dirty) {
                    if let (Some(k), Some(s)) = (&self.recovery, &mut self.session) {
                        k.forget(s);
                    }
                    self.go(ctx, then);
                }
            }
            Some(Answer::Discard) => {
                self.confirm = None;
                if let (Some(k), Some(s)) = (&self.recovery, &mut self.session) {
                    k.forget(s);
                }
                // (thrown away: not asked again for what follows)
                if let Some(s) = &mut self.session {
                    s.dirty = false;
                }
                self.go(ctx, then);
            }
            Some(Answer::Cancel) => self.confirm = None,
            None => {}
        }
    }

    /// Whether a window of Terraflux has the focus (the main one, or the Viewer's of its own).
    fn in_front(&self, ctx: &egui::Context) -> bool {
        // (the focus the window was told last: `focused` follows the system's events)
        let root = ctx.input_for(egui::ViewportId::ROOT, |i| i.focused);
        root || self.viewer_viewport.is_some_and(|v| v != egui::ViewportId::ROOT && ctx.input_for(v, |i| i.focused))
    }

    /// Tell something that ended: the window's button in the taskbar asks for attention, and a notification of the
    /// system says it (the application's window only).
    fn tell(&mut self, ctx: &egui::Context, title: String, body: String) {
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational),
        );
        if self.notifications {
            // (clicked: Terraflux to the front)
            let c = ctx.clone();
            crate::notify::send(&title, &body, move || {
                c.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
                c.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
                c.request_repaint();
            });
        }
        self.told.push((title, body));
    }

    /// The main window asked to close: with edits not saved, the user asked first.
    fn closing(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.quitting {
            return;
        }
        if self.may_quit() {
            self.remember();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    /// The edits not saved of a Terraflux that ended without saving: offered in a strip at the top.
    fn recovery_strip(&mut self, ui: &mut Ui) {
        let Some(f) = self.recovery.as_ref().and_then(|k| k.found.first().cloned()) else { return };
        let more = self.recovery.as_ref().map_or(0, |k| k.found.len() - 1);
        let mut act = None;
        egui::Panel::top("recovery")
            .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::symmetric(8, 5)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let file = f.note.path.as_ref().map_or("never saved".to_string(), |p| p.display().to_string());
                    ui.label(RichText::new("⚠").color(ui.visuals().warn_fg_color));
                    ui.label(t!("Terraflux closed with edits not saved in {title} (copied {copied})", title = f.note.title, copied = crate::recovery::ago(f.note.copied)))
                    .on_hover_text(t!("{file}\nkept by Terraflux {version}", file, version = f.note.version));
                    if more > 0 {
                        ui.label(RichText::new(t!("and {more} more", more)).weak());
                    }
                    if ui.add(accent_button("Recover", true)).on_hover_text(t!("open the model with those edits")).clicked()
                    {
                        act = Some(Answer::Save);
                    }
                    if ui.button(t!("Discard")).on_hover_text(t!("throw those edits away")).clicked() {
                        act = Some(Answer::Discard);
                    }
                    if ui.button(t!("Later")).on_hover_text(t!("asked again the next time Terraflux opens")).clicked() {
                        act = Some(Answer::Cancel);
                    }
                });
            });
        match act {
            Some(Answer::Save) => {
                if self.may_leave(Then::Recover(f.clone())) {
                    self.recover(&f);
                }
            }
            Some(Answer::Discard) => {
                if let Some(k) = &mut self.recovery {
                    k.answer(&f.key, true);
                }
            }
            Some(Answer::Cancel) => {
                if let Some(k) = &mut self.recovery {
                    k.answer(&f.key, false);
                }
            }
            None => {}
        }
    }

    /// Run the whole model.
    fn run_all(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.session else { return };
        if s.disk_ask.is_some() || s.memory_ask.is_some() {
            return;
        }
        if s.ask_run() {
            if !s.disk_ok() || !s.memory_ok() {
                return;
            }
            let ctx = ctx.clone();
            s.start(Box::new(move || ctx.request_repaint()));
        } else if s.unfilled_shown {
            // what the nodes not filled in need
            self.focus(Pane::Problems);
        }
    }

    /// A check run: the whole model on the part of the map the Viewer shows (`view`) or all of it, one cell in every
    /// `coarsen`; its results marked until the next normal run ([`Session::start_check`]).
    fn check_run(&mut self, ctx: &egui::Context, view: bool, coarsen: u32) {
        let Some(s) = &mut self.session else { return };
        if s.disk_ask.is_some() {
            return;
        }
        if !s.ask_run() {
            if s.unfilled_shown {
                self.focus(Pane::Problems);
            }
            return;
        }
        let window = if view { s.view_window() } else { None };
        if view && window.is_none() {
            s.notice = Some(("the Viewer shows no map: there is no view to run on".into(), Instant::now()));
            return;
        }
        let ctx = ctx.clone();
        s.start_check(terraflux_ops::check::Check::new(window, coarsen), Box::new(move || ctx.request_repaint()));
    }

    /// Open the window that asks for a version's label.
    fn ask_version(&mut self) {
        if let Some(s) = &mut self.session {
            s.version_dialog = Some(Default::default());
        }
    }

    /// The window of *Pack for sharing...*: the model as saved is what is packed.
    fn ask_pack(&mut self) {
        let Some(s) = &mut self.session else { return };
        match &s.path {
            Some(p) if !s.dirty => self.pack = Some(crate::pack_view::State::pack(p)),
            _ => s.notice = Some(("save the model first: the file is what is packed".into(), Instant::now())),
        }
    }

    /// Stop the run.
    fn stop_run(&mut self) {
        if let Some(s) = &mut self.session
            && s.stopping.is_none()
            && let Some(r) = &s.run
        {
            r.stop();
            s.stopping = Some(Instant::now());
        }
    }

    /// The model's file: new, open (the models opened last too), save, save as.
    fn file_menu(&mut self, ui: &mut Ui, save: &mut Option<bool>) {
        ui.set_min_width(220.0);
        if ui.add(egui::Button::new(t!("New model")).shortcut_text(crate::keymap::text("new"))).clicked() {
            self.ask_new();
            ui.close();
        }
        if ui.add(egui::Button::new(t!("Open...")).shortcut_text(crate::keymap::text("open_model"))).clicked() {
            ui.close();
            self.open_dialog();
        }
        let recent = crate::settings::recent_models();
        ui.add_enabled_ui(!recent.is_empty(), |ui| {
            ui.menu_button(t!("Open recent"), |ui| {
                for p in recent {
                    let name = p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into_owned());
                    if ui.button(name).on_hover_text(p.display().to_string()).clicked() {
                        ui.close();
                        self.ask_open(&p);
                    }
                }
            });
        });
        if ui
            .button(t!("Open package..."))
            .on_hover_text(t!("a model sent with its data (.tfpack): unpacked, its files checked, the model opened"))
            .clicked()
        {
            ui.close();
            let ext = [terraflux_exec::pack::EXTENSION];
            if let Some(p) = rfd::FileDialog::new().add_filter(t!("Terraflux package"), &ext).pick_file() {
                self.pack = Some(crate::pack_view::State::open_package(&p, false));
            }
        }
        ui.separator();
        let editing = self.session.is_some();
        let can = self.session.as_ref().is_some_and(|s| s.dirty || s.path.is_none());
        if ui
            .add_enabled(can && editing, egui::Button::new(t!("Save")).shortcut_text(crate::keymap::text("save")))
            .clicked()
        {
            *save = Some(false);
            ui.close();
        }
        if ui
            .add_enabled(editing, egui::Button::new(t!("Save as...")).shortcut_text(crate::keymap::text("save_as")))
            .clicked()
        {
            *save = Some(true);
            ui.close();
        }
        if ui
            .add_enabled(
                self.session.is_some() && editing,
                egui::Button::new(t!("Save a version...")).shortcut_text(crate::keymap::text("version")),
            )
            .on_hover_text(
                t!("the model as it is now, kept under a name: to review against or go back to (Runs, Versions)"),
            )
            .clicked()
        {
            ui.close();
            self.ask_version();
        }
        if ui
            .add_enabled(self.session.is_some(), egui::Button::new(t!("Clean outputs...")))
            .on_hover_text(t!("delete the files and folders the runs of the model wrote"))
            .clicked()
        {
            ui.close();
            if let Some(s) = &mut self.session {
                s.open_clean();
            }
        }
        ui.separator();
        if ui
            .add_enabled(self.session.is_some(), egui::Button::new(t!("Pack for sharing...")))
            .on_hover_text(t!("the model and the files it reads in one file (.tfpack) to send: it opens and runs as it is"))
            .clicked()
        {
            ui.close();
            self.ask_pack();
        }
        if ui
            .button(t!("Use my data..."))
            .on_hover_text(
                t!("your files in place of the data a template draws: the grids put right, your classes into the \
                 model's"),
            )
            .clicked()
        {
            ui.close();
            self.my_data.get_or_insert_with(crate::my_data_view::State::new);
        }
        if let Some(s) = &mut self.session
            && ui
                .add(egui::Button::new(t!("Open a raster or vectors...")).shortcut_text(crate::keymap::text("open_data")))
                .clicked()
        {
            ui.close();
            crate::builder::open_data(s, &self.registry);
        }
        if let Some(s) = &mut self.session
            && ui
                .button(t!("Data catalog..."))
                .on_hover_text(t!("climate, terrain, soil, land cover and rivers, downloaded onto the model's grid"))
                .clicked()
        {
            ui.close();
            s.catalog.open = true;
        }
        if ui.button(t!("Process a folder...")).on_hover_text(crate::builder::PROCESS_HELP).clicked() {
            ui.close();
            self.process_folder();
        }
        ui.separator();
        if let Some(s) = &mut self.session {
            ui.menu_button(t!("Compare"), |ui| {
                crate::review::compare_menu(ui, s);
            });
            if ui.button(t!("Export report")).on_hover_text(t!("the model as a document: HTML or PDF")).clicked() {
                ui.close();
                crate::document_view::export(s, &self.registry);
            }
            if ui
                .button(t!("Methods and citations..."))
                .on_hover_text(t!("the model's methods as a paper tells them, the papers to cite (BibTeX, RIS)"))
                .clicked()
            {
                ui.close();
                s.methods_open = true;
            }
            if ui
                .button(t!("Python script..."))
                .on_hover_text(t!("the model as a Python script of terraflux (the Python library, `pip install terraflux-py`): for a paper, a supervisor, a reviewer"))
                .clicked()
            {
                ui.close();
                crate::python::open(s, &self.registry);
            }
            if ui
                .button(t!("Export to QGIS..."))
                .on_hover_text(t!("the run's maps and vector layers, in their colours, as a QGIS project"))
                .clicked()
            {
                ui.close();
                s.qgis.open = true;
            }
            if ui
                .button(t!("Export the model as a figure..."))
                .on_hover_text(
                    t!("the graph as the canvas draws it, as SVG, PDF or PNG, sized to a column of a paper"),
                )
                .clicked()
            {
                ui.close();
                crate::graph_figure::open(s, Vec::new(), None);
            }
        }
    }

    /// The templates by group, and the user's own (a model saved as a template).
    fn templates_menu(&mut self, ui: &mut Ui) {
        ui.label(RichText::new(t!("Models to start from, run at once")).weak().size(11.0));
        for g in crate::templates::GROUPS {
            ui.menu_button(g, |ui| {
                for t in crate::templates::TEMPLATES.iter().filter(|t| t.group == g) {
                    // (one with a tutorial: a link to it at the right of its row)
                    let tutorial = crate::tutorials::for_template(t.name);
                    let start = ui
                        .horizontal(|ui| {
                            let start = ui.button(t.name).on_hover_text(t.about).clicked();
                            // (left to right: a right-to-left layout takes all the width and a menu grows with it)
                            if let Some(tut) = tutorial {
                                let link = egui::Label::new(
                                    RichText::new(t!("tutorial")).small().color(ui.visuals().hyperlink_color),
                                );
                                let resp = ui
                                    .add(link)
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(t!("read the tutorial of this template"))
                                    .interact(egui::Sense::click());
                                if resp.clicked() {
                                    crate::docs::open(&crate::tutorials::url(tut));
                                    ui.close();
                                }
                            }
                            start
                        })
                        .inner;
                    if start {
                        self.ask_start(ui.ctx(), t.model());
                        ui.close();
                    }
                }
            });
        }
        // the user's own: a model saved as a template, opened as a new model
        ui.separator();
        ui.label(RichText::new(t!("Yours")).weak().size(11.0));
        let mut remove = None;
        for (name, path) in crate::templates::user_templates() {
            ui.horizontal(|ui| {
                if ui.button(&name).on_hover_text(path.display().to_string()).clicked() {
                    match terraflux_graph::Model::load(&path) {
                        Ok(m) => self.ask_start(ui.ctx(), m),
                        Err(e) => self.message = Some(format!("{}: {e}", path.display())),
                    }
                    ui.close();
                }
                if ui.small_button("x").on_hover_text(t!("remove this template")).clicked() {
                    remove = Some(path.clone());
                }
            });
        }
        if let Some(p) = remove {
            let _ = std::fs::remove_file(p);
        }
        if let Some(s) = &self.session {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.template_name).hint_text(t!("name")).desired_width(140.0));
                let base = s.path.as_deref().and_then(Path::parent);
                if ui.button(t!("Save this model as a template")).clicked() {
                    let name = if self.template_name.trim().is_empty() {
                        s.source.name.clone().unwrap_or_else(|| "model".into())
                    } else {
                        self.template_name.clone()
                    };
                    match crate::templates::save_user_template(&s.source, base, &name) {
                        Ok(p) => self.message = Some(format!("saved the template {}", p.display())),
                        Err(e) => self.message = Some(e),
                    }
                    self.template_name.clear();
                }
            });
        }
    }

    /// The panes on or off, the layout as it first was, the commands and the shortcuts.
    fn view_menu(&mut self, ui: &mut Ui) {
        for p in Pane::ALL {
            let mut open = self.is_open(p);
            if ui.checkbox(&mut open, p.title()).changed() {
                if open {
                    self.focus(p);
                } else {
                    self.close(p);
                }
            }
        }
        ui.separator();
        // the Viewer on another screen, or back in the dock
        let out = self.detached().contains(&Pane::Viewer);
        let label = if out { "Viewer back into the window" } else { "Viewer in a window of its own" };
        if ui.button(label).on_hover_text(t!("the Viewer out of the dock, to take to another screen (and back)")).clicked()
        {
            self.set_viewer_out(!out);
            ui.close();
        }
        if let Some(s) = &mut self.session
            && ui
                .button(t!("History of the edits"))
                .on_hover_text(t!("the model's edits by name: go back or forward to any"))
                .clicked()
        {
            s.history_open = true;
            ui.close();
        }
        if ui.button(t!("Reset the layout")).clicked() {
            self.viewer_out = false;
            self.windows.clear();
            self.dock = Some(default_layout());
            self.panes_due_again();
            ui.close();
        }
        ui.separator();
        // (its own name in every language, for who does not read the one shown)
        let language = if crate::lang::now() == crate::lang::Language::English {
            "Language".to_string()
        } else {
            format!("{} (Language)", t!("Language"))
        };
        ui.menu_button(language, |ui| {
            for l in crate::lang::Language::ALL {
                if ui.radio(crate::lang::now() == l, l.name()).clicked() {
                    crate::settings::update(|s| s.language = l.code().into());
                    ui.close();
                }
            }
        });
        // the maps as a reader with a colour vision deficiency sees them
        ui.menu_button(t!("Colour vision"), |ui| {
            ui.label(
                RichText::new(t!("every map and legend drawn as this reader sees them, to check a figure"))
                    .weak()
                    .size(11.0),
            );
            let now = crate::palette::vision();
            for v in crate::palette::Vision::ALL {
                if ui.radio(now == v, v.name()).clicked() {
                    crate::palette::set_vision(v);
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui.add(egui::Button::new(t!("Commands...")).shortcut_text(crate::keymap::text("commands"))).clicked() {
            self.commands = Some(Default::default());
            ui.close();
        }
    }

    /// The pages of the website, the keyboard's shortcuts, a report of a problem and About.
    fn help_menu(&mut self, ui: &mut Ui) {
        for (name, path, hover) in crate::docs::PAGES {
            if ui.button(name).on_hover_text(t!("{hover} (on the website)", hover)).clicked() {
                crate::docs::open(&crate::docs::page(path));
                ui.close();
            }
        }
        if ui
            .button(t!("Tutorials with a model..."))
            .on_hover_text(
                t!("the tutorials that come with a model: a template, or files from the website, opened here"),
            )
            .clicked()
        {
            self.tutorial_models.get_or_insert_with(crate::tutorial_models::State::new);
            ui.close();
        }
        if ui
            .button(t!("Start page"))
            .on_hover_text(t!("the page of ways into a first model, on the canvas of an empty model"))
            .clicked()
        {
            crate::start_page::set_closed(ui.ctx(), false);
            crate::settings::update(|s| s.start_page = true);
            ui.close();
        }
        if ui
            .button(t!("QGIS plugin..."))
            .on_hover_text(t!("Terraflux's tools in QGIS's Processing toolbox: added, checked, repaired or removed"))
            .clicked()
        {
            self.qgis_plugin.show();
            ui.close();
        }
        ui.separator();
        if ui.add(egui::Button::new(t!("Keyboard shortcuts")).shortcut_text(crate::keymap::text("shortcuts"))).clicked() {
            self.shortcuts_open = true;
            ui.close();
        }
        let op = self.session.as_ref().and_then(|s| crate::node_view::doc_op(s, &self.registry));
        let page = egui::Button::new(t!("Page of the selected operator")).shortcut_text(crate::keymap::text("op_docs"));
        if ui
            .add_enabled(op.is_some(), page)
            .on_hover_text(t!("the selected node's operator in the operator reference, on the website"))
            .on_disabled_hover_text(t!("select a node of the model first"))
            .clicked()
            && let Some(op) = op
        {
            crate::docs::open(&crate::docs::page(&crate::docs::op_url(&op)));
            ui.close();
        }
        ui.separator();
        if ui
            .button(t!("Report a problem..."))
            .on_hover_text(
                t!("opens a new issue on GitHub with the version, the system and the last failure filled in: you read \
                 it and send it; nothing is sent by Terraflux"),
            )
            .clicked()
        {
            self.report_problem();
            ui.close();
        }
        if ui.button(t!("About Terraflux")).clicked() {
            self.about_open = true;
            ui.close();
        }
    }

    /// The last failure: the last run's, else the first error among the model's problems.
    fn last_failure(&self) -> Option<String> {
        let s = self.session.as_ref()?;
        s.error.clone().or_else(|| {
            s.issues
                .iter()
                .find(|i| i.severity == terraflux_graph::Severity::Error)
                .map(|i| i.to_string())
        })
    }

    /// Help > Report a problem: the form of a new issue in the browser, filled in.
    fn report_problem(&self) {
        let failure = self.last_failure();
        crate::docs::open(&crate::docs::issue_url(
            env!("CARGO_PKG_VERSION"),
            &crate::docs::system(),
            failure.as_deref(),
        ));
    }

    /// The bar at the top: the menus at the left; running the model, its name and how the run goes in the middle;
    /// the tools and the settings at the right.
    fn toolbar(&mut self, ui: &mut Ui) {
        let mut save = None;
        let (mut run, mut stop) = (false, false);
        // a check run asked for: on the view or not, and the resolution's divisor
        let mut check_asked: Option<(bool, u32)> = None;
        ui.horizontal(|ui| {
            // (the modern look: the bar's buttons without a frame until the pointer is over them)
            theme::quiet(ui);
            let (mark, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            crate::logo::paint_mark(ui.painter(), mark, theme::accent(), theme::current().text);
            ui.label(crate::logo::wordmark(14.0, theme::current().text, theme::accent()))
                .on_hover_text(t!("Terraflux {env}", env = env!("CARGO_PKG_VERSION")));
            ui.label(RichText::new(env!("CARGO_PKG_VERSION")).weak().size(11.0))
                .on_hover_text(t!("Terraflux's version (its updates: ⚙, the settings)"));
            self.update_strip(ui);
            // (maps seen as a colour-blind reader sees them: said, and undone in a click)
            let vision = crate::palette::vision();
            if vision != crate::palette::Vision::Normal
                && ui
                    .button(RichText::new(t!("seen with {vision} · back to normal", vision = vision.name())).color(theme::accent()).size(11.5))
                    .on_hover_text(t!("back to normal colour vision (View > Colour vision)"))
                    .clicked()
            {
                crate::palette::set_vision(crate::palette::Vision::Normal);
            }
            ui.add_space(6.0);
            ui.menu_button(t!("File"), |ui| self.file_menu(ui, &mut save));
            ui.menu_button(t!("Templates"), |ui| self.templates_menu(ui));
            if let Some(s) = &mut self.session {
                ui.menu_button(t!("Operators"), |ui| {
                    crate::builder::operators_menu(ui, s, &self.registry, &self.library);
                })
                .response
                .on_hover_text(t!("add an operator after the node selected (also at the window's left edge, and \"/\")"));
            }
            if let Some(s) = &mut self.session {
                ui.menu_button(t!("Edit"), |ui| {
                    if ui
                        .add(egui::Button::new(t!("Find and replace...")).shortcut_text(crate::keymap::text("find_replace")))
                        .on_hover_text(t!("a path, a no-data value or a name changed in every node at once, with a preview (one step of undo)"))
                        .clicked()
                    {
                        ui.close();
                        s.replace.open = true;
                    }
                });
            }
            ui.menu_button(t!("View"), |ui| self.view_menu(ui));
            ui.menu_button(t!("Help"), |ui| self.help_menu(ui));
            ui.separator();
            if let Some(s) = &self.session {
                let label = if theme::modern() { "▶  Run" } else { "Run" };
                run = ui
                    .add_enabled(s.can_ask_run(), accent_button(label, s.can_run()))
                    .on_hover_text(if s.can_run() {
                        format!("run the whole model ({})", crate::keymap::text("run"))
                    } else {
                        format!(
                            "run the whole model ({}): nodes not filled in yet, told among the problems",
                            crate::keymap::text("run")
                        )
                    })
                    .clicked();
                // the check runs: the model on the part of the map in view or at a coarser resolution, to see in
                // seconds whether it is right
                ui.menu_button(t!("Check run"), |ui| {
                    let can = s.can_ask_run();
                    let in_view = s.preview_view.visible().is_some();
                    let note = "landscape metrics, distances and neighbourhoods change with the resolution and the \
                                border: it checks the model, it does not replace it. Its files go to the model's \
                                \"runs/check\" folder, not over the real outputs.";
                    let mut item = |ui: &mut Ui, text: &str, on: bool, hover: &str, ask: (bool, u32)| {
                        if ui.add_enabled(on, egui::Button::new(text)).on_hover_text(hover).on_disabled_hover_text(
                            if can { "the Viewer shows no map: there is no view to run on" } else { "the model cannot run yet (see the problems)" },
                        ).clicked() {
                            check_asked = Some(ask);
                            ui.close();
                        }
                    };
                    let shown = format!("the model on the part of the map the Viewer shows: {note}");
                    item(ui, "Check run on the view", can && in_view, &shown, (true, 1));
                    for n in [2, 4, 8] {
                        let hover = format!("the whole map, one cell in every {n} on each side: {note}");
                        item(ui, &format!("Check run at 1/{n} resolution"), can, &hover, (false, n));
                    }
                    let both = format!("the part of the map the Viewer shows, one cell in every 4: {note}");
                    item(ui, "Check run on the view at 1/4 resolution", can && in_view, &both, (true, 4));
                })
                .response
                .on_hover_text(t!("check runs: the model on a small part of the map or at a coarser resolution, in seconds"));
                stop = ui.add_enabled(s.running() && s.stopping.is_none(), egui::Button::new(t!("Stop"))).clicked();
                // step by step: paused after each step of a loop
                let mut stepping = s.gate.stepping.load(std::sync::atomic::Ordering::Relaxed);
                if ui
                    .toggle_value(&mut stepping, "Step")
                    .on_hover_text(t!("step by step: the run pauses after each step of a loop (its maps shown), until Next or Continue"))
                    .changed()
                {
                    if stepping {
                        s.gate.stepping.store(true, std::sync::atomic::Ordering::Relaxed);
                    } else {
                        s.gate.resume();
                    }
                }
                ui.separator();
            }
            // the tools and the settings at the right first, the model's name and how its run goes (the modern
            // look: in a pill) in the room left; too little room: the tools in a menu (the modern look: their names
            // without dots)
            let tool = |t: &str| if theme::modern() { t.to_string() } else { format!("{t}...") };
            let (menu_id, wide_id) = (ui.id().with("tools in a menu"), ui.id().with("tools' width"));
            let in_menu = ui.data(|d| d.get_temp::<bool>(menu_id)).unwrap_or(false);
            let (mut asked, mut land_change, mut settings) = (None, false, false);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(RichText::new("⚙").size(15.0)).frame(false))
                    .on_hover_text(t!("Settings: the theme, the text's size, the threads..."))
                    .clicked()
                {
                    settings = true;
                }
                ui.separator();
                let tools = |ui: &mut Ui, asked: &mut Option<Pane>, land_change: &mut bool| {
                    if ui
                        .button(tool("Assistant"))
                        .on_hover_text(t!("a chat with a model (of a university, this computer or a provider) that explains, changes and runs the model"))
                        .clicked()
                    {
                        *asked = Some(Pane::Assistant);
                    }
                    if ui
                        .button(tool("Computers"))
                        .on_hover_text(t!("other computers helping with the runs, this one helping another"))
                        .clicked()
                    {
                        *asked = Some(Pane::Computers);
                    }
                    if ui
                        .button(tool("Many runs"))
                        .on_hover_text(t!("the model run many times: replicates, scenarios, calibration"))
                        .clicked()
                    {
                        *asked = Some(Pane::Batch);
                    }
                    if ui
                        .button(tool("Use my data"))
                        .on_hover_text(t!("a land change model from your maps: choose the model, then your data"))
                        .clicked()
                    {
                        *land_change = true;
                    }
                };
                if in_menu {
                    ui.menu_button(t!("Tools"), |ui| {
                        // (in the menu's order, top to bottom: as at the bar's left to right)
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| tools(ui, &mut asked, &mut land_change));
                        if asked.is_some() || land_change {
                            ui.close();
                        }
                    });
                } else {
                    tools(ui, &mut asked, &mut land_change);
                }
                // the room left: the tools in a menu below a fifth of the bar, back on it when they fit again
                let width = ui.min_rect().width();
                let room = ui.available_width();
                let least = 220.0;
                let to_menu = if in_menu {
                    let wide = ui.data(|d| d.get_temp::<f32>(wide_id)).unwrap_or(f32::INFINITY);
                    room + width - wide >= least + 40.0
                } else {
                    ui.data_mut(|d| d.insert_temp(wide_id, width));
                    room < least
                };
                if to_menu {
                    ui.data_mut(|d| d.insert_temp(menu_id, !in_menu));
                    ui.ctx().request_discard("the bar's tools in a menu, or out of it");
                }
                if let Some(s) = &self.session {
                    let tabs = self.tab_count();
                    let colour = self.tab_colour(self.front);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        theme::pill(ui, |ui| {
                        // (several models open: the one in front in its tab's colour)
                        if tabs >= 2 {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(4.0, 16.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2.0, colour);
                        }
                        // the model's name, a dot when it has edits not saved
                        // (cut short when the bar has no room for it)
                        let title = ui
                            .scope(|ui| {
                                ui.set_max_width((ui.available_width() * 0.6).max(60.0));
                                ui.add(egui::Label::new(RichText::new(s.title()).strong()).truncate())
                            })
                            .inner;
                        if let Some(p) = &s.path {
                            title.on_hover_text(p.display().to_string());
                        }
                        if s.dirty {
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.5, ui.visuals().warn_fg_color);
                            resp.on_hover_text(t!("not saved ({text} saves it)", text = crate::keymap::text("save")));
                        }
                        if s.loading() {
                            ui.spinner();
                            ui.label(RichText::new(t!("reading the data...")).weak());
                        }
                        if s.running() && s.stopping.is_none() && s.gate.paused() {
                            if let Some(at) = s.gate.paused_at() {
                                // paused before a node (a breakpoint): what ran before it shown
                                let why = if s.gate.breaks_at(&at) { "its breakpoint" } else { "Next node" };
                                ui.label(RichText::new(t!("paused before {at}", at)).color(theme::accent()))
                                    .on_hover_text(t!("{why}: what ran before it is shown; it has not run yet", why));
                                if ui.button(t!("Next node")).on_hover_text(t!("run it, and pause before the next node")).clicked() {
                                    s.gate.next_node();
                                }
                                if ui.button(t!("Continue")).on_hover_text(t!("run on to the next breakpoint, or to the end")).clicked() {
                                    s.gate.resume();
                                }
                            } else {
                                // paused after a step (in place of the progress)
                                let at = s.progress.as_ref().map(|(at, step, of)| format!("{at}: step {step} of {of}"));
                                ui.label(RichText::new(t!("paused at {at}", at = at.unwrap_or_default())).color(theme::accent()));
                                if ui.button(t!("Next")).on_hover_text(t!("run the next step and pause again")).clicked() {
                                    s.gate.next();
                                }
                                if ui.button(t!("Continue")).on_hover_text(t!("run on to the end without pausing after the steps (the breakpoints still pause it)")).clicked() {
                                    s.gate.resume();
                                }
                            }
                        } else if s.running() && s.stopping.is_none() {
                            let (frac, mut text) = s.run_progress();
                            let mut tip = Vec::new();
                            if let Some(l) = s.time_left() {
                                text = format!("{text} · {}", crate::eta::words(l));
                                tip.extend(crate::eta::ends_at(l));
                            }
                            if self.awake.as_ref().is_some_and(crate::awake::Awake::held) {
                                tip.push("the computer is kept awake until the run ends".to_string());
                            }
                            let bar = theme::progress(ui, Some(frac), &text, 140.0);
                            if !tip.is_empty() {
                                bar.on_hover_text(tip.join("\n"));
                            }
                        }
                        if s.stopping.is_some() {
                            ui.spinner();
                            ui.label(RichText::new(t!("stopping...")).weak());
                        } else if let Some(e) = s.elapsed.filter(|_| !s.running()) {
                            let done = RichText::new(t!("done in {as_secs_f64} s", as_secs_f64 = format!("{:.2}", e.as_secs_f64()))).weak();
                            ui.add(egui::Label::new(done).truncate());
                            match &s.recorded {
                                Some(Ok(p)) => {
                                    let at = p.parent().unwrap_or(p);
                                    if ui
                                        .link(RichText::new(t!("manifest")).weak())
                                        .on_hover_text(t!("the outputs and the manifest of the run written in {at} (terraflux reproduce runs it again); click to open the folder", at = at.display()))
                                        .clicked()
                                    {
                                        crate::batch_view::open_folder(at);
                                    }
                                }
                                Some(Err(e)) => {
                                    ui.label(RichText::new(t!("manifest ✖")).color(ui.visuals().warn_fg_color))
                                        .on_hover_text(t!("the outputs and the manifest of the run were not written: {e}", e));
                                }
                                None => {}
                            }
                        }
                        });
                    });
                }
            });
            if settings {
                self.settings_open = !self.settings_open;
            }
            if let Some(p) = asked {
                self.focus(p);
            }
            if land_change {
                self.my_data = Some(crate::my_data_view::State::land_change());
            }
        });
        if run {
            self.run_all(ui.ctx());
        }
        if let Some((view, coarsen)) = check_asked {
            self.check_run(ui.ctx(), view, coarsen);
        }
        if stop {
            self.stop_run();
        }
        if let Some(choose) = save {
            self.save(choose);
        }
    }

    /// Everything the palette of commands offers: the actions, the models opened last, the templates, the nodes of
    /// the scope shown and the operators.
    fn command_list(&self) -> Vec<crate::commands::Command> {
        use crate::commands::{Command, Do, cmd};
        let c = cmd();
        let action = |label: &str, key: String, act: Do| Command::new(label, "action", key, act);
        let mut all = vec![
            action("Run the whole model", crate::keymap::text("run"), Do::Run),
            action("Check run on the view", String::new(), Do::Check { view: true, coarsen: 1 }),
            action("Check run at 1/2 resolution", String::new(), Do::Check { view: false, coarsen: 2 }),
            action("Check run at 1/4 resolution", String::new(), Do::Check { view: false, coarsen: 4 }),
            action("Check run at 1/8 resolution", String::new(), Do::Check { view: false, coarsen: 8 }),
            action("Check run on the view at 1/4 resolution", String::new(), Do::Check { view: true, coarsen: 4 }),
            action("Run up to the node selected", format!("{c}enter"), Do::RunToHere),
            action("Stop the run", String::new(), Do::Stop),
            action("Save the model", crate::keymap::text("save"), Do::Save),
            action("Save the model as...", crate::keymap::text("save_as"), Do::SaveAs),
            action("Save a version of the model...", crate::keymap::text("version"), Do::Version),
            action("Clean outputs...", String::new(), Do::Clean),
            action("New model", crate::keymap::text("new"), Do::New),
            action("Open a model...", crate::keymap::text("open_model"), Do::Open),
            action("Open a raster or vectors...", crate::keymap::text("open_data"), Do::OpenData),
            action("Process a folder of rasters...", String::new(), Do::ProcessFolder),
            action("Add an operator", "/".into(), Do::Add(String::new())),
            action("Find a node", crate::keymap::text("canvas_find"), Do::Find),
            action("Find and replace in the model...", crate::keymap::text("find_replace"), Do::Replace),
            action("Arrange the nodes", format!("{c}L"), Do::Arrange),
            action("Group the nodes selected", format!("{c}G"), Do::Group),
            action("Ungroup the group selected", format!("{c}shift+G"), Do::Ungroup),
            action("Group the model by stage (data, preparation, model...)", String::new(), Do::GroupByStage),
            action("Save the node selected as my node (a group or a calculator)", String::new(), Do::SaveNode),
            action("Undo", format!("{c}Z"), Do::Undo),
            action("Redo", format!("{c}shift+Z"), Do::Redo),
            action("The model as text, or as a diagram", String::new(), Do::Text),
            action("Use my data: a land change model from your maps", String::new(), Do::LandChange),
            action("Use my data: your files in place of a model's drawn data", String::new(), Do::MyData),
            action("Settings", String::new(), Do::Settings),
            action("Keyboard shortcuts", crate::keymap::text("shortcuts"), Do::Shortcuts),
            action("Help: Quickstart", String::new(), Do::Docs(crate::docs::PAGES[0].1)),
            action("Help: Tutorials", String::new(), Do::Docs(crate::docs::PAGES[1].1)),
            action("Help: Tutorials with a model", String::new(), Do::TutorialModels),
            action("Help: The application", String::new(), Do::Docs(crate::docs::PAGES[2].1)),
            action("Help: Operator reference", String::new(), Do::Docs(crate::docs::PAGES[3].1)),
            action("Help: Report a problem", String::new(), Do::Report),
            action("QGIS plugin: Terraflux's tools in QGIS, added, checked or repaired", String::new(), Do::QgisPlugin),
            action("About Terraflux", String::new(), Do::About),
            action("History of the edits", String::new(), Do::History),
            action("Next model open (its tab)", crate::keymap::text("next_tab"), Do::NextTab),
            action("Close the model in front (its tab)", crate::keymap::text("close_tab"), Do::CloseTab),
            action("Methods and citations: the model as a paper's methods", String::new(), Do::Methods),
            action("Export to QGIS: the run's maps as a QGIS project", String::new(), Do::Qgis),
            action("Export the model as a figure: the graph as SVG, PDF or PNG", String::new(), Do::GraphFigure),
            action("Data catalog: climate, terrain, soil, land cover, rivers to download", String::new(), Do::Catalog),
            action("The model as a Python script (terraflux)", String::new(), Do::Python),
            action("Reset the layout", String::new(), Do::ResetLayout),
        ];
        for p in Pane::ALL {
            all.push(Command::new(format!("Show {}", p.title()), "pane", String::new(), Do::Pane(p)));
        }
        for p in crate::settings::recent_models() {
            let name = p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into_owned());
            all.push(Command::new(format!("Open {name}"), "recent", p.display().to_string(), Do::OpenRecent(p)));
        }
        for (k, t) in crate::templates::TEMPLATES.iter().enumerate() {
            all.push(Command::new(t.name, "template", t.group, Do::Template(k)));
        }
        if let Some(s) = &self.session {
            if let Some(op) = crate::node_view::doc_op(s, &self.registry) {
                let key = crate::keymap::text("op_docs");
                all.push(Command::new("Help: Page of the selected operator", "action", key, Do::OpDocs(op)));
            }
            // (every node at every depth, `group/inner` for those inside)
            for (at, n) in crate::find::walk(&s.source) {
                all.push(Command::new(format!("Go to {}", at.join("/")), "node", n.op.clone(), Do::GoTo(at)));
            }
            // (the places kept: "Go to place 2: Lake", a slot's digit in its detail)
            for p in &s.source.bookmarks {
                let map = p.is_map();
                let label = match p.slot {
                    Some(k) => format!("Go to place {k}: {}", p.name),
                    None => format!("Go to place: {}", p.name),
                };
                let kind = if map { "map place" } else { "canvas place" };
                let key = p.slot.map(|k| k.to_string()).unwrap_or_default();
                all.push(Command::new(label, kind, key, Do::Place { map, name: p.name.clone() }));
            }
        }
        for e in &self.library.entries {
            all.push(Command::new(format!("Add {}", e.name), "operator", e.doc.clone(), Do::Add(e.name.clone())));
        }
        for p in crate::op_presets::PRESETS {
            let label = format!("Add {} ({})", p.title, crate::op_label::label(p.op));
            all.push(Command::new(label, "operator", p.doc, Do::AddPreset(p.key.to_string())));
        }
        for (name, u) in crate::my_nodes::reachable() {
            let doc = u.description.clone().unwrap_or_default();
            let label = if name == u.name { u.label() } else { format!("{name}@{}", u.version) };
            all.push(Command::new(format!("Add {label}"), "my node", doc, Do::AddMine(name)));
        }
        all
    }

    /// Do what a command of the palette asks.
    fn command(&mut self, ctx: &egui::Context, d: crate::commands::Do) {
        use crate::commands::Do;
        match d {
            Do::New => self.ask_new(),
            Do::Open => self.open_dialog(),
            Do::ProcessFolder => self.process_folder(),
            Do::OpenRecent(p) => {
                self.ask_open(&p);
            }
            Do::Save => self.save(false),
            Do::SaveAs => self.save(true),
            Do::Version => self.ask_version(),
            Do::Clean => {
                if let Some(s) = &mut self.session {
                    s.open_clean();
                }
            }
            Do::Run => self.run_all(ctx),
            Do::Check { view, coarsen } => self.check_run(ctx, view, coarsen),
            Do::Stop => self.stop_run(),
            Do::Settings => self.settings_open = true,
            Do::Shortcuts => self.shortcuts_open = true,
            Do::Docs(path) => crate::docs::open(&crate::docs::page(path)),
            Do::OpDocs(op) => crate::docs::open(&crate::docs::page(&crate::docs::op_url(&op))),
            Do::Report => self.report_problem(),
            Do::About => self.about_open = true,
            Do::QgisPlugin => self.qgis_plugin.show(),
            Do::TutorialModels => {
                self.tutorial_models.get_or_insert_with(crate::tutorial_models::State::new);
            }
            Do::NextTab => self.next_tab(1),
            Do::CloseTab => {
                if self.session.is_some() {
                    self.close_tab(self.front);
                }
            }
            Do::History => {
                if let Some(s) = &mut self.session {
                    s.history_open = true;
                }
            }
            Do::Methods => {
                if let Some(s) = &mut self.session {
                    s.methods_open = true;
                }
            }
            Do::Qgis => {
                if let Some(s) = &mut self.session {
                    s.qgis.open = true;
                }
            }
            Do::GraphFigure => {
                if let Some(s) = &mut self.session {
                    crate::graph_figure::open(s, Vec::new(), None);
                }
            }
            Do::Catalog => {
                if let Some(s) = &mut self.session {
                    s.catalog.open = true;
                }
            }
            Do::Python => {
                if let Some(s) = &mut self.session {
                    crate::python::open(s, &self.registry);
                }
            }
            Do::LandChange => self.my_data = Some(crate::my_data_view::State::land_change()),
            Do::MyData => {
                self.my_data.get_or_insert_with(crate::my_data_view::State::new);
            }
            Do::Pane(p) => self.focus(p),
            Do::ResetLayout => {
                self.windows.clear();
                self.dock = Some(default_layout());
                self.panes_due_again();
            }
            Do::Template(k) => self.ask_start(ctx, crate::templates::TEMPLATES[k].model()),
            d => {
                let Some(s) = &mut self.session else { return };
                let r = &self.registry;
                let model = matches!(
                    d,
                    Do::GoTo(_)
                        | Do::Find
                        | Do::Add(_)
                        | Do::AddMine(_)
                        | Do::AddPreset(_)
                        | Do::Arrange
                        | Do::Group
                        | Do::Ungroup
                        | Do::GroupByStage
                );
                let place_pane = match &d {
                    Do::Place { map: true, .. } => Some(Pane::Viewer),
                    Do::Place { .. } => Some(Pane::Model),
                    _ => None,
                };
                match d {
                    Do::Place { map, name } => crate::places::go_named(s, map, &name),
                    Do::OpenData => crate::builder::open_data(s, r),
                    Do::RunToHere => crate::builder::run_selected(ctx, s),
                    Do::Arrange => crate::builder::arrange(s, r),
                    Do::Group => crate::builder::group_selected(s, r),
                    Do::Ungroup => crate::builder::ungroup_selected(s, r),
                    Do::GroupByStage => crate::builder::group_by_stage(s, r),
                    Do::Undo => crate::builder::undo_redo(s, false),
                    Do::Redo => crate::builder::undo_redo(s, true),
                    Do::Text => s.editor.text = !s.editor.text,
                    // (none: the search of the operators)
                    Do::Add(op) if op.is_empty() => s.editor.quick = Some(Default::default()),
                    Do::Add(op) => {
                        if let Err(e) = crate::builder::add(s, r, &op, &[]) {
                            s.editor.message = Some(e);
                        }
                    }
                    Do::AddPreset(key) => {
                        let (op, params) = crate::op_presets::resolve(&format!("{}{key}", crate::op_presets::PREFIX));
                        if let Err(e) = crate::builder::add(s, r, &op, &params) {
                            s.editor.message = Some(e);
                        }
                    }
                    Do::SaveNode => match s.selected.clone() {
                        Some(id) => crate::my_nodes::begin(s, r, &id),
                        None => s.editor.message = Some("select a group or a calculator first".into()),
                    },
                    Do::AddMine(name) => {
                        let added = crate::my_nodes::get(&name, None).and_then(|u| crate::my_nodes::add(s, r, &u));
                        if let Err(e) = added {
                            s.editor.message = Some(e);
                        }
                    }
                    Do::GoTo(at) => crate::find::go(s, r, &at),
                    Do::Replace => s.replace.open = true,
                    Do::Find => {
                        s.editor.text = false;
                        s.editor.find = Some(Default::default());
                    }
                    _ => {}
                }
                if model {
                    self.focus(Pane::Model);
                }
                if let Some(p) = place_pane {
                    self.focus(p);
                }
            }
        }
    }

    /// In the toolbar: Terraflux updated (a minute after it opens), a newer one (the button to update), its
    /// download, the update's failure when the user asked for it.
    fn update_strip(&mut self, ui: &mut Ui) {
        use crate::update::{State, show};
        if let Some((from, at)) = &self.updated_from
            && at.elapsed() < Duration::from_secs(60)
        {
            ui.label(RichText::new(t!("updated to {env}", env = env!("CARGO_PKG_VERSION"))).color(theme::accent()))
                .on_hover_text(t!("Terraflux was {from} when it ran last", from));
        }
        match self.updater.state() {
            State::Available(r) => {
                let b = egui::Button::new(
                    RichText::new(t!("Update to {version}", version = show(r.version))).color(theme::on_orange()).strong(),
                )
                .fill(theme::orange());
                if ui.add(b).on_hover_text(t!("Terraflux {version} is out", version = show(r.version))).clicked() {
                    self.update_asked = Some(r);
                }
            }
            State::Downloading(done, total) => {
                let fraction = total.map(|t| done as f32 / t.max(1) as f32);
                theme::progress(ui, fraction, &format!("downloading Terraflux ({:.0} MB)", done as f64 / 1e6), 120.0);
            }
            State::Ready(..) => {
                ui.spinner();
                ui.label(RichText::new(t!("installing...")).weak());
            }
            State::Failed(e) if self.update_told => {
                ui.label(RichText::new(t!("the update failed")).color(ui.visuals().warn_fg_color)).on_hover_text(e);
            }
            _ => {}
        }
    }

    /// The window asking to update: what happens then, the model's edits not saved saved first. A Terraflux not
    /// of the Windows installer (the zip, macOS, Linux) opens the release's page instead.
    fn update_window(&mut self, ctx: &egui::Context) {
        use crate::update::show;
        let Some(r) = self.update_asked.clone() else { return };
        let mut open = true;
        let (mut go, mut later) = (None, false);
        let dirty = self.session.as_ref().is_some_and(|s| s.dirty);
        let how = crate::update::install().filter(|how| r.package(how).is_some());
        let installer = how.is_some();
        egui::Window::new(t!("Terraflux {version}", version = show(r.version)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(t!("Terraflux {version} is out (this one is {env}).", version = show(r.version), env = env!("CARGO_PKG_VERSION")));
                ui.add_space(4.0);
                if let Some(how) = &how {
                    ui.label(how.tell());
                    if dirty {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(t!("The model has edits not saved: saved first."))
                                .color(ui.visuals().warn_fg_color),
                        );
                    }
                } else {
                    ui.label(
                        t!("This Terraflux cannot replace itself (a copy without the zip's `portable` file, an application \
                         or a folder in a place you may not write, a build): download the new one from its page."),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if installer {
                        let text = if dirty { "Save and update" } else { "Update" };
                        let b = egui::Button::new(RichText::new(text).color(theme::on_orange()).strong())
                            .fill(theme::orange());
                        if ui.add(b).clicked() {
                            go = Some(dirty);
                        }
                    } else if ui.button(t!("Open its page")).clicked() {
                        let page = if r.page.is_empty() {
                            format!("https://github.com/{}/releases/latest", crate::update::REPO)
                        } else {
                            r.page.clone()
                        };
                        crate::update::open_page(&page);
                        later = true;
                    }
                    if ui.button(t!("Not now")).clicked() {
                        later = true;
                    }
                    if installer && !r.page.is_empty() && ui.link("what is new").clicked() {
                        crate::update::open_page(&r.page);
                    }
                });
            });
        if let Some(save) = go {
            if save {
                self.save(false);
                if self.session.as_ref().is_some_and(|s| s.dirty) {
                    // not saved (no file chosen, or it could not be written): asked again
                    return;
                }
            }
            let c = ctx.clone();
            self.updater.download(r, move || c.request_repaint());
            self.update_go = true;
            self.update_told = true;
            later = true;
        }
        if !open || later {
            self.update_asked = None;
        }
    }

    /// The installer downloaded and checked, the user's word given: installed once this application closes, then
    /// opened again with the model.
    fn install_update(&mut self, ctx: &egui::Context) {
        let crate::update::State::Ready(version, ready) = self.updater.state() else { return };
        if !std::mem::take(&mut self.update_go) {
            return;
        }
        let Some(how) = crate::update::install() else { return };
        let model = self.session.as_ref().filter(|s| !s.dirty).and_then(|s| s.path.clone());
        match crate::update::install_after_exit(&how, version, &ready, model.as_deref()) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.updater.fail(e),
        }
    }

    /// The settings, in a window of the application: a column of sections at the left (the look, the model
    /// builder, the runs, the performance, the cloud, the node libraries, the keyboard, the updates) and the one
    /// chosen at the right; kept at once, the look changed at once.
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            self.keyboard.recording = None;
            return;
        }
        let mut open = true;
        let mut st = crate::settings::get();
        let before = st.clone();
        if self.settings_section != SettingsSection::Keyboard {
            self.keyboard.recording = None;
        }
        // a fixed size, kept inside the screen; the keyboard's table wants more width
        let screen = ctx.content_rect();
        let wide: f32 = if self.settings_section == SettingsSection::Keyboard { 860.0 } else { 760.0 };
        let size =
            Vec2::new(wide.min(screen.width() - 40.0).max(360.0), 520.0f32.min(screen.height() - 60.0).max(240.0));
        let nav_w = 150.0;
        let update_ready = matches!(self.updater.state(), crate::update::State::Available(_));
        // (opens centred; the default position only counts the first time, so it stays movable)
        egui::Window::new(t!("Settings"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .show(ctx, |ui| {
                let full = ui.available_size();
                ui.horizontal_top(|ui| {
                    // the sections
                    ui.allocate_ui_with_layout(
                        Vec2::new(nav_w, full.y),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(nav_w);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            for s in SettingsSection::ALL {
                                let on = self.settings_section == s;
                                let r =
                                    ui.add(egui::Button::selectable(on, s.title()).min_size(Vec2::new(nav_w, 28.0)));
                                if s == SettingsSection::About && update_ready {
                                    let c = egui::pos2(r.rect.right() - 10.0, r.rect.center().y);
                                    ui.painter().circle_filled(c, 4.0, theme::orange());
                                }
                                if r.clicked() {
                                    self.settings_section = s;
                                }
                            }
                            let left = ui.available_height() - 26.0;
                            if left > 0.0 {
                                ui.add_space(left);
                            }
                            let back = egui::Button::new(RichText::new(t!("Back to the defaults")).size(11.0).weak());
                            if ui.add(back).clicked() {
                                let favourites = std::mem::take(&mut st.favourites);
                                let collection_names = std::mem::take(&mut st.collection_names);
                                // the computers' choices are not looks: they stay
                                st = crate::settings::Settings {
                                    favourites,
                                    collection_names,
                                    share: st.share,
                                    share_code: st.share_code.clone(),
                                    lend: st.lend,
                                    lend_code: st.lend_code.clone(),
                                    lend_threads: st.lend_threads,
                                    lend_idle: st.lend_idle,
                                    node_libraries: st.node_libraries.clone(),
                                    node_remotes: st.node_remotes.clone(),
                                    shortcuts: st.shortcuts.clone(),
                                    cloud: st.cloud.clone(),
                                    ..Default::default()
                                };
                            }
                        },
                    );
                    ui.separator();
                    // the section chosen
                    let w = (ui.available_width()).max(100.0);
                    ui.allocate_ui_with_layout(Vec2::new(w, full.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(w);
                        ui.label(RichText::new(self.settings_section.title()).strong().size(18.0));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            self.settings_section_body(ui, ctx, &mut st);
                        });
                    });
                });
            });
        terraflux_ops::cache::set_limit(st.cache_gb);
        // (only when changed here: written every frame, it would undo what another thread changed meanwhile)
        if st != before {
            crate::settings::update(|s| *s = st);
        }
        self.settings_open = open;
    }

    /// The controls of the settings' section chosen.
    fn settings_section_body(&mut self, ui: &mut Ui, ctx: &egui::Context, st: &mut crate::settings::Settings) {
        match self.settings_section {
            SettingsSection::Appearance => {
                settings_group(ui, "Theme", |ui| {
                    let shown = |name: &str| {
                        if name == theme::DEFAULT { format!("{name} (default)") } else { name.to_string() }
                    };
                    egui::ComboBox::from_id_salt("theme").selected_text(shown(&st.theme)).width(180.0).show_ui(
                        ui,
                        |ui| {
                            for (modern, title) in [(true, "Modern"), (false, "Classic")] {
                                ui.label(egui::RichText::new(title).small().color(theme::weak()));
                                for t in theme::THEMES.iter().filter(|t| t.modern == modern) {
                                    ui.horizontal(|ui| {
                                        for c in [t.panel, t.canvas, t.accent] {
                                            let (r, _) =
                                                ui.allocate_exact_size(Vec2::new(10.0, 14.0), egui::Sense::hover());
                                            ui.painter().rect_filled(r, 1.0, c);
                                        }
                                        ui.selectable_value(&mut st.theme, t.name.to_string(), shown(t.name));
                                    });
                                }
                            }
                        },
                    );
                });
                settings_group(ui, "Text size", |ui| {
                    ui.add(
                        egui::Slider::new(&mut st.text, 0.8..=1.6)
                            .step_by(0.05)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
                    );
                });
                settings_group(ui, "Interface zoom", |ui| {
                    ui.add(
                        egui::Slider::new(&mut st.zoom, 0.75..=2.0)
                            .step_by(0.05)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0)),
                    );
                });
            }
            SettingsSection::ModelBuilder => {
                settings_group(ui, "Model", |ui| {
                    ui.add(theme::toggle(&mut st.node_colours, "the nodes of data in the colour of their type"))
                        .on_hover_text(
                            t!("the model's inputs and the nodes that read, write, stack or plot, with a header in the \
                             colour of what they give (a map blue, vectors pink...), as their connections"),
                        );
                    ui.add(theme::toggle(&mut st.minimap, "a minimap of a large model on the canvas")).on_hover_text(
                        t!("a small map in the canvas's corner when the model does not fit the view: click or drag \
                         on it to move the view"),
                    );
                    ui.add(theme::toggle(&mut st.wires_around, "wires go around the boxes")).on_hover_text(
                        t!("a wire that would cross another node's box is bent above or below it (a wire with \
                         points of your own is left as you drew it)"),
                    );
                    ui.add(theme::toggle(&mut st.node_settings, "a node's main settings on its box")).on_hover_text(
                        t!("the settings a node needs, those given and its essential ones in rows under its ports, \
                         the others counted in a row that unfolds them (off: the boxes show ports only)"),
                    );
                    ui.add(theme::toggle(&mut st.node_thumbs, "thumbnails of results in the nodes")).on_hover_text(
                        t!("a small picture of what a node gives (a map, a stack, a series, objects) in its box, \
                         coloured as the Viewer shows it, once the node has run (off: the boxes show no pictures)"),
                    );
                    ui.add(theme::toggle(&mut st.start_page, "a start page on the canvas of an empty model")).on_hover_text(
                        t!("the ways into a first model (your data, a template, a model of before) and into the \
                         documentation, over the canvas while the model has no node (off: the bare canvas)"),
                    );
                    ui.add(theme::toggle(&mut st.node_pane_opens, "open the Node pane by itself")).on_hover_text(
                        t!("the Node tab beside the model with its first node (off: a node's settings open in a \
                         panel beside its box, from its gear or a click on a setting the box does not edit; the \
                         tab stays in the panes' menu)"),
                    );
                    ui.add(theme::toggle(&mut st.operators_drawer, "the operators in a drawer at the left edge"))
                        .on_hover_text(
                            t!("a tab OPERATORS beside FILES at the window's left edge, the pointer over it brings \
                             them out (off: the operators are behind \"/\", the commands and the Operators menu)"),
                        );
                });
                settings_group(ui, "When Terraflux starts", |ui| {
                    ui.add(theme::toggle(&mut st.reopen_last, "reopen the models open last")).on_hover_text(
                        t!("when Terraflux starts without a model given: the models that were open, each with its view \
                         (where the canvas looked, the node selected, what the Viewer showed); a model opened gets its view \
                         back either way"),
                    );
                });
            }
            SettingsSection::Runs => {
                settings_group(ui, "While a model runs", |ui| {
                    ui.add(theme::toggle(&mut st.keep_awake, "keep the computer awake while a model runs"))
                        .on_hover_text(
                            t!("while a model runs, Many runs goes on or this computer works for another's batch, the \
                             computer does not go to sleep (the screen may still go dark)"),
                        );
                    if let Some(e) = self.awake.as_ref().and_then(|a| a.failed.as_ref()) {
                        ui.label(RichText::new(e).color(ui.visuals().warn_fg_color).size(11.0));
                    }
                });
                settings_group(ui, "Outputs", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t!("keep a copy of each run's outputs up to")).on_hover_text(KEEP_HOVER);
                        ui.add(
                            egui::DragValue::new(&mut st.keep_outputs_mb).range(0..=100_000).speed(1.0).suffix(" MB"),
                        )
                        .on_hover_text(KEEP_HOVER);
                        ui.label(t!("(all copies up to"));
                        ui.add_enabled(
                            st.keep_outputs_mb > 0,
                            egui::DragValue::new(&mut st.keep_outputs_total_mb)
                                .range(1..=1_000_000)
                                .speed(10.0)
                                .suffix(" MB"),
                        )
                        .on_hover_text(KEEP_HOVER);
                        ui.label(")");
                    });
                });
                settings_group(ui, "When a run ends", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(theme::toggle(&mut st.notify_runs, "tell when a run of more than")).on_hover_text(
                            t!("when a run you asked for, or a batch of Many runs, ends while Terraflux is not in \
                             front: a notification of the system, and the window's button in the taskbar lit"),
                        );
                        ui.add_enabled(
                            st.notify_runs,
                            egui::DragValue::new(&mut st.notify_after).range(0.0..=3600.0).speed(1.0).suffix(" s"),
                        );
                        ui.label(t!("ends"));
                    });
                });
                settings_group(ui, "Python", |ui| {
                    ui.add(theme::toggle(
                        &mut st.python_beside,
                        "write the model's Python script beside it, <model>.py, on each save and run",
                    ))
                    .on_hover_text(
                        t!("the same script as the menu's \"Python script...\", rewritten beside the \
                         model's file each time the model is saved and each time a run you asked for starts"),
                    );
                });
            }
            SettingsSection::Performance => {
                settings_group(ui, "Threads", |ui| {
                    let most = terraflux_ops::threads::most();
                    let mut n = st.threads.unwrap_or(most).clamp(1, most);
                    let mut auto = st.threads.is_none();
                    let cores = terraflux_ops::threads::cores();
                    let text = format!("{most} of the {cores} cores (a quarter left free)");
                    ui.add(theme::toggle(&mut auto, &text));
                    ui.add_enabled_ui(!auto, |ui| {
                        ui.add(egui::Slider::new(&mut n, 1..=most));
                    });
                    st.threads = if auto { None } else { Some(n) };
                    settings_note(
                        ui,
                        &format!(
                            "the threads the functions use; from the next start (now {})",
                            terraflux_ops::threads::ensure()
                        ),
                    );
                });
                settings_group(ui, "Cache", |ui| {
                    let mut gb = st.cache_gb.unwrap_or(terraflux_ops::cache::DEFAULT_GB);
                    ui.add(egui::Slider::new(&mut gb, 1.0..=200.0).logarithmic(true).suffix(" GB").max_decimals(0));
                    st.cache_gb = (gb != terraflux_ops::cache::DEFAULT_GB).then_some(gb);
                    let dirs = terraflux_ops::cache::emptied();
                    if self.cache_used.is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(3)) {
                        let used = dirs.iter().map(|d| terraflux_ops::cache::size(d)).sum();
                        self.cache_used = Some((Instant::now(), used));
                    }
                    let used = self.cache_used.map_or(0, |(_, b)| b);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t!("{e9} GB used", e9 = format!("{:.2}", used as f64 / 1e9))).size(11.0));
                        if ui.add_enabled(used > 0, egui::Button::new(t!("Empty"))).clicked() {
                            for d in &dirs {
                                terraflux_ops::cache::clear(d);
                            }
                            self.cache_used = None;
                        }
                    })
                    .response
                    .on_hover_text(terraflux_ops::cache::root().display().to_string());
                    settings_note(
                        ui,
                        "the rasters made without a file (reprojected, clipped...) and the data downloaded: kept \
                         to be used again, the least recently used removed beyond this size",
                    );
                });
            }
            SettingsSection::Cloud => {
                settings_group(ui, "Keys", |ui| {
                    crate::settings::cloud_panel(ui, &mut st.cloud);
                    settings_note(
                        ui,
                        "the keys for s3://, gs:// and /vsiaz/ data, secrets in the system's store of credentials (never in a model); \
                         the command line and the workers use the environment's variables",
                    );
                });
            }
            SettingsSection::Libraries => {
                settings_group(ui, "Shared libraries", |ui| {
                    ui.label(RichText::new(crate::my_nodes::dir().display().to_string()).size(11.0))
                        .on_hover_text(t!("your own library: the nodes you save"));
                    let mut gone = None;
                    for (k, d) in st.node_libraries.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button("x").on_hover_text(t!("no longer used here (its folder stays)")).clicked() {
                                gone = Some(k);
                            }
                            let missing = if d.is_dir() { "" } else { " (not found)" };
                            ui.label(RichText::new(format!("{}{missing}", d.display())).size(11.0));
                        });
                    }
                    if let Some(k) = gone {
                        st.node_libraries.remove(k);
                        crate::my_nodes::changed();
                    }
                    if ui.button(t!("Add a shared library...")).clicked()
                        && let Some(d) = rfd::FileDialog::new().pick_folder()
                        && !st.node_libraries.contains(&d)
                    {
                        st.node_libraries.push(d);
                        crate::my_nodes::changed();
                    }
                    settings_note(
                        ui,
                        "folders of nodes shared with others (a group's folder on a shared drive, a repository \
                         cloned): their nodes offered beside yours, and saved in them when chosen; a folder's \
                         library.toml may name its writers (writers = [\"ana\", \"bruno\"]), the only ones \
                         who save in it",
                    );
                });
                // the remote ones: pulled, only read
                settings_group(ui, "Remote libraries", |ui| {
                    let mut gone = None;
                    for (k, url) in st.node_remotes.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("x").on_hover_text(t!("no longer used here (its copy stays)")).clicked() {
                                gone = Some(k);
                            }
                            ui.label(RichText::new(url).size(11.0));
                            use crate::node_remotes::Pulled;
                            match crate::node_remotes::state(url) {
                                Some(Pulled::Pulling) => {
                                    ui.spinner();
                                }
                                Some(Pulled::Done(Ok(what))) => {
                                    ui.label(RichText::new(what).size(10.5).weak());
                                }
                                Some(Pulled::Done(Err(e))) => {
                                    ui.label(
                                        RichText::new(t!("not fetched")).size(10.5).color(ui.visuals().error_fg_color),
                                    )
                                    .on_hover_text(e);
                                }
                                None => {}
                            }
                            if ui.small_button(t!("Update")).on_hover_text(t!("fetch its nodes again")).clicked() {
                                let c = ui.ctx().clone();
                                crate::node_remotes::pull_later(url, move || c.request_repaint());
                            }
                        });
                    }
                    if let Some(k) = gone {
                        st.node_remotes.remove(k);
                        crate::my_nodes::changed();
                    }
                    ui.horizontal_wrapped(|ui| {
                        let id = egui::Id::new("remote node library");
                        let mut url = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_default();
                        ui.add(
                            egui::TextEdit::singleline(&mut url)
                                .hint_text(t!("https://github.com/lab/nodes, or a folder on the web"))
                                .desired_width(300.0),
                        );
                        let url_given = url.trim().to_string();
                        if ui.add_enabled(!url_given.is_empty(), egui::Button::new(t!("Add a remote library"))).clicked() {
                            if !st.node_remotes.contains(&url_given) {
                                st.node_remotes.push(url_given.clone());
                                let c = ui.ctx().clone();
                                crate::node_remotes::pull_later(&url_given, move || c.request_repaint());
                            }
                            url.clear();
                        }
                        ui.data_mut(|d| d.insert_temp(id, url));
                    });
                    settings_note(
                        ui,
                        "a git repository (cloned and pulled when Terraflux starts; git installed) or a folder \
                         on the web (its index.txt, which Terraflux writes in each library it saves in): its \
                         nodes offered beside yours, only read",
                    );
                });
            }
            SettingsSection::Keyboard => {
                crate::keymap::panel(ui, &mut self.keyboard, &mut st.shortcuts);
            }
            SettingsSection::About => {
                use crate::update::{State, show};
                settings_group(ui, "Version", |ui| {
                    ui.label(RichText::new(t!("Terraflux {env}", env = env!("CARGO_PKG_VERSION"))).strong());
                    // which GDAL reads the other formats and does the warping, if any
                    match terraflux_gdal::gdal() {
                        Ok(g) => ui
                            .label(
                                RichText::new(t!("GDAL {version} · {drivers} formats", version = g.version, drivers = g.drivers)).weak().size(11.0),
                            )
                            .on_hover_text(g.library.display().to_string()),
                        Err(e) => ui
                            .label(RichText::new(t!("no GDAL: GeoTIFF only")).color(ui.visuals().warn_fg_color).size(11.0))
                            .on_hover_text(e.to_string()),
                    };
                });
                settings_group(ui, "Updates", |ui| {
                    ui.add(theme::toggle(
                        &mut st.check_updates,
                        "look for a new version when Terraflux starts (once a day)",
                    ))
                    .on_hover_text(t!("asks GitHub which Terraflux is the latest; nothing else is sent"));
                    ui.horizontal_wrapped(|ui| {
                        let state = self.updater.state();
                        let busy = matches!(state, State::Checking | State::Downloading(..) | State::Ready(..));
                        if ui.add_enabled(!busy, egui::Button::new(t!("Check now"))).clicked() {
                            self.update_told = true;
                            let c = ctx.clone();
                            self.updater.check(move || c.request_repaint());
                        }
                        match state {
                            State::Idle => {}
                            State::Checking => {
                                ui.spinner();
                            }
                            State::UpToDate => {
                                ui.label(RichText::new(t!("this is the latest")).weak());
                            }
                            State::Available(r) => {
                                let b = egui::Button::new(
                                    RichText::new(t!("Update to {version}...", version = show(r.version)))
                                        .color(theme::on_orange())
                                        .strong(),
                                )
                                .fill(theme::orange());
                                if ui.add(b).clicked() {
                                    self.update_asked = Some(r);
                                }
                            }
                            State::Downloading(..) => {
                                ui.label(RichText::new(t!("downloading...")).weak());
                            }
                            State::Ready(..) => {
                                ui.label(RichText::new(t!("installing...")).weak());
                            }
                            State::Failed(e) => {
                                ui.label(RichText::new(e).color(ui.visuals().warn_fg_color).size(11.0));
                            }
                        }
                    });
                });
            }
        }
    }

    /// The panes with a drawer now: the files' while closed, the operators' while closed and the settings ask for
    /// it, the preparation's while closed and the model has data.
    fn closed_drawers(&self) -> Vec<Pane> {
        let prepare = self.prepare_due || self.has_data();
        let operators = crate::settings::operators_drawer();
        [Pane::Operators, Pane::Files, Pane::Prepare]
            .into_iter()
            .filter(|p| {
                !self.is_open(*p) && (*p != Pane::Prepare || prepare) && (*p != Pane::Operators || operators)
            })
            .collect()
    }

    /// The strip at the window's left edge while the operators' or the files' pane is closed: a tab each, its name
    /// written along it; the pointer over a tab brings its drawer out, a click opens its pane. Where it is, and
    /// where its tabs are.
    fn drawers_strip(&mut self, ui: &mut Ui) -> (egui::Rect, Vec<(Pane, egui::Rect)>) {
        let open = self.drawer;
        let closed = self.closed_drawers();
        let (rect, tabs, clicked) = egui::Panel::left("drawers strip")
            .exact_size(20.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(theme::bar()))
            .show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
                let mut tabs = Vec::new();
                let mut clicked = None;
                let mut top = rect.min.y + 6.0;
                for pane in closed {
                    let (word, long, hint) = match pane {
                        Pane::Operators => (
                            "OPERATORS  ›",
                            112.0,
                            format!(
                                "The operators: here to see them, a click keeps their pane open (also \"/\", {} and \
                                 the Operators menu)",
                                crate::keymap::text("commands")
                            ),
                        ),
                        Pane::Prepare => (
                            "PREPARE  ›",
                            84.0,
                            "Put the data on the model's grid: here to see it, a click keeps its pane open".to_string(),
                        ),
                        _ => (
                            "FILES  ›",
                            72.0,
                            "The computer's folders: here to see them and drag data to the model, a click keeps their \
                             pane open"
                                .to_string(),
                        ),
                    };
                    let tab = egui::Rect::from_min_size(egui::pos2(rect.min.x + 2.0, top), Vec2::new(16.0, long));
                    top += long + 8.0;
                    let resp = ui.interact(tab, ui.id().with(("drawer tab", pane)), egui::Sense::click());
                    let hot = open == Some(pane) || resp.hovered();
                    let v = ui.visuals();
                    let (fill, text) = if hot {
                        (v.widgets.hovered.bg_fill, v.strong_text_color())
                    } else {
                        (v.widgets.inactive.weak_bg_fill, v.text_color())
                    };
                    ui.painter().rect_filled(tab, crate::theme::rounded(3.0), fill);
                    // the word along it, bottom to top
                    let galley = ui.painter().layout_no_wrap(word.to_string(), egui::FontId::proportional(10.5), text);
                    let at = egui::pos2(tab.center().x - galley.size().y / 2.0, tab.center().y + galley.size().x / 2.0);
                    ui.painter()
                        .add(egui::epaint::TextShape::new(at, galley, text).with_angle(-std::f32::consts::FRAC_PI_2));
                    if resp.on_hover_text(hint).clicked() {
                        clicked = Some(pane);
                    }
                    tabs.push((pane, tab));
                }
                (rect, tabs, clicked)
            })
            .inner;
        if let Some(p) = clicked {
            self.drawer = None;
            self.focus(p);
        }
        (rect, tabs)
    }

    /// The drawer of the operators or of the files, while their pane is closed: out over the panes while the
    /// pointer is over its tab of the strip at the window's left edge (the operators' along the rest of the edge)
    /// or over the drawer, in again when the pointer leaves it (not while something is dragged out of it).
    fn drawer(&mut self, ctx: &egui::Context, area: egui::Rect, strip: Option<(egui::Rect, Vec<(Pane, egui::Rect)>)>) {
        const WIDTH: f32 = 300.0;
        if self.drawer.is_some_and(|p| self.is_open(p)) {
            self.drawer = None;
        }
        let Some(s) = &mut self.session else { return };
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let dragging = ctx.dragged_id().is_some();
        if let Some(p) = pointer {
            // (up to the strip's right side: the window's edge too)
            let edge = strip.as_ref().map_or(area.left() + 3.0, |(r, _)| r.right());
            let at_edge = p.x <= edge && area.y_range().contains(p.y);
            let tabs = strip.as_ref().map(|(_, t)| t.as_slice()).unwrap_or(&[]);
            // over a tab: its drawer; elsewhere along the edge: the operators', when theirs is closed
            let under = tabs
                .iter()
                .find(|(_, r)| r.y_range().contains(p.y))
                .map(|(pane, _)| *pane)
                .or_else(|| tabs.iter().any(|(pane, _)| *pane == Pane::Operators).then_some(Pane::Operators));
            if !dragging && at_edge && under.is_some() && under != self.drawer {
                self.drawer = under;
            } else if self.drawer.is_some()
                && !dragging
                && (p.x > area.left() + WIDTH + 24.0 || !area.y_range().contains(p.y))
                && !ctx.any_popup_open()
            {
                self.drawer = None;
            }
        }
        let Some(pane) = self.drawer else { return };
        let before = s.revision;
        let mut open = None;
        egui::Area::new(egui::Id::new(("drawer", pane))).fixed_pos(area.min).order(egui::Order::Foreground).show(
            ctx,
            |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .shadow(ui.visuals().popup_shadow)
                    .stroke(ui.visuals().window_stroke)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        ui.set_height(area.height());
                        if pane == Pane::Operators {
                            crate::builder::operators_pane(ui, s, &self.registry, &self.library);
                        } else if pane == Pane::Prepare {
                            crate::prepare_view::pane(ui, s, &self.registry);
                        } else if let Some(crate::files_view::Asked::Open(p)) =
                            crate::files_view::pane(ui, &mut self.files, s, &self.registry)
                        {
                            open = Some(p);
                        }
                    });
            },
        );
        // an operator added: the drawer goes in
        if pane == Pane::Operators && s.revision != before {
            self.drawer = None;
        }
        if let Some(p) = open {
            self.drawer = None;
            self.open(&p);
        }
    }

    /// The bar at the bottom: the cell under the pointer, else what the keys and the mouse do in the pane in
    /// focus; at the right, the warnings and what was just done.
    /// (Whether the problems are asked for.)
    fn status(&self, ui: &mut Ui, focused: Option<Pane>) -> bool {
        let mut problems = false;
        ui.horizontal(|ui| {
            let weak = ui.visuals().weak_text_color();
            let batch = match (&self.batch.running, &self.batch.interrupted) {
                (Some(_), _) => Some("a batch runs (Many runs)"),
                (None, Some(r)) if !r.elsewhere() => Some("a batch stopped before its end (Many runs)"),
                _ => None,
            };
            // the right side first, what is at the left in the room left (cut short when it does not fit)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(s) = &self.session {
                    if let Some(b) = batch {
                        ui.label(RichText::new(b).strong());
                        ui.separator();
                    }
                    // a check run's results on show
                    if let Some(c) = &s.check {
                        crate::runs_view::check_mark(ui, c);
                        ui.separator();
                    }
                    // a word of what was done (a file saved), for a while
                    if let Some((text, at)) = &s.notice
                        && at.elapsed() < Duration::from_secs(8)
                    {
                        ui.label(RichText::new(text).strong());
                        ui.separator();
                    }
                    // the problems, a click away
                    let (errors, warnings) = crate::problems_view::counts(s);
                    if errors + warnings > 0 {
                        let (text, colour) = if s.error.is_some() {
                            ("the run failed: why?".to_string(), ui.visuals().error_fg_color)
                        } else if errors > 0 {
                            (format!("{errors} problems, {warnings} warnings"), ui.visuals().error_fg_color)
                        } else {
                            (format!("{warnings} warnings"), ui.visuals().warn_fg_color)
                        };
                        if ui
                            .add(egui::Button::new(RichText::new(text).color(colour)).frame(false))
                            .on_hover_text(t!("the Problems pane: each explained, a click away from its node"))
                            .clicked()
                        {
                            problems = true;
                        }
                    }
                    // the model's health: how its checks fared in the last run
                    let checks = crate::checks::of(s);
                    if let (Some(h), Some(w)) = (crate::checks::health(&checks), crate::checks::worst(&checks)) {
                        ui.separator();
                        ui.label(RichText::new(format!("{} {h}", w.symbol())).color(w.colour(ui.visuals())))
                            .on_hover_text(crate::document_view::check_list(&checks));
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| match &self.hover {
                    Some(h) => {
                        let value = if h.value.is_nan() {
                            "no value".to_string()
                        } else {
                            format!("value {}", terraflux_ops::value::class_label(h.value))
                        };
                        ui.label(RichText::new(value).strong());
                        let at = format!("row {}  column {}   x {:.2}  y {:.2}", h.row, h.col, h.x, h.y);
                        ui.add(egui::Label::new(RichText::new(at).monospace().color(weak)).truncate());
                    }
                    None if self.session.is_some() => {
                        ui.add(egui::Label::new(RichText::new(hints(focused)).color(weak)).truncate());
                    }
                    None => {}
                });
            });
        });
        problems
    }

    fn map_tab(&mut self, ui: &mut Ui) {
        let Some(s) = &mut self.session else { return };
        if s.loading() {
            ui.centered_and_justified(|ui| {
                ui.horizontal_centered(|ui| {
                    ui.spinner();
                    ui.label(t!("Reading the data..."));
                });
            });
            return;
        }
        if s.maps.is_empty() && s.layers.is_empty() {
            let text = match &s.load_error {
                Some(e) => format!("The model's inputs could not be read: {e}"),
                None => "A model's maps show here: those of its inputs, and those of a loop (control.repeat) step by step as it runs."
                    .to_string(),
            };
            ui.label(RichText::new(text).color(ui.visuals().weak_text_color()));
            return;
        }
        if s.layer.is_none() && s.maps.is_empty() {
            s.layer = Some(0);
        }
        // the keyboard and the player go through the maps of the layer
        let n = s.frames();
        if n > 1 {
            // (no step while a text is written, or while the Layers take the arrows to move and fold)
            let typing = ui.ctx().memory(|m| m.focused().is_some()) || crate::builder::takes_arrows(ui.ctx());
            let (back, next) =
                ui.input(|i| (crate::keymap::peek(i, "viewer_step_back"), crate::keymap::peek(i, "viewer_step_next")));
            if !typing && back {
                s.set_frame(s.frame().saturating_sub(1));
            }
            if !typing && next {
                s.set_frame((s.frame() + 1).min(n - 1));
            }
            if s.playing {
                let period =
                    Duration::from_millis(u64::from(s.animations.delay(if s.layer.is_none() { 200 } else { 600 })));
                if s.tick.elapsed() >= period {
                    s.tick = Instant::now();
                    s.set_frame((s.frame() + 1) % n);
                }
                ui.ctx().request_repaint_after(period);
            }
        } else {
            s.playing = false;
        }
        let current = s.current();
        egui::Panel::left("map_side").resizable(true).default_size(270.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                theme::section(ui, t!("Layers"));
                if !s.maps.is_empty() {
                    let note =
                        if s.maps.len() == 1 { "the start".to_string() } else { format!("{} steps", s.maps.len() - 1) };
                    if row(ui, s.layer.is_none(), "Simulation", &note).clicked() {
                        s.layer = None;
                        s.playing = false;
                    }
                }
                for i in 0..s.layers.len() {
                    let l = &s.layers[i];
                    let note = if l.stack { format!("stack of {}", l.bands.len()) } else { "map".to_string() };
                    if row(ui, s.layer == Some(i), &l.name, &note).clicked() {
                        s.layer = Some(i);
                        s.playing = false;
                    }
                }
                let n = s.frames();
                if n > 1 {
                    ui.add_space(6.0);
                    theme::section(ui, if s.layer.is_none() { "Step" } else { "Map of the stack" });
                    let mut k = s.frame();
                    ui.horizontal(|ui| {
                        if ui.button("<").on_hover_text(t!("previous (left)")).clicked() {
                            k = k.saturating_sub(1);
                        }
                        let play = if s.playing { "Pause" } else { "Play" };
                        if ui.add(egui::Button::selectable(s.playing, play)).clicked() {
                            s.playing = !s.playing;
                            s.tick = Instant::now();
                        }
                        if ui.button(">").on_hover_text(t!("next (right)")).clicked() {
                            k = (k + 1).min(n - 1);
                        }
                    });
                    ui.spacing_mut().slider_width = ui.available_width() - 8.0;
                    ui.add(egui::Slider::new(&mut k, 0..=n - 1).show_value(false));
                    if k != s.frame() {
                        s.set_frame(k);
                    }
                    match s.layer {
                        None => {
                            ui.label(if s.frame() == 0 {
                                "the map the simulation starts from".to_string()
                            } else {
                                format!("after step {} of {}", s.frame(), s.maps.len() - 1)
                            });
                            ui.checkbox(&mut s.follow, t!("follow the run"));
                        }
                        Some(i) => {
                            let l = &s.layers[i];
                            ui.label(t!("{shown}  ({shown2} of {n})", shown = l.bands[l.shown].0, shown2 = l.shown + 1, n = l.bands.len()));
                        }
                    }
                    // the steps, or the maps of the stack, as an animation
                    let name = match s.layer {
                        None => "simulation".to_string(),
                        Some(i) => s.layers[i].name.trim_start_matches('$').to_string(),
                    };
                    let coloring = current.as_ref().map(|c| c.1.coloring.clone());
                    let delay = if s.layer.is_none() { 200 } else { 600 };
                    s.animations.speed(ui, delay);
                    let (maps, layers, layer) = (&s.maps, &s.layers, s.layer);
                    s.animations.button(ui, &name, delay, || {
                        let frames: Vec<(String, Map, Coloring)> = match layer {
                            // every step in the simulation's colours
                            None => {
                                let (last, coloring) =
                                    (maps.len() - 1, coloring.unwrap_or(Coloring::Classes(Vec::new())));
                                let caption =
                                    |k: usize| if k == 0 { "the start".into() } else { format!("step {k} of {last}") };
                                maps.iter()
                                    .enumerate()
                                    .map(|(k, m)| (caption(k), m.clone(), coloring.clone()))
                                    .collect()
                            }
                            // each map of the stack in its own colours, as shown
                            Some(i) => layers[i]
                                .bands
                                .iter()
                                .map(|(b, m, look)| (b.clone(), m.clone(), look.coloring.clone()))
                                .collect(),
                        };
                        move || {
                            frames
                                .into_iter()
                                .map(|(caption, m, coloring)| crate::animation::Frame {
                                    source: (&m).into(),
                                    coloring,
                                    caption,
                                    rasters: Vec::new(),
                                })
                                .collect()
                        }
                    });
                }
                // every map of a stack at once, a click shows one
                if let Some(i) = s.layer
                    && s.layers[i].stack
                {
                    ui.add_space(6.0);
                    let cols = 2;
                    let w = (ui.available_width() - 8.0 - (cols - 1) as f32 * 6.0) / cols as f32;
                    let mut pick = None;
                    egui::Grid::new("thumbs").spacing([6.0, 6.0]).show(ui, |ui| {
                        for (b, (name, m, look)) in s.layers[i].bands.iter().enumerate() {
                            let (id, size) = s.thumbs.get(ui.ctx(), m, &look.coloring);
                            let size = size * (w / size.x);
                            let shown = b == s.layers[i].shown;
                            ui.vertical(|ui| {
                                let r = ui.add(egui::Image::new((id, size)).sense(egui::Sense::click()));
                                let stroke = if shown {
                                    egui::Stroke::new(2.0, theme::accent())
                                } else {
                                    egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)
                                };
                                ui.painter().rect_stroke(r.rect, 0.0, stroke, egui::StrokeKind::Outside);
                                let text = RichText::new(name).size(11.0);
                                ui.label(if shown { text.color(theme::accent()) } else { text });
                                if r.clicked() {
                                    pick = Some(b);
                                }
                                r.on_hover_text(name);
                            });
                            if (b + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
                    if let Some(b) = pick {
                        s.layers[i].shown = b;
                        s.playing = false;
                    }
                }
                if let Some((_, look, _)) = &current {
                    ui.add_space(6.0);
                    theme::section(ui, t!("Legend"));
                    legend(ui, &look.coloring, &look.counts, &|v| terraflux_ops::value::class_label(v));
                }
                if !s.warnings.is_empty() {
                    ui.add_space(6.0);
                    theme::section(ui, &format!("{} warnings", s.warnings.len()));
                    egui::ScrollArea::vertical().id_salt("warnings").max_height(160.0).show(ui, |ui| {
                        for w in &s.warnings {
                            ui.small(w);
                        }
                    });
                }
                if let Some(e) = &s.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::well())).show(ui, |ui| {
            if let Some((map, look, name)) = &current {
                self.hover = s.view.show(ui, &crate::map_view::Source::from(map), &look.coloring);
                // what is shown, in the corner
                let at = ui.max_rect().left_top() + Vec2::new(10.0, 8.0);
                let galley =
                    ui.painter().layout_no_wrap(name.clone(), egui::FontId::proportional(13.0), Color32::WHITE);
                let back = egui::Rect::from_min_size(at, galley.size()).expand2(Vec2::new(6.0, 3.0));
                ui.painter().rect_filled(back, 2.0, Color32::from_black_alpha(150));
                ui.painter().galley(at, galley, Color32::WHITE);
            }
        });
    }

    fn charts_tab(&mut self, ui: &mut Ui) {
        let Some(s) = &self.session else { return };
        let areas = s.areas();
        if areas.len() < 2 {
            ui.label(t!("Run the model to see the area of each class along the steps."));
            return;
        }
        let mut classes: Vec<f64> = areas.iter().flat_map(|a| a.iter().map(|(c, _)| *c)).collect();
        classes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        classes.dedup();
        let colour = |c: f64| match &s.coloring {
            Some(Coloring::Classes(v)) => v.iter().find(|(k, _)| *k == c).map_or(Color32::GRAY, |(_, x)| *x),
            _ => Color32::GRAY,
        };
        crate::theme::plot(Plot::new("areas"))
            .legend(Legend::default())
            .x_axis_label("step")
            .y_axis_label("cells")
            .show(ui, |p| {
                for &c in &classes {
                    let pts: Vec<[f64; 2]> = areas
                        .iter()
                        .enumerate()
                        .map(|(k, a)| [k as f64, a.iter().find(|(x, _)| *x == c).map_or(0, |(_, n)| *n) as f64])
                        .collect();
                    p.line(
                        Line::new(format!("class {}", terraflux_ops::value::class_label(c)), pts)
                            .color(crate::palette::seen(colour(c)))
                            .width(2.0),
                    );
                }
            });
    }

    fn validation_tab(&mut self, ui: &mut Ui) {
        let Some(s) = &mut self.session else { return };
        ui.label(t!("Compare the last simulated map with an observed one, both from the same start: cell by cell (the figure of merit) and in neighbourhoods of growing size (Dinamica EGO's fuzzy similarity of the changes)."));
        ui.horizontal(|ui| {
            if ui.button(t!("Observed map...")).clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter(t!("GeoTIFF"), &["tif", "tiff"]).pick_file()
            {
                match Raster::read(&p) {
                    Ok(r) => {
                        s.validation.bands = r.band_names();
                        s.validation.band = s.validation.bands.len() - 1;
                        s.validation.observed = Some(p);
                    }
                    Err(e) => s.validation.error = Some(e.to_string()),
                }
            }
            ui.label(s.validation.observed.as_ref().map_or("none".into(), |p| p.display().to_string()));
        });
        if !s.validation.bands.is_empty() {
            let bands = s.validation.bands.clone();
            egui::ComboBox::from_label("band").selected_text(&bands[s.validation.band]).show_ui(ui, |ui| {
                for (i, b) in bands.iter().enumerate() {
                    ui.selectable_value(&mut s.validation.band, i, b);
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(t!("windows"));
            ui.text_edit_singleline(&mut s.validation.windows);
        });
        if ui.add_enabled(s.maps.len() > 1 && s.validation.observed.is_some(), egui::Button::new(t!("Compare"))).clicked() {
            s.validate();
        }
        if let Some(e) = &s.validation.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if let Some(a) = &s.validation.agreement {
            ui.separator();
            egui::Grid::new("agreement").num_columns(2).show(ui, |ui| {
                for (k, v) in [
                    ("same class", format!("{:.2}%", 100.0 * a.overall)),
                    ("figure of merit", format!("{:.4}", a.figure_of_merit)),
                    ("hits (change where it happened, right class)", a.hits.to_string()),
                    ("wrong hits (where it happened, another class)", a.wrong_hits.to_string()),
                    ("misses (change that did not happen)", a.misses.to_string()),
                    ("false alarms (change where none happened)", a.false_alarms.to_string()),
                ] {
                    ui.label(k);
                    ui.label(v);
                    ui.end_row();
                }
            });
        }
        if let Some(t) = &s.validation.similarity {
            ui.separator();
            ui.label(RichText::new(t!("Fuzzy similarity of the changes")).strong());
            egui::Grid::new("similarity").num_columns(4).striped(true).show(ui, |ui| {
                for h in ["window", "simulated", "observed", "minimum"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in &t.rows {
                    ui.label(format!("{}", r[0]));
                    ui.label(format!("{:.4}", r[1]));
                    ui.label(format!("{:.4}", r[2]));
                    ui.label(format!("{:.4}", r[3]));
                    ui.end_row();
                }
            });
        }
    }

    /// The keys of the whole application, in the main window when it has the focus (a window of its own takes
    /// its keys itself): F5 runs the model, ctrl+S saves it, ctrl+O opens a raster or vectors, Tab goes to the
    /// model and to the last map seen, ctrl+W closes the tab in focus.
    fn keys(&mut self, ui: &mut Ui) {
        if !ui.input(|i| i.focused) {
            return;
        }
        // the map seen last: the viewer
        if let Some(p @ Pane::Viewer) = self.focused() {
            self.tab_back = Some(p);
        }
        let keys = Keys::read(ui);
        if keys.tab {
            self.tabbed = true;
            match self.focused() {
                Some(Pane::Model) => {
                    if let Some(back) = self.tab_back
                        && self.is_open(back)
                    {
                        self.focus(back);
                    }
                }
                _ => self.focus(Pane::Model),
            }
        }
        if keys.close
            && let Some(p) = self.focused()
        {
            self.close(p);
        }
        self.app_keys(ui.ctx(), &keys);
    }

    /// What the keys of any window ask of the application: run, save, open data or a model, a new model, the
    /// commands, the shortcuts.
    fn app_keys(&mut self, ctx: &egui::Context, keys: &Keys) {
        if keys.save || keys.save_as {
            self.save(keys.save_as);
        }
        if keys.version {
            self.ask_version();
        }
        if keys.replace
            && let Some(s) = &mut self.session
        {
            s.replace.open = !s.replace.open;
        }
        if keys.new {
            self.ask_new();
        }
        if keys.open_model {
            self.open_dialog();
        }
        if keys.commands {
            self.commands = if self.commands.is_some() { None } else { Some(Default::default()) };
        }
        if keys.shortcuts {
            self.shortcuts_open = !self.shortcuts_open;
        }
        if keys.op_docs
            && let Some(op) = self.session.as_ref().and_then(|s| crate::node_view::doc_op(s, &self.registry))
        {
            crate::docs::open(&crate::docs::page(&crate::docs::op_url(&op)));
        }
        if let Some(s) = &mut self.session
            && keys.open
        {
            crate::builder::open_data(s, &self.registry);
        }
        if keys.run {
            self.run_all(ctx);
        }
    }

    /// The main window's title: the model's name, a dot when it has edits not saved.
    fn window_title(&mut self, ctx: &egui::Context) {
        let title = match &self.session {
            Some(s) => {
                // (how far a run is, seen on the window's button in the taskbar)
                let at = if s.running() { format!("[{:.0}%] ", s.run_progress().0 * 100.0) } else { String::new() };
                let check =
                    s.check.as_ref().map_or(String::new(), |c| format!(" [{}]", crate::runs_view::check_text(c)));
                format!(
                    "{at}{}{}{check} - Terraflux {}",
                    s.title(),
                    if s.dirty { " ●" } else { "" },
                    env!("CARGO_PKG_VERSION")
                )
            }
            None => format!("Terraflux {}", env!("CARGO_PKG_VERSION")),
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Files dragged from the system's file manager to a window: shown while they are over it, a node each that
    /// reads it when they are let go (a folder: its rasters as one stack; a model dropped is opened); over the
    /// Viewer, or several of them, each also a layer of it.
    fn take_dropped(&mut self, ui: &Ui) {
        let (dropped, over): (Vec<PathBuf>, usize) = ui.input(|i| {
            (i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect(), i.raw.hovered_files.len())
        });
        // (only when files are there: the pointer from the system, else the last one the window was told)
        let pointer = if over > 0 || !dropped.is_empty() {
            system_pointer(ui.ctx()).or_else(|| ui.input(|i| i.pointer.latest_pos()))
        } else {
            None
        };
        // (the rectangle is in the window the Viewer is drawn in: not the pointer of another one)
        let here = self.viewer_viewport.is_none_or(|v| v == ui.ctx().viewport_id());
        let on_viewer = here && over_viewer(self.viewer_rect, pointer);
        // one data file over a node that reads that kind of file: it replaces that node's file (what the system
        // tells of a file hovering is its path, when it tells)
        let single = match (dropped.as_slice(), over) {
            ([one], _) => Some(one.clone()),
            ([], 1) => ui.input(|i| i.raw.hovered_files.first().and_then(|f| f.path.clone())),
            _ => None,
        };
        let target = single.filter(|_| here && !on_viewer).and_then(|f| {
            let s = self.session.as_ref().filter(|s| !s.editor.text)?;
            let (id, op) = s.editor.node_at(pointer?)?;
            crate::builder::fits_read(&op, &f).then_some(id)
        });
        self.drop_lit = None;
        if over > 0 {
            // (drawn again and again while they are over the window: it is told of no move of the pointer then)
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("files over")));
            let node = target.as_ref().and_then(|id| Some((id, self.session.as_ref()?.editor.drawn_rect_of(id)?)));
            self.drop_lit = node.map(|(id, _)| id.clone());
            if let Some((id, r)) = node {
                // (the node alone lit, not the window)
                p.rect_filled(r, 4.0, theme::accent().gamma_multiply(0.25));
                p.rect_stroke(r, 4.0, (2.5, theme::accent()), egui::StrokeKind::Outside);
                let text = format!("Drop: the file of {id} (its connections kept)");
                let galley = p.layout_no_wrap(text, egui::FontId::proportional(16.0), Color32::WHITE);
                let at = r.center_top() - egui::vec2(galley.size().x / 2.0, galley.size().y + 12.0);
                let back = egui::Rect::from_min_size(at, galley.size()).expand(4.0);
                p.rect_filled(back, 4.0, Color32::from_black_alpha(200));
                p.galley(at, galley, Color32::WHITE);
            } else {
                let screen = ui.ctx().content_rect();
                let area = if on_viewer { self.viewer_rect.unwrap_or(screen) } else { screen };
                p.rect_filled(area, 0.0, Color32::from_black_alpha(110));
                p.rect_stroke(area.shrink(6.0), 8.0, (2.0, theme::accent()), egui::StrokeKind::Inside);
                let text = match (on_viewer, over) {
                    (false, 1) => "a node that reads it".to_string(),
                    (false, n) => format!("{n} nodes that read them, layers of the Viewer"),
                    (true, 1) => "a layer of the Viewer (a node that reads it)".to_string(),
                    (true, n) => format!("{n} layers of the Viewer (nodes that read them)"),
                };
                p.text(
                    area.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("Drop: {text}"),
                    egui::FontId::proportional(20.0),
                    Color32::WHITE,
                );
            }
        }
        if dropped.is_empty() {
            return;
        }
        // a package: unpacked at once, its model opened
        if let Some(p) = dropped.iter().find(|p| terraflux_exec::pack::is_package(p)) {
            self.pack = Some(crate::pack_view::State::open_package(p, true));
            return;
        }
        let Some(s) = &mut self.session else { return };
        // a file on a node that reads that kind: the node's file changed, nothing added
        if let (Some(id), [file]) = (&target, dropped.as_slice()) {
            crate::builder::change_file(s, &self.registry, id, file);
            ui.ctx().request_repaint();
            return;
        }
        // (several data files, wherever they go: all of them layers of the Viewer, not only the last one shown)
        let data = dropped.iter().filter(|p| !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml"))).count();
        let model = if on_viewer {
            crate::builder::drop_on_viewer(s, &self.registry, &dropped)
        } else if data > 1 {
            // (the Viewer not brought to the front: the pane the files were let go on stays)
            let ask = s.ask_viewer;
            let model = crate::builder::drop_on_viewer(s, &self.registry, &dropped);
            s.ask_viewer = ask;
            model
        } else {
            crate::builder::add_files(s, &self.registry, &dropped)
        };
        match model {
            Some(model) => self.ask_open(&model),
            None => ui.ctx().request_repaint(),
        }
    }

    /// The panes that come when they make sense opened, once, when it comes: the viewer (beside the model, behind
    /// it) with the first data (a raster or vectors read, a model with inputs, a template started; the
    /// preparation of the data only gets its drawer), the node's pane (at the model's left) with the first node, if the settings ask for it.
    fn open_due(&mut self) {
        self.open_due_with(false);
    }

    /// The panes that come when they make sense (`template`: a template started, its data made by its nodes).
    fn open_due_with(&mut self, template: bool) {
        let data = template || self.has_data();
        let nodes = data || self.session.as_ref().is_some_and(|s| !s.source.nodes.is_empty());
        if !self.node_opened && nodes {
            self.node_opened = true;
            // (the node's settings open in a panel on the canvas unless the tab is asked for)
            if crate::settings::node_pane_opens() {
                self.open_behind(Pane::Node);
            }
        }
        // the model's document: a tab behind the model's, the graph in front
        if !self.document_opened && nodes {
            self.document_opened = true;
            self.behind_model(Pane::Document);
        }
        if data {
            self.prepare_due = true;
        }
        if !self.viewer_opened && data {
            self.add_viewer();
        }
    }

    /// The panes that come when they make sense to come again (a model opened, a template, the layout reset).
    fn panes_due_again(&mut self) {
        self.viewer_opened = false;
        self.node_opened = false;
        self.document_opened = false;
        self.prepare_due = false;
    }

    /// A pane opened where it goes (if it is not open), the focus left where it was.
    fn open_behind(&mut self, pane: Pane) {
        if self.is_open(pane) {
            return;
        }
        let before = self.focused();
        self.focus(pane);
        match before.filter(|p| *p != pane) {
            Some(b) => self.focus(b),
            // (no focus before: the model's leaf, its tab in front as it was)
            None => {
                if let Some(d) = &mut self.dock
                    && let Some(p) = d.find_tab(&Pane::Model)
                {
                    d.set_focused_node_and_surface(p.node_path());
                }
            }
        }
    }

    /// Whether the model reads data: inputs, or nodes that read rasters or vectors.
    fn has_data(&self) -> bool {
        self.session.as_ref().is_some_and(|s| {
            !s.source.inputs.is_empty() || s.source.nodes.iter().any(|n| n.op == "raster.read" || n.op == "vector.read")
        })
    }

    /// The viewer's tab opened beside the model's (if it is not open), behind it: the graph stays in front, and the
    /// focus where it was.
    fn add_viewer(&mut self) {
        self.viewer_opened = true;
        self.behind_model(Pane::Viewer);
    }

    /// A pane's tab opened beside the model's (if it is not open), behind it: the graph stays in front, and the
    /// focus where it was.
    fn behind_model(&mut self, pane: Pane) {
        if self.is_open(pane) {
            return;
        }
        let before = self.focused();
        self.focus(pane);
        self.focus(Pane::Model);
        if let Some(b) = before.filter(|p| *p != pane && *p != Pane::Model) {
            self.focus(b);
        }
    }

    /// One frame of the application.
    pub fn frame(&mut self, ui: &mut Ui) {
        // (the computers helping now: a run started from anywhere in this frame sends its tiles to them)
        if let Some(s) = &mut self.session {
            s.cluster = self.computers.cluster();
        }
        self.draw(ui);
        open_links(ui.ctx());
    }

    /// The frame's panes, menus and windows.
    fn draw(&mut self, ui: &mut Ui) {
        if let Some(k) = &mut self.maximize {
            *k += 1;
            if *k >= 3 {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                self.maximize = None;
            }
        }
        // the style of the settings (again when they change)
        // (the theme chosen under the settings' lock: global as it is, a stale read of another frame does not win)
        let styled = self.styled.clone();
        let (st, key) = crate::settings::get_with(|st| {
            let key = (st.theme.clone(), st.text.to_bits(), st.zoom.to_bits());
            if styled.as_ref() != Some(&key) {
                theme::choose(&st.theme);
            }
            crate::lang::set(crate::lang::Language::of(&st.language));
            key
        });
        if self.styled.as_ref() != Some(&key) {
            theme::apply_with(ui.ctx(), st.text);
            ui.ctx().set_zoom_factor(st.zoom.clamp(0.5, 3.0));
            self.styled = Some(key);
        }
        self.closing(ui.ctx());
        if let Some(mut k) = self.recovery.take() {
            k.tick(&mut self.sessions_mut());
            self.recovery = Some(k);
        }
        let behind = self.poll_behind(ui.ctx());
        // the models' views and the models open kept now and then (and when Terraflux closes)
        if self.remembered.elapsed() > Duration::from_secs(60) {
            self.remember();
        }
        if let Some(s) = &mut self.session {
            s.poll();
            crate::watch::follow(s, ui.ctx());
            s.auto_run(ui.ctx());
            if std::mem::take(&mut s.python_due) {
                python_beside(s, &self.registry);
            }
            self.chat.poll(s, &self.registry, ui.ctx());
            crate::review::follow(s);
            if s.running() || s.loading() || s.saving() {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
        // a cell's trace asked for: in its pane; the problems asked for: theirs
        if let Some(a) = self.session.as_mut().and_then(|s| s.trace_asked.take()) {
            self.trace.ask(a);
            self.focus(Pane::Trace);
        }
        if let Some(b) = self.session.as_mut().and_then(|s| s.trace_compare_asked.take()) {
            self.trace.compare_with(b);
            self.focus(Pane::Trace);
        }
        if self.session.as_mut().is_some_and(|s| std::mem::take(&mut s.ask_problems)) {
            self.focus(Pane::Problems);
        }
        if self.session.as_mut().is_some_and(|s| std::mem::take(&mut s.ask_calculator)) {
            self.focus(Pane::Calculator);
        }
        // factors asked for a sensitivity analysis: taken, Many runs to the front
        if let Some(s) = self.session.as_mut()
            && !s.ask_vary.is_empty()
        {
            let asked = std::mem::take(&mut s.ask_vary);
            let knobs = crate::batch_view::knobs(&s.model, &self.registry);
            let mut any = false;
            for (key, range) in asked {
                any |= crate::batch_view::vary(&mut self.batch, &knobs, &key, range);
            }
            if any {
                self.focus(Pane::Batch);
            }
        }
        // a whole analysis set up by the assistant: in the tab, Many runs to the front
        if let Some(s) = self.session.as_mut()
            && let Some((ranges, ask)) = s.ask_sensitivity.take()
        {
            crate::batch_view::set_asked(&mut self.batch, &ranges, &ask);
            self.focus(Pane::Batch);
        }
        // the Viewer's button: out of the dock into a window of its own, or back
        if self.session.as_mut().is_some_and(|s| std::mem::take(&mut s.viewer_toggle)) {
            let out = !self.detached().contains(&Pane::Viewer);
            self.set_viewer_out(out);
        }
        // a node double-clicked whose output was being made: the Viewer once it is there; nothing if it is not
        if let Some(s) = self.session.as_mut()
            && let Some((node, port)) = s.view_when_made.clone()
        {
            if s.value_of(&node, &port).is_some() {
                s.view_when_made = None;
                s.ask_viewer = true;
            } else if !s.running() {
                s.view_when_made = None;
            }
        }
        if self.session.as_mut().is_some_and(|s| std::mem::take(&mut s.ask_viewer)) {
            self.focus(Pane::Viewer);
        }
        // a layer's node shown: the canvas to the front, and the main window when the Viewer is out in its own
        if self.session.as_mut().is_some_and(|s| std::mem::take(&mut s.ask_model)) {
            self.focus(Pane::Model);
            if self.detached().contains(&Pane::Viewer) {
                self.raise = Some(egui::ViewportId::ROOT);
            }
        }
        let out = self.detached().contains(&Pane::Viewer);
        if let Some(s) = &mut self.session {
            s.viewer_out = out;
        }
        self.screen = virtual_screen(ui.ctx());
        self.keep_viewer_geometry(ui.ctx());
        self.open_due();
        // a review begun by another program (or asked for): its pane in front
        if self.session.as_mut().and_then(|s| s.review.as_mut()).is_some_and(|r| std::mem::take(&mut r.show)) {
            self.focus(Pane::Review);
        }
        // a batch goes on whether its pane is shown or not
        self.batch.poll();
        if self.batch.running() || self.batch.making.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        // the end of a long run, or of a batch, told when Terraflux is not in front
        let front = self.session.as_mut().and_then(|s| s.ended.take()).map(|e| {
            let model = self.session.as_ref().map(Session::title).unwrap_or_default();
            (model, e)
        });
        for (model, e) in front.into_iter().chain(behind) {
            if crate::notify::worth_telling(
                st.notify_runs,
                e.quiet,
                e.seconds,
                st.notify_after,
                self.in_front(ui.ctx()),
            ) {
                let (title, body) = crate::notify::run_ended(&model, e.seconds, e.failed.as_deref());
                self.tell(ui.ctx(), title, body);
            }
        }
        match (self.batch.running(), self.batch_began) {
            (true, None) => self.batch_began = Some(Instant::now()),
            (false, Some(t)) => {
                self.batch_began = None;
                let seconds = t.elapsed().as_secs_f64();
                if crate::notify::worth_telling(
                    st.notify_runs,
                    false,
                    seconds,
                    st.notify_after,
                    self.in_front(ui.ctx()),
                ) {
                    let (_, body) = crate::notify::run_ended("Many runs", seconds, None);
                    self.tell(ui.ctx(), "Many runs: the batch ended".into(), body.replace("The run", "The batch"));
                }
            }
            _ => {}
        }
        // the computer kept awake while a model runs, a batch goes on, or it works for another's batch
        if let Some(a) = &mut self.awake {
            let lent = self.computers.lender.as_ref().is_some_and(|l| l.status.lock().is_ok_and(|s| s.task.is_some()));
            let working = self.session.as_ref().is_some_and(Session::running)
                || self.others.iter().any(|p| p.session.running())
                || self.batch.running()
                || lent;
            a.want(working && st.keep_awake);
        }
        // a comparison of the Parameters pane run in Many runs: its runs back there
        self.params.in_batch = self.batch.compare.is_some() && self.batch.running();
        if let Some(c) = self.batch.compared.take() {
            self.params.from_batch = Some(c);
            ui.ctx().request_repaint();
        }
        // the cell under the pointer, from the map that has it this frame
        self.hover = None;
        // (a shortcut being recorded in the settings takes its key before anything else reads it)
        self.keyboard.capture(ui.ctx());
        self.tab_keys(ui);
        self.keys(ui);
        let canvas = self.focused() == Some(Pane::Model);
        let mut show = false;
        if let Some(s) = &mut self.session {
            show = crate::builder::keys(ui, s, &self.registry, canvas);
            // the operators by name, from the keyboard ("/"), over the panes (its keys taken before theirs)
            crate::builder::quick_add(ui.ctx(), s, &self.registry, &self.library);
            crate::find::show(ui.ctx(), s, &self.registry);
        }
        if show {
            self.focus(Pane::Viewer);
        }
        let bar = egui::Frame::new().fill(theme::bar()).inner_margin(Margin::symmetric(8, 5));
        let top = if theme::modern() { bar.inner_margin(Margin::symmetric(10, 7)) } else { bar };
        egui::Panel::top("toolbar").frame(top).show(ui, |ui| self.toolbar(ui));
        // two models or more open: their tabs
        if self.tab_count() >= 2 {
            egui::Panel::top("model tabs")
                .frame(egui::Frame::new().fill(theme::bar()).inner_margin(Margin::symmetric(8, 2)))
                .show(ui, |ui| self.tabs_strip(ui));
        }
        let focused = self.focused();
        let problems = egui::Panel::bottom("status")
            .frame(bar.inner_margin(Margin::symmetric(8, 3)))
            .show(ui, |ui| self.status(ui, focused));
        if problems.inner {
            self.focus(Pane::Problems);
        }
        self.window_title(ui.ctx());
        if let Some(m) = self.message.clone() {
            egui::Panel::top("message")
                .frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::symmetric(8, 4)))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(ui.visuals().error_fg_color, m);
                        if ui.small_button("x").clicked() {
                            self.message = None;
                        }
                    });
                });
        }
        self.recovery_strip(ui);
        self.confirm_window(ui.ctx());
        self.settings_window(ui.ctx());
        self.update_window(ui.ctx());
        if let Some(model) = crate::pack_view::window(ui.ctx(), &mut self.pack) {
            self.ask_open(&model);
        }
        self.install_update(ui.ctx());
        let mut shortcuts = self.shortcuts_open;
        crate::commands::shortcuts_window(ui.ctx(), &mut shortcuts);
        self.shortcuts_open = shortcuts;
        crate::docs::about_window(ui.ctx(), &mut self.about_open);
        self.qgis_plugin.ui(ui.ctx());
        match crate::tutorial_models::window(ui.ctx(), &mut self.tutorial_models) {
            Some(crate::tutorial_models::Act::Start(model)) => self.ask_start(ui.ctx(), *model),
            Some(crate::tutorial_models::Act::Open(path)) => {
                self.ask_open(&path);
            }
            None => {}
        }
        if let Some(crate::my_data_view::Act::Template(k)) = crate::my_data_view::window(
            ui.ctx(),
            &mut self.my_data,
            self.front,
            self.session.as_mut(),
            &self.registry,
        ) {
            self.command(ui.ctx(), crate::commands::Do::Template(k));
        }
        if let Some(s) = &mut self.session {
            crate::methods::window(ui.ctx(), s, &self.registry);
            crate::versions_view::window(ui.ctx(), s);
            crate::clean_view::window(ui.ctx(), s);
            match crate::disk::window(ui.ctx(), &mut s.disk_ask) {
                // (the disk answered: the memory is asked next, when it may not fit either)
                Some(crate::disk::Answer::Anyway) if s.can_run() && s.memory_ok() => {
                    let ctx = ui.ctx().clone();
                    s.start(Box::new(move || ctx.request_repaint()));
                }
                Some(crate::disk::Answer::Clean) => s.open_clean(),
                _ => {}
            }
            // (the memory a run needs is worked out in the background after an edit: the frame asks, no more)
            if s.memory_pending() {
                ui.ctx().request_repaint_after(Duration::from_millis(150));
            }
            if crate::memory::window(ui.ctx(), &mut s.memory_ask) == Some(true) && s.can_run() {
                let ctx = ui.ctx().clone();
                s.start(Box::new(move || ctx.request_repaint()));
            }
            crate::sam_view::window(ui.ctx(), s);
            crate::qgis::window(ui.ctx(), s);
            crate::graph_figure::window(ui.ctx(), s);
            crate::catalog::window(ui.ctx(), s, &self.registry);
            crate::python::window(ui.ctx(), s);
            crate::undo::window(ui.ctx(), s);
            s.follow_files();
            crate::relink::window(ui.ctx(), s);
            crate::replace::window(ui.ctx(), s, &self.registry);
            // (the figure's and the export's dialogs open in the Viewer's window when it has one)
            if !out {
                crate::frame::window(ui.ctx(), s);
                crate::figure::window(ui.ctx(), s);
                crate::export_view::window(ui.ctx(), s);
                crate::remote::window(ui.ctx(), s, &self.registry);
            }
        }
        if self.commands.is_some() {
            let all = self.command_list();
            if let Some(d) = crate::commands::show(ui.ctx(), &mut self.commands, &all) {
                self.command(ui.ctx(), d);
            }
        }
        self.take_dropped(ui);
        // the operators' or the files' pane closed: a strip at the window's left edge says they are there
        let strip = (self.session.is_some() && !self.closed_drawers().is_empty()).then(|| self.drawers_strip(ui));
        let area = ui.available_rect_before_wrap();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::bar())).show(ui, |ui| self.docks(ui));
        self.drawer(ui.ctx(), area, strip);
        // a pane asked for that is in a window of its own: the window to the front
        if let Some(id) = self.raise.take() {
            ui.ctx().send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
            self.raised = (Some(id), self.raised.1 + 1);
        }
        // Tab is ours: no field keeps the focus egui gave it
        if std::mem::take(&mut self.tabbed) {
            ui.ctx().memory_mut(|m| {
                if let Some(f) = m.focused() {
                    m.surrender_focus(f);
                }
            });
        }
        self.keep_layout();
    }

    /// A pane's content.
    fn pane(&mut self, ui: &mut Ui, pane: Pane) {
        let Some(s) = &mut self.session else { return };
        let (r, lib) = (&self.registry, &self.library);
        let mut start = None;
        match pane {
            Pane::Model => {
                crate::builder::model_pane(ui, s, r);
                // (over the empty canvas, drawn only then; what it asks is done once the model is let go of)
                if crate::start_page::wanted(s)
                    && let Some(canvas) = s.editor.canvas()
                {
                    start = crate::start_page::show(ui, canvas);
                } else if let Some(canvas) = s.editor.canvas()
                    && crate::my_data_view::banner(ui, s, r, canvas)
                {
                    start = Some(crate::start_page::Act::Do(crate::commands::Do::MyData));
                }
            }
            Pane::Document => {
                if crate::document_view::pane(ui, s, r) {
                    self.focus(Pane::Parameters);
                }
            }
            Pane::Operators => crate::builder::operators_pane(ui, s, r, lib),
            Pane::Files => {
                if let Some(crate::files_view::Asked::Open(p)) = crate::files_view::pane(ui, &mut self.files, s, r) {
                    self.open(&p);
                }
            }
            Pane::Node => crate::builder::node_pane(ui, s, r),
            Pane::Prepare => crate::prepare_view::pane(ui, s, r),
            Pane::Viewer => {
                self.viewer_rect = Some(ui.max_rect());
                self.viewer_viewport = Some(ui.ctx().viewport_id());
                if let Some(h) = crate::builder::viewer_pane(ui, s, r) {
                    self.hover = Some(h);
                }
            }
            Pane::Simulation => {
                egui::Frame::new().inner_margin(Margin::same(6)).show(ui, |ui| self.map_tab(ui));
            }
            Pane::Areas => {
                egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| self.charts_tab(ui));
            }
            Pane::Validation => {
                egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| self.validation_tab(ui));
            }
            Pane::Batch => crate::batch_view::pane(ui, &mut self.batch, s, r, &mut self.computers),
            Pane::Computers => crate::computers::pane(ui, &mut self.computers),
            Pane::Assistant => {
                if crate::chat::pane(ui, &mut self.chat, s) {
                    self.focus(Pane::Review);
                }
            }
            Pane::Review => crate::review::pane(ui, s, r),
            Pane::Runs => crate::runs_view::pane(ui, &mut self.runs, s, r, self.batch.journaled),
            Pane::Calculator => match crate::calc_view::pane(ui, &mut self.calculator, s) {
                Some(crate::calc_view::Asked::RunTo(id)) => crate::builder::run_to(ui, s, Some(id)),
                Some(crate::calc_view::Asked::Assistant(text)) => {
                    self.chat.send(text, s, ui.ctx());
                    self.focus(Pane::Assistant);
                }
                None => {}
            },
            Pane::Problems => {
                if let Some(crate::problems_view::Asked::Assistant(text)) = crate::problems_view::pane(ui, s, r) {
                    self.chat.send(text, s, ui.ctx());
                    self.focus(Pane::Assistant);
                }
            }
            Pane::Trace => {
                let asked = crate::trace_view::pane(ui, &mut self.trace, s, r);
                if let Some((_, _, k)) = self.trace.kept.first() {
                    self.chat.kept = k.clone();
                }
                match asked {
                    Some(crate::trace_view::Asked::Assistant(text)) => {
                        self.chat.send(text, s, ui.ctx());
                        self.focus(Pane::Assistant);
                    }
                    Some(crate::trace_view::Asked::Viewer) => self.focus(Pane::Viewer),
                    None => {}
                }
            }
            Pane::Parameters => match crate::params_view::pane(ui, &mut self.params, s, r) {
                Some(crate::params_view::Asked::ManyRuns) => {
                    crate::params_view::to_batch(&mut self.batch, &s.source);
                    self.focus(Pane::Batch);
                }
                Some(crate::params_view::Asked::Calibrate) => {
                    crate::params_view::to_calibration(&mut self.batch, &s.source);
                    self.focus(Pane::Batch);
                }
                Some(crate::params_view::Asked::CompareInManyRuns(outputs)) => {
                    let chosen = self.params.chosen.clone();
                    crate::params_view::to_batch_compare(&mut self.batch, &s.source, &chosen, &outputs);
                    match crate::batch_view::start(&mut self.batch, s, r, &mut self.computers, ui.ctx()) {
                        Ok(()) => {
                            self.params.in_batch = true;
                            self.params.error = None;
                        }
                        Err(e) => {
                            self.batch.compare = None;
                            self.params.error = Some(e);
                        }
                    }
                }
                None => {}
            },
        }
        match start {
            Some(crate::start_page::Act::Do(d)) => self.command(&ui.ctx().clone(), d),
            Some(crate::start_page::Act::User(path)) => match Model::load(&path) {
                Ok(m) => self.ask_start(ui.ctx(), m),
                Err(e) => self.message = Some(format!("{}: {e}", path.display())),
            },
            None => {}
        }
    }

    /// Close a pane wherever it is.
    pub fn close(&mut self, pane: Pane) {
        if let Some(d) = &mut self.dock {
            retain_panes(d, |t| *t != pane);
        }
        for w in &mut self.windows {
            retain_panes(&mut w.dock, |t| *t != pane);
        }
        self.windows.retain(|w| w.dock.iter_all_tabs().next().is_some());
    }

    /// The pane whose tab has the focus (of the main window).
    pub fn focused(&mut self) -> Option<Pane> {
        self.dock.as_mut()?.find_active_focused().map(|(_, t)| *t)
    }

    /// Show a pane: its tab brought to the front where it is (and given the focus), or opened in the main window.
    pub fn focus(&mut self, pane: Pane) {
        // (asked for by a pane while the dock is drawn: once it is back)
        if self.in_dock {
            self.deferred.push(pane);
            return;
        }
        let dock = self.dock.get_or_insert_with(default_layout);
        if let Some(path) = dock.find_tab(&pane) {
            let _ = dock.set_active_tab(path);
            dock.set_focused_node_and_surface(path.node_path());
            return;
        }
        for w in &mut self.windows {
            if let Some(path) = w.dock.find_tab(&pane) {
                let _ = w.dock.set_active_tab(path);
                // (its window to the front, from the next frame)
                self.raise = Some(w.id);
                return;
            }
        }
        // the Viewer comes in the window of its own it was left in
        if pane == Pane::Viewer && self.viewer_out {
            self.detach(pane);
            return;
        }
        // beside the pane it goes with: the maps and results by the viewer (else the model), the viewer by the model
        let dock = self.dock.get_or_insert_with(default_layout);
        let near: &[Pane] = match pane {
            Pane::Simulation | Pane::Areas | Pane::Validation | Pane::Batch | Pane::Computers | Pane::Runs => {
                &[Pane::Viewer, Pane::Model]
            }
            Pane::Viewer | Pane::Document => &[Pane::Model],
            Pane::Files => &[Pane::Operators],
            Pane::Prepare => &[Pane::Node],
            Pane::Node => &[Pane::Prepare, Pane::Parameters],
            Pane::Parameters => &[Pane::Node, Pane::Prepare],
            Pane::Review => &[Pane::Assistant],
            Pane::Trace => &[Pane::Assistant, Pane::Review],
            Pane::Problems => &[Pane::Trace, Pane::Assistant, Pane::Review],
            _ => &[],
        };
        let found = near.iter().find_map(|n| dock.find_tab(n));
        // the calculator under the model, as a console
        if pane == Pane::Calculator
            && let Some(path) = dock.find_tab(&Pane::Model)
            && path.surface.is_main()
        {
            // (split_below: the old node's share)
            dock.main_surface_mut().split_below(path.node, 0.62, vec![pane]);
            if let Some(path) = dock.find_tab(&pane) {
                let _ = dock.set_active_tab(path);
                dock.set_focused_node_and_surface(path.node_path());
            }
            return;
        }
        // nowhere to go with: the operators and the files at the left edge of the window, the assistant and the
        // review of its changes at the right, the node at the left of the model
        let edge = match pane {
            Pane::Operators | Pane::Files => Some((true, 0.15)),
            Pane::Assistant | Pane::Review | Pane::Trace | Pane::Problems => Some((false, 0.74)),
            Pane::Node | Pane::Prepare | Pane::Parameters => Some((true, 0.2)),
            _ => None,
        };
        if let (None, Some((left, fraction))) = (found, edge)
            && dock.main_surface().num_tabs() > 0
        {
            let s = dock.main_surface_mut();
            if left {
                // (split_left: the new node's share; split_right: the old one's)
                s.split_left(NodeIndex::root(), fraction, vec![pane]);
            } else {
                s.split_right(NodeIndex::root(), fraction, vec![pane]);
            }
            if let Some(path) = dock.find_tab(&pane) {
                let _ = dock.set_active_tab(path);
                dock.set_focused_node_and_surface(path.node_path());
            }
            return;
        }
        match near.iter().find_map(|n| dock.find_tab(n)).map(|p| dock.leaf_mut(p.node_path())) {
            Some(Ok(leaf)) => leaf.append_tab(pane),
            _ => dock.push_to_focused_leaf(pane),
        }
        // in front, with the focus
        if let Some(path) = dock.find_tab(&pane) {
            let _ = dock.set_active_tab(path);
            dock.set_focused_node_and_surface(path.node_path());
        }
    }

    /// Whether a pane is open somewhere.
    pub fn is_open(&self, pane: Pane) -> bool {
        self.dock.as_ref().is_some_and(|d| d.find_tab(&pane).is_some())
            || self.windows.iter().any(|w| w.dock.find_tab(&pane).is_some())
    }

    /// The panes in windows of their own.
    pub fn detached(&self) -> Vec<Pane> {
        self.windows.iter().flat_map(|w| w.dock.iter_all_tabs().map(|(_, t)| *t).collect::<Vec<_>>()).collect()
    }

    /// Take a pane to a window of its own.
    pub fn detach(&mut self, pane: Pane) {
        let dock = self.dock.get_or_insert_with(default_layout);
        if let Some(path) = dock.find_tab(&pane) {
            self.homes.insert(pane, path);
            dock.remove_tab(path);
        }
        self.windows.retain_mut(|w| {
            if let Some(path) = w.dock.find_tab(&pane) {
                w.dock.remove_tab(path);
            }
            w.dock.iter_all_tabs().next().is_some()
        });
        self.window_count += 1;
        let id = egui::ViewportId::from_hash_of(("terraflux window", self.window_count));
        let (mut size, mut at) = (WINDOW_SIZE, None);
        if pane == Pane::Viewer {
            // where it was last (on a screen that is there), else its own size
            self.viewer_out = true;
            (size, at) = viewer_window_at(self.viewer_geometry_kept, self.screen);
        }
        self.windows.push(Detached { id, dock: DockState::new(vec![pane]), at, size });
    }

    /// The Viewer's window kept in the settings once it has stayed where it is for a moment: once at the end of a
    /// drag, not while it goes (the settings' file written on the way made the drag stutter).
    fn keep_viewer_geometry(&mut self, ctx: &egui::Context) {
        let Some(now) = self.viewer_geometry else { return };
        // (moved or resized: the wait starts again)
        if self.viewer_geometry_seen != Some(now) {
            self.viewer_geometry_seen = Some(now);
            self.viewer_geometry_at = Instant::now();
        }
        if Some(now) == self.viewer_geometry_kept {
            return;
        }
        let wait = Duration::from_millis(600);
        let still = self.viewer_geometry_at.elapsed();
        if still < wait {
            ctx.request_repaint_after(wait - still);
            return;
        }
        self.viewer_geometry_kept = Some(now);
        crate::settings::update(|s| s.viewer_window = Some(now));
    }

    /// The Viewer out of the dock into a window of its own, or back (it opens there from then on).
    pub fn set_viewer_out(&mut self, out: bool) {
        if out {
            if !self.detached().contains(&Pane::Viewer) {
                self.detach(Pane::Viewer);
            }
        } else {
            self.viewer_out = false;
            if self.detached().contains(&Pane::Viewer) {
                self.attach(Pane::Viewer);
            }
        }
    }

    /// Tabs dragged out of a dock: a window of their own each, where the pointer let them go (on the screen).
    fn float_out(&mut self, ctx: &egui::Context, tabs: Vec<Vec<Pane>>) {
        if tabs.is_empty() {
            return;
        }
        let origin = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)).unwrap_or_default();
        let pointer = ctx.input(|i| i.pointer.latest_pos()).unwrap_or_default();
        for group in tabs {
            let Some((&first, rest)) = group.split_first() else { continue };
            self.window_count += 1;
            let id = egui::ViewportId::from_hash_of(("terraflux window", self.window_count));
            let mut dock = DockState::new(vec![first]);
            for &t in rest {
                dock.push_to_first_leaf(t);
            }
            let at = origin + (pointer - egui::Pos2::ZERO) - egui::vec2(40.0, 12.0);
            if dock.find_tab(&Pane::Viewer).is_some() {
                self.viewer_out = true;
            }
            self.windows.push(Detached { id, dock, at: Some(at), size: WINDOW_SIZE });
        }
    }

    /// Bring a pane back to the main window.
    pub fn attach(&mut self, pane: Pane) {
        self.windows.retain_mut(|w| {
            if let Some(path) = w.dock.find_tab(&pane) {
                w.dock.remove_tab(path);
            }
            w.dock.iter_all_tabs().next().is_some()
        });
        self.put_back(pane);
    }

    /// A pane in the main window again: where it was, if that place is still there.
    fn put_back(&mut self, pane: Pane) {
        if pane == Pane::Viewer {
            self.viewer_out = false;
        }
        let dock = self.dock.get_or_insert_with(default_layout);
        if dock.find_tab(&pane).is_some() {
            return;
        }
        let home = self.homes.remove(&pane);
        match home.map(|h| (h.tab.0, dock.leaf_mut(h.node_path()))) {
            Some((at, Ok(leaf))) => {
                // at its place among the leaf's tabs
                let at = at.min(leaf.tabs().len());
                leaf.insert_tab(at, pane);
                if let Some(path) = dock.find_tab(&pane) {
                    let _ = dock.set_active_tab(path);
                }
            }
            _ => dock.push_to_first_leaf(pane),
        }
    }

    /// Read the layout kept, if any (the panes in windows of their own open again).
    pub fn restore_layout(&mut self, path: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Some(mut l) = read_layout(&text)
        {
            // (the Viewer opens in its window when it comes, if it was in one)
            self.viewer_out = l.viewer_out;
            // the maps of nodes were of the last session; the viewer, the node's pane, the document, the
            // preparation and the calculator come when they make sense
            let kept = |t: &Pane| !comes_when_due(t);
            retain_panes(&mut l.main, |t| kept(t));
            self.dock = Some(l.main);
            for panes in l.windows {
                for p in panes.into_iter().filter(kept) {
                    self.detach(p);
                }
            }
            // the application opens on the model, whatever tab was in front when it closed
            self.focus(Pane::Model);
            self.panes_due_again();
            self.open_due();
        }
        self.layout_file = Some(path);
    }

    /// Keep the layout when it changed (once a second at most).
    fn keep_layout(&mut self) {
        let Some(path) = &self.layout_file else { return };
        if self.layout_saved.elapsed() < Duration::from_secs(1) {
            return;
        }
        let Some(main) = &self.dock else { return };
        let windows: Vec<Vec<Pane>> =
            self.windows.iter().map(|w| w.dock.iter_all_tabs().map(|(_, t)| *t).collect()).collect();
        #[derive(serde::Serialize)]
        struct Out<'a> {
            version: u32,
            main: &'a DockState<Pane>,
            windows: Vec<Vec<Pane>>,
            viewer_out: bool,
        }
        let out = Out { version: LAYOUT_VERSION, main, windows, viewer_out: self.viewer_out };
        let Ok(text) = serde_json::to_string(&out) else { return };
        if text != self.layout_text {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, &text);
            self.layout_text = text;
        }
        self.layout_saved = Instant::now();
    }

    /// The dock of the main window, and the windows of their own.
    fn docks(&mut self, ui: &mut Ui) {
        let mut moves = Moves::default();
        let mut dock = self.dock.take().unwrap_or_else(default_layout);
        let style = dock_style(ui);
        self.in_dock = true;
        self.viewer_rect = None;
        self.viewer_viewport = None;
        egui_dock::DockArea::new(&mut dock)
            .id(egui::Id::new("main dock"))
            .style(style.clone())
            .show_leaf_collapse_buttons(false)
            .show_inside(ui, &mut Panes { app: self, moves: &mut moves, detached: false });
        self.in_dock = false;
        // tabs dragged out of the dock (egui_dock's floating windows): windows of their own, to take anywhere
        let floating = floating_tabs(&mut dock);
        self.dock = Some(dock);
        // the panes a pane asked for while the dock was drawn
        for p in std::mem::take(&mut self.deferred) {
            self.focus(p);
        }
        // (their windows shown from the next frame: their panes were drawn in the dock's floating window in this
        // one)
        let mut windows = std::mem::take(&mut self.windows);
        self.float_out(ui.ctx(), floating);
        let mut closed = Vec::new();
        let mut window_keys: Vec<Keys> = Vec::new();
        for (k, w) in windows.iter_mut().enumerate() {
            let title = w.dock.iter_all_tabs().map(|(_, t)| t.title()).collect::<Vec<_>>().join(", ");
            let viewer = w.dock.find_tab(&Pane::Viewer).is_some();
            let title = if title == Pane::Viewer.title() {
                "Terraflux · Viewer".to_string()
            } else {
                format!("Terraflux - {title}")
            };
            let mut builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size(w.size)
                .with_icon(crate::logo::window_icon());
            if let Some(at) = w.at.take() {
                builder = builder.with_position(at);
            }
            let app = &mut *self;
            let moves = &mut moves;
            let style = style.clone();
            let close = ui.ctx().show_viewport_immediate(w.id, builder, |ui, _class| {
                // its keys: ctrl+W closes its tab in front, the others are the application's
                let keys = if ui.input(|i| i.focused) { Keys::read(ui) } else { Keys::default() };
                if keys.close {
                    let front = w
                        .dock
                        .find_active_focused()
                        .map(|(_, t)| *t)
                        .or_else(|| w.dock.iter_leaves().find_map(|l| l.1.tabs().get(l.1.active.0).copied()));
                    if let Some(p) = front
                        && let Some(path) = w.dock.find_tab(&p)
                    {
                        w.dock.remove_tab(path);
                    }
                }
                window_keys.push(keys);
                egui::CentralPanel::default().frame(egui::Frame::new().fill(ui.visuals().panel_fill)).show(ui, |ui| {
                    egui_dock::DockArea::new(&mut w.dock)
                        .id(egui::Id::new(("window dock", w.id)))
                        .style(style.clone())
                        .show_leaf_collapse_buttons(false)
                        .show_inside(ui, &mut Panes { app, moves, detached: true });
                });
                if viewer {
                    // the dialogs of the Viewer, in the window the Viewer is in
                    if let Some(s) = &mut app.session {
                        crate::frame::window(ui.ctx(), s);
                        crate::figure::window(ui.ctx(), s);
                        crate::export_view::window(ui.ctx(), s);
                        crate::remote::window(ui.ctx(), s, &app.registry);
                    }
                    // where the window is, to open there next time
                    let (outer, inner, away) = ui.input(|i| {
                        let v = i.viewport();
                        (v.outer_rect, v.inner_rect, v.minimized == Some(true) || v.maximized == Some(true))
                    });
                    if let (Some(o), Some(n)) = (outer, inner)
                        && !away
                    {
                        app.viewer_geometry = Some([o.min.x, o.min.y, n.width(), n.height()]);
                    }
                }
                app.take_dropped(ui);
                ui.input(|i| i.viewport().close_requested())
            });
            if close || w.dock.iter_all_tabs().next().is_none() {
                closed.push(k);
            }
        }
        // a window closed: its panes back in the main window
        for k in closed.into_iter().rev() {
            let w = windows.remove(k);
            for (_, t) in w.dock.iter_all_tabs() {
                self.put_back(*t);
            }
        }
        let mut out = Vec::new();
        for w in &mut windows {
            out.extend(floating_tabs(&mut w.dock));
        }
        windows.append(&mut self.windows);
        self.windows = windows;
        self.float_out(ui.ctx(), out);
        for k in &window_keys {
            self.app_keys(ui.ctx(), k);
        }
        for p in moves.detach {
            self.detach(p);
        }
        for p in moves.attach {
            self.attach(p);
        }
    }
}

impl eframe::App for TerrafluxApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.take_handoffs(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

/// The links egui's widgets asked to open this frame (`hyperlink_to`), opened as the application opens its pages:
/// eframe is built without its `links` feature, so nothing else would open them.
pub fn open_links(ctx: &egui::Context) {
    let urls = ctx.output_mut(|o| {
        let mut urls = Vec::new();
        o.commands.retain(|c| match c {
            egui::OutputCommand::OpenUrl(u) => {
                urls.push(u.url.clone());
                false
            }
            _ => true,
        });
        urls
    });
    for url in urls {
        crate::docs::open(&url);
    }
}

/// What the keys and the mouse do in a pane, for the status bar: the canvas's, the maps', else the application's.
fn hints(focused: Option<Pane>) -> String {
    use crate::keymap::text;
    match focused {
        Some(Pane::Model) => format!(
            "click: select    drag: a box of nodes    right or middle drag: move    double click: its map    /: add an \
             operator    {}: run to it    {}: commands    {}: shortcuts",
            text("canvas_run_to"),
            text("commands"),
            text("shortcuts")
        ),
        Some(Pane::Viewer | Pane::Simulation) => {
            format!(
                "wheel: zoom    drag: move    double click: the whole map    {}: satellite under the map    {}: hide \
                 the map    {}: measure    {}: go to    {}, {}: the view before, after    {}: shortcuts",
                text("viewer_satellite"),
                text("viewer_hide"),
                text("viewer_measure"),
                text("viewer_goto"),
                text("viewer_back"),
                text("viewer_forward"),
                text("shortcuts")
            )
        }
        _ => format!(
            "/: add an operator    {}: run all    {}: commands    {}: the model and the last map    {}: shortcuts",
            crate::keymap::text("run"),
            crate::keymap::text("commands"),
            crate::keymap::text("to_model"),
            crate::keymap::text("shortcuts")
        ),
    }
}

/// Where the pointer is in the window, asked of the system: while files are dragged from the Explorer the window
/// is told of no move of it (winit drops the place of a drag). None elsewhere than on Windows, or when the window's
/// place on the screen is not known (the tests).
fn system_pointer(ctx: &egui::Context) -> Option<egui::Pos2> {
    #[cfg(windows)]
    {
        let inner = ctx.input(|i| i.viewport().inner_rect)?;
        let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        // SAFETY: GetCursorPos writes the cursor's place (screen pixels) into the point given.
        if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) } == 0 {
            return None;
        }
        let at = egui::pos2(p.x as f32, p.y as f32) / ctx.pixels_per_point();
        Some(egui::pos2(at.x - inner.min.x, at.y - inner.min.y))
    }
    #[cfg(not(windows))]
    {
        let _ = ctx;
        None
    }
}

/// Whether the pointer is over the Viewer (where it was drawn last).
pub fn over_viewer(rect: Option<egui::Rect>, pointer: Option<egui::Pos2>) -> bool {
    rect.zip(pointer).is_some_and(|(r, p)| r.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(version: u32, extra: &str) -> String {
        // (a dock not drawn yet has no sizes: null, which a drawn one never has)
        let dock = serde_json::to_string(&default_layout())
            .unwrap()
            .replace(r#""x":null"#, r#""x":0.0"#)
            .replace(r#""y":null"#, r#""y":0.0"#);
        format!(r#"{{"version":{version},"main":{dock},"windows":[]{extra}}}"#)
    }

    #[test]
    fn a_layout_with_the_viewer_out_is_read_out() {
        let l = read_layout(&layout(LAYOUT_VERSION, r#","viewer_out":true"#)).unwrap();
        assert!(l.viewer_out);
        let l = read_layout(&layout(LAYOUT_VERSION, "")).unwrap();
        assert!(!l.viewer_out);
    }

    #[test]
    fn an_older_layout_is_read_with_the_viewer_in_the_dock() {
        let l = read_layout(&layout(OLDEST_LAYOUT, "")).unwrap();
        assert!(!l.viewer_out);
        assert!(read_layout(&layout(OLDEST_LAYOUT - 1, "")).is_none(), "too old");
        assert!(read_layout(&layout(LAYOUT_VERSION + 1, "")).is_none(), "from the future");
        assert!(read_layout("not a layout").is_none());
    }

    #[test]
    fn the_layout_written_is_the_one_read() {
        #[derive(serde::Serialize)]
        struct Out {
            version: u32,
            main: DockState<Pane>,
            windows: Vec<Vec<Pane>>,
            viewer_out: bool,
        }
        let out = Out { version: LAYOUT_VERSION, main: default_layout(), windows: vec![], viewer_out: true };
        let text = serde_json::to_string(&out)
            .unwrap()
            .replace(r#""x":null"#, r#""x":0.0"#)
            .replace(r#""y":null"#, r#""y":0.0"#);
        let l = read_layout(&text).unwrap();
        assert!(l.viewer_out && l.main.find_tab(&Pane::Model).is_some());
    }

    #[test]
    fn the_viewers_window_opens_where_it_was_if_that_is_on_a_screen() {
        let screen = egui::Rect::from_min_size(egui::pos2(-1920.0, 0.0), egui::vec2(3840.0, 1080.0));
        // nothing kept: its own size, the system's place
        assert_eq!(viewer_window_at(None, Some(screen)), (VIEWER_SIZE, None));
        // on the second monitor, at the left of the first
        let (size, at) = viewer_window_at(Some([-1800.0, 100.0, 1200.0, 800.0]), Some(screen));
        assert_eq!((size, at), (egui::vec2(1200.0, 800.0), Some(egui::pos2(-1800.0, 100.0))));
        // that monitor gone: the size kept, the system's place
        let one = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
        assert_eq!(
            viewer_window_at(Some([-1800.0, 100.0, 1200.0, 800.0]), Some(one)),
            (egui::vec2(1200.0, 800.0), None)
        );
        // never a window bigger than the screens, nor a sliver
        let (size, _) = viewer_window_at(Some([0.0, 0.0, 9000.0, 10.0]), Some(one));
        assert_eq!(size, egui::vec2(1920.0, 240.0));
        // not told where the screens are: the place kept; a broken number is let go
        assert!(viewer_window_at(Some([-1800.0, 100.0, 1200.0, 800.0]), None).1.is_some());
        assert_eq!(viewer_window_at(Some([f32::NAN, 0.0, 1.0, 1.0]), None), (VIEWER_SIZE, None));
    }
}
