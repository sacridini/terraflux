//! The node editor's canvas: the nodes of a scope with their ports (inputs on the left, outputs on the right),
//! what the scope may read on the left (the model's inputs, a container's values), the connections. Drag a
//! node to move it, drag its right edge to make it wider (never narrower than its texts need; a double click on
//! the edge: as wide as they need), drag from an output to an input to connect them, click a node to edit it in
//! the side panel, double-click a container to edit its body (another node: its output in the Viewer), click
//! an output to see it. Drag a connection off an input to take it away (onto another input: moved there), or
//! right-click the input; right-click a node for its menu (Run on a folder...). Drag the background to select the nodes in a box (shift or ctrl and a click add a node
//! or take it away, ctrl+A selects all, Esc none): dragging one of them moves them all. Drag with the middle or the right
//! button to move the view, the wheel zooms around the pointer, Home fits the graph. Each node shows how it did
//! in the last run: running, done (or taken from the cache), failed, or out of date (an edit reached it after it
//! gave its result: its box faded, its light hollow and amber, a container's too when a node of its body is); a
//! node with problems (an input it needs not given, the run's error) has a mark that tells them on hover; a check (`check.*`) a badge of how it fared
//! (passed, warned, failed, not run), a container the worst of its checks'; a node whose result is frozen a ❄ at its
//! top left. A box that reads or writes a file names it at
//! its bottom; an operator's box wears its family's icon (data, raster, connectivity, conservation...: the library's
//! subjects gathered into thirteen, `family`) before its name, tinted in the family's colour, and a thin band of that
//! colour along its left edge (the name of the family on the icon's hover); the boxes of data (the model's inputs, what reads, writes, stacks or plots) may have a header in the
//! colour of the type they give (a map's blue, vectors' pink...), an option of the settings.
//!
//! A port says its type by its colour and by its shape (`port_shape`): a circle for the maps, stacks and series, a
//! rounded square for tables, a diamond for numbers, whole numbers, yes or no and texts, a triangle pointing along
//! the flow for vectors and objects, a circle for the rest; a setting's socket has its type's shape too, hollow
//! until it reads a value. The button beside the zoom (bottom right) opens the legend, a card of the shapes and
//! colours of the types and the icons of the families present in the scope.
//!
//! A box is titled by what its node is for people: the operator's label ("Fragmentation (FOS)", `title`) while the
//! node's id is the one the app gave it, the id itself when the user or a template named the node (the operator's
//! dotted name stays on the line under it; the model keeps the id either way, the title's tooltip tells both).
//! Resting the pointer on an output, on an input, on a setting's socket or on a connection tells what flows there
//! (`flow_tooltip`): the port's shape and name in its type's colour, the kind of value, under it what it holds (a
//! raster's size, system and cell, a table's rows and columns, a number) read from the last run, or "not run yet".
//! The connection under the pointer is drawn a little brighter and thicker.
//!
//! A box shows the inputs its node needs and those given; its optional others are folded in a row ("+ 9
//! optional") that a click unfolds. Under its ports a box shows its main settings, a row each (the name at the
//! left, the value at the right, a default in grey; those the operator needs, those given and its essential
//! ones, four at most; a row that counts the others, "+ 5 settings · 2 given", unfolds them), a setting the
//! check has a problem with in red or amber; a settings option turns them off. A click on a row (a drag still
//! moves the node) edits its setting there: a yes or no turns over, a few values are chosen from in a list under
//! the row, a number or a text is typed in a field over its value (Enter or a click elsewhere sets it, Tab goes to
//! the next row, Esc gives up, empty puts the default back); what reads another value, a file, a script, a table
//! or a list opens the node's settings in a panel beside its box, as the gear at the right end of the box's operator
//! line does, shift+Enter on the node selected and "Settings..." in its menu (the Node pane's own content: it follows the
//! node selected and closes with its x, Esc or a click on the empty canvas). A setting that takes a number, a yes or
//! no or a text has a socket on its row at the box's left edge: a connection let go on it (or on its row, when its
//! type fits) makes the setting read that value, drawn as a wire (`SettingWire`, kept apart from the connections
//! and following the boxes by the same paths); dragged off the socket it goes back to its own value. A node's
//! `shown` and `hidden` settings (a row's menu) are put on its box or left off it, over the rules above. A
//! connection let go on a node rather than on an input goes to the free input it
//! fits, or to the one chosen in a list when several fit. Zoomed out, the ports' names give way and the nodes' names
//! stay readable (never smaller than a size that can be read, cut to their box).
//!
//! Built for graphs of many thousands of nodes:
//! - the scene (where every box, port and connection is, a grid of the boxes to find what is under the
//!   pointer) is made only when the graph changes, in time proportional to its nodes and connections;
//! - the boxes, ports and connections are drawn by the GPU (`canvas_gpu`), from instances uploaded when the
//!   scene changes: moving and zooming the view costs nothing;
//! - texts are drawn by egui, only for the boxes in view and when the zoom makes them readable.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use eframe::egui_wgpu;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use terraflux_graph::{Model, Node, Ref, Source, Type};
use terraflux_ops::Registry;

use crate::canvas_gpu::{Canvas, EdgeInstance, RectInstance, Shapes};
use crate::editor;

/// The narrowest a box is: wider when its texts need it (a long name, an input's and an output's names side by
/// side on a row), or when it was made wider by dragging its right edge.
pub const WIDTH: f32 = 190.0;
pub(crate) const HEAD: f32 = 38.0;
pub(crate) const ROW: f32 = 18.0;
pub(crate) const PORT: f32 = 5.0;
/// The row at the bottom of a box that names the file it reads or writes.
pub(crate) const FOOT: f32 = 20.0;
/// How long the halo of a node the assistant reads or changes lasts.
const PULSE: std::time::Duration = std::time::Duration::from_millis(2500);
/// The side of a cell of the grid that finds the boxes under a point, graph units.
const CELL: f32 = 256.0;
/// The space between a box's edge and a port's name, and between the names of an input and an output on a row.
pub(crate) const PAD: f32 = 9.0;
const GAP: f32 = 16.0;
/// What the place of a new input says.
const NEW_INPUT: &str = "+ new input";
/// The zoom from which the ports' names and the operators are written (below it, the nodes' names alone, in the
/// middle of their boxes).
const PORTS_FROM: f32 = 0.6;
/// The zoom under which the canvas frames and names the model's stages (and writes its groups' notes).
const STAGES_UNDER: f32 = 0.35;
/// The smallest size a node's name is written at, and the narrowest box on the screen it is written in.
const NAME_MIN: f32 = 11.0;
const NAME_ROOM: f32 = 40.0;
/// What the family's icon takes at the left of an operator's name (the icon and the space after it), graph units.
const ICON_W: f32 = 20.0;
/// The width of the band of the family's colour along an operator box's left edge, graph units.
const BAND: f32 = 3.0;
/// Below [`PORTS_FROM`] a node is drawn as a card: this many screen pixels tall at least (never more than its box),
/// its corners, its band and its light of fixed sizes on the screen.
const CARD_H: f32 = 34.0;
const CARD_RADIUS: f32 = 6.0;
const CARD_BAND: f32 = 3.5;
const CARD_LIGHT: f32 = 7.0;
/// How far from a card's right edge the centre of its light is, and the step to the next mark, pixels.
const CARD_LIGHT_AT: f32 = 9.0;
const CARD_MARK: f32 = 16.0;
/// What the icon takes before the name on a card, pixels.
const CARD_ICON_ADVANCE: f32 = 20.0;
/// The area of the picture of a node's result in its box (a setting's option): the space above it and its height,
/// graph units; as wide as the box inside its padding.
pub(crate) const THUMB_GAP: f32 = 6.0;
pub(crate) const THUMB_H: f32 = 76.0;

/// The card a box is drawn as at `zoom` (under [`PORTS_FROM`]): its width, `CARD_H` pixels tall at least, in the
/// vertical middle of its box. By arithmetic from the box, nothing kept.
pub fn card(rect: Rect, zoom: f32) -> Rect {
    let h = (CARD_H / zoom).max(HEAD).min(rect.height());
    Rect::from_center_size(rect.center(), Vec2::new(rect.width(), h))
}

/// The fonts of a box's texts at zoom 1: its name; its operator and its ports' names; its file.
fn name_font() -> FontId {
    FontId::proportional(14.0)
}

fn port_font() -> FontId {
    FontId::monospace(11.0)
}

fn file_font() -> FontId {
    FontId::monospace(10.5)
}

/// A text's width at zoom 1 without the fonts at hand: Hack's advance for a monospace font (exact for its
/// letters), a little more than Ubuntu's mean for a proportional one.
pub fn estimate(text: &str, font: &FontId) -> f32 {
    let per = if font.family == egui::FontFamily::Monospace { 0.6021 } else { 0.58 };
    text.chars().count() as f32 * per * font.size
}

/// The width a box needs for its texts: its name (the family's icon before it when `icon`, the light of its state
/// after it), its operator, and on every
/// row the name of an input and that of the output across from it, a gap between them; on a row of settings its
/// name and the first [`VALUE_FIT`] characters of its value (the rest is cut on the box); never under [`WIDTH`],
/// rounded up to 10.
fn fitted(
    name: &str,
    op: &str,
    inputs: &[&str],
    outputs: &[&str],
    settings: &[(&str, &str, f32)],
    icon: bool,
    measure: &mut dyn FnMut(&str, &FontId) -> f32,
) -> f32 {
    let mut w = 8.0 + if icon { ICON_W } else { 0.0 } + measure(name, &name_font()) + 24.0;
    if !op.is_empty() {
        w = w.max(8.0 + measure(op, &port_font()) + 8.0 + GEAR);
    }
    for k in 0..inputs.len().max(outputs.len()) {
        let mut side = |s: Option<&&str>| s.filter(|s| !s.is_empty()).map_or(0.0, |s| measure(s, &port_font()));
        let (l, r) = (side(inputs.get(k)), side(outputs.get(k)));
        let gap = if l > 0.0 && r > 0.0 { GAP } else { 0.0 };
        w = w.max(PAD + l + gap + r + PAD);
    }
    for (setting, value, extra) in settings {
        let end = value.char_indices().nth(VALUE_FIT).map_or(value.len(), |(i, _)| i);
        let v = measure(&value[..end], &port_font());
        w = w.max(PAD + measure(setting, &port_font()) + if v > 0.0 { GAP + v } else { 0.0 } + extra + PAD);
    }
    ((w / 10.0).ceil() * 10.0).max(WIDTH)
}

/// The names on a node's rows, its optional inputs folded: its inputs (the place of a new one, for an operator
/// that takes any; the row of the folded ones) and its outputs.
fn port_names(n: &Node, r: &Registry) -> (Vec<String>, Vec<String>) {
    let (shown, folded) = shown_inputs(n, r, false);
    let mut inputs: Vec<String> =
        shown.into_iter().map(|p| if p.name.is_empty() { NEW_INPUT.to_string() } else { p.name }).collect();
    if !folded.is_empty() {
        inputs.push(fold_label(folded.len(), false));
    }
    (inputs, editor::output_ports(n, r).into_iter().map(|(p, _)| p).collect())
}

/// A node's inputs as its box shows them: those it needs, those given (connected or a value), its operator's
/// essential ones, the optional others when `unfolded`, and the place of a new one (an operator that takes any);
/// the optional ones not shown (and the settings of a node of the user's: its values, set in the Node pane).
fn shown_inputs(n: &Node, r: &Registry, unfolded: bool) -> (Vec<Port>, Vec<(String, Type)>) {
    let mut shown = Vec::new();
    let mut folded = Vec::new();
    let essentials = terraflux_ops::essentials::essentials(&n.op).unwrap_or_default();
    for (name, ty, required) in editor::input_ports(n, r) {
        let connected = n.inputs.contains_key(&name);
        // (a node of the user's: a value it is given is a setting, in the Node pane, unless it must still be given)
        let setting = crate::my_nodes::is_setting(n, &name, ty) && !(required && !connected);
        if !setting && (required || connected || essentials.contains(&name.as_str())) || unfolded {
            shown.push(Port { connected, name, ty, required, flow: None });
        } else {
            folded.push((name, ty));
        }
    }
    // (a node of the user's takes the inputs it declares, no others)
    if let Some(ty) = r.sig(&n.op).and_then(|s| s.extra).filter(|_| n.uses.is_none()) {
        shown.push(Port { name: String::new(), ty, required: false, connected: false, flow: None });
    }
    (shown, folded)
}

/// What a node's box names under its id: its operator, or the node of the user's library it is (`ndvi@3`).
pub fn op_label(n: &Node) -> String {
    n.uses.as_ref().map_or_else(|| n.op.clone(), |u| u.label())
}

/// What a node's box names itself: the operator's label for people ("Fragmentation (FOS)") while its id is the one
/// the app gave it, else its id (the user's own name for it stays). The model keeps the id either way. The setting
/// that says what the node does follows the label ("Select by location · within").
pub fn title(n: &Node) -> String {
    if n.uses.is_none() && crate::op_label::is_auto_id(&n.id, &n.op) {
        let label = crate::op_label::label(&n.op);
        match crate::op_label::setting_shown(&n.op, &n.params) {
            Some(s) => format!("{label} · {s}"),
            None => label,
        }
    } else {
        n.id.clone()
    }
}

/// The words of the row that folds a node's optional inputs: how many there are, or that a click folds them.
fn fold_label(folded: usize, unfolded: bool) -> String {
    if unfolded { "- fewer".to_string() } else { format!("+ {folded} optional") }
}

/// The most rows of settings a box shows folded; the others are counted in the row that unfolds them.
const MAX_SETTINGS: usize = 4;
/// The width the gear at the right end of a box's operator line takes (a click on it opens the node's settings).
const GEAR: f32 = 20.0;
/// The space between the last row of ports and the rows of settings, a thin line in it.
const SEP: f32 = 6.0;
/// How many characters of a setting's value widen a box (a longer one is cut on the box), and how many a row keeps.
const VALUE_FIT: usize = 14;
const VALUE_MAX: usize = 40;

/// How a click on a setting's row edits it on the box (decided when the scene is made).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A yes or no: a click turns it over.
    Bool,
    /// A few values to choose from: a click opens their list under the row.
    Choice,
    /// A number or a text of one line: a click opens a field over the value.
    Text,
    /// What the box does not edit (it reads another value, a file, a script, a table of rules or metrics, a list):
    /// a click opens the node's settings panel beside the box.
    Complex,
    /// The `path` of a file operator: a click opens the dialog that chooses the file.
    File,
}

/// What a row of a file operator's `path` says when it is not given and must be.
const CHOOSE: &str = "choose a file…";
/// The room the folder icon takes at the right end of such a row.
const FOLDER_W: f32 = 14.0;

/// Whether a setting is the `path` of a file operator (the box chooses it by a dialog).
fn is_file_path(op: &str, name: &str) -> bool {
    name == "path" && terraflux_graph::FILE_OPS.contains(&op)
}

/// One setting of a node as its box shows it: its name, its value (the one given, else the default its doc
/// says), whether it was given, whether it reads another value, how a click edits it, the type a value it reads
/// must have (none: the setting cannot read one, it has no socket) and whether the check has a problem with it
/// (an error, else a warning).
#[derive(Debug, Clone, PartialEq)]
pub struct SettingRow {
    pub name: String,
    pub value: String,
    pub given: bool,
    pub reads: bool,
    pub kind: Kind,
    pub feed: Option<Type>,
    pub problem: Option<bool>,
}

/// A setting the box does not edit by its name: a file, the metrics asked of a landscape, a script or a table of
/// rules.
fn by_hand_name(op: &str, p: &terraflux_graph::PortSpec) -> bool {
    let metrics =
        op.starts_with("metrics.") && ["metrics", "landscape_metrics", "class_metrics"].contains(&p.name.as_str());
    p.name == "path"
        || metrics
        || (op == "raster.calc" && p.name == "expression")
        || (op == "raster.reclassify" && p.name == "rules")
}

/// A value the box does not edit: a list or a table, a text of several lines (a value that reads another is one).
fn by_hand_value(v: &serde_json::Value) -> bool {
    v.is_array()
        || v.is_object()
        || terraflux_graph::setting_ref(v).is_some()
        || v.as_str().is_some_and(|s| s.contains('\n'))
}

/// The type of what a setting may read instead of its own value, when it can read one: a number, a whole number,
/// a yes or no or a text (what the check accepts), not a file, a script, a table of rules, a list or a table
/// given.
fn feed_type(op: &str, p: &terraflux_graph::PortSpec, v: Option<&serde_json::Value>) -> Option<Type> {
    let scalar = matches!(p.ty, Type::Number | Type::Integer | Type::Bool | Type::Text);
    let own = v.is_none_or(|v| terraflux_graph::setting_ref(v).is_some() || !by_hand_value(v));
    (scalar && !by_hand_name(op, p) && own).then_some(p.ty)
}

/// Whether what a value of type `t` gives may feed a setting of type `want` (the check's rule, for the canvas to
/// tell before the connection is made).
fn feeds(t: Type, want: Type) -> bool {
    matches!(t, Type::Number | Type::Integer | Type::Bool | Type::Text | Type::Any) && t.fits(want)
}

/// How a setting of the operator `op` (`v`: the value it was given, if any) is edited on the box.
fn setting_kind(op: &str, p: &terraflux_graph::PortSpec, v: Option<&serde_json::Value>) -> Kind {
    if is_file_path(op, &p.name) && !v.is_some_and(by_hand_value) {
        Kind::File
    } else if by_hand_name(op, p) || v.is_some_and(by_hand_value) {
        Kind::Complex
    } else if !p.choices.is_empty() {
        Kind::Choice
    } else if p.ty == Type::Bool {
        Kind::Bool
    } else {
        Kind::Text
    }
}

/// The settings a box shows: the rows, how many it leaves out and how many of those were given (the row that
/// unfolds them tells), and whether they are all shown (a row that folds them then).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingRows {
    pub rows: Vec<SettingRow>,
    pub folded: usize,
    pub folded_given: usize,
    pub open: bool,
    /// The words of the row that unfolds them, or folds them again.
    pub label: String,
}

impl SettingRows {
    /// The rows a box needs for them: each setting and the one that folds or unfolds the others.
    fn count(&self) -> usize {
        self.rows.len() + usize::from(self.folded > 0)
    }
}

/// The words of the row that unfolds the settings folded, or folds them again: how many there are and how many
/// of those were given.
fn more_label(folded: usize, given: usize, open: bool) -> String {
    if open {
        return "- fewer".to_string();
    }
    let s = if folded == 1 { "" } else { "s" };
    match given {
        0 => format!("+ {folded} setting{s}"),
        k => format!("+ {folded} setting{s} · {k} given"),
    }
}

/// An operator's setting as the choice of the rows sees it.
struct Candidate<'a> {
    name: &'a str,
    required: bool,
    given: bool,
    /// It reads another value (it is given, and its row must stay: it has the wire's socket).
    fed: bool,
    /// The node asks to show it, or to hide it (a setting that reads another value is never hidden).
    shown: bool,
    hidden: bool,
}

impl Candidate<'_> {
    /// Shown whatever the others are, beyond [`MAX_SETTINGS`] too.
    fn pinned(&self) -> bool {
        self.fed || (self.shown && !self.hidden)
    }

    fn hides(&self) -> bool {
        self.hidden && !self.fed
    }
}

/// Which settings a box shows (indices of `all`, in the order they are shown) and which it folds. Those the
/// operator needs come first, then those given (a changed setting is never hidden unseen; one that reads another
/// value is one given), then those the node asks to show, then its essential ones in the order of the list; at
/// most [`MAX_SETTINGS`] shown, the rest folded, except what reads another value or what the node asks to show,
/// which is always shown. A setting the node asks to hide is folded, last. An operator without a list of
/// essentials and of at most three settings shows them all; `open`: all shown, in that order.
fn choose(all: &[Candidate], essentials: Option<&[&str]>, open: bool) -> (Vec<usize>, Vec<usize>) {
    let mut order: Vec<(u8, usize, usize)> = all
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if c.hides() {
                (5, i, i)
            } else if c.required {
                (0, i, i)
            } else if c.given {
                (1, i, i)
            } else if c.pinned() {
                (2, i, i)
            } else if let Some(p) = essentials.and_then(|e| e.iter().position(|x| *x == c.name)) {
                (3, p, i)
            } else {
                (4, i, i)
            }
        })
        .collect();
    order.sort_unstable();
    let few = essentials.is_none() && all.len() <= 3;
    let wanted = order.iter().filter(|(class, ..)| if few { *class < 5 } else { *class <= 3 }).count();
    // (what must be shown: down to the last of it in the order)
    let must = order.iter().rposition(|(.., i)| all[*i].pinned()).map_or(0, |p| p + 1);
    let shown = wanted.min(MAX_SETTINGS).max(must);
    let at = |from: usize, to: usize| order[from..to].iter().map(|(_, _, i)| *i).collect::<Vec<_>>();
    let folded = at(shown, order.len());
    (if open { at(0, order.len()) } else { at(0, shown) }, folded)
}

/// A setting's value as a row says it: a text as it is, a value it reads as `← $name`, another value as JSON; on
/// one line, cut to [`VALUE_MAX`] characters.
fn value_text(v: &serde_json::Value) -> String {
    let s = match (terraflux_graph::setting_ref(v), v) {
        (Some(r), _) => format!("← {r}"),
        (None, serde_json::Value::String(s)) => s.clone(),
        (None, other) => other.to_string(),
    };
    // (a copy made only when there is something to change: the scene is laid out again at every edit)
    let s = if s.contains(['\n', '\r', '\t']) { s.replace(['\n', '\r', '\t'], " ") } else { s };
    if s.char_indices().nth(VALUE_MAX).is_none() { s } else { cut(&s, VALUE_MAX) }
}

/// `s` in at most `max` characters, the last one an ellipsis when it was cut.
fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_string(),
        Some(_) => s.chars().take(max.saturating_sub(1)).chain(['…']).collect(),
    }
}

/// The file a node reads or writes, named in the foot of its box.
fn file_of(n: &Node) -> Option<&str> {
    n.params.get("path").and_then(|v| v.as_str()).filter(|p| !p.trim().is_empty())
}

/// What a click on the area of a box's picture does: with a picture, what a click on its output does (the Viewer
/// shows it); empty (not run yet, failed, no file), a node that reads a file asks for the file, as its menu's
/// "Change file..." does, and any other node does nothing more than be marked on the canvas (the Viewer would show
/// nothing: it is left as it is).
fn thumb_click(op: &str, node: &str, port: &str, pictured: bool) -> Option<Action> {
    if pictured {
        Some(Action::Preview(node.to_string(), port.to_string()))
    } else if crate::builder::reads_file(op) {
        Some(Action::ChangeFile(node.to_string()))
    } else {
        None
    }
}

/// Whether the area of a box's picture shows one: made, and of a node that ran without failing (as it is drawn).
/// `path`: the scope's, which keys the pictures.
fn pictured(
    thumbs: Option<&crate::thumbs::Thumbs>,
    path: &[String],
    node: &str,
    port: &str,
    status: &BTreeStatus,
) -> bool {
    let prefix: String = path.iter().map(|q| format!("{q}/")).collect();
    matches!(status.get(node), Some(s) if *s != NodeStatus::Failed)
        && thumbs.is_some_and(|t| t.shown(&(format!("{prefix}{node}"), port.to_string())))
}

/// What the pointer on the area of a box's picture is told it does (see [`thumb_click`]).
fn thumb_hint(op: &str, pictured: bool) -> &'static str {
    if pictured {
        "a click shows it in the Viewer"
    } else if crate::builder::reads_file(op) {
        "a click chooses the file to read"
    } else {
        "its picture comes once it has run"
    }
}

/// The settings of an operator a node's box may show: not a name that is an input's (the input's), nor the file a
/// box names in its foot.
fn box_params<'a>(n: &Node, sig: &'a terraflux_graph::OpSignature) -> Vec<&'a terraflux_graph::PortSpec> {
    let file = file_of(n).is_some();
    sig.params.iter().filter(|p| !sig.inputs.iter().any(|i| i.name == p.name) && !(file && p.name == "path")).collect()
}

/// The settings of `params` as the choice of the rows sees them for a node.
fn candidates<'a>(n: &Node, params: &[&'a terraflux_graph::PortSpec]) -> Vec<Candidate<'a>> {
    params
        .iter()
        .map(|p| {
            let v = n.params.get(&p.name);
            Candidate {
                name: &p.name,
                required: p.required,
                given: v.is_some(),
                fed: v.is_some_and(|v| terraflux_graph::setting_ref(v).is_some()),
                shown: n.shown.contains(&p.name),
                hidden: n.hidden.contains(&p.name),
            }
        })
        .collect()
}

/// The names of the settings a node's box folds (its menu's "Show on the node" offers them): those it was asked
/// to hide first, then the others in the order of the rows.
fn folded_settings(n: &Node, r: &Registry) -> Vec<String> {
    let Some(sig) = r.sig(&n.op).filter(|_| n.uses.is_none() && n.body.is_none()) else { return Vec::new() };
    let params = box_params(n, sig);
    let all = candidates(n, &params);
    let (_, folded) = choose(&all, terraflux_ops::essentials::essentials(&n.op), false);
    let (hidden, rest): (Vec<usize>, Vec<usize>) = folded.into_iter().partition(|&i| all[i].hides());
    hidden.into_iter().chain(rest).map(|i| params[i].name.clone()).collect()
}

/// A node's settings as its box shows them (none when `on` is false, for a node of the user's library, a
/// container, or an operator with no settings): what its operator needs, what is given and its essential ones,
/// each with its value or the default its doc says; `open` shows them all.
fn node_settings(n: &Node, r: &Registry, open: bool, on: bool) -> SettingRows {
    let Some(sig) = r.sig(&n.op).filter(|_| on && n.uses.is_none() && n.body.is_none()) else {
        return SettingRows::default();
    };
    let params = box_params(n, sig);
    let all = candidates(n, &params);
    let (shown, folded) = choose(&all, terraflux_ops::essentials::essentials(&n.op), open);
    let rows = shown
        .into_iter()
        .map(|i| {
            let p = params[i];
            match n.params.get(&p.name) {
                Some(v) => SettingRow {
                    name: p.name.clone(),
                    value: value_text(v),
                    given: true,
                    reads: terraflux_graph::setting_ref(v).is_some(),
                    kind: setting_kind(&n.op, p, Some(v)),
                    feed: feed_type(&n.op, p, Some(v)),
                    problem: None,
                },
                None => SettingRow {
                    name: p.name.clone(),
                    // (the default as the doc says it, without the word)
                    value: if p.required && is_file_path(&n.op, &p.name) {
                        CHOOSE.to_string()
                    } else {
                        let d = crate::node_view::default_of(&p.doc);
                        cut(d.strip_prefix("default ").unwrap_or(&d), VALUE_MAX)
                    },
                    given: false,
                    reads: false,
                    kind: setting_kind(&n.op, p, None),
                    feed: feed_type(&n.op, p, None),
                    problem: None,
                },
            }
        })
        .collect();
    let folded_given = folded.iter().filter(|&&i| all[i].given).count();
    let open = open && !folded.is_empty();
    let label = if folded.is_empty() { String::new() } else { more_label(folded.len(), folded_given, open) };
    SettingRows { rows, folded: folded.len(), folded_given, open, label }
}

/// The height of a box (graph units): its header, `ports` rows of ports, `settings` rows (the one that folds them
/// included) under a line, the area of its picture (`thumb`) and the row naming its file. The one place a box's
/// height is worked out.
fn box_height(ports: usize, settings: usize, file: bool, thumb: bool) -> f32 {
    let settings = if settings > 0 { SEP + settings as f32 * ROW } else { 0.0 };
    let thumb = if thumb { THUMB_GAP + THUMB_H } else { 0.0 };
    HEAD + ports as f32 * ROW + settings + thumb + 6.0 + if file { FOOT } else { 0.0 }
}

/// The output of an operator node whose result gets a picture in its box: its first of a type that can be pictured (a
/// map, a stack, a series, objects), known before any run so that the layout does not move after one. None for
/// a container, a group and the nodes that give nothing of the kind.
pub(crate) fn thumb_output(n: &Node, r: &Registry) -> Option<usize> {
    if n.body.is_some() || n.uses.is_some() || n.op == terraflux_graph::GROUP {
        return None;
    }
    let outs = editor::output_ports(n, r);
    outs.iter().position(|(_, t)| matches!(t, Type::Map | Type::Raster | Type::Stack | Type::Series | Type::Objects))
}

/// The height of a node's box, its optional inputs and its settings folded (for laying nodes out).
pub(crate) fn node_height(n: &Node, r: &Registry) -> f32 {
    let (shown, folded) = shown_inputs(n, r, false);
    let ports = (shown.len() + usize::from(!folded.is_empty())).max(editor::output_ports(n, r).len()).max(1);
    let thumb = crate::settings::node_thumbs() && thumb_output(n, r).is_some();
    box_height(ports, node_settings(n, r, false, crate::settings::node_settings()).count(), file_of(n).is_some(), thumb)
}

/// The names of the input rows of a node's box, top down, its optional inputs folded (for laying nodes out: the
/// row a connection enters by).
pub(crate) fn input_rows(n: &Node, r: &Registry) -> Vec<String> {
    shown_inputs(n, r, false).0.into_iter().map(|p| p.name).collect()
}

/// The width of a node's box (its texts measured without the fonts at hand: for laying nodes out), the width
/// it was given when wider.
pub fn node_width(n: &Node, r: &Registry) -> f32 {
    let (inputs, outputs) = port_names(n, r);
    let (i, o): (Vec<&str>, Vec<&str>) =
        (inputs.iter().map(String::as_str).collect(), outputs.iter().map(String::as_str).collect());
    let set = node_settings(n, r, false, crate::settings::node_settings());
    let w = fitted(&title(n), &op_label(n), &i, &o, &setting_texts(&set), true, &mut estimate);
    n.width.map_or(w, |u| u.max(w))
}

/// The texts of a node's settings that widen its box: each name with its value, and the row that unfolds them.
fn setting_texts(set: &SettingRows) -> Vec<(&str, &str, f32)> {
    let mut out: Vec<(&str, &str, f32)> = set
        .rows
        .iter()
        .map(|s| (s.name.as_str(), s.value.as_str(), if s.kind == Kind::File { FOLDER_W } else { 0.0 }))
        .collect();
    if set.folded > 0 {
        out.push((set.label.as_str(), "", 0.0));
    }
    out
}

/// The operators by name, for the widths of nodes laid out where no registry is at hand.
pub fn standard() -> &'static Registry {
    static R: std::sync::OnceLock<Registry> = std::sync::OnceLock::new();
    R.get_or_init(Registry::standard)
}

/// The colour of a type's ports and connections, the website's graphs' own (a map blue, a stack violet, a table
/// gold, a number green, features pink, agents ochre); `None` for the others (drawn in the theme's grey). On a
/// light theme a shade darker, to stand out on white.
pub fn type_colour(t: Type, dark: bool) -> Option<Color32> {
    let (r, g, b) = match t {
        Type::Map | Type::Raster => (0x5f, 0xa8, 0xe0),
        Type::Stack | Type::Series => (0xa0, 0x8a, 0xe6),
        Type::Table => (0xe3, 0xbd, 0x62),
        Type::Number | Type::Integer | Type::Bool => (0x9c, 0xcf, 0x7c),
        Type::Vector => (0xe2, 0x8a, 0xa8),
        Type::Agents => (0xd3, 0x9b, 0x6a),
        Type::Objects => (0x6f, 0xc9, 0xb4),
        _ => return None,
    };
    let c = Color32::from_rgb(r, g, b);
    Some(if dark { c } else { c.lerp_to_gamma(Color32::BLACK, 0.3) })
}

/// The shape of a type's ports: what it is is told by the shape as well as by the colour (for those who tell colours
/// apart less, and in a grey print): a circle for the grids (maps, stacks, series), a rounded square for tables, a
/// diamond for the plain values, a triangle (pointing along the flow) for the features and the objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortShape {
    Circle,
    Square,
    Diamond,
    Triangle,
}

pub fn port_shape(t: Type) -> PortShape {
    match t {
        Type::Table => PortShape::Square,
        Type::Number | Type::Integer | Type::Bool | Type::Text => PortShape::Diamond,
        Type::Vector | Type::Objects => PortShape::Triangle,
        _ => PortShape::Circle,
    }
}

impl PortShape {
    /// The box of a port at `c` (graph units), scaled by `k` (a socket is smaller than a port): its corner, its
    /// size, its corner radius and the shape the GPU draws it as. The sizes are chosen for the same visual
    /// weight: a diamond and a triangle are larger than the circle (the eye sees them smaller), a square a little
    /// smaller; the triangle sits with its centre of mass, not its box, on `c` (a little toward its tip).
    fn frame(self, c: Pos2, k: f32) -> ([f32; 2], [f32; 2], f32, u32) {
        use crate::canvas_gpu::{DIAMOND, ROUND, TRIANGLE};
        let (w, h, r, shape, shift) = match self {
            PortShape::Circle => (2.0 * PORT, 2.0 * PORT, PORT, ROUND, 0.0),
            PortShape::Square => (8.6, 8.6, 1.9, ROUND, 0.0),
            PortShape::Diamond => (12.6, 12.6, 1.0, DIAMOND, 0.0),
            PortShape::Triangle => (10.4, 11.6, 1.1, TRIANGLE, 0.1 * 10.4),
        };
        let (w, h, r) = (w * k, h * k, r * k);
        ([c.x - w / 2.0 + shift * k, c.y - h / 2.0], [w, h], r, shape)
    }
}

/// A port of type `t` at `c` as the GPU draws it: filled, or hollow (`edge` a border of `width`).
fn port_rect(t: Type, c: Pos2, k: f32, fill: Color32, edge: Color32, width: f32) -> RectInstance {
    let (min, size, r, shape) = port_shape(t).frame(c, k);
    RectInstance::new(min, size, r, fill, edge, width).shaped(shape)
}

/// The same shape with egui's painter (the legend, a port lit): `c` the centre on the screen, `r` the circle's
/// radius there; a polygon for the diamond and the triangle, as the GPU's, without the rounded corners.
fn paint_port(painter: &egui::Painter, t: Type, c: Pos2, r: f32, colour: Color32) {
    let k = r / PORT;
    let (min, size, radius, shape) = port_shape(t).frame(Pos2::ZERO, k);
    let (min, size) = (Pos2::from(min) + c.to_vec2(), Vec2::from(size));
    let rect = Rect::from_min_size(min, size);
    match shape {
        crate::canvas_gpu::DIAMOND => {
            let m = rect.center();
            let (hx, hy) = (size.x / 2.0, size.y / 2.0);
            // (a little inside, as the rounded corners are)
            let (hx, hy) = (hx - radius * 0.6, hy - radius * 0.6);
            let pts =
                vec![m + Vec2::new(0.0, -hy), m + Vec2::new(hx, 0.0), m + Vec2::new(0.0, hy), m + Vec2::new(-hx, 0.0)];
            painter.add(egui::Shape::convex_polygon(pts, colour, Stroke::new(radius * 1.2, colour)));
        }
        crate::canvas_gpu::TRIANGLE => {
            let ins = radius * 0.6;
            let (l, rt, tp, bt) = (rect.left() + ins, rect.right() - ins, rect.top() + ins, rect.bottom() - ins);
            let pts = vec![Pos2::new(l, tp), Pos2::new(rt, rect.center().y), Pos2::new(l, bt)];
            painter.add(egui::Shape::convex_polygon(pts, colour, Stroke::new(radius * 1.2, colour)));
        }
        _ => {
            painter.rect_filled(rect, radius, colour);
        }
    }
}

/// How a node did in the last run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeStatus {
    Running,
    /// Its outputs are kept: run now, or `cached` (nothing it depends on changed).
    Done {
        cached: bool,
    },
    Failed,
    /// Its outputs are kept but an edit upstream changed what it computes: a hollow amber light and a faded box,
    /// told to the canvas only (the session keeps these apart, in `stale`).
    Outdated,
}

/// The keyboard actions ([`crate::keymap`]) that put the nodes selected in line, as the "Align" menu does.
pub const ALIGN_KEYS: [(&str, Align); 10] = [
    ("canvas_align_left", Align::Left),
    ("canvas_align_right", Align::Right),
    ("canvas_align_top", Align::Top),
    ("canvas_align_bottom", Align::Bottom),
    ("canvas_align_centre_x", Align::CentreX),
    ("canvas_align_centre_y", Align::CentreY),
    ("canvas_spread_x", Align::SpreadX),
    ("canvas_spread_y", Align::SpreadY),
    ("canvas_stack_column", Align::Column),
    ("canvas_stack_row", Align::Row),
];

/// The id of the keyboard action that does `how` (all ten of the menu).
fn align_key(how: Align) -> Option<&'static str> {
    ALIGN_KEYS.iter().find(|(_, a)| *a == how).map(|(id, _)| *id)
}

/// How the nodes selected are put in line (the selection's menu, "Align").
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    CentreX,
    Right,
    Top,
    CentreY,
    Bottom,
    /// The same gap between the boxes, the outermost two staying.
    SpreadX,
    SpreadY,
    /// One under the other (by their y), or side by side (by their x), the first one staying.
    Column,
    Row,
}

/// The gaps of a column and of a row of boxes (graph units).
const STACK_Y: f32 = 20.0;
const STACK_X: f32 = 60.0;

/// What each box (id, rectangle in graph units) moves by to be put in line as `how` says; the boxes that stay left
/// out.
pub fn aligned(how: Align, boxes: &[(String, Rect)]) -> Vec<(String, Vec2)> {
    let Some(all) = boxes.iter().map(|b| b.1).reduce(|a, b| a.union(b)) else { return Vec::new() };
    let mut out = Vec::new();
    let mut put = |id: &String, d: Vec2| {
        if d != Vec2::ZERO {
            out.push((id.clone(), d));
        }
    };
    match how {
        Align::Left => boxes.iter().for_each(|(k, r)| put(k, Vec2::new(all.min.x - r.min.x, 0.0))),
        Align::Right => boxes.iter().for_each(|(k, r)| put(k, Vec2::new(all.max.x - r.max.x, 0.0))),
        Align::CentreX => boxes.iter().for_each(|(k, r)| put(k, Vec2::new(all.center().x - r.center().x, 0.0))),
        Align::Top => boxes.iter().for_each(|(k, r)| put(k, Vec2::new(0.0, all.min.y - r.min.y))),
        Align::Bottom => boxes.iter().for_each(|(k, r)| put(k, Vec2::new(0.0, all.max.y - r.max.y))),
        Align::CentreY => boxes.iter().for_each(|(k, r)| put(k, Vec2::new(0.0, all.center().y - r.center().y))),
        Align::SpreadX | Align::SpreadY | Align::Column | Align::Row => {
            let x = matches!(how, Align::SpreadX | Align::Row);
            type Of = fn(&Rect) -> f32;
            let (lo, hi, size): (Of, Of, Of) =
                if x { (|r| r.min.x, |r| r.max.x, |r| r.width()) } else { (|r| r.min.y, |r| r.max.y, |r| r.height()) };
            let mut order: Vec<&(String, Rect)> = boxes.iter().collect();
            order.sort_by(|a, b| lo(&a.1).total_cmp(&lo(&b.1)));
            let n = order.len();
            let gap = match how {
                Align::Column => STACK_Y,
                Align::Row => STACK_X,
                _ if n > 1 => {
                    (hi(&order[n - 1].1) - lo(&order[0].1) - order.iter().map(|b| size(&b.1)).sum::<f32>())
                        / (n - 1) as f32
                }
                _ => 0.0,
            };
            let mut at = lo(&order[0].1);
            let keep = order[0].1.min;
            for (k, r) in order {
                let d = at - lo(r);
                // (a column or a row also takes the first one's other coordinate)
                let across = match how {
                    Align::Column => keep.x - r.min.x,
                    Align::Row => keep.y - r.min.y,
                    _ => 0.0,
                };
                put(k, if x { Vec2::new(d, across) } else { Vec2::new(across, d) });
                at += size(r) + gap;
            }
        }
    }
    out
}

