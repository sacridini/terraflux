//! The review of a model's changes, as a pull request's: what an assistant changed (in the application, or
//! through `terraflux mcp` on the model's file), or the differences with another version of the model (its file
//! on disk, another file, its last commit). A semantic diff of the graph: the nodes added, removed and changed
//! (their operator, connections, settings and record, before and after), the model's inputs, outputs and record;
//! each change accepted or rejected (rejected: an edit that ctrl+Z undoes), or all at once; the maps the changed
//! nodes give, before and after, side by side. The nodes changed are marked on the canvas.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use egui::{Color32, Margin, RichText, Ui};
use serde_json::Value;
use terraflux_graph::{Body, Data, Model, Node, Source};
use terraflux_ops::Registry;

use crate::app::Session;
use crate::theme;

/// The colours of what was added, removed and changed.
pub const ADDED: Color32 = Color32::from_rgb(92, 196, 92);
pub const REMOVED: Color32 = Color32::from_rgb(232, 90, 80);
pub const CHANGED: Color32 = Color32::from_rgb(236, 190, 52);

/// The texts shown of a value, at most this many characters.
const SHORT: usize = 140;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Added,
    Removed,
    Changed,
}

/// What a change is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The model's record: its name, description, request, summary, author.
    About,
    Input(String),
    Output(String),
    /// A node of the top level (with its body).
    Node(String),
}

/// A change: what it is of, and what changed in it (a line each: before -> after).
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub kind: Kind,
    pub target: Target,
    pub title: String,
    pub details: Vec<String>,
}

/// A review going on: the model the changes are counted from, who made them, what the nodes gave before.
pub struct Review {
    pub base: Model,
    pub by: String,
    pub before: BTreeMap<String, terraflux_ops::Outputs>,
    /// The Changes pane to be brought to the front (a review begun by another program, or asked for).
    pub show: bool,
    /// Two past versions compared (`base` and this), not the model open: read-only, nothing to accept or reject.
    pub after: Option<Model>,
    /// The changes, counted at the model's revision.
    seen: Option<u64>,
    changes: Vec<Change>,
}

/// A value in a line.
fn short(v: &Value) -> String {
    let t = match v {
        Value::String(s) => format!("{s:?}"),
        other => other.to_string(),
    };
    cut(&t)
}

fn cut(t: &str) -> String {
    let t = t.replace('\n', " ");
    if t.chars().count() > SHORT { format!("{}…", t.chars().take(SHORT).collect::<String>()) } else { t }
}

fn source(s: &Source) -> String {
    match s {
        Source::Ref(r) => r.clone(),
        Source::Literal(v) => short(v),
    }
}

/// A text before and after: (added, removed, changed) in words.
fn text_change(what: &str, before: Option<&str>, after: Option<&str>, out: &mut Vec<String>) {
    match (before, after) {
        (None, Some(a)) => out.push(format!("{what}: {}", cut(a))),
        (Some(b), None) => out.push(format!("{what}: removed (was {})", cut(b))),
        (Some(b), Some(a)) if a != b => out.push(format!("{what}: {} → {}", cut(b), cut(a))),
        _ => {}
    }
}

/// A list before and after: the items added and removed.
fn list_change(what: &str, before: &[String], after: &[String], out: &mut Vec<String>) {
    for a in after.iter().filter(|a| !before.contains(a)) {
        out.push(format!("{what}: + {}", cut(a)));
    }
    for b in before.iter().filter(|b| !after.contains(b)) {
        out.push(format!("{what}: − {}", cut(b)));
    }
}

/// What changed in a node (its place on the canvas aside); `at`: the container it is in (for the lines of a
/// body's nodes).
fn node_details(b: &Node, a: &Node, at: &str, out: &mut Vec<String>) {
    let p = |t: String| if at.is_empty() { t } else { format!("{at}: {t}") };
    let mut own = Vec::new();
    if a.op != b.op {
        own.push(format!("operator: {} → {}", b.op, a.op));
    }
    let ports: BTreeSet<&String> = b.inputs.keys().chain(a.inputs.keys()).collect();
    for port in ports {
        match (b.inputs.get(port), a.inputs.get(port)) {
            (None, Some(x)) => own.push(format!("input {port}: {}", source(x))),
            (Some(x), None) => own.push(format!("input {port}: disconnected (was {})", source(x))),
            (Some(x), Some(y)) if x != y => own.push(format!("input {port}: {} → {}", source(x), source(y))),
            _ => {}
        }
    }
    let names: BTreeSet<&String> = b.params.keys().chain(a.params.keys()).collect();
    for name in names {
        match (b.params.get(name), a.params.get(name)) {
            (None, Some(x)) => own.push(format!("setting {name}: {} (was the default)", short(x))),
            (Some(x), None) => own.push(format!("setting {name}: the default (was {})", short(x))),
            (Some(x), Some(y)) if x != y => own.push(format!("setting {name}: {} → {}", short(x), short(y))),
            _ => {}
        }
    }
    text_change("note", b.note.as_deref(), a.note.as_deref(), &mut own);
    text_change("why", b.why.as_deref(), a.why.as_deref(), &mut own);
    list_change("refs", &b.refs, &a.refs, &mut own);
    list_change("assumptions", &b.assumptions, &a.assumptions, &mut own);
    list_change("alternatives", &b.alternatives, &a.alternatives, &mut own);
    if a.data != b.data {
        let (was, now) = (b.data.as_ref().map(Data::summary), a.data.as_ref().map(Data::summary));
        text_change("data", was.as_deref(), now.as_deref(), &mut own);
    }
    out.extend(own.into_iter().map(p));
    let empty = Body::default();
    let (bb, ab) = (b.body.as_ref().unwrap_or(&empty), a.body.as_ref().unwrap_or(&empty));
    let inside = if at.is_empty() { a.id.clone() } else { format!("{at}/{}", a.id) };
    for (what, x, y) in [("carries", &bb.carry, &ab.carry), ("collects", &bb.collect, &ab.collect)] {
        if x != y {
            out.push(format!("{inside} {what}: {x:?} → {y:?}"));
        }
    }
    if bb.outputs != ab.outputs {
        out.push(format!("{inside} gives: {:?} → {:?}", bb.outputs, ab.outputs));
    }
    if bb.until != ab.until {
        out.push(format!("{inside} ends: {:?} → {:?}", bb.until, ab.until));
    }
    for n in &ab.nodes {
        match bb.nodes.iter().find(|m| m.id == n.id) {
            None => out.push(format!("{inside}: node {} added ({})", n.id, n.op)),
            Some(m) => node_details(m, n, &inside, out),
        }
    }
    for m in bb.nodes.iter().filter(|m| !ab.nodes.iter().any(|n| n.id == m.id)) {
        out.push(format!("{inside}: node {} removed (was {})", m.id, m.op));
    }
}

