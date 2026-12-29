//! The QGIS plugin put into QGIS's profiles, checked and repaired (`terraflux qgis`, the application's window and
//! the plugin's own Repair button all come here). What goes into a profile is a thin loader (`qgis/terraflux` of the
//! repository, built into the program): the tools themselves stay with Terraflux and are always of its version.
//! Only the plugin's own folder of a profile is ever changed: not QGIS's settings, which it writes again on closing;
//! whoever uses it ticks the plugin once in QGIS's plugin manager.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use egui::RichText;
use serde::Serialize;

/// The loader's files.
const LOADER: [(&str, &[u8]); 6] = [
    ("__init__.py", include_bytes!("../../../qgis/terraflux/__init__.py")),
    ("icon.svg", include_bytes!("../../../qgis/terraflux/icon.svg")),
    ("locate.py", include_bytes!("../../../qgis/terraflux/locate.py")),
    ("metadata.txt", include_bytes!("../../../qgis/terraflux/metadata.txt")),
    ("plugin.py", include_bytes!("../../../qgis/terraflux/plugin.py")),
    ("words.py", include_bytes!("../../../qgis/terraflux/words.py")),
];
/// The loader's file with the path of the terraflux that put it there.
const PROGRAM: &str = "program.txt";
/// The plugin's folder in a profile's `python/plugins`.
const FOLDER: &str = "terraflux";
/// What the metadata of a plugin of ours says.
const OURS: &str = "https://github.com/sacridini/terraflux";
const ABSENT: &str = "The plugin is not in this profile.";
/// How to switch the plugin on, said wherever it was just put.
pub const ENABLE: &str = "In QGIS (closed and opened again if it is open), tick Terraflux in Plugins > Manage and \
                          Install Plugins > Installed. Its tools are then in the Processing toolbox.";

/// Where to work: the terraflux the plugin is to use, and the folders that hold `QGIS3` and `QGIS4`.
#[derive(Clone, Debug)]
pub struct Place {
    pub program: PathBuf,
    pub roots: Vec<PathBuf>,
}

/// A profile of QGIS.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// QGIS's generation (3, 4).
    pub qgis: u8,
    pub name: String,
    pub dir: PathBuf,
}

/// How something checked is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Good,
    /// Something for the person to do, or to know.
    Note,
    Wrong,
}

/// Something checked: what it is, how it is, why (a sentence), and whether [`repair`] puts it right.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Check {
    pub what: String,
    pub state: State,
    pub why: String,
    pub repair: bool,
}

impl Check {
    fn new(what: impl Into<String>, state: State, why: impl Into<String>, repair: bool) -> Check {
        Check { what: what.into(), state, why: why.into(), repair }
    }
}

/// How the plugin is in a profile.
#[derive(Clone, Debug, PartialEq)]
enum Found {
    None,
    /// The loader of this Terraflux, whole.
    Same,
    /// Ours, of another version, changed or with files missing.
    Other,
    /// A link (of someone who develops the plugin): left as it is.
    Link,
    /// A folder of that name that is not ours: never touched.
    Foreign,
}

impl Place {
    /// This program and the user's QGIS profiles (`TERRAFLUX_QGIS_PROFILES` names another folder of them).
    pub fn here() -> Place {
        let program = std::env::current_exe().unwrap_or_else(|_| "terraflux".into());
        let roots = match std::env::var_os("TERRAFLUX_QGIS_PROFILES") {
            Some(d) => vec![PathBuf::from(d)],
            None => roots(),
        };
        Place { program, roots }
    }

    /// The profiles found, by QGIS's generation and name.
    pub fn profiles(&self) -> Vec<Profile> {
        let mut out = Vec::new();
        for root in &self.roots {
            for qgis in [3u8, 4] {
                let Ok(dirs) = std::fs::read_dir(root.join(format!("QGIS{qgis}")).join("profiles")) else { continue };
                let mut found: Vec<Profile> = dirs
                    .filter_map(|d| d.ok())
                    .filter(|d| d.path().is_dir())
                    .map(|d| Profile { qgis, name: d.file_name().to_string_lossy().into_owned(), dir: d.path() })
                    .collect();
                found.sort_by(|a, b| a.name.cmp(&b.name));
                out.extend(found);
            }
        }
        out
    }
}