/// What the canvas reports of a frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Select(String),
    /// Show an output of a node.
    Preview(String, String),
    /// A node's output shown in the Viewer, run first if need be (a double click).
    Open(String),
    Enter(String),
    Move(String, [f32; 2]),
    /// The panel of a node's settings opened beside its box (its gear, a row the box does not edit, shift+Enter, its
    /// menu), scrolled to the setting it was opened from (its name), if any.
    OpenSettings(String, Option<String>),
    /// A node's box given a width (dragged by its right edge), or none: as wide as its texts need (a double click
    /// on the edge).
    Resize(String, Option<f32>),
    Connect {
        reference: String,
        node: String,
        port: String,
    },
    /// Several outputs connected to a node at once (the nodes selected): each reference into its port.
    ConnectMany {
        node: String,
        links: Vec<(String, String)>,
    },
    /// A connection let go on a row of settings: the setting `name` of the node reads the reference (`$input`,
    /// `@carried` or `node.port`), checked as a connection is.
    ConnectSetting {
        reference: String,
        node: String,
        name: String,
    },
    /// A setting of a node always shown on its box (`show`), or never shown folded (its menus' "Show on the node",
    /// "Hide from the node").
    ShowSetting {
        node: String,
        name: String,
        show: bool,
    },
    /// A node let go over a connection put in the middle of it: what the connection carried (`from`) into the node's
    /// `input`, its output `out` into `to`'s `to_port`.
    Insert {
        node: String,
        from: String,
        input: String,
        out: String,
        to: String,
        to_port: String,
    },
    /// A node dragged out with alt let go: each (node, port, source) read `source` now (none: cut), what the node
    /// read taken off it; the ones cut named in the message.
    Lift {
        node: String,
        rewire: Vec<(String, String, Option<String>)>,
    },
    /// A connection taken off an input.
    Disconnect {
        node: String,
        port: String,
    },
    /// A setting of a node set on its box (empty text: put back to its default), as the Node pane sets it.
    SetParam {
        node: String,
        name: String,
        text: String,
    },
    /// A node run on every raster of a folder (chosen in a dialog): its menu's "Run on a folder...".
    RunOnFolder(String),
    /// The file a read node reads asked for in a dialog (its menu's "Change file..."): [`Action::SetFile`] then.
    ChangeFile(String),
    /// The `path` of a node chosen in a dialog (a click on its row, its file or its picture's place): set as an
    /// edit of the setting; `folder` asks for a folder.
    ChoosePath {
        node: String,
        name: String,
        folder: bool,
    },
    /// A read node made to read another file; its links and other settings stay.
    SetFile(String, std::path::PathBuf),
    /// An input of the model made a node (a `raster.read` of its file).
    InputToNode(String),
    /// A `raster.read` made an input of the model.
    NodeToInput(String),
    /// The box of something the scope reads taken away: a model's input removed, with what read it.
    RemoveSource(String),
    /// A model's input removed whole (every box of it), with what read it.
    RemoveInput(String),
    /// Another box of the same reference as the box of something the scope reads (a copy, as Blender's several
    /// Group Input nodes), beside it: the readers take their wires from the nearest.
    DuplicateSource(String),
    /// The nodes selected put in a new group (its name asked for at once).
    Group,
    /// The selection's menu: the nodes selected deleted, duplicated (links among them kept), all their connections
    /// taken off, frozen (`true`) or thawed, turned off or on, run up to.
    DeleteChosen,
    DuplicateChosen,
    /// The nodes selected renamed by a pattern (its window opens).
    RenameChosen,
    /// Copies of the nodes right-clicked (one node's menu): they read what the originals read, as ctrl+D.
    DuplicateNodes(Vec<String>),
    /// Copies of the nodes made by dragging them (ctrl+drag), let go `by` graph units from where they were.
    DragCopy {
        ids: Vec<String>,
        by: [f32; 2],
    },
    DisconnectChosen,
    /// One node's menu: every connection into the node taken off.
    DisconnectAll(String),
    /// A reroute point added to the wire into a node's input (the `index`th from the output), at a place (graph
    /// units); one moved (dragged: in the scene already); one taken away.
    AddWirePoint {
        node: String,
        port: String,
        index: usize,
        at: [f32; 2],
    },
    MoveWirePoint {
        node: String,
        port: String,
        index: usize,
        to: [f32; 2],
    },
    RemoveWirePoint {
        node: String,
        port: String,
        index: usize,
    },
    /// A connection carried (`reference`) off the input `from` (node, port) let go on the connected input `port` of
    /// `node`: the two connections exchanged.
    Swap {
        reference: String,
        from: (String, String),
        node: String,
        port: String,
    },
    FreezeChosen(bool),
    BypassChosen,
    /// The selection's menu: the nodes selected aligned, spread or stacked.
    AlignChosen(Align),
    RunToChosen,
    /// A group's nodes taken out into the scope shown.
    Ungroup(String),
    /// A group given the results of its last nodes as outputs.
    ExposeLast(String),
    /// A node's output (`node.port`) of the open group let go on the edge of its scope: an output of the group.
    ExposeOutput(String),
    /// A group or a calculator saved as a node of the user's library (its dialog).
    SaveMine(String),
    /// The graph exported as a figure: the nodes selected, or the inside of the group (its id) when given.
    Figure(Option<String>),
    /// A note put at a place (graph units), its text asked for at once ([`crate::notes`]).
    AddNote([f32; 2]),
    /// A frame around the nodes selected, its title asked for at once.
    FrameChosen,
    /// The canvas' Places menu: a place gone to, kept, renamed, given a slot or deleted.
    Place(crate::places::Ask),
    /// A note dragged to a place (in the model at once: it is drawn from it).
    MoveNote(String, [f32; 2]),
    /// A note's text asked for (a double click, its menu), given, its colour, the note taken away.
    EditNote(String),
    SetNote(String, String),
    NoteColour(String, Option<String>),
    RemoveNote(String),
    /// A node let go in a frame it was not in: it joins it (frame, node); one taken out of its frame.
    JoinFrame(String, String),
    LeaveFrame(String, String),
}

/// What "Settings..." does.
const SETTINGS_HELP: &str = "the node's settings in a panel beside its box (its gear, or shift+Enter)";

/// What "Group the nodes selected" does.
pub const GROUP_HELP: &str = "the nodes in a group: one node on the canvas (double-click it to see them), what read \
     them from outside reads its outputs; its name asked for at once";

/// What "Connect the nodes selected here" does.
pub const CONNECT_MANY_HELP: &str = "each node selected (top to bottom on the canvas) into an input of this one: a \
     new input of a node that takes any (stack.of), else its free inputs that fit, in order";

/// What "Give it the outputs of its last nodes" does.
pub const EXPOSE_LAST_HELP: &str = "each node of the group that none of its others reads (its last results): an \
     output of the group, to connect to the nodes outside";

/// What "Open the group" does.
pub const OPEN_GROUP_HELP: &str = "its nodes on the canvas (Esc or ‹ Back: the level above)";

/// What "Ungroup" does.
pub const UNGROUP_HELP: &str = "its nodes back on this canvas, connected as they were";

/// What "Save as my node..." does.
pub const SAVE_MINE_HELP: &str = "a node of your library, to use in any model as one operator";

/// What "Make it a node" does.
pub const MAKE_NODE_HELP: &str = "the input a raster.read node of its file, read by what read it: a node like the \
     others, which can read a folder";

/// What "Make it an input of the model" does.
pub const MAKE_INPUT_HELP: &str = "the raster.read an input of the model ($name), read by what read it: the file \
     the command line, Many runs and the scenarios change";

/// What the box of something a scope reads is, besides an input of the model.
pub fn source_help(key: &str) -> String {
    match crate::editor::base_ref(key) {
        "@step" => "@step: the loop's step (1, 2...)".into(),
        "@item" => "@item: the element of the collection the body runs on".into(),
        "@index" => "@index: the element's place in the collection (1, 2...)".into(),
        "@name" => "@name: the element's name".into(),
        k if k.starts_with('@') => {
            format!("{k}: a value the container gives its body (its input, or carried along its loop)")
        }
        k => format!("{k}: a node outside this body, read here"),
    }
}

/// Where the view looks: the screen offset of the graph's origin from the canvas's corner, and the points per
/// unit of the graph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub pan: Vec2,
    pub zoom: f32,
}

impl Camera {
    /// The camera that shows `bounds` in `rect` (no closer than 1:1).
    fn fitting(bounds: Rect, size: Vec2) -> Camera {
        Camera::fitting_to(bounds, size, 1.0)
    }

    /// The camera that shows `bounds` in a canvas of `size` with a margin, no closer than `most`.
    fn fitting_to(bounds: Rect, size: Vec2, most: f32) -> Camera {
        let zoom = (size.x / bounds.width().max(1.0)).min(size.y / bounds.height().max(1.0)) * 0.92;
        let zoom = zoom.clamp(0.04, most);
        Camera { pan: size / 2.0 - bounds.center().to_vec2() * zoom, zoom }
    }
}

/// The screen rectangle (points from the canvas's corner) of a rectangle of the graph.
fn mapped(r: Rect, cam: &Camera) -> Rect {
    Rect::from_min_max(
        (cam.pan + r.min.to_vec2() * cam.zoom).to_pos2(),
        (cam.pan + r.max.to_vec2() * cam.zoom).to_pos2(),
    )
}

/// The minimap in the canvas's corner: its rectangle on the screen, and how the scope's bounds (graph units) map
/// onto it.
#[derive(Clone, Copy)]
struct Minimap {
    rect: Rect,
    /// The screen point of the bounds' corner, and the points per unit of the graph.
    origin: Pos2,
    world: Rect,
    scale: f32,
}

impl Minimap {
    /// The largest it takes, and its margin.
    const MOST: Vec2 = Vec2::new(180.0, 120.0);
    const PAD: f32 = 4.0;

    /// The minimap of `bounds` in the corner of `canvas` (screen), none when the canvas is too small for it.
    fn new(bounds: Rect, canvas: Rect) -> Option<Minimap> {
        let (w, h) = (bounds.width().max(1.0), bounds.height().max(1.0));
        let scale = (Self::MOST.x / w).min(Self::MOST.y / h);
        let inner = (Vec2::new(w, h) * scale).max(Vec2::new(40.0, 24.0));
        let size = inner + Vec2::splat(2.0 * Self::PAD);
        if canvas.width() < 3.0 * size.x || canvas.height() < 3.0 * size.y {
            return None;
        }
        let max = canvas.right_bottom() - Vec2::new(10.0, 24.0);
        let rect = Rect::from_min_max(max - size, max);
        let origin = rect.center() - Vec2::new(w, h) * scale / 2.0;
        Some(Minimap { rect, origin, world: bounds, scale })
    }

    /// The screen point of a point of the graph, and the point of the graph (inside the bounds) at a screen point.
    fn at(&self, p: Pos2) -> Pos2 {
        self.origin + (p - self.world.min) * self.scale
    }

    fn back(&self, q: Pos2) -> Pos2 {
        let p = self.world.min + (q - self.origin) / self.scale;
        Pos2::new(p.x.clamp(self.world.left(), self.world.right()), p.y.clamp(self.world.top(), self.world.bottom()))
    }

    /// The little button that hides it, at its top right.
    fn close(&self) -> Rect {
        Rect::from_min_size(self.rect.right_top() + Vec2::new(-15.0, 1.0), Vec2::splat(14.0))
    }

    /// The little button that shows it again, where it was (the model not fitting the view).
    fn reopen(canvas: Rect) -> Rect {
        let max = canvas.right_bottom() - Vec2::new(10.0, 24.0);
        Rect::from_min_max(max - Vec2::new(54.0, 18.0), max)
    }
}

/// A rectangle part of the way to another (corners and all).
fn between(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_min_max(a.min.lerp(b.min, t), a.max.lerp(b.max, t))
}

/// Going into a group or out of it, drawn as a zoom: the scene entered grows out of the group's box, the scene
/// left to shrinks back into it. Only the camera and a veil change, the scene is the one of the new scope.
struct Transit {
    /// When it began (egui's time), and how long it lasts, seconds.
    start: f64,
    secs: f32,
    /// A rectangle of the graph (the scene's bounds going in, the group's box going out), and where it is on
    /// the canvas when it begins.
    of: Rect,
    from: Rect,
    /// The frame that goes out with the zoom: where it begins and ends on the canvas.
    frame: (Rect, Rect),
}

impl Transit {
    /// Going in (`entering`: `boxed` is the group's box on the canvas, as the scope above had it) or out, to the
    /// camera `cam`, on a canvas of `size`.
    fn new(entering: bool, of: Rect, boxed: Rect, cam: &Camera, size: Vec2, start: f64, secs: f32) -> Option<Transit> {
        let end = mapped(of, cam);
        if !(end.width() > 1.0 && end.height() > 1.0) {
            return None;
        }
        let canvas = Rect::from_min_size(Pos2::ZERO, size);
        let (from, frame) = if entering {
            let s = (boxed.width() / end.width()).min(boxed.height() / end.height());
            (Rect::from_center_size(boxed.center(), end.size() * s), (boxed, canvas.shrink(1.0)))
        } else {
            // the scope above seen as close as the group's box fills the canvas (no closer than 2.5:1)
            let s = ((size.x - 48.0) / end.width()).min((size.y - 48.0) / end.height()).min(2.5 / cam.zoom);
            (Rect::from_center_size(canvas.center(), end.size() * s.max(1.0)), (canvas.shrink(1.0), end))
        };
        Some(Transit { start, secs, of, from, frame })
    }

    /// The camera, the opacity of the scene, and the frame (its rectangle, its opacity) at a time; `None` when it
    /// is over.
    fn at(&self, now: f64, cam: &Camera) -> Option<(Camera, f32, (Rect, f32))> {
        let t = ((now - self.start) as f32 / self.secs).max(0.0);
        if t >= 1.0 {
            return None;
        }
        // ease out: fast at first, settling
        let e = 1.0 - (1.0 - t).powi(3);
        let r = between(self.from, mapped(self.of, cam), e);
        let zoom = r.width() / self.of.width();
        let camera = Camera { pan: r.min.to_vec2() - self.of.min.to_vec2() * zoom, zoom };
        // the scene comes in over the first half
        let a = (t / 0.55).min(1.0);
        Some((camera, a * a * (3.0 - 2.0 * a), (between(self.frame.0, self.frame.1, e), 1.0 - e)))
    }
}

/// What the pointer is doing on the canvas.
#[derive(Debug, Clone, PartialEq)]
enum Drag {
    /// A connection drawn from an output (its reference and where it starts, graph units), and those of the
    /// other nodes selected drawn with it (when it starts at a node selected); whether it is a connection taken
    /// off an input, carried (let go on the empty canvas it only stays off).
    Connect(String, Pos2, Vec<(String, Pos2)>, bool),
    /// A connection drawn from a free input, backwards: the node, the port, its type and where it is (graph
    /// units). Let go on an output that fits it connects; on the empty canvas the search of what gives it.
    Feed(String, String, Type, Pos2),
    /// The same from the socket of a free row of settings: the node, the setting, the type it takes, where the
    /// socket is. Let go on an output that feeds it, the setting reads it.
    FeedSetting(String, String, Type, Pos2),
    /// The nodes selected moved: where the pointer started and each node's corner then (graph units); whether
    /// alt was held (a node connected is lifted out of its connections when let go).
    Move(Pos2, Vec<(String, Pos2)>, bool),
    /// The nodes copied by dragging (ctrl held): as `Move`, but the originals stay and only outlines follow the
    /// pointer; the copies are made when it is let go (escape: none).
    Copy(Pos2, Vec<(String, Pos2)>),
    /// A node made wider or narrower by its right edge: its id, its left edge and the width its texts need.
    Resize(String, f32, f32),
    /// A box of selection from a corner (graph units).
    Select(Pos2),
    /// A reroute point of a wire moved: the wire (its edge in the scene), the point's index, the node and input
    /// the wire goes into.
    Point(usize, usize, String, String),
    /// A note moved: its id, where the pointer started and where the note was (graph units).
    Note(String, Pos2, Pos2),
}

/// The editor's state between frames.
#[derive(Default)]
pub struct EditorState {
    /// The scope edited: the containers' ids from the top.
    pub path: Vec<String>,
    drag: Option<Drag>,
    /// The input (node, port, type) a connection being carried was taken off.
    carried: Option<(String, String, Type)>,
    /// The search of the operators' library.
    pub search: String,
    /// The search of the operators from the keyboard ("/"), while it is open.
    pub quick: Option<crate::builder::Quick>,
    /// The search for a node of the model (ctrl+F), while it is open.
    pub find: Option<crate::find::Find>,
    /// A node to centre the camera on at the next frame (once the scene of its scope is built).
    centre: Option<String>,
    pub message: Option<String>,
    /// The legend (the ports' shapes and the families of the scope) is open on the canvas.
    pub legend: bool,
    /// Where the view looks, by scope.
    cameras: HashMap<Vec<String>, Camera>,
    /// The scope drawn last frame (a change of one level starts a transition), and the transition going on.
    shown: Vec<String>,
    transit: Option<Transit>,
    fit: bool,
    /// F: fit the camera to the nodes selected at the next frame.
    framing: bool,
    /// A camera move on its way (a fit, a node centred): the camera it left, when it began (egui's time), how long
    /// it lasts and the scope it is of. The camera kept is the one it ends at; only the drawing glides.
    glide: Option<(Camera, f64, f32, Vec<String>)>,
    /// The camera the last frame was drawn from (a glide or a transition on its way included).
    drawn: Option<Camera>,
    scene: Option<Scene>,
    generation: u64,
    /// Where the canvas was drawn last.
    rect: Option<Rect>,
    /// Where the minimap was drawn last (none: not shown), and, while its view is dragged, where the pointer
    /// holds it from its centre (graph units).
    mini: Option<Rect>,
    mini_grab: Vec2,
    /// The nodes selected (of the scope shown), and the scope they are of.
    pub chosen: BTreeSet<String>,
    chosen_in: Vec<String>,
    /// The model shown as text instead of the canvas.
    pub text: bool,
    /// The Classes view shown instead of the canvas ([`crate::class_view`]).
    pub classes: bool,
    /// A node being renamed (ctrl+R): its id, the name typed, whether the field was given the focus.
    pub renaming: Option<(String, String, bool)>,
    /// The node renamed is a group just made: its name asked for, and whether to save it as a node of the user's
    /// then (the box's tick).
    pub naming_group: Option<bool>,
    /// The selection being renamed by a pattern (its menu's "Rename..."): the pattern typed, and the nodes.
    pub batch: Option<(String, Vec<String>)>,
    /// The node running and its share done, as its operator tells it (a line along its bottom).
    pub progress: Option<(String, f32)>,
    /// How long each node of the scope shown took when it last ran (seconds, the bytes of what it gave, whether it
    /// came from the cache), given by the application each frame; the boxes coloured by their share of the time
    /// and the slowest listed (the canvas bar's Times).
    pub times: HashMap<String, (f64, usize, bool)>,
    pub times_shown: bool,
    /// How long the nodes of the scope shown that have not run in this session took in the runs before (seconds,
    /// kept with the model): written fainter, as what to expect.
    pub times_before: HashMap<String, f64>,
    /// The note or frame selected (a click on it: Delete takes it away), the one whose menu is open, where the
    /// menu was opened (graph units: "Add a note here"), and the note whose text is being edited (its id, the
    /// text, whether the field was given the focus) with where its window opens (on the screen).
    pub note_chosen: Option<String>,
    menu_note: Option<String>,
    menu_at: Option<Pos2>,
    pub note_editing: Option<(String, String, bool)>,
    pub note_window_at: Pos2,
    /// The nodes whose optional inputs are unfolded, and a counter of their changes (the scene made again then).
    pub unfolded: HashSet<String>,
    /// The nodes whose settings are all shown (the others folded in a row), the changes counted with `folds`.
    pub settings_open: HashSet<String>,
    /// The panel of the node selected's settings beside its box is open, in this scope (it closes when the scope
    /// changes).
    pub panel: Option<Vec<String>>,
    /// The setting the panel was opened from, still to be scrolled to (taken when it is), and the one marked for a
    /// moment after (its name, the time it was reached).
    pub panel_focus: Option<String>,
    pub panel_flash: Option<(String, f64)>,
    folds: u64,
    /// A connection let go on a node that several of its free inputs fit: the list to choose one from.
    picking: Option<Pick>,
    /// The setting being edited on its box (one at most).
    editing: Option<SettingEdit>,
    /// The list of a choice on a box a press closed (node, setting): the click that follows it on the same row
    /// closes it, it does not open it again.
    choice_closed: Option<(String, String)>,
    /// The nodes marked (of the top level), in a colour each: those changed in a review ([`crate::review`]).
    pub marks: HashMap<String, Color32>,
    /// The nodes the assistant reads or changes now (their scope, their id, when): a halo that fades.
    pub pulse: Vec<(Vec<String>, String, std::time::Instant)>,
    /// A node being saved as a node of the user's library: the dialog's state.
    pub saving: Option<crate::my_nodes::Draft>,
    /// The box whose menu is open (right-clicked), and its operator (none for what a scope reads).
    menu: Option<(String, String)>,
    /// What connecting the nodes selected to the box of the menu would do (its menu offers it then).
    menu_links: Option<Vec<(String, String)>>,
    /// The open menu is the selection's (a right click on a node of two or more selected, or on the background
    /// with them selected), not one node's.
    menu_many: bool,
    /// The open menu is a reroute point's (right-clicked): the node and input its wire goes into, and its index.
    menu_point: Option<(String, String, usize)>,
    /// The row of settings (node, setting) the open menu was opened on, if it was.
    menu_row: Option<(String, String)>,
    /// Why the selection's menu cannot freeze nodes, and run up to them (told by the application each frame).
    pub no_freeze: Option<&'static str>,
    pub no_run: Option<&'static str>,
    /// The connection the pointer rests on (a value asked for to tell about it), and the canvas's response its
    /// tooltip hangs from; where the pointer was when it was looked for, and what it found.
    pub wire_ask: Option<WireAsk>,
    canvas_resp: Option<egui::Response>,
    wire_hit: Option<(Pos2, u64, Option<usize>)>,
    /// The words told about a connection, by what they were worked out for.
    pub wire_text: Option<(u64, u64, WireAsk, Carried)>,
    /// The pictures of what the nodes give, drawn in their boxes (made when first wanted: they take the egui
    /// context), what the boxes in view asked of the session this frame, and what was asked of the thread, by
    /// key: its generation and whether the value had a picture.
    pub thumbs: Option<crate::thumbs::Thumbs>,
    pub thumb_asks: Vec<ThumbAsk>,
    pub thumb_sent: HashMap<crate::thumbs::Key, (u64, bool)>,
}

/// A picture a box in view wants: the node (by its id in the scope) and the output, and the key of the picture
/// (the scope's path and the node's id, the output).
#[derive(Debug, Clone)]
pub struct ThumbAsk {
    pub node: String,
    pub port: String,
    pub key: crate::thumbs::Key,
}

/// The pointer rests this long (seconds) before the connection under it is looked for.
const WIRE_REST: f32 = 0.3;

/// An output a connection under the pointer comes from: where its value is kept (`node` is the place, `group/node`
/// inside a group; a model input's name for a `source`), the port, its type, and whether the node ran since the
/// last change of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct WireAsk {
    pub node: String,
    pub port: String,
    pub ty: Type,
    pub source: bool,
    pub fresh: bool,
    /// The tooltip's first line: the port's name, or for a connection where it goes ("a.out → b.input").
    pub head: String,
    /// A word after the type, weak ("needed", "optional"); empty for none.
    pub extra: String,
    /// What can be done with it, a last line in small weak letters; empty for none.
    pub hint: String,
    /// Whether a value flows there (an input not connected has none to tell about).
    pub carries: bool,
}

/// What a port or a connection carries, as the last run left it.
#[derive(Debug, Clone, PartialEq)]
pub enum Carried {
    /// What the value is ([`crate::value_shape::describe`]).
    Shape(String),
    /// A value is kept, but the model changed since it was made.
    Stale,
    /// No value yet.
    Nothing,
}

/// A text with its first letter in capital.
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The inputs of a node a connection may go to, offered where it was let go.
#[derive(Debug, Clone)]
struct Pick {
    reference: String,
    node: String,
    ports: Vec<(String, Type)>,
    at: Pos2,
}

/// A setting of a box being edited: its node, its name and the scope they are of; what edits it.
#[derive(Debug, Clone)]
struct SettingEdit {
    node: String,
    name: String,
    path: Vec<String>,
    how: Editing,
}

#[derive(Debug, Clone)]
enum Editing {
    /// A field over the value: the text as typed, the text it began as, the default (the hint), and whether it was
    /// given the focus yet.
    Text { text: String, init: String, hint: String, focused: bool },
    /// A list under the row: the values to choose from ("default" first when the setting is optional), the
    /// current one (empty: the default).
    Choice { options: Vec<String>, current: String },
}

/// A setting's value as the Node pane's field shows it: a text as it is, another value as JSON; empty when not given.
fn value_in_field(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(t)) => t.clone(),
        Some(v) => v.to_string(),
        None => String::new(),
    }
}

/// What a click on the `k`th row of settings of a box does: the action of a yes or no (turned over), or the editor
/// the others open (none for a setting the box does not edit: [`Kind::Complex`]).
fn start_edit(
    b: &BoxAt,
    k: usize,
    nodes: &[Node],
    r: &Registry,
    path: &[String],
) -> Option<Result<Action, SettingEdit>> {
    let row = b.settings.rows.get(k).filter(|row| row.kind != Kind::Complex)?;
    let n = nodes.iter().find(|n| n.id == b.key)?;
    let spec = r.sig(&n.op)?.params.iter().find(|p| p.name == row.name)?;
    let given = n.params.get(&spec.name);
    let how = match row.kind {
        Kind::Bool => {
            // (not given: the opposite of its default; a value that is no yes or no: set to yes)
            let now = match given {
                Some(serde_json::Value::Bool(b)) => *b,
                Some(_) => false,
                None => crate::node_view::default_of(&spec.doc) == "true",
            };
            return Some(Ok(Action::SetParam {
                node: n.id.clone(),
                name: spec.name.clone(),
                text: (!now).to_string(),
            }));
        }
        Kind::Choice => {
            let mut options = Vec::new();
            if !spec.required {
                options.push("default".to_string());
            }
            options.extend(spec.choices.iter().cloned());
            Editing::Choice { options, current: value_in_field(given) }
        }
        Kind::File => {
            return Some(Ok(Action::ChoosePath { node: n.id.clone(), name: spec.name.clone(), folder: false }));
        }
        _ => {
            let init = value_in_field(given);
            Editing::Text { text: init.clone(), init, hint: crate::node_view::default_of(&spec.doc), focused: false }
        }
    };
    Some(Err(SettingEdit { node: n.id.clone(), name: spec.name.clone(), path: path.to_vec(), how }))
}

impl EditorState {
    /// Tell about the port or connection the pointer rests on, in a tooltip at the pointer (the canvas's own): the
    /// port's shape and name in its type's colour with what the value is, under it what it holds (or that it has
    /// not run yet), and last a hint.
    pub fn flow_tooltip(&self, ask: &WireAsk, carried: &Carried) {
        let Some(r) = &self.canvas_resp else { return };
        r.clone().on_hover_ui_at_pointer(|ui| {
            ui.set_max_width(ui.spacing().tooltip_width);
            let v = ui.visuals().clone();
            let weak = v.weak_text_color();
            let colour = type_colour(ask.ty, v.dark_mode).unwrap_or(weak);
            // (a value that is told: its kind leads the first line, the rest is the second)
            let (kind, rest) = match carried {
                Carried::Shape(t) if ask.carries => match t.split_once(" · ") {
                    Some((k, rest)) => (k.to_string(), Some(rest.to_string())),
                    None => (capital(ask.ty.name()), Some(t.clone())),
                },
                _ => (capital(ask.ty.name()), None),
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (g, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_port(ui.painter(), ask.ty, g.center(), PORT, colour);
                ui.label(egui::RichText::new(&ask.head).monospace().strong().color(colour));
                let mut tail = kind;
                if !ask.extra.is_empty() {
                    tail = format!("{tail} · {}", ask.extra);
                }
                ui.label(egui::RichText::new(tail).color(weak));
            });
            if ask.carries {
                match (carried, rest) {
                    (Carried::Shape(_), Some(rest)) => {
                        ui.label(egui::RichText::new(rest).color(v.text_color()));
                    }
                    (Carried::Stale, _) => {
                        ui.label(egui::RichText::new(t!("changed since the last run")).color(weak).italics());
                    }
                    _ => {
                        ui.label(egui::RichText::new(t!("not run yet")).color(weak).italics());
                    }
                }
            }
            if !ask.hint.is_empty() {
                ui.label(egui::RichText::new(&ask.hint).color(weak).size(11.0));
            }
        });
    }

    /// Unfold a node's optional inputs, or fold them.
    pub fn toggle_fold(&mut self, node: &str) {
        if !self.unfolded.remove(node) {
            self.unfolded.insert(node.to_string());
        }
        self.folds += 1;
    }

    /// The boxes of the nodes `ids` as the scene has them (graph units); those it has not left out.
    pub fn rects_of(&self, ids: &[String]) -> Vec<(String, Rect)> {
        let Some(s) = &self.scene else { return Vec::new() };
        ids.iter().filter_map(|k| s.index.get(k).map(|&i| (k.clone(), s.boxes[i].rect))).collect()
    }

    /// The area of a box's picture (graph units) and the output it shows, if the box has one.
    pub fn thumb_of(&self, node: &str) -> Option<(Rect, String)> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        Some((b.thumb_rect()?, b.outputs[b.thumb?].0.clone()))
    }

    /// The generation of the picture made of a node's output (top level), when it is.
    pub fn thumb_made(&self, node: &str, port: &str) -> Option<u64> {
        self.thumbs.as_ref()?.generation(&(node.to_string(), port.to_string()))
    }

    /// Whether a picture is still being made.
    pub fn thumbs_busy(&self) -> bool {
        self.thumbs.as_ref().is_some_and(|t| t.busy())
    }

    /// Build the scene again at the next frame (the wires from the copies of an input's box: the nearest, after
    /// something moved).
    pub fn rebuild(&mut self) {
        self.folds += 1;
    }

    /// Fit the graph in the view at the next frame.
    pub fn fit(&mut self) {
        self.fit = true;
    }

    /// Look at the scope shown from a camera: the graph's origin at `pan` from the canvas's corner, `zoom`
    /// points per unit.
    pub fn look(&mut self, pan: Vec2, zoom: f32) {
        self.cameras.insert(self.path.clone(), Camera { pan, zoom });
    }

    /// The zoom of the scope shown.
    pub fn zoom(&self) -> f32 {
        self.cameras.get(&self.path).map_or(1.0, |c| c.zoom)
    }

    /// Whether the view is zooming in or out of a group.
    pub fn moving(&self) -> bool {
        self.transit.is_some()
    }

    /// The generation of the shapes the GPU was last given (no two editors share one).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The boxes of the scene shown (what the scope reads, then its nodes).
    pub fn boxes(&self) -> usize {
        self.scene.as_ref().map_or(0, |s| s.boxes.len())
    }

    /// The wire into a node's input as it is drawn (graph units), sampled: through its reroute points, or bent
    /// around the boxes it would cross, else the plain curve. None when it is not on the canvas.
    pub fn wire(&self, node: &str, port: &str) -> Option<Vec<Pos2>> {
        let s = self.scene.as_ref()?;
        (0..s.edges.len()).find(|&e| s.wire_into(e) == (node.to_string(), port.to_string())).map(|e| s.path(e))
    }

    /// The waypoints a wire is bent through around the boxes, none when it is plain or has points of its own.
    pub fn bends(&self, node: &str, port: &str) -> usize {
        let Some(s) = self.scene.as_ref() else { return 0 };
        (0..s.edges.len())
            .find(|&e| s.wire_into(e) == (node.to_string(), port.to_string()))
            .map_or(0, |e| if s.edges[e].via.is_empty() { s.edges[e].bend.len() } else { 0 })
    }

    /// Where a point of the graph is on the screen, as the canvas was last drawn.
    /// The camera on the scope shown (none before it was drawn).
    pub fn camera(&self) -> Option<Camera> {
        self.cameras.get(&self.path).copied()
    }

    /// The camera on the scope shown set (a view kept put back): not fitted to the nodes then.
    pub fn set_camera(&mut self, pan: Vec2, zoom: f32) {
        self.cameras.insert(self.path.clone(), Camera { pan, zoom: zoom.clamp(0.02, 8.0) });
        self.fit = false;
    }

    pub fn screen_at(&self, p: Pos2) -> Option<Pos2> {
        self.on_screen(p)
    }

    fn on_screen(&self, p: Pos2) -> Option<Pos2> {
        let cam = self.cameras.get(&self.path)?;
        Some(self.rect?.min + cam.pan + p.to_vec2() * cam.zoom)
    }

    /// The node nearest a node in a direction (a unit vector, y down), among the nodes of the scope shown: within
    /// 60 degrees of it, the nearest by distance, sideways steps counting double; the first node (top left) when
    /// none is given.
    pub fn neighbour(&self, from: Option<&str>, dir: Vec2) -> Option<String> {
        let s = self.scene.as_ref()?;
        let nodes = || s.boxes.iter().filter(|b| !b.source);
        let Some(at) = from.and_then(|f| s.index.get(f)).map(|&i| s.boxes[i].rect.center()) else {
            return nodes()
                .min_by(|a, b| (a.rect.min.y + a.rect.min.x).total_cmp(&(b.rect.min.y + b.rect.min.x)))
                .map(|b| b.key.clone());
        };
        nodes()
            .filter(|b| Some(b.key.as_str()) != from)
            .filter_map(|b| {
                let d = b.rect.center() - at;
                let along = d.dot(dir);
                let across = (d - dir * along).length();
                (along > 0.0 && across <= along * 1.732).then(|| (along + 2.0 * across, b.key.clone()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, k)| k)
    }

    /// Where the canvas was drawn last.
    pub fn canvas(&self) -> Option<Rect> {
        self.rect
    }

    /// Where the minimap was drawn last (none when it was not shown).
    pub fn minimap(&self) -> Option<Rect> {
        self.mini
    }

    /// The point of the graph (graph units) at a point of the screen over the canvas.
    pub fn graph_at(&self, p: Pos2) -> Option<Pos2> {
        let rect = self.rect.filter(|r| r.contains(p))?;
        let cam = self.cameras.get(&self.path)?;
        Some(((p - rect.min - cam.pan) / cam.zoom).to_pos2())
    }

    /// The node of the scope shown under a point of the screen, as it was last drawn (the camera on its way
    /// included): its id and operator. None for the background and for what the scope reads.
    pub fn node_at(&self, p: Pos2) -> Option<(String, String)> {
        let rect = self.rect.filter(|r| r.contains(p))?;
        let cam = self.drawn.or_else(|| self.cameras.get(&self.path).copied())?;
        let w = ((p - rect.min - cam.pan) / cam.zoom).to_pos2();
        let scene = self.scene.as_ref()?;
        let b = scene.boxes.get(match scene.hit(w, 0.0)? {
            Hit::Output(i, _)
            | Hit::Input(i, _)
            | Hit::Socket(i, _)
            | Hit::Edge(i)
            | Hit::Head(i)
            | Hit::Fold(i)
            | Hit::Settings(i)
            | Hit::Body(i) => i,
        })?;
        (!b.source).then(|| (b.key.clone(), b.op.clone()))
    }

    /// Centre the camera on a node of the scope shown at the next frame (the scene of a scope just entered is not
    /// built yet).
    pub fn centre_on(&mut self, node: &str) {
        self.centre = Some(node.to_string());
    }

    /// Frame the nodes selected at the next frame, gliding, as F does (instead of a centring asked before).
    pub fn frame(&mut self) {
        self.centre = None;
        self.framing = true;
    }

    /// Keep a node in view: the camera moved just enough that its box is on the canvas (with a margin).
    pub fn reveal(&mut self, node: &str) {
        let (Some(s), Some(rect)) = (self.scene.as_ref(), self.rect) else { return };
        let Some(&i) = s.index.get(node) else { return };
        let b = s.boxes[i].rect;
        let Some(cam) = self.cameras.get_mut(&self.path) else { return };
        let (min, max) =
            (rect.min + cam.pan + b.min.to_vec2() * cam.zoom, rect.min + cam.pan + b.max.to_vec2() * cam.zoom);
        let inner = rect.shrink(40.0);
        let mut shift = Vec2::ZERO;
        if min.x < inner.min.x {
            shift.x = inner.min.x - min.x;
        } else if max.x > inner.max.x {
            shift.x = (inner.max.x - max.x).max(inner.min.x - min.x);
        }
        if min.y < inner.min.y {
            shift.y = inner.min.y - min.y;
        } else if max.y > inner.max.y {
            shift.y = (inner.max.y - max.y).max(inner.min.y - min.y);
        }
        cam.pan += shift;
    }

    /// Where a node's header is on the screen (as last drawn).
    pub fn screen_of(&self, node: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(if b.is_card() { b.shown().center() } else { b.head().center() })
    }

    /// Where a node's card is on the screen (as last drawn); none when it is drawn whole (from a zoom of 0.6).
    pub fn screen_card_of(&self, node: &str) -> Option<Rect> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        let r = b.shown();
        b.is_card().then_some(())?;
        Some(Rect::from_min_max(self.on_screen(r.min)?, self.on_screen(r.max)?))
    }

    /// Where a node's box is on the screen now: from the camera drawn (a glide on its way included), as
    /// [`EditorState::node_at`] finds nodes.
    pub fn drawn_rect_of(&self, node: &str) -> Option<Rect> {
        let (s, rect) = (self.scene.as_ref()?, self.rect?);
        let cam = self.drawn.or_else(|| self.cameras.get(&self.path).copied())?;
        let b = s.boxes[*s.index.get(node)?].rect;
        let at = |p: Pos2| rect.min + cam.pan + p.to_vec2() * cam.zoom;
        Some(Rect::from_min_max(at(b.min), at(b.max)))
    }

    /// Where a node's box is on the screen (as last drawn).
    pub fn screen_rect_of(&self, node: &str) -> Option<Rect> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        Some(Rect::from_min_max(self.on_screen(b.rect.min)?, self.on_screen(b.rect.max)?))
    }

    /// The width of a node's box (graph units) and the width its texts need.
    pub fn width_of(&self, node: &str) -> Option<(f32, f32)> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        Some((b.rect.width(), b.fitted))
    }

    /// Where a node's output port is on the screen.
    pub fn screen_of_output(&self, node: &str, port: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(b.output_at(b.outputs.iter().position(|(p, _)| p == port)?))
    }

    /// The key of the box a node's input is wired from in the scene (a box of an input of the model: the first or
    /// one of its copies, `$land#2`), if it is.
    pub fn wired_from(&self, node: &str, port: &str) -> Option<String> {
        let s = self.scene.as_ref()?;
        let to = *s.index.get(node)?;
        let k = s.boxes[to].inputs.iter().position(|p| p.name == port)?;
        s.edges.iter().find(|e| e.to == (to, k)).map(|e| s.boxes[e.from.0].key.clone())
    }

    /// Where the row that folds or unfolds a node's optional inputs is on the screen.
    pub fn screen_of_fold(&self, node: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(b.fold()?.center())
    }

    /// The settings a node's box shows (as the scene was last made).
    pub fn settings_of(&self, node: &str) -> Option<&SettingRows> {
        let s = self.scene.as_ref()?;
        Some(&s.boxes[*s.index.get(node)?].settings)
    }

    /// Where a node's row of the setting `name` is on the screen.
    pub fn screen_of_setting(&self, node: &str, name: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(b.setting_row(b.settings.rows.iter().position(|r| r.name == name)?).center())
    }

    /// Where the place of a node's picture is on the screen (its middle).
    pub fn screen_of_thumb(&self, node: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        self.on_screen(s.boxes[*s.index.get(node)?].thumb_rect()?.center())
    }

    /// Where the file a node's box names in its foot is on the screen (its middle).
    pub fn screen_of_foot(&self, node: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        self.on_screen(s.boxes[*s.index.get(node)?].foot()?.center())
    }

    /// Where the gear of a node's box is on the screen.
    pub fn screen_of_gear(&self, node: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(b.gear().center())
    }

    /// Where the row that unfolds or folds a node's settings is on the screen.
    pub fn screen_of_more_settings(&self, node: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(b.more_settings()?.center())
    }

    /// Where the socket of a node's row of the setting `name` is on the screen.
    pub fn screen_of_socket(&self, node: &str, name: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(b.setting_at(b.settings.rows.iter().position(|r| r.name == name)?))
    }

    /// The key of the box the wire into a node's setting comes from, and where its two ends are on the screen
    /// (from the output, to the socket), if the setting reads a value the scene draws a wire for.
    pub fn setting_wire(&self, node: &str, name: &str) -> Option<(String, Pos2, Pos2)> {
        let s = self.scene.as_ref()?;
        let to = *s.index.get(node)?;
        let k = s.boxes[to].settings.rows.iter().position(|r| r.name == name)?;
        let w = s.setting_wires.iter().position(|w| w.to == (to, k))?;
        let route = s.setting_route(w);
        let (a, z) = (*route.first()?, *route.last()?);
        Some((s.boxes[s.setting_wires[w].from.0].key.clone(), self.on_screen(a)?, self.on_screen(z)?))
    }

    /// The wire into a node's setting as it is drawn (graph units), sampled: through its reroute points, or bent
    /// around the boxes it would cross, else the plain curve.
    pub fn setting_wire_path(&self, node: &str, name: &str) -> Option<Vec<Pos2>> {
        let s = self.scene.as_ref()?;
        let to = *s.index.get(node)?;
        let k = s.boxes[to].settings.rows.iter().position(|r| r.name == name)?;
        let w = s.setting_wires.iter().position(|w| w.to == (to, k))?;
        Some(wire_path(&s.setting_route(w)))
    }

    /// How many wires of settings reading a value the scene draws.
    pub fn setting_wires(&self) -> usize {
        self.scene.as_ref().map_or(0, |s| s.setting_wires.len())
    }

    /// Where a node's input port is on the screen.
    pub fn screen_of_input(&self, node: &str, port: &str) -> Option<Pos2> {
        let s = self.scene.as_ref()?;
        let b = &s.boxes[*s.index.get(node)?];
        self.on_screen(b.input_at(b.inputs.iter().position(|p| p.name == port)?))
    }
}