/// What a node added is: its connections, settings and record.
fn node_added(n: &Node) -> Vec<String> {
    let mut out = Vec::new();
    node_details(&Node::new(&n.id, &n.op), n, "", &mut out);
    out
}

/// The changes from `before` to `after`.
pub fn diff(before: &Model, after: &Model) -> Vec<Change> {
    let mut all = Vec::new();
    let mut about = Vec::new();
    for (what, b, a) in [
        ("name", &before.name, &after.name),
        ("description", &before.description, &after.description),
        ("request", &before.request, &after.request),
        ("summary", &before.summary, &after.summary),
        ("author", &before.author, &after.author),
    ] {
        text_change(what, b.as_deref(), a.as_deref(), &mut about);
    }
    if !about.is_empty() {
        all.push(Change {
            kind: Kind::Changed,
            target: Target::About,
            title: "the model's record".into(),
            details: about,
        });
    }
    let names: BTreeSet<&String> = before.inputs.keys().chain(after.inputs.keys()).collect();
    for name in names {
        let (b, a) = (before.inputs.get(name), after.inputs.get(name));
        if b == a {
            continue;
        }
        let kind = match (b, a) {
            (None, _) => Kind::Added,
            (_, None) => Kind::Removed,
            _ => Kind::Changed,
        };
        let mut details = Vec::new();
        text_change("is", b.map(line).as_deref(), a.map(line).as_deref(), &mut details);
        all.push(Change { kind, target: Target::Input(name.clone()), title: format!("input ${name}"), details });
    }
    let names: BTreeSet<&String> = before.outputs.keys().chain(after.outputs.keys()).collect();
    for name in names {
        let (b, a) = (before.outputs.get(name), after.outputs.get(name));
        if b == a {
            continue;
        }
        let kind = match (b, a) {
            (None, _) => Kind::Added,
            (_, None) => Kind::Removed,
            _ => Kind::Changed,
        };
        let mut details = Vec::new();
        text_change("writes", b.map(line).as_deref(), a.map(line).as_deref(), &mut details);
        all.push(Change { kind, target: Target::Output(name.clone()), title: format!("output {name}"), details });
    }
    for n in &after.nodes {
        match before.nodes.iter().find(|m| m.id == n.id) {
            None => all.push(Change {
                kind: Kind::Added,
                target: Target::Node(n.id.clone()),
                title: format!("{} ({})", n.id, n.op),
                details: node_added(n),
            }),
            Some(m) => {
                let mut details = Vec::new();
                node_details(m, n, "", &mut details);
                if !details.is_empty() {
                    all.push(Change {
                        kind: Kind::Changed,
                        target: Target::Node(n.id.clone()),
                        title: format!("{} ({})", n.id, n.op),
                        details,
                    });
                }
            }
        }
    }
    for m in before.nodes.iter().filter(|m| !after.nodes.iter().any(|n| n.id == m.id)) {
        all.push(Change {
            kind: Kind::Removed,
            target: Target::Node(m.id.clone()),
            title: format!("{} ({})", m.id, m.op),
            details: Vec::new(),
        });
    }
    all
}

/// A part of the model (an input, an output) as one line of JSON.
fn line<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// What a change is of, as `from` has it, put in `into` (taken out of it when `from` has none).
pub fn take(target: &Target, from: &Model, into: &mut Model) {
    match target {
        Target::About => {
            into.name = from.name.clone();
            into.description = from.description.clone();
            into.request = from.request.clone();
            into.summary = from.summary.clone();
            into.author = from.author.clone();
        }
        Target::Input(name) => match from.inputs.get(name) {
            Some(i) => {
                into.inputs.insert(name.clone(), i.clone());
            }
            None => {
                into.inputs.remove(name);
            }
        },
        Target::Output(name) => match from.outputs.get(name) {
            Some(o) => {
                into.outputs.insert(name.clone(), o.clone());
            }
            None => {
                into.outputs.remove(name);
            }
        },
        Target::Node(id) => {
            match (from.nodes.iter().find(|n| n.id == *id), into.nodes.iter().position(|n| n.id == *id)) {
                (Some(n), Some(k)) => into.nodes[k] = n.clone(),
                (Some(n), None) => into.nodes.push(n.clone()),
                (None, Some(k)) => {
                    into.nodes.remove(k);
                }
                (None, None) => {}
            }
        }
    }
}

