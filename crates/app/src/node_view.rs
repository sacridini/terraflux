//! The side panel of the node selected (the Node pane): its name and operator, the problems found in it, what it
//! does (its first sentence, the rest a click away), then what is edited: its inputs (those it needs, those given
//! and the essential ones first, the optional others folded away), its settings (a row each, named in words at the
//! left, a dot before those given, right-click: back to the default; lists and tables of values edited item by
//! item), a container's body, and its record: the note of what it is for, why it was chosen, the references, the
//! assumptions and the alternatives set aside. An operator of many settings shows its essential ones
//! ([`terraflux_ops::essentials`]) and folds the others as advanced. Every field is editable. With no node
//! selected, the model's record: its name, description, the request it answers, the summary of the conversation
//! that led to it, its author.
//! It is a tab of the dock and, by default, a panel beside the selected node's box on the canvas
//! ([`crate::builder`]): the same content in both.

use std::collections::BTreeMap;

use egui::{RichText, Ui};
use terraflux_graph::{Data, DataKind, Input, Issue, Node, Severity, Source};
use terraflux_ops::Registry;

use crate::app::Session;

/// A setting's name in words: `gray_threshold` is "Gray threshold".
pub fn label_of(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut c = words.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// What a setting is when not given, as its doc says it, for the hint of its empty field: "default 0.1" from "the
/// relative optimality gap (default 0.1, as prioritizr)", "0.5" from "the weight of edges to no unit (0.5)"; else
/// nothing (what it does is on the hover of its name).
pub fn default_of(doc: &str) -> String {
    if let Some(at) = doc.find("(default ") {
        let rest = &doc[at + 1..];
        // up to the first ) , ; or : outside brackets: a list's commas are its own ("(default [0.05, 0.95])")
        let mut depth = 0usize;
        let mut end = rest.len();
        for (i, c) in rest.char_indices() {
            match c {
                '[' | '{' | '(' => depth += 1,
                ']' | '}' | ')' if depth > 0 => depth -= 1,
                ')' | ',' | ';' | ':' if depth == 0 => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        let d = rest[..end].trim();
        if d.chars().count() <= 32 {
            return d.to_string();
        }
    }
    // a value in brackets at the end: one word or number ("(0.5)", "(true)")
    if let Some(inner) = doc.trim_end().strip_suffix(')').and_then(|d| d.rsplit_once('(')).map(|(_, v)| v.trim())
        && !inner.is_empty()
        && !inner.contains(' ')
        && inner.chars().count() <= 14
    {
        return inner.to_string();
    }
    String::new()
}

/// The first sentence of what an operator does (up to a full stop followed by a capital, at most about 140
/// characters, cut at a word), and whether there is more.
pub fn first_sentence(doc: &str) -> (String, bool) {
    let doc = doc.trim();
    let chars: Vec<char> = doc.chars().collect();
    let mut end = chars.len();
    for k in 1..chars.len().saturating_sub(2) {
        if chars[k] == '.' && chars[k + 1] == ' ' && chars[k + 2].is_uppercase() {
            end = k + 1;
            break;
        }
    }
    const MOST: usize = 140;
    if end > MOST + 40 {
        let cut = chars[..MOST].iter().rposition(|c| *c == ' ').unwrap_or(MOST);
        let short: String = chars[..cut].iter().collect();
        return (format!("{}…", short.trim_end_matches([',', ';', ':'])), true);
    }
    (chars[..end].iter().collect(), end < chars.len())
}

/// What a submodel node's file says about itself: its words, what it takes (the ones the node gives marked) and
/// gives. Read again when the file changes.
fn submodel_about(ui: &mut Ui, s: &Session, n: &Node) {
    let Some(p) = n.params.get("path").and_then(|p| p.as_str()) else { return };
    let file = if std::path::Path::new(p).is_absolute() { p.into() } else { s.base().join(p) };
    let stamp = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    let key = ui.make_persistent_id(("submodel about", &file));
    type Read = (Option<std::time::SystemTime>, Result<terraflux_graph::submodel::About, String>);
    let cached: Option<Read> = ui.data(|d| d.get_temp(key));
    let (_, about) = match cached {
        Some(c) if c.0 == stamp => c,
        _ => {
            let c: Read = (stamp, terraflux_graph::submodel::about(&file).map_err(|e| e.to_string()));
            ui.data_mut(|d| d.insert_temp(key, c.clone()));
            c
        }
    };
    let weak = ui.visuals().weak_text_color();
    match about {
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("the submodel does not read: {e}"));
        }
        Ok(a) => {
            if let Some(d) = &a.description {
                ui.label(d);
            }
            for i in &a.inputs {
                let mut line = format!("{}: {}", i.name, i.ty.name());
                if let Some(v) = &i.value {
                    line.push_str(&format!(" = {v}"));
                }
                if n.inputs.contains_key(&i.name) {
                    line.push_str(" (given)");
                }
                ui.label(RichText::new(line).size(11.5).color(weak)).on_hover_text(i.note.clone().unwrap_or_default());
            }
            for (k, from) in &a.outputs {
                ui.label(RichText::new(t!("gives {k} (from {from})", k, from)).size(11.5).color(weak));
            }
        }
    }
}

/// The issues of a node of a scope (those of its ports and, for a container, of its body).
fn issues_of<'a>(s: &'a Session, path: &[String], id: &str) -> Vec<&'a Issue> {
    let at = if path.is_empty() { id.to_string() } else { format!("{}/{id}", path.join("/")) };
    s.shown_issues()
        .filter(|i| {
            let head = i.at.split('.').next().unwrap_or("");
            head == at || head.strip_prefix(&at).is_some_and(|rest| rest.starts_with('/'))
        })
        .collect()
}

/// What "Run on a folder..." does.
pub const FOLDER_HELP: &str = "every raster of a folder through this node, file by file: it, and the nodes after it \
     that take its maps, run once per file (a file that fails does not stop the others), each file's name kept; a \
     raster.write after them writes a file per file, the tables are gathered in one";

/// What "Run again" of the files that failed does.
pub const FAILED_HELP: &str = "runs the nodes again up to this one: when they write files, the files done before \
     (their records, .json) are not run again, only those that failed";

/// What "Make it a chain of nodes" does.
pub const CHAIN_HELP: &str = "the folder read by a raster.read, the operator a node of its own (its settings in its \
     pane, its maps seen), what it gives written by raster.write and table.write: run file by file as here, the \
     files done before not run again";

/// The nodes of the scope on the canvas that are selected (two or more: the pane of several).
fn chosen_nodes(s: &Session) -> Vec<Node> {
    if s.editor.chosen.len() < 2 {
        return Vec::new();
    }
    let Some(scope) = s.source.scope(&s.editor.path) else { return Vec::new() };
    scope.iter().filter(|n| s.editor.chosen.contains(&n.id)).cloned().collect()
}

/// A setting's value as its row shows it: a text as it is, any other value as JSON.
fn shown_value(v: &serde_json::Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), String::from)
}

/// The pane of two or more nodes selected: of one operator, the settings they have in common (a value they
/// differ in: "several values"), changed in all of them at once, in one step of undo; of several, the list of
/// them, a click on one selecting it alone.
fn many_panel(ui: &mut Ui, s: &mut Session, r: &Registry, nodes: &[Node]) {
    let path = s.editor.path.clone();
    // (the text typed so far belongs to these nodes)
    let ids: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
    if s.fields.get("many.ids").map(String::as_str) != Some(ids.join("\n").as_str()) {
        s.fields.clear();
        s.fields.insert("many.ids".into(), ids.join("\n"));
    }
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for n in nodes {
        let op = crate::editor_view::op_label(n);
        match kinds.iter_mut().find(|(k, _)| *k == op) {
            Some((_, c)) => *c += 1,
            None => kinds.push((op, 1)),
        }
    }
    let same = kinds.len() == 1 && nodes.iter().all(|n| n.uses.is_none() && n.body.is_none());
    let title = if kinds.len() == 1 {
        format!("{} {} selected", nodes.len(), kinds[0].0)
    } else {
        kinds.iter().map(|(k, c)| format!("{c} {k}")).collect::<Vec<_>>().join(", ")
    };
    ui.label(RichText::new(title).strong().size(egui::TextStyle::Body.resolve(ui.style()).size * 1.25));
    let mut change: Option<Result<(), String>> = None;
    let weak = ui.visuals().weak_text_color();
    match r.sig(&nodes[0].op).filter(|_| same) {
        None => {
            ui.label(RichText::new(t!("Click one to select it alone, with its own pane.")).color(weak));
            for n in nodes {
                ui.horizontal(|ui| {
                    if ui.link(RichText::new(&n.id).monospace()).clicked() {
                        s.editor.chosen = [n.id.clone()].into();
                        s.selected = Some(n.id.clone());
                        s.fields.clear();
                    }
                    ui.label(RichText::new(crate::editor_view::op_label(n)).monospace().color(weak));
                });
            }
        }
        Some(sig) => {
            ui.label(
                RichText::new(t!("A setting changed here is changed in all of them; the inputs and notes of each are in its own pane."))
                    .color(weak),
            );
            let mut params: Vec<(String, String, Option<terraflux_graph::PortSpec>)> =
                sig.params.iter().map(|p| (p.name.clone(), p.doc.clone(), Some(p.clone()))).collect();
            for k in nodes.iter().flat_map(|n| n.params.keys()) {
                if !params.iter().any(|(p, _, _)| p == k) {
                    params.push((k.clone(), String::new(), None));
                }
            }
            let essentials = terraflux_ops::essentials::essentials(&nodes[0].op);
            let input = |name: &str| sig.inputs.iter().any(|i| i.name == name);
            let (main, advanced): (Vec<_>, Vec<_>) = params.into_iter().partition(|(name, _, spec)| {
                essentials.is_none()
                    || spec.as_ref().is_none_or(|p| p.required)
                    || (essentials.is_some_and(|e| e.contains(&name.as_str())) && !input(name))
            });
            let label_w = (ui.available_width() * 0.4).clamp(60.0, 150.0);
            let mut edit: Option<(String, String)> = None;
            crate::theme::card(ui, "Settings", |ui| {
                for (name, doc, spec) in &main {
                    if let Some(e) = many_setting(ui, s, nodes, name, doc, spec.as_ref(), label_w) {
                        edit = Some(e);
                    }
                }
                if !advanced.is_empty() {
                    ui.add_space(2.0);
                    egui::CollapsingHeader::new(RichText::new(t!("Advanced ({n})", n = advanced.len())).size(11.5))
                        .id_salt(("advanced settings of many", &nodes[0].op))
                        .default_open(false)
                        .show(ui, |ui| {
                            for (name, doc, spec) in &advanced {
                                if let Some(e) = many_setting(ui, s, nodes, name, doc, spec.as_ref(), label_w) {
                                    edit = Some(e);
                                }
                            }
                        });
                }
            });
            if let Some((name, text)) = edit {
                change = Some(crate::editor::set_param_many(&mut s.source, r, &path, &ids, &name, &text));
            }
        }
    }
    match change {
        Some(Ok(())) => {
            s.fields.clear();
            s.editor.message = None;
            s.edited();
        }
        Some(Err(e)) => s.editor.message = Some(e),
        None => {}
    }
}