/// An input port: its name, type, whether the operator needs it and whether something feeds it. A port of no
/// name is the place of a new input, at the bottom of a node whose operator takes any (`stack.of`'s maps).
struct Port {
    name: String,
    ty: Type,
    required: bool,
    connected: bool,
    /// The type of the output that feeds it, once the scene knows the wires (a port of a type of no colour of its
    /// own is drawn as what flows in).
    flow: Option<Type>,
}

/// A box of the canvas: a node, or something its scope reads (on the left, one output).
struct BoxAt {
    key: String,
    /// What its header names it ([`title`]; a model input's name).
    title: String,
    op: String,
    /// What its operator is of (its icon and the colour of its band).
    family: crate::family::Family,
    /// What it names under its id ([`op_label`]).
    label: String,
    /// graph units
    rect: Rect,
    /// The width its texts need (it is never narrower).
    fitted: f32,
    inputs: Vec<Port>,
    outputs: Vec<(String, Type)>,
    source: bool,
    container: bool,
    /// The nodes in its body, for a container.
    inside: usize,
    note: Option<String>,
    /// The file it reads or writes (a node's `path`, a model input's), named in the row at its bottom.
    file: Option<String>,
    /// Its optional inputs not shown, and whether they are unfolded (shown, the row then folds them).
    folded: Vec<(String, Type)>,
    unfolded: bool,
    /// The rows of its ports (its inputs and the row that folds the optional ones, or its outputs), above its
    /// settings.
    rows: usize,
    /// Its settings, under its ports (the row that unfolds the others after them).
    settings: SettingRows,
    /// Turned off (its inputs passed on): drawn faint.
    bypass: bool,
    /// Its result frozen (kept on disk, used instead of running it): a mark at its top left.
    frozen: bool,
    /// The type of the output that feeds each setting row that reads a value (by row).
    setting_flow: Vec<(usize, Type)>,
    /// The output whose picture its box has an area for ([`thumb_output`], when the option is on).
    thumb: Option<usize>,
    /// The zoom it is drawn as a card at (under [`PORTS_FROM`]: its wires end at the card's sides, it is hit as the
    /// card), 0 when drawn whole. Set by the scene as the camera moves ([`Scene::set_zoom`]).
    far: Cell<f32>,
}

impl BoxAt {
    /// Whether it is drawn as a card.
    fn is_card(&self) -> bool {
        self.far.get() > 0.0
    }

    /// What of it is drawn and hit: its box, or its card.
    fn shown(&self) -> Rect {
        if self.is_card() { card(self.rect, self.far.get()) } else { self.rect }
    }

    /// The type its input `i` is drawn as: the one that flows in when it is connected (and has a colour), else
    /// its own.
    fn input_type(&self, i: usize) -> Type {
        let p = &self.inputs[i];
        p.flow.filter(|t| p.connected && type_colour(*t, true).is_some()).unwrap_or(p.ty)
    }

    /// The same for the socket of the setting row `k` (`feed` is the type it takes).
    fn setting_type(&self, k: usize, feed: Type) -> Type {
        let flow = self.setting_flow.iter().find(|(r, _)| *r == k).map(|(_, t)| *t);
        flow.filter(|t| type_colour(*t, true).is_some()).unwrap_or(feed)
    }
}

/// The name of a file short enough for a box's row: its name without its folder, cut in the middle (the end kept,
/// with the extension) when longer than `max` characters.
pub(crate) fn file_label(path: &str, max: usize) -> String {
    let name = path.rsplit(['/', '\\']).find(|p| !p.is_empty()).unwrap_or(path);
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max {
        return name.to_string();
    }
    let tail = (max / 3).max(1);
    let head = max.saturating_sub(tail + 1);
    chars[..head].iter().chain(['…'].iter()).chain(chars[chars.len() - tail..].iter()).collect()
}

impl BoxAt {
    /// What a connection from an output refers to.
    fn reference(&self, k: usize) -> String {
        if self.source {
            editor::base_ref(&self.key).to_string()
        } else {
            format!("{}.{}", self.key, self.outputs[k].0)
        }
    }

    fn input_at(&self, i: usize) -> Pos2 {
        if self.is_card() {
            return Pos2::new(self.rect.left(), self.rect.center().y);
        }
        Pos2::new(self.rect.left(), self.rect.top() + HEAD + (i as f32 + 0.5) * ROW)
    }

    fn output_at(&self, i: usize) -> Pos2 {
        if self.is_card() {
            Pos2::new(self.rect.right(), self.rect.center().y)
        } else if self.source {
            Pos2::new(self.rect.right(), self.rect.top() + HEAD)
        } else {
            Pos2::new(self.rect.right(), self.rect.top() + HEAD + (i as f32 + 0.5) * ROW)
        }
    }

    fn head(&self) -> Rect {
        Rect::from_min_size(self.rect.min, Vec2::new(self.rect.width(), HEAD))
    }

    /// The icon of its family before its name (by arithmetic: no search).
    fn icon(&self) -> Rect {
        Rect::from_min_size(self.rect.min + Vec2::new(4.0, 2.0), Vec2::new(ICON_W, 22.0))
    }

    /// The gear at the right end of the line of its operator (by arithmetic: no search).
    fn gear(&self) -> Rect {
        Rect::from_center_size(
            Pos2::new(self.rect.right() - GEAR / 2.0 - 2.0, self.rect.top() + 27.5),
            Vec2::new(GEAR, 16.0),
        )
    }

    /// The row that folds or unfolds its optional inputs, under its inputs, if it has optional inputs.
    fn fold(&self) -> Option<Rect> {
        if self.folded.is_empty() && !self.unfolded {
            return None;
        }
        let y = self.rect.top() + HEAD + self.inputs.len() as f32 * ROW;
        Some(Rect::from_min_size(Pos2::new(self.rect.left(), y), Vec2::new(self.rect.width() * 0.6, ROW)))
    }

    /// Where its first row of settings begins: under its ports and the line over them.
    fn settings_top(&self) -> f32 {
        self.rect.top() + HEAD + self.rows as f32 * ROW + SEP
    }

    /// The line over its settings, if it shows some (its y).
    fn settings_line(&self) -> Option<f32> {
        (self.settings.count() > 0).then(|| self.rect.top() + HEAD + self.rows as f32 * ROW + 2.0)
    }

    /// Where its `k`th row of settings is (the row that unfolds the others after the last).
    fn setting_row(&self, k: usize) -> Rect {
        let y = self.settings_top() + k as f32 * ROW;
        Rect::from_min_size(Pos2::new(self.rect.left(), y), Vec2::new(self.rect.width(), ROW))
    }

    /// Where the socket of its `k`th row of settings is: at its left edge, as a port, in the middle of the row.
    fn setting_at(&self, k: usize) -> Pos2 {
        if self.is_card() {
            return Pos2::new(self.rect.left(), self.rect.center().y);
        }
        Pos2::new(self.rect.left(), self.settings_top() + (k as f32 + 0.5) * ROW)
    }

    /// Which of its rows of settings (not the one that unfolds the others) a point of the graph is on: by
    /// arithmetic, no search.
    fn row_at(&self, p: Pos2) -> Option<usize> {
        let k = (p.y - self.settings_top()) / ROW;
        (k >= 0.0 && p.x >= self.rect.left() && p.x <= self.rect.right())
            .then_some(k as usize)
            .filter(|&k| k < self.settings.rows.len())
    }

    /// The row of settings a height of the graph is on (any x), by arithmetic.
    fn settings_row_near(&self, y: f32) -> Option<usize> {
        let k = (y - self.settings_top()) / ROW;
        (k >= 0.0).then_some(k as usize).filter(|&k| k < self.settings.rows.len())
    }

    /// The row that unfolds its other settings, or folds them again, if it has some.
    fn more_settings(&self) -> Option<Rect> {
        (self.settings.folded > 0).then(|| self.setting_row(self.settings.rows.len()))
    }

    /// The area of its result's picture, if it has one: under its last row, inside its padding.
    fn thumb_rect(&self) -> Option<Rect> {
        self.thumb?;
        let settings = if self.settings.count() > 0 { SEP + self.settings.count() as f32 * ROW } else { 0.0 };
        let top = self.rect.top() + HEAD + self.rows as f32 * ROW + settings + THUMB_GAP;
        Some(Rect::from_min_size(
            Pos2::new(self.rect.left() + PAD, top),
            Vec2::new((self.rect.width() - 2.0 * PAD).max(0.0), THUMB_H),
        ))
    }

    /// The row naming its file, if it has one.
    fn foot(&self) -> Option<Rect> {
        self.file.as_ref()?;
        Some(Rect::from_min_max(Pos2::new(self.rect.left(), self.rect.bottom() - FOOT), self.rect.max))
    }

    /// Whether the foot of the box names a file a click chooses again (a file operator's `path`, given).
    fn foot_picks(&self) -> bool {
        !self.source && self.file.is_some() && is_file_path(&self.op, "path")
    }

    /// Whether the box asks for its file: a file operator whose `path` must be given and is not (its row says so).
    fn needs_path(&self) -> bool {
        !self.source
            && self.file.is_none()
            && self.settings.rows.iter().any(|r| r.name == "path" && r.kind == Kind::File && r.value == CHOOSE)
    }

    /// What the dialog of its file asks for, in a few words (`image`: the picture's place says "the image" of a
    /// raster).
    fn path_hint(&self, image: bool) -> &'static str {
        if crate::node_view::writes_path(&self.op) {
            "click to choose where to write it"
        } else if image && self.op.starts_with("raster.") {
            "click to choose the image"
        } else {
            "click to choose the file"
        }
    }

    /// The type of what it gives first, for a box of data (its colour marks the box): a model's input, a node that
    /// reads or writes, makes a stack or a table of its inputs, or plots; none for the others (the functions).
    fn tint(&self) -> Option<Type> {
        let op = self.op.as_str();
        let data = self.source
            || op.ends_with(".read")
            || op.ends_with(".write")
            || op.starts_with("stack.")
            || op.starts_with("view.")
            || op == "table.of";
        if data { self.outputs.first().map(|(_, t)| *t) } else { None }
    }
}

/// What is under a point.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Output(usize, usize),
    Input(usize, usize),
    /// The socket of a row of settings that may read another value (box, row).
    Socket(usize, usize),
    /// A node's right edge, which resizes it.
    Edge(usize),
    Head(usize),
    /// The row that folds or unfolds a node's optional inputs.
    Fold(usize),
    /// The row that unfolds or folds a node's settings.
    Settings(usize),
    Body(usize),
}

/// Where a node dragged over a connection goes in it ([`Scene::insertion`]): the connection, what it carries, the
/// node's input and output that fit, what the connection fed.
#[derive(Debug, Clone, PartialEq)]
struct Insert {
    edge: usize,
    from: String,
    input: String,
    out: String,
    to: String,
    to_port: String,
}

/// A connection: from a box's output to a box's input, through the reroute points the model keeps for it (`via`,
/// graph units), else the waypoints that take it around the boxes it would cross (`bend`).
struct EdgeAt {
    from: (usize, usize),
    to: (usize, usize),
    via: Vec<Pos2>,
    bend: Vec<Pos2>,
    colour: [u8; 4],
}

/// A setting that reads another value: a wire from a box's output (box, output) to the socket of the setting's
/// row (box, row), bent around the boxes like a connection. Kept apart from the connections: a wire into an input
/// is found, taken off and rewired by (box, input), and a setting has no such place; it follows the boxes by the
/// same paths.
struct SettingWire {
    from: (usize, usize),
    to: (usize, usize),
    /// The reroute points the model keeps for it (under [`crate::editor::setting_wire`]), else the bends.
    via: Vec<Pos2>,
    bend: Vec<Pos2>,
    colour: [u8; 4],
}

/// How far a wire bent around a box keeps from it (graph units).
const AROUND: f32 = 18.0;
/// The points a wire's curve is sampled at, per piece.
const SAMPLES: usize = 24;

/// The cubic curve of a wire piece between two points, leaving and arriving horizontally (as the GPU draws it).
/// The width of the box of a group's output, drawn at the right of its nodes (graph units).
const OUTPUT_W: f32 = 120.0;

/// The edge of the open scope where a connection let go makes an output of the group (on the screen).
fn group_zone(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.right() - 84.0, rect.top() + 40.0),
        Pos2::new(rect.right() - 6.0, rect.bottom() - 40.0),
    )
}

fn wire_curve(a: Pos2, b: Pos2) -> [Pos2; 4] {
    let dx = ((b.x - a.x).abs() * 0.5).max(30.0);
    [a, a + Vec2::new(dx, 0.0), b - Vec2::new(dx, 0.0), b]
}

/// How many pieces the straight curve of a wire is cut in to look for the boxes it crosses (`detour_between`).
const DETOUR_PIECES: usize = 48;

/// Whether a box at `r` can change the detour of the wire from `p0` to `p3`: whether one of the points
/// `detour_between` looks at on its straight curve is within 4 of `r`. The same answer as looking at each, but
/// found by halving: the curve runs one way in x and in y, so the points between two of them are inside the
/// rectangle of the two. A wire running backwards or short is always said to (its detour is empty at once anyway).
fn passes(p0: Pos2, p3: Pos2, r: Rect) -> bool {
    if p3.x - p0.x < 4.0 * AROUND {
        return true;
    }
    let curve = wire_curve(p0, p3);
    let r = r.expand(4.0);
    // (the points `from..=to` of the curve, `a` and `b` the first and the last of them)
    fn look(curve: &[Pos2; 4], r: Rect, from: usize, to: usize, a: Pos2, b: Pos2) -> bool {
        if !Rect::from_two_pos(a, b).expand(0.01).intersects(r) {
            return false;
        }
        if to - from <= 1 {
            return [(from, a), (to, b)].iter().any(|&(k, q)| (1..DETOUR_PIECES).contains(&k) && r.contains(q));
        }
        let mid = (from + to) / 2;
        let q = bezier_at(curve, mid as f32 / DETOUR_PIECES as f32);
        look(curve, r, from, mid, a, q) || look(curve, r, mid, to, q, b)
    }
    look(&curve, r, 0, DETOUR_PIECES, p0, p3)
}

/// The point of a cubic curve at `t`.
fn bezier_at(c: &[Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    (c[0].to_vec2() * (u * u * u)
        + c[1].to_vec2() * (3.0 * u * u * t)
        + c[2].to_vec2() * (3.0 * u * t * t)
        + c[3].to_vec2() * (t * t * t))
        .to_pos2()
}

/// A wire drawn through `route` (its output, its waypoints, its input), as a chain of curves, sampled: each piece
/// `SAMPLES` points after the first.
fn wire_path(route: &[Pos2]) -> Vec<Pos2> {
    let mut out = Vec::with_capacity(route.len() * SAMPLES + 1);
    for (k, w) in route.windows(2).enumerate() {
        let c = wire_curve(w[0], w[1]);
        let from = if k == 0 { 0 } else { 1 };
        out.extend((from..=SAMPLES).map(|i| bezier_at(&c, i as f32 / SAMPLES as f32)));
    }
    out
}

/// The distance of a point to a segment.
fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 <= f32::EPSILON { 0.0 } else { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

/// The colours of a group's box: its border, its header, and the accent as ink (the stack icon and its count) on
/// the box's fill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupLook {
    pub border: Color32,
    pub head: Color32,
    pub ink: Color32,
}

/// A group's colours over the node `fill` and the `canvas`, its `border` before the accent (what a node has), the
/// theme's `accent` and its `strong` text. The dark themes: the accent mixed in, as it always was. The light ones: the
/// same mixes washed out, so the border and the header darken until they read at 3:1 on the canvas, the title in
/// `strong` at 4.5:1 on the header, and the accent as ink at 4.5:1 on the fill.
pub fn group_look(
    dark: bool,
    fill: Color32,
    border: Color32,
    accent: Color32,
    canvas: Color32,
    strong: Color32,
) -> GroupLook {
    let mixed = border.lerp_to_gamma(accent, 0.75);
    if dark {
        return GroupLook { border: mixed, head: fill.lerp_to_gamma(accent, 0.22), ink: accent };
    }
    use crate::theme::{contrast, readable};
    // (the fill mixed toward the accent; an accent too light for the canvas, as a light orange, then darkened)
    let head = (8..=40)
        .map(|k| fill.lerp_to_gamma(accent, k as f32 / 40.0))
        .chain((1..=20).map(|k| accent.lerp_to_gamma(Color32::BLACK, k as f32 / 40.0)))
        .find(|h| contrast(*h, canvas) >= 3.05 && contrast(strong, *h) >= 4.5)
        .unwrap_or(accent);
    GroupLook {
        border: readable(mixed.lerp_to_gamma(accent, 0.5), canvas, 3.05),
        head,
        ink: readable(accent, fill, 4.5),
    }
}

/// What a box is made of: its fill, its border and the border's width (a node turned off faint, its border the
/// warning's colour; a failed one's the error's).
fn box_look(b: &BoxAt, state: Option<NodeStatus>, v: &egui::Visuals) -> (Color32, Color32, f32) {
    let fill = if b.source { v.faint_bg_color } else { v.widgets.inactive.bg_fill };
    let fill = if b.bypass { fill.gamma_multiply(0.45) } else { fill };
    let stroke = v.widgets.noninteractive.bg_stroke.color;
    let (border, width) = match state {
        Some(NodeStatus::Failed) => (v.error_fg_color, 1.5),
        _ if b.bypass => (v.warn_fg_color, 1.5),
        _ => (stroke, 1.0),
    };
    (fill, border, width)
}

/// The rectangles the GPU draws of a box: the box, its header's colour, the line over its file, its ports and the
/// light of its state.
fn box_rects(b: &BoxAt, state: Option<NodeStatus>, v: &egui::Visuals, colours: bool) -> Vec<RectInstance> {
    let mut rects = Vec::with_capacity(4 + b.inputs.len() + b.outputs.len());
    let stroke = v.widgets.noninteractive.bg_stroke.color;
    let (fill, border, width) = box_look(b, state, v);
    let radius = crate::theme::shape().node_radius;
    // a group: two cards behind its box, peeking out under it (a stack of nodes), its border and header in the
    // accent
    let group = b.op == terraflux_graph::GROUP;
    let accent = crate::theme::accent();
    let look = group_look(v.dark_mode, fill, border, accent, crate::theme::canvas(), v.strong_text_color());
    let (border, width) =
        if group && state != Some(NodeStatus::Failed) && !b.bypass { (look.border, 1.5) } else { (border, width) };
    if group {
        for k in [2.0, 1.0] {
            let (card, edge) = (fill.lerp_to_gamma(accent, 0.05 * k), border.gamma_multiply(0.35 + 0.25 * (3.0 - k)));
            let (min, size) =
                ([b.rect.min.x + 7.0 * k, b.rect.min.y + 5.0 * k], [b.rect.width() - 14.0 * k, b.rect.height()]);
            rects.push(RectInstance::new(min, size, radius, card, edge, 1.0));
        }
    }
    rects.push(RectInstance::new(b.rect.min.into(), b.rect.size().into(), radius, fill, border, width));
    if group {
        let head = b.head().shrink(2.0);
        rects.push(RectInstance::new(
            head.min.into(),
            head.size().into(),
            radius - 1.0,
            look.head,
            Color32::TRANSPARENT,
            0.0,
        ));
    }
    // a node of data's header in the colour of the type it gives (a map's blue, vectors' pink...), when
    // asked: what flows from it at a glance
    if let Some(c) = b.tint().filter(|_| colours).and_then(|t| type_colour(t, v.dark_mode)) {
        let tint = fill.lerp_to_gamma(c, if v.dark_mode { 0.22 } else { 0.18 });
        let head = b.head().shrink(2.0);
        let r = radius - 1.0;
        rects.push(RectInstance::new(head.min.into(), head.size().into(), r, tint, Color32::TRANSPARENT, 0.0));
    }
    // an operator's family: a band of its colour inside the left edge, clear of the box's rounded corners
    if !b.source {
        let c = b.family.colour(v.dark_mode);
        let c = if b.bypass { c.gamma_multiply(0.45) } else { c };
        let (x, inset) = (b.rect.left() + 1.5, radius * 0.6);
        let (top, bottom) = (b.rect.top() + inset, b.rect.bottom() - inset);
        rects.push(RectInstance::new(
            [x, top],
            [BAND, (bottom - top).max(BAND)],
            BAND / 2.0,
            c,
            Color32::TRANSPARENT,
            0.0,
        ));
    }
    // the line over the row naming its file
    if let Some(f) = b.foot() {
        let at = [f.left() + 6.0, f.top()];
        rects.push(RectInstance::new(at, [f.width() - 12.0, 1.0], 0.0, stroke, Color32::TRANSPARENT, 0.0));
    }
    // the line over its settings
    if let Some(y) = b.settings_line() {
        rects.push(RectInstance::new(
            [b.rect.left() + 6.0, y],
            [b.rect.width() - 12.0, 1.0],
            0.0,
            stroke,
            Color32::TRANSPARENT,
            0.0,
        ));
    }
    let dot = |c: Pos2, t: Type, colour: Color32| port_rect(t, c, 1.0, colour, Color32::TRANSPARENT, 0.0);
    for (i, p) in b.inputs.iter().enumerate() {
        let ty = b.input_type(i);
        let colour = if p.connected {
            type_colour(ty, v.dark_mode).unwrap_or(v.text_color())
        } else if p.required {
            v.warn_fg_color
        } else {
            v.weak_text_color()
        };
        rects.push(dot(b.input_at(i), ty, colour));
    }
    for (i, (_, t)) in b.outputs.iter().enumerate() {
        rects.push(dot(b.output_at(i), *t, type_colour(*t, v.dark_mode).unwrap_or(v.text_color())));
    }
    // the sockets of the settings that may read another value: a smaller, hollow, fainter dot than a port's,
    // filled in the colour of the type when one is read
    for (k, row) in b.settings.rows.iter().enumerate() {
        let Some(t) = row.feed else { continue };
        let c = b.setting_at(k);
        if row.reads {
            let t = b.setting_type(k, t);
            rects.push(dot(c, t, type_colour(t, v.dark_mode).unwrap_or(v.text_color())));
        } else {
            let edge = v.weak_text_color().gamma_multiply(0.7);
            rects.push(port_rect(t, c, (PORT - 1.0) / PORT, fill, edge, 1.2));
        }
    }
    // (an out-of-date node's light is drawn over its faded box, with the texts)
    if let Some(s) = state
        && s != NodeStatus::Outdated
    {
        let c = b.rect.right_top() + Vec2::new(-10.0, 10.0);
        rects.push(RectInstance::new([c.x - 4.0, c.y - 4.0], [8.0; 2], 4.0, light(s, v), Color32::TRANSPARENT, 0.0));
    }
    rects
}

/// The colour of the light of a node's state.
fn light(s: NodeStatus, v: &egui::Visuals) -> Color32 {
    match s {
        NodeStatus::Outdated => v.warn_fg_color,
        NodeStatus::Running => crate::theme::accent(),
        NodeStatus::Done { cached: false } => Color32::from_rgb(120, 220, 110),
        NodeStatus::Done { cached: true } => Color32::from_rgb(80, 150, 75),
        NodeStatus::Failed => v.error_fg_color,
    }
}

/// The rectangles the GPU draws of a box as a card at `zoom` (under [`PORTS_FROM`]): the card with the look of the
/// box, a node of data's in the colour of the type it gives, the band of its family and the light of its state;
/// no ports. The sizes that must read on the screen (the corners, the band, the light, the cards of a group peeking
/// out) are pixels, made graph units by the zoom.
fn card_rects(b: &BoxAt, state: Option<NodeStatus>, v: &egui::Visuals, colours: bool, zoom: f32) -> Vec<RectInstance> {
    let mut rects = Vec::with_capacity(4);
    let px = 1.0 / zoom;
    let r = card(b.rect, zoom);
    let (fill, border, width) = box_look(b, state, v);
    let radius = (CARD_RADIUS * px).max(crate::theme::shape().node_radius);
    let group = b.op == terraflux_graph::GROUP;
    let accent = crate::theme::accent();
    let look = group_look(v.dark_mode, fill, border, accent, crate::theme::canvas(), v.strong_text_color());
    let (border, width) =
        if group && state != Some(NodeStatus::Failed) && !b.bypass { (look.border, 1.5) } else { (border, width) };
    if group {
        for k in [2.0, 1.0] {
            let (back, edge) = (fill.lerp_to_gamma(accent, 0.05 * k), border.gamma_multiply(0.35 + 0.25 * (3.0 - k)));
            let (min, size) =
                ([r.min.x + 5.0 * k * px, r.min.y + 4.0 * k * px], [r.width() - 10.0 * k * px, r.height()]);
            rects.push(RectInstance::new(min, size, radius, back, edge, 1.0));
        }
    }
    // a node of data: the card in the colour of the type it gives, as its header is
    let fill = match b.tint().filter(|_| colours).and_then(|t| type_colour(t, v.dark_mode)) {
        Some(c) => fill.lerp_to_gamma(c, if v.dark_mode { 0.22 } else { 0.18 }),
        None => fill,
    };
    rects.push(RectInstance::new(r.min.into(), r.size().into(), radius, fill, border, width));
    if group {
        let head = r.shrink(2.0 * px);
        rects.push(RectInstance::new(
            head.min.into(),
            head.size().into(),
            radius - 2.0 * px,
            look.head,
            Color32::TRANSPARENT,
            0.0,
        ));
    }
    if !b.source {
        let c = b.family.colour(v.dark_mode);
        let c = if b.bypass { c.gamma_multiply(0.45) } else { c };
        let inset = radius * 0.6;
        let (top, bottom) = (r.top() + inset, r.bottom() - inset);
        rects.push(RectInstance::new(
            [r.left() + 2.0 * px, top],
            [CARD_BAND * px, (bottom - top).max(CARD_BAND * px)],
            CARD_BAND * px / 2.0,
            c,
            Color32::TRANSPARENT,
            0.0,
        ));
    }
    if let Some(s) = state
        && s != NodeStatus::Outdated
    {
        let size = CARD_LIGHT * px;
        let c = Pos2::new(r.right() - CARD_LIGHT_AT * px, r.center().y);
        rects.push(RectInstance::new(
            [c.x - size / 2.0, c.y - size / 2.0],
            [size; 2],
            size / 2.0,
            light(s, v),
            Color32::TRANSPARENT,
            0.0,
        ));
    }
    rects
}

/// The warm colour of a node's share of the time: from amber (a small share) to red (most of it).
pub fn heat(share: f32) -> Color32 {
    Color32::from_rgb(240, 170, 40).lerp_to_gamma(Color32::from_rgb(230, 60, 50), share.clamp(0.0, 1.0).sqrt())
}

fn share_of(t: f64, all: f64) -> String {
    let p = 100.0 * t / all.max(f64::MIN_POSITIVE);
    if p < 1.0 { "under 1 % of the time".into() } else { format!("{p:.0} % of the time") }
}

fn bytes_text(b: usize) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} kB", b / 1e3)
    } else {
        format!("{b:.0} bytes")
    }
}

/// The slowest nodes of the scope (at most five), the slowest first.
pub fn slowest_of(times: &HashMap<String, (f64, usize, bool)>) -> Vec<(String, f64)> {
    let mut all: Vec<(String, f64)> =
        times.iter().filter(|(_, (t, _, c))| !c && *t > 0.0).map(|(k, (t, _, _))| (k.clone(), *t)).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.truncate(5);
    all
}

/// What the legend names of the types of ports: its name and the type that stands for it (its colour and shape),
/// in the order the legend lists them.
const LEGEND_TYPES: [(&str, Type); 11] = [
    ("Map", Type::Map),
    ("Stack of maps", Type::Stack),
    ("Series", Type::Series),
    ("Table", Type::Table),
    ("Number", Type::Number),
    ("Yes or no", Type::Bool),
    ("Text", Type::Text),
    ("Vector features", Type::Vector),
    ("Objects", Type::Objects),
    ("Agents", Type::Agents),
    ("Other", Type::Any),
];

/// Where a type is in [`LEGEND_TYPES`].
fn legend_index(t: Type) -> usize {
    match t {
        Type::Map | Type::Raster => 0,
        Type::Stack => 1,
        Type::Series => 2,
        Type::Table => 3,
        Type::Number | Type::Integer => 4,
        Type::Bool => 5,
        Type::Text => 6,
        Type::Vector => 7,
        Type::Objects => 8,
        Type::Agents => 9,
        _ => 10,
    }
}

/// What the legend lists for the boxes of a scope: the types of the ports as they are drawn (by [`LEGEND_TYPES`]'s
/// order) and the families of the operators.
fn legend_of(boxes: &[BoxAt]) -> ([bool; LEGEND_TYPES.len()], HashSet<crate::family::Family>) {
    let mut types = [false; LEGEND_TYPES.len()];
    let mut families = HashSet::new();
    for b in boxes {
        for i in 0..b.inputs.len() {
            types[legend_index(b.input_type(i))] = true;
        }
        for (_, t) in &b.outputs {
            types[legend_index(*t)] = true;
        }
        for (k, t) in b.settings.rows.iter().enumerate().filter_map(|(k, r)| Some((k, r.feed?))) {
            types[legend_index(b.setting_type(k, t))] = true;
        }
        if !b.source {
            families.insert(b.family);
        }
    }
    (types, families)
}

/// The card of the legend, over the canvas with its bottom right corner at `at`: the types of the ports of the
/// scope's boxes, each as its port is drawn, and the families of its operators, each with its icon.
fn legend(ui: &mut Ui, boxes: &[BoxAt], at: Pos2, canvas: Rect) {
    let (types, families) = legend_of(boxes);
    let dark = ui.visuals().dark_mode;
    let weak = ui.visuals().weak_text_color();
    let text = ui.visuals().text_color();
    let high = (at.y - canvas.top() - 44.0).max(80.0);
    egui::Area::new(egui::Id::new("canvas legend"))
        .order(egui::Order::Foreground)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(at)
        .constrain_to(canvas)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(14, 10)).corner_radius(10.0).show(
                ui,
                |ui| {
                    ui.set_min_width(176.0);
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    let body = |ui: &mut Ui| {
                        if types.iter().any(|t| *t) {
                            crate::theme::section(ui, t!("Data"));
                            ui.add_space(2.0);
                            for (name, t) in LEGEND_TYPES.iter().enumerate().filter(|(k, _)| types[*k]).map(|(_, x)| x)
                            {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    let colour = type_colour(*t, dark).unwrap_or(text);
                                    paint_port(ui.painter(), *t, r.center(), PORT, colour);
                                    ui.label(egui::RichText::new(*name).color(text));
                                });
                            }
                        }
                        if !families.is_empty() {
                            ui.add_space(6.0);
                            crate::theme::section(ui, t!("Operators"));
                            ui.add_space(2.0);
                            for f in crate::family::ALL.iter().filter(|f| families.contains(*f)) {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                    let font = crate::family::icon_font(ui.ctx(), 14.0);
                                    ui.painter().text(
                                        r.center(),
                                        Align2::CENTER_CENTER,
                                        f.icon(),
                                        font,
                                        f.colour(dark),
                                    );
                                    ui.label(egui::RichText::new(f.name()).color(text));
                                });
                            }
                        }
                        if !types.iter().any(|t| *t) && families.is_empty() {
                            ui.label(egui::RichText::new(t!("Nothing on this canvas yet.")).color(weak));
                        }
                    };
                    // (a scroll when the canvas is too low for the whole card)
                    let rows = types.iter().filter(|t| **t).count() + families.len();
                    if 90.0 + 28.0 * rows as f32 > high {
                        egui::ScrollArea::vertical().max_height(high).auto_shrink([true, true]).show(ui, body);
                    } else {
                        body(ui);
                    }
                },
            );
        });
}

/// The slowest nodes listed in the canvas's top right corner (Times): a click selects one and takes the view to it.
fn slowest(ui: &mut Ui, times: &HashMap<String, (f64, usize, bool)>, rect: Rect, all: f64) -> Option<String> {
    let list = slowest_of(times);
    if list.is_empty() {
        return None;
    }
    let mut go = None;
    egui::Area::new(egui::Id::new("slowest nodes"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.right_top() + Vec2::new(-250.0, 10.0))
        .constrain_to(rect)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(230.0);
                ui.label(egui::RichText::new(t!("The slowest")).strong());
                for (k, (id, t)) in list.iter().enumerate() {
                    let share = (*t / all) as f32;
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, heat(share));
                        let text = format!("{}. {id}", k + 1);
                        if ui.link(text).on_hover_text(t!("select it and take the view to it")).clicked() {
                            go = Some(id.clone());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!("{} · {:.0} %", crate::eta::took(*t), 100.0 * share))
                                    .monospace()
                                    .size(11.0),
                            );
                        });
                    });
                }
            });
        });
    go
}

/// The cells of the grid and the boxes in each: hashed by a multiplication (it is looked up for each point a wire
/// is looked at, many times a frame while a node is dragged).
type Grid = HashMap<(i32, i32), Vec<usize>, std::hash::BuildHasherDefault<CellHasher>>;

#[derive(Default)]
struct CellHasher(u64);