/// Begin a review of the changes about to be made to the model open (by `by`), unless one goes on (then `by` is
/// one more of its authors).
pub fn begin(s: &mut Session, by: &str, show: bool) {
    // (two past versions compared are no review of the edits to come)
    if s.review.as_ref().is_some_and(|r| r.after.is_some()) {
        s.review = None;
    }
    match &mut s.review {
        Some(r) => {
            if !r.by.contains(by) {
                r.by = format!("{}; {by}", r.by);
            }
            r.show |= show;
        }
        None => {
            s.review = Some(Review {
                base: s.source.clone(),
                by: by.into(),
                before: s.outputs.clone(),
                show,
                after: None,
                seen: None,
                changes: Vec::new(),
            })
        }
    }
}

/// Compare the model open with another version of it: the review of the differences (from that version).
pub fn compare(s: &mut Session, other: Model, what: &str) {
    s.review = Some(Review {
        base: other,
        by: what.into(),
        before: BTreeMap::new(),
        show: true,
        after: None,
        seen: None,
        changes: Vec::new(),
    });
}

/// Compare two past versions of the model (the runs of the journal, say): the differences from `before` to `after`,
/// to read only. The model open is not part of it, so there is nothing to accept or reject.
pub fn compare_two(s: &mut Session, before: Model, after: Model, what: &str) {
    s.review = Some(Review {
        base: before,
        by: what.into(),
        before: BTreeMap::new(),
        show: true,
        after: Some(after),
        seen: None,
        changes: Vec::new(),
    });
    s.editor.marks.clear();
}

/// Once a frame: the changes counted again after an edit (the review ends when none is left), and the nodes
/// changed marked on the canvas.
pub fn follow(s: &mut Session) {
    let Some(r) = &mut s.review else {
        s.editor.marks.clear();
        return;
    };
    if let Some(after) = &r.after {
        // (two past versions: counted once, no edit changes them, nothing marked on the canvas)
        if r.seen.is_none() {
            r.changes = diff(&r.base, after);
            r.seen = Some(s.revision);
        }
        s.editor.marks.clear();
        if r.changes.is_empty() {
            s.review = None;
        }
        return;
    }
    if r.seen != Some(s.revision) {
        r.changes = diff(&r.base, &s.source);
        r.seen = Some(s.revision);
        s.editor.marks = r
            .changes
            .iter()
            .filter_map(|c| match (&c.target, c.kind) {
                (Target::Node(id), Kind::Added) => Some((id.clone(), ADDED)),
                (Target::Node(id), Kind::Changed) => Some((id.clone(), CHANGED)),
                _ => None,
            })
            .collect::<HashMap<_, _>>();
        if r.changes.is_empty() {
            s.review = None;
            s.editor.marks.clear();
        }
    }
}

/// The changes of the review going on.
pub fn changes(s: &Session) -> &[Change] {
    s.review.as_ref().map_or(&[], |r| &r.changes)
}

/// Accept a change: it stays, and leaves the review.
pub fn accept(s: &mut Session, target: &Target) {
    if let Some(r) = &mut s.review {
        take(target, &s.source, &mut r.base);
        r.seen = None;
    }
}

/// Reject a change: the model as it was there (an edit that ctrl+Z undoes).
pub fn reject(s: &mut Session, target: &Target) {
    let Some(r) = &s.review else { return };
    let mut m = s.source.clone();
    take(target, &r.base, &mut m);
    put(s, m);
}

/// Accept every change: the review ends.
pub fn accept_all(s: &mut Session) {
    s.review = None;
    s.editor.marks.clear();
}

/// Reject every change: the model as it was when the review began.
pub fn reject_all(s: &mut Session) {
    let Some(r) = &s.review else { return };
    let m = r.base.clone();
    put(s, m);
}

/// The model changed by the review: an edit of its own, its data read again when its inputs changed.
fn put(s: &mut Session, m: Model) {
    let inputs = m.inputs != s.source.inputs;
    s.source = m;
    crate::builder::forget_missing(s);
    s.edited();
    if inputs {
        s.read_data();
    }
}