/// A setting of the nodes selected, a row: its name, and what edits its value in all of them (a list to choose
/// from, or a text, when it is left). The value they all have, or "several values" (the first of them listed). The
/// name and the text to give them all, when it was edited.
fn many_setting(
    ui: &mut Ui,
    s: &mut Session,
    nodes: &[Node],
    name: &str,
    doc: &str,
    spec: Option<&terraflux_graph::PortSpec>,
    label_w: f32,
) -> Option<(String, String)> {
    let mut seen: Vec<Option<&serde_json::Value>> = Vec::new();
    for n in nodes {
        let v = n.params.get(name);
        if !seen.contains(&v) {
            seen.push(v);
        }
    }
    let several = seen.len() > 1;
    let init = if several { String::new() } else { seen[0].map(shown_value).unwrap_or_default() };
    let mut out = None;
    ui.horizontal_top(|ui| {
        let given = seen.iter().any(|v| v.is_some());
        let label_id = ui
            .allocate_ui_with_layout(
                egui::vec2(label_w, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(label_w);
                    let words = if given { format!("• {}", label_of(name)) } else { label_of(name) };
                    let hover = if doc.is_empty() { name.to_string() } else { format!("{name}: {doc}") };
                    ui.add(egui::Label::new(words).truncate()).on_hover_text(hover).id
                },
            )
            .inner;
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            let options: Option<Vec<String>> = spec.and_then(|p| match (p.ty, p.choices.is_empty()) {
                (_, false) => Some(p.choices.clone()),
                (terraflux_graph::Type::Bool, _) => Some(vec!["true".into(), "false".into()]),
                _ => None,
            });
            if let Some(options) = options {
                let shown = if several {
                    "several values".to_string()
                } else if init.is_empty() {
                    "default".to_string()
                } else {
                    init.clone()
                };
                egui::ComboBox::from_id_salt(("many param", name))
                    .selected_text(shown)
                    .width(ui.available_width() - 8.0)
                    .show_ui(ui, |ui| {
                        if spec.is_some_and(|p| !p.required)
                            && ui.selectable_label(!several && init.is_empty(), t!("default")).clicked()
                        {
                            out = Some((name.to_string(), String::new()));
                        }
                        for o in &options {
                            if ui.selectable_label(!several && init == *o, o).clicked() {
                                out = Some((name.to_string(), o.clone()));
                            }
                        }
                    });
            } else {
                let key = format!("many.{name}");
                let mut text = field(s, &key, init.clone());
                let hint = if several { "several values".to_string() } else { default_of(doc) };
                // (named by the setting's label, for a screen reader and the tests)
                let resp = ui
                    .add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()).hint_text(hint))
                    .labelled_by(label_id);
                s.fields.insert(key, text.clone());
                if resp.lost_focus() && text != init {
                    out = Some((name.to_string(), text));
                }
            }
            if several {
                let mut list: Vec<String> =
                    seen.iter().take(3).map(|v| v.map_or("default".to_string(), shown_value)).collect();
                if seen.len() > 3 {
                    list.push("…".into());
                }
                ui.label(
                    RichText::new(t!("several values: {join}", join = list.join(", ")))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
            if given && ui.small_button("x").on_hover_text(t!("back to the default, in all of them")).clicked() {
                out = Some((name.to_string(), String::new()));
            }
        });
    });
    out
}

/// The operator of the node selected whose page the website has (not a node of the user's, a submodel or a model's
/// input): what Documentation, shift+F1 and the Help menu open.
pub fn doc_op(s: &Session, r: &Registry) -> Option<String> {
    let id = s.selected.as_ref().filter(|id| !crate::editor::is_source(id))?;
    let n = s.source.scope(&s.editor.path)?.iter().find(|n| &n.id == id)?;
    (n.uses.is_none() && r.sig(&n.op).is_some()).then(|| n.op.clone())
}