impl std::hash::Hasher for CellHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn write_i32(&mut self, n: i32) {
        self.0 = (self.0.rotate_left(5) ^ n as u32 as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// What the GPU draws of a scene zoomed far out: the shapes made from those of the scene that had the generation
/// `of`, for the cards at `zoom`.
struct Cards {
    of: u64,
    zoom: f32,
    shapes: Arc<Shapes>,
}

/// A scope laid out: its boxes, a grid of them, and the shapes the GPU draws (each box's rectangles at
/// `ranges[box]`; the connections, as curves through their points, are made again when a box moves).
struct Scene {
    key: (u64, Vec<String>, u64, &'static str, bool, u64, bool, bool, bool),
    boxes: Vec<BoxAt>,
    index: HashMap<String, usize>,
    grid: Grid,
    bounds: Rect,
    shapes: Arc<Shapes>,
    ranges: Vec<std::ops::Range<usize>>,
    edges: Vec<EdgeAt>,
    /// The wires of the settings that read a value, drawn with the connections.
    setting_wires: Vec<SettingWire>,
    /// The thinner lines of what a container's body reads around it (drawn after the connections).
    extra: Vec<(usize, usize, usize, [u8; 4])>,
    /// Whether the scene is drawn with its boxes as cards (the zoom, 0 when not), and what the GPU is given then.
    zoom: Cell<f32>,
    cards: RefCell<Option<Cards>>,
    /// The state of each box's node (its light), by box.
    states: Vec<Option<NodeStatus>>,
    /// Whether wires go around the boxes they would cross.
    around: bool,
    /// The boxes moved since the wires last went around all of them: the wires do not go around these (see
    /// `follow`).
    lifted: HashSet<usize>,
    /// The stage of each box of the top level, when it has no groups (the model's inputs are data): what the
    /// canvas frames when zoomed out.
    stage_of: Vec<Option<crate::document::Stage>>,
}

fn cell(p: Pos2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

/// The cells of the grid a box is in (with its ports).
fn cells_of(r: Rect) -> impl Iterator<Item = (i32, i32)> {
    let r = r.expand(PORT + 4.0);
    let (a, z) = (cell(r.min), cell(r.max));
    (a.0..=z.0).flat_map(move |cx| (a.1..=z.1).map(move |cy| (cx, cy)))
}

/// The node ids of a scope that a node reads (its body's references to its own nodes left out).
pub(crate) fn reads(n: &Node, ids: &HashMap<&str, usize>) -> Vec<usize> {
    let own: HashSet<&str> =
        n.body.as_ref().map(|b| b.nodes.iter().map(|m| m.id.as_str()).collect()).unwrap_or_default();
    let mut out = Vec::new();
    for r in terraflux_graph::references(n) {
        if let Ok(Ref::Port { node, .. }) = Ref::parse(&r)
            && node != n.id
            && !own.contains(node.as_str())
            && let Some(&i) = ids.get(node.as_str())
        {
            out.push(i);
        }
    }
    out
}

/// The depth of every node of a scope: the longest chain of nodes it reads (a cycle counts once), in time
/// proportional to the nodes and connections.
pub(crate) fn depths(nodes: &[Node], deps: &[Vec<usize>]) -> Vec<usize> {
    let mut depth: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut on_path = vec![false; nodes.len()];
    for start in 0..nodes.len() {
        if depth[start].is_some() {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        on_path[start] = true;
        while let Some(&mut (i, ref mut k)) = stack.last_mut() {
            if let Some(&d) = deps[i].get(*k) {
                *k += 1;
                if depth[d].is_none() && !on_path[d] {
                    on_path[d] = true;
                    stack.push((d, 0));
                }
            } else {
                let d = deps[i].iter().filter_map(|&d| depth[d]).max().map_or(0, |m| m + 1);
                depth[i] = Some(d);
                on_path[i] = false;
                stack.pop();
            }
        }
    }
    depth.into_iter().map(|d| d.unwrap_or(0)).collect()
}

/// Where the columns of depths begin: each after the widest box of the one before and a space.
pub(crate) fn columns_x(nodes: &[Node], depth: &[usize], r: &Registry, space: f32) -> Vec<f32> {
    let columns = depth.iter().max().map_or(0, |d| d + 1);
    let mut widest = vec![WIDTH; columns];
    for (n, &d) in nodes.iter().zip(depth) {
        widest[d] = widest[d].max(node_width(n, r));
    }
    let mut x = 0.0;
    widest
        .iter()
        .map(|w| {
            let at = x;
            x += w + space;
            at
        })
        .collect()
}

/// Where a scope's nodes go when they have no place yet: a column per depth (the longest chain of nodes they
/// read), as wide as its widest box, in time proportional to the nodes and connections.
pub fn auto_positions(nodes: &[Node]) -> HashMap<String, [f32; 2]> {
    let ids: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let deps: Vec<Vec<usize>> = nodes.iter().map(|n| reads(n, &ids)).collect();
    let depth = depths(nodes, &deps);
    let xs = columns_x(nodes, &depth, standard(), 60.0);
    let mut column: HashMap<usize, f32> = HashMap::new();
    let mut out = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        let d = depth[i];
        let y = column.entry(d).or_insert(0.0);
        out.insert(n.id.clone(), [xs[d], *y]);
        // (at least the room of a box of six rows: a node with many settings takes what it needs)
        *y += node_height(n, standard()).max(HEAD + 6.0 * ROW) + 20.0;
    }
    out
}

/// A tidy place for every node of a scope: a column per depth (the longest chain of nodes it reads), each
/// column ordered so that connections cross little and the boxes placed so that they run straight (see
/// [`crate::layout`]).
pub fn arrange(nodes: &[Node], r: &Registry) -> HashMap<String, [f32; 2]> {
    crate::layout::arrange(nodes, r)
}

impl Scene {
    #[allow(clippy::too_many_arguments)]
    fn build(
        model: &Model,
        nodes: &[Node],
        r: &Registry,
        path: &[String],
        status: &BTreeStatus,
        v: &egui::Visuals,
        colours: bool,
        unfolded: &HashSet<String>,
        settings: Option<(&HashSet<String>, &HashMap<String, bool>)>,
        around: bool,
        thumbs: bool,
        measure: &mut dyn FnMut(&str, &FontId) -> f32,
    ) -> Scene {
        let ids: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
        // what the scope reads: the model's inputs, its containers' values, and the nodes outside it its nodes
        // read
        let mut sources = editor::sources(model, r, path);
        let mut seen: HashSet<String> = sources.iter().map(|(s, _)| s.clone()).collect();
        for n in nodes {
            let own: HashSet<&str> =
                n.body.as_ref().map(|b| b.nodes.iter().map(|m| m.id.as_str()).collect()).unwrap_or_default();
            for reference in terraflux_graph::references(n) {
                if let Ok(Ref::Port { node, .. }) = Ref::parse(&reference)
                    && !ids.contains_key(node.as_str())
                    && !own.contains(node.as_str())
                    && seen.insert(reference.clone())
                {
                    sources.push((reference, Type::Any));
                }
            }
        }
        let mut boxes: Vec<BoxAt> = Vec::with_capacity(sources.len() + nodes.len());
        // a column as wide as the longest name of what the scope reads
        let sources_w = sources.iter().map(|(s, _)| fitted(s, "", &[], &[], &[], false, measure)).fold(WIDTH, f32::max);
        let sources_x = -(sources_w + 80.0);
        let mut y = 0.0;
        for (s, t) in &sources {
            // a model's input of a raster file: the file named at its bottom
            let file = s.strip_prefix('$').and_then(|k| match model.inputs.get(k) {
                Some(terraflux_graph::Input::Map { path, .. } | terraflux_graph::Input::Stack { path, .. }) => {
                    Some(path.clone())
                }
                _ => None,
            });
            let foot = if file.is_some() { FOOT } else { 0.0 };
            // where it was moved, else in the column at the left; then its copies (`#2`...), each where it was put
            let placed = model.places.get(&terraflux_graph::place_key(path, s)).map(|&[x, y]| Pos2::new(x, y));
            let copies = editor::copies_of(model, path, s)
                .into_iter()
                .map(|(n, [x, y])| (format!("{s}#{n}"), Some(Pos2::new(x, y))));
            for (key, placed) in std::iter::once((s.clone(), placed)).chain(copies) {
                let rect = Rect::from_min_size(
                    placed.unwrap_or(Pos2::new(sources_x, y)),
                    Vec2::new(sources_w, HEAD + ROW + foot),
                );
                boxes.push(BoxAt {
                    title: editor::base_ref(&key).to_string(),
                    key,
                    op: String::new(),
                    family: crate::family::Family::ModelFlow,
                    label: String::new(),
                    rect,
                    fitted: sources_w,
                    inputs: Vec::new(),
                    outputs: vec![(String::new(), *t)],
                    source: true,
                    container: false,
                    inside: 0,
                    note: None,
                    file: file.clone(),
                    folded: Vec::new(),
                    unfolded: false,
                    rows: 1,
                    settings: SettingRows::default(),
                    bypass: false,
                    frozen: false,
                    setting_flow: Vec::new(),
                    thumb: None,
                    far: Cell::new(0.0),
                });
                if placed.is_none() {
                    y += HEAD + ROW + foot + 12.0;
                }
            }
        }
        // (the boxes of what the scope reads, copies too, come first: the nodes' boxes after them)
        let n_src = boxes.len();
        let missing = nodes.iter().any(|n| n.pos.is_none());
        let auto = if missing { auto_positions(nodes) } else { HashMap::new() };
        for n in nodes {
            let p = n.pos.unwrap_or_else(|| auto[&n.id]);
            let open = unfolded.contains(&n.id);
            let (inputs, folded) = shown_inputs(n, r, open);
            // (unfolded, it had some to fold)
            let open = open && inputs.iter().any(|p| !p.required && !p.connected && !p.name.is_empty());
            let outputs = editor::output_ports(n, r);
            let fold = (!folded.is_empty() || open).then(|| fold_label(folded.len(), open));
            let rows = (inputs.len() + usize::from(fold.is_some())).max(outputs.len()).max(1);
            // its settings (their texts made here, once per change of the scene)
            let mut set = node_settings(n, r, settings.is_some_and(|(o, _)| o.contains(&n.id)), settings.is_some());
            if let Some((_, bad)) = settings.filter(|(_, bad)| !bad.is_empty()) {
                for row in &mut set.rows {
                    row.problem = bad.get(&format!("{}.{}", n.id, row.name)).copied();
                }
            }
            // as wide as its texts need, or as it was made
            let mut names: Vec<&str> =
                inputs.iter().map(|p| if p.name.is_empty() { NEW_INPUT } else { p.name.as_str() }).collect();
            names.extend(fold.as_deref());
            let outs: Vec<&str> = outputs.iter().map(|(p, _)| p.as_str()).collect();
            let label = op_label(n);
            let title = title(n);
            let need = fitted(&title, &label, &names, &outs, &setting_texts(&set), true, measure);
            let width = n.width.map_or(need, |w| w.max(need));
            // the file it reads or writes
            let file = file_of(n).map(String::from);
            // (the area of its picture, for the option)
            let thumb = thumbs.then(|| thumb_output(n, r)).flatten();
            let rect = Rect::from_min_size(
                Pos2::new(p[0], p[1]),
                Vec2::new(width, box_height(rows, set.count(), file.is_some(), thumb.is_some())),
            );
            boxes.push(BoxAt {
                key: n.id.clone(),
                title,
                op: n.op.clone(),
                family: crate::family::of(&n.op),
                label,
                rect,
                fitted: need,
                inputs,
                outputs,
                source: false,
                container: n.body.is_some(),
                inside: n.body.as_ref().map_or(0, |b| b.nodes.len()),
                note: [n.note.clone(), n.why.as_ref().map(|w| format!("Why: {w}"))]
                    .into_iter()
                    .flatten()
                    .reduce(|a, b| format!("{a}\n{b}")),
                file,
                folded,
                unfolded: open,
                rows,
                settings: set,
                bypass: n.bypass,
                frozen: n.frozen,
                setting_flow: Vec::new(),
                thumb,
                far: Cell::new(0.0),
            });
        }
        let index: HashMap<String, usize> = boxes.iter().enumerate().map(|(i, b)| (b.key.clone(), i)).collect();
        let mut grid = Grid::default();
        let mut bounds = Rect::NOTHING;
        for (i, b) in boxes.iter().enumerate() {
            bounds = bounds.union(b.rect);
            for c in cells_of(b.rect) {
                grid.entry(c).or_default().push(i);
            }
        }
        if !bounds.is_positive() {
            bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0));
        }
        // the shapes: connections, then boxes, then ports and lights
        let mut extra = Vec::new();
        let mut edges_at = Vec::new();
        let line = v.weak_text_color();
        // the copies of each reference's box (the first is `index`'s)
        let mut copies_of_box: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, b) in boxes.iter().enumerate().take(n_src) {
            if editor::base_ref(&b.key) != b.key {
                copies_of_box.entry(editor::base_ref(&b.key).to_string()).or_default().push(i);
            }
        }
        // the box and output a reference is read from, for a port or a socket at `at`
        let source_of = |reference: &str, at: Pos2| -> Option<(usize, usize)> {
            if let Some(&s) = index.get(reference).filter(|&&s| boxes[s].source) {
                // from the nearest of its boxes (the first and its copies) to this port
                let all: Vec<usize> =
                    std::iter::once(s).chain(copies_of_box.get(reference).into_iter().flatten().copied()).collect();
                let outs: Vec<[f32; 2]> = all.iter().map(|&j| boxes[j].output_at(0)).map(|p| [p.x, p.y]).collect();
                Some((all[editor::nearest_copy(&outs, [at.x, at.y])], 0))
            } else if let Ok(Ref::Port { node, port: out }) = Ref::parse(reference) {
                index
                    .get(node.as_str())
                    .and_then(|&s| boxes[s].outputs.iter().position(|(p, _)| *p == out).map(|o| (s, o)))
            } else {
                None
            }
        };
        let mut flows: Vec<(usize, usize, Type)> = Vec::new();
        let mut setting_flows: Vec<(usize, usize, Type)> = Vec::new();
        for (k, n) in nodes.iter().enumerate() {
            let b = &boxes[n_src + k];
            for (port, src) in &n.inputs {
                let Source::Ref(reference) = src else { continue };
                let Some(i) = b.inputs.iter().position(|p| p.name == *port) else { continue };
                let from = source_of(reference, b.input_at(i));
                if let Some((s, o)) = from {
                    let to_box = n_src + k;
                    flows.push((to_box, i, boxes[s].outputs[o].1));
                    // the type of what flows: the output's, else (an output of any type) the input's
                    let colour = type_colour(boxes[s].outputs[o].1, v.dark_mode)
                        .or_else(|| type_colour(b.inputs[i].ty, v.dark_mode))
                        .unwrap_or(line);
                    let via: Vec<Pos2> =
                        n.wires.get(port).map_or_else(Vec::new, |w| w.iter().map(|p| Pos2::new(p[0], p[1])).collect());
                    edges_at.push(EdgeAt {
                        from: (s, o),
                        to: (to_box, i),
                        via,
                        bend: Vec::new(),
                        colour: colour.to_array(),
                    });
                }
            }
        }
        // the settings that read a value: a wire to the socket of their row, from the box that gives it (only the
        // rows shown: a setting that reads a value is always shown)
        let mut setting_wires = Vec::new();
        for (k, n) in nodes.iter().enumerate() {
            let b = &boxes[n_src + k];
            for (row_k, row) in b.settings.rows.iter().enumerate().filter(|(_, row)| row.reads) {
                let Some(reference) = n.params.get(&row.name).and_then(terraflux_graph::setting_ref) else { continue };
                let Some((s, o)) = source_of(reference, b.setting_at(row_k)) else { continue };
                setting_flows.push((n_src + k, row_k, boxes[s].outputs[o].1));
                let colour = type_colour(boxes[s].outputs[o].1, v.dark_mode)
                    .or_else(|| row.feed.and_then(|t| type_colour(t, v.dark_mode)))
                    .unwrap_or(line);
                let via = n
                    .wires
                    .get(&crate::editor::setting_wire(&row.name))
                    .map_or_else(Vec::new, |w| w.iter().map(|p| Pos2::new(p[0], p[1])).collect());
                setting_wires.push(SettingWire {
                    from: (s, o),
                    to: (n_src + k, row_k),
                    via,
                    bend: Vec::new(),
                    colour: colour.to_array(),
                });
            }
        }
        // what a container's body reads around it (no input of the container gives it): a thinner line to the
        // container's side, after the connections (it is not one to take off, and follows the boxes once dropped)
        for (k, n) in nodes.iter().enumerate() {
            let Some(body) = &n.body else { continue };
            let own: HashSet<&str> = body.nodes.iter().map(|m| m.id.as_str()).collect();
            let given: HashSet<&String> =
                n.inputs.values().filter_map(|s| if let Source::Ref(r) = s { Some(r) } else { None }).collect();
            let mut seen = HashSet::new();
            for reference in terraflux_graph::references(n) {
                if given.contains(&reference) || !seen.insert(reference.clone()) {
                    continue;
                }
                let Ok(Ref::Port { node, port: out }) = Ref::parse(&reference) else { continue };
                if own.contains(node.as_str()) {
                    continue;
                }
                let Some((s, o)) = index
                    .get(node.as_str())
                    .and_then(|&s| boxes[s].outputs.iter().position(|(p, _)| *p == out).map(|o| (s, o)))
                else {
                    continue;
                };
                extra.push((s, o, n_src + k, line.gamma_multiply(0.55).to_array()));
            }
        }
        for (b, i, t) in flows {
            boxes[b].inputs[i].flow = Some(t);
        }
        for (b, row, t) in setting_flows {
            boxes[b].setting_flow.push((row, t));
        }
        let mut rects = Vec::with_capacity(boxes.len() * 6);
        let mut ranges = Vec::with_capacity(boxes.len());
        // (`status`: that of this scope's nodes, by their ids)
        let states: Vec<Option<NodeStatus>> = boxes.iter().map(|b| status.get(&b.key).copied()).collect();
        for (b, &state) in boxes.iter().zip(&states) {
            let first = rects.len();
            rects.extend(box_rects(b, state, v, colours));
            ranges.push(first..rects.len());
        }
        let stage_of = if path.is_empty() && !nodes.iter().any(|n| n.op == terraflux_graph::GROUP) {
            let stages = crate::document::stages(nodes);
            boxes
                .iter()
                .map(|b| if b.source { Some(crate::document::Stage::Data) } else { stages.get(&b.key).copied() })
                .collect()
        } else {
            vec![None; boxes.len()]
        };
        let mut scene = Scene {
            key: (0, Vec::new(), 0, "", false, 0, around, settings.is_some(), thumbs),
            boxes,
            index,
            grid,
            bounds,
            shapes: Arc::new(Shapes { generation: 0, rects, edges: Vec::new() }),
            ranges,
            edges: edges_at,
            setting_wires,
            extra,
            zoom: Cell::new(0.0),
            cards: RefCell::new(None),
            states,
            around,
            lifted: HashSet::new(),
            stage_of,
        };
        if around {
            for e in 0..scene.edges.len() {
                scene.edges[e].bend = scene.detour(e, None);
            }
            for w in 0..scene.setting_wires.len() {
                scene.setting_wires[w].bend = scene.setting_detour(w, None);
            }
        }
        Arc::make_mut(&mut scene.shapes).edges = scene.edge_shapes();
        scene
    }

    /// The waypoints of a wire, from its output to its input: the reroute points it was given, else those that
    /// take it around the boxes (when they are on).
    fn route(&self, e: usize) -> Vec<Pos2> {
        self.route_with(e, true)
    }

    /// The same, the bends around the boxes left out when `bends` is false (the wire as a node dragged over it
    /// finds it).
    fn route_with(&self, e: usize, bends: bool) -> Vec<Pos2> {
        let ed = &self.edges[e];
        let mut out = Vec::with_capacity(ed.via.len() + ed.bend.len() + 2);
        out.push(self.boxes[ed.from.0].output_at(ed.from.1));
        if !ed.via.is_empty() {
            out.extend(&ed.via);
        } else if bends {
            out.extend(&ed.bend);
        }
        out.push(self.boxes[ed.to.0].input_at(ed.to.1));
        out
    }

    /// The waypoints of the wire of a setting that reads a value, from its output to its row's socket.
    fn setting_route(&self, w: usize) -> Vec<Pos2> {
        let sw = &self.setting_wires[w];
        let mut out = Vec::with_capacity(sw.via.len() + sw.bend.len() + 2);
        out.push(self.boxes[sw.from.0].output_at(sw.from.1));
        out.extend(if sw.via.is_empty() { &sw.bend } else { &sw.via });
        out.push(self.boxes[sw.to.0].setting_at(sw.to.1));
        out
    }

    /// The curve of a wire as it is drawn, sampled.
    fn path(&self, e: usize) -> Vec<Pos2> {
        wire_path(&self.route(e))
    }

    /// The wires go around the boxes again, a box that was being dragged (and left alone then) included.
    fn settle(&mut self, generation: u64) {
        if !self.around {
            return;
        }
        let was = self.pause();
        // (the wires that were not gone around the boxes lifted: those at their ends and those with a point of
        // their curve near where they are now; of a great many boxes lifted, all of them)
        let lifted = std::mem::take(&mut self.lifted);
        let rects: Vec<Rect> = lifted.iter().map(|&i| self.boxes[i].rect).collect();
        let all = lifted.len() > 8;
        let hit = |p0: Pos2, p3: Pos2, a: usize, b: usize| {
            all || lifted.contains(&a) || lifted.contains(&b) || rects.iter().any(|&r| passes(p0, p3, r))
        };
        for e in 0..self.edges.len() {
            let ed = &self.edges[e];
            let (p0, p3) = (self.boxes[ed.from.0].output_at(ed.from.1), self.boxes[ed.to.0].input_at(ed.to.1));
            if hit(p0, p3, ed.from.0, ed.to.0) {
                self.edges[e].bend = self.detour(e, None);
            }
        }
        for w in 0..self.setting_wires.len() {
            let sw = &self.setting_wires[w];
            let (p0, p3) = (self.boxes[sw.from.0].output_at(sw.from.1), self.boxes[sw.to.0].setting_at(sw.to.1));
            if hit(p0, p3, sw.from.0, sw.to.0) {
                self.setting_wires[w].bend = self.setting_detour(w, None);
            }
        }
        let edges = self.edge_shapes();
        let shapes = Arc::make_mut(&mut self.shapes);
        shapes.edges = edges;
        shapes.generation = generation;
        self.resume(was);
    }

    /// What the GPU draws of the wires: a curve for each piece of each, then the thinner lines.
    fn edge_shapes(&self) -> Vec<EdgeInstance> {
        let mut out = Vec::with_capacity(self.edges.len() + self.setting_wires.len() + self.extra.len());
        for (e, ed) in self.edges.iter().enumerate() {
            for w in self.route(e).windows(2) {
                out.push(EdgeInstance { from: [w[0].x, w[0].y], to: [w[1].x, w[1].y], color: ed.colour, width: 1.6 });
            }
        }
        for (k, sw) in self.setting_wires.iter().enumerate() {
            for w in self.setting_route(k).windows(2) {
                out.push(EdgeInstance { from: [w[0].x, w[0].y], to: [w[1].x, w[1].y], color: sw.colour, width: 1.6 });
            }
        }
        for &(s, o, to, colour) in &self.extra {
            let (from, b) = (self.boxes[s].output_at(o), &self.boxes[to]);
            let to = if b.is_card() { b.input_at(0) } else { Pos2::new(b.rect.left(), b.rect.top() + HEAD / 2.0) };
            out.push(EdgeInstance { from: [from.x, from.y], to: [to.x, to.y], color: colour, width: 1.0 });
        }
        out
    }

    /// The scene drawn at `zoom`: under [`PORTS_FROM`] its boxes are cards (the wires end at their sides, the
    /// pointer finds the cards); a box is told by a cell, so this costs a pass over the boxes only when the
    /// side of [`PORTS_FROM`] changes.
    fn set_zoom(&self, zoom: f32) {
        let now = if zoom < PORTS_FROM { zoom } else { 0.0 };
        if now == self.zoom.get() {
            return;
        }
        self.zoom.set(now);
        for b in &self.boxes {
            b.far.set(now);
        }
    }

    /// The boxes whole while a box is moved, resized or the wires settle (what is kept of them is for the boxes
    /// whole: [`Scene::resume`] puts the cards back).
    fn pause(&self) -> f32 {
        let was = self.zoom.get();
        if was > 0.0 {
            self.zoom.set(0.0);
            for b in &self.boxes {
                b.far.set(0.0);
            }
        }
        was
    }

    fn resume(&self, was: f32) {
        if was > 0.0 {
            self.zoom.set(was);
            for b in &self.boxes {
                b.far.set(was);
            }
        }
    }

    /// What the GPU draws at `zoom` (the scene set to it): the shapes of the boxes whole from [`PORTS_FROM`] up;
    /// under it the cards, their wires ending at them. The wires are made again when the shapes of the scene
    /// change; the cards when the zoom does too (their height is a size on the screen).
    fn drawn(&self, zoom: f32, v: &egui::Visuals) -> Arc<Shapes> {
        self.set_zoom(zoom);
        if zoom >= PORTS_FROM {
            return self.shapes.clone();
        }
        let mut cards = self.cards.borrow_mut();
        let made = self.shapes.generation;
        if cards.as_ref().is_none_or(|c| c.of != made) {
            let edges = self.edge_shapes();
            *cards = Some(Cards {
                of: made,
                zoom: 0.0,
                shapes: Arc::new(Shapes { generation: 0, rects: Vec::new(), edges }),
            });
        }
        let c = cards.as_mut().unwrap();
        if c.zoom != zoom {
            let mut rects = Vec::with_capacity(self.boxes.len() * 4);
            for (b, &state) in self.boxes.iter().zip(&self.states) {
                rects.extend(card_rects(b, state, v, self.key.4, zoom));
            }
            let shapes = Arc::make_mut(&mut c.shapes);
            shapes.rects = rects;
            shapes.generation = next_generation();
            c.zoom = zoom;
        }
        c.shapes.clone()
    }

    /// The waypoints that take a wire without points of its own around the boxes its straight curve crosses: for
    /// each box (the first four met), two points above it or two below it, whichever side makes the shorter way.
    /// Few samples of the curve, looked up in the grid: cheap for the wires of a few hundred nodes. None when it
    /// crosses no box, or runs backwards (its ends are close: not worth it). The box `skip` (one being dragged)
    /// is not gone around.
    fn detour(&self, e: usize, skip: Option<usize>) -> Vec<Pos2> {
        let ed = &self.edges[e];
        if !ed.via.is_empty() {
            return Vec::new();
        }
        let (p0, p3) = (self.boxes[ed.from.0].output_at(ed.from.1), self.boxes[ed.to.0].input_at(ed.to.1));
        self.detour_between(p0, p3, ed.from.0, ed.to.0, skip)
    }

    /// The same for the wire of a setting that reads a value.
    fn setting_detour(&self, w: usize, skip: Option<usize>) -> Vec<Pos2> {
        let w = &self.setting_wires[w];
        if !w.via.is_empty() {
            return Vec::new();
        }
        let (p0, p3) = (self.boxes[w.from.0].output_at(w.from.1), self.boxes[w.to.0].setting_at(w.to.1));
        self.detour_between(p0, p3, w.from.0, w.to.0, skip)
    }

    /// The waypoints of a wire from `p0` (of box `a`) to `p3` (of box `b`), which are not gone around.
    fn detour_between(&self, p0: Pos2, p3: Pos2, a: usize, b: usize, skip: Option<usize>) -> Vec<Pos2> {
        if p3.x - p0.x < 4.0 * AROUND {
            return Vec::new();
        }
        let curve = wire_curve(p0, p3);
        let mut hits: Vec<usize> = Vec::new();
        for k in 1..DETOUR_PIECES {
            let q = bezier_at(&curve, k as f32 / DETOUR_PIECES as f32);
            for &j in self.grid.get(&cell(q)).into_iter().flatten() {
                if j != a
                    && j != b
                    && Some(j) != skip
                    && self.boxes[j].rect.expand(4.0).contains(q)
                    && !hits.contains(&j)
                {
                    hits.push(j);
                }
            }
        }
        hits.truncate(4);
        let (lo, hi) = (p0.x + AROUND, p3.x - AROUND);
        let mut out: Vec<Pos2> = Vec::new();
        for j in hits {
            let r = self.boxes[j].rect;
            let last = out.last().copied().unwrap_or(p0);
            let (above, below) = (r.top() - AROUND, r.bottom() + AROUND);
            let way = |y: f32| Pos2::new(r.center().x, y).distance(last) + Pos2::new(r.center().x, y).distance(p3);
            let y = if way(above) <= way(below) { above } else { below };
            let (a, b) = ((r.left() - AROUND).max(lo), (r.right() + AROUND).min(hi));
            for x in [a, b] {
                // (the points keep going to the right, or the curve would turn back on itself)
                if x > out.last().map_or(lo - 1.0, |l| l.x) && x <= hi {
                    out.push(Pos2::new(x, y));
                }
            }
        }
        out
    }

    /// Move a box to a corner (graph units): its rectangles, its connections and its place in the grid, the rest
    /// as it is (a node dragged costs the connections it has, not the graph).
    fn move_box(&mut self, i: usize, min: Pos2, generation: u64) {
        let d = min - self.boxes[i].rect.min;
        if d == Vec2::ZERO {
            return;
        }
        let old = self.boxes[i].rect;
        self.reshape(i, old.translate(d));
        let shapes = Arc::make_mut(&mut self.shapes);
        for r in &mut shapes.rects[self.ranges[i].clone()] {
            r.min[0] += d.x;
            r.min[1] += d.y;
        }
        // (what is kept is of the boxes whole, whatever the zoom)
        let was = self.pause();
        self.follow(i, old, generation);
        self.resume(was);
    }

    /// Give a box a width (graph units): its rectangles drawn again, its connections and its place in the grid
    /// following, the rest as it is.
    fn resize_box(&mut self, i: usize, width: f32, state: Option<NodeStatus>, v: &egui::Visuals, generation: u64) {
        let b = self.boxes[i].rect;
        if (b.width() - width).abs() < 0.01 {
            return;
        }
        self.reshape(i, Rect::from_min_size(b.min, Vec2::new(width, b.height())));
        let was = self.pause();
        let rects = box_rects(&self.boxes[i], state, v, self.key.4);
        let shapes = Arc::make_mut(&mut self.shapes);
        let range = self.ranges[i].clone();
        // (the same shapes of the same box: only their places and sizes change)
        if rects.len() == range.len() {
            shapes.rects[range].copy_from_slice(&rects);
        }
        self.follow(i, b, generation);
        self.resume(was);
    }

    /// A box's new rectangle, and its place in the grid.
    fn reshape(&mut self, i: usize, rect: Rect) {
        for c in cells_of(self.boxes[i].rect) {
            if let Some(v) = self.grid.get_mut(&c) {
                v.retain(|&j| j != i);
            }
        }
        self.boxes[i].rect = rect;
        for c in cells_of(rect) {
            let v = self.grid.entry(c).or_default();
            // the grid keeps the boxes in their order (the last drawn on top)
            let at = v.partition_point(|&j| j < i);
            v.insert(at, i);
        }
        self.bounds = self.bounds.union(rect);
    }

    /// The connections of a box to where its ports are now.
    /// `old` is where the box was: the wires near it, there or now, go around the boxes again.
    fn follow(&mut self, i: usize, old: Rect, generation: u64) {
        if self.around {
            // The wires do not go around the box (`skip`): once it is left out of them, where it goes does not
            // change them, but for the wires it is at the end of. The first time, those with a point of their
            // curve near where it was (they went around it) or is are made again.
            let first = self.lifted.insert(i);
            let near = old.union(self.boxes[i].rect);
            for e in 0..self.edges.len() {
                let ed = &self.edges[e];
                if !ed.via.is_empty() {
                    continue;
                }
                let (p0, p3) = (self.boxes[ed.from.0].output_at(ed.from.1), self.boxes[ed.to.0].input_at(ed.to.1));
                if ed.from.0 == i || ed.to.0 == i || (first && passes(p0, p3, near)) {
                    self.edges[e].bend = self.detour(e, Some(i));
                }
            }
            for w in 0..self.setting_wires.len() {
                let sw = &self.setting_wires[w];
                if !sw.via.is_empty() {
                    continue;
                }
                let (p0, p3) = (self.boxes[sw.from.0].output_at(sw.from.1), self.boxes[sw.to.0].setting_at(sw.to.1));
                if sw.from.0 == i || sw.to.0 == i || (first && passes(p0, p3, near)) {
                    self.setting_wires[w].bend = self.setting_detour(w, Some(i));
                }
            }
        }
        let edges = self.edge_shapes();
        let shapes = Arc::make_mut(&mut self.shapes);
        shapes.edges = edges;
        shapes.generation = generation;
    }

    /// The reroute points of a wire: the connections come first in the numbering of the wires, the wires of the
    /// settings that read a value after them.
    fn via_mut(&mut self, e: usize) -> Option<&mut Vec<Pos2>> {
        let n = self.edges.len();
        if e < n {
            self.edges.get_mut(e).map(|ed| &mut ed.via)
        } else {
            self.setting_wires.get_mut(e - n).map(|w| &mut w.via)
        }
    }

    /// A reroute point of a wire moved (graph units): the wire drawn again.
    fn move_point(&mut self, e: usize, k: usize, to: Pos2, generation: u64) {
        let Some(p) = self.via_mut(e).and_then(|via| via.get_mut(k)) else { return };
        if *p == to {
            return;
        }
        *p = to;
        let was = self.pause();
        let edges = self.edge_shapes();
        let shapes = Arc::make_mut(&mut self.shapes);
        shapes.edges = edges;
        shapes.generation = generation;
        self.resume(was);
    }

    /// What is under a point (graph units), ports within `reach`; the boxes drawn last first.
    /// The output that feeds an input (box, input): its box and output.
    fn feeding(&self, i: usize, k: usize) -> Option<(usize, usize)> {
        self.edges.iter().find(|e| e.to == (i, k)).map(|e| e.from)
    }

    /// The outputs of the other boxes selected that go with a connection drawn from output `k` of box `i`: of
    /// each, the output of the same name, else the first whose type fits, else its first. None when box `i` is not
    /// among those selected.
    fn along(&self, chosen: &BTreeSet<String>, i: usize, k: usize) -> Vec<(String, Pos2)> {
        let b = &self.boxes[i];
        if !chosen.contains(&b.key) {
            return Vec::new();
        }
        let (name, ty) = &b.outputs[k];
        chosen
            .iter()
            .filter(|c| **c != b.key)
            .filter_map(|c| {
                let o = &self.boxes[*self.index.get(c)?];
                let at = o
                    .outputs
                    .iter()
                    .position(|(n, _)| n == name)
                    .or_else(|| o.outputs.iter().position(|(_, t)| t.fits(*ty)))
                    .or((!o.outputs.is_empty()).then_some(0))?;
                Some((o.reference(at), o.output_at(at)))
            })
            .collect()
    }

    /// What box `i`'s menu connects to it of the boxes selected but it: the first output of each, every output of
    /// a group.
    fn chosen_outputs(&self, chosen: &BTreeSet<String>, i: usize) -> Vec<(String, Pos2)> {
        chosen
            .iter()
            .filter(|c| **c != self.boxes[i].key)
            .filter_map(|c| self.index.get(c).map(|&j| &self.boxes[j]))
            .flat_map(|o| {
                let n = if o.op == terraflux_graph::GROUP { o.outputs.len() } else { o.outputs.len().min(1) };
                (0..n).map(|k| (o.reference(k), o.output_at(k)))
            })
            .collect()
    }

    /// Where outputs connected together go in box `i`, as (reference, port): ordered top to bottom on the canvas
    /// (then left to right), what the box reads already and its own outputs left out; each a new input (named as
    /// what it reads) of a node that takes any, else (not let go on one of its inputs, `on_port`) its free inputs,
    /// shown or folded, that fit, in order (at least two). None when they do not go in it so.
    fn links_into(&self, i: usize, outputs: &[(String, Pos2)], on_port: bool) -> Option<Vec<(String, String)>> {
        let b = &self.boxes[i];
        if b.source {
            return None;
        }
        let read: Vec<String> =
            (0..b.inputs.len()).filter_map(|k| self.feeding(i, k)).map(|(j, o)| self.boxes[j].reference(o)).collect();
        let mut refs: Vec<&(String, Pos2)> =
            outputs.iter().filter(|(r, _)| !read.contains(r) && r.split('.').next() != Some(b.key.as_str())).collect();
        refs.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
        refs.dedup_by(|a, b| a.0 == b.0);
        if refs.is_empty() {
            return None;
        }
        if b.inputs.last().is_some_and(|p| p.name.is_empty()) {
            let mut taken: Vec<String> = b.inputs.iter().map(|p| p.name.clone()).collect();
            let links = refs
                .into_iter()
                .map(|(r, _)| {
                    let names: Vec<&str> = taken.iter().map(String::as_str).collect();
                    let port = new_input(r, &names);
                    taken.push(port.clone());
                    (r.clone(), port)
                })
                .collect();
            return Some(links);
        }
        if on_port {
            return None;
        }
        let mut free: Vec<(String, Type)> = b
            .inputs
            .iter()
            .filter(|p| !p.connected && !p.name.is_empty())
            .map(|p| (p.name.clone(), p.ty))
            .chain(b.folded.iter().cloned())
            .collect();
        let mut links = Vec::new();
        for (r, _) in refs {
            let ty = self.output_type(r);
            if let Some(at) = free.iter().position(|(_, t)| ty.is_none_or(|ty| ty.fits(*t))) {
                links.push((r.clone(), free.remove(at).0));
            }
        }
        (links.len() >= 2).then_some(links)
    }

    /// The type of what a reference gives (an output of a box of the scene), if known.
    fn output_type(&self, reference: &str) -> Option<Type> {
        let (i, k) = self.index.get(reference).map(|&i| (i, 0)).or_else(|| {
            let (node, port) = reference.split_once('.')?;
            let i = *self.index.get(node)?;
            Some((i, self.boxes[i].outputs.iter().position(|(p, _)| p == port)?))
        })?;
        self.boxes[i].outputs.get(k).map(|(_, t)| *t)
    }

    /// A connection carried off the input `from` (node, port) and over another input that is connected (graph
    /// units `w`): the connection of that input swaps with it, when each fits the other's input by type. The
    /// input's node and port, and what feeds it.
    fn swap_with(
        &self,
        from: &(String, String, Type),
        reference: &str,
        w: Pos2,
        reach: f32,
    ) -> Option<(String, String, String)> {
        let Some(Hit::Input(i, k)) = self.hit(w, reach) else { return None };
        let (b, p) = (&self.boxes[i], &self.boxes[i].inputs[k]);
        if b.source || p.name.is_empty() || !p.connected || (b.key == from.0 && p.name == from.1) {
            return None;
        }
        let (j, o) = self.feeding(i, k)?;
        let (a, other) = (self.output_type(reference)?, self.boxes[j].outputs.get(o)?.1);
        (a.fits(p.ty) && other.fits(from.2)).then(|| (b.key.clone(), p.name.clone(), self.boxes[j].key.clone()))
    }

    /// Whether box `to` is read, through connections, by box `from` (a box reads itself), the connection `skip`
    /// left out.
    fn reaches(&self, from: usize, to: usize, skip: usize) -> bool {
        let mut seen = vec![false; self.boxes.len()];
        let mut stack = vec![from];
        while let Some(i) = stack.pop() {
            if i == to {
                return true;
            }
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            stack.extend(
                self.edges.iter().enumerate().filter(|(e, ed)| *e != skip && ed.from.0 == i).map(|(_, ed)| ed.to.0),
            );
        }
        false
    }

    /// The connection a node dragged (box `i`, at its place now) is over, to be put in the middle of, with the
    /// pointer at `p` (graph units): of those its box crosses, the nearest to the pointer that the node fits: an
    /// input free that takes what the connection carries (a new one of a node that takes any), an output free that
    /// fits what it feeds, no cycle made. None when the node is wired already at the ports that would fit.
    fn insertion(&self, i: usize, p: Pos2) -> Option<Insert> {
        let b = &self.boxes[i];
        if b.source || self.edges.is_empty() {
            return None;
        }
        let mut crossed: Vec<(f32, usize)> = Vec::new();
        for (e, ed) in self.edges.iter().enumerate() {
            if ed.from.0 == i || ed.to.0 == i {
                continue;
            }
            // (the wire through its points, not bent around the box dragged over it)
            let route = self.route_with(e, false);
            let ends = route.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(*p, *p)));
            if !ends.expand(30.0).intersects(b.rect) {
                continue;
            }
            let near = wire_path(&route)
                .into_iter()
                .filter(|q| b.rect.contains(*q))
                .map(|q| q.distance(p))
                .min_by(f32::total_cmp);
            if let Some(d) = near {
                crossed.push((d, e));
            }
        }
        crossed.sort_by(|a, c| a.0.total_cmp(&c.0));
        let free_out: Vec<(usize, Type)> = b
            .outputs
            .iter()
            .enumerate()
            .filter(|(k, _)| !self.edges.iter().any(|ed| ed.from == (i, *k)))
            .map(|(k, (_, t))| (k, *t))
            .collect();
        for (_, e) in crossed {
            let ed = &self.edges[e];
            let a = &self.boxes[ed.from.0];
            let aty = a.outputs[ed.from.1].1;
            let from = a.reference(ed.from.1);
            let Some(to) = self.boxes[ed.to.0].inputs.get(ed.to.1) else { continue };
            let Some(out) = free_out.iter().find(|(_, t)| t.fits(to.ty)).map(|(k, _)| b.outputs[*k].0.clone()) else {
                continue;
            };
            // a node that takes any: a new input; else the best free input that fits (the type itself, then
            // those the node needs, then their order)
            let input = if b.inputs.last().is_some_and(|q| q.name.is_empty() && aty.fits(q.ty)) {
                let taken: Vec<&str> = b.inputs.iter().map(|q| q.name.as_str()).collect();
                Some(new_input(&from, &taken))
            } else {
                b.inputs
                    .iter()
                    .filter(|q| !q.connected && !q.name.is_empty())
                    .map(|q| (q.name.clone(), q.ty, q.required))
                    .chain(b.folded.iter().map(|(n, t)| (n.clone(), *t, false)))
                    .filter(|(_, t, _)| aty.fits(*t))
                    .min_by_key(|(_, t, required)| (*t != aty, !*required))
                    .map(|(n, _, _)| n)
            };
            let Some(input) = input else { continue };
            // (the new chain A, the node, B: no cycle when B does not read A, nor the node, nor the node A)
            if self.reaches(ed.to.0, ed.from.0, e) || self.reaches(ed.to.0, i, e) || self.reaches(i, ed.from.0, e) {
                continue;
            }
            return Some(Insert {
                edge: e,
                from,
                input,
                out,
                to: self.boxes[ed.to.0].key.clone(),
                to_port: to.name.clone(),
            });
        }
        None
    }

    /// What taking box `i` out of its connections does: each connection it feeds read what fed it instead where
    /// the types fit (a source of the same type as its output first, else in the order of its inputs), else cut;
    /// as (node, port, source). The nodes read from a model's input or a box of the scope are sources too.
    /// None when it has no connections.
    fn lifting(&self, i: usize) -> Option<Vec<(String, String, Option<String>)>> {
        let b = &self.boxes[i];
        if b.source {
            return None;
        }
        let sources: Vec<(String, Type)> = (0..b.inputs.len())
            .filter_map(|k| self.feeding(i, k))
            .map(|(j, o)| (self.boxes[j].reference(o), self.boxes[j].outputs[o].1))
            .collect();
        let fed: Vec<&EdgeAt> = self.edges.iter().filter(|ed| ed.from.0 == i).collect();
        if sources.is_empty() && fed.is_empty() {
            return None;
        }
        let mut rewire = Vec::new();
        for ed in fed {
            let Some(to) = self.boxes[ed.to.0].inputs.get(ed.to.1) else { continue };
            let ty = b.outputs[ed.from.1].1;
            let fitting = sources.iter().filter(|(_, t)| t.fits(to.ty));
            let source = fitting.clone().find(|(_, t)| *t == ty).or_else(|| fitting.clone().next());
            rewire.push((self.boxes[ed.to.0].key.clone(), to.name.clone(), source.map(|(r, _)| r.clone())));
        }
        Some(rewire)
    }

    /// The reroute point (wire, its index) under a point (graph units), the nearest within `reach`.
    fn point_at(&self, p: Pos2, reach: f32) -> Option<(usize, usize)> {
        let vias = self.edges.iter().map(|ed| &ed.via).chain(self.setting_wires.iter().map(|w| &w.via));
        vias.enumerate()
            .flat_map(|(e, via)| via.iter().enumerate().map(move |(k, q)| (e, k, q.distance(p))))
            .filter(|(_, _, d)| *d <= reach)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(e, k, _)| (e, k))
    }

    /// The wire under a point (graph units), as it is drawn, the nearest within `reach`: its edge, and the index a
    /// point added there takes among its points (the first when it has none: a wire bent around boxes gives up
    /// its bends to the point).
    fn wire_at(&self, p: Pos2, reach: f32) -> Option<(usize, usize)> {
        let mut best: Option<(f32, usize, usize)> = None;
        let n = self.edges.len();
        for e in 0..n + self.setting_wires.len() {
            let (route, via) = if e < n {
                (self.route(e), self.edges[e].via.len())
            } else {
                (self.setting_route(e - n), self.setting_wires[e - n].via.len())
            };
            let area = route.iter().fold(Rect::NOTHING, |r, q| r.union(Rect::from_min_max(*q, *q)));
            if !area.expand(reach).contains(p) {
                continue;
            }
            let path = wire_path(&route);
            for (k, w) in path.windows(2).enumerate() {
                let d = segment_distance(p, w[0], w[1]);
                if d <= reach && best.is_none_or(|(b, _, _)| d < b) {
                    // (the piece of the chain the segment is in, `SAMPLES` segments to a piece)
                    let at = if via == 0 { 0 } else { (k / SAMPLES).min(via) };
                    best = Some((d, e, at));
                }
            }
        }
        best.map(|(_, e, at)| (e, at))
    }

    /// The node and input a wire goes into (for a setting's wire, the key its points are kept under).
    fn wire_into(&self, e: usize) -> (String, String) {
        match self.edges.get(e) {
            Some(ed) => (self.boxes[ed.to.0].key.clone(), self.boxes[ed.to.0].inputs[ed.to.1].name.clone()),
            None => {
                let to = self.setting_wires[e - self.edges.len()].to;
                let b = &self.boxes[to.0];
                (b.key.clone(), crate::editor::setting_wire(&b.settings.rows[to.1].name))
            }
        }
    }

    /// The output a wire comes from (box, output), and the colour it is drawn in.
    fn wire_from(&self, e: usize) -> ((usize, usize), [u8; 4]) {
        match self.edges.get(e) {
            Some(ed) => (ed.from, ed.colour),
            None => {
                let w = &self.setting_wires[e - self.edges.len()];
                (w.from, w.colour)
            }
        }
    }

    fn hit(&self, p: Pos2, reach: f32) -> Option<Hit> {
        let candidates = self.grid.get(&cell(p))?;
        // drawn as cards: a card is all there is (no ports, no rows, no edge to resize)
        if self.zoom.get() > 0.0 {
            return candidates.iter().rev().find(|&&i| self.boxes[i].shown().contains(p)).map(|&i| Hit::Head(i));
        }
        for &i in candidates.iter().rev() {
            let b = &self.boxes[i];
            if let Some(o) = (0..b.outputs.len()).find(|&o| b.output_at(o).distance(p) <= reach) {
                return Some(Hit::Output(i, o));
            }
            if let Some(k) = (0..b.inputs.len()).find(|&k| b.input_at(k).distance(p) <= reach) {
                return Some(Hit::Input(i, k));
            }
            // (the sockets of the rows of settings, by arithmetic: only where the point is at the left edge)
            if (p.x - b.rect.left()).abs() <= reach
                && let Some(k) = b.settings_row_near(p.y)
                && b.settings.rows[k].feed.is_some()
                && b.setting_at(k).distance(p) <= reach
            {
                return Some(Hit::Socket(i, k));
            }
        }
        for &i in candidates.iter().rev() {
            let b = &self.boxes[i];
            if !b.source
                && (p.x - b.rect.right()).abs() <= reach * 0.5
                && (b.rect.top()..=b.rect.bottom()).contains(&p.y)
            {
                return Some(Hit::Edge(i));
            }
            if b.head().contains(p) {
                return Some(Hit::Head(i));
            }
            if b.fold().is_some_and(|f| f.contains(p)) {
                return Some(Hit::Fold(i));
            }
            if b.more_settings().is_some_and(|f| f.contains(p)) {
                return Some(Hit::Settings(i));
            }
            if b.rect.contains(p) {
                return Some(Hit::Body(i));
            }
        }
        None
    }

    /// The boxes within a rectangle (graph units).
    fn within(&self, view: Rect) -> Vec<usize> {
        let (a, z) = (cell(view.min), cell(view.max));
        let cells = (z.0 - a.0 + 1) as i64 * (z.1 - a.1 + 1) as i64;
        let mut out: Vec<usize> = if cells as usize > self.grid.len() {
            (0..self.boxes.len()).filter(|&i| self.boxes[i].rect.intersects(view)).collect()
        } else {
            let mut v = Vec::new();
            for cx in a.0..=z.0 {
                for cy in a.1..=z.1 {
                    if let Some(c) = self.grid.get(&(cx, cy)) {
                        v.extend(c.iter().copied().filter(|&i| self.boxes[i].rect.intersects(view)));
                    }
                }
            }
            v
        };
        out.sort_unstable();
        out.dedup();
        out
    }
}