/// The versions the model open may be compared with: its file on disk, another file, its last commit. Whether a
/// comparison began.
pub fn compare_menu(ui: &mut Ui, s: &mut Session) -> bool {
    let mut begun = false;
    let file = s.path.clone();
    if ui
        .add_enabled(file.is_some(), egui::Button::new(t!("Compare with the saved file")))
        .on_hover_text(t!("the changes not saved, to keep or undo one by one"))
        .clicked()
        && let Some(p) = &file
    {
        ui.close();
        match Model::load(p) {
            Ok(m) => {
                compare(s, m, "the changes since the file was saved");
                begun = true;
            }
            Err(e) => s.notice = Some((format!("{}: {e}", p.display()), std::time::Instant::now())),
        }
    }
    if ui.add_enabled(file.is_some(), egui::Button::new(t!("Compare with the last commit (git)"))).clicked()
        && let Some(p) = &file
    {
        ui.close();
        match committed(p, "HEAD") {
            Ok(m) => {
                compare(s, m, "the changes since the last commit");
                begun = true;
            }
            Err(e) => s.notice = Some((e, std::time::Instant::now())),
        }
    }
    // any commit of the model's file
    if let Some(p) = &file {
        ui.menu_button(t!("Compare with a commit (git)"), |ui| match commits(p) {
            Ok(list) if list.is_empty() => {
                ui.label(RichText::new(t!("no commit has the model's file")).weak());
            }
            Ok(list) => {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for c in &list {
                        let text = format!("{}  {}  {}", c.hash, c.date, cut(&c.subject));
                        if ui.button(RichText::new(text).small()).clicked() {
                            ui.close();
                            match committed(p, &c.hash) {
                                Ok(m) => {
                                    compare(s, m, &format!("the changes since {} ({})", c.hash, c.date));
                                    begun = true;
                                }
                                Err(e) => s.notice = Some((e, std::time::Instant::now())),
                            }
                        }
                    }
                });
            }
            Err(e) => {
                ui.label(RichText::new(e).weak());
            }
        });
    }
    if ui.button(t!("Compare with a file...")).clicked() {
        ui.close();
        if let Some(p) = rfd::FileDialog::new().add_filter(t!("model"), &["toml", "json"]).pick_file() {
            match Model::load(&p) {
                Ok(m) => {
                    let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                    compare(s, m, &format!("the differences with {name}"));
                    begun = true;
                }
                Err(e) => s.notice = Some((format!("{}: {e}", p.display()), std::time::Instant::now())),
            }
        }
    }
    begun
}

/// A commit of the model's file.
#[derive(Debug, Clone)]
pub struct Commit {
    pub hash: String,
    pub date: String,
    pub subject: String,
}

type Listed = Option<(std::path::PathBuf, std::time::Instant, Result<Vec<Commit>, String>)>;

thread_local! {
    /// The commits of the model's file last listed, and when (listed again after a few seconds: the menu asks every
    /// frame it is open).
    static COMMITS: std::cell::RefCell<Listed> = const { std::cell::RefCell::new(None) };
}

/// The model file's commits, the newest first (the last 50).
pub fn commits(path: &Path) -> Result<Vec<Commit>, String> {
    let fresh = |(p, t, _): &&(std::path::PathBuf, std::time::Instant, _)| {
        p == path && t.elapsed() < std::time::Duration::from_secs(5)
    };
    if let Some(r) = COMMITS.with(|c| c.borrow().as_ref().filter(fresh).map(|(_, _, r)| r.clone())) {
        return r;
    }
    let r = (|| {
        let dir = path.parent().ok_or("the model has no folder")?;
        let name = path.file_name().ok_or("the model has no file")?.to_string_lossy().into_owned();
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["log", "-n", "50", "--date=short", "--format=%h%x09%ad%x09%s", "--"])
            .arg(&name)
            .output()
            .map_err(|e| format!("git did not run: {e}"))?;
        if !out.status.success() {
            return Err(format!("git: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| {
                let mut f = l.splitn(3, '\t');
                Some(Commit {
                    hash: f.next()?.to_string(),
                    date: f.next()?.to_string(),
                    subject: f.next().unwrap_or_default().to_string(),
                })
            })
            .collect())
    })();
    COMMITS.with(|c| *c.borrow_mut() = Some((path.to_path_buf(), std::time::Instant::now(), r.clone())));
    r
}