pub fn panel(ui: &mut Ui, s: &mut Session, r: &Registry) {
    let path = s.editor.path.clone();
    let nodes = chosen_nodes(s);
    if nodes.len() >= 2 {
        many_panel(ui, s, r, &nodes);
        return;
    }
    let Some(id) = s.selected.clone() else {
        ui.label(
            RichText::new(
                t!("Click a node to edit it; drag from an output (right) to an input (left) to connect them; \
                 double-click a container to edit its body."),
            )
            .color(ui.visuals().weak_text_color()),
        );
        model_record(ui, s);
        return;
    };
    // the box of something the scope reads: an input of the model (edited here), a container's value, a node
    // outside the body
    if crate::editor::is_source(&id) {
        source_panel(ui, s, r, &id);
        return;
    }
    let Some(n) = s.source.scope(&path).and_then(|v| v.iter().find(|n| n.id == id)).cloned() else {
        s.selected = None;
        return;
    };
    let mut change: Option<Result<(), String>> = None;
    let modern = crate::theme::modern();
    ui.horizontal(|ui| {
        let mut name = field(s, "id", n.id.clone());
        // (as wide as the pane lets it, beside its button; the modern look: the name as a heading, its button
        // when it was changed, Enter renaming too)
        let edited = name != n.id;
        let button = crate::theme::button_room(ui, "Rename");
        let resp = if modern {
            let room = ui.available_width() - if edited { button } else { 0.0 };
            ui.add(
                egui::TextEdit::singleline(&mut name)
                    .font(egui::FontId::proportional(egui::TextStyle::Body.resolve(ui.style()).size * 1.25))
                    .desired_width(room.max(40.0)),
            )
        } else {
            let room = (ui.available_width() - button).clamp(40.0, 140.0);
            ui.add(egui::TextEdit::singleline(&mut name).desired_width(room))
        };
        s.fields.insert("id".into(), name.clone());
        let entered = modern && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if ((!modern || edited) && ui.button(t!("Rename")).clicked()) || (entered && name != n.id) {
            change = Some(crate::editor::rename_node(&mut s.source, &path, &n.id, &name).map(|_| {
                if path.is_empty() {
                    crate::builder::preview_follow(s, Some((&n.id, &name)));
                }
                s.selected = Some(name.clone());
            }));
        }
    });
    crate::theme::chip(
        ui,
        RichText::new(crate::editor_view::op_label(&n)).monospace().color(ui.visuals().weak_text_color()),
    );
    // a node of the user's library: what it is, against the library; a group or a calculator: to save as one
    if let Some(c) = crate::my_nodes::pane(ui, s, r, &path, &n) {
        change = Some(c);
    }
    // a submodel: what its file says it is, takes and gives
    if n.op == terraflux_graph::SUBMODEL {
        submodel_about(ui, s, &n);
    }
    // what is wrong with it, first
    for i in issues_of(s, &path, &id) {
        let colour =
            if i.severity == Severity::Error { ui.visuals().error_fg_color } else { ui.visuals().warn_fg_color };
        ui.colored_label(colour, &i.message);
    }
    // it failed in the last run: why, a click away
    let failed = s.status_at(&path, &id) == Some(crate::editor_view::NodeStatus::Failed);
    if failed {
        let e = s.error.clone().unwrap_or_else(|| "it failed in the last run".into());
        ui.colored_label(ui.visuals().error_fg_color, e);
        if ui
            .add(crate::app::accent_button("Why it failed", true))
            .on_hover_text(t!("the Problems pane: what it was given, side by side, and what likely does not fit"))
            .clicked()
        {
            s.ask_problems = true;
        }
    }
    // its preview, run by itself after an edit, did not come: no error told until a run is asked for
    let previewed = s.preview.as_ref().is_some_and(|(n, _)| *n == id);
    let quiet = s.quiet_failed.as_deref().is_some_and(|at| previewed || at.split('/').next() == Some(id.as_str()));
    if path.is_empty() && !failed && quiet {
        ui.label(
            RichText::new(t!("Its preview could not be made yet: run the model (F5) to see why."))
                .color(ui.visuals().weak_text_color()),
        );
    }
    let sig = r.sig(&n.op).cloned();
    // what it does: the first sentence, the rest a click away (a node of the user's: its own words, above)
    if let Some(sig) = sig.as_ref().filter(|_| n.uses.is_none()) {
        let (short, more) = first_sentence(&sig.doc);
        let open_id = ui.make_persistent_id("node doc open");
        let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
        ui.add_space(2.0);
        ui.label(if open { sig.doc.as_str() } else { short.as_str() });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if more
                && ui
                    .add(egui::Label::new(
                        RichText::new(if open { "less" } else { "more..." })
                            .small()
                            .color(ui.visuals().hyperlink_color),
                    ))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .interact(egui::Sense::click())
                    .clicked()
            {
                open = !open;
                ui.data_mut(|d| d.insert_temp(open_id, open));
            }
            if ui
                .add(egui::Label::new(RichText::new(t!("Documentation")).small().color(ui.visuals().hyperlink_color)))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("this operator's page in the operator reference, in the browser"))
                .interact(egui::Sense::click())
                .clicked()
            {
                crate::docs::open(&crate::docs::page(&crate::docs::op_url(&n.op)));
            }
        });
    }
    // a segment.optimize that has run: its best value, to apply to a segmenter
    if path.is_empty() && n.op == crate::optimize_view::OP {
        crate::optimize_view::panel(ui, s, r, &n.id, "node", None);
    }
    // those it needs, those given and the essential ones, then the optional others folded away
    let essentials = terraflux_ops::essentials::essentials(&n.op);
    let essential = |name: &str| essentials.is_some_and(|e| e.contains(&name));
    let ports = crate::editor::input_ports(&n, r);
    // a node of the user's: its values not fed by another node are its settings (below, as an operator's)
    let (own_settings, ports): (Vec<_>, Vec<_>) =
        ports.into_iter().partition(|(port, ty, _)| crate::my_nodes::is_setting(&n, port, *ty));
    let (shown, folded): (Vec<_>, Vec<_>) =
        ports.into_iter().partition(|(port, _, required)| *required || n.inputs.contains_key(port) || essential(port));
    // (the room of a card's rows, in the modern look)
    let label_w = if modern {
        (ui.available_width() * 0.35 - 10.0).clamp(48.0, 150.0)
    } else {
        (ui.available_width() * 0.46).clamp(72.0, 160.0)
    };
    // (the modern look: the inputs' names as wide as the longest, what feeds them the rest)
    let inputs_w = if modern {
        let widest = shown.iter().chain(&folded).map(|(port, _, required)| {
            let name = if *required { format!("{port} *") } else { port.clone() };
            egui::WidgetText::from(name)
                .into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body)
                .size()
                .x
        });
        (widest.fold(0.0, f32::max) + 8.0).clamp(32.0, label_w.max(32.0))
    } else {
        label_w
    };
    crate::theme::card(ui, "Inputs", |ui| {
        // a row each: its name at the left, what feeds it (cut to the pane) or its value at the right
        let mut input_rows = |ui: &mut Ui, rows: &[(String, terraflux_graph::Type, bool)]| {
            for (port, ty, required) in rows {
                ui.horizontal(|ui| {
                    let name = if *required { format!("{port} *") } else { port.clone() };
                    let need = if *required { "needed" } else { "optional" };
                    ui.allocate_ui_with_layout(
                        egui::vec2(inputs_w, 20.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(inputs_w);
                            ui.add(egui::Label::new(name).truncate())
                                .on_hover_text(format!("{port}: {} ({need})", ty.name()));
                        },
                    );
                    match n.inputs.get(port) {
                        Some(Source::Ref(reference)) => {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let x = if modern {
                                    crate::theme::quiet(ui);
                                    ui.small_button(RichText::new("×").color(ui.visuals().weak_text_color()))
                                } else {
                                    ui.small_button("x")
                                };
                                if x.on_hover_text(t!("disconnect")).clicked() {
                                    change = Some(crate::editor::disconnect(&mut s.source, &path, &n.id, port));
                                }
                                if modern {
                                    let dark = crate::theme::current().dark;
                                    let colour = crate::editor_view::type_colour(*ty, dark)
                                        .unwrap_or(ui.visuals().weak_text_color());
                                    ref_chip(ui, &reference.to_string(), colour).on_hover_text(reference);
                                } else {
                                    ui.add(
                                        egui::Label::new(RichText::new(format!("<- {reference}")).monospace())
                                            .truncate(),
                                    )
                                    .on_hover_text(reference);
                                }
                            });
                        }
                        other => {
                            let init = match other {
                                Some(Source::Literal(v)) => v.to_string(),
                                _ => String::new(),
                            };
                            let key = format!("in.{port}");
                            let mut text = field(s, &key, init.clone());
                            let edit = egui::TextEdit::singleline(&mut text)
                                .desired_width(ui.available_width())
                                .hint_text(t!("value"));
                            let resp = ui.add(edit);
                            s.fields.insert(key, text.clone());
                            if resp.lost_focus() && text != init {
                                change = Some(crate::editor::set_literal(&mut s.source, r, &path, &n.id, port, &text));
                            }
                        }
                    }
                });
            }
        };
        if shown.is_empty() && folded.is_empty() {
            ui.label(RichText::new(t!("none")).color(ui.visuals().weak_text_color()));
        }
        input_rows(ui, &shown);
        if !folded.is_empty() {
            egui::CollapsingHeader::new(RichText::new(t!("Optional inputs ({n})", n = folded.len())).size(11.5))
                .id_salt(("optional inputs", &n.op))
                .default_open(false)
                .show(ui, |ui| input_rows(ui, &folded));
        }
        // a folder of rasters through it: it runs once per file
        if crate::editor::folder_port(&n, r).is_some()
            && ui.button(t!("Run on a folder...")).on_hover_text(FOLDER_HELP).clicked()
            && let Some(folder) = rfd::FileDialog::new().set_title(t!("The folder of the rasters")).pick_folder()
        {
            let folder = folder.to_string_lossy().into_owned();
            change = Some(crate::editor::run_on_folder(&mut s.source, r, &path, &n.id, &folder).map(|_| ()));
        }
    });
    // the files of a folder that failed in the last run, the chain run from this node
    let at = if path.is_empty() { n.id.clone() } else { format!("{}/{}", path.join("/"), n.id) };
    if let Some(failed) = s.failures.get(&at).cloned() {
        ui.separator();
        ui.label(
            RichText::new(t!("Files that failed ({n})", n = failed.len())).strong().color(ui.visuals().warn_fg_color),
        );
        egui::ScrollArea::vertical().id_salt("failed files").max_height(180.0).show(ui, |ui| {
            for (name, why) in &failed {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(name).strong());
                    ui.label(RichText::new(why).color(ui.visuals().weak_text_color()));
                });
            }
        });
        ui.horizontal(|ui| {
            if ui.button(t!("Run again")).on_hover_text(FAILED_HELP).clicked() {
                crate::builder::run_selected(ui.ctx(), s);
            }
            if ui.button(t!("Copy the list")).clicked() {
                let text: Vec<String> = failed.iter().map(|(name, why)| format!("{name}\t{why}")).collect();
                ui.ctx().copy_text(text.join("\n"));
            }
        });
    }
    // the old way of a folder: made the new one
    if n.op == "batch.run" && ui.button(t!("Make it a chain of nodes")).on_hover_text(CHAIN_HELP).clicked() {
        change = Some(crate::editor::batch_to_chain(&mut s.source, r, &path, &n.id).map(|id| {
            s.editor.chosen = [id.clone()].into();
            s.selected = Some(id);
        }));
    }
    if !own_settings.is_empty() {
        crate::theme::card(ui, "Settings", |ui| {
            for (port, ty, required) in &own_settings {
                if let Some(c) = user_setting(ui, s, r, &n, &path, port, *ty, *required, label_w) {
                    change = Some(c);
                }
            }
        });
    }
    if sig.as_ref().is_some_and(|g| g.extra.is_some() || g.container) && n.uses.is_none() {
        ui.horizontal_wrapped(|ui| {
            let mut name = field(s, "new_input", String::new());
            ui.add(egui::TextEdit::singleline(&mut name).desired_width(100.0).hint_text(t!("name")));
            let mut value = field(s, "new_value", String::new());
            ui.add(egui::TextEdit::singleline(&mut value).desired_width(100.0).hint_text(t!("$input, node.port or value")));
            s.fields.insert("new_input".into(), name.clone());
            s.fields.insert("new_value".into(), value.clone());
            if ui.button(t!("Add input")).clicked() && !name.is_empty() {
                let v = value.trim();
                change = Some(if v.starts_with('$') || v.starts_with('@') || terraflux_graph::Ref::parse(v).is_ok() {
                    crate::editor::connect(&mut s.source, r, &path, v, &n.id, &name)
                } else {
                    crate::editor::set_literal(&mut s.source, r, &path, &n.id, &name, v)
                });
            }
        });
    }
    // (a group's settings of the class tree only on a branch of it: a group of a stage, or a node of yours, has none)
    let branch = n.op != terraflux_graph::GROUP || n.params.contains_key("class");
    let mut params: Vec<(String, String, Option<terraflux_graph::PortSpec>)> = sig
        .as_ref()
        .map(|g| g.params.iter().filter(|_| branch).map(|p| (p.name.clone(), p.doc.clone(), Some(p.clone()))).collect())
        .unwrap_or_default();
    for k in n.params.keys() {
        if !params.iter().any(|(p, _, _)| p == k) {
            params.push((k.clone(), String::new(), None));
        }
    }
    if !params.is_empty() {
        let readable = readable(s, r, &n, &path);
        let readable = readable.as_slice();
        crate::theme::card(ui, "Settings", |ui| {
            // an operator of many settings: those it needs and its essential ones, the others folded as advanced
            // (a name of the list that is an input's is the input's: `features` of prioritize.optimize)
            let input = |name: &str| sig.as_ref().is_some_and(|g| g.inputs.iter().any(|i| i.name == name));
            let (main, advanced): (Vec<_>, Vec<_>) = params.into_iter().partition(|(name, _, spec)| {
                essentials.is_none() || spec.as_ref().is_none_or(|p| p.required) || (essential(name) && !input(name))
            });
            for (name, doc, spec) in &main {
                if let Some(c) = setting_marked(ui, s, &n, &path, name, doc, spec.as_ref(), label_w, readable) {
                    change = Some(c);
                }
            }
            if !advanced.is_empty() {
                let given = advanced.iter().filter(|(name, _, _)| n.params.contains_key(name)).count();
                let title = if given > 0 {
                    format!("Advanced ({} · {given} given)", advanced.len())
                } else {
                    format!("Advanced ({})", advanced.len())
                };
                ui.add_space(2.0);
                // (opened from a setting folded here: unfolded, to show it)
                let wanted =
                    s.editor.panel_focus.as_deref().is_some_and(|f| advanced.iter().any(|(name, _, _)| name == f));
                egui::CollapsingHeader::new(RichText::new(title).size(11.5))
                    .id_salt(("advanced settings", &n.id))
                    .default_open(given > 0)
                    .open(wanted.then_some(true))
                    .show(ui, |ui| {
                        for (name, doc, spec) in &advanced {
                            if let Some(c) =
                                setting_marked(ui, s, &n, &path, name, doc, spec.as_ref(), label_w, readable)
                            {
                                change = Some(c);
                            }
                        }
                    });
            }
        });
    }
    if let Some(b) = &n.body {
        crate::theme::card(ui, "Body", |ui| {
            let maps: Vec<(&str, &BTreeMap<String, String>)> = if n.op == terraflux_graph::GROUP {
                vec![("outputs", &b.outputs)]
            } else if n.op == terraflux_graph::EACH {
                vec![("collect", &b.collect)]
            } else if n.op == terraflux_graph::SWITCH {
                Vec::new()
            } else {
                vec![("carry", &b.carry), ("collect", &b.collect)]
            };
            // a group's outputs: each with its name to edit and arrows to order them (as its box shows them)
            let editable = n.op == terraflux_graph::GROUP && n.uses.is_none();
            for (which, map) in &maps {
                if editable && *which == "outputs" {
                    let names: Vec<String> = b.output_names().into_iter().cloned().collect();
                    for (i, k) in names.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let mut text = field(s, &format!("output_name {k}"), k.clone());
                            let room = (ui.available_width() - 120.0).clamp(40.0, 110.0);
                            let resp = ui
                                .add(
                                    egui::TextEdit::singleline(&mut text)
                                        .id_salt(("output name", &n.id, k))
                                        .desired_width(room),
                                )
                                .on_hover_text(t!("the output's name: Enter renames it, and what reads it follows"));
                            s.fields.insert(format!("output_name {k}"), text.clone());
                            if resp.lost_focus() && text.trim() != k && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                change =
                                    Some(crate::editor::rename_output(&mut s.source, r, &path, &n.id, k, text.trim()));
                            }
                            if ui.add_enabled(i > 0, egui::Button::new("↑").small()).on_hover_text(t!("up")).clicked() {
                                change = Some(crate::editor::move_output(&mut s.source, &path, &n.id, k, true));
                            }
                            if ui
                                .add_enabled(i + 1 < names.len(), egui::Button::new("↓").small())
                                .on_hover_text(t!("down"))
                                .clicked()
                            {
                                change = Some(crate::editor::move_output(&mut s.source, &path, &n.id, k, false));
                            }
                            ui.label(RichText::new(format!("<- {}", b.outputs[k])).monospace());
                        });
                    }
                    continue;
                }
                for (k, v) in map.iter() {
                    ui.label(RichText::new(format!("{which}: {k} <- {v}")).monospace());
                }
            }
            // (a node of the user's gives what it declares)
            if n.uses.is_none() {
                ui.horizontal(|ui| {
                    let mut which = field(s, "body_which", maps[0].0.to_string());
                    egui::ComboBox::from_id_salt("which").selected_text(&which).show_ui(ui, |ui| {
                        for (w, _) in &maps {
                            ui.selectable_value(&mut which, w.to_string(), *w);
                        }
                    });
                    s.fields.insert("body_which".into(), which.clone());
                    let mut name = field(s, "body_name", String::new());
                    ui.add(egui::TextEdit::singleline(&mut name).desired_width(80.0).hint_text(t!("name")));
                    let mut reference = field(s, "body_ref", String::new());
                    ui.add(
                        egui::TextEdit::singleline(&mut reference).desired_width(110.0).hint_text(t!("node.port inside")),
                    );
                    s.fields.insert("body_name".into(), name.clone());
                    s.fields.insert("body_ref".into(), reference.clone());
                    if ui.button(t!("Set")).clicked() {
                        let mut inner = path.clone();
                        inner.push(n.id.clone());
                        change = Some(crate::editor::set_body_map(
                            &mut s.source,
                            r,
                            &inner,
                            &which,
                            &name,
                            reference.trim(),
                        ));
                    }
                });
            }
            let open = egui::Button::new(RichText::new(t!("Open inside ›")).color(crate::theme::on_accent()).strong())
                .fill(crate::theme::accent());
            if ui
                .add(open)
                .on_hover_text(t!("its nodes on the canvas (a double-click on it does it too); ‹ Back or Esc to come out"))
                .clicked()
            {
                s.editor.path.push(n.id.clone());
                s.selected = None;
                s.fields.clear();
            }
        });
    }
    // turned off (B on the canvas), and how long it took when it last ran
    crate::theme::card(ui, "", |ui| {
        let row = |ui: &mut Ui| {
            let mut off = n.bypass;
            if ui
                .add(crate::theme::toggle(&mut off, "Bypass"))
                .on_hover_text(t!("turned off without being taken away: it does not run, each of its outputs the first of its inputs of the same type (B on the canvas)"))
                .changed()
            {
                change = Some(crate::editor::toggle_bypass(&mut s.source, &path, std::slice::from_ref(&n.id)));
            }
            // its result frozen (a top-level node, or one of a group's body): kept next to the model, used instead
            // of running it
            if crate::trace::can_freeze(&s.source, &path) {
                let mut frozen = n.frozen;
                if ui
                    .add_enabled(s.path.is_some(), crate::theme::toggle(&mut frozen, "Freeze"))
                    .on_hover_text(t!("its result kept on disk next to the model (name.frozen) and used instead of running it, in later sessions too, whatever it reads; what only it reads does not run either. Unchecked: it runs again"))
                    .on_disabled_hover_text(t!("save the model first: a frozen result is kept next to its file"))
                    .changed()
                {
                    change = Some(s.freeze(&path, &n.id, frozen));
                }
            }
            let at = if path.is_empty() { n.id.clone() } else { format!("{}/{}", path.join("/"), n.id) };
            // a breakpoint: the run pauses before it (in a loop's body, at every step)
            let mut stops = s.gate.breaks_at(&at);
            if ui
                .add(crate::theme::toggle(&mut stops, "Breakpoint"))
                .on_hover_text(t!("the run pauses before this node (a red dot on the canvas), what ran before it shown; in a loop's body, at every step. Next node or Continue in the status bar goes on"))
                .changed()
            {
                s.gate.set_breakpoint(&at, stops);
            }
            if let Some((secs, bytes)) = s.timings.get(&at) {
                let size = match *bytes {
                    0 => String::new(),
                    b if b < 1 << 20 => format!(" · {:.1} KB", b as f64 / 1024.0),
                    b if b < 1 << 30 => format!(" · {:.1} MB", b as f64 / 1048576.0),
                    b => format!(" · {:.2} GB", b as f64 / 1073741824.0),
                };
                ui.add(egui::Label::new(RichText::new(t!("last run {secs}{size}", secs = seconds_text(*secs), size)).weak()).extend())
                    .on_hover_text(t!("how long it took when it last ran (a loop's body: every step summed), and about how much memory what it gave holds"));
            }
            // how long it will take, from the size of the image, and the tiles when they shorten it
            crate::time_estimate::line(ui, s, &n, &path);
        };
        // what does not fit on the next row (a narrow pane, a large text)
        ui.horizontal_wrapped(row);
    });
    // the record of the choice, written by whoever built the model (a person, Use my data, an agent): edited in
    // place
    crate::theme::card(ui, "", |ui| {
        let note = n.note.clone().unwrap_or_default();
        if let Some(t) = text_field(ui, s, "note", "Note", "what this node is for (shown on the canvas)", note, 2) {
            change = Some(crate::editor::set_note(&mut s.source, &path, &n.id, &t));
        }
        let why = n.why.clone().unwrap_or_default();
        if let Some(t) = text_field(ui, s, "why", "Why", "why this operator and these settings", why, 2) {
            change = Some(crate::editor::set_why(&mut s.source, &path, &n.id, &t));
        }
        let lists = [
            ("refs", "References", "papers, methods, documentation: one a line", &n.refs),
            ("assumptions", "Assumptions", "what the choice assumes: one a line", &n.assumptions),
            ("alternatives", "Alternatives", "what was set aside, and why: one a line", &n.alternatives),
        ];
        let given = lists.iter().any(|(_, _, _, l)| !l.is_empty());
        // (its title short, for a narrow pane; the three named when the pointer is over it)
        let record = egui::CollapsingHeader::new(RichText::new(t!("References")).strong())
            .id_salt(("node record", &n.id))
            .default_open(given)
            .show(ui, |ui| {
                for (key, label, hint, list) in lists {
                    if let Some(t) = text_field(ui, s, key, label, hint, list.join("\n"), 2) {
                        change = Some(crate::editor::set_list(&mut s.source, &path, &n.id, key, &t));
                    }
                }
            });
        record.header_response.on_hover_text(t!("References, assumptions, alternatives"));
        if let Some(d) = data_block(ui, s, &n, &path) {
            change = Some(d);
        }
    });
    let delete = if modern {
        ui.add_space(6.0);
        let red = ui.visuals().error_fg_color;
        egui::Button::new(RichText::new(t!("Delete node")).color(red))
            .stroke(egui::Stroke::new(1.0, red.gamma_multiply(0.5)))
    } else {
        ui.separator();
        egui::Button::new(t!("Delete node"))
    };
    if ui.add(delete).clicked() {
        change = Some(crate::editor::remove_node(&mut s.source, &path, &n.id).map(|_| s.selected = None));
    }
    match change {
        Some(Ok(())) => {
            s.fields.clear();
            s.editor.message = None;
            s.edited();
        }
        Some(Err(e)) => s.editor.message = Some(e),
        None => {}
    }
}

