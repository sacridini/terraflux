//! Computers that work together, without knowing what a coordinator is: this computer's batches run on its own
//! pool (a coordinator of the application's, with workers of this computer), which other computers may join
//! when it is shared, given its code; and this computer may be lent to another's, by typing the other's code.
//! Everything goes on the local network (the coordinator found by its beacons), encrypted, and only computers
//! given the code take part.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{RichText, Ui};
use terraflux_dist::discover::hostname;
use terraflux_dist::pool::{Lender, Pool};
use terraflux_dist::proto::WorkerState;
use terraflux_dist::secure::Code;

use crate::app::accent_button;
use crate::theme;

/// The cache of the data the workers fetch.
pub fn cache() -> PathBuf {
    std::env::temp_dir().join("terraflux-cache")
}

/// The pool's folder (its jobs, its data, its certificate).
fn pool_dir() -> PathBuf {
    crate::settings::data_dir().join("pool")
}

/// The pool's code, made once and kept in the settings.
fn pool_code() -> Code {
    // (read and made under the settings' lock: two pools started at once keep the same code)
    let mut code = None;
    crate::settings::update(|s| {
        let c = s.share_code.as_deref().and_then(|c| Code::parse(c).ok()).unwrap_or_else(Code::generate);
        s.share_code = Some(c.to_string());
        code = Some(c);
    });
    code.expect("the settings' update runs its closure")
}

/// Whether the application starts sharing and lending as its settings say (tests start them by hand, on
/// this computer only).
pub static AUTOSTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The pool and the lending of this computer.
#[derive(Default)]
pub struct Computers {
    pub pool: Option<Pool>,
    /// The pool's folder, when not the user's (tests).
    pub dir: Option<PathBuf>,
    /// Where a shared pool listens and the port of the beacons, when not every network and 7701 (tests keep
    /// to this computer).
    pub network: Option<(std::net::IpAddr, u16)>,
    pub lender: Option<Lender>,
    pub error: Option<String>,
    /// The code being typed to lend this computer.
    typed: String,
    /// The workers of the pool, asked again every second.
    seen: Option<(Instant, Vec<WorkerState>)>,
    /// A cluster being added, and what the checks of the clusters said (by name; checked in threads).
    draft: Option<Draft>,
    checks: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, String>>>,
    /// The server more cloud machines work for, and its address on the provider's network.
    cloud_on: Option<String>,
    cloud_at: String,
}

/// A cluster or server being added, as typed.
#[derive(Debug, Clone)]
struct Draft {
    name: String,
    host: String,
    ssh_port: String,
    program: String,
    slurm: bool,
    workers: usize,
    nodes: usize,
    cpus: usize,
    per_node: usize,
    time: String,
    partition: String,
    account: String,
}

impl Default for Draft {
    fn default() -> Draft {
        Draft {
            name: String::new(),
            host: String::new(),
            ssh_port: String::new(),
            program: String::new(),
            slurm: false,
            workers: 4,
            nodes: 2,
            cpus: 16,
            per_node: 1,
            time: "04:00:00".into(),
            partition: String::new(),
            account: String::new(),
        }
    }
}

impl Computers {
    /// As the settings say: the pool started when shared (others may be waiting to join it), the computer lent.
    pub fn new() -> Computers {
        let st = crate::settings::get();
        let mut c = Computers { typed: st.lend_code.clone(), ..Default::default() };
        if !AUTOSTART.load(std::sync::atomic::Ordering::Relaxed) {
            return c;
        }
        if st.share
            && let Err(e) = c.pool(0)
        {
            c.error = Some(e);
        }
        if st.lend {
            c.lend();
        }
        c
    }

    /// The pool (started if it is not), with `workers` workers of this computer for now when more are asked.
    pub fn pool(&mut self, workers: usize) -> Result<&mut Pool, String> {
        if self.pool.is_none() {
            let shared = crate::settings::get().share;
            let dir = self.dir.clone().unwrap_or_else(pool_dir);
            let p = match self.network {
                None => Pool::start(dir, cache(), pool_code(), shared, workers).map_err(|e| e.to_string())?,
                Some((ip, port)) => {
                    let mut p = Pool::start(dir, cache(), pool_code(), false, workers)
                        .and_then(|p| p.with_network(ip, 0, port))
                        .map_err(|e| e.to_string())?;
                    p.set_shared(shared).map_err(|e| e.to_string())?;
                    p
                }
            };
            self.pool = Some(p);
        }
        let p = self.pool.as_mut().unwrap();
        if workers > 0 {
            p.set_workers(workers);
        }
        Ok(p)
    }