type BTreeStatus = std::collections::BTreeMap<String, NodeStatus>;

/// A generation of the shapes no canvas had before: the GPU keeps the shapes it was given last and takes new ones
/// when their generation changes, so every editor's (a new model's, a template's) must differ from the others'.
fn next_generation() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The name of a new input reading `reference`: the node it comes from (`elevation.map`: `elevation`), the model's
/// input or the carried value; `_2`, `_3`... after it when a node has that name already.
pub fn new_input(reference: &str, taken: &[&str]) -> String {
    let base = match Ref::parse(reference) {
        Ok(Ref::Port { node, .. }) => node,
        Ok(Ref::Input(n) | Ref::Carried(n)) => n,
        Err(_) => "input".to_string(),
    };
    let base: String = base.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    let base = if base.is_empty() { "input".to_string() } else { base };
    (1..)
        .map(|k| if k == 1 { base.clone() } else { format!("{base}_{k}") })
        .find(|n| !taken.contains(&n.as_str()))
        .unwrap()
}

/// Zoomed out (`frames`): a frame around the boxes of each stage of the top level, its name above it (a model
/// without groups). A group's note under its box, when its box is wide enough on the screen.
fn stages_and_notes(
    painter: &egui::Painter,
    scene: &Scene,
    screen: &dyn Fn(Pos2) -> Pos2,
    view: Rect,
    frames_shown: bool,
    v: &egui::Visuals,
) {
    let mut frames: Vec<(crate::document::Stage, Rect)> = Vec::new();
    for (b, st) in scene.boxes.iter().zip(&scene.stage_of) {
        let Some(st) = st else { continue };
        match frames.iter_mut().find(|(s, _)| s == st) {
            Some((_, r)) => *r = r.union(b.rect),
            None => frames.push((*st, b.rect)),
        }
    }
    frames.sort_by_key(|(s, _)| *s);
    for (k, (st, r)) in frames.iter().enumerate() {
        if !frames_shown || !r.intersects(view) {
            continue;
        }
        let colour = crate::palette::class_colour(k);
        let on = Rect::from_min_max(screen(r.min), screen(r.max)).expand(10.0);
        painter.rect_filled(on, 8.0, colour.gamma_multiply(0.06));
        painter.rect_stroke(on, 8.0, Stroke::new(1.5, colour.gamma_multiply(0.7)), egui::StrokeKind::Outside);
        painter.text(
            on.left_top() + Vec2::new(2.0, -4.0),
            Align2::LEFT_BOTTOM,
            st.title(),
            FontId::proportional(15.0),
            colour,
        );
    }
    for b in scene.boxes.iter().filter(|b| b.op == terraflux_graph::GROUP && b.rect.intersects(view)) {
        let Some(note) = &b.note else { continue };
        let on = Rect::from_min_max(screen(b.rect.min), screen(b.rect.max));
        if on.width() < 90.0 {
            continue;
        }
        let mut job =
            egui::text::LayoutJob::simple(note.clone(), FontId::proportional(11.5), v.weak_text_color(), on.width());
        job.wrap.max_rows = 3;
        let galley = painter.layout_job(job);
        painter.galley(on.left_bottom() + Vec2::new(2.0, 4.0), galley, v.weak_text_color());
    }
}

/// A box as the graph figure draws it ([`crate::graph_figure`]): its geometry and texts in graph units, the
/// canvas's own, without a window or a font.
pub(crate) struct FigBox {
    pub key: String,
    /// What its header names it (the label of its operator while its id is the app's own).
    pub title: String,
    pub label: String,
    pub rect: Rect,
    pub source: bool,
    pub group: bool,
    pub container: bool,
    pub inside: usize,
    pub bypass: bool,
    pub frozen: bool,
    /// The type its header is tinted by (a box of data).
    pub tint: Option<Type>,
    /// Each input: its name, type, whether it is needed, whether it is connected, its port.
    pub inputs: Vec<(String, Type, bool, bool, Pos2)>,
    /// Each output: its name, type, its port.
    pub outputs: Vec<(String, Type, Pos2)>,
    /// The rows of settings and their sockets, the row that unfolds the others, and the line over them.
    pub settings: Vec<(SettingRow, Pos2)>,
    pub more: Option<(String, Pos2)>,
    pub settings_line: Option<f32>,
    /// The file it reads or writes, named at its foot.
    pub file: Option<String>,
}

/// A wire as the graph figure draws it: its sampled curve, the colour of what flows (the light theme's), whether
/// it feeds a setting.
pub(crate) struct FigWire {
    pub points: Vec<Pos2>,
    pub colour: Color32,
    pub setting: bool,
}

/// The scope `path` of a model laid out as the canvas does (the same boxes, rows and wires around the boxes),
/// for a figure: only the nodes `only` when given (what they read from the others, and the model's inputs not
/// used, left out). The model's inputs used come first. None when the scope does not exist.
pub(crate) fn figure_scene(
    model: &Model,
    path: &[String],
    only: Option<&[String]>,
    settings: bool,
) -> Option<(Vec<FigBox>, Vec<FigWire>)> {
    let all = model.scope(path)?;
    let nodes: Vec<Node> =
        all.iter().filter(|n| only.is_none_or(|o| o.contains(&n.id))).cloned().collect();
    let v = egui::Visuals::light();
    let none = HashSet::new();
    let bad = HashMap::new();
    let mut measure = |s: &str, f: &FontId| estimate(s, f);
    let scene = Scene::build(
        model,
        &nodes,
        standard(),
        path,
        &BTreeStatus::new(),
        &v,
        true,
        &none,
        settings.then_some((&none, &bad)),
        true,
        false,
        &mut measure,
    );
    let mut used = vec![false; scene.boxes.len()];
    for e in &scene.edges {
        used[e.from.0] = true;
        used[e.to.0] = true;
    }
    for w in &scene.setting_wires {
        used[w.from.0] = true;
        used[w.to.0] = true;
    }
    let boxes = scene
        .boxes
        .iter()
        .enumerate()
        .filter(|(i, b)| !b.source || used[*i])
        .map(|(_, b)| FigBox {
            key: b.key.clone(),
            title: b.title.clone(),
            label: b.label.clone(),
            rect: b.rect,
            source: b.source,
            group: b.op == terraflux_graph::GROUP,
            container: b.container,
            inside: b.inside,
            bypass: b.bypass,
            frozen: b.frozen,
            tint: b.tint(),
            inputs: b
                .inputs
                .iter()
                .enumerate()
                .filter(|(_, p)| !p.name.is_empty())
                .map(|(i, p)| (p.name.clone(), p.ty, p.required, p.connected, b.input_at(i)))
                .collect(),
            outputs: b.outputs.iter().enumerate().map(|(i, (n, t))| (n.clone(), *t, b.output_at(i))).collect(),
            settings: b.settings.rows.iter().enumerate().map(|(k, r)| (r.clone(), b.setting_at(k))).collect(),
            more: b.more_settings().map(|r| (b.settings.label.clone(), Pos2::new(r.left(), r.center().y))),
            settings_line: b.settings_line(),
            file: b.file.clone(),
        })
        .collect();
    let colour = |c: [u8; 4]| Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3]);
    let mut wires: Vec<FigWire> = (0..scene.edges.len())
        .map(|e| FigWire { points: scene.path(e), colour: colour(scene.edges[e].colour), setting: false })
        .collect();
    wires.extend((0..scene.setting_wires.len()).map(|w| FigWire {
        points: wire_path(&scene.setting_route(w)),
        colour: colour(scene.setting_wires[w].colour),
        setting: true,
    }));
    Some((boxes, wires))
}

/// What the entries of the selection's menu do.
const RENAME_MANY_HELP: &str = "all their ids from a pattern: {n} the number on the canvas, {id}, {op}, {file}";
const DELETE_MANY_HELP: &str = "the nodes selected taken away, with the connections into and out of them";
const USE_OWN_HELP: &str = "the setting stops reading another value (its wire is taken off), back to its own value";
const SHOW_SETTING_HELP: &str = "the setting always shown on the node's box, with those it chooses itself";
const HIDE_SETTING_HELP: &str = "the setting left off the node's box (the row that unfolds the others counts it)";
const DUPLICATE_SOURCE_HELP: &str = "another box of the same input below it, to move near what reads it: each node \
     takes its wire from the nearest box, so the wires do not cross the canvas";

const DUPLICATE_MANY_HELP: &str = "a copy of each node, a step down and to the right, reading what the originals \
     read (the links among the copied nodes go to the copies), the same as ctrl+D; the copies selected";
const CHANGE_FILE_HELP: &str = "the file this node reads, chosen in a dialog; its connections and settings stay \
     (a file let go on the node does the same)";
const DISCONNECT_MANY_HELP: &str = "every connection into the nodes selected taken off (what they read from the \
     others selected too); the values typed in stay";
const DISCONNECT_ONE_HELP: &str = "every connection into this node taken off (what it reads from other nodes); the \
     values typed in stay";
const RUN_MANY_HELP: &str = "the model run up to the nodes selected: what they need, nothing else (one run each of \
     those that no other selected needs, one after the other)";
const FREEZE_MANY_HELP: &str = "their results kept on disk next to the model and used instead of running them; \
     thaw: they run again";
const FIGURE_HELP: &str = "the graph of these nodes (or of the inside of the group) as SVG, PDF or PNG for a paper";
const BYPASS_MANY_HELP: &str = "the nodes turned off, their inputs passed on; on again when all were off";

fn align_help(how: Align) -> &'static str {
    match how {
        Align::Left => "the left edges of the boxes on the leftmost one; only x changes",
        Align::CentreX => "the horizontal centres of the boxes on the centre of them all; only x changes",
        Align::Right => "the right edges of the boxes on the rightmost one; only x changes",
        Align::Top => "the top edges of the boxes on the highest one; only y changes",
        Align::CentreY => "the vertical centres of the boxes on the centre of them all; only y changes",
        Align::Bottom => "the bottom edges of the boxes on the lowest one; only y changes",
        Align::SpreadX => "the same gap between the boxes, left to right; the outermost two stay",
        Align::SpreadY => "the same gap between the boxes, top to bottom; the outermost two stay",
        Align::Column => "the boxes one under the other in the order of their y, the first one staying",
        Align::Row => "the boxes side by side in the order of their x, the first one staying",
    }
}

/// The selection's menu (two or more nodes selected): what can be done to all of them at once, each in one step of
/// undo; an entry that does not fit says why when the pointer is over it. `link`: the box right-clicked and what
/// connecting the others selected to it would do.
/// `top`: the scope is the model's top level; `no_run` and `no_freeze`: why not (see [`EditorState`]).
fn selection_menu(
    ui: &mut Ui,
    chosen: &BTreeSet<String>,
    nodes: &[Node],
    (top, no_run, no_freeze): (bool, Option<&str>, Option<&str>),
    link: Option<(String, Vec<(String, String)>)>,
    actions: &mut Vec<Action>,
) {
    let n = chosen.iter().filter(|k| !editor::is_source(k)).count();
    let chosen: Vec<&Node> = nodes.iter().filter(|n| chosen.contains(&n.id)).collect();
    let c = crate::commands::cmd();
    let mut entry = |ui: &mut Ui, text: &str, help: &str, off: Option<&str>, action: Action| {
        let b = ui.add_enabled(off.is_none(), egui::Button::new(text)).on_hover_text(help);
        let b = match off {
            Some(why) => b.on_disabled_hover_text(why),
            None => b,
        };
        if b.clicked() {
            actions.push(action);
            ui.close();
        }
    };
    ui.label(egui::RichText::new(t!("{n} nodes selected", n)).strong());
    ui.separator();
    entry(ui, "Delete    Del", DELETE_MANY_HELP, None, Action::DeleteChosen);
    entry(ui, &format!("Duplicate    {c}D"), DUPLICATE_MANY_HELP, None, Action::DuplicateChosen);
    let reads = chosen.iter().any(|n| n.inputs.values().any(|s| matches!(s, Source::Ref(_))));
    let none = (!reads).then_some("none of them reads anything from another node: nothing to disconnect");
    entry(ui, "Rename...", RENAME_MANY_HELP, None, Action::RenameChosen);
    entry(ui, "Disconnect all their inputs", DISCONNECT_MANY_HELP, none, Action::DisconnectChosen);
    entry(ui, &format!("Group    {c}G"), GROUP_HELP, None, Action::Group);
    entry(ui, "Frame them", crate::notes::FRAME_HELP, None, Action::FrameChosen);
    entry(ui, "Export as a figure...", FIGURE_HELP, None, Action::Figure(None));
    ui.menu_button(t!("Align"), |ui| {
        let few = (n < 3).then_some("needs three nodes or more selected");
        for (text, how, off) in [
            ("Left edges", Align::Left, None),
            ("Horizontal centres", Align::CentreX, None),
            ("Right edges", Align::Right, None),
            ("Top edges", Align::Top, None),
            ("Vertical centres", Align::CentreY, None),
            ("Bottom edges", Align::Bottom, None),
            ("Distribute horizontally", Align::SpreadX, few),
            ("Distribute vertically", Align::SpreadY, few),
            ("In a column", Align::Column, None),
            ("In a row", Align::Row, None),
        ] {
            let key = align_key(how).map(crate::keymap::text).unwrap_or_default();
            let text = if key.is_empty() { text.to_string() } else { format!("{text}    {key}") };
            entry(ui, &text, align_help(how), off, Action::AlignChosen(how));
        }
    });
    ui.separator();
    let off = (!top).then_some("only the nodes of the top level run on their own");
    let off = off.or(no_run);
    entry(ui, "Run to them", RUN_MANY_HELP, off, Action::RunToChosen);
    // freeze when any is not frozen, else thaw
    let freeze = chosen.iter().any(|n| !n.frozen);
    let off = if freeze { no_freeze } else { None };
    let text = if freeze { "Freeze" } else { "Unfreeze" };
    entry(ui, text, FREEZE_MANY_HELP, off, Action::FreezeChosen(freeze));
    let text = if chosen.iter().all(|n| n.bypass) { "Turn them on    B" } else { "Bypass    B" };
    entry(ui, text, BYPASS_MANY_HELP, None, Action::BypassChosen);
    // (the others selected connected to the box right-clicked, as its own menu offers)
    if let Some((key, links)) = link {
        ui.separator();
        let text = format!("Connect the others selected to {key}");
        entry(ui, &text, CONNECT_MANY_HELP, None, Action::ConnectMany { node: key, links });
    }
}