/// The pane of the box of something the scope reads. An input of the model: its name, its file (or value), its note,
/// and to make it a node or take it away; else what it is.
fn source_panel(ui: &mut Ui, s: &mut Session, r: &Registry, key: &str) {
    // (a copy of an input's box shows the input)
    let Some(name) = crate::editor::base_ref(key).strip_prefix('$').map(String::from) else {
        ui.label(RichText::new(crate::editor::base_ref(key)).monospace().strong());
        ui.label(crate::editor_view::source_help(key));
        return;
    };
    let Some(input) = s.source.inputs.get(&name).cloned() else {
        s.selected = None;
        return;
    };
    let mut change: Option<Result<(), String>> = None;
    let mut renamed = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("$").monospace().strong());
        let mut text = field(s, "input_name", name.clone());
        let room = (ui.available_width() - crate::theme::button_room(ui, "Rename")).clamp(40.0, 140.0);
        ui.add(egui::TextEdit::singleline(&mut text).desired_width(room));
        s.fields.insert("input_name".into(), text.clone());
        if ui.button(t!("Rename")).clicked() {
            change = Some(crate::editor::rename_input(&mut s.source, &name, text.trim()));
            renamed = Some(format!("${}", text.trim()));
        }
    });
    let kind = match &input {
        Input::Map { .. } => "an input of the model: a map (one band of a raster file)",
        Input::Stack { .. } => "an input of the model: a stack (the bands of a raster file)",
        Input::Value { .. } => "an input of the model: a value",
    };
    ui.label(RichText::new(kind).color(ui.visuals().weak_text_color()));
    ui.label(
        RichText::new(t!("what the command line (--set), Many runs and the scenarios change; drag its box to move it"))
            .small()
            .color(ui.visuals().weak_text_color()),
    );
    ui.separator();
    match &input {
        Input::Map { path, .. } | Input::Stack { path, .. } => {
            ui.label(RichText::new(t!("File")).strong());
            let mut text = field(s, "input_path", path.clone());
            let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
            s.fields.insert("input_path".into(), text.clone());
            let mut chosen = (resp.lost_focus() && text != *path).then_some(text);
            if ui.add(crate::app::accent_button("Choose...", true)).clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter(t!("Rasters"), &terraflux_ops::files::RASTER_EXTENSIONS)
                    .add_filter(t!("Every file"), &["*"])
                    .pick_file()
            {
                chosen = Some(p.to_string_lossy().into_owned());
            }
            if let Some(p) = chosen {
                let mut i = input.clone();
                if let Input::Map { path, .. } | Input::Stack { path, .. } = &mut i {
                    *path = p;
                }
                s.source.inputs.insert(name.clone(), i);
                change = Some(Ok(()));
            }
        }
        Input::Value { value, .. } => {
            ui.label(RichText::new(t!("Value")).strong());
            let init = value.to_string();
            let mut text = field(s, "input_value", init.clone());
            let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY));
            s.fields.insert("input_value".into(), text.clone());
            if resp.lost_focus() && text != init {
                s.source
                    .inputs
                    .insert(name.clone(), Input::Value { value: typed(&text), note: input.note().map(String::from) });
                change = Some(Ok(()));
            }
        }
    }
    ui.separator();
    let note = input.note().unwrap_or_default().to_string();
    if let Some(t) = text_field(ui, s, "input_note", "Note", "what this input is", note, 2) {
        let mut i = input.clone();
        i.set_note((!t.trim().is_empty()).then(|| t.trim().to_string()));
        s.source.inputs.insert(name.clone(), i);
        change = Some(Ok(()));
    }
    // what the file stands for, when Use my data read it in place of the data a template draws
    if let Some(d) = input.data() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t!("Stands for your data:")).strong());
            ui.label(d.summary());
            if ui.small_button(t!("Not data of yours")).on_hover_text(t!("take the mark off this input")).clicked() {
                let mut i = input.clone();
                if let Input::Map { data, .. } | Input::Stack { data, .. } = &mut i {
                    *data = None;
                }
                s.source.inputs.insert(name.clone(), i);
                change = Some(Ok(()));
            }
        });
    }
    ui.separator();
    ui.horizontal(|ui| {
        if !matches!(input, Input::Value { .. })
            && ui.button(t!("Make it a node")).on_hover_text(crate::editor_view::MAKE_NODE_HELP).clicked()
        {
            change = Some(crate::editor::input_to_node(&mut s.source, r, &name).map(|id| {
                renamed = Some(id);
            }));
        }
        if ui.button(t!("Delete the input")).clicked() {
            change = Some(crate::editor::remove_input(&mut s.source, &name).map(|_| s.selected = None));
        }
    });
    match change {
        Some(Ok(())) => {
            if let Some(k) = renamed {
                s.editor.chosen = [k.clone()].into();
                s.selected = Some(k);
            }
            s.fields.clear();
            s.editor.message = None;
            s.edited();
        }
        Some(Err(e)) => s.editor.message = Some(e),
        None => {}
    }
}

/// What feeds an input, in a chip: a dot of its type's colour, its name (cut to the room left).
fn ref_chip(ui: &mut Ui, text: &str, colour: egui::Color32) -> egui::Response {
    // (5 of margin each side, the dot and its gap)
    let around = 19.0;
    let room = (ui.available_width() - around).max(12.0);
    let galley = egui::WidgetText::from(RichText::new(text).monospace()).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        room,
        egui::TextStyle::Monospace,
    );
    let size = egui::vec2(galley.size().x + around, galley.size().y + 4.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, crate::theme::well());
    painter.circle_filled(egui::pos2(rect.left() + 8.0, rect.center().y), 3.0, colour);
    let at = egui::pos2(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(at, galley, ui.visuals().text_color());
    resp
}

/// A field's text as typed so far (`init` until it is typed in).
fn field(s: &mut Session, key: &str, init: String) -> String {
    s.fields.entry(key.to_string()).or_insert(init).clone()
}

/// What a node stands for when it takes the place of a data of the user's: a line saying it, with the classes it
/// expects, and under a header what is edited (what it is, its kind, the classes a line each `1 = forest`). A node
/// that is none offers to be marked as one. The change made, if any.
fn data_block(ui: &mut Ui, s: &mut Session, n: &Node, path: &[String]) -> Option<Result<(), String>> {
    let mut out = None;
    let Some(d) = &n.data else {
        let mark = ui.small_button(t!("Mark as data of yours...")).on_hover_text(
            t!("this node stands for a map or a stack of yours (the model draws it, your file takes its place): say what it is, so that Use my data and the assistants know what to put here"),
        );
        if mark.clicked() {
            let first = Data::new("a map of yours", DataKind::Values);
            out = Some(crate::editor::set_data(&mut s.source, path, &n.id, Some(first)));
        }
        return out;
    };
    ui.add_space(4.0);
    let weak = ui.visuals().weak_text_color();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t!("Stands for your data:")).strong());
        ui.label(&d.what);
        if ui.small_button(t!("Not data of yours")).on_hover_text(t!("take the mark off this node")).clicked() {
            out = Some(crate::editor::set_data(&mut s.source, path, &n.id, None));
        }
    });
    let mut line = d.kind.name().to_string();
    if !d.classes.is_empty() {
        line = format!("{line} \u{b7} {}", d.classes_line());
    } else if d.kind == DataKind::Classes {
        line = format!("{line} \u{b7} any classes");
    }
    if let Some(e) = &d.expect {
        line = format!("{line} \u{b7} {e}");
    }
    ui.label(RichText::new(line).small().color(weak));
    let mut new = d.clone();
    let mut set = None;
    egui::CollapsingHeader::new(RichText::new(t!("Your data")).strong()).id_salt(("node data", &n.id)).show(ui, |ui| {
        if let Some(t) =
            text_field(ui, s, "data what", "What it is", "a land use map, the first date", d.what.clone(), 1)
        {
            new.what = t.trim().to_string();
            set = Some(Ok(()));
        }
        ui.label(RichText::new(t!("Kind")).strong());
        let mut kind = d.kind;
        egui::ComboBox::from_id_salt(("data kind", &n.id)).selected_text(kind.name()).show_ui(ui, |ui| {
            for k in DataKind::ALL {
                ui.selectable_value(&mut kind, k, k.name());
            }
        });
        if kind != d.kind {
            new.kind = kind;
            if !matches!(kind, DataKind::Classes | DataKind::Mask) {
                new.classes.clear();
            }
            set = Some(Ok(()));
        }
        if matches!(d.kind, DataKind::Classes | DataKind::Mask) {
            let lines = d.classes_lines();
            if let Some(t) =
                text_field(ui, s, "data classes", "Classes", "the codes it expects, a line each: 1 = forest", lines, 3)
            {
                set = Some(Data::parse_classes(&t).map(|c| new.classes = c));
            }
        }
        if d.kind == DataKind::Values {
            let hint = "what the values should be: 1 or more, metres";
            if let Some(t) = text_field(ui, s, "data expect", "Expected", hint, d.expect.clone().unwrap_or_default(), 1)
            {
                new.expect = Some(t.trim().to_string()).filter(|t| !t.is_empty());
                set = Some(Ok(()));
            }
        }
    });
    match set {
        Some(Ok(())) => out = Some(crate::editor::set_data(&mut s.source, path, &n.id, Some(new))),
        Some(Err(e)) => out = Some(Err(e)),
        None => {}
    }
    out
}