/// The model's file as a commit of its repository has it (`rev`: HEAD, a hash).
fn committed(path: &Path, rev: &str) -> Result<Model, String> {
    let dir = path.parent().ok_or("the model has no folder")?;
    let name = path.file_name().ok_or("the model has no file")?.to_string_lossy().into_owned();
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .arg("show")
        .arg(format!("{rev}:./{name}"))
        .output()
        .map_err(|e| format!("git did not run: {e}"))?;
    if !out.status.success() {
        return Err(format!("git: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let m = if name.to_lowercase().ends_with(".json") { Model::from_json(&text) } else { Model::from_toml(&text) };
    m.map_err(|e| format!("{name} in {rev}: {e}"))
}

/// The Changes pane: the review going on, its changes to accept or reject.
pub fn pane(ui: &mut Ui, s: &mut Session, r: &Registry) {
    egui::ScrollArea::vertical().id_salt("changes pane").show(ui, |ui| {
        egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
            theme::section(ui, t!("Changes"));
            let Some(by) = s.review.as_ref().map(|r| r.by.clone()) else {
                ui.label(
                    RichText::new(t!(
                        "No changes to review. What an assistant changes (here, or through terraflux mcp) is listed \
                         here to accept or reject, and File, Compare lists the differences with another version."
                    ))
                    .weak(),
                );
                return;
            };
            let list = changes(s).to_vec();
            let past = s.review.as_ref().is_some_and(|r| r.after.is_some());
            ui.label(t!("{n} change(s): {by}", n = list.len(), by));
            ui.horizontal(|ui| {
                if past {
                    ui.label(RichText::new(t!("two past versions: to read, nothing to accept or reject")).weak());
                    if ui.button(t!("Close")).clicked() {
                        accept_all(s);
                    }
                    return;
                }
                if ui
                    .add(crate::app::accent_button("Accept all", true))
                    .on_hover_text(t!("keep every change"))
                    .clicked()
                {
                    accept_all(s);
                }
                if ui.button(t!("Reject all")).on_hover_text(t!("the model as it was (ctrl+Z goes back)")).clicked() {
                    reject_all(s);
                }
            });
            ui.add_space(6.0);
            for (k, c) in list.iter().enumerate() {
                change_ui(ui, s, r, k, c, past);
                ui.add_space(4.0);
            }
        });
    });
}

fn change_ui(ui: &mut Ui, s: &mut Session, r: &Registry, k: usize, c: &Change, past: bool) {
    let (mark, colour) = match c.kind {
        Kind::Added => ("+", ADDED),
        Kind::Removed => ("−", REMOVED),
        Kind::Changed => ("~", CHANGED),
    };
    egui::Frame::new()
        .fill(theme::well())
        .corner_radius(crate::theme::rounded(4.0))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(mark).strong().color(colour));
                ui.label(RichText::new(&c.title).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if past {
                        return;
                    }
                    if ui.small_button("✖").on_hover_text(t!("reject: as it was")).clicked() {
                        reject(s, &c.target);
                    }
                    if ui.small_button("✔").on_hover_text(t!("accept: keep it")).clicked() {
                        accept(s, &c.target);
                    }
                    if let Target::Node(id) = &c.target
                        && c.kind != Kind::Removed
                        && ui.small_button(t!("Show")).on_hover_text(t!("select it on the canvas")).clicked()
                    {
                        s.editor.path.clear();
                        crate::builder::select(s, r, id);
                        s.editor.reveal(id);
                    }
                });
            });
            for d in &c.details {
                ui.label(RichText::new(d).small().monospace());
            }
            if let Target::Node(id) = &c.target
                && c.kind != Kind::Removed
                && !past
            {
                before_after(ui, s, r, k, id);
            }
        });
}

/// What a changed node gives, before the changes and now: its maps side by side, else its values in words.
fn before_after(ui: &mut Ui, s: &mut Session, r: &Registry, k: usize, id: &str) {
    let Some(n) = s.source.nodes.iter().find(|n| n.id == id) else { return };
    let ports = crate::editor::output_ports(n, r);
    let Some((port, _)) = ports.first() else { return };
    let before = s.review.as_ref().and_then(|rv| rv.before.get(id)).and_then(|o| o.get(port)).cloned();
    let after = s.value_of(id, port);
    if before.is_none() && after.is_none() {
        return;
    }
    egui::CollapsingHeader::new(RichText::new(t!("{id}.{port}, before and after", id, port)).small())
        .id_salt(("change values", k, id))
        .default_open(true)
        .show(ui, |ui| {
            use terraflux_ops::Value as V;
            match (&before, &after) {
                (b @ (Some(V::Map(_)) | None), a @ (Some(V::Map(_)) | None)) => {
                    // the same colours for both: those of the map now (else of the one before)
                    let base = match (a, b) {
                        (Some(V::Map(m)), _) | (None, Some(V::Map(m))) => Some(m.data.clone()),
                        _ => None,
                    };
                    let Some(base) = base else { return };
                    let coloring = crate::app::Look::of(&base, None).coloring;
                    ui.horizontal(|ui| {
                        for (label, v) in [("before", b), ("now", a)] {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(label).small().weak());
                                match v {
                                    Some(V::Map(m)) => {
                                        let (tex, size) = s.thumbs.get(ui.ctx(), m, &coloring);
                                        let w = (ui.available_width() / 2.0 - 8.0).clamp(60.0, 160.0);
                                        ui.image((tex, size * (w / size.x.max(1.0))));
                                    }
                                    _ => {
                                        ui.label(RichText::new(t!("not run")).small().weak());
                                    }
                                }
                            });
                        }
                    });
                }
                (b @ (Some(V::Table(_)) | None), a @ (Some(V::Table(_)) | None)) => {
                    let t = |v: &Option<V>| match v {
                        Some(V::Table(t)) => Some(t.clone()),
                        _ => None,
                    };
                    tables_side_by_side(ui, t(b).as_ref(), t(a).as_ref(), (k, id));
                }
                _ => {
                    let say = |v: &Option<V>| v.as_ref().map_or("not run".into(), crate::tools::summarise);
                    ui.label(RichText::new(t!("before: {before}", before = say(&before))).small());
                    ui.label(RichText::new(t!("now: {after}", after = say(&after))).small());
                }
            }
        });
}

/// The rows and columns of a table shown side by side, at most.
const TABLE_ROWS: usize = 12;
const TABLE_COLUMNS: usize = 6;

/// A cell of a table, by row and column name.
fn cell_of(t: Option<&terraflux_ops::Table>, row: usize, col: &str) -> Option<f64> {
    let t = t?;
    let j = t.columns.iter().position(|c| c == col)?;
    t.rows.get(row)?.get(j).copied()
}