/// The folders that hold QGIS's `QGIS3` and `QGIS4` for this user (on Linux also those of the Flatpak).
fn roots() -> Vec<PathBuf> {
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(windows) {
        return var("APPDATA").map(|d| d.join("QGIS")).into_iter().collect();
    }
    let Some(home) = var("HOME") else { return Vec::new() };
    if cfg!(target_os = "macos") {
        return vec![home.join("Library/Application Support/QGIS")];
    }
    vec![
        var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")).join("QGIS"),
        home.join(".var/app/org.qgis.qgis/data/QGIS"),
    ]
}

impl Profile {
    fn plugins(&self) -> PathBuf {
        self.dir.join("python").join("plugins")
    }

    fn folder(&self) -> PathBuf {
        self.plugins().join(FOLDER)
    }

    /// How a message calls it.
    pub fn title(&self) -> String {
        format!("QGIS {}, profile {}", self.qgis, self.name)
    }

    fn found(&self) -> Found {
        let dir = self.folder();
        let Ok(at) = std::fs::symlink_metadata(&dir) else { return Found::None };
        if at.file_type().is_symlink() {
            return Found::Link;
        }
        if !at.is_dir() {
            return Found::Foreign;
        }
        match std::fs::read_to_string(dir.join("metadata.txt")) {
            Ok(m) if !m.contains(OURS) => return Found::Foreign,
            Ok(_) => {}
            // (without its metadata it is ours only when nothing else is in it)
            Err(_) if !only_ours(&dir) => return Found::Foreign,
            Err(_) => {}
        }
        let same = LOADER.iter().all(|(name, bytes)| std::fs::read(dir.join(name)).is_ok_and(|b| b == *bytes));
        if same { Found::Same } else { Found::Other }
    }

    /// Whether the plugin is ticked in QGIS's plugin manager; none when QGIS has not written its settings yet.
    fn enabled(&self) -> Option<bool> {
        let ini = std::fs::read(self.dir.join("QGIS").join(format!("QGIS{}.ini", self.qgis))).ok()?;
        let mut here = false;
        for line in String::from_utf8_lossy(&ini).lines().map(str::trim) {
            if line.starts_with('[') {
                here = line == "[PythonPlugins]";
            } else if here
                && let Some((k, v)) = line.split_once('=')
                && k.trim() == FOLDER
            {
                return Some(v.trim() == "true");
            }
        }
        Some(false)
    }

    /// The terraflux the loader was told to use.
    fn program(&self) -> Option<PathBuf> {
        let t = std::fs::read_to_string(self.folder().join(PROGRAM)).ok()?;
        Some(PathBuf::from(t.trim())).filter(|p| !p.as_os_str().is_empty())
    }

    /// Other folders of plugins that say they are Terraflux (unpacked by hand under another name).
    fn doubles(&self) -> Vec<PathBuf> {
        let Ok(dirs) = std::fs::read_dir(self.plugins()) else { return Vec::new() };
        dirs.filter_map(|d| d.ok().map(|d| d.path()))
            .filter(|d| d.file_name().is_some_and(|n| n != FOLDER))
            .filter(|d| std::fs::read_to_string(d.join("metadata.txt")).is_ok_and(|m| m.contains(OURS)))
            .collect()
    }