/// A text of a few lines under its label, kept as it is typed: the text when it is left changed.
fn text_field(
    ui: &mut Ui,
    s: &mut Session,
    key: &str,
    label: &str,
    hint: &str,
    init: String,
    rows: usize,
) -> Option<String> {
    ui.label(RichText::new(label).strong());
    let mut text = field(s, key, init.clone());
    let resp =
        ui.add(egui::TextEdit::multiline(&mut text).desired_rows(rows).desired_width(f32::INFINITY).hint_text(hint));
    s.fields.insert(key.into(), text.clone());
    (resp.lost_focus() && text != init).then_some(text)
}

/// The model's record: its name, description, the request it answers, the summary of the conversation that led
/// to it, its author.
fn model_record(ui: &mut Ui, s: &mut Session) {
    ui.add_space(8.0);
    crate::theme::section(ui, t!("The model"));
    let m = &s.source;
    let fields = [
        ("name", "Name", "the model's name", m.name.clone(), 1),
        ("description", "Description", "what the model does", m.description.clone(), 3),
        ("request", "Request", "the request it answers, in the words of whoever asked", m.request.clone(), 2),
        ("summary", "Summary", "the conversation that led to it, in short", m.summary.clone(), 3),
        ("author", "Author", "a person, an agent, or both", m.author.clone(), 1),
    ];
    let mut changed = None;
    for (key, label, hint, value, rows) in fields {
        if let Some(t) = text_field(ui, s, &format!("model {key}"), label, hint, value.unwrap_or_default(), rows) {
            changed = Some((key, t));
        }
    }
    if let Some((key, t)) = changed {
        crate::tools::model_info(&mut s.source, &serde_json::json!({ key: t }));
        s.fields.clear();
        s.edited();
    }
}

/// A time as people read it: milliseconds, seconds, minutes.
fn seconds_text(s: f64) -> String {
    if s < 1.0 {
        format!("{:.0} ms", s * 1000.0)
    } else if s < 120.0 {
        format!("{s:.1} s")
    } else {
        format!("{:.1} min", s / 60.0)
    }
}

/// What a setting can read instead of a value of its own: the model's inputs of values, the loops' steps and
/// carried values and the groups' inputs around it, and the numbers, true or false and texts the other nodes of
/// its scope give.
fn readable(s: &Session, r: &Registry, n: &Node, path: &[String]) -> Vec<String> {
    use terraflux_graph::{Input, Type};
    let mut out: Vec<String> = crate::editor::sources(&s.source, r, path)
        .into_iter()
        .filter(|(x, _)| match x.strip_prefix('$') {
            Some(name) => matches!(s.source.inputs.get(name), Some(Input::Value { .. })),
            None => true,
        })
        .map(|(x, _)| x)
        .collect();
    for m in s.source.scope(path).into_iter().flatten().filter(|m| m.id != n.id) {
        for (port, t) in crate::editor::output_ports(m, r) {
            if matches!(t, Type::Number | Type::Integer | Type::Bool | Type::Text) {
                out.push(format!("{}.{port}", m.id));
            }
        }
    }
    out
}

/// A setting's name at the left of its row, as wide as `width` (cut to it): a dot before it when the model gives
/// it, what it is on hover, a right-click to take it back to its default or to read a value of the model
/// (`readable`) instead.
#[allow(clippy::too_many_arguments)]
fn name_cell(
    ui: &mut Ui,
    s: &mut Session,
    n: &Node,
    path: &[String],
    name: &str,
    doc: &str,
    width: f32,
    readable: &[String],
    vary: Option<&str>,
) -> Option<Result<(), String>> {
    let given = n.params.contains_key(name);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::click());
    // (named for screen readers, as a label is)
    let words = label_of(name);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &words));
    let mut x = rect.left();
    if given {
        ui.painter().circle_filled(egui::pos2(x + 3.0, rect.center().y), 3.0, crate::theme::accent());
        x += 10.0;
    }
    let colour = ui.visuals().text_color();
    let mut job =
        egui::text::LayoutJob::simple_singleline(words.clone(), egui::TextStyle::Body.resolve(ui.style()), colour);
    job.wrap = egui::text::TextWrapping {
        max_width: (rect.right() - x - 4.0).max(8.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, colour);
    let mut hover = if doc.is_empty() { name.to_string() } else { format!("{name}: {doc}") };
    hover.push_str(if given {
        "\n\nGiven in the model (right-click: back to the default, or read a value of the model)"
    } else {
        "\n\nRight-click: read a value of the model instead (an input, a loop's step, a node's number)"
    });
    if vary.is_some() {
        hover.push_str("\nA number too: right-click to vary it in a sensitivity analysis");
    }
    let mut out = None;
    resp.on_hover_text(hover).context_menu(|ui| {
        if ui.add_enabled(given, egui::Button::new(t!("Back to the default"))).clicked() {
            out = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, ""));
            ui.close();
        }
        ui.add_enabled_ui(!readable.is_empty(), |ui| {
            ui.menu_button(t!("Read a value"), |ui| {
                for x in readable {
                    if ui.button(RichText::new(x).monospace()).clicked() {
                        let text = if x.starts_with(['$', '@']) {
                            x.clone()
                        } else {
                            serde_json::json!({ "from": x }).to_string()
                        };
                        out = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, &text));
                        ui.close();
                    }
                }
            });
        });
        // a number: a factor of a sensitivity analysis (what a setting reads, if it reads an input)
        if let Some(key) = vary {
            let label = if key.starts_with('$') {
                format!("Vary {key} in a sensitivity analysis")
            } else {
                "Vary in a sensitivity analysis".to_string()
            };
            if ui.button(label).clicked() {
                s.ask_vary.push((key.to_string(), None));
                ui.close();
            }
        }
    });
    out
}

/// The key of a numeric setting that a sensitivity analysis may vary: the setting's own (`node.setting`, with the
/// containers' path) or, when it reads an input of the model that is a number, that input's (`$name`).
fn vary_key(
    s: &Session,
    n: &Node,
    path: &[String],
    name: &str,
    spec: Option<&terraflux_graph::PortSpec>,
) -> Option<String> {
    use terraflux_graph::{Input, Type};
    if let Some(r) = n.params.get(name).and_then(terraflux_graph::setting_ref) {
        let input = r.strip_prefix('$')?;
        return match s.source.inputs.get(input) {
            Some(Input::Value { value, .. }) if value.is_number() => Some(format!("${input}")),
            _ => None,
        };
    }
    let numeric = n.params.get(name).map_or_else(
        || spec.is_some_and(|p| matches!(p.ty, Type::Number | Type::Integer)),
        serde_json::Value::is_number,
    );
    numeric.then(|| match path.is_empty() {
        true => format!("{}.{name}", n.id),
        false => format!("{}/{}.{name}", path.join("/"), n.id),
    })
}

/// A setting of a node of the user's (an input of a value, not fed by another node), a row: its name at the left,
/// its value at the right (a box to tick for a yes or no), its own value when it is emptied. What it changed.
#[allow(clippy::too_many_arguments)]
fn user_setting(
    ui: &mut Ui,
    s: &mut Session,
    r: &Registry,
    n: &Node,
    path: &[String],
    port: &str,
    ty: terraflux_graph::Type,
    required: bool,
    label_w: f32,
) -> Option<Result<(), String>> {
    let declared = n.uses.as_ref().and_then(|u| u.inputs.get(port));
    let default = declared.and_then(|i| i.default.clone());
    let mut change = None;
    ui.horizontal(|ui| {
        let name = if required { format!("{port} *") } else { port.to_string() };
        let mut hover = format!("{port}: {}", ty.name());
        if let Some(d) = declared.and_then(|i| i.doc.as_ref()) {
            hover.push_str(&format!("\n{d}"));
        }
        if let Some(d) = &default {
            hover.push_str(&format!("\nits own value: {d}"));
        }
        ui.allocate_ui_with_layout(egui::vec2(label_w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(label_w);
            ui.add(egui::Label::new(name).truncate()).on_hover_text(hover);
        });
        let now = match n.inputs.get(port) {
            Some(Source::Literal(v)) => Some(v.clone()),
            _ => None,
        };
        if ty == terraflux_graph::Type::Bool {
            let mut on = now.as_ref().or(default.as_ref()).and_then(|v| v.as_bool()).unwrap_or(false);
            if ui.checkbox(&mut on, "").changed() {
                change = Some(crate::editor::set_literal(&mut s.source, r, path, &n.id, port, &on.to_string()));
            }
            return;
        }
        let shown = |v: &serde_json::Value| v.as_str().map_or_else(|| v.to_string(), String::from);
        let init = now.as_ref().map(shown).unwrap_or_default();
        let key = format!("in.{port}");
        let mut text = field(s, &key, init.clone());
        let hint = default.as_ref().map_or("needed".to_string(), shown);
        let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()).hint_text(hint));
        s.fields.insert(key, text.clone());
        if resp.lost_focus() && text != init {
            // (emptied: its own value again)
            let value = match (&default, text.trim().is_empty()) {
                (Some(d), true) => shown(d),
                _ => text.clone(),
            };
            // (a text a text, though it reads as a number)
            let value = if ty == terraflux_graph::Type::Text && !value.trim().is_empty() {
                serde_json::Value::String(value.trim().to_string()).to_string()
            } else {
                value
            };
            change = Some(crate::editor::set_literal(&mut s.source, r, path, &n.id, port, &value));
        }
    });
    change
}