/// Draw the scope; what the user did. `revision` and `status_rev` change when the model and the nodes' states
/// do (the scene is made again then only). `bad_settings`: the settings of this scope's nodes the check has a
/// problem with (`node.setting`: whether an error, else a warning), changing with the model.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    model: &Model,
    r: &Registry,
    st: &mut EditorState,
    selected: Option<&str>,
    status: &BTreeStatus,
    revision: u64,
    status_rev: u64,
    shown: Option<(&str, &str)>,
    problems: &HashMap<String, Vec<(bool, String)>>,
    bad_settings: &HashMap<String, bool>,
    layers: &HashMap<String, usize>,
    checks: &HashMap<String, crate::checks::Verdict>,
    breakpoints: &HashSet<String>,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let Some(nodes) = model.scope(&st.path) else {
        st.path.clear();
        return actions;
    };
    // one level in or out: a zoom between the scopes (going in, the group's box as the scope left had it)
    let mut zoom_to: Option<(bool, String, Rect)> = None;
    if st.shown != st.path {
        let old = std::mem::replace(&mut st.shown, st.path.clone());
        if st.path.len() == old.len() + 1 && st.path.starts_with(&old) {
            let id = &st.path[old.len()];
            if let (Some(s), Some(cam)) = (st.scene.as_ref().filter(|s| s.key.1 == old), st.cameras.get(&old))
                && let Some(&i) = s.index.get(id.as_str())
            {
                zoom_to = Some((true, id.clone(), mapped(s.boxes[i].rect, cam)));
            }
        } else if old.len() > st.path.len() && old.starts_with(&st.path) {
            zoom_to = Some((false, old[st.path.len()].clone(), Rect::NOTHING));
        }
    }
    // (built again when the model, the place in it, the nodes' states or the theme change)
    let (colours, minimap_on, around, on, thumbs) = {
        let s = crate::settings::get();
        (s.node_colours, s.minimap, s.wires_around, s.node_settings, s.node_thumbs)
    };
    let key =
        (revision, st.path.clone(), status_rev, crate::theme::current().name, colours, st.folds, around, on, thumbs);
    if st.scene.as_ref().is_none_or(|s| s.key != key) {
        // the texts measured in the fonts they are written in
        let v = ui.visuals().clone();
        let mut scene = ui.ctx().fonts_mut(|f| {
            // (a monospace text of plain letters: its count of them times the width of one, every glyph of the font
            // as wide; the others glyph by glyph)
            let mut measure = |s: &str, font: &FontId| {
                if font.family == egui::FontFamily::Monospace && s.is_ascii() {
                    s.len() as f32 * f.glyph_width(font, 'x')
                } else {
                    s.chars().map(|c| f.glyph_width(font, c)).sum::<f32>()
                }
            };
            let settings = on.then_some((&st.settings_open, bad_settings));
            Scene::build(
                model,
                nodes,
                r,
                &st.path,
                status,
                &v,
                colours,
                &st.unfolded,
                settings,
                around,
                thumbs,
                &mut measure,
            )
        });
        st.generation = next_generation();
        scene.key = key;
        Arc::get_mut(&mut scene.shapes).unwrap().generation = st.generation;
        st.scene = Some(scene);
    }
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    st.rect = Some(rect);
    // a selection is of a scope: another scope, none
    if st.chosen_in != st.path {
        st.chosen.clear();
        st.chosen_in = st.path.clone();
    }
    if let Some(s) = selected
        && st.chosen.is_empty()
        && nodes.iter().any(|n| n.id == s)
    {
        st.chosen.insert(s.to_string());
    }
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    let (all, none) = ui.input(|i| (crate::keymap::peek(i, "canvas_select_all"), i.key_pressed(egui::Key::Escape)));
    if !typing && all && (resp.hovered() || resp.has_focus() || !st.chosen.is_empty()) {
        st.chosen = nodes.iter().map(|n| n.id.clone()).collect();
    }
    if !typing && none {
        // (the panel of a node's settings closes first)
        if st.panel.take().is_none() {
            st.chosen.clear();
        }
        st.note_chosen = None;
    }
    let adding = ui.input(|i| i.modifiers.shift || i.modifiers.command);
    let scene = st.scene.as_ref().unwrap();
    let path = st.path.clone();
    // the notes and frames of the scope where they are as the frame begins (what the pointer holds)
    let notes_now = {
        let painter = ui.painter_at(rect);
        let measure = crate::notes::measurer(&painter);
        crate::notes::layout(model, &path, &|id| scene.index.get(id).map(|&i| scene.boxes[i].rect), &measure, None)
    };
    // F: the nodes selected in view (none selected: the whole graph, as Home)
    let mut framed = None;
    if std::mem::take(&mut st.framing) {
        let union =
            st.chosen.iter().filter_map(|k| scene.index.get(k).map(|&i| scene.boxes[i].rect)).reduce(|a, b| a.union(b));
        match union {
            Some(u) => framed = Some(Camera::fitting_to(u, rect.size(), 1.75)),
            None => st.fit = true,
        }
    }
    let before = st.cameras.get(&path).copied();
    if st.fit || !st.cameras.contains_key(&path) {
        st.cameras.insert(path.clone(), Camera::fitting(scene.bounds, rect.size()));
        st.fit = false;
    }
    if let Some(c) = framed {
        st.cameras.insert(path.clone(), c);
    }
    // a node asked for (found, gone to): its box in the middle of the canvas, at least at a readable zoom
    if let Some(id) = st.centre.take()
        && let Some(&i) = scene.index.get(id.as_str())
    {
        let cam = st.cameras.get_mut(&path).unwrap();
        cam.zoom = cam.zoom.clamp(0.7, 3.0);
        cam.pan = rect.size() / 2.0 - scene.boxes[i].rect.center().to_vec2() * cam.zoom;
    }
    // the move glides (as long as egui's animations: none when they are off); a scope entered or left has its zoom
    let secs = ui.style().animation_time * 3.0;
    if let Some(b) = before
        && zoom_to.is_none()
        && secs > 0.0
        && st.cameras[&path] != b
    {
        let now = ui.input(|i| i.time);
        // (a move begun while another glides starts from where that one is)
        let from = match &st.glide {
            Some((f, t, d, p)) if *p == path => {
                let e = 1.0 - (1.0 - ((now - t) as f32 / d).clamp(0.0, 1.0)).powi(3);
                let to = b;
                Camera { pan: f.pan + (to.pan - f.pan) * e, zoom: f.zoom + (to.zoom - f.zoom) * e }
            }
            _ => b,
        };
        st.glide = Some((from, now, secs, path.clone()));
    }
    if let Some((entering, id, boxed)) = zoom_to {
        // (as long as egui's animations: none when they are off)
        let secs = ui.style().animation_time * 3.6;
        let of = if entering { Some(scene.bounds) } else { scene.index.get(id.as_str()).map(|&i| scene.boxes[i].rect) };
        let now = ui.input(|i| i.time);
        st.transit = of
            .filter(|_| secs > 0.0)
            .and_then(|of| Transit::new(entering, of, boxed, &st.cameras[&path], rect.size(), now, secs));
    }
    let cam = st.cameras.get_mut(&path).unwrap();
    // (under 0.6 the boxes are cards: what the pointer finds, and where the wires end)
    scene.set_zoom(cam.zoom);
    // the minimap, over the canvas (made after it: its widgets are on top, the canvas gets neither its clicks nor
    // its wheel): shown when the scope does not fit the view; a click or a drag on it moves the view
    st.mini = None;
    let mut mini = None;
    let mut reopen = None;
    let mut drawn_button = None;
    let mut closing = None;
    let view_now = Rect::from_min_max((-cam.pan / cam.zoom).to_pos2(), ((rect.size() - cam.pan) / cam.zoom).to_pos2());
    if st.transit.is_none() && !view_now.contains_rect(scene.bounds) {
        if minimap_on {
            mini = Minimap::new(scene.bounds, rect);
        } else if rect.width() > 300.0 && rect.height() > 200.0 {
            reopen = Some(Minimap::reopen(rect));
        }
    }
    if let Some(m) = mini {
        st.mini = Some(m.rect);
        let id = ui.id().with("minimap");
        let r = ui.interact(m.rect, id, Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Minimap"));
        let r = r.on_hover_text(t!("click or drag to move the view")).on_hover_cursor(egui::CursorIcon::Crosshair);
        let centre = ((rect.size() / 2.0 - cam.pan) / cam.zoom).to_pos2();
        if r.drag_started()
            && let Some(o) = ui.input(|i| i.pointer.press_origin())
        {
            // held by the view's rectangle: it follows the pointer from where it was taken (else by its centre)
            st.mini_grab = if view_now.contains(m.back(o)) { m.back(o) - centre } else { Vec2::ZERO };
        }
        if (r.dragged() || r.clicked())
            && let Some(p) = r.interact_pointer_pos()
        {
            let g = m.back(p) - if r.dragged() { st.mini_grab } else { Vec2::ZERO };
            st.glide = None;
            cam.pan = rect.size() / 2.0 - g.to_vec2() * cam.zoom;
        }
    }
    // (hiding it and showing it again, kept with the settings)
    if let Some(m) = mini {
        let b = ui.interact(m.close(), ui.id().with("minimap hide"), Sense::click());
        b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Hide the minimap"));
        closing = Some(b.hovered());
        if b.on_hover_text(t!("hide the minimap (a button in the corner brings it back)")).clicked() {
            crate::settings::update(|s| s.minimap = false);
            ui.ctx().request_repaint();
        }
    }
    if let Some(b) = reopen {
        let r = ui.interact(b, ui.id().with("minimap show"), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Show the minimap"));
        let hot = r.hovered();
        if r.on_hover_text(t!("show the minimap: the model does not fit the view")).clicked() {
            crate::settings::update(|s| s.minimap = true);
            ui.ctx().request_repaint();
        }
        // (drawn with the rest, over the canvas)
        drawn_button = Some((b, hot));
    }
    // the wheel zooms around the pointer
    if let Some(p) = resp.hover_pos() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = pinch * (scroll / 300.0).exp();
        if factor != 1.0 {
            st.glide = None;
            let under = (p - rect.min - cam.pan) / cam.zoom;
            cam.zoom = (cam.zoom * factor).clamp(0.03, 3.0);
            cam.pan = p - rect.min - under * cam.zoom;
            scene.set_zoom(cam.zoom);
        }
    }
    let to_world = |p: Pos2, cam: &Camera| ((p - rect.min - cam.pan) / cam.zoom).to_pos2();
    let reach = |cam: &Camera| (PORT + 3.0).max(8.0 / cam.zoom);
    // a drag: a connection from an output, the nodes selected moved, a box of selection; the view with the
    // middle or the right button
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(o) = ui.input(|i| i.pointer.press_origin())
    {
        let w = to_world(o, cam);
        // a reroute point: moved
        let point = scene.point_at(w, reach(cam)).map(|(e, k)| {
            let (node, port) = scene.wire_into(e);
            Drag::Point(e, k, node, port)
        });
        st.drag = Some(if let Some(d) = point {
            d
        } else {
            match scene.hit(w, reach(cam)) {
                Some(Hit::Output(i, k)) => {
                    let b = &scene.boxes[i];
                    Drag::Connect(b.reference(k), b.output_at(k), scene.along(&st.chosen, i, k), false)
                }
                // a connection taken off an input, carried by the pointer (dropped on an input: moved there)
                Some(Hit::Input(i, k)) if scene.boxes[i].inputs[k].connected => match scene.feeding(i, k) {
                    Some((j, o)) => {
                        let b = &scene.boxes[i];
                        actions.push(Action::Disconnect { node: b.key.clone(), port: b.inputs[k].name.clone() });
                        st.carried = Some((b.key.clone(), b.inputs[k].name.clone(), b.inputs[k].ty));
                        Drag::Connect(scene.boxes[j].reference(o), scene.boxes[j].output_at(o), Vec::new(), true)
                    }
                    None => Drag::Select(w),
                },
                // the wire of a setting that reads a value, taken off its socket and carried by the pointer (the
                // setting goes back to its own value; dropped on an input or a row: read there)
                Some(Hit::Socket(i, k)) if scene.boxes[i].settings.rows[k].reads => {
                    match scene.setting_wires.iter().find(|w| w.to == (i, k)) {
                        Some(sw) => {
                            let (b, from) = (&scene.boxes[i], &scene.boxes[sw.from.0]);
                            actions.push(Action::SetParam {
                                node: b.key.clone(),
                                name: b.settings.rows[k].name.clone(),
                                text: String::new(),
                            });
                            st.carried = None;
                            Drag::Connect(from.reference(sw.from.1), from.output_at(sw.from.1), Vec::new(), true)
                        }
                        None => Drag::Select(w),
                    }
                }
                // the socket of a free setting: a connection drawn from it to an output
                Some(Hit::Socket(i, k)) if !scene.boxes[i].source && scene.boxes[i].settings.rows[k].feed.is_some() => {
                    let (b, row) = (&scene.boxes[i], &scene.boxes[i].settings.rows[k]);
                    Drag::FeedSetting(b.key.clone(), row.name.clone(), row.feed.unwrap_or(Type::Any), b.setting_at(k))
                }
                // a free input: a connection drawn from it to an output
                Some(Hit::Input(i, k)) if !scene.boxes[i].source && !scene.boxes[i].inputs[k].name.is_empty() => {
                    let b = &scene.boxes[i];
                    Drag::Feed(b.key.clone(), b.inputs[k].name.clone(), b.inputs[k].ty, b.input_at(k))
                }
                // a node's right edge: its width
                Some(Hit::Edge(i)) => {
                    let b = &scene.boxes[i];
                    Drag::Resize(b.key.clone(), b.rect.left(), b.fitted)
                }
                // a node, or the box of something the scope reads: moved
                Some(Hit::Head(i) | Hit::Body(i) | Hit::Fold(i) | Hit::Settings(i) | Hit::Socket(i, _)) => {
                    let key = &scene.boxes[i].key;
                    // ctrl held (the drag has begun: a ctrl+click was a click): copies dragged, the originals stay;
                    // a node out of the selection alone
                    let (ctrl, alt) = ui.input(|i| (i.modifiers.command, i.modifiers.alt));
                    if ctrl && !alt && !scene.boxes[i].source {
                        let keys: Vec<&String> =
                            if st.chosen.contains(key) { st.chosen.iter().collect() } else { vec![key] };
                        let corners: Vec<(String, Pos2)> = keys
                            .into_iter()
                            .filter_map(|k| scene.index.get(k).map(|&j| (j, k)))
                            .filter(|(j, _)| !scene.boxes[*j].source)
                            .map(|(j, k)| (k.clone(), scene.boxes[j].rect.min))
                            .collect();
                        Drag::Copy(w, corners)
                    } else {
                        if !st.chosen.contains(key) {
                            if !adding {
                                st.chosen.clear();
                            }
                            st.chosen.insert(key.clone());
                            actions.push(Action::Select(key.clone()));
                        }
                        let corners = st
                            .chosen
                            .iter()
                            .filter_map(|k| scene.index.get(k).map(|&j| (k.clone(), scene.boxes[j].rect.min)))
                            .collect();
                        Drag::Move(w, corners, alt)
                    }
                }
                // a frame held by its title: its nodes moved; a note: moved
                _ => match crate::notes::hit(&notes_now, w) {
                    Some(l) if l.frame => Drag::Move(
                        w,
                        l.nodes
                            .iter()
                            .filter_map(|k| scene.index.get(k).map(|&j| (k.clone(), scene.boxes[j].rect.min)))
                            .collect(),
                        false,
                    ),
                    Some(l) => Drag::Note(l.id.clone(), w, l.rect.min),
                    None => Drag::Select(w),
                },
            }
        });
    }
    if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
        st.glide = None;
        cam.pan += resp.drag_delta();
    }
    let pointer = resp.hover_pos().or(ui.input(|i| i.pointer.interact_pos()));
    // escape while copies are dragged: no copies (and the selection stays); while a free input's wire is: none
    if matches!(st.drag, Some(Drag::Copy(..) | Drag::Feed(..) | Drag::FeedSetting(..)))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        st.drag = None;
    }
    let mut moved = Vec::new();
    let mut resized = None;
    // a reroute point dragged: moved in the model and (below) in the scene at once
    let mut moved_point = None;
    if let (Some(Drag::Point(e, k, node, port)), Some(q)) = (&st.drag, pointer)
        && resp.dragged()
    {
        let p = to_world(q, cam);
        actions.push(Action::MoveWirePoint { node: node.clone(), port: port.clone(), index: *k, to: [p.x, p.y] });
        moved_point = Some((*e, *k, p));
    }
    if let (Some(Drag::Resize(id, left, need)), Some(q)) = (&st.drag, pointer)
        && resp.dragged()
    {
        // never narrower than its texts need
        let w = (to_world(q, cam).x - left).max(*need).round();
        actions.push(Action::Resize(id.clone(), Some(w)));
        resized = scene.index.get(id).map(|&i| (i, w));
    }
    if let (Some(Drag::Move(from, corners, _)), Some(q)) = (&st.drag, pointer)
        && resp.dragged()
    {
        // the group keeps its shape, anywhere on the canvas
        let d = to_world(q, cam) - *from;
        for (id, c) in corners {
            let p = *c + d;
            actions.push(Action::Move(id.clone(), [p.x, p.y]));
            if let Some(&i) = scene.index.get(id) {
                moved.push((i, p));
            }
        }
    }
    // a note dragged: in the model, and drawn there at once
    let mut note_moving = None;
    if let (Some(Drag::Note(id, from, was)), Some(q)) = (&st.drag, pointer) {
        let p = *was + (to_world(q, cam) - *from);
        if resp.dragged() {
            actions.push(Action::MoveNote(id.clone(), [p.x, p.y]));
        }
        note_moving = Some((id.clone(), p));
    }
    let boxed = match (&st.drag, pointer) {
        (Some(Drag::Select(from)), Some(q)) => Some(Rect::from_two_pos(*from, to_world(q, cam))),
        _ => None,
    };
    // nodes let go: the wires go around them too then (not while they were dragged)
    let settle = resp.drag_stopped() && matches!(st.drag, Some(Drag::Move(..) | Drag::Resize(..)));
    if resp.drag_stopped() {
        // nodes in no frame let go in one: they join it
        if let Some(Drag::Move(_, corners, _)) = &st.drag {
            let framed: HashSet<&str> =
                notes_now.iter().filter(|l| l.frame).flat_map(|l| l.nodes.iter().map(String::as_str)).collect();
            for (id, _) in corners.iter().filter(|(k, _)| !framed.contains(k.as_str())) {
                if let Some(&i) = scene.index.get(id)
                    && let Some(f) = crate::notes::frame_at(&notes_now, scene.boxes[i].rect.center(), &[])
                {
                    actions.push(Action::JoinFrame(f.id.clone(), id.clone()));
                }
            }
        }
        // copies dragged, let go: made there, selected
        if let (Some(Drag::Copy(from, corners)), Some(q)) = (&st.drag, pointer) {
            let d = to_world(q, cam) - *from;
            if !corners.is_empty() && d.length() > 0.0 {
                let ids = corners.iter().map(|(k, _)| k.clone()).collect();
                actions.push(Action::DragCopy { ids, by: [d.x, d.y] });
            }
        }
        // a node let go over a connection goes in the middle of it; one dragged with alt is lifted out of its
        // connections (the connections it was in joined again)
        if let (Some(Drag::Move(_, corners, alt)), Some(q)) = (&st.drag, pointer)
            && let [(id, _)] = corners.as_slice()
            && let Some(&i) = scene.index.get(id)
        {
            if *alt {
                if let Some(rewire) = scene.lifting(i) {
                    actions.push(Action::Lift { node: id.clone(), rewire });
                }
            } else if let Some(at) = scene.insertion(i, to_world(q, cam)) {
                actions.push(Action::Insert {
                    node: id.clone(),
                    from: at.from,
                    input: at.input,
                    out: at.out,
                    to: at.to,
                    to_port: at.to_port,
                });
            }
        }
        // the nodes selected dragged together: all into the node they are let go on (new inputs of a node that
        // takes any; else, let go on the node itself, its free inputs that fit, in order)
        let many = match (&st.drag, pointer) {
            (Some(Drag::Connect(reference, from, along, _)), Some(q)) if !along.is_empty() => {
                let all: Vec<(String, Pos2)> =
                    std::iter::once((reference.clone(), *from)).chain(along.iter().cloned()).collect();
                match scene.hit(to_world(q, cam), reach(cam)) {
                    Some(Hit::Input(i, _)) => scene.links_into(i, &all, true).map(|l| (i, l)),
                    Some(Hit::Head(i) | Hit::Body(i) | Hit::Fold(i) | Hit::Settings(i)) => {
                        scene.links_into(i, &all, false).map(|l| (i, l))
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some((i, links)) = many {
            actions.push(Action::ConnectMany { node: scene.boxes[i].key.clone(), links });
        } else if let (Some(Drag::Connect(reference, _, along, false)), Some(q)) = (&st.drag, pointer)
            && crate::editor::in_group(model, &path)
            && along.is_empty()
            && group_zone(rect).contains(q)
            && scene.hit(to_world(q, cam), reach(cam)).is_none()
        {
            // inside a group, let go on the edge of the scope: an output of the group
            actions.push(Action::ExposeOutput(reference.clone()));
        } else if let (Some(Drag::Connect(reference, _, along, carried)), Some(q)) = (&st.drag, pointer) {
            // on an input; on a node that takes any (its place of a new input, or anywhere on it): a new one,
            // named as what it reads
            // a connection carried off an input and let go on a connected one that it and the one there fit each
            // other's: the two are exchanged (else it replaces the one there, as any connection let go on an input)
            let swap = st.carried.as_ref().filter(|_| *carried).and_then(|f| {
                scene.swap_with(f, reference, to_world(q, cam), reach(cam)).map(|s| ((f.0.clone(), f.1.clone()), s))
            });
            if let Some((from, (node, port, _))) = &swap {
                actions.push(Action::Swap {
                    reference: reference.clone(),
                    from: from.clone(),
                    node: node.clone(),
                    port: port.clone(),
                });
            }
            // on a row of settings that may read it (anywhere on the row when its type fits, on the socket whatever
            // it is: the check tells why when it does not): the setting reads it
            let over = scene.hit(to_world(q, cam), reach(cam));
            let row_drop = match over {
                Some(Hit::Socket(i, k)) => Some((i, k, true)),
                Some(Hit::Body(i)) if cam.zoom >= PORTS_FROM => {
                    scene.boxes[i].row_at(to_world(q, cam)).map(|k| (i, k, false))
                }
                _ => None,
            }
            .filter(|_| swap.is_none())
            .filter(|&(i, k, socket)| {
                scene.boxes[i].settings.rows[k]
                    .feed
                    .is_some_and(|want| socket || scene.output_type(reference).is_none_or(|t| feeds(t, want)))
            });
            let port = match over {
                _ if swap.is_some() || row_drop.is_some() => None,
                Some(Hit::Input(i, k)) if !scene.boxes[i].inputs[k].name.is_empty() => {
                    Some((i, scene.boxes[i].inputs[k].name.clone()))
                }
                Some(Hit::Input(i, _) | Hit::Head(i) | Hit::Body(i))
                    if scene.boxes[i].inputs.last().is_some_and(|p| p.name.is_empty()) =>
                {
                    let names: Vec<&str> = scene.boxes[i].inputs.iter().map(|p| p.name.as_str()).collect();
                    Some((i, new_input(reference, &names)))
                }
                // on a node: the free input of its (shown or folded) that what is dragged fits; a list when several do
                Some(Hit::Head(i) | Hit::Body(i) | Hit::Fold(i) | Hit::Settings(i)) if !scene.boxes[i].source => {
                    let b = &scene.boxes[i];
                    let ty = scene.output_type(reference);
                    let free: Vec<(String, Type)> = b
                        .inputs
                        .iter()
                        .filter(|p| !p.connected && !p.name.is_empty())
                        .map(|p| (p.name.clone(), p.ty))
                        .chain(b.folded.iter().cloned())
                        .filter(|(_, t)| ty.is_none_or(|ty| ty.fits(*t)))
                        .collect();
                    match free.as_slice() {
                        [(port, _)] => Some((i, port.clone())),
                        [] => None,
                        _ => {
                            st.picking = Some(Pick {
                                reference: reference.clone(),
                                node: b.key.clone(),
                                ports: free,
                                at: pointer.unwrap_or_default(),
                            });
                            None
                        }
                    }
                }
                // on the empty canvas: the search of the operators that take it, the one chosen born here,
                // connected (a connection taken off an input only stays off)
                None if !*carried && rect.contains(q) => {
                    let mut rest: Vec<&(String, Pos2)> = along.iter().filter(|(r, _)| r != reference).collect();
                    rest.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
                    let mut refs: Vec<String> = vec![reference.clone()];
                    for (r, _) in rest {
                        if !refs.contains(r) {
                            refs.push(r.clone());
                        }
                    }
                    let refs = refs
                        .into_iter()
                        .map(|r| {
                            let ty = scene.output_type(&r);
                            (r, ty)
                        })
                        .collect();
                    let at = to_world(q, cam);
                    st.quick = Some(crate::builder::Quick::for_wire(crate::builder::Wire {
                        refs,
                        at: [at.x, at.y],
                        screen: q,
                    }));
                    None
                }
                _ => None,
            };
            if let Some((i, port)) = port {
                actions.push(Action::Connect { reference: reference.clone(), node: scene.boxes[i].key.clone(), port });
            }
            if let Some((i, k, _)) = row_drop {
                actions.push(Action::ConnectSetting {
                    reference: reference.clone(),
                    node: scene.boxes[i].key.clone(),
                    name: scene.boxes[i].settings.rows[k].name.clone(),
                });
            }
        }
        // a free input's wire let go: on an output that fits it, connected; on the empty canvas, the search of the
        // operators that give what it takes (elsewhere, or on one that does not fit: nothing)
        if let (Some(Drag::Feed(node, port, ty, _)), Some(q)) = (&st.drag, pointer) {
            match scene.hit(to_world(q, cam), reach(cam)) {
                Some(Hit::Output(j, o)) if scene.boxes[j].outputs[o].1.fits(*ty) => {
                    actions.push(Action::Connect {
                        reference: scene.boxes[j].reference(o),
                        node: node.clone(),
                        port: port.clone(),
                    });
                }
                None if rect.contains(q) => {
                    let at = to_world(q, cam);
                    st.quick = Some(crate::builder::Quick::for_feed(crate::builder::Feed {
                        node: node.clone(),
                        port: port.clone(),
                        ty: *ty,
                        at: [at.x, at.y],
                        screen: q,
                    }));
                }
                _ => {}
            }
        }
        // a free setting's wire let go on an output that feeds it: the setting reads it (the check tells if not)
        if let (Some(Drag::FeedSetting(node, name, ty, _)), Some(q)) = (&st.drag, pointer)
            && let Some(Hit::Output(j, o)) = scene.hit(to_world(q, cam), reach(cam))
            && feeds(scene.boxes[j].outputs[o].1, *ty)
        {
            actions.push(Action::ConnectSetting {
                reference: scene.boxes[j].reference(o),
                node: node.clone(),
                name: name.clone(),
            });
        }
        // the nodes in the box: the selection (added to it with shift or ctrl)
        if let Some(r) = boxed {
            if !adding {
                st.chosen.clear();
            }
            for i in scene.within(r) {
                if !scene.boxes[i].source && r.intersects(scene.boxes[i].shown()) {
                    st.chosen.insert(scene.boxes[i].key.clone());
                }
            }
            if st.chosen.len() == 1 {
                actions.push(Action::Select(st.chosen.first().unwrap().clone()));
            }
        }
        st.drag = None;
    }
    // clicks
    let at = resp.interact_pointer_pos().map(|p| to_world(p, cam));
    if resp.clicked()
        && let Some(w) = at
    {
        // a note or a frame's title: selected (Delete takes it away)
        st.note_chosen = match scene.hit(w, reach(cam)) {
            None => crate::notes::hit(&notes_now, w).map(|l| l.id.clone()),
            Some(_) => None,
        };
        // a setting being edited stays open only for the click that opened it (a field typed in is kept: set)
        let mut closed = st.choice_closed.take();
        match st.editing.take() {
            Some(SettingEdit { node, name, how: Editing::Text { text, init, .. }, .. }) if text != init => {
                actions.push(Action::SetParam { node, name, text });
            }
            // (a list still open: this click closes it)
            Some(SettingEdit { node, name, how: Editing::Choice { .. }, .. }) => closed = Some((node, name)),
            _ => {}
        }
        let hit = scene.hit(w, reach(cam));
        match hit {
            Some(Hit::Output(i, k)) if !scene.boxes[i].source => {
                actions.push(Action::Preview(scene.boxes[i].key.clone(), scene.boxes[i].outputs[k].0.clone()));
            }
            // a click on the area of a result's picture: what a click on its output does; empty, a reader asks for its
            // file and another node is selected
            Some(Hit::Body(i))
                if cam.zoom >= PORTS_FROM && scene.boxes[i].thumb_rect().is_some_and(|t| t.contains(w)) =>
            {
                let b = &scene.boxes[i];
                if let Some(k) = b.thumb {
                    let port = &b.outputs[k].0;
                    let pictured = pictured(st.thumbs.as_ref(), &st.path, &b.key, port, status);
                    if !pictured {
                        st.chosen.clear();
                        st.chosen.insert(b.key.clone());
                    }
                    actions.extend(thumb_click(&b.op, &b.key, port, pictured));
                }
            }
            Some(Hit::Fold(i)) => {
                let key = scene.boxes[i].key.clone();
                if !st.unfolded.remove(&key) {
                    st.unfolded.insert(key);
                }
                st.folds += 1;
                ui.ctx().request_repaint();
            }
            Some(Hit::Settings(i)) => {
                let key = scene.boxes[i].key.clone();
                if !st.settings_open.remove(&key) {
                    st.settings_open.insert(key);
                }
                st.folds += 1;
                ui.ctx().request_repaint();
            }
            Some(Hit::Head(i) | Hit::Body(i) | Hit::Input(i, _) | Hit::Socket(i, _) | Hit::Edge(i)) => {
                let key = scene.boxes[i].key.clone();
                if adding {
                    // shift or ctrl: one more, or one less
                    if !st.chosen.remove(&key) {
                        st.chosen.insert(key.clone());
                        actions.push(Action::Select(key));
                    }
                } else {
                    st.chosen.clear();
                    st.chosen.insert(key.clone());
                    actions.push(Action::Select(key));
                }
            }
            None if !adding => {
                st.chosen.clear();
                st.panel = None;
            }
            _ => {}
        }
        // a click on the gear of a box opens its settings
        if !adding
            && cam.zoom >= PORTS_FROM
            && let Some(Hit::Head(i)) = hit
            && !scene.boxes[i].source
            && scene.boxes[i].gear().contains(w)
        {
            actions.push(Action::OpenSettings(scene.boxes[i].key.clone(), None));
        }
        // a click on a row of settings (not a drag: it moved the node) also edits the setting, by its kind
        if !adding
            && cam.zoom >= PORTS_FROM
            && let Some(Hit::Body(i)) = hit
            && !scene.boxes[i].source
            && let Some(k) = scene.boxes[i].row_at(w)
            // (the row whose list a press just closed: a click on it again closes the list, it does not open it)
            && closed.as_ref().is_none_or(|(n, name)| {
                *n != scene.boxes[i].key || scene.boxes[i].settings.rows.get(k).is_none_or(|row| row.name != *name)
            })
        {
            match start_edit(&scene.boxes[i], k, nodes, r, &path) {
                Some(Ok(a)) => actions.push(a),
                Some(Err(e)) => st.editing = Some(e),
                // (what the box does not edit: the panel beside it does)
                None => actions.push(Action::OpenSettings(
                    scene.boxes[i].key.clone(),
                    scene.boxes[i].settings.rows.get(k).map(|row| row.name.clone()),
                )),
            }
        }
    }
    // a click on the file the foot of a file operator names (not a drag): another one is chosen
    if resp.clicked()
        && let Some(w) = at
        && !adding
        && cam.zoom >= PORTS_FROM
        && let Some(Hit::Body(i)) = scene.hit(w, reach(cam))
        && scene.boxes[i].foot_picks()
        && scene.boxes[i].foot().is_some_and(|f| f.contains(w))
    {
        actions.push(Action::ChoosePath { node: scene.boxes[i].key.clone(), name: "path".into(), folder: false });
    }
    // a right click on a connected input takes its connection away
    if resp.secondary_clicked()
        && let Some(w) = at
        && let Some(Hit::Input(i, k)) = scene.hit(w, reach(cam))
        && scene.boxes[i].inputs[k].connected
        && !scene.boxes[i].source
    {
        let b = &scene.boxes[i];
        actions.push(Action::Disconnect { node: b.key.clone(), port: b.inputs[k].name.clone() });
    }
    // a right click on a reroute point: its menu (its wire's node and input, its index)
    if resp.secondary_clicked() {
        st.menu_point = at.and_then(|w| scene.point_at(w, reach(cam))).map(|(e, k)| {
            let (node, port) = scene.wire_into(e);
            (node, port, k)
        });
    }
    // a right click on a node, or on the box of something the scope reads: its menu (elsewhere none)
    if resp.secondary_clicked() {
        let hit = at.and_then(|w| match scene.hit(w, reach(cam)) {
            Some(Hit::Head(i) | Hit::Body(i) | Hit::Socket(i, _)) => Some(i),
            _ => None,
        });
        // (on a row of settings: what it offers is first in the node's menu)
        st.menu_row = at.filter(|_| cam.zoom >= PORTS_FROM).and_then(|w| {
            let (i, k) = match scene.hit(w, reach(cam)) {
                Some(Hit::Socket(i, k)) => (i, k),
                Some(Hit::Body(i)) => match scene.boxes[i].row_at(w) {
                    Some(k) => (i, k),
                    // (the file its foot names: the menu of its `path`)
                    None if scene.boxes[i].foot_picks() && scene.boxes[i].foot().is_some_and(|f| f.contains(w)) => {
                        return Some((scene.boxes[i].key.clone(), "path".to_string()));
                    }
                    None => return None,
                },
                _ => return None,
            };
            let b = &scene.boxes[i];
            (!b.source).then(|| (b.key.clone(), b.settings.rows[k].name.clone()))
        });
        st.menu = hit.map(|i| (scene.boxes[i].key.clone(), scene.boxes[i].op.clone()));
        // on the empty canvas: a note there, or the menu of the note or frame under the pointer
        st.menu_at = at;
        st.menu_note = at
            .filter(|w| scene.hit(*w, reach(cam)).is_none())
            .and_then(|w| crate::notes::hit(&notes_now, w))
            .map(|l| l.id.clone());
        st.menu_links = hit.and_then(|i| {
            let all = scene.chosen_outputs(&st.chosen, i);
            if all.is_empty() { None } else { scene.links_into(i, &all, false) }
        });
        // two or more selected: a node of them, or the background, opens the selection's menu
        let many = st.chosen.iter().filter(|k| !crate::editor::is_source(k)).count() >= 2;
        st.menu_many = many
            && match hit {
                Some(i) => st.chosen.contains(&scene.boxes[i].key),
                None => at.is_some_and(|w| scene.hit(w, reach(cam)).is_none()),
            };
    }
    resp.context_menu(|ui| {
        if let Some((node, port, index)) = st.menu_point.clone() {
            if ui
                .button(t!("Remove point"))
                .on_hover_text(
                    t!("the wire's reroute point taken away; the wire is drawn plain again (or through the points left)"),
                )
                .clicked()
            {
                actions.push(Action::RemoveWirePoint { node, port, index });
                ui.close();
            }
            return;
        }
        if let Some(id) = st.menu_note.clone() {
            match model.notes.iter().find(|n| n.id == id) {
                Some(n) => crate::notes::menu(ui, n, &mut actions),
                None => ui.close(),
            }
            return;
        }
        if st.menu_many {
            let links = st.menu_links.clone().zip(st.menu.clone()).map(|(l, (k, _))| (k, l));
            let why = (st.path.is_empty(), st.no_run, st.no_freeze);
            selection_menu(ui, &st.chosen, nodes, why, links, &mut actions);
            return;
        }
        let Some((key, op)) = st.menu.clone() else {
            // the empty canvas: a note there
            match st.menu_at {
                Some(w) => {
                    if ui.button(t!("Add a note here")).on_hover_text(crate::notes::ADD_HELP).clicked() {
                        actions.push(Action::AddNote([w.x, w.y]));
                        ui.close();
                    }
                    // the views kept by name in the model (1 to 9 over the canvas)
                    let mut asks = Vec::new();
                    crate::places::menu_button(ui, model, false, true, &mut asks);
                    actions.extend(asks.into_iter().map(Action::Place));
                }
                None => ui.close(),
            }
            return;
        };
        let mut item = |ui: &mut Ui, text: &str, help: &str, action: Action| {
            if ui.button(text).on_hover_text(help).clicked() {
                actions.push(action);
                ui.close();
            }
        };
        let c = crate::commands::cmd();
        let copies = !crate::editor::copies_of(model, &st.path, crate::editor::base_ref(&key)).is_empty();
        if let Some(name) = crate::editor::base_ref(&key).strip_prefix('$') {
            item(ui, "Make it a node", MAKE_NODE_HELP, Action::InputToNode(name.to_string()));
            item(ui, &format!("Duplicate    {c}D"), DUPLICATE_SOURCE_HELP, Action::DuplicateSource(key.clone()));
            if copies {
                item(
                    ui,
                    "Delete this box",
                    "only this box of the input taken away; the others stay, and what read it reads the nearest",
                    Action::RemoveSource(key.clone()),
                );
            }
            item(
                ui,
                "Delete the input",
                "the model's input taken away, all its boxes; what read it reads nothing",
                Action::RemoveInput(name.to_string()),
            );
        } else if crate::editor::is_source(&key) {
            ui.label(egui::RichText::new(source_help(&key)).weak());
            item(ui, &format!("Duplicate    {c}D"), DUPLICATE_SOURCE_HELP, Action::DuplicateSource(key.clone()));
            if copies {
                item(
                    ui,
                    "Delete this box",
                    "only this box taken away; the others stay",
                    Action::RemoveSource(key.clone()),
                );
            }
        } else {
            let c = crate::commands::cmd();
            let this = nodes.iter().find(|n| n.id == key);
            // the row of settings it was opened on: its own value back, or hidden from the box (or shown again)
            if let (Some(n), Some((_, name))) = (this, st.menu_row.as_ref().filter(|(k, _)| *k == key)) {
                let (node, name) = (key.clone(), name.clone());
                let file = is_file_path(&n.op, &name);
                // a file operator's `path`: chosen in a dialog (first in the menu)
                if file && !n.params.get(&name).is_some_and(|v| terraflux_graph::setting_ref(v).is_some()) {
                    let help = if crate::node_view::writes_path(&n.op) {
                        "where the file is written, chosen in a dialog"
                    } else {
                        "the file, chosen in a dialog"
                    };
                    let (node1, name1) = (node.clone(), name.clone());
                    item(ui, "Choose a file...", help, Action::ChoosePath { node: node1, name: name1, folder: false });
                    if crate::node_view::folder_path(&n.op) {
                        let help = if n.op.starts_with("swat.") {
                            "a TxtInOut folder (with file.cio)"
                        } else {
                            "every raster of a folder, as one stack"
                        };
                        let (node, name) = (node.clone(), name.clone());
                        item(ui, "Choose a folder...", help, Action::ChoosePath { node, name, folder: true });
                    }
                }
                // (the file its foot names is no row: nothing to hide, no separator)
                if file && file_of(n).is_some() {
                    ui.separator();
                } else if n.params.get(&name).is_some_and(|v| terraflux_graph::setting_ref(v).is_some()) {
                    let text = String::new();
                    item(ui, "Use a value of its own", USE_OWN_HELP, Action::SetParam { node, name, text });
                    ui.separator();
                } else {
                    if n.hidden.contains(&name) {
                        let show = Action::ShowSetting { node, name, show: true };
                        item(ui, "Show on the node", SHOW_SETTING_HELP, show);
                    } else {
                        let show = Action::ShowSetting { node, name, show: false };
                        item(ui, "Hide from the node", HIDE_SETTING_HELP, show);
                    }
                    ui.separator();
                }
            }
            let on = st.menu_row.as_ref().filter(|(k, _)| *k == key).map(|(_, name)| name.clone());
            item(ui, "Settings...", SETTINGS_HELP, Action::OpenSettings(key.clone(), on));
            // the settings its box folds: each can be shown on it
            let folded = this.map(|n| folded_settings(n, r)).unwrap_or_default();
            if !folded.is_empty() {
                ui.menu_button(t!("Show on the node"), |ui| {
                    // (a long list: scrolled)
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for name in folded {
                            let show = Action::ShowSetting { node: key.clone(), name: name.clone(), show: true };
                            item(ui, &name, SHOW_SETTING_HELP, show);
                        }
                    });
                });
            }
            ui.separator();
            // the nodes selected (besides this one): all connected to it
            if let Some(links) = st.menu_links.clone() {
                let nodes: BTreeSet<&str> = links.iter().map(|(r, _)| r.split('.').next().unwrap_or(r)).collect();
                let text = match (links.len(), nodes.len()) {
                    (1, _) => "Connect the node selected here".to_string(),
                    (n, k) if n == k => format!("Connect the {n} nodes selected here"),
                    (n, _) => format!("Connect the {n} outputs selected here"),
                };
                item(ui, &text, CONNECT_MANY_HELP, Action::ConnectMany { node: key.clone(), links });
                ui.separator();
            }
            // the nodes selected (this one among them): grouped, a node of their own
            let chosen = st.chosen.iter().filter(|k| !crate::editor::is_source(k)).count();
            if chosen >= 2 && st.chosen.contains(&key) {
                item(ui, &format!("Group the {chosen} nodes selected    {c}G"), GROUP_HELP, Action::Group);
                ui.separator();
            }
            if op == terraflux_graph::GROUP {
                item(ui, "Open the group", OPEN_GROUP_HELP, Action::Enter(key.clone()));
                item(ui, "Export as a figure...", FIGURE_HELP, Action::Figure(Some(key.clone())));
                item(ui, &format!("Ungroup    {c}shift+G"), UNGROUP_HELP, Action::Ungroup(key.clone()));
                item(ui, "Give it the outputs of its last nodes", EXPOSE_LAST_HELP, Action::ExposeLast(key.clone()));
            }
            if op == terraflux_graph::GROUP || op == "raster.calc" {
                item(ui, "Save as my node...", SAVE_MINE_HELP, Action::SaveMine(key.clone()));
                ui.separator();
            }
            item(ui, &format!("Duplicate    {c}D"), DUPLICATE_MANY_HELP, Action::DuplicateNodes(vec![key.clone()]));
            item(ui, "Run on a folder...", crate::node_view::FOLDER_HELP, Action::RunOnFolder(key.clone()));
            // (a node of the user's has no page of its own)
            if this.is_some_and(|n| n.uses.is_none()) && r.sig(&op).is_some() {
                let help = "this operator's page in the operator reference, in the browser";
                if ui.button(t!("Open its documentation")).on_hover_text(help).clicked() {
                    crate::docs::open(&crate::docs::page(&crate::docs::op_url(&op)));
                    ui.close();
                }
            }
            if crate::builder::reads_file(&op) {
                item(ui, "Change file...", CHANGE_FILE_HELP, Action::ChangeFile(key.clone()));
            }
            if op == "raster.read" && st.path.is_empty() {
                item(ui, "Make it an input of the model", MAKE_INPUT_HELP, Action::NodeToInput(key.clone()));
            }
            // in a frame: taken out of it
            if let Some(f) = model.notes_of(&st.path).find(|n| n.nodes.contains(&key)) {
                let title = if f.title().is_empty() { f.id.clone() } else { f.title().to_string() };
                item(
                    ui,
                    &format!("Take it out of the frame \"{title}\""),
                    "the frame goes around the others only; the node stays where it is",
                    Action::LeaveFrame(f.id.clone(), key.clone()),
                );
            }
            // (greyed when it reads nothing from another node)
            let reads = nodes
                .iter()
                .find(|n| n.id == key)
                .is_some_and(|n| n.inputs.values().any(|s| matches!(s, Source::Ref(_))));
            let b =
                ui.add_enabled(reads, egui::Button::new(t!("Disconnect all inputs"))).on_hover_text(DISCONNECT_ONE_HELP);
            let b = if reads {
                b
            } else {
                b.on_disabled_hover_text(t!("it reads nothing from another node: nothing to disconnect"))
            };
            if b.clicked() {
                actions.push(Action::DisconnectAll(key.clone()));
                ui.close();
            }
        }
    });
    if resp.double_clicked()
        && let Some(w) = at
    {
        match scene.hit(w, reach(cam)) {
            // a double click on the right edge: as wide as the texts need
            Some(Hit::Edge(i)) => actions.push(Action::Resize(scene.boxes[i].key.clone(), None)),
            // (a row of settings the box edits: its clicks edit it, a double click does not open the node)
            Some(Hit::Body(i))
                if cam.zoom >= PORTS_FROM
                    && scene.boxes[i]
                        .row_at(w)
                        .is_some_and(|k| scene.boxes[i].settings.rows[k].kind != Kind::Complex) => {}
            // (the file a click on its foot chooses, and the place of the picture of a node that asks for its file:
            // their clicks act, a double click does not open the node)
            Some(Hit::Body(i))
                if cam.zoom >= PORTS_FROM
                    && (scene.boxes[i].foot().is_some_and(|f| scene.boxes[i].foot_picks() && f.contains(w))
                        || scene.boxes[i].needs_path()
                            && scene.boxes[i].thumb_rect().is_some_and(|t| t.contains(w))) => {}
            Some(Hit::Head(i) | Hit::Body(i)) if !scene.boxes[i].source => {
                let b = &scene.boxes[i];
                // (a node with nothing to show, a reader without its file among them: nothing, see show_in_viewer)
                actions.push(if b.container { Action::Enter(b.key.clone()) } else { Action::Open(b.key.clone()) });
            }
            // on a reroute point: taken away; on a wire (nothing else under the pointer): a point there
            _ => {
                // a note or a frame's title: its text edited
                if scene.hit(w, reach(cam)).is_none()
                    && let Some(l) = crate::notes::hit(&notes_now, w)
                {
                    actions.push(Action::EditNote(l.id.clone()));
                } else if let Some((e, k)) = scene.point_at(w, reach(cam)) {
                    let (node, port) = scene.wire_into(e);
                    actions.push(Action::RemoveWirePoint { node, port, index: k });
                } else if scene.hit(w, reach(cam)).is_none()
                    && let Some((e, k)) = scene.wire_at(w, reach(cam))
                {
                    let (node, port) = scene.wire_into(e);
                    actions.push(Action::AddWirePoint { node, port, index: k, at: [w.x, w.y] });
                }
            }
        }
    }
    // the pointer over a right edge, or dragging it: a cursor that says so
    let on_edge = matches!(st.drag, Some(Drag::Resize(..)))
        || (st.drag.is_none()
            && resp.hover_pos().is_some_and(|p| matches!(scene.hit(to_world(p, cam), reach(cam)), Some(Hit::Edge(_)))));
    if on_edge {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let mut cam = *cam;
    // a transition going on: the view drawn from a camera on its way, a veil over it (input passes through to
    // the scene as it is)
    let mut veil = None;
    if let Some(t) = &st.transit {
        match t.at(ui.input(|i| i.time), &cam) {
            Some((c, shown, frame)) => {
                (cam, veil) = (c, Some((1.0 - shown, frame)));
                ui.ctx().request_repaint();
            }
            None => st.transit = None,
        }
    }
    // a move of the camera going on: drawn from a camera on its way, easing out
    if st.transit.is_none()
        && let Some((from, start, secs, p)) = &st.glide
    {
        let t = ((ui.input(|i| i.time) - start) as f32 / secs).clamp(0.0, 1.0);
        if t >= 1.0 || *p != path {
            st.glide = None;
        } else {
            let e = 1.0 - (1.0 - t).powi(3);
            cam = Camera { pan: from.pan + (cam.pan - from.pan) * e, zoom: from.zoom + (cam.zoom - from.zoom) * e };
            ui.ctx().request_repaint();
        }
    }
    // (what is on the screen: a point is found in the nodes drawn, not where a glide is going to)
    st.drawn = Some(cam);
    // the nodes dragged move in the scene at once (the model's places follow through the actions)
    if !moved.is_empty() {
        st.generation = next_generation();
        let generation = st.generation;
        let scene = st.scene.as_mut().unwrap();
        for (i, p) in moved {
            scene.move_box(i, p, generation);
        }
    }
    if settle {
        st.generation = next_generation();
        let generation = st.generation;
        st.scene.as_mut().unwrap().settle(generation);
    }
    if let Some((e, k, p)) = moved_point {
        st.generation = next_generation();
        let generation = st.generation;
        st.scene.as_mut().unwrap().move_point(e, k, p, generation);
    }
    // the node resized changes in the scene at once too
    if let Some((i, w)) = resized {
        st.generation = next_generation();
        let generation = st.generation;
        let state = status.get(&st.scene.as_ref().unwrap().boxes[i].key).copied();
        st.scene.as_mut().unwrap().resize_box(i, w, state, ui.visuals(), generation);
    }
    let scene = st.scene.as_ref().unwrap();
    let screen = |p: Pos2| rect.min + cam.pan + p.to_vec2() * cam.zoom;
    // the notes and frames, behind the boxes: a frame around its nodes where they are now, a note dragged where it is
    {
        let painter = ui.painter_at(rect);
        let measure = crate::notes::measurer(&painter);
        let moving = note_moving.as_ref().map(|(id, p): &(String, Pos2)| (id.as_str(), *p));
        let boxed = |id: &str| scene.index.get(id).map(|&i| scene.boxes[i].rect);
        let laid = crate::notes::layout(model, &path, &boxed, &measure, moving);
        crate::notes::draw(&painter, &laid, &screen, cam.zoom, ui.visuals(), st.note_chosen.as_deref());
    }
    crate::notes::editor(ui.ctx(), &mut st.note_editing, st.note_window_at, &mut actions);
    // the GPU draws the boxes, ports and connections
    let v = ui.visuals().clone();
    // (as the camera is now: under 0.6 the boxes are cards, their wires ending at them)
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(
        rect,
        Canvas { shapes: scene.drawn(cam.zoom, &v), size: rect.size().into(), origin: cam.pan.into(), zoom: cam.zoom },
    ));
    let painter = ui.painter_at(rect);
    // where a node is on the screen: its box, or its card
    let shown_on = |b: &BoxAt| {
        let r = b.shown();
        Rect::from_min_max(screen(r.min), screen(r.max))
    };
    // the weak texts on a box: between the weak and the plain text, to read on the box's lighter grey
    let faint = v.weak_text_color().lerp_to_gamma(v.text_color(), 0.5);
    // Times: each box washed in a warm colour by its share of the scope's time (the slowest the warmest)
    let in_scope: f64 = st.times.values().map(|(t, _, _)| *t).sum();
    // (the corners of what is drawn of a box, `units` of the graph for its box, as the card's under 0.6)
    let round = |units: f32| {
        if cam.zoom >= PORTS_FROM { units * cam.zoom } else { CARD_RADIUS.max(units * cam.zoom) }
    };
    if st.times_shown && in_scope > 0.0 {
        let radius = round(crate::theme::shape().node_radius);
        for b in &scene.boxes {
            let Some((t, _, _)) = st.times.get(&b.key) else { continue };
            let share = (*t / in_scope) as f32;
            let on_screen = shown_on(b);
            if share >= 0.01 && on_screen.intersects(rect) {
                painter.rect_filled(on_screen, radius, heat(share).gamma_multiply(0.15 + 0.4 * share.sqrt()));
            }
        }
    }
    // the texts of the boxes in view: the nodes' names never smaller than can be read (in the middle of their
    // boxes when the ports' names are not written), cut to their boxes; the operators and the ports' names when
    // the zoom makes them readable
    let view = Rect::from_min_max(to_world(rect.min, &cam), to_world(rect.max, &cam));
    let size = |s: f32| ((s * cam.zoom) * 2.0).round() / 2.0;
    let in_view = scene.within(view);
    let ports = cam.zoom >= PORTS_FROM;
    // where the marks at the right of a node are (`left`: the distance from its right edge, graph units, when it is
    // drawn whole; on its card, pixels from its right edge, on its middle), and how big they are
    // (on a card the marks present sit side by side from its right edge: the light of its state, a problem's mark,
    // a check's badge; `slot` is which of them it is)
    let mark_at = |b: &BoxAt, left: f32, slot: usize| {
        if ports {
            screen(b.rect.right_top() + Vec2::new(-left, 10.0))
        } else {
            let present = [status.contains_key(&b.key), problems.contains_key(&b.key), checks.contains_key(&b.key)];
            let before = present[..slot].iter().filter(|p| **p).count();
            shown_on(b).right_center() - Vec2::new(CARD_LIGHT_AT + CARD_MARK * before as f32, 0.0)
        }
    };
    let mark_radius = if ports { (6.0 * cam.zoom).max(3.5) } else { 5.5 };
    // (zoomed far out over thousands of nodes, the boxes alone)
    if in_view.len() <= 600 || ports {
        for &i in &in_view {
            let b = &scene.boxes[i];
            if !ports {
                // a card: the family's icon and the node's name in the middle of it, as much of them as its
                // width allows, left of its marks
                let on_screen = shown_on(b);
                if on_screen.width() < 18.0 {
                    continue;
                }
                let clip = painter.with_clip_rect(on_screen.intersect(rect));
                let ink = b.family.colour(v.dark_mode);
                let ink = if b.bypass { ink.gamma_multiply(0.5) } else { ink };
                let strong = v.strong_text_color();
                let mid = on_screen.center().y;
                // the room: from after the band to before the marks at the right
                let marks = [status.contains_key(&b.key), problems.contains_key(&b.key), checks.contains_key(&b.key)]
                    .iter()
                    .filter(|m| **m)
                    .count();
                let reserve = if marks == 0 { 0.0 } else { CARD_LIGHT_AT + CARD_MARK * (marks - 1) as f32 + 6.0 };
                let x0 = on_screen.left() + if b.source { 8.0 } else { 2.0 + CARD_BAND + 7.0 };
                let room = on_screen.right() - reserve - 5.0 - x0;
                let width = |text: &str, size: f32| {
                    painter.layout_no_wrap(text.to_string(), FontId::proportional(size), strong).size().x
                };
                let with_icon = !b.source;
                // the name whole with the icon at 13 px, at 12, without it at 13, at 12; else cut (four letters at
                // least) with the icon, without it; else the icon alone; else nothing
                let whole = [(true, 13.0), (true, 12.0), (false, 13.0), (false, 12.0)]
                    .into_iter()
                    .filter(|(icon, _)| with_icon || !icon)
                    .find(|&(icon, size)| width(&b.title, size) + if icon { CARD_ICON_ADVANCE } else { 0.0 } <= room);
                let cut = [(true, 13.0), (false, 12.0)].into_iter().filter(|(icon, _)| with_icon || !icon).find(
                    |&(icon, size)| {
                        let head: String = b.title.chars().take(4).chain(['…']).collect();
                        width(&head, size) + if icon { CARD_ICON_ADVANCE } else { 0.0 } <= room
                    },
                );
                let Some((icon, size)) = whole.or(cut) else {
                    if with_icon {
                        let at = on_screen.center();
                        clip.text(
                            at,
                            Align2::CENTER_CENTER,
                            b.family.icon(),
                            crate::family::icon_font(ui.ctx(), 15.0),
                            ink,
                        );
                    }
                    continue;
                };
                let mut x = x0;
                if icon {
                    let font = crate::family::icon_font(ui.ctx(), 15.0);
                    clip.text(Pos2::new(x, mid), Align2::LEFT_CENTER, b.family.icon(), font, ink);
                    x += CARD_ICON_ADVANCE;
                }
                let mut job =
                    egui::text::LayoutJob::simple_singleline(b.title.clone(), FontId::proportional(size), strong);
                job.wrap = egui::text::TextWrapping {
                    max_width: room - if icon { CARD_ICON_ADVANCE } else { 0.0 },
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                let galley = painter.layout_job(job);
                clip.galley(Pos2::new(x, mid - galley.size().y / 2.0), galley, strong);
                continue;
            }
            let on_screen = Rect::from_min_max(screen(b.rect.min), screen(b.rect.max));
            if on_screen.width() < NAME_ROOM {
                continue;
            }
            let font = FontId::proportional(size(14.0).max(NAME_MIN));
            // (the family's icon before an operator's name, when the box has room for it too)
            let icon_w = font.size * ICON_W / 14.0;
            let icon = !b.source && on_screen.width() - 16.0 * cam.zoom.max(0.5) - icon_w >= 0.0;
            let shift = if icon { icon_w } else { 0.0 };
            let room = on_screen.width() - 16.0 * cam.zoom.max(0.5) - 14.0 * cam.zoom - shift;
            // (a copy of an input's box is named as the input)
            let name = b.title.as_str();
            let mut job =
                egui::text::LayoutJob::simple_singleline(name.to_string(), font.clone(), v.strong_text_color());
            job.wrap = egui::text::TextWrapping {
                max_width: room.max(8.0),
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let galley = painter.layout_job(job);
            let at = screen(b.rect.min) + Vec2::new(8.0, 5.0) * cam.zoom + Vec2::new(shift, 0.0);
            if icon {
                let clip = on_screen.expand(2.0).intersect(rect);
                let ink = b.family.colour(v.dark_mode);
                let ink = if b.bypass { ink.gamma_multiply(0.5) } else { ink };
                painter.with_clip_rect(clip).text(
                    Pos2::new(at.x - shift + 1.0 * cam.zoom.max(0.5), at.y + galley.size().y / 2.0),
                    Align2::LEFT_CENTER,
                    b.family.icon(),
                    crate::family::icon_font(ui.ctx(), font.size * 0.95),
                    ink,
                );
            }
            painter.with_clip_rect(on_screen.expand(2.0).intersect(rect)).galley(at, galley, v.strong_text_color());
            if let (Some(f), Some(file)) = (b.foot(), &b.file) {
                // (a file operator's: the folder icon at the right end, the name before it)
                let icon = if b.foot_picks() { FOLDER_W } else { 0.0 };
                if icon > 0.0 && ports {
                    let hot = ui
                        .input(|i| i.pointer.hover_pos())
                        .is_some_and(|q| Rect::from_min_max(screen(f.min), screen(f.max)).contains(q));
                    painter.text(
                        screen(Pos2::new(f.right() - 8.0, f.center().y + 0.5)),
                        Align2::RIGHT_CENTER,
                        egui_phosphor::regular::FOLDER_OPEN,
                        crate::family::icon_font(ui.ctx(), size(12.0)),
                        if hot { crate::theme::accent() } else { v.weak_text_color() },
                    );
                }
                painter.text(
                    screen(Pos2::new(f.left() + 8.0, f.center().y + 0.5)),
                    Align2::LEFT_CENTER,
                    file_label(file, ((f.width() - 16.0 - icon) / estimate("x", &file_font())).max(8.0) as usize),
                    FontId::monospace(size(10.5)),
                    faint,
                );
            }
            let top = screen(b.rect.min);
            if !b.source {
                // a node of data's operator in the colour of the type it gives, when asked
                let colour =
                    b.tint().filter(|_| scene.key.4).and_then(|t| type_colour(t, v.dark_mode)).unwrap_or(faint);
                if b.op == terraflux_graph::GROUP {
                    // a group: the icon of a stack of cards, and what is inside it
                    let accent = crate::theme::accent();
                    let look = group_look(
                        v.dark_mode,
                        v.widgets.inactive.bg_fill,
                        v.widgets.noninteractive.bg_stroke.color,
                        accent,
                        crate::theme::canvas(),
                        v.strong_text_color(),
                    );
                    let accent = look.ink;
                    let card = |x: f32, y: f32| {
                        Rect::from_min_size(top + Vec2::new(x, y) * cam.zoom, Vec2::new(9.0, 7.0) * cam.zoom)
                    };
                    let radius = 1.5 * cam.zoom;
                    painter.rect_stroke(
                        card(8.0, 25.0),
                        radius,
                        Stroke::new(1.0, accent.gamma_multiply(0.55)),
                        egui::StrokeKind::Inside,
                    );
                    painter.rect_filled(card(10.5, 22.0), radius, v.widgets.inactive.bg_fill);
                    painter.rect_stroke(card(10.5, 22.0), radius, Stroke::new(1.3, accent), egui::StrokeKind::Inside);
                    painter.text(
                        top + Vec2::new(24.0, 21.0) * cam.zoom,
                        Align2::LEFT_TOP,
                        format!("group  ·  {} node{}", b.inside, if b.inside == 1 { "" } else { "s" }),
                        FontId::monospace(size(11.0)),
                        accent,
                    );
                } else {
                    painter.text(
                        top + Vec2::new(8.0, 21.0) * cam.zoom,
                        Align2::LEFT_TOP,
                        &b.label,
                        FontId::monospace(size(11.0)),
                        colour,
                    );
                }
            }
            if !b.source {
                painter.text(
                    screen(b.gear().center()),
                    Align2::CENTER_CENTER,
                    "⚙",
                    FontId::proportional(size(12.5)),
                    faint,
                );
            }
            for (k, p) in b.inputs.iter().enumerate() {
                let (name, colour) =
                    if p.name.is_empty() { (NEW_INPUT, faint) } else { (p.name.as_str(), v.text_color()) };
                painter.text(
                    screen(b.input_at(k)) + Vec2::new(9.0, 0.0) * cam.zoom,
                    Align2::LEFT_CENTER,
                    name,
                    FontId::monospace(size(11.0)),
                    colour,
                );
            }
            if let Some(f) = b.fold() {
                painter.text(
                    screen(Pos2::new(f.left() + 9.0, f.center().y)),
                    Align2::LEFT_CENTER,
                    fold_label(b.folded.len(), b.unfolded),
                    FontId::monospace(size(10.5)),
                    faint,
                );
            }
            // the settings: the name at the left, the value at the right cut to the box (the texts were made with
            // the scene)
            for (k, row) in b.settings.rows.iter().enumerate() {
                let y = screen(Pos2::new(b.rect.left(), b.setting_row(k).center().y)).y;
                let colour = match row.problem {
                    Some(true) => v.error_fg_color,
                    Some(false) => v.warn_fg_color,
                    None => v.text_color(),
                };
                let name = painter.text(
                    Pos2::new(on_screen.left() + 9.0 * cam.zoom, y),
                    Align2::LEFT_CENTER,
                    &row.name,
                    FontId::monospace(size(11.0)),
                    colour,
                );
                // a file's row: the folder icon at its right end (the accent under the pointer), the value before it
                let mut end = on_screen.right() - 9.0 * cam.zoom;
                if row.kind == Kind::File {
                    let hot = ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| {
                        let r = b.setting_row(k);
                        Rect::from_min_max(screen(r.min), screen(r.max)).contains(q)
                    });
                    painter.text(
                        Pos2::new(end, y),
                        Align2::RIGHT_CENTER,
                        egui_phosphor::regular::FOLDER_OPEN,
                        crate::family::icon_font(ui.ctx(), size(12.0)),
                        if hot { crate::theme::accent() } else { v.weak_text_color() },
                    );
                    end -= FOLDER_W * cam.zoom;
                }
                if row.value.is_empty() {
                    continue;
                }
                let ink = if row.reads || row.value == CHOOSE && !row.given {
                    crate::theme::accent()
                } else if row.given {
                    v.text_color()
                } else {
                    faint
                };
                let room = end - name.right() - 8.0 * cam.zoom;
                let mut job =
                    egui::text::LayoutJob::simple_singleline(row.value.clone(), FontId::monospace(size(11.0)), ink);
                job.wrap = egui::text::TextWrapping {
                    max_width: room.max(8.0),
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                let galley = painter.layout_job(job);
                let at = Pos2::new(end - galley.size().x, y - galley.size().y / 2.0);
                painter.galley(at, galley, ink);
            }
            if let Some(f) = b.more_settings() {
                painter.text(
                    screen(Pos2::new(f.left() + 9.0, f.center().y)),
                    Align2::LEFT_CENTER,
                    &b.settings.label,
                    FontId::monospace(size(10.5)),
                    faint,
                );
            }
            for (k, (name, _)) in b.outputs.iter().enumerate() {
                if !name.is_empty() {
                    painter.text(
                        screen(b.output_at(k)) - Vec2::new(9.0, 0.0) * cam.zoom,
                        Align2::RIGHT_CENTER,
                        name,
                        FontId::monospace(size(11.0)),
                        v.text_color(),
                    );
                }
            }
        }
    }
    // the pictures of the results in the boxes whole in view: the one the thread made of the output (the family's icon
    // on an inset until it is there, and for a node not run or failed), asked of the session by the key, once a result
    // (drawn under the faded box of an out-of-date node: its picture dimmer)
    if ports && scene.key.8 {
        let prefix: String = st.path.iter().map(|q| format!("{q}/")).collect();
        let thumbs = st.thumbs.get_or_insert_with(|| crate::thumbs::Thumbs::new(ui.ctx()));
        let ppp = ui.ctx().pixels_per_point();
        let snap = |p: Pos2| Pos2::new((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp);
        let hair = v.widgets.noninteractive.bg_stroke.color;
        for &i in &in_view {
            let b = &scene.boxes[i];
            let (Some(k), Some(t)) = (b.thumb, b.thumb_rect()) else { continue };
            let area = Rect::from_min_max(snap(screen(t.min)), snap(screen(t.max)));
            if area.width() < 8.0 || !area.intersects(rect) {
                continue;
            }
            let state = status.get(&b.key).copied();
            let (fill, _, _) = box_look(b, state, &v);
            let clip = painter.with_clip_rect(area.expand(1.0).intersect(rect));
            // the inset: a shade between the box and the canvas, a hairline of the box's stroke at its edge
            clip.rect_filled(area, 4.0, fill.lerp_to_gamma(crate::theme::canvas(), 0.45));
            let key = (format!("{prefix}{}", b.key), b.outputs[k].0.clone());
            st.thumb_asks.push(ThumbAsk { node: b.key.clone(), port: b.outputs[k].0.clone(), key: key.clone() });
            let texture = thumbs.get(ui.ctx(), &key).filter(|_| matches!(state, Some(s) if s != NodeStatus::Failed));
            match texture {
                Some(tex) => {
                    // letterboxed in the area, centred, the corners round, sampled smoothly (the texture's own
                    // filter); dimmer out of date (the faded box over it takes some more)
                    let [w, h] = tex.size();
                    let room = area.shrink(3.0);
                    let k = (room.width() / w as f32).min(room.height() / h as f32);
                    let size = Vec2::new(w as f32 * k, h as f32 * k);
                    let at = Rect::from_center_size(room.center(), size);
                    let at = Rect::from_min_max(snap(at.min), snap(at.max));
                    let alpha = if state == Some(NodeStatus::Outdated) { 0.62 } else { 1.0 };
                    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                    clip.add(
                        egui::epaint::RectShape::filled(at, 3.0, Color32::WHITE.gamma_multiply(alpha))
                            .with_texture(tex.id(), uv),
                    );
                }
                // the node asks for its file: the place says so, in the accent (brighter under the pointer)
                None if b.needs_path() => {
                    let hot = ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| area.contains(q));
                    let accent = crate::theme::accent();
                    let ink = if hot { accent } else { accent.gamma_multiply(0.8) };
                    if hot {
                        clip.rect_filled(area, 4.0, accent.gamma_multiply(0.10));
                    }
                    let big = (24.0 * cam.zoom).clamp(14.0, 40.0);
                    let label = if crate::node_view::writes_path(&b.op) { "choose where to write" } else { CHOOSE };
                    let small = (12.0 * cam.zoom).clamp(8.0, 18.0);
                    let c = area.center();
                    clip.text(
                        Pos2::new(c.x, c.y - small * 0.7),
                        Align2::CENTER_CENTER,
                        egui_phosphor::regular::FOLDER_OPEN,
                        crate::family::icon_font(ui.ctx(), big),
                        ink,
                    );
                    clip.text(
                        Pos2::new(c.x, c.y + big * 0.5 + small * 0.2),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(small),
                        ink,
                    );
                }
                None => {
                    let size = (26.0 * cam.zoom).clamp(14.0, 40.0);
                    clip.text(
                        area.center(),
                        Align2::CENTER_CENTER,
                        b.family.icon(),
                        crate::family::icon_font(ui.ctx(), size),
                        b.family.colour(v.dark_mode).gamma_multiply(0.3),
                    );
                }
            }
            clip.rect_stroke(area, 4.0, Stroke::new(1.0, hair.gamma_multiply(0.55)), egui::StrokeKind::Inside);
        }
    }
    // the nodes whose result is out of date: the box and its texts slightly faded into the canvas, a hollow amber
    // light where the state's light would be (what it tells on hover)
    for &i in &in_view {
        let b = &scene.boxes[i];
        if status.get(&b.key) != Some(&NodeStatus::Outdated) {
            continue;
        }
        let on_screen = shown_on(b);
        painter.rect_filled(
            on_screen,
            round(crate::theme::shape().node_radius),
            crate::theme::canvas().gamma_multiply(0.3),
        );
        let c = mark_at(b, 10.0, 0);
        let radius = if ports { (3.5 * cam.zoom).max(2.5) } else { CARD_LIGHT / 2.0 };
        painter.circle_stroke(c, radius, Stroke::new((1.6 * cam.zoom).clamp(1.0, 2.0), v.warn_fg_color));
        let hot = Rect::from_center_size(c, Vec2::splat(2.0 * radius + 8.0));
        if ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| hot.contains(p)) {
            let (here, all) = (crate::keymap::text("canvas_run_to"), crate::keymap::text("run"));
            let tip = format!(
                "Out of date — an edit upstream changed what this node computes. \
                 Run to update it ({here} here, {all} for all)."
            );
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new("node outdated"), hot)
                .show(|ui| ui.label(tip));
        }
    }
    // the marks of the nodes with problems: red for an error, amber for a warning, at the left of the light of
    // their state
    for &i in &in_view {
        let b = &scene.boxes[i];
        let Some(list) = problems.get(&b.key) else { continue };
        let error = list.iter().any(|(e, _)| *e);
        let c = mark_at(b, 26.0, 1);
        let radius = mark_radius;
        painter.circle_filled(c, radius, if error { v.error_fg_color } else { v.warn_fg_color });
        if radius >= 5.0 {
            painter.text(c, Align2::CENTER_CENTER, "!", FontId::proportional(radius * 1.6), Color32::BLACK);
        }
    }
    // the checks' badges (a container's: the worst of its checks), at the left of the marks of problems
    for &i in &in_view {
        let b = &scene.boxes[i];
        let Some(verdict) = checks.get(&b.key) else { continue };
        let left = if problems.contains_key(&b.key) { 42.0 } else { 26.0 };
        let c = mark_at(b, left, 2);
        let radius = mark_radius;
        painter.circle_filled(c, radius, verdict.colour(&v));
        if radius >= 5.0 {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                verdict.symbol(),
                FontId::proportional(radius * 1.4),
                Color32::BLACK,
            );
        }
    }
    // the nodes with a breakpoint: a red dot left of their title (a debugger's gutter)
    for &i in &in_view {
        let b = &scene.boxes[i];
        if !breakpoints.contains(&b.key) {
            continue;
        }
        let c = if ports {
            screen(b.rect.left_top() + Vec2::new(-10.0, HEAD * 0.5))
        } else {
            shown_on(b).left_center() - Vec2::new(10.0, 0.0)
        };
        painter.circle(c, mark_radius, Color32::from_rgb(210, 50, 50), Stroke::new(1.0, Color32::WHITE));
    }
    // the nodes whose result is frozen: ❄ on their top left corner
    for &i in &in_view {
        let b = &scene.boxes[i];
        if !b.frozen {
            continue;
        }
        let c = if ports { screen(b.rect.left_top()) } else { shown_on(b).left_top() };
        let radius = if ports { (8.0 * cam.zoom).max(4.5) } else { 7.0 };
        painter.circle(c, radius, Color32::from_rgb(170, 215, 245), Stroke::new(1.0, v.window_stroke().color));
        if radius >= 5.0 {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "❄",
                FontId::proportional(radius * 1.5),
                Color32::from_rgb(20, 70, 120),
            );
        }
    }
    // the nodes that ran once per layer: ×12, at the left of the marks of problems and checks
    if ports {
        for &i in &in_view {
            let b = &scene.boxes[i];
            let Some(n) = layers.get(&b.key) else { continue };
            let marks = problems.contains_key(&b.key) as u8 + checks.contains_key(&b.key) as u8;
            let left = 20.0 + 16.0 * marks as f32;
            painter.text(
                screen(b.rect.right_top() + Vec2::new(-left, 10.0)),
                Align2::RIGHT_CENTER,
                format!("×{n}"),
                FontId::monospace(size(11.0)),
                crate::theme::accent(),
            );
        }
    }
    // how long each node took when it last ran: under its box, at the right (from the cache: fainter); the memory of
    // what it gave in the tooltip
    // (under 0.6, unreadable clutter under the cards: left off)
    if ports {
        let pointer = ui.input(|i| i.pointer.hover_pos());
        for &i in &in_view {
            let b = &scene.boxes[i];
            let Some((t, bytes, cached)) = st.times.get(&b.key) else { continue };
            let text = if *cached { "cache".to_string() } else { crate::eta::took(*t) };
            let colour = if *cached { v.weak_text_color() } else { faint };
            let at = screen(b.rect.right_bottom() + Vec2::new(-4.0, 3.0));
            let drawn = painter.text(at, Align2::RIGHT_TOP, &text, FontId::monospace(size(10.5).max(9.0)), colour);
            if pointer.is_some_and(|p| drawn.expand(2.0).contains(p)) {
                let tip = if *cached {
                    format!("{}: taken from the cache in the last run", b.title)
                } else {
                    format!(
                        "{}: ran in {} ({}), gave {}",
                        b.title,
                        crate::eta::took(*t),
                        share_of(*t, in_scope),
                        bytes_text(*bytes)
                    )
                };
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new("node time"), drawn)
                    .show(|ui| ui.label(tip));
            }
        }
        // (not run in this session: how long it took before, fainter, as what to expect)
        for &i in &in_view {
            let b = &scene.boxes[i];
            if st.times.contains_key(&b.key) {
                continue;
            }
            let Some(t) = st.times_before.get(&b.key) else { continue };
            let took = crate::eta::took(*t);
            let text = if took.starts_with('<') { took } else { format!("~{took}") };
            let colour = v.weak_text_color().gamma_multiply(0.75);
            let at = screen(b.rect.right_bottom() + Vec2::new(-4.0, 3.0));
            let drawn = painter.text(at, Align2::RIGHT_TOP, &text, FontId::monospace(size(10.5).max(9.0)), colour);
            if pointer.is_some_and(|p| drawn.expand(2.0).contains(p)) {
                let tip = format!("{}: took {} when it last ran, before this session", b.title, crate::eta::took(*t));
                egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new("node time"), drawn)
                    .show(|ui| ui.label(tip));
            }
        }
    }
    if st.times_shown
        && in_scope > 0.0
        && let Some(id) = slowest(ui, &st.times, rect, in_scope)
    {
        st.chosen = [id.clone()].into();
        st.centre = Some(id.clone());
        actions.push(Action::Select(id));
    }
    // zoomed out, the model's stages (each framed and named); the groups' notes
    stages_and_notes(&painter, scene, &screen, view, cam.zoom < STAGES_UNDER, &v);
    // the nodes changed in a review going on, outlined in the colour of their change
    if st.path.is_empty() {
        for (k, colour) in &st.marks {
            if let Some(&i) = scene.index.get(k.as_str())
                && scene.boxes[i].rect.intersects(view)
            {
                let r = shown_on(&scene.boxes[i]);
                painter.rect_stroke(r, round(4.0), Stroke::new(2.5, *colour), egui::StrokeKind::Outside);
            }
        }
    }
    // the nodes the assistant reads or changes now: a halo that widens as it fades
    st.pulse.retain(|(_, _, at)| at.elapsed() < PULSE);
    for (path, k, at) in &st.pulse {
        if *path != st.path {
            continue;
        }
        if let Some(&i) = scene.index.get(k.as_str())
            && scene.boxes[i].rect.intersects(view)
        {
            let gone = at.elapsed().as_secs_f32() / PULSE.as_secs_f32();
            let r = shown_on(&scene.boxes[i]).expand(3.0 + 9.0 * gone);
            let colour = crate::theme::accent().gamma_multiply(1.0 - gone);
            painter.rect_stroke(r, round(6.0), Stroke::new(3.0, colour), egui::StrokeKind::Outside);
        }
    }
    if !st.pulse.is_empty() {
        ui.ctx().request_repaint();
    }
    // the nodes selected (the one in the inspector more marked), the output shown, the nodes running (a light
    // that breathes)
    for k in st.chosen.iter().chain(selected.map(String::from).as_ref()) {
        if let Some(&i) = scene.index.get(k.as_str())
            && scene.boxes[i].rect.intersects(view)
        {
            let r = shown_on(&scene.boxes[i]);
            let width = if selected == Some(k.as_str()) { 2.5 } else { 1.5 };
            painter.rect_stroke(r, round(4.0), Stroke::new(width, crate::theme::accent()), egui::StrokeKind::Inside);
        }
    }
    if let Some(r) = boxed {
        let r = Rect::from_min_max(screen(r.min), screen(r.max));
        painter.rect_filled(r, 0.0, crate::theme::accent().gamma_multiply(0.08));
        painter.rect_stroke(r, 0.0, Stroke::new(1.0, crate::theme::accent()), egui::StrokeKind::Inside);
    }
    if let Some((node, port)) = shown
        && ports
        && let Some(&i) = scene.index.get(node)
        && let Some(k) = scene.boxes[i].outputs.iter().position(|(p, _)| p == port)
    {
        let ty = scene.boxes[i].outputs[k].1;
        paint_port(
            &painter,
            ty,
            screen(scene.boxes[i].output_at(k)),
            (PORT * cam.zoom).max(2.0),
            crate::theme::accent(),
        );
    }
    if st.path.is_empty() {
        let running: Vec<&String> = status.iter().filter(|(_, s)| **s == NodeStatus::Running).map(|(k, _)| k).collect();
        if !running.is_empty() {
            let t = ui.input(|i| i.time) as f32;
            ui.ctx().request_repaint();
            for id in running {
                if let Some(&i) = scene.index.get(id.as_str()) {
                    let c = mark_at(&scene.boxes[i], 10.0, 0);
                    let glow = crate::theme::accent().gamma_multiply(0.3 + 0.7 * (t * 6.0).sin().abs());
                    painter.circle_filled(c, if ports { (6.0 * cam.zoom).max(3.0) } else { CARD_LIGHT * 0.75 }, glow);
                }
            }
        }
        // its share done, a line along its bottom
        if let Some((id, f)) = &st.progress
            && let Some(&i) = scene.index.get(id.as_str())
        {
            let b = scene.boxes[i].shown();
            let (l, r, y) = (screen(b.left_bottom()), screen(b.right_bottom()), screen(b.left_bottom()).y);
            let h = (3.0 * cam.zoom).max(2.0);
            let full = egui::Rect::from_min_max(egui::pos2(l.x + 2.0, y - h - 2.0), egui::pos2(r.x - 2.0, y - 2.0));
            painter.rect_filled(full, h / 2.0, v.faint_bg_color);
            let done = egui::Rect::from_min_size(full.min, egui::vec2(full.width() * f.clamp(0.0, 1.0), h));
            painter.rect_filled(done, h / 2.0, crate::theme::accent());
        }
    }
    // a connection being drawn
    if let (Some(Drag::Connect(reference, from, along, carried)), Some(q)) = (&st.drag, pointer) {
        let p0 = screen(*from);
        // in the colour of the output it comes from
        let of = scene.index.get(reference.as_str()).map(|&i| (i, 0)).or_else(|| {
            let (node, port) = reference.split_once('.')?;
            let i = *scene.index.get(node)?;
            Some((i, scene.boxes[i].outputs.iter().position(|(p, _)| p == port)?))
        });
        let colour =
            of.and_then(|(i, k)| type_colour(scene.boxes[i].outputs[k].1, v.dark_mode)).unwrap_or(v.selection.bg_fill);
        let wire = |p0: Pos2, colour: Color32| {
            let dx = ((q.x - p0.x).abs() * 0.5).max(30.0 * cam.zoom);
            egui::epaint::CubicBezierShape::from_points_stroke(
                [p0, p0 + Vec2::new(dx, 0.0), q - Vec2::new(dx, 0.0), q],
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.0, colour),
            )
        };
        // the other nodes selected: their wires with it, fainter, and how many go
        for (_, p) in along {
            painter.add(wire(screen(*p), colour.gamma_multiply(0.55)));
        }
        painter.add(wire(p0, colour));
        // over a connected input it can swap with: said
        let swap = st
            .carried
            .as_ref()
            .filter(|_| *carried)
            .and_then(|f| scene.swap_with(f, reference, to_world(q, &cam), PORT + 3.0));
        if let Some((_, _, with)) = swap {
            let at = q + Vec2::new(14.0, -14.0);
            let galley =
                painter.layout_no_wrap(format!("swap with {with}"), FontId::proportional(12.0), v.strong_text_color());
            let back = Rect::from_min_size(at, galley.size()).expand2(Vec2::new(6.0, 3.0));
            painter.rect_filled(back, 4.0, v.extreme_bg_color);
            painter.rect_stroke(back, 4.0, Stroke::new(1.0, colour), egui::StrokeKind::Outside);
            painter.galley(at, galley, v.strong_text_color());
        }
        if !along.is_empty() {
            let text = format!("{} connections", along.len() + 1);
            let at = q + Vec2::new(14.0, -14.0);
            let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), v.strong_text_color());
            let back = Rect::from_min_size(at, galley.size()).expand2(Vec2::new(6.0, 3.0));
            painter.rect_filled(back, 4.0, v.extreme_bg_color);
            painter.rect_stroke(back, 4.0, Stroke::new(1.0, colour), egui::StrokeKind::Outside);
            painter.galley(at, galley, v.strong_text_color());
        }
    }
    // a connection over a row of settings that may read it: the row and its socket lit, in the colour of the type
    // when it fits (anywhere on the row, or the socket), the error's when it does not (the socket only)
    if let (Some(Drag::Connect(reference, ..)), Some(q)) = (&st.drag, pointer) {
        let w = to_world(q, &cam);
        let over = match scene.hit(w, reach(&cam)) {
            Some(Hit::Socket(i, k)) => Some((i, k, true)),
            Some(Hit::Body(i)) if ports => scene.boxes[i].row_at(w).map(|k| (i, k, false)),
            _ => None,
        };
        if let Some((i, k, socket)) = over
            && let Some(want) = scene.boxes[i].settings.rows[k].feed
        {
            let fits = scene.output_type(reference).is_none_or(|t| feeds(t, want));
            if fits || socket {
                let colour = if fits {
                    type_colour(want, v.dark_mode).unwrap_or(crate::theme::accent())
                } else {
                    v.error_fg_color
                };
                let b = &scene.boxes[i];
                let r = b.setting_row(k);
                painter.rect_filled(
                    Rect::from_min_max(screen(r.min), screen(r.max)).shrink(1.0),
                    3.0,
                    colour.gamma_multiply(0.18),
                );
                painter.circle_stroke(screen(b.setting_at(k)), PORT * cam.zoom + 3.0, Stroke::new(2.0, colour));
            }
        }
    }
    // inside a group: its outputs as small boxes at the right of its nodes, wired from what gives them
    if let Some((id, up)) = path.split_last()
        && let Some(body) = model.scope(up).and_then(|v| v.iter().find(|n| &n.id == id)).and_then(|n| n.body.as_ref())
    {
        let body_is_group = crate::editor::in_group(model, &path);
        let nodes = || scene.boxes.iter().filter(|b| !b.source);
        let x = nodes().map(|b| b.rect.right()).reduce(f32::max).map_or(200.0, |x| x + 90.0);
        let y0 = nodes().map(|b| b.rect.top()).reduce(f32::min).unwrap_or(0.0);
        for (k, (name, reference)) in body.outputs_in_order().into_iter().enumerate() {
            let bx = Rect::from_min_size(Pos2::new(x, y0 + k as f32 * (ROW + 18.0)), Vec2::new(OUTPUT_W, ROW + 8.0));
            let on = Rect::from_min_max(screen(bx.min), screen(bx.max));
            let from = reference.split_once('.').and_then(|(node, port)| {
                let b = &scene.boxes[*scene.index.get(node)?];
                Some(b.output_at(b.outputs.iter().position(|(p, _)| p == port)?))
            });
            if let Some(p0) = from {
                let (a, b) = (screen(p0), on.left_center());
                let dx = ((b.x - a.x).abs() * 0.5).max(30.0 * cam.zoom);
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [a, a + Vec2::new(dx, 0.0), b - Vec2::new(dx, 0.0), b],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(2.0, crate::theme::accent().gamma_multiply(0.8)),
                ));
            }
            painter.rect_filled(on, 4.0, v.extreme_bg_color);
            painter.rect_stroke(on, 4.0, Stroke::new(1.5, crate::theme::accent()), egui::StrokeKind::Inside);
            painter.text(
                on.center(),
                egui::Align2::CENTER_CENTER,
                format!("out {name}"),
                FontId::proportional(size(12.0).max(9.0)),
                v.strong_text_color(),
            );
        }
        // a connection dragged: the edge where it is let go to make a new output
        if let Some(Drag::Connect(_, _, along, false)) = &st.drag
            && along.is_empty()
            && body_is_group
        {
            let zone = group_zone(rect);
            let hot = pointer.is_some_and(|q| zone.contains(q) && scene.hit(to_world(q, &cam), reach(&cam)).is_none());
            let accent = crate::theme::accent();
            painter.rect_filled(zone, 6.0, accent.gamma_multiply(if hot { 0.4 } else { 0.15 }));
            painter.rect_stroke(zone, 6.0, Stroke::new(if hot { 2.5 } else { 1.0 }, accent), egui::StrokeKind::Inside);
            let galley = painter.layout(
                "new output of the group".to_string(),
                FontId::proportional(12.5),
                v.strong_text_color(),
                zone.width() - 12.0,
            );
            painter.galley(zone.center() - galley.size() / 2.0, galley, v.strong_text_color());
        }
    }
    // a free input's connection being drawn, backwards: from the input to the pointer
    let feeding = match &st.drag {
        Some(Drag::Feed(_, _, ty, at)) => Some((ty, at, false)),
        Some(Drag::FeedSetting(_, _, ty, at)) => Some((ty, at, true)),
        _ => None,
    };
    if let (Some((ty, at, setting)), Some(q)) = (feeding, pointer) {
        let p0 = screen(*at);
        let colour = type_colour(*ty, v.dark_mode).unwrap_or(v.selection.bg_fill);
        let dx = ((p0.x - q.x).abs() * 0.5).max(30.0 * cam.zoom);
        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
            [q, q + Vec2::new(dx, 0.0), p0 - Vec2::new(dx, 0.0), p0],
            false,
            Color32::TRANSPARENT,
            Stroke::new(2.0, colour),
        ));
        // over an output it fits: lit; over one it does not, not
        if let Some(Hit::Output(j, o)) = scene.hit(to_world(q, &cam), reach(&cam)) {
            let out = scene.boxes[j].outputs[o].1;
            let fits = if setting { feeds(out, *ty) } else { out.fits(*ty) };
            let ring = if fits { colour } else { v.error_fg_color };
            painter.circle_stroke(screen(scene.boxes[j].output_at(o)), PORT * cam.zoom + 4.0, Stroke::new(2.0, ring));
        }
    }
    // a node dragged over a connection it fits: the connection lit, where it goes in when let go
    if let (Some(Drag::Move(_, corners, false)), Some(q)) = (&st.drag, pointer)
        && let [(id, _)] = corners.as_slice()
        && let Some(&i) = scene.index.get(id)
        && let Some(at) = scene.insertion(i, to_world(q, &cam))
    {
        // (as it is drawn: through its points, or around the boxes)
        let path: Vec<Pos2> = wire_path(&scene.route_with(at.edge, false)).into_iter().map(screen).collect();
        painter.add(egui::epaint::PathShape::line(path, Stroke::new(4.5, crate::theme::accent())));
        ui.ctx().request_repaint();
    }
    // the reroute points: a dot on each wire's way, larger under the pointer or while dragged
    let held = match &st.drag {
        Some(Drag::Point(e, k, ..)) => Some((*e, *k)),
        _ => None,
    };
    let near = pointer.filter(|_| st.drag.is_none()).and_then(|q| scene.point_at(to_world(q, &cam), reach(&cam)));
    let vias = scene.edges.iter().map(|ed| (&ed.via, ed.colour));
    for (e, (via, colour)) in vias.chain(scene.setting_wires.iter().map(|w| (&w.via, w.colour))).enumerate() {
        for (k, p) in via.iter().enumerate() {
            let c = screen(*p);
            if !rect.expand(8.0).contains(c) {
                continue;
            }
            let [r, g, b, a] = colour;
            let colour = Color32::from_rgba_premultiplied(r, g, b, a);
            let lit = held == Some((e, k)) || near == Some((e, k));
            painter.circle(
                c,
                if lit { 6.0 } else { 4.5 },
                v.extreme_bg_color,
                Stroke::new(if lit { 2.4 } else { 1.8 }, colour),
            );
        }
    }
    if held.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if near.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        resp.clone()
            .on_hover_text_at_pointer(t!("a reroute point: drag to move it; double-click or right-click to take it away"));
    }
    // copies dragged: an outline of each where it would be let go
    if let (Some(Drag::Copy(from, corners)), Some(q)) = (&st.drag, pointer) {
        let d = to_world(q, &cam) - *from;
        let accent = crate::theme::accent();
        for (id, _) in corners {
            if let Some(&i) = scene.index.get(id) {
                let r = scene.boxes[i].rect.translate(d);
                let r = Rect::from_min_max(screen(r.min), screen(r.max));
                painter.rect_filled(r, 6.0, accent.gamma_multiply(0.15));
                painter.rect_stroke(r, 6.0, Stroke::new(1.5, accent), egui::StrokeKind::Inside);
            }
        }
        ui.ctx().request_repaint();
    }
    // the note of the node under the pointer; how to take a connection off an input
    let mut wire_ask = None;
    if st.drag.is_none()
        && let Some(p) = resp.hover_pos()
    {
        // what is asked of the session about an output (box, output): where its value is kept, and whether the node
        // ran since the last change (inside a container, `status` is its nodes' by id, the top-level container's under
        // "/"); `head` is the tooltip's first line
        let ask_of = |from: (usize, usize), head: String, extra: &str, hint: &str| {
            let b = &scene.boxes[from.0];
            let place: String = path.iter().map(|q| format!("{q}/")).collect::<String>() + &b.key;
            let top = if path.is_empty() { b.key.as_str() } else { "/" };
            let ran = matches!(status.get(top), Some(NodeStatus::Done { .. }));
            WireAsk {
                node: if b.source && !path.is_empty() { String::new() } else { place },
                port: b.outputs[from.1].0.clone(),
                ty: b.outputs[from.1].1,
                source: b.source,
                fresh: ran || b.source,
                head,
                extra: extra.into(),
                hint: hint.into(),
                carries: true,
            }
        };
        // (a port nothing flows through: only its name, type and hint)
        let bare = |head: String, ty: Type, extra: &str, hint: &str| WireAsk {
            node: String::new(),
            port: String::new(),
            ty,
            source: false,
            fresh: false,
            head,
            extra: extra.into(),
            hint: hint.into(),
            carries: false,
        };
        let hovered = scene.hit(to_world(p, &cam), reach(&cam));
        // (the row of settings under the pointer, by arithmetic from the box)
        let row = match hovered {
            Some(Hit::Body(i)) if ports && !scene.boxes[i].source => {
                scene.boxes[i].row_at(to_world(p, &cam)).map(|k| (i, k))
            }
            _ => None,
        };
        match hovered {
            Some(Hit::Body(_)) if row.is_some() => {
                let (i, k) = row.unwrap();
                let (b, kind) = (&scene.boxes[i], scene.boxes[i].settings.rows[k].kind);
                if kind == Kind::Complex {
                    resp.clone().on_hover_text_at_pointer(t!("a click opens the node's settings"));
                } else if st.editing.is_none() {
                    let r = b.setting_row(k);
                    painter.rect_filled(
                        Rect::from_min_max(screen(r.min), screen(r.max)).shrink(1.0),
                        3.0,
                        v.widgets.hovered.bg_fill.gamma_multiply(0.45),
                    );
                    let icon = if kind == Kind::Text { egui::CursorIcon::Text } else { egui::CursorIcon::PointingHand };
                    resp.clone().on_hover_cursor(icon);
                    if kind == Kind::File {
                        resp.clone().on_hover_text_at_pointer(b.path_hint(false));
                    }
                }
            }
            // the place of the picture of a node that asks for its file: brighter, a click chooses it
            Some(Hit::Body(i))
                if ports
                    && scene.boxes[i].needs_path()
                    && scene.boxes[i].thumb_rect().is_some_and(|t| t.contains(to_world(p, &cam))) =>
            {
                resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                resp.clone().on_hover_text_at_pointer(scene.boxes[i].path_hint(true));
            }
            // the file the foot of a file operator names: a click chooses another
            Some(Hit::Body(i))
                if ports
                    && scene.boxes[i].foot_picks()
                    && scene.boxes[i].foot().is_some_and(|f| f.contains(to_world(p, &cam))) =>
            {
                let b = &scene.boxes[i];
                painter.rect_filled(
                    Rect::from_min_max(screen(b.foot().unwrap().min), screen(b.foot().unwrap().max)).shrink(1.0),
                    3.0,
                    v.widgets.hovered.bg_fill.gamma_multiply(0.45),
                );
                resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                let hint = b.path_hint(false).replace("choose the file", "choose another file");
                resp.clone().on_hover_text_at_pointer(format!("{}\n{hint}", b.file.clone().unwrap_or_default()));
            }
            // the picture of a result: what the output holds, a click shows it
            Some(Hit::Body(i))
                if ports && scene.boxes[i].thumb_rect().is_some_and(|t| t.contains(to_world(p, &cam))) =>
            {
                if let Some(k) = scene.boxes[i].thumb {
                    let b = &scene.boxes[i];
                    let hint = thumb_hint(&b.op, pictured(st.thumbs.as_ref(), &st.path, &b.key, &b.outputs[k].0, status));
                    let name = &b.outputs[k].0;
                    let name = if name.is_empty() { editor::base_ref(&b.key) } else { name.as_str() };
                    wire_ask = Some(ask_of((i, k), name.to_string(), "", hint));
                    resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                }
            }
            Some(Hit::Head(i)) => {
                let b = &scene.boxes[i];
                let mut text: Vec<String> =
                    problems.get(&b.key).into_iter().flatten().map(|(_, m)| format!("⚠ {m}")).collect();
                if ports && !b.source && b.icon().contains(to_world(p, &cam)) {
                    text.insert(0, b.family.name().into());
                }
                if ports && !b.source && b.gear().contains(to_world(p, &cam)) {
                    text.insert(0, "the node's settings (shift+Enter)".into());
                }
                // (a label standing for the id: what it is, the operator, and the id it keeps)
                let at = to_world(p, &cam);
                if !ports && b.source {
                    // (a card may cut the name: the tooltip has it whole)
                    text.insert(0, b.title.clone());
                } else if !b.source
                    && (!ports || b.title != b.key)
                    && !(ports && (b.icon().contains(at) || b.gear().contains(at)))
                {
                    let id = if b.title != b.key { format!("\nid: {}", b.key) } else { String::new() };
                    text.insert(0, format!("{} · {}{id}", b.title, b.label));
                }
                if let Some(c) = checks.get(&b.key) {
                    let what =
                        if terraflux_ops::checks::is_check(&b.op) { "the check" } else { "the worst of its checks" };
                    text.push(format!("{} {what}: {}", c.symbol(), c.words()));
                }
                if breakpoints.contains(&b.key) {
                    text.push(
                        "● a breakpoint: the run pauses before it (Breakpoint in the Node pane takes it away)".into(),
                    );
                }
                if b.frozen {
                    text.push(
                        "❄ its result frozen: kept on disk next to the model and used instead of running it (Freeze \
                         in the Node pane thaws it)"
                            .into(),
                    );
                }
                if let Some(n) = layers.get(&b.key) {
                    text.push(format!(
                        "×{n}: given {n} layers where it takes one map, it ran once per layer (its maps a stack, \
                         its tables one with a column layer)"
                    ));
                }
                text.extend(b.note.clone());
                if !text.is_empty() {
                    resp.clone().on_hover_text_at_pointer(text.join("\n"));
                }
            }
            Some(Hit::Settings(i)) => {
                let text = if scene.boxes[i].settings.open {
                    "fold the settings not needed or given"
                } else {
                    "the other settings of the node (a click shows them all)"
                };
                resp.clone().on_hover_text_at_pointer(text);
            }
            Some(Hit::Fold(i)) => {
                let b = &scene.boxes[i];
                let text = if b.unfolded {
                    "fold the optional inputs not given".to_string()
                } else {
                    let names: Vec<&str> = b.folded.iter().map(|(n, _)| n.as_str()).collect();
                    format!("optional inputs: {} (a click shows them)", names.join(", "))
                };
                resp.clone().on_hover_text_at_pointer(text);
            }
            Some(Hit::Output(i, k)) => {
                let b = &scene.boxes[i];
                let name = &b.outputs[k].0;
                let name = if name.is_empty() { editor::base_ref(&b.key) } else { name.as_str() };
                let what = if b.source { "drag it to an input" } else { "a click shows it; drag it to an input" };
                wire_ask = Some(ask_of((i, k), name.to_string(), "", what));
            }
            // the file's whole path
            Some(Hit::Body(i)) if scene.boxes[i].foot().is_some_and(|f| f.contains(to_world(p, &cam))) => {
                resp.clone().on_hover_text_at_pointer(scene.boxes[i].file.clone().unwrap_or_default());
            }
            Some(Hit::Input(i, k)) if !scene.boxes[i].inputs[k].name.is_empty() => {
                let p = &scene.boxes[i].inputs[k];
                let need = if p.required { "needed" } else { "optional" };
                let what = if p.connected {
                    "drag the connection away, or right-click, to disconnect it"
                } else {
                    "drop a connection here"
                };
                let ty = scene.boxes[i].input_type(k);
                let feeder = scene.edges.iter().find(|e| e.to == (i, k)).map(|e| e.from);
                wire_ask = Some(match feeder {
                    Some(from) => WireAsk { ty, ..ask_of(from, p.name.clone(), need, what) },
                    None => bare(p.name.clone(), ty, need, what),
                });
            }
            Some(Hit::Input(i, k)) if scene.boxes[i].inputs[k].name.is_empty() => {
                resp.clone().on_hover_text_at_pointer(t!("drop a connection here (or on the node) for one more input"));
            }
            Some(Hit::Socket(i, k)) => {
                let row = &scene.boxes[i].settings.rows[k];
                let what = if row.reads {
                    "drag the wire away, or right-click the row, to use a value of its own"
                } else {
                    "drop a connection here: the setting reads that value"
                };
                let ty = scene.boxes[i].setting_type(k, row.feed.unwrap_or(Type::Any));
                let feeder = scene.setting_wires.iter().find(|w| w.to == (i, k)).map(|w| w.from);
                wire_ask = Some(match feeder {
                    Some(from) => WireAsk { ty, ..ask_of(from, row.name.clone(), "setting", what) },
                    None => bare(row.name.clone(), ty, "setting", what),
                });
            }
            // on a connection (nothing else under the pointer): its type and value, once the pointer has rested
            None if near.is_none() => {
                let still = ui.input(|i| i.pointer.time_since_last_movement());
                if still < WIRE_REST {
                    ui.ctx().request_repaint_after_secs(WIRE_REST - still);
                } else {
                    // (looked for once per place the pointer rests at)
                    let found = match st.wire_hit {
                        Some((q, g, e)) if q == p && g == st.generation => e,
                        _ => {
                            let e = scene.wire_at(to_world(p, &cam), reach(&cam)).map(|(e, _)| e);
                            st.wire_hit = Some((p, st.generation, e));
                            e
                        }
                    };
                    if let Some(e) = found {
                        let ((fb, fo), colour) = scene.wire_from(e);
                        // (the wire a little thicker and brighter than it is drawn)
                        let ink = Color32::from_rgb(colour[0], colour[1], colour[2]).lerp_to_gamma(Color32::WHITE, 0.3);
                        let route = match e.checked_sub(scene.edges.len()) {
                            Some(w) => wire_path(&scene.setting_route(w)),
                            None => scene.path(e),
                        };
                        let line: Vec<Pos2> = route.into_iter().map(screen).collect();
                        painter.add(egui::Shape::line(line, Stroke::new((3.0 * cam.zoom).clamp(2.0, 4.5), ink)));
                        // (a setting's wire says which setting it feeds)
                        let (to, into) = match e.checked_sub(scene.edges.len()) {
                            Some(w) => {
                                let to = scene.setting_wires[w].to;
                                (to.0, scene.boxes[to.0].settings.rows[to.1].name.clone())
                            }
                            None => {
                                let to = scene.edges[e].to;
                                (to.0, scene.boxes[to.0].inputs[to.1].name.clone())
                            }
                        };
                        let from_box = &scene.boxes[fb];
                        let out = &from_box.outputs[fo].0;
                        let from_name =
                            if out.is_empty() { from_box.title.clone() } else { format!("{}.{out}", from_box.title) };
                        let head = format!("{from_name} → {}.{into}", scene.boxes[to].title);
                        wire_ask = Some(ask_of((fb, fo), head, "", ""));
                    }
                }
            }
            _ => {}
        }
    }
    st.wire_ask = wire_ask;
    st.canvas_resp = Some(resp.clone());
    // a connection let go on a node several of whose inputs fit: the input chosen in a list
    if let Some(pick) = st.picking.clone() {
        let area = egui::Area::new(egui::Id::new("pick an input"))
            .order(egui::Order::Foreground)
            .fixed_pos(pick.at)
            .constrain_to(resp.rect)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new(t!("{reference} into {node}'s", reference = pick.reference, node = pick.node)).strong());
                    for (port, ty) in &pick.ports {
                        let text = egui::RichText::new(format!("{port}  ·  {}", ty.name())).monospace();
                        if ui.add(egui::Button::new(text).frame(false)).clicked() {
                            actions.push(Action::Connect {
                                reference: pick.reference.clone(),
                                node: pick.node.clone(),
                                port: port.clone(),
                            });
                            st.picking = None;
                        }
                    }
                });
            });
        let away = ui.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
        if away || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            st.picking = None;
        }
    }
    // the setting being edited on its box: dropped when its box is gone or out of view, the scope changed or the
    // zoom too small to read it
    if ui.input(|i| i.pointer.any_pressed()) {
        st.choice_closed = None;
    }
    if let Some(mut e) = st.editing.take() {
        let at = (e.path == path && ports)
            .then(|| scene.index.get(e.node.as_str()).copied())
            .flatten()
            .and_then(|i| Some((i, scene.boxes[i].settings.rows.iter().position(|r| r.name == e.name)?)));
        let row = at.map(|(i, k)| {
            let r = scene.boxes[i].setting_row(k);
            (i, k, Rect::from_min_max(screen(r.min), screen(r.max)))
        });
        if let Some((i, k, rs)) = row.filter(|(.., rs)| rs.intersects(rect)) {
            let ctx = ui.ctx().clone();
            let mut keep = true;
            let mut next = None;
            match &mut e.how {
                Editing::Text { text, init, hint, focused } => {
                    // (the keys the field uses are its own: Tab goes to the next row of the box, Esc gives up)
                    let (tab, esc) = ctx.input_mut(|i| {
                        (
                            i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
                            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                        )
                    });
                    let name_w = estimate(&e.name, &port_font());
                    let left = (rs.left() + (PAD + name_w + GAP / 2.0) * cam.zoom).min(rs.right() - 40.0 * cam.zoom);
                    let width = (rs.right() - PAD * cam.zoom * 0.5 - left).max(48.0);
                    let font = FontId::monospace((11.0 * cam.zoom).max(11.0));
                    let id = egui::Id::new(("setting field", &e.node, &e.name));
                    let out = egui::Area::new(id.with("area"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(Pos2::new(left, rs.center().y - font.size * 0.5 - 2.0))
                        .show(&ctx, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(text)
                                    .id(id)
                                    .font(font)
                                    .desired_width(width)
                                    .margin(egui::Margin::symmetric(3, 1))
                                    .hint_text(hint.as_str()),
                            )
                        });
                    let field = out.inner;
                    if !*focused {
                        *focused = true;
                        field.request_focus();
                        // (what is there selected: typing replaces it)
                        if let Some(mut state) = egui::TextEdit::load_state(&ctx, id) {
                            let end = egui::text::CCursor::new(text.chars().count());
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                            state.store(&ctx, id);
                        }
                    }
                    if esc {
                        keep = false;
                    } else if tab || field.lost_focus() {
                        keep = false;
                        if text != init {
                            actions.push(Action::SetParam {
                                node: e.node.clone(),
                                name: e.name.clone(),
                                text: text.clone(),
                            });
                        }
                        // Tab: the next row of the box that takes a text
                        if tab {
                            let b = &scene.boxes[i];
                            next = (k + 1..b.settings.rows.len())
                                .find(|&j| b.settings.rows[j].kind == Kind::Text)
                                .and_then(|j| start_edit(b, j, nodes, r, &path))
                                .and_then(Result::err);
                        }
                    }
                }
                Editing::Choice { options, current } => {
                    let area = egui::Area::new(egui::Id::new("setting choice"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(Pos2::new(rs.left(), rs.bottom() + 1.0))
                        .constrain_to(resp.rect)
                        .show(&ctx, |ui| {
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                for o in options.iter() {
                                    let on = o == current || (o == "default" && current.is_empty());
                                    if ui.selectable_label(on, egui::RichText::new(o).monospace()).clicked() {
                                        if !on {
                                            let text = if o == "default" { String::new() } else { o.clone() };
                                            actions.push(Action::SetParam {
                                                node: e.node.clone(),
                                                name: e.name.clone(),
                                                text,
                                            });
                                        }
                                        keep = false;
                                    }
                                }
                            });
                        });
                    let away = ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
                    if away || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        keep = false;
                    }
                    // (a press on the row itself: its click, as it is let go, must not open the list again)
                    if away && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| rs.contains(p)) {
                        st.choice_closed = Some((e.node.clone(), e.name.clone()));
                    }
                }
            }
            st.editing = if keep { Some(e) } else { next };
        }
    }
    // the zoom, in the corner
    let label = painter.text(
        rect.right_bottom() - Vec2::new(8.0, 6.0),
        Align2::RIGHT_BOTTOM,
        format!("{} nodes   {:.0}%", nodes.len(), cam.zoom * 100.0),
        FontId::proportional(11.0),
        v.weak_text_color(),
    );
    // the legend: a button beside it, and the card it opens (the shapes and families of this scope)
    let button = Rect::from_center_size(label.left_center() + Vec2::new(-14.0, 0.0), Vec2::splat(20.0));
    let b = ui.interact(button, ui.id().with("legend"), Sense::click());
    b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Legend"));
    let b = b.on_hover_text(t!("Legend")).on_hover_cursor(egui::CursorIcon::PointingHand);
    if b.clicked() {
        st.legend = !st.legend;
    }
    if b.hovered() || st.legend {
        let back = if st.legend { v.widgets.active.weak_bg_fill } else { v.widgets.hovered.weak_bg_fill };
        painter.rect_filled(button, 5.0, back.gamma_multiply(0.8));
    }
    painter.text(
        button.center(),
        Align2::CENTER_CENTER,
        crate::family::LEGEND_ICON,
        crate::family::icon_font(ui.ctx(), 13.0),
        if b.hovered() || st.legend { v.strong_text_color() } else { v.weak_text_color() },
    );
    if st.legend {
        let right = mini.map_or(rect.right() - 10.0, |m| m.rect.left() - 8.0);
        legend(ui, &scene.boxes, Pos2::new(right, rect.bottom() - 30.0), rect);
    }
    // the minimap: the boxes, the nodes selected in the accent, the connections thin, the view's rectangle
    if let Some(m) = mini {
        let accent = crate::theme::accent();
        painter.rect_filled(m.rect, 5.0, v.extreme_bg_color.gamma_multiply(0.93));
        painter.rect_stroke(m.rect, 5.0, Stroke::new(1.0, v.window_stroke().color), egui::StrokeKind::Inside);
        let inside = painter.with_clip_rect(m.rect.shrink(1.0));
        // (a few thousand connections at most: the boxes alone beyond)
        if scene.edges.len() <= 1500 {
            let line = Stroke::new(0.8, v.weak_text_color().gamma_multiply(0.5));
            for e in &scene.edges {
                let (a, b) = (&scene.boxes[e.from.0], &scene.boxes[e.to.0]);
                inside.line_segment([m.at(a.output_at(e.from.1)), m.at(b.input_at(e.to.1))], line);
            }
        }
        // a box never smaller than two points, to be seen
        let small = |r: Rect| {
            let c = r.center();
            Rect::from_center_size(c, r.size().max(Vec2::splat(2.0)))
        };
        let plain = v.widgets.noninteractive.fg_stroke.color.gamma_multiply(0.55);
        for b in &scene.boxes {
            let colour = if b.op == terraflux_graph::GROUP { accent.gamma_multiply(0.6) } else { plain };
            inside.rect_filled(small(Rect::from_min_max(m.at(b.rect.min), m.at(b.rect.max))), 1.0, colour);
        }
        for k in st.chosen.iter().chain(selected.map(String::from).as_ref()) {
            if let Some(&i) = scene.index.get(k.as_str()) {
                let b = &scene.boxes[i];
                let r = small(Rect::from_min_max(m.at(b.rect.min), m.at(b.rect.max))).expand(1.0);
                inside.rect_filled(r, 1.0, accent);
            }
        }
        // what the canvas shows now (the camera drawn: a glide on its way included)
        let seen = Rect::from_min_max(to_world(rect.min, &cam), to_world(rect.max, &cam));
        let seen = Rect::from_min_max(m.at(seen.min), m.at(seen.max));
        inside.rect_filled(seen, 0.0, accent.gamma_multiply(0.1));
        inside.rect_stroke(seen, 0.0, Stroke::new(1.5, accent), egui::StrokeKind::Inside);
        if let Some(hot) = closing {
            let c = m.close();
            let colour = if hot { v.strong_text_color() } else { v.weak_text_color() };
            painter.text(c.center(), Align2::CENTER_CENTER, "×", FontId::proportional(13.0), colour);
        }
    }
    if let Some((b, hot)) = drawn_button {
        let (fill, text) = if hot {
            (v.widgets.hovered.bg_fill, v.strong_text_color())
        } else {
            (v.extreme_bg_color, v.weak_text_color())
        };
        painter.rect_filled(b, 4.0, fill);
        painter.rect_stroke(b, 4.0, Stroke::new(1.0, v.window_stroke().color), egui::StrokeKind::Inside);
        painter.text(b.center(), Align2::CENTER_CENTER, "minimap", FontId::proportional(10.0), text);
    }
    if let Some((hidden, (frame, glow))) = veil {
        let accent = crate::theme::accent();
        painter.rect_filled(rect, 0.0, v.panel_fill.gamma_multiply(hidden));
        let frame = frame.translate(rect.min.to_vec2());
        painter.rect_filled(frame, 8.0, accent.gamma_multiply(0.07 * glow));
        painter.rect_stroke(frame, 8.0, Stroke::new(2.5, accent.gamma_multiply(glow)), egui::StrokeKind::Inside);
    }
    let idle = ui.ctx().memory(|m| m.focused().is_none());
    if ui.input(|i| crate::keymap::peek(i, "canvas_home")) && idle {
        st.fit = true;
        ui.ctx().request_repaint();
    }
    // F frames the nodes selected, with the pointer over the canvas (not in the boxes that take the keyboard)
    if idle
        && resp.hovered()
        && st.quick.is_none()
        && st.find.is_none()
        && st.renaming.is_none()
        && ui.input(|i| crate::keymap::peek_exact(i, "canvas_frame"))
    {
        st.framing = true;
        ui.ctx().request_repaint();
    }
    actions
}