    /// Puts the loader in the profile, over an older or a broken one.
    pub fn install(&self, program: &Path) -> Result<(), String> {
        let dir = self.folder();
        match self.found() {
            Found::Link => return Err(format!("{} is a link: left as it is", dir.display())),
            Found::Foreign => return Err(format!("{} is not Terraflux's plugin: left as it is", dir.display())),
            Found::None | Found::Same | Found::Other => {}
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let program = program.to_string_lossy();
        for (name, bytes) in LOADER.iter().copied().chain([(PROGRAM, program.as_bytes())]) {
            let (file, new) = (dir.join(name), dir.join(format!("{name}.new")));
            std::fs::write(&new, bytes)
                .and_then(|()| std::fs::rename(&new, &file))
                .map_err(|e| format!("{}: {e}", file.display()))?;
        }
        Ok(())
    }

    /// Takes the loader out of the profile: its files, and its folder when nothing else is in it. Whether there was
    /// one.
    pub fn uninstall(&self) -> Result<bool, String> {
        if !matches!(self.found(), Found::Same | Found::Other) {
            return Ok(false);
        }
        let dir = self.folder();
        let gone = |r: std::io::Result<()>, p: &Path| match r {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", p.display())),
            _ => Ok(()),
        };
        for name in LOADER.iter().map(|(n, _)| *n).chain([PROGRAM]) {
            let f = dir.join(name);
            gone(std::fs::remove_file(&f), &f)?;
        }
        // (what Python compiled of them)
        let cache = dir.join("__pycache__");
        gone(std::fs::remove_dir_all(&cache), &cache)?;
        let _ = std::fs::remove_dir(&dir);
        Ok(true)
    }

    fn check(&self, program: &Path) -> Vec<Check> {
        let what = self.title();
        let mut out = Vec::new();
        match self.found() {
            Found::None => out.push(Check::new(&what, State::Wrong, ABSENT, true)),
            Found::Link => {
                let to = std::fs::read_link(self.folder()).unwrap_or_default();
                let why = format!("The plugin is a link to {}: left as it is.", to.display());
                out.push(Check::new(&what, State::Note, why, false));
            }
            Found::Foreign => out.push(Check::new(
                &what,
                State::Wrong,
                format!("{} is of another plugin: move it elsewhere, then repair.", self.folder().display()),
                false,
            )),
            Found::Other => out.push(Check::new(
                &what,
                State::Wrong,
                "The plugin is of another version of Terraflux, was changed or lacks files.",
                true,
            )),
            Found::Same => {
                let (state, why, repair) = match self.program() {
                    Some(p) if !p.is_file() => (
                        State::Wrong,
                        format!("The plugin looks for Terraflux at {}, which is gone.", p.display()),
                        true,
                    ),
                    Some(p) if !same_file(&p, program) => {
                        (State::Wrong, format!("The plugin uses another Terraflux, {}.", p.display()), true)
                    }
                    None => (State::Wrong, "The plugin does not know where Terraflux is.".to_string(), true),
                    Some(_) if self.enabled() == Some(true) => {
                        (State::Good, "The plugin is installed and on.".to_string(), false)
                    }
                    Some(_) => (State::Note, format!("The plugin is installed, but not on yet. {ENABLE}"), false),
                };
                out.push(Check::new(&what, state, why, repair));
            }
        }
        for d in self.doubles() {
            let why = format!("A second copy of the plugin is in {}: remove it in QGIS's plugin manager.", d.display());
            out.push(Check::new(&what, State::Wrong, why, false));
        }
        out
    }
}

/// Whether a folder has nothing but files of the loader.
fn only_ours(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|files| {
        files.filter_map(|f| f.ok()).all(|f| {
            let n = f.file_name().to_string_lossy().into_owned();
            let n = n.strip_suffix(".new").unwrap_or(&n);
            n == "__pycache__" || n == PROGRAM || LOADER.iter().any(|(l, _)| *l == n)
        })
    })
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The folder of the tools that come with a program (as the loader's `locate.py` looks for it).
fn tools_of(program: &Path) -> Option<PathBuf> {
    let program = program.canonicalize().ok()?;
    let here = program.parent()?;
    let up = here.parent().unwrap_or(here);
    [here.join("qgis"), up.join("Resources/qgis"), up.join("share/terraflux/qgis")]
        .into_iter()
        .chain(std::env::var_os("TERRAFLUX_QGIS_TOOLS").map(PathBuf::from))
        .find(|d| d.join("terraflux_processing/__init__.py").is_file())
}

/// A small model run by the program, as the plugin runs it: why it failed, if it did.
fn try_run(program: &Path) -> Result<(), String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("terraflux-qgis-check-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let model = "format = \"terraflux/1\"\n[[nodes]]\nid = \"map\"\nop = \"nlm.random\"\n\
                 params = { rows = 20, columns = 20, seed = 1 }\n[outputs.map]\nfrom = \"map.map\"\n";
    let run = || {
        std::fs::write(dir.join("check.toml"), model).map_err(|e| e.to_string())?;
        let mut c = std::process::Command::new(program);
        c.args(["run", "check.toml", "-o", "out", "--no-journal", "--messages", "json"]).current_dir(&dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // (no console window)
        }
        let out = c.stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
        if out.status.success() && dir.join("out/map.tif").is_file() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        Err(said.lines().last().unwrap_or("it ended without a word").to_string())
    };
    let r = run();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// Everything the plugin needs, checked; nothing is changed.
pub fn status(place: &Place) -> Vec<Check> {
    let program = &place.program;
    let mut out = Vec::new();
    let v = env!("CARGO_PKG_VERSION");
    out.push(match try_run(program) {
        Ok(()) => {
            Check::new("Terraflux", State::Good, format!("Terraflux {v} runs a model ({}).", program.display()), false)
        }
        Err(e) => {
            Check::new("Terraflux", State::Wrong, format!("{} did not run a model: {e}", program.display()), false)
        }
    });
    out.push(match tools_of(program) {
        Some(d) => Check::new("QGIS tools", State::Good, format!("The tools are in {}.", d.display()), false),
        None => Check::new(
            "QGIS tools",
            State::Wrong,
            format!("This Terraflux came without its QGIS tools: install it again from {OURS}/releases/latest."),
            false,
        ),
    });
    let profiles = place.profiles();
    if profiles.is_empty() {
        let why = "No profile of QGIS 3 or 4 was found: open QGIS once, then come back.";
        out.push(Check::new("QGIS", State::Wrong, why, false));
    }
    out.extend(profiles.iter().flat_map(|p| p.check(program)));
    out
}

/// Puts right what [`status`] finds and can be: the plugin whole, of this version and using this Terraflux in every
/// profile. What there is to tell then, a profile that could not be changed included.
pub fn repair(place: &Place) -> Vec<Check> {
    let mut failed = Vec::new();
    for p in place.profiles() {
        if p.check(&place.program).iter().any(|c| c.repair)
            && let Err(e) = p.install(&place.program)
        {
            failed.push(Check::new(p.title(), State::Wrong, e, false));
        }
    }
    let mut out = status(place);
    out.extend(failed);
    out
}

/// Whether there is a QGIS here and none of its profiles has the plugin: then the application offers it.
pub fn missing(place: &Place) -> bool {
    let p = place.profiles();
    !p.is_empty() && p.iter().all(|p| p.found() == Found::None)
}

/// Whether the application should offer the plugin: [`missing`], and this Terraflux has the tools (one built from
/// the source has not).
pub fn offered(place: &Place) -> bool {
    tools_of(&place.program).is_some() && missing(place)
}

/// The window of the plugin: what was checked, and the buttons that put it right or take it out.
#[derive(Default)]
pub struct Window {
    pub open: bool,
    /// The plugin offered in a corner, until answered.
    pub offer: bool,
    /// Where it works: [`Place::here`], but for the tests.
    pub place: Option<Place>,
    /// What was checked last.
    pub checks: Option<Vec<Check>>,
    job: Option<Receiver<Vec<Check>>>,
    /// The last thing asked for, told above the checks.
    said: Option<String>,
}

impl Window {
    /// Opened, its checks made anew.
    pub fn show(&mut self) {
        *self = Window { open: true, place: self.place.take(), ..Default::default() };
    }

    fn start(&mut self, ctx: &egui::Context, work: impl FnOnce(&Place) -> Vec<Check> + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let place = self.place.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work(&place.unwrap_or_else(Place::here)));
            ctx.request_repaint();
        });
        self.job = Some(rx);
    }