/// A `raster.calc`'s script: its name, and at the right, in orange, Expand (the Calculator, the full editor, in a
/// pane of its own); under them the script in an editor of code, the pane's width
/// ([`crate::calc_view::script_field`]). What it changed, when it is left.
#[allow(clippy::too_many_arguments)]
fn script(
    ui: &mut Ui,
    s: &mut Session,
    n: &Node,
    path: &[String],
    name: &str,
    doc: &str,
    label_w: f32,
    readable: &[String],
) -> Option<Result<(), String>> {
    let mut change = None;
    ui.horizontal(|ui| {
        if let Some(c) = name_cell(ui, s, n, path, name, doc, label_w, readable, None) {
            change = Some(c);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let expand = egui::Button::new(RichText::new(t!("↗ Expand")).strong().color(crate::theme::on_orange()))
                .fill(crate::theme::orange());
            if ui
                .add(expand)
                .on_hover_text(
                    t!("the full editor, in a pane of its own: the names completed as they are typed, each output \
                     shown at once, the lines numbered, a console"),
                )
                .clicked()
            {
                s.ask_calculator = true;
            }
        });
    });
    let init = match n.params.get(name) {
        Some(serde_json::Value::String(t)) => t.clone(),
        Some(v) => v.to_string(),
        None => String::new(),
    };
    let key = format!("param.{name}");
    let mut text = field(s, &key, init.clone());
    // (the panel beside the node's box has its own, as the pane's tab may show the same node)
    let id = egui::Id::new(("node script", path, &n.id));
    let id = if ui.layer_id().order == egui::Order::Middle { id.with("panel") } else { id };
    let resp = crate::calc_view::script_field(ui, s, path, id, &mut text, n);
    s.fields.insert(key, text.clone());
    if resp.lost_focus() && text != init {
        change = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, &text));
    }
    change
}

/// How long the panel keeps scrolling to the setting it was opened from (its header may be unfolding), and how
/// long that setting stays marked (seconds).
const SCROLL_FOR: f64 = 0.3;
const FLASH_FOR: f64 = 1.6;

/// A setting's row as [`setting`] draws it; the one the panel was opened from is scrolled into view (centred, in
/// the first frames after it opens: its place may still move) and marked with an outline that fades. The others
/// cost one comparison.
#[allow(clippy::too_many_arguments)]
fn setting_marked(
    ui: &mut Ui,
    s: &mut Session,
    n: &Node,
    path: &[String],
    name: &str,
    doc: &str,
    spec: Option<&terraflux_graph::PortSpec>,
    label_w: f32,
    readable: &[String],
) -> Option<Result<(), String>> {
    let wanted = s.editor.panel_focus.as_deref() == Some(name);
    let marked = s.editor.panel_flash.as_ref().is_some_and(|(f, _)| f == name);
    if !wanted && !marked {
        return setting(ui, s, n, path, name, doc, spec, label_w, readable);
    }
    let out = ui.scope(|ui| setting(ui, s, n, path, name, doc, spec, label_w, readable));
    let now = ui.input(|i| i.time);
    // (the first, sizing frame of a window is not its real layout)
    if wanted && !ui.is_sizing_pass() {
        s.editor.panel_focus = None;
        s.editor.panel_flash = Some((name.to_string(), now));
    }
    if let Some((_, t0)) = s.editor.panel_flash.as_ref().filter(|(f, _)| f == name) {
        let age = now - t0;
        if age < SCROLL_FOR {
            ui.scroll_to_rect(out.response.rect, Some(egui::Align::Center));
        }
        if age < FLASH_FOR {
            let fade = (1.0 - age / FLASH_FOR) as f32;
            ui.painter().rect_stroke(
                out.response.rect.expand(2.0),
                3.0,
                egui::Stroke::new(1.5, crate::theme::accent().gamma_multiply(fade)),
                egui::StrokeKind::Outside,
            );
            ui.ctx().request_repaint();
        } else {
            s.editor.panel_flash = None;
        }
    }
    out.inner
}

/// A setting, a row: its name at the left ([`name_cell`]), at the right what edits its value: a list to choose
/// from, the metrics of landscape metrics, a text (a file's path chosen in a dialog too); a list or a table of
/// values (item by item) and a reclassification's table of rules under their names, the pane's width. What it
/// changed, if anything.
#[allow(clippy::too_many_arguments)]
fn setting(
    ui: &mut Ui,
    s: &mut Session,
    n: &Node,
    path: &[String],
    name: &str,
    doc: &str,
    spec: Option<&terraflux_graph::PortSpec>,
    label_w: f32,
    readable: &[String],
) -> Option<Result<(), String>> {
    let vary = vary_key(s, n, path, name, spec);
    // a setting that reads a value of the model: what it reads, and a button for a value of its own instead
    if let Some(r) = n.params.get(name).and_then(terraflux_graph::setting_ref).map(String::from) {
        let mut change = None;
        ui.horizontal_top(|ui| {
            if let Some(c) = name_cell(ui, s, n, path, name, doc, label_w, readable, vary.as_deref()) {
                change = Some(c);
            }
            ui.label(RichText::new(format!("← {r}")).monospace().color(crate::theme::accent()))
                .on_hover_text(t!("the value of {r}, read when the model runs", r));
            if ui.small_button("x").on_hover_text(t!("a value of its own instead (the default)")).clicked() {
                change = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, ""));
            }
        });
        return change;
    }
    // a script of map algebra: an editor under its name, the full one (the Calculator) a click away
    if n.op == "raster.calc" && name == "expression" {
        return script(ui, s, n, path, name, doc, label_w, readable);
    }
    // a reclassification's rules: a table of them, from the values of the map it reads
    if n.op == "raster.reclassify" && name == "rules" {
        ui.label(label_of(name)).on_hover_text(doc);
        return crate::builder::reclassify_rules(ui, s, n, path);
    }
    let init = n
        .params
        .get(name)
        .map(|v| match v {
            serde_json::Value::String(t) => t.clone(),
            v => v.to_string(),
        })
        .unwrap_or_default();
    // a list or a table of plain values, item by item (or as text, when asked), under its name
    let raw_key = format!("raw.{name}");
    let raw = s.fields.get(&raw_key).is_some_and(|v| v == "1");
    let list = n.params.get(name).filter(|v| editable(v)).cloned();
    let mut change = None;
    ui.horizontal_top(|ui| {
        if let Some(c) = name_cell(ui, s, n, path, name, doc, label_w, readable, vary.as_deref()) {
            change = Some(c);
        }
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            let c = value_cell(ui, s, n, path, name, doc, spec, &init, list.is_some(), raw);
            if c.is_some() {
                change = c;
            }
        });
    });
    if let (Some(v), false) = (&list, raw)
        && let Some(text) = values(ui, s, "", name, v)
    {
        change = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, &text));
    }
    change
}

/// What edits a setting's value, at the right of its row. A list edited item by item (under the row): a button
/// to edit it as text instead.
#[allow(clippy::too_many_arguments)]
fn value_cell(
    ui: &mut Ui,
    s: &mut Session,
    n: &Node,
    path: &[String],
    name: &str,
    doc: &str,
    spec: Option<&terraflux_graph::PortSpec>,
    init: &str,
    list: bool,
    raw: bool,
) -> Option<Result<(), String>> {
    // the metrics of the landscape metrics: all, by type, or one by one
    if ["metrics", "landscape_metrics", "class_metrics"].contains(&name) && n.op.starts_with("metrics.") {
        return crate::builder::metrics_param(ui, s, n, path, name);
    }
    // a few values to choose from (a yes or no among them)
    if let Some(spec) = spec.filter(|p| p.ty == terraflux_graph::Type::Bool || !p.choices.is_empty()) {
        return crate::builder::choice_param(ui, s, n, path, spec, init);
    }
    if list {
        let toggle = ui
            .add(egui::Button::new(RichText::new("{ }").monospace().size(10.0)).small().selected(raw))
            .on_hover_text(if raw { "item by item" } else { "as text (JSON)" });
        if toggle.clicked() {
            s.fields.insert(format!("raw.{name}"), if raw { "0" } else { "1" }.into());
        }
        if !raw {
            return None;
        }
    }
    let mut change = None;
    let key = format!("param.{name}");
    let mut text = field(s, &key, init.to_string());
    // (a long value on as many lines as it needs; a short one, or none, on one)
    let edit = if text.len() > 40 || text.contains('\n') {
        egui::TextEdit::multiline(&mut text).desired_rows(1)
    } else {
        egui::TextEdit::singleline(&mut text)
    };
    let resp = ui.add(edit.desired_width(ui.available_width()).hint_text(default_of(doc)));
    s.fields.insert(key, text.clone());
    if resp.lost_focus() && text != init {
        change = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, &text));
    }
    // a file: chosen in a dialog (its buttons in the accent: what the node needs first)
    if name == "path"
        && terraflux_graph::FILE_OPS.contains(&n.op.as_str())
        && ui.add(crate::app::accent_button("Choose...", true)).clicked()
        && let Some(p) = choose_path(s, &n.op)
    {
        change = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, &p));
    }
    // a folder: every raster in it, as one stack; SWAT+'s TxtInOut
    if name == "path"
        && (n.op == "raster.read" || n.op == "swat.run" || n.op == "swat.load")
        && ui
            .add(crate::app::accent_button("A folder...", true))
            .on_hover_text(if n.op.starts_with("swat.") {
                "a TxtInOut folder (with file.cio)"
            } else {
                "every raster of a folder, as one stack"
            })
            .clicked()
        && let Some(p) = choose_folder(s)
    {
        change = Some(crate::editor::set_param(&mut s.source, path, &n.id, name, &p));
    }
    change
}

/// Whether the `path` of the operator `op` is a file it writes (a save dialog picks it), not one it reads.
pub fn writes_path(op: &str) -> bool {
    ["raster.write", "landscape.mspa_tiled", "vector.write", "table.write"].contains(&op)
}

/// Whether the `path` of the operator `op` may be a folder (every raster in it, a SWAT+ TxtInOut).
pub fn folder_path(op: &str) -> bool {
    matches!(op, "raster.read" | "swat.run" | "swat.load")
}

/// The dialog that picks the `path` of a node of the operator `op` (filters by operator; a save dialog for the
/// writers, an open dialog for the others): the path chosen. The session may hold an answer to give in its place
/// (tests: a dialog cannot open there).
pub fn choose_path(s: &mut Session, op: &str) -> Option<String> {
    if let Some(p) = s.path_answer.take() {
        return Some(p);
    }
    let dialog = match op {
        terraflux_graph::PLUGIN => rfd::FileDialog::new().add_filter(t!("WebAssembly"), &["wasm", "wat"]),
        "vector.read" | "vector.write" => rfd::FileDialog::new()
            .add_filter(t!("Vectors"), &crate::builder::VECTOR_EXTENSIONS)
            .add_filter(t!("Every file"), &["*"]),
        "table.read" | "table.write" => rfd::FileDialog::new()
            .add_filter(t!("Tables"), &["csv", "tsv", "txt", "json"])
            .add_filter(t!("Every file"), &["*"]),
        "swat.run" | "swat.load" => rfd::FileDialog::new().add_filter(t!("A zipped TxtInOut folder"), &["zip"]),
        "move.read_tracks" => rfd::FileDialog::new()
            .add_filter(t!("Movebank files"), &["csv", "gz", "zip"])
            .add_filter(t!("Every file"), &["*"]),
        _ => rfd::FileDialog::new()
            .add_filter(t!("Rasters"), &terraflux_ops::files::RASTER_EXTENSIONS)
            .add_filter(t!("Every file"), &["*"]),
    };
    let picked = if writes_path(op) { dialog.save_file() } else { dialog.pick_file() };
    picked.map(|p| p.to_string_lossy().into_owned())
}

/// The dialog that picks a folder for the `path` of a node (see [`choose_path`] for the answer a test gives).
pub fn choose_folder(s: &mut Session) -> Option<String> {
    if let Some(p) = s.path_answer.take() {
        return Some(p);
    }
    rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned())
}

/// The items of a value edited item by item: a list of numbers or texts, or a table of them by name (an object
/// of plain values, or of values that are tables in turn, edited below it: `{"classes": [...], "rows": [[...]]}`);
/// none for others (lists of tables are [`grid`]'s; values too deep: edited as text).
pub fn items(v: &serde_json::Value) -> Option<Vec<(Option<String>, serde_json::Value)>> {
    items_at(v, 0)
}

/// How deep tables go inside tables, edited in place (deeper: the setting as text).
const NESTED_DEPTH: usize = 4;