/// Whether a cell differs from a cell of the other table: of the row matched to it (`row` there, none when the
/// other has no such row), in the column of the same name.
pub fn cell_differs(
    t: &terraflux_ops::Table,
    other: &terraflux_ops::Table,
    row: usize,
    matched: Option<usize>,
    col: &str,
) -> bool {
    let theirs = matched.and_then(|m| cell_of(Some(other), m, col));
    match (cell_of(Some(t), row, col), theirs) {
        (Some(a), Some(b)) => !(a == b || (a.is_nan() && b.is_nan())),
        (None, None) => false,
        _ => true,
    }
}

/// The names a column that tells the rows apart is given most, in the order they are preferred.
const KEYS: &[&str] = &["id", "key", "class", "value", "code", "name", "label", "pu", "feature", "zone", "layer"];

/// A key's text in a row: its name where the column has names, else its number.
fn key_of(t: &terraflux_ops::Table, j: usize, row: usize) -> Option<String> {
    let v = *t.rows.get(row)?.get(j)?;
    if v.is_nan() {
        return None;
    }
    Some(t.label(&t.columns[j], v).map_or_else(|| format!("{v}"), String::from))
}

/// The column that tells the rows of two tables apart, if one does: a column of both whose values are whole numbers
/// (or names) without a gap, none twice in either table, and some in both; the one named as keys are named most
/// (`id`, `class`, `value`...), else the first. Rows are then matched by it, not by their place.
pub fn key_column(a: &terraflux_ops::Table, b: &terraflux_ops::Table) -> Option<String> {
    // a table's keys in a column, if they are keys (whole numbers or names, none missing, none twice)
    let keys = |t: &terraflux_ops::Table, c: &String| -> Option<std::collections::HashSet<String>> {
        let j = t.columns.iter().position(|x| x == c)?;
        let mut seen = std::collections::HashSet::new();
        for i in 0..t.rows.len() {
            let v = *t.rows[i].get(j)?;
            if v.fract() != 0.0 && t.label(c, v).is_none() || !seen.insert(key_of(t, j, i)?) {
                return None;
            }
        }
        Some(seen)
    };
    let fits = |c: &&String| keys(a, c).zip(keys(b, c)).is_some_and(|(x, y)| x.iter().any(|k| y.contains(k)));
    let rank = |c: &&String| KEYS.iter().position(|k| c.eq_ignore_ascii_case(k)).unwrap_or(KEYS.len());
    a.columns.iter().filter(|c| b.columns.contains(c)).filter(fits).min_by_key(rank).cloned()
}

/// The row of `other` matched to each row of `t`: the one of the same key (none when `other` has no such row), or
/// without a key the one in the same place.
pub fn matched_rows(t: &terraflux_ops::Table, other: &terraflux_ops::Table, key: Option<&str>) -> Vec<Option<usize>> {
    let at = |t: &terraflux_ops::Table| key.and_then(|k| t.columns.iter().position(|c| c == k));
    match at(t).zip(at(other)) {
        Some((jt, jo)) => {
            let theirs: std::collections::HashMap<String, usize> =
                (0..other.rows.len()).filter_map(|i| Some((key_of(other, jo, i)?, i))).collect();
            (0..t.rows.len()).map(|i| key_of(t, jt, i).and_then(|k| theirs.get(&k).copied())).collect()
        }
        None => (0..t.rows.len()).map(|i| (i < other.rows.len()).then_some(i)).collect(),
    }
}