    /// The offer: a small window in the corner, answered once.
    fn offer_ui(&mut self, ctx: &egui::Context) {
        let mut answer = None;
        egui::Window::new(t!("QGIS is on this computer"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0])
            .default_width(330.0)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(t!(
                    "Add Terraflux's tools to QGIS's Processing toolbox? They run in QGIS, computed by Terraflux."
                ));
                ui.label(
                    RichText::new(t!("Help > QGIS plugin... adds or removes them at any time.")).size(11.5).weak(),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(crate::app::accent_button("Add to QGIS", true)).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(t!("No, thanks")).clicked() {
                        answer = Some(false);
                    }
                });
            });
        if let Some(add) = answer {
            crate::settings::update(|s| s.qgis_offer = false);
            self.offer = false;
            if add {
                self.show();
                self.start(ctx, repair);
            }
        }
    }

    /// The window drawn, and the offer.
    pub fn ui(&mut self, ctx: &egui::Context) {
        if self.offer {
            self.offer_ui(ctx);
        }
        if !self.open {
            return;
        }
        if let Some(rx) = &self.job
            && let Ok(c) = rx.try_recv()
        {
            self.checks = Some(c);
            self.job = None;
        }
        if self.checks.is_none() && self.job.is_none() {
            self.start(ctx, status);
        }
        let mut open = true;
        egui::Window::new(t!("QGIS plugin"))
            .open(&mut open)
            .default_width(520.0)
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(t!(
                        "Terraflux's tools in QGIS's Processing toolbox: in its model designer, batch runs and Python \
                         too, computed by this Terraflux."
                    ))
                    .size(11.5)
                    .weak(),
                );
                ui.add_space(8.0);
                self.body(ui);
            });
        self.open = open;
    }

    fn body(&mut self, ui: &mut egui::Ui) {
        if let Some(t) = &self.said {
            ui.label(t);
            ui.add_space(6.0);
        }
        let checks = self.checks.clone().unwrap_or_default();
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for c in &checks {
                check_ui(ui, c);
            }
        });
        let busy = self.job.is_some();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let fixable = checks.iter().any(|c| c.repair);
            let new = checks.iter().filter(|c| c.repair).all(|c| c.why == ABSENT);
            let label = if new { "Add to QGIS" } else { "Repair" };
            if ui.add_enabled(fixable && !busy, crate::app::accent_button(label, fixable)).clicked() {
                self.said = None;
                self.start(ui.ctx(), repair);
            }
            if ui.add_enabled(!busy, egui::Button::new(t!("Check again"))).clicked() {
                self.said = None;
                self.start(ui.ctx(), status);
            }
            if ui
                .add_enabled(!busy && !checks.is_empty(), egui::Button::new(t!("Remove from QGIS")))
                .on_hover_text(t!("takes the plugin out of every profile of QGIS; Terraflux stays"))
                .clicked()
            {
                self.said = Some("Taken out of QGIS: close it and open it again if it is open.".into());
                self.start(ui.ctx(), |place| {
                    let failed: Vec<Check> = place
                        .profiles()
                        .iter()
                        .filter_map(|p| Some(Check::new(p.title(), State::Wrong, p.uninstall().err()?, false)))
                        .collect();
                    let mut out = status(place);
                    out.extend(failed);
                    out
                });
            }
            if busy {
                ui.spinner();
            }
        });
    }
}