#[cfg(test)]
mod tests {
    /// The area of a picture: with one, the Viewer; empty, a reader asks for its file and another node leaves the
    /// Viewer alone; the pointer is told so.
    #[test]
    fn an_empty_picture_asks_a_reader_for_its_file() {
        let s = |x: &str| x.to_string();
        assert_eq!(thumb_click("raster.read", "read", "raster", true), Some(Action::Preview(s("read"), s("raster"))));
        for op in ["raster.read", "vector.read", "table.read"] {
            assert_eq!(thumb_click(op, "read", "raster", false), Some(Action::ChangeFile(s("read"))));
            assert_eq!(thumb_hint(op, false), "a click chooses the file to read");
        }
        assert_eq!(thumb_click("raster.calc", "calc", "map", false), None);
        assert_eq!(thumb_click("raster.calc", "calc", "map", true), Some(Action::Preview(s("calc"), s("map"))));
        assert_eq!(thumb_hint("raster.calc", true), "a click shows it in the Viewer");
        assert_eq!(thumb_hint("raster.calc", false), "its picture comes once it has run");
    }

    use super::*;
    use crate::theme::{THEMES, contrast};

    /// The legend lists the families of every operator of the scope, and the types that flow in the wires.
    #[test]
    fn the_legend_lists_the_families_and_types_present() {
        use crate::family::Family;
        let t = crate::templates::TEMPLATES.iter().find(|t| t.name == "Zonation").unwrap();
        let m = t.model();
        let v = egui::Visuals::dark();
        let mut measure = |s: &str, _: &FontId| s.len() as f32 * 7.0;
        let status = BTreeStatus::new();
        let scene = Scene::build(
            &m,
            &m.nodes,
            standard(),
            &[],
            &status,
            &v,
            true,
            &HashSet::new(),
            None,
            true,
            false,
            &mut measure,
        );
        let (types, families) = legend_of(&scene.boxes);
        let want: HashSet<Family> = [Family::Synthetic, Family::Raster, Family::Conservation].into();
        assert_eq!(families, want);
        // (maps, stacks, tables and numbers are in it)
        for name in ["Map", "Stack of maps", "Table", "Number"] {
            let k = LEGEND_TYPES.iter().position(|(n, _)| *n == name).unwrap();
            assert!(types[k], "{name}");
        }
    }