/// A table before and now, side by side: the rows matched by a key (`key_column`: a row only one of them has in the
/// colour of what was removed or added) or else by their place, the cells that differ (by matched row and column
/// name) in the colour of a change, the columns only one of them has in the colour of what was removed or added.
pub fn tables_side_by_side(
    ui: &mut Ui,
    before: Option<&terraflux_ops::Table>,
    now: Option<&terraflux_ops::Table>,
    salt: impl std::hash::Hash + std::fmt::Debug + Copy,
) {
    let key = before.zip(now).and_then(|(b, n)| key_column(b, n));
    if let Some(key) = &key {
        ui.label(RichText::new(t!("rows matched by {key}", key)).small().weak());
    }
    ui.horizontal_top(|ui| {
        for (k, (label, t, other)) in [("before", before, now), ("now", now, before)].into_iter().enumerate() {
            ui.vertical(|ui| {
                ui.label(RichText::new(label).small().weak());
                let Some(t) = t else {
                    ui.label(RichText::new(t!("not run")).small().weak());
                    return;
                };
                let matched = other.map(|o| matched_rows(t, o, key.as_deref()));
                let lone = if k == 0 { REMOVED } else { ADDED };
                let w = (ui.available_width() / (2 - k) as f32 - 8.0).max(120.0);
                egui::ScrollArea::horizontal().id_salt(("side by side", salt, k)).max_width(w).show(ui, |ui| {
                    egui::Grid::new(("side by side grid", salt, k)).striped(true).spacing([8.0, 2.0]).show(ui, |ui| {
                        // the key first
                        let mut cols: Vec<&String> =
                            key.iter().filter_map(|c| t.columns.iter().find(|x| *x == c)).collect();
                        cols.extend(t.columns.iter().filter(|c| Some(*c) != key.as_ref()));
                        cols.truncate(TABLE_COLUMNS);
                        for c in &cols {
                            let alone = other.is_some_and(|o| !o.columns.contains(c));
                            let text = RichText::new(c.as_str()).small().strong();
                            ui.label(if alone { text.color(lone) } else { text });
                        }
                        ui.end_row();
                        for i in 0..t.rows.len().min(TABLE_ROWS) {
                            let m = matched.as_ref().and_then(|m| m[i]);
                            // a row the other table has not
                            let alone = other.is_some() && m.is_none();
                            for c in &cols {
                                let j = t.columns.iter().position(|x| x == *c).unwrap_or(0);
                                let v = cell_of(Some(t), i, c);
                                // its name where the column has names, else the number as the report writes it
                                let say = |v: f64| {
                                    t.label(&t.columns[j], v).map_or_else(|| crate::report::cell(v), String::from)
                                };
                                let text = RichText::new(v.map_or(String::new(), say)).small().monospace();
                                let differs = other.is_some_and(|o| cell_differs(t, o, i, m, c));
                                ui.label(if alone {
                                    text.color(lone)
                                } else if differs {
                                    text.color(CHANGED)
                                } else {
                                    text
                                });
                            }
                            ui.end_row();
                        }
                    });
                });
                if t.rows.len() > TABLE_ROWS || t.columns.len() > TABLE_COLUMNS {
                    let more = format!("{} rows, {} columns", t.rows.len(), t.columns.len());
                    ui.label(RichText::new(more).small().weak());
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use terraflux_graph::DataKind;

    fn model() -> Model {
        let mut m = Model::new("m");
        m.nodes.push(Node::new("land", "nlm.random").param("rows", 10).param("columns", 10));
        m.nodes.push(Node::new("high", "raster.calc").input("x", "land.map").param("expression", "x > 0.5"));
        m
    }

    #[test]
    fn the_changes_are_told_and_taken_back() {
        let before = model();
        let mut after = before.clone();
        after.nodes[1].params.insert("expression".into(), "x > 0.7".into());
        after.nodes[1].why = Some("a stricter threshold".into());
        after.nodes[0].data = Some(Data::new("a map of forest", DataKind::Mask).classes(&[(1, "forest")]));
        after.nodes[0].pos = Some([10.0, 20.0]);
        after.nodes.push(Node::new("low", "raster.calc").input("x", "land.map").param("expression", "x < 0.2"));
        after.request = Some("the high and the low cells".into());
        let all = diff(&before, &after);
        let kinds: Vec<(Kind, &Target)> = all.iter().map(|c| (c.kind, &c.target)).collect();
        assert_eq!(
            kinds,
            [
                (Kind::Changed, &Target::About),
                (Kind::Changed, &Target::Node("land".into())),
                (Kind::Changed, &Target::Node("high".into())),
                (Kind::Added, &Target::Node("low".into())),
            ],
            "a node only moved is not a change"
        );
        assert_eq!(all[1].details, ["data: a map of forest (mask, 1 forest)"]);
        let all: Vec<Change> = all.into_iter().filter(|c| c.target != Target::Node("land".into())).collect();
        let high = &all[1].details;
        assert!(high.contains(&"setting expression: \"x > 0.5\" → \"x > 0.7\"".to_string()), "{high:?}");
        assert!(high.iter().any(|d| d.starts_with("why: a stricter")), "{high:?}");
        assert!(all[2].details.iter().any(|d| d == "input x: land.map"), "{:?}", all[2].details);
        // the threshold taken back: the high node as it was, the rest kept
        let mut m = after.clone();
        take(&Target::Node("high".into()), &before, &mut m);
        assert_eq!(m.node("high"), before.node("high"));
        assert!(m.node("low").is_some());
        // the node added taken back: gone; one removed taken back: there again
        take(&Target::Node("low".into()), &before, &mut m);
        assert!(m.node("low").is_none());
        let mut gone = before.clone();
        gone.nodes.remove(0);
        let removed = diff(&before, &gone);
        assert_eq!((removed[0].kind, &removed[0].target), (Kind::Removed, &Target::Node("land".into())));
        take(&Target::Node("land".into()), &before, &mut gone);
        assert!(gone.node("land").is_some());
    }

    #[test]
    fn a_review_is_accepted_and_rejected_change_by_change() {
        let r = Registry::standard();
        let mut s = Session::from_model(model()).unwrap();
        begin(&mut s, "the assistant", false);
        let mut m = s.source.clone();
        m.nodes[1].params.insert("expression".into(), "x > 0.9".into());
        m.nodes.push(Node::new("low", "raster.calc").input("x", "land.map").param("expression", "x < 0.2"));
        s.source = m;
        s.edited();
        follow(&mut s);
        assert_eq!(changes(&s).len(), 2);
        assert_eq!(s.editor.marks.get("low"), Some(&ADDED));
        assert_eq!(s.editor.marks.get("high"), Some(&CHANGED));
        // the new node kept, the threshold rejected (an edit undone by ctrl+Z)
        accept(&mut s, &Target::Node("low".into()));
        follow(&mut s);
        assert_eq!(changes(&s).len(), 1);
        reject(&mut s, &Target::Node("high".into()));
        follow(&mut s);
        assert!(s.review.is_none(), "nothing left to review");
        assert_eq!(s.source.node("high").unwrap().params["expression"], "x > 0.5");
        assert!(s.source.node("low").is_some());
        assert!(s.history.can_undo());
        // all rejected at once: the model as it was
        begin(&mut s, "terraflux mcp", true);
        let at = s.source.clone();
        crate::tools::edit("remove_node", &mut s.source, &r, Path::new(""), &serde_json::json!({ "node": "low" }))
            .unwrap();
        s.edited();
        follow(&mut s);
        assert!(s.review.as_ref().is_some_and(|rv| rv.show));
        reject_all(&mut s);
        follow(&mut s);
        assert_eq!(s.source, at);
        assert!(s.review.is_none());
    }

    #[test]
    fn a_model_is_compared_with_any_of_its_commits() {
        let dir = std::env::temp_dir().join(format!("terraflux-commits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .is_ok_and(|o| o.status.success());
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        let path = dir.join("m.toml");
        let mut m = model();
        m.save(&path).unwrap();
        git(&["add", "m.toml"]);
        git(&["commit", "-q", "-m", "the first threshold"]);
        m.nodes[1].params.insert("expression".into(), "x > 0.7".into());
        m.save(&path).unwrap();
        git(&["commit", "-q", "-am", "a stricter threshold"]);
        let all = commits(&path).unwrap();
        let subjects: Vec<&str> = all.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["a stricter threshold", "the first threshold"]);
        assert_eq!(all[1].date.len(), 10, "{:?}", all[1]);
        // the model as the first commit has it
        let first = committed(&path, &all[1].hash).unwrap();
        assert_eq!(first.node("high").unwrap().params["expression"], "x > 0.5");
        assert_eq!(committed(&path, "HEAD").unwrap().node("high").unwrap().params["expression"], "x > 0.7");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn table_cells_differ_by_row_and_column_name() {
        let t = |columns: &[&str], rows: Vec<Vec<f64>>| terraflux_ops::Table {
            columns: columns.iter().map(|c| c.to_string()).collect(),
            rows,
            ..Default::default()
        };
        let before = t(&["class", "area"], vec![vec![1.0, 10.0], vec![2.0, f64::NAN]]);
        let now = t(&["area", "class", "edge"], vec![vec![12.0, 1.0, 3.0], vec![f64::NAN, 2.0, 4.0]]);
        assert!(!cell_differs(&before, &now, 0, Some(0), "class"), "the same cell, the columns in another order");
        assert!(cell_differs(&before, &now, 0, Some(0), "area"));
        assert!(!cell_differs(&before, &now, 1, Some(1), "area"), "no data on both sides");
        assert!(cell_differs(&now, &before, 0, Some(0), "edge"), "a column only one has");
        assert!(!cell_differs(&before, &now, 5, None, "area"), "a row neither has");
        assert!(cell_differs(&before, &now, 0, None, "class"), "a row the other has not");
    }

    #[test]
    fn table_rows_match_by_a_key() {
        let t = |columns: &[&str], rows: Vec<Vec<f64>>| terraflux_ops::Table {
            columns: columns.iter().map(|c| c.to_string()).collect(),
            rows,
            ..Default::default()
        };
        // a class taken away and one added, the rows in another order: matched by class, not by place
        let before = t(&["area", "class"], vec![vec![10.0, 1.0], vec![20.0, 2.0], vec![30.0, 3.0]]);
        let now = t(&["class", "area"], vec![vec![3.0, 30.0], vec![1.0, 12.0], vec![4.0, 5.0]]);
        assert_eq!(key_column(&before, &now).as_deref(), Some("class"));
        assert_eq!(matched_rows(&before, &now, Some("class")), [Some(1), None, Some(0)]);
        assert_eq!(matched_rows(&now, &before, Some("class")), [Some(2), Some(0), None]);
        let m = matched_rows(&before, &now, Some("class"));
        assert!(cell_differs(&before, &now, 0, m[0], "area"), "class 1's area changed");
        assert!(!cell_differs(&before, &now, 2, m[2], "area"), "class 3's did not, in another place");
        // without a key, by place
        assert_eq!(matched_rows(&before, &t(&["class"], vec![vec![9.0]]), None), [Some(0), None, None]);
        // an id named so comes before a column of whole numbers met first
        let a = t(&["count", "id"], vec![vec![5.0, 1.0], vec![6.0, 2.0]]);
        assert_eq!(key_column(&a, &a).as_deref(), Some("id"));
        // not keys: fractions, a value twice, a value missing, no value in common
        let frac = t(&["x"], vec![vec![0.5], vec![1.0]]);
        let twice = t(&["x"], vec![vec![1.0], vec![1.0]]);
        let missing = t(&["x"], vec![vec![1.0], vec![f64::NAN]]);
        let other = t(&["x"], vec![vec![7.0], vec![8.0]]);
        for (k, b) in [&frac, &twice, &missing, &other].into_iter().enumerate() {
            let a = t(&["x"], vec![vec![1.0], vec![2.0]]);
            assert_eq!(key_column(&a, b), None, "{k}");
        }
        // names of a column are keys too, matched by name though their numbers differ
        let mut a = t(&["layer", "n"], vec![vec![1.0, 3.0], vec![2.0, 4.0]]);
        a.labels.insert("layer".into(), vec!["forest".into(), "crop".into()]);
        let mut b = t(&["layer", "n"], vec![vec![1.0, 4.0]]);
        b.labels.insert("layer".into(), vec!["crop".into()]);
        assert_eq!(key_column(&a, &b).as_deref(), Some("layer"));
        assert_eq!(matched_rows(&a, &b, Some("layer")), [None, Some(0)]);
    }
}