fn items_at(v: &serde_json::Value, depth: usize) -> Option<Vec<(Option<String>, serde_json::Value)>> {
    let plain = |v: &serde_json::Value| v.is_number() || v.is_string();
    match v {
        serde_json::Value::Array(a) if !a.is_empty() && a.iter().all(plain) => {
            Some(a.iter().map(|v| (None, v.clone())).collect())
        }
        // (records by name are a table of several columns)
        serde_json::Value::Object(o)
            if !o.is_empty()
                && (o.values().all(plain)
                    || grid_at(v, depth).is_none() && o.values().all(|x| plain(x) || nested_ok(x, depth))) =>
        {
            Some(o.iter().map(|(k, v)| (Some(k.clone()), v.clone())).collect())
        }
        _ => None,
    }
}

/// Whether a value inside a table is a table edited in place (below it).
fn nested_ok(v: &serde_json::Value, depth: usize) -> bool {
    depth < NESTED_DEPTH && (v.is_array() || v.is_object()) && editable_at(v, depth + 1)
}

/// What a table inside a table is, in a few signs: `[3]` a list, `2×3` rows and columns, `{2}` named values.
fn summary(v: &serde_json::Value) -> String {
    match (v, grid(v)) {
        (_, Some(g)) => format!("{}×{}", g.rows.len(), g.columns.len()),
        (serde_json::Value::Array(a), None) => format!("[{}]", a.len()),
        (serde_json::Value::Object(o), None) => format!("{{{}}}", o.len()),
        _ => String::new(),
    }
}

/// The button of a table inside a table, opening it below or closing it (kept in the session's fields); whether it
/// is open.
fn nested_button(ui: &mut Ui, s: &mut Session, key: &str, v: &serde_json::Value) -> bool {
    let open = s.fields.get(key).is_some_and(|t| t == "1");
    let label = format!("{} {}", if open { "▾" } else { "▸" }, summary(v));
    if ui.small_button(label).on_hover_text(t!("a table inside: edited below")).clicked() {
        s.fields.insert(key.to_string(), if open { String::new() } else { "1".into() });
    }
    open
}

/// The tables inside a table that are open, each below it under the name of its row and column: the cell changed
/// and its new value (none: taken away, nothing left in it).
#[allow(clippy::type_complexity)]
fn nested_editors(
    ui: &mut Ui,
    s: &mut Session,
    at: &str,
    name: &str,
    open: &[(usize, usize, String, serde_json::Value)],
) -> Option<(usize, usize, Option<serde_json::Value>)> {
    let mut out = None;
    for (i, j, label, v) in open {
        ui.label(RichText::new(label).small().color(ui.visuals().weak_text_color()));
        ui.indent((at, name, *i, *j), |ui| {
            if let Some(t) = values(ui, s, &format!("{at}{name}.{i}.{j}."), label, v) {
                out = Some((*i, *j, if t.is_empty() { None } else { serde_json::from_str(&t).ok() }));
            }
        });
    }
    out
}

/// A value typed in an item: a number when it reads as one (an integer kept an integer), else a text.
fn typed(text: &str) -> serde_json::Value {
    match serde_json::from_str::<serde_json::Value>(text.trim()) {
        Ok(v @ serde_json::Value::Number(_)) => v,
        _ => serde_json::Value::String(text.to_string()),
    }
}

/// A list or a table of values, a row per item: its number or name, its value, a button that takes it away; and a
/// row to add one (a list's: a copy of its last). The setting's new text when it changed (empty: none left, the
/// default). `at` tells its fields apart from those of another node's (the document shows many).
pub fn values(ui: &mut Ui, s: &mut Session, at: &str, name: &str, v: &serde_json::Value) -> Option<String> {
    let Some(rows) = items(v) else {
        return grid(v).and_then(|g| grid_ui(ui, s, at, name, &g));
    };
    let table = rows.first().is_some_and(|(k, _)| k.is_some());
    let mut next: Option<Vec<(Option<String>, serde_json::Value)>> = None;
    let text_of = |v: &serde_json::Value| match v {
        serde_json::Value::String(t) => t.clone(),
        v => v.to_string(),
    };
    let mut open = Vec::new();
    egui::Grid::new(("values", at, name)).num_columns(3).spacing([6.0, 3.0]).show(ui, |ui| {
        for (k, (key, value)) in rows.iter().enumerate() {
            let label = key.clone().unwrap_or_else(|| format!("{}", k + 1));
            ui.label(RichText::new(&label).monospace().color(ui.visuals().weak_text_color()));
            // a table inside: a button, the table below
            if value.is_array() || value.is_object() {
                if nested_button(ui, s, &format!("{at}open.{name}.{k}"), value) {
                    open.push((k, 0, label, value.clone()));
                }
                if ui.small_button("x").on_hover_text(t!("take it away")).clicked() {
                    let mut r = rows.clone();
                    r.remove(k);
                    next = Some(r);
                }
                ui.end_row();
                continue;
            }
            let init = text_of(value);
            let f = format!("{at}item.{name}.{k}");
            let mut text = field(s, &f, init.clone());
            let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width().min(140.0)));
            s.fields.insert(f, text.clone());
            if resp.lost_focus() && text != init {
                let mut r = rows.clone();
                r[k].1 = typed(&text);
                next = Some(r);
            }
            if ui.small_button("x").on_hover_text(t!("take it away")).clicked() {
                let mut r = rows.clone();
                r.remove(k);
                next = Some(r);
            }
            ui.end_row();
        }
    });
    if let Some((k, _, v)) = nested_editors(ui, s, at, name, &open) {
        let mut r = rows.clone();
        match v {
            Some(v) => r[k].1 = v,
            None => {
                r.remove(k);
            }
        }
        next = Some(r);
    }
    ui.horizontal(|ui| {
        if table {
            let mut key = field(s, &format!("{at}newkey.{name}"), String::new());
            ui.add(egui::TextEdit::singleline(&mut key).desired_width(80.0).hint_text(t!("name")));
            s.fields.insert(format!("{at}newkey.{name}"), key.clone());
            let mut value = field(s, &format!("{at}newvalue.{name}"), String::new());
            ui.add(egui::TextEdit::singleline(&mut value).desired_width(80.0).hint_text(t!("value")));
            s.fields.insert(format!("{at}newvalue.{name}"), value.clone());
            if ui.button(t!("Add")).clicked() && !key.trim().is_empty() {
                let mut r = rows.clone();
                r.retain(|(k, _)| k.as_deref() != Some(key.trim()));
                r.push((Some(key.trim().to_string()), typed(&value)));
                next = Some(r);
            }
        } else if ui.small_button(t!("+ add")).on_hover_text(t!("one more, as the last")).clicked() {
            let mut r = rows.clone();
            r.push(rows.last().cloned().unwrap_or((None, serde_json::Value::from(0))));
            next = Some(r);
        }
    });
    let r = next?;
    let value = if table {
        serde_json::Value::Object(r.into_iter().filter_map(|(k, v)| Some((k?, v))).collect())
    } else {
        serde_json::Value::Array(r.into_iter().map(|(_, v)| v).collect())
    };
    // (none left: the setting's default)
    Some(match &value {
        serde_json::Value::Array(a) if a.is_empty() => String::new(),
        serde_json::Value::Object(o) if o.is_empty() => String::new(),
        v => v.to_string(),
    })
}

/// Whether a value is edited in place, item by item or cell by cell: a list or a table of plain values
/// ([`items`]), or a table of several columns ([`grid`]).
pub fn editable(v: &serde_json::Value) -> bool {
    editable_at(v, 0)
}

fn editable_at(v: &serde_json::Value, depth: usize) -> bool {
    items_at(v, depth).is_some() || grid_at(v, depth).is_some()
}

/// How a table of several columns is written in the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridKind {
    /// A list of rows, each a list of values: `[[1, 2], [3, 4]]` (a matrix, `[[value, new value], ...]`).
    Rows,
    /// A list of records, the columns their names: `[{"class": 1, "carbon": 50}, ...]`.
    Records,
    /// Records by name, the rows' names first: `{"forest": {"carbon": 50}, ...}`.
    Named,
}

/// A table of several columns edited cell by cell: its kind, its columns, its rows (a name each, for
/// [`GridKind::Named`]) and their cells (none: not given).
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub kind: GridKind,
    pub columns: Vec<String>,
    pub rows: Vec<(Option<String>, Vec<Option<serde_json::Value>>)>,
}

/// A value of a cell: a number, a text, a yes or no.
fn cell_plain(v: &serde_json::Value) -> bool {
    v.is_number() || v.is_string() || v.is_boolean() || v.is_null()
}

/// The columns of records, in the order they first come (a record's keys in the model's order).
fn columns_of<'a>(records: impl Iterator<Item = &'a serde_json::Map<String, serde_json::Value>>) -> Vec<String> {
    let mut columns: Vec<String> = Vec::new();
    for r in records {
        for k in r.keys() {
            if !columns.contains(k) {
                columns.push(k.clone());
            }
        }
    }
    columns
}

/// The table of several columns a value is, if it is one: rows of plain values of one length (two or more), records
/// of plain values, or records by name; none for the others (a list of plain values is [`items`]'s).
pub fn grid(v: &serde_json::Value) -> Option<Grid> {
    grid_at(v, 0)
}

/// As [`grid`], `depth` levels deep: its cells (two levels below) plain values or tables in turn ([`nested_ok`]).
fn grid_at(v: &serde_json::Value, depth: usize) -> Option<Grid> {
    use serde_json::Value as J;
    let cell = |c: &J| cell_plain(c) || nested_ok(c, depth + 1);
    let record = |r: &J| matches!(r, J::Object(o) if !o.is_empty() && o.values().all(cell));
    match v {
        J::Array(a) if !a.is_empty() && a.iter().all(|r| matches!(r, J::Array(c) if c.iter().all(cell))) => {
            let rows: Vec<&Vec<J>> = a.iter().filter_map(J::as_array).collect();
            let n = rows[0].len();
            if n < 2 || rows.iter().any(|r| r.len() != n) {
                return None;
            }
            let columns = (1..=n).map(|k| k.to_string()).collect();
            let rows = rows.iter().map(|r| (None, r.iter().cloned().map(Some).collect())).collect();
            Some(Grid { kind: GridKind::Rows, columns, rows })
        }
        J::Array(a) if !a.is_empty() && a.iter().all(record) => {
            let columns = columns_of(a.iter().filter_map(J::as_object));
            let rows = a
                .iter()
                .filter_map(J::as_object)
                .map(|o| (None, columns.iter().map(|c| o.get(c).cloned()).collect()))
                .collect();
            Some(Grid { kind: GridKind::Records, columns, rows })
        }
        J::Object(o) if !o.is_empty() && o.values().all(record) => {
            let columns = columns_of(o.values().filter_map(J::as_object));
            let rows = o
                .iter()
                .filter_map(|(k, r)| Some((Some(k.clone()), r.as_object()?)))
                .map(|(k, r)| (k, columns.iter().map(|c| r.get(c).cloned()).collect()))
                .collect();
            Some(Grid { kind: GridKind::Named, columns, rows })
        }
        _ => None,
    }
}

impl Grid {
    /// The table as the model writes it (a cell not given left out of its record; in a list of rows, no value).
    pub fn value(&self) -> serde_json::Value {
        use serde_json::Value as J;
        let record = |cells: &[Option<J>]| -> serde_json::Map<String, J> {
            self.columns.iter().zip(cells).filter_map(|(c, v)| Some((c.clone(), v.clone()?))).collect()
        };
        match self.kind {
            GridKind::Rows => J::Array(
                self.rows
                    .iter()
                    .map(|(_, c)| J::Array(c.iter().map(|v| v.clone().unwrap_or(J::Null)).collect()))
                    .collect(),
            ),
            GridKind::Records => J::Array(self.rows.iter().map(|(_, c)| J::Object(record(c))).collect()),
            GridKind::Named => {
                J::Object(self.rows.iter().filter_map(|(k, c)| Some((k.clone()?, J::Object(record(c))))).collect())
            }
        }
    }
}