    /// What a node's box is made of in a theme, as `box_rects` reads it from the visuals: its fill and its border.
    fn node_of(p: &crate::theme::Palette) -> (Color32, Color32) {
        (p.raised, p.line)
    }

    /// In every light theme a group's border and header read at 3:1 on the canvas, its title (the strong text, black)
    /// on the header and its accent ink on the node's fill at 4.5:1; and so do the notes' and frames' colours.
    #[test]
    fn a_group_reads_in_the_light_themes() {
        let mut light = 0;
        for p in THEMES.iter().filter(|p| !p.dark) {
            light += 1;
            let (fill, line) = node_of(p);
            let look = group_look(false, fill, line, p.accent, p.canvas, Color32::BLACK);
            assert!(contrast(look.border, p.canvas) >= 3.0, "{}: border {}", p.name, contrast(look.border, p.canvas));
            assert!(contrast(look.head, p.canvas) >= 3.0, "{}: header {}", p.name, contrast(look.head, p.canvas));
            assert!(
                contrast(Color32::BLACK, look.head) >= 4.5,
                "{}: title {}",
                p.name,
                contrast(Color32::BLACK, look.head)
            );
            assert!(contrast(look.ink, fill) >= 4.5, "{}: ink {}", p.name, contrast(look.ink, fill));
            for name in terraflux_graph::NOTE_COLOURS {
                let (edge, ink) = crate::notes::inks(crate::notes::colour(Some(name)), false, p.canvas);
                assert!(contrast(edge, p.canvas) >= 3.0, "{}: {name} edge", p.name);
                assert!(contrast(ink, p.canvas) >= 4.5, "{}: {name} title", p.name);
            }
        }
        assert_eq!(light, 4);
    }

    /// The dark themes keep what they had: the accent mixed into the border and the header, the accent as it is.
    #[test]
    fn a_group_in_the_dark_themes_is_as_it_was() {
        for p in THEMES.iter().filter(|p| p.dark) {
            let (fill, line) = node_of(p);
            let look = group_look(true, fill, line, p.accent, p.canvas, Color32::WHITE);
            assert_eq!(look.border, line.lerp_to_gamma(p.accent, 0.75), "{}", p.name);
            assert_eq!(look.head, fill.lerp_to_gamma(p.accent, 0.22), "{}", p.name);
            assert_eq!(look.ink, p.accent, "{}", p.name);
            let c = crate::notes::colour(Some("amber"));
            assert_eq!(crate::notes::inks(c, true, p.canvas), (c, c));
        }
    }

    /// `n` settings named `s0`..: `required` and `given` are the indices of those the operator needs and those given.
    fn settings(n: usize, required: &[usize], given: &[usize]) -> Vec<(String, bool, bool)> {
        (0..n).map(|i| (format!("s{i}"), required.contains(&i), given.contains(&i))).collect()
    }

    /// The names chosen (shown, folded) of settings made by `settings`.
    fn picked(all: &[(String, bool, bool)], essentials: Option<&[&str]>, open: bool) -> (Vec<String>, Vec<String>) {
        let c: Vec<Candidate> = all
            .iter()
            .map(|(name, required, given)| Candidate {
                name,
                required: *required,
                given: *given,
                fed: false,
                shown: false,
                hidden: false,
            })
            .collect();
        let (shown, folded) = choose(&c, essentials, open);
        let names = |v: Vec<usize>| v.into_iter().map(|i| all[i].0.clone()).collect::<Vec<_>>();
        (names(shown), names(folded))
    }

    /// The order: what the operator needs, then what is given, then the essential ones in the list's order; the
    /// others folded.
    #[test]
    fn settings_are_chosen_in_order() {
        let all = settings(8, &[5], &[3]);
        let (shown, folded) = picked(&all, Some(&["s7", "s1"]), false);
        assert_eq!(shown, ["s5", "s3", "s7", "s1"]);
        assert_eq!(folded, ["s0", "s2", "s4", "s6"]);
    }

    /// At most four rows, the surplus folded (given ones too, counted in the fold row's words).
    #[test]
    fn settings_shown_are_capped() {
        let all = settings(9, &[0, 1], &[2, 3, 4]);
        let (shown, folded) = picked(&all, Some(&["s8"]), false);
        assert_eq!(shown, ["s0", "s1", "s2", "s3"]);
        assert_eq!(folded.len(), 5);
        assert!(folded.contains(&"s4".to_string()) && folded.contains(&"s8".to_string()));
        // unfolded: all of them, the order kept
        let (open, _) = picked(&all, Some(&["s8"]), true);
        assert_eq!(open.len(), 9);
        assert_eq!(&open[..5], ["s0", "s1", "s2", "s3", "s4"]);
        assert_eq!(open[5], "s8");
    }

    /// An operator without a list of essentials and of at most three settings shows them all; of more, those it
    /// needs and those given.
    #[test]
    fn few_settings_are_all_shown() {
        let (shown, folded) = picked(&settings(3, &[], &[]), None, false);
        assert_eq!((shown.len(), folded.len()), (3, 0));
        let (shown, folded) = picked(&settings(5, &[1], &[4]), None, false);
        assert_eq!(shown, ["s1", "s4"]);
        assert_eq!(folded.len(), 3);
        // (a list of essentials, even of nothing, makes the operator one of many)
        let (shown, _) = picked(&settings(3, &[], &[]), Some(&[]), false);
        assert!(shown.is_empty());
    }

    /// `n` settings named `s0`.., `fed` read another value, `shown` and `hidden` asked by the node: the names chosen.
    fn picked_by(
        n: usize,
        (required, given, fed): (&[usize], &[usize], &[usize]),
        (shown, hidden): (&[usize], &[usize]),
        essentials: Option<&[&str]>,
        open: bool,
    ) -> (Vec<String>, Vec<String>) {
        let names: Vec<String> = (0..n).map(|i| format!("s{i}")).collect();
        let all: Vec<Candidate> = (0..n)
            .map(|i| Candidate {
                name: &names[i],
                required: required.contains(&i),
                given: given.contains(&i) || fed.contains(&i),
                fed: fed.contains(&i),
                shown: shown.contains(&i),
                hidden: hidden.contains(&i),
            })
            .collect();
        let (s, f) = choose(&all, essentials, open);
        let names = |v: Vec<usize>| v.into_iter().map(|i| format!("s{i}")).collect::<Vec<_>>();
        (names(s), names(f))
    }

    /// What the node asks: a setting to show comes after those needed and given, beyond the cap; one to hide is
    /// folded, last, and counted among the folded (given or not); what reads another value is never hidden and
    /// always shown, beyond the cap too; unfolded, the hidden ones come last.
    #[test]
    fn the_node_chooses_the_settings_on_its_box() {
        let essentials: Option<&[&str]> = Some(&["s7", "s1"]);
        // shown: a folded one, after those given
        let (shown, folded) = picked_by(8, (&[5], &[3], &[]), (&[0], &[]), essentials, false);
        assert_eq!(shown, ["s5", "s3", "s0", "s7"], "{shown:?}");
        assert_eq!(folded.len(), 4);
        // shown beyond the cap of four
        let (shown, _) = picked_by(9, (&[0, 1], &[2, 3], &[]), (&[8], &[]), essentials, false);
        assert_eq!(shown, ["s0", "s1", "s2", "s3", "s8"]);
        // hidden: an essential left out, a given one folded too (counted by the caller among the given)
        let (shown, folded) = picked_by(8, (&[], &[3], &[]), (&[], &[7, 3]), essentials, false);
        assert!(!shown.contains(&"s7".to_string()) && !shown.contains(&"s3".to_string()), "{shown:?}");
        assert!(folded.contains(&"s7".to_string()) && folded.contains(&"s3".to_string()));
        assert_eq!(folded[folded.len() - 2..], ["s3", "s7"], "hidden last");
        let (open, _) = picked_by(8, (&[], &[3], &[]), (&[], &[7, 3]), essentials, true);
        assert_eq!(open.len(), 8);
        assert_eq!(open[6..], ["s3", "s7"]);
        // a setting that reads a value: shown even beyond the cap and when hidden
        let (shown, _) = picked_by(9, (&[0, 1], &[2, 3], &[6]), (&[], &[6]), essentials, false);
        assert!(shown.contains(&"s6".to_string()) && shown.len() == 5, "{shown:?}");
        // few settings: all, but those hidden
        let (shown, folded) = picked_by(3, (&[], &[], &[]), (&[], &[1]), None, false);
        assert_eq!((shown, folded), (vec!["s0".to_string(), "s2".to_string()], vec!["s1".to_string()]));
    }

    /// A setting can read a value when it takes a number, a whole number, a yes or no or a text: not a file, a
    /// script, a table of rules, the metrics, a list or a table given; one given as a reference or a plain value can.
    #[test]
    fn a_setting_that_can_read_a_value_has_a_socket() {
        use serde_json::json;
        use terraflux_graph::PortSpec;
        let feed = |op: &str, p: &PortSpec, v: Option<serde_json::Value>| feed_type(op, p, v.as_ref());
        let number = PortSpec::optional("number", Type::Number, "a number");
        let yes = PortSpec::optional("yes", Type::Bool, "a flag");
        let text = PortSpec::optional("text", Type::Text, "a text").choices(["a", "b"]);
        let table = PortSpec::optional("table", Type::Table, "rows");
        assert_eq!(feed("x.y", &number, None), Some(Type::Number));
        assert_eq!(feed("x.y", &yes, Some(json!(true))), Some(Type::Bool));
        assert_eq!(feed("x.y", &text, None), Some(Type::Text));
        assert_eq!(feed("x.y", &number, Some(json!("$rate"))), Some(Type::Number));
        assert_eq!(feed("x.y", &number, Some(json!({ "from": "a.b" }))), Some(Type::Number));
        assert_eq!(feed("x.y", &table, None), None);
        assert_eq!(feed("x.y", &number, Some(json!([1, 2]))), None);
        let path = PortSpec::optional("path", Type::Text, "a file");
        assert_eq!(feed("raster.read", &path, None), None);
        let script = PortSpec::optional("expression", Type::Text, "a script");
        assert_eq!(feed("raster.calc", &script, None), None);
        // what may feed it: a number a number or a whole number, not a map, a table or a yes or no for a number
        assert!(feeds(Type::Number, Type::Integer) && feeds(Type::Any, Type::Text) && feeds(Type::Bool, Type::Bool));
        assert!(
            !feeds(Type::Map, Type::Number) && !feeds(Type::Table, Type::Number) && !feeds(Type::Bool, Type::Number)
        );
    }

    /// The words of the row that unfolds the settings: the given ones counted only when there are some.
    #[test]
    fn the_settings_fold_row_counts_what_is_given() {
        assert_eq!(more_label(5, 2, false), "+ 5 settings · 2 given");
        assert_eq!(more_label(1, 0, false), "+ 1 setting");
        assert_eq!(more_label(5, 2, true), "- fewer");
    }

    /// A value as its row says it.
    #[test]
    fn values_are_told_short() {
        use serde_json::json;
        assert_eq!(value_text(&json!("queen")), "queen");
        assert_eq!(value_text(&json!(0.25)), "0.25");
        assert_eq!(value_text(&json!([1, 2])), "[1,2]");
        assert_eq!(value_text(&json!("$gap")), "← $gap");
        assert_eq!(value_text(&json!({ "from": "a.out" })), "← a.out");
        assert_eq!(value_text(&json!("a\nb")), "a b");
        let long = value_text(&json!("x".repeat(100)));
        assert_eq!(long.chars().count(), VALUE_MAX);
        assert!(long.ends_with('…'));
    }

    /// A node of an operator of many settings: the box's rows follow the choice, a setting given comes first, the
    /// height counts the rows, nothing when the preference is off, nothing for a container or a node of the
    /// library.
    #[test]
    fn a_nodes_settings_are_its_rows() {
        let r = standard();
        let plain = Node::new("m", "metrics.landscape");
        let none = node_settings(&plain, r, false, false);
        assert!(none.rows.is_empty() && none.folded == 0);
        let set = node_settings(&plain, r, false, true);
        let sig = r.sig("metrics.landscape").unwrap();
        let essentials = terraflux_ops::essentials::essentials("metrics.landscape").unwrap();
        assert!(!set.rows.is_empty() && set.rows.len() <= MAX_SETTINGS);
        for row in &set.rows {
            let p = sig.params.iter().find(|p| p.name == row.name).unwrap();
            assert!(p.required || essentials.contains(&p.name.as_str()), "{}", row.name);
            assert!(!row.given);
        }
        // a setting that is not essential, given: first, and told in the fold row
        let odd = sig
            .params
            .iter()
            .find(|p| {
                !p.required && !essentials.contains(&p.name.as_str()) && !sig.inputs.iter().any(|i| i.name == p.name)
            })
            .expect("a setting that is not essential")
            .name
            .clone();
        let given = Node::new("m", "metrics.landscape").param(&odd, 7);
        let set = node_settings(&given, r, false, true);
        assert_eq!(set.rows[0].name, odd);
        assert!(set.rows[0].given && set.rows[0].value == "7");
        assert!(set.rows.len() <= MAX_SETTINGS && set.folded > 0);
        let all = node_settings(&given, r, true, true);
        assert!(all.open && all.rows.len() > set.rows.len() && all.label == "- fewer");
        // the height counts the rows
        let (rows, with) = (1, box_height(1, set.count(), false, false));
        assert_eq!(with, box_height(rows, 0, false, false) + SEP + set.count() as f32 * ROW);
        assert_eq!(box_height(2, 0, true, false), HEAD + 2.0 * ROW + 6.0 + FOOT);
    }

    /// How a click edits a setting: a yes or no turns over, a few values are chosen from, a number or a text is
    /// typed; what reads another value, a file, a script, the metrics, a table of rules and a list are left to the
    /// Node pane.
    #[test]
    fn a_settings_kind_is_decided_by_what_it_is() {
        use serde_json::json;
        use terraflux_graph::PortSpec;
        let yes = PortSpec::optional("yes", Type::Bool, "a flag (default true)");
        let number = PortSpec::optional("number", Type::Number, "a number (default 1)");
        let pick = PortSpec::optional("pick", Type::Text, "one of them").choices(["a", "b"]);
        let kind = |op: &str, p: &PortSpec, v: Option<serde_json::Value>| setting_kind(op, p, v.as_ref());
        assert_eq!(kind("x.y", &yes, None), Kind::Bool);
        assert_eq!(kind("x.y", &yes, Some(json!(false))), Kind::Bool);
        assert_eq!(kind("x.y", &pick, Some(json!("a"))), Kind::Choice);
        assert_eq!(kind("x.y", &number, None), Kind::Text);
        assert_eq!(kind("x.y", &number, Some(json!(3))), Kind::Text);
        // reading another value, a list or a table, a text of several lines
        for v in [
            json!("$size"),
            json!({ "from": "a.b" }),
            json!([1, 2]),
            json!({ "a": 1 }),
            json!(
                "a
b"
            ),
        ] {
            assert_eq!(kind("x.y", &number, Some(v.clone())), Kind::Complex, "{v}");
            assert_eq!(kind("x.y", &yes, Some(v)), Kind::Complex);
        }
        let text = PortSpec::optional("expression", Type::Text, "a script");
        assert_eq!(kind("raster.calc", &text, None), Kind::Complex);
        assert_eq!(kind("vector.calc", &text, None), Kind::Text);
        let rules = PortSpec::optional("rules", Type::Any, "a table");
        assert_eq!(kind("raster.reclassify", &rules, None), Kind::Complex);
        let metrics = PortSpec::optional("metrics", Type::Text, "which");
        assert_eq!(kind("metrics.landscape", &metrics, None), Kind::Complex);
        assert_eq!(kind("x.y", &metrics, None), Kind::Text);
        let path = PortSpec::optional("path", Type::Text, "a file");
        // a file operator's path is chosen in a dialog; one that reads another value, or another operator's, is not
        assert_eq!(kind("raster.read", &path, None), Kind::File);
        assert_eq!(kind("raster.write", &path, Some(json!("a.tif"))), Kind::File);
        assert_eq!(kind("raster.write", &path, Some(json!("$where"))), Kind::Complex);
        assert_eq!(kind("x.y", &path, None), Kind::Complex);
        // the rows of a real operator carry it
        let w = Node::new("w", "raster.write");
        let set = node_settings(&w, standard(), false, true);
        let row = set.rows.iter().find(|r| r.name == "path").expect("the path row");
        assert_eq!((row.kind, row.given, row.value.as_str()), (Kind::File, false, CHOOSE));
        let n = Node::new("opt", "prioritize.optimize").param("solver", "highs").param("gap", 0.1);
        let set = node_settings(&n, standard(), false, true);
        let of = |name: &str| set.rows.iter().find(|r| r.name == name).map(|r| r.kind);
        assert_eq!((of("solver"), of("gap")), (Some(Kind::Choice), Some(Kind::Text)));
    }

    /// A node dragged in a scene of wires that go around boxes: after each step the wires are as a full look at all
    /// of them finds (only those near the node were looked at), and what `settle` gives is the same as a new scene.
    #[test]
    fn a_node_dragged_leaves_the_wires_as_a_full_look_finds_them() {
        let mut m = Model::new("around");
        // a grid of nodes, each reading the one before and the first one (long wires crossing the boxes)
        for k in 0..60 {
            let mut n = Node::new(&format!("n{k}"), "raster.calc").param("expression", "a + b");
            if k > 0 {
                n = n.input("a", &format!("n{}.map", k - 1));
            }
            if k > 2 {
                n = n.input("b", &format!("n{}.map", k * 5 % 3));
            }
            n.pos = Some([(k % 10) as f32 * 260.0, (k / 10) as f32 * 120.0]);
            m.nodes.push(n);
        }
        let v = egui::Visuals::dark();
        let status = BTreeStatus::new();
        let mut measure = |s: &str, _: &FontId| s.len() as f32 * 7.0;
        let mut build = |m: &Model| {
            Scene::build(
                m,
                &m.nodes,
                standard(),
                &[],
                &status,
                &v,
                true,
                &HashSet::new(),
                None,
                true,
                false,
                &mut measure,
            )
        };
        let mut scene = build(&m);
        assert!(scene.edges.iter().any(|e| !e.bend.is_empty()), "wires go around boxes");
        let at = scene.index["n13"];
        let start = scene.boxes[at].rect.min;
        for k in 1..=40 {
            let to = start + Vec2::new(k as f32 * 13.0, k as f32 * 9.0 - 100.0);
            scene.move_box(at, to, k);
            for e in 0..scene.edges.len() {
                assert_eq!(scene.edges[e].bend, scene.detour(e, Some(at)), "wire {e} at step {k}");
            }
        }
        scene.settle(99);
        // a new scene, the node where it was let go
        m.nodes[13].pos = Some([scene.boxes[at].rect.min.x, scene.boxes[at].rect.min.y]);
        let fresh = build(&m);
        for e in 0..fresh.edges.len() {
            assert_eq!(scene.edges[e].bend, fresh.edges[e].bend, "wire {e} settled");
        }
    }
}