    /// Lend this computer to the code typed (in the settings).
    pub fn lend(&mut self) {
        let st = crate::settings::get();
        self.lender = None;
        match Code::parse(&st.lend_code) {
            Ok(code) => {
                let threads = st.lend_threads.unwrap_or_else(|| (terraflux_ops::threads::most() / 2).max(1));
                let idle = st.lend_idle.map(|m| Duration::from_secs_f64(m * 60.0));
                let on = match self.network {
                    Some((ip, port)) => std::net::SocketAddr::new(ip, port),
                    None => terraflux_dist::discover::everywhere(),
                };
                match Lender::start(code, cache(), threads, idle, on) {
                    Ok(l) => {
                        self.lender = Some(l);
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// The workers of the pool now (asked at most every second).
    pub fn workers(&mut self) -> Vec<WorkerState> {
        let Some(p) = &self.pool else { return Vec::new() };
        if self.seen.as_ref().is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(1)) {
            self.seen = Some((Instant::now(), p.workers()));
        }
        self.seen.as_ref().map(|(_, w)| w.clone()).unwrap_or_default()
    }

    /// The pool's address and code when other computers work for it now (a run's tiles and feature groups go to
    /// them); `None` otherwise, and the run stays on this computer.
    pub fn cluster(&mut self) -> Option<(String, Code)> {
        if self.helpers().is_empty() {
            return None;
        }
        let p = self.pool.as_ref()?;
        Some((p.url(), p.code().clone()))
    }

    /// The other computers working for the pool now.
    pub fn helpers(&mut self) -> Vec<WorkerState> {
        let me = format!("{} ", hostname());
        self.workers().into_iter().filter(|w| !w.name.starts_with(&me) || w.name.len() <= me.len()).collect()
    }
}

/// The pane of the computers.
pub fn pane(ui: &mut Ui, c: &mut Computers) {
    egui::ScrollArea::vertical().id_salt("computers pane").show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            share_ui(ui, c);
            ui.add_space(12.0);
            lend_ui(ui, c);
            ui.add_space(12.0);
            clusters_ui(ui, c);
            ui.add_space(12.0);
            cloud_ui(ui, c);
            if let Some(e) = &c.error {
                ui.add_space(6.0);
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        });
    });
}

fn share_ui(ui: &mut Ui, c: &mut Computers) {
    theme::section(ui, t!("Other computers help this one"));
    ui.label(
        RichText::new(t!(
            "The runs of \"Many runs\" also go to the computers of this network given this computer's code. Each \
             gets the model and its data once; the results come back here."
        ))
        .weak(),
    );
    let mut share = crate::settings::get().share;
    if ui.checkbox(&mut share, t!("Let other computers help")).changed() {
        crate::settings::update(|s| s.share = share);
        let workers = c.pool.as_ref().map_or(0, |p| p.local_workers());
        match c.pool(workers) {
            Ok(p) => {
                if let Err(e) = p.set_shared(share) {
                    c.error = Some(e.to_string());
                }
            }
            Err(e) => c.error = Some(e),
        }
    }
    if !share {
        return;
    }
    let code = pool_code();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(t!("This computer's code:"));
        ui.label(RichText::new(code.to_string()).monospace().size(22.0).strong().color(theme::accent()));
        if ui.small_button(t!("Copy")).clicked() {
            ui.ctx().copy_text(code.to_string());
        }
        if ui.small_button(t!("New code")).on_hover_text(t!("the computers given the old code stop helping")).clicked()
        {
            let new = Code::generate();
            crate::settings::update(|s| s.share_code = Some(new.to_string()));
            if let Some(p) = &mut c.pool
                && let Err(e) = p.set_code(new)
            {
                c.error = Some(e.to_string());
            }
        }
    });
    ui.label(
        RichText::new(t!(
            "On each computer that helps: open Terraflux, Computers, \"Lend this computer\", and type {code}. Or, \
             without the window: terraflux worker --code {code}",
            code
        ))
        .weak()
        .size(11.0),
    );
    if let Some(p) = &c.pool {
        ui.label(RichText::new(t!("listening on the port {port}", port = p.port())).weak().size(11.0));
    }
    let helpers = c.helpers();
    ui.add_space(4.0);
    if helpers.is_empty() {
        ui.label(RichText::new(t!("No other computer yet.")).weak());
    } else {
        egui::Grid::new("helpers").striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
            for h in ["computer", "threads", "runs done", ""] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for w in &helpers {
                ui.label(&w.name);
                ui.label(w.threads.to_string());
                ui.label(w.done.to_string());
                ui.label(RichText::new(if w.task.is_empty() { "waiting" } else { "running" }).weak());
                ui.end_row();
            }
        });
    }
}