/// A cell typed: empty is none given, else as [`typed`] reads it, true and false too.
fn typed_cell(text: &str) -> Option<serde_json::Value> {
    match text.trim() {
        "" => None,
        "true" => Some(serde_json::Value::Bool(true)),
        "false" => Some(serde_json::Value::Bool(false)),
        t => Some(typed(t)),
    }
}

/// A table of several columns edited cell by cell: a header of its columns, a row each (its name first, for records
/// by name) with a button that takes it away; rows added (a copy of the last) and columns added (by name, for
/// records). The setting's new text when it changed (empty: no rows left, the default).
pub fn grid_ui(ui: &mut Ui, s: &mut Session, at: &str, name: &str, g: &Grid) -> Option<String> {
    let mut next: Option<Grid> = None;
    let text_of = |v: &Option<serde_json::Value>| match v {
        Some(serde_json::Value::String(t)) => t.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    };
    let named = g.kind == GridKind::Named;
    let rows_only = g.kind == GridKind::Rows;
    let mut open = Vec::new();
    egui::Grid::new(("grid", at, name)).spacing([6.0, 3.0]).striped(true).show(ui, |ui| {
        // (the columns' names: a list of rows has none)
        if !rows_only {
            if named {
                ui.label(RichText::new(t!("name")).small().color(ui.visuals().weak_text_color()));
            }
            for c in &g.columns {
                ui.label(RichText::new(c).small().strong());
            }
            ui.end_row();
        }
        // each column as wide as its longest value
        let widths: Vec<f32> = (0..g.columns.len())
            .map(|j| {
                let longest = g.rows.iter().map(|r| text_of(&r.1[j]).chars().count()).max().unwrap_or(0);
                (longest as f32 * 7.5 + 14.0).clamp(44.0, 180.0)
            })
            .collect();
        for (i, (key, cells)) in g.rows.iter().enumerate() {
            if let Some(key) = key {
                let f = format!("{at}gridkey.{name}.{i}");
                let mut text = field(s, &f, key.clone());
                let resp = ui.add(egui::TextEdit::singleline(&mut text).desired_width(80.0));
                s.fields.insert(f, text.clone());
                let t = text.trim();
                let free = !t.is_empty() && !g.rows.iter().any(|(k, _)| k.as_deref() == Some(t));
                if resp.lost_focus() && t != key && free {
                    let mut n = g.clone();
                    n.rows[i].0 = Some(t.to_string());
                    next = Some(n);
                }
            }
            for (j, v) in cells.iter().enumerate() {
                // a table inside: a button, the table below
                if let Some(t) = v.as_ref().filter(|t| t.is_array() || t.is_object()) {
                    if nested_button(ui, s, &format!("{at}open.{name}.{i}.{j}"), t) {
                        let row = key.clone().unwrap_or_else(|| (i + 1).to_string());
                        open.push((i, j, format!("{row} · {}", g.columns[j]), t.clone()));
                    }
                    continue;
                }
                let init = text_of(v);
                let f = format!("{at}grid.{name}.{i}.{j}");
                let mut text = field(s, &f, init.clone());
                let size = egui::vec2(widths[j], ui.spacing().interact_size.y);
                let resp = ui.add_sized(size, egui::TextEdit::singleline(&mut text));
                s.fields.insert(f, text.clone());
                if resp.lost_focus() && text != init {
                    let mut n = g.clone();
                    n.rows[i].1[j] = typed_cell(&text);
                    next = Some(n);
                }
            }
            if ui.small_button("x").on_hover_text(t!("take the row away")).clicked() {
                let mut n = g.clone();
                n.rows.remove(i);
                next = Some(n);
            }
            ui.end_row();
        }
    });
    if let Some((i, j, v)) = nested_editors(ui, s, at, name, &open) {
        let mut n = g.clone();
        n.rows[i].1[j] = v;
        next = Some(n);
    }
    ui.horizontal(|ui| {
        if named {
            let f = format!("{at}gridnew.{name}");
            let mut key = field(s, &f, String::new());
            ui.add(egui::TextEdit::singleline(&mut key).desired_width(80.0).hint_text(t!("name")));
            s.fields.insert(f, key.clone());
            let k = key.trim().to_string();
            if ui.small_button(t!("+ row")).on_hover_text(t!("a row of this name, a copy of the last")).clicked()
                && !k.is_empty()
                && !g.rows.iter().any(|(r, _)| r.as_deref() == Some(k.as_str()))
            {
                let mut n = g.clone();
                let cells = g.rows.last().map(|r| r.1.clone()).unwrap_or_default();
                n.rows.push((Some(k), cells));
                next = Some(n);
            }
        } else if ui.small_button(t!("+ row")).on_hover_text(t!("one more, a copy of the last")).clicked() {
            let mut n = g.clone();
            n.rows.push(g.rows.last().cloned().unwrap_or((None, vec![None; g.columns.len()])));
            next = Some(n);
        }
        let f = format!("{at}gridcol.{name}");
        let mut col = field(s, &f, String::new());
        if !rows_only {
            ui.add(egui::TextEdit::singleline(&mut col).desired_width(80.0).hint_text(t!("column")));
            s.fields.insert(f, col.clone());
        }
        let c = col.trim().to_string();
        let free = rows_only || (!c.is_empty() && !g.columns.contains(&c));
        if ui.small_button(t!("+ column")).on_hover_text(t!("a column, its cells empty (0 in a list of rows)")).clicked()
            && free
        {
            let mut n = g.clone();
            n.columns.push(if rows_only { (g.columns.len() + 1).to_string() } else { c });
            let empty = rows_only.then_some(serde_json::Value::from(0));
            for r in &mut n.rows {
                r.1.push(empty.clone());
            }
            next = Some(n);
        }
    });
    let n = next?;
    Some(if n.rows.is_empty() { String::new() } else { n.value().to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_of_several_columns() {
        use serde_json::json;
        let rows = json!([[1, 2, 3], [4, 5, 6]]);
        let g = grid(&rows).unwrap();
        assert_eq!((g.kind, g.columns.len(), g.rows.len()), (GridKind::Rows, 3, 2));
        assert_eq!(g.value(), rows);
        let records = json!([{"class": 1, "carbon": 50}, {"class": 2, "name": "pasture"}]);
        let g = grid(&records).unwrap();
        assert_eq!(g.kind, GridKind::Records);
        assert_eq!(g.columns, ["carbon", "class", "name"], "in the order the model keeps them");
        assert_eq!(g.rows[1].1, vec![None, Some(json!(2)), Some(json!("pasture"))]);
        assert_eq!(g.value(), records, "the cells not given left out");
        let named = json!({"forest": {"carbon": 50, "water": 0.4}, "pasture": {"carbon": 10}});
        let g = grid(&named).unwrap();
        assert_eq!(g.kind, GridKind::Named);
        assert_eq!(g.rows[0].0.as_deref(), Some("forest"));
        assert_eq!(g.value(), named);
        // not tables of several columns: a list, a table of plain values, rows of other lengths
        for v in [json!([1, 2]), json!({"a": 1}), json!([[1, 2], [3]]), json!([[1]]), json!([])] {
            assert!(grid(&v).is_none(), "{v}");
        }
        assert!(editable(&json!([1, 2])) && editable(&rows) && editable(&json!([{"a": {"b": 1}}])));
        assert_eq!(typed_cell(" "), None);
        assert_eq!(typed_cell("true"), Some(json!(true)));
        assert_eq!(typed_cell("12"), Some(json!(12)));
    }

    /// Tables inside tables: a cell that is a list, a table or records in turn is edited below its table (as the
    /// zones of manual targets, a demand per region); too deep, the setting is text.
    #[test]
    fn tables_inside_tables() {
        use serde_json::json;
        let targets = json!([{"feature": 1, "zone": ["a", "b"], "target": 0.3}, {"feature": 2, "zone": "a"}]);
        let g = grid(&targets).unwrap();
        assert_eq!(g.kind, GridKind::Records);
        assert_eq!(g.rows[0].1[g.columns.iter().position(|c| c == "zone").unwrap()], Some(json!(["a", "b"])));
        assert_eq!(g.value(), targets);
        // a demand per region: named values, each a table of a table
        let demands = json!({"1": {"table": {"classes": [1, 2], "rows": [[5, 5], [4, 6]], "times": [0, 1]}}});
        // (records by name: a row per region, a column per kind of demand)
        let g = grid(&demands).unwrap();
        assert_eq!(
            (g.kind, g.columns.clone(), g.rows[0].0.as_deref()),
            (GridKind::Named, vec!["table".into()], Some("1"))
        );
        assert_eq!(g.value(), demands);
        let table = &demands["1"]["table"];
        assert!(items(table).is_some_and(|t| t.len() == 3) && grid(&table["rows"]).is_some());
        assert_eq!(
            (summary(&table["rows"]), summary(&table["classes"]), summary(table)),
            ("2×2".into(), "[2]".into(), "{3}".into())
        );
        // records by name stay a table of several columns
        assert_eq!(grid(&json!({"forest": {"carbon": 50}})).map(|g| g.kind), Some(GridKind::Named));
        assert!(items(&json!({"forest": {"carbon": 50}})).is_none());
        // too deep: text
        let deep = json!({"a": {"b": {"c": {"d": {"e": {"f": {"g": [1]}}}}}}});
        assert!(!editable(&deep));
    }

    #[test]
    fn grid_cells_typed() {
        use serde_json::json;
        assert_eq!(typed_cell(" "), None);
        assert_eq!(typed_cell("true"), Some(json!(true)));
        assert_eq!(typed_cell("12"), Some(json!(12)));
    }

    #[test]
    fn names_in_words_and_first_sentences() {
        assert_eq!(label_of("gray_threshold"), "Gray threshold");
        assert_eq!(label_of("rule"), "Rule");
        let (short, more) = first_sentence("Zonation's ranking (Moilanen et al.). The rank goes from 0 to 1.");
        assert_eq!(short, "Zonation's ranking (Moilanen et al.).");
        assert!(more);
        assert_eq!(first_sentence("One sentence only."), ("One sentence only.".to_string(), false));
        let long = "word ".repeat(80);
        let (short, more) = first_sentence(&long);
        assert!(more && short.ends_with('…') && short.chars().count() <= 142);
    }

    #[test]
    fn defaults_from_docs() {
        assert_eq!(default_of("the relative optimality gap (default 0.1, as prioritizr)"), "default 0.1");
        assert_eq!(default_of("seconds (default none)"), "default none");
        assert_eq!(default_of("the grid's ends, as shares (default [0.05, 0.95])"), "default [0.05, 0.95]");
        assert_eq!(default_of("the weights (default [0.5, 0.5]: two classes)"), "default [0.5, 0.5]");
        assert_eq!(default_of("the weight of edges to no unit (0.5)"), "0.5");
        assert_eq!(default_of("the objectives with a budget: the cost they may spend"), "");
        assert_eq!(default_of("a share of each feature's total (or one for all)"), "");
        assert_eq!(default_of("[{feature, zone (a name or names; default every zone)}]"), "");
    }

    #[test]
    fn values_typed_in_items() {
        assert_eq!(typed("2"), serde_json::json!(2));
        assert_eq!(typed("1.5"), serde_json::json!(1.5));
        assert_eq!(typed("forest"), serde_json::json!("forest"));
        assert!(items(&serde_json::json!([1, 2.5])).is_some());
        assert!(items(&serde_json::json!({"food": "food_sum"})).is_some());
        assert!(items(&serde_json::json!([{"name": "farmer"}])).is_none());
        assert!(items(&serde_json::json!([])).is_none());
    }
}