fn check_ui(ui: &mut egui::Ui, c: &Check) {
    use egui_phosphor::regular as ph;
    let font = crate::family::icon_font(ui.ctx(), 17.0);
    let v = ui.visuals();
    let (icon, colour) = match c.state {
        State::Good => (ph::CHECK_CIRCLE, egui::Color32::from_rgb(76, 159, 106)),
        State::Note => (ph::INFO, v.hyperlink_color),
        State::Wrong => (ph::WARNING_CIRCLE, v.warn_fg_color),
    };
    ui.horizontal_top(|ui| {
        ui.label(RichText::new(icon).font(font).color(colour));
        ui.vertical(|ui| {
            ui.label(RichText::new(&c.what).strong());
            ui.add(egui::Label::new(RichText::new(&c.why).size(11.5)).wrap());
        });
    });
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A user's folder with a profile of QGIS 3 and two of QGIS 4, and a file for the program.
    fn home(name: &str) -> (Home, Place) {
        let dir = std::env::temp_dir().join(format!("terraflux-qgis-plugin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for p in ["QGIS3/profiles/default", "QGIS4/profiles/default", "QGIS4/profiles/ação"] {
            std::fs::create_dir_all(dir.join("QGIS").join(p)).unwrap();
        }
        let program = dir.join("terraflux");
        std::fs::write(&program, "").unwrap();
        let place = Place { program, roots: vec![dir.join("QGIS")] };
        (Home(dir), place)
    }

    fn of(p: &Profile, program: &Path) -> (State, bool, String) {
        let c = p.check(program).remove(0);
        (c.state, c.repair, c.why)
    }

    #[test]
    fn put_in_every_profile_and_taken_out() {
        let (_home, place) = home("install");
        let profiles = place.profiles();
        assert_eq!(
            profiles.iter().map(|p| (p.qgis, p.name.as_str())).collect::<Vec<_>>(),
            [(3, "default"), (4, "ação"), (4, "default")]
        );
        assert!(missing(&place));
        for p in &profiles {
            assert_eq!(of(p, &place.program).0, State::Wrong);
            p.install(&place.program).unwrap();
            // (installed, not ticked yet)
            assert_eq!(of(p, &place.program).0, State::Note);
            assert_eq!(p.program().unwrap(), place.program);
        }
        assert!(!missing(&place));
        let p = &profiles[0];
        std::fs::create_dir_all(p.dir.join("QGIS")).unwrap();
        std::fs::write(p.dir.join("QGIS/QGIS3.ini"), "[app]\nterraflux=false\n[PythonPlugins]\nterraflux=true\n")
            .unwrap();
        assert_eq!(of(p, &place.program).0, State::Good);
        // what Python compiled goes too; a file of the user's stays, with its folder
        std::fs::create_dir_all(p.folder().join("__pycache__")).unwrap();
        std::fs::write(profiles[1].folder().join("notes.txt"), "mine").unwrap();
        for p in &profiles {
            assert!(p.uninstall().unwrap());
            assert!(!p.uninstall().unwrap());
        }
        assert!(!p.folder().exists());
        assert_eq!(std::fs::read_dir(profiles[1].folder()).unwrap().count(), 1);
    }

    /// Each fault of the list is found and told, and repaired when it can be.
    #[test]
    fn faults_are_found_and_repaired() {
        let (_home, place) = home("faults");
        let p = &place.profiles()[0];
        let breaks: [(&str, &dyn Fn()); 5] = [
            ("lacks files", &|| std::fs::remove_file(p.folder().join("plugin.py")).unwrap()),
            ("lacks files", &|| std::fs::remove_file(p.folder().join("metadata.txt")).unwrap()),
            ("another version", &|| std::fs::write(p.folder().join("locate.py"), "old").unwrap()),
            ("which is gone", &|| std::fs::write(p.folder().join(PROGRAM), "/nowhere/terraflux").unwrap()),
            ("does not know", &|| std::fs::remove_file(p.folder().join(PROGRAM)).unwrap()),
        ];
        for (told, broken) in breaks {
            p.install(&place.program).unwrap();
            broken();
            let (state, fixable, why) = of(p, &place.program);
            assert!(state == State::Wrong && fixable && why.contains(told), "{told}: {why}");
            repair(&place);
            assert_eq!(of(p, &place.program).0, State::Note, "{told}");
        }
        // another Terraflux on the computer
        let other = place.program.with_file_name("other");
        std::fs::write(&other, "").unwrap();
        p.install(&other).unwrap();
        assert!(of(p, &place.program).2.contains("another Terraflux"));
        // a second copy: told, not touched
        let double = p.plugins().join("terraflux-main");
        std::fs::create_dir_all(&double).unwrap();
        std::fs::write(double.join("metadata.txt"), format!("repository={OURS}")).unwrap();
        repair(&place);
        let checks = p.check(&place.program);
        assert!(checks.len() == 2 && checks[1].why.contains("second copy") && double.is_dir());
    }

    /// A folder of the same name that is not ours is never changed.
    #[test]
    fn another_plugin_is_left_alone() {
        let (_home, place) = home("foreign");
        let p = &place.profiles()[0];
        std::fs::create_dir_all(p.folder()).unwrap();
        for (file, text) in [("metadata.txt", "name=Something else"), ("main.py", "x = 1")] {
            std::fs::write(p.folder().join(file), text).unwrap();
            assert!(p.install(&place.program).is_err());
            assert!(!p.uninstall().unwrap());
            let (state, fixable, _) = of(p, &place.program);
            assert_eq!((state, fixable), (State::Wrong, false));
            repair(&place);
            assert_eq!(std::fs::read_to_string(p.folder().join(file)).unwrap(), text);
            std::fs::remove_file(p.folder().join("metadata.txt")).ok();
        }
    }

    #[test]
    fn no_qgis_is_told() {
        let place = Place { program: "nowhere".into(), roots: vec![] };
        assert!(!missing(&place));
        let c = status(&place);
        assert!(
            c.iter().all(|c| c.state == State::Wrong && !c.repair) && c.last().unwrap().why.contains("open QGIS once")
        );
    }
}
