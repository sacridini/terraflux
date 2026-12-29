//! The interface in Portuguese and in Spanish, drawn off screen (a program of its own: the language is the whole
//! program's): chosen in View > Language, the menus, the settings and the panes in it, and English again.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use terraflux_app::TerrafluxApp;
use terraflux_app::lang::{self, Language, tr};

fn tmp(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn harness(app: TerrafluxApp) -> Harness<'static, TerrafluxApp> {
    let rs = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        eframe::egui_wgpu::RendererOptions::PREDICTABLE,
    );
    terraflux_app::canvas_gpu::install(&rs);
    Harness::builder()
        .with_size((1440.0, 900.0))
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(rs))
        .build_ui_state(|ui, app: &mut TerrafluxApp| app.frame(ui), app)
}

fn shot(h: &mut Harness<TerrafluxApp>, name: &str) {
    h.run_steps(3);
    match h.render() {
        Ok(img) => img.save(tmp(&format!("ui-language-{name}.png"))).unwrap(),
        Err(e) => eprintln!("no renderer ({e}): {name} not drawn"),
    }
}

fn click(h: &mut Harness<TerrafluxApp>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn until(h: &mut Harness<TerrafluxApp>, what: &str, done: impl Fn(&TerrafluxApp) -> bool) {
    let t = Instant::now();
    while !done(h.state()) {
        h.step();
        std::thread::sleep(Duration::from_millis(10));
        assert!(t.elapsed() < Duration::from_secs(120), "{what}: too long");
    }
}

#[test]
fn the_interface_in_each_language() {
    let settings = tmp("language-settings.json");
    let _ = std::fs::remove_file(&settings);
    unsafe { std::env::set_var("TERRAFLUX_SETTINGS", &settings) };
    unsafe { std::env::set_var("TERRAFLUX_DOCUMENTS", std::env::temp_dir().join("terraflux-test-documents")) };
    terraflux_app::computers::AUTOSTART.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut h = harness(TerrafluxApp::new(None));
    h.run_steps(3);
    assert_eq!(lang::now(), Language::English);
    for (l, menu) in [(Language::Portuguese, "Language"), (Language::Spanish, "Idioma (Language)")] {
        click(&mut h, tr("View"));
        h.get_by_label_contains(menu).click();
        h.run_steps(3);
        click(&mut h, l.name());
        assert_eq!(lang::now(), l);
        assert_eq!(terraflux_app::settings::get().language, l.code());
        assert!(h.query_by_label("File").is_none() && h.query_by_label(tr("File")).is_some());
        shot(&mut h, &format!("{}-start", l.code()));
        for name in ["File", "View", "Help"] {
            click(&mut h, tr(name));
            shot(&mut h, &format!("{}-menu-{}", l.code(), name.to_lowercase()));
            h.key_press(egui::Key::Escape);
            h.run_steps(2);
        }
        h.state_mut().settings_open = true;
        shot(&mut h, &format!("{}-settings", l.code()));
        h.state_mut().settings_open = false;
        h.run_steps(2);
        // a model with its panes
        let t = terraflux_app::templates::TEMPLATES
            .iter()
            .find(|t| t.name.contains("MSPA"))
            .unwrap_or_else(|| panic!("no MSPA template"));
        let file = tmp("language-model.toml");
        t.model().save(&file).unwrap();
        h.state_mut().open(&file);
        until(&mut h, "reading the model", |a| a.session.as_ref().is_some_and(|s| !s.loading()));
        shot(&mut h, &format!("{}-model", l.code()));
    }
    terraflux_app::settings::update(|s| s.language = "en".into());
    h.run_steps(2);
    assert!(h.query_by_label("File").is_some());
}