fn lend_ui(ui: &mut Ui, c: &mut Computers) {
    theme::section(ui, t!("This computer helps another"));
    ui.label(
        RichText::new(t!("Type the code another computer shows (its Computers pane): this one runs some of its runs."))
            .weak(),
    );
    let mut st = crate::settings::get();
    let before = st.clone();
    let mut now = false;
    ui.horizontal(|ui| {
        let label = ui.label(t!("Code"));
        let resp = ui
            .add(egui::TextEdit::singleline(&mut c.typed).hint_text(t!("K7QM-2XPA-9DTE")).desired_width(160.0))
            .labelled_by(label.id);
        let valid = Code::parse(&c.typed).is_ok();
        if !c.typed.is_empty() && !valid && !resp.has_focus() {
            ui.label(RichText::new(t!("12 letters and digits")).color(ui.visuals().warn_fg_color));
        }
        let lending = c.lender.is_some();
        let label = if lending { "Stop lending" } else { "Lend this computer" };
        if ui.add_enabled(valid || lending, accent_button(label, valid && !lending)).clicked() {
            if lending {
                c.lender = None;
                st.lend = false;
            } else {
                st.lend = true;
                st.lend_code = c.typed.trim().to_string();
                now = true;
            }
        }
    });
    let most = terraflux_ops::threads::most();
    ui.horizontal(|ui| {
        ui.label(t!("Threads it uses"));
        let mut n = st.lend_threads.unwrap_or((most / 2).max(1)).clamp(1, most);
        if ui.add(egui::Slider::new(&mut n, 1..=most)).changed() {
            st.lend_threads = Some(n);
        }
    });
    let knows = terraflux_dist::idle::seconds().is_some();
    ui.add_enabled_ui(knows, |ui| {
        ui.horizontal(|ui| {
            let mut away = st.lend_idle.is_some();
            ui.checkbox(&mut away, t!("Only when nobody uses this computer for"))
                .on_disabled_hover_text(t!("this system does not tell when its user is away"));
            let mut m = st.lend_idle.unwrap_or(10.0);
            ui.add_enabled(away, egui::DragValue::new(&mut m).range(1.0..=240.0).suffix(" min"));
            st.lend_idle = away.then_some(m);
        });
    });
    let restart = now
        || (st.lend
            && (st.lend_code != before.lend_code
                || st.lend_threads != before.lend_threads
                || st.lend_idle != before.lend_idle));
    if st != before {
        // (only the lending's: the rest may have changed meanwhile, the pool's code made in another thread)
        crate::settings::update(|s| {
            s.lend = st.lend;
            s.lend_code.clone_from(&st.lend_code);
            s.lend_threads = st.lend_threads;
            s.lend_idle = st.lend_idle;
        });
    }
    if restart {
        c.lend();
    }
    if let Some(l) = &c.lender {
        let s = l.status();
        let paused = l.paused.load(std::sync::atomic::Ordering::Relaxed);
        ui.horizontal(|ui| {
            let text = match (&s.coordinator, &s.note) {
                (_, Some(n)) => n.clone(),
                (Some(at), None) => format!(
                    "working for the computer at {at}: {} runs done{}",
                    s.done,
                    if s.task.is_some() { ", one running" } else { "" }
                ),
                (None, None) => "starting".into(),
            };
            ui.label(RichText::new(text).color(theme::accent()));
            if ui.button(if paused { "Go on" } else { "Pause" }).clicked() {
                l.paused.store(!paused, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }
}

fn clusters_ui(ui: &mut Ui, c: &mut Computers) {
    use terraflux_dist::remote::{self, Cluster, Profile, Scheduler};
    theme::section(ui, t!("Clusters and servers"));
    ui.label(
        RichText::new(t!(
            "A cluster or a server reached by SSH (with a key, no password asked), with Terraflux of this version: \
             \"Many runs\" may run there (Run on). Terraflux is started there for each batch and stopped after it."
        ))
        .weak(),
    );
    let dir = crate::settings::data_dir();
    let mut all = remote::load(&dir);
    let mut remove = None;
    if !all.is_empty() {
        egui::Grid::new("clusters").striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
            for p in &all {
                ui.label(RichText::new(&p.name).strong());
                ui.label(RichText::new(&p.host).monospace());
                ui.label(match &p.scheduler {
                    Scheduler::Host { workers } => format!("{workers} runs at once"),
                    Scheduler::Slurm { nodes, cpus, time, .. } => {
                        format!("Slurm: {nodes} nodes x {cpus} threads, {time}")
                    }
                });
                if ui.small_button(t!("Check")).on_hover_text(t!("SSH and Terraflux's version there")).clicked() {
                    let (p, checks) = (p.clone(), c.checks.clone());
                    checks.lock().unwrap().insert(p.name.clone(), "checking...".into());
                    std::thread::spawn(move || {
                        let cl = Cluster::new(p.clone());
                        let said = match cl.program() {
                            Ok((path, v)) if v == terraflux_dist::coordinator::VERSION => {
                                format!("ready: Terraflux {v} ({path})")
                            }
                            Ok((_, v)) => format!(
                                "Terraflux {v} there, {} here: install the same version",
                                terraflux_dist::coordinator::VERSION
                            ),
                            Err(e) => e.to_string(),
                        };
                        checks.lock().unwrap().insert(p.name, said);
                    });
                }
                if ui.small_button("x").on_hover_text(t!("forget it")).clicked() {
                    remove = Some(p.name.clone());
                }
                ui.label(RichText::new(c.checks.lock().unwrap().get(&p.name).cloned().unwrap_or_default()).weak());
                ui.end_row();
            }
        });
    }
    if let Some(n) = remove {
        all.retain(|p| p.name != n);
        if let Err(e) = remote::save(&dir, &all) {
            c.error = Some(e.to_string());
        }
    }
    let Some(d) = &mut c.draft else {
        if ui.button(t!("Add a cluster or server...")).clicked() {
            c.draft = Some(Draft::default());
        }
        return;
    };
    let mut done = None;
    egui::Frame::new().fill(ui.visuals().faint_bg_color).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        egui::Grid::new("cluster draft").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(t!("Name"));
            ui.add(egui::TextEdit::singleline(&mut d.name).hint_text(t!("hpc")).desired_width(160.0));
            ui.end_row();
            ui.label(t!("User and host"));
            ui.add(egui::TextEdit::singleline(&mut d.host).hint_text("me@login.cluster.edu").desired_width(220.0));
            ui.end_row();
            ui.label(t!("SSH port"));
            ui.add(egui::TextEdit::singleline(&mut d.ssh_port).hint_text("22").desired_width(60.0));
            ui.end_row();
            ui.label(t!("Terraflux there"));
            ui.add(
                egui::TextEdit::singleline(&mut d.program)
                    .hint_text(t!("terraflux (on its PATH)"))
                    .desired_width(220.0),
            );
            ui.end_row();
            ui.label(t!("Where the runs go"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.slurm, false, t!("the host itself"));
                ui.radio_value(&mut d.slurm, true, t!("the nodes of a Slurm allocation"));
            });
            ui.end_row();
            if d.slurm {
                ui.label(t!("Nodes"));
                ui.add(egui::DragValue::new(&mut d.nodes).range(1..=10_000));
                ui.end_row();
                ui.label(t!("Threads per node"));
                ui.add(egui::DragValue::new(&mut d.cpus).range(1..=1024));
                ui.end_row();
                ui.label(t!("Runs at once per node"));
                ui.add(egui::DragValue::new(&mut d.per_node).range(1..=1024));
                ui.end_row();
                ui.label(t!("Time"));
                ui.add(egui::TextEdit::singleline(&mut d.time).desired_width(90.0));
                ui.end_row();
                ui.label(t!("Partition"));
                ui.add(egui::TextEdit::singleline(&mut d.partition).hint_text(t!("the default")).desired_width(120.0));
                ui.end_row();
                ui.label(t!("Account"));
                ui.add(egui::TextEdit::singleline(&mut d.account).hint_text(t!("none")).desired_width(120.0));
                ui.end_row();
            } else {
                ui.label(t!("Runs at once"));
                ui.add(egui::DragValue::new(&mut d.workers).range(1..=1024));
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            let ok = !d.name.trim().is_empty() && !d.host.trim().is_empty();
            if ui.add_enabled(ok, accent_button("Save", ok)).clicked() {
                done = Some(true);
            }
            if ui.button(t!("Cancel")).clicked() {
                done = Some(false);
            }
        });
    });
    match done {
        Some(true) => {
            let d = c.draft.take().unwrap();
            let some = |t: &str| (!t.trim().is_empty()).then(|| t.trim().to_string());
            let scheduler = if d.slurm {
                Scheduler::Slurm {
                    partition: some(&d.partition),
                    account: some(&d.account),
                    time: d.time.trim().to_string(),
                    nodes: d.nodes,
                    cpus: d.cpus,
                    workers: d.per_node,
                }
            } else {
                Scheduler::Host { workers: d.workers }
            };
            let mut p = Profile::new(d.name.trim(), d.host.trim(), scheduler);
            p.ssh_port = d.ssh_port.trim().parse().ok();
            p.program = some(&d.program);
            all.retain(|x| x.name != p.name);
            all.push(p);
            if let Err(e) = remote::save(&dir, &all) {
                c.error = Some(e.to_string());
            }
        }
        Some(false) => c.draft = None,
        None => {}
    }
}

fn cloud_ui(ui: &mut Ui, c: &mut Computers) {
    use terraflux_dist::cloud::{Role, package_url, user_data};
    theme::section(ui, t!("Machines rented in the cloud"));
    ui.label(
        RichText::new(
            t!("At any provider (AWS, Google Cloud, Azure, DigitalOcean, Hetzner...): create a Linux machine and paste this \
             script as its \"user data\" (cloud-init); it installs Terraflux. Then add it above as a server (its \
             address, the user the provider gives) and choose it in Run on."),
        )
        .weak(),
    );
    let url = package_url(terraflux_dist::coordinator::VERSION);
    if ui.button(t!("Copy the server's script")).clicked() {
        ui.ctx().copy_text(user_data(&Role::Server, &url));
    }
    let servers = terraflux_dist::remote::load(&crate::settings::data_dir());
    if servers.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(t!(
            "More machines working for a server: the server's address on the provider's network (its private IP; the \
             provider's firewall must let them reach its port)."
        ))
        .weak(),
    );
    ui.horizontal(|ui| {
        let shown = c.cloud_on.clone().unwrap_or_else(|| "a server".into());
        egui::ComboBox::from_id_salt("cloud server").selected_text(shown).show_ui(ui, |ui| {
            for p in &servers {
                ui.selectable_value(&mut c.cloud_on, Some(p.name.clone()), &p.name);
            }
        });
        ui.add(egui::TextEdit::singleline(&mut c.cloud_at).hint_text("10.0.0.5").desired_width(120.0));
        let server = servers.iter().find(|p| Some(&p.name) == c.cloud_on.as_ref());
        let ok = server.is_some() && !c.cloud_at.trim().is_empty();
        if ui.add_enabled(ok, egui::Button::new(t!("Copy a worker's script"))).clicked()
            && let Some(p) = server
        {
            let role = Role::Worker {
                coordinator: format!("{}:{}", c.cloud_at.trim(), p.port),
                code: p.code.clone(),
                threads: None,
            };
            ui.ctx().copy_text(user_data(&role, &url));
        }
        if let Some(p) = server {
            ui.label(RichText::new(t!("port {port}", port = p.port)).weak());
        }
    });
}
