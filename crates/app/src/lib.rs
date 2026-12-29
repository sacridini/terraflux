//! Terraflux's application: models built node by node (or started from a template, or from Use my data), run as
//! they are built with what each node gives shown at once, the maps drawn as they come, the area of each class along the steps and
//! the validation against an observed map.

// (first: its macro `t!` is in every module after it)
#[macro_use]
pub mod lang;
pub mod advice;
pub mod agent_edits;
pub mod animation;
pub mod app;
pub mod area;
pub mod attribute_table;
pub mod awake;
pub mod basemap;
pub mod batch_view;
pub mod blend;
pub mod builder;
pub mod calc_view;
pub mod canvas_gpu;
pub mod catalog;
pub mod cells;
pub mod charts;
pub mod chat;
pub mod checks;
pub mod clean_view;
pub mod class_tree;
pub mod class_view;
pub mod commands;
pub mod confusion_link;
pub mod computers;
pub mod diagnose;
pub mod difference;
pub mod disk;
pub mod docs;
pub mod document;
pub mod document_view;
pub mod draw;
pub mod editor;
pub mod editor_view;
pub mod eta;
pub mod eval;
pub mod export_view;
pub mod family;
pub mod feature_space;
pub mod fixes;
pub mod figure;
pub mod graph_figure;
pub mod files_view;
pub mod find;
pub mod frame;
pub mod goto;
pub mod guide;
pub mod handoff;
pub mod histogram;
pub mod hypotheses;
pub mod keymap;
pub mod labels;
pub mod layout;
pub mod legend_view;
pub mod live_segment;
pub mod segment_compare;
pub mod llm;
pub mod logo;
pub mod map_view;
pub mod measure;
pub mod memory;
pub mod metadata;
pub mod methods;
pub mod mp4;
pub mod my_data;
pub mod my_data_view;
pub mod my_nodes;
pub mod nav;
pub mod node_remotes;
pub mod node_view;
pub mod notes;
pub mod notify;
pub mod objects_edit;
pub mod objects_inspect;
pub mod objects_view;
pub mod op_label;
pub mod op_notes;
pub mod op_presets;
pub mod optimize_view;
pub mod pack_view;
pub mod palette;
pub mod params_view;
pub mod phrases;
pub mod places;
pub mod plot_export;
pub mod prepare;
pub mod prepare_view;
pub mod problems_view;
pub mod profile;
pub mod python;
pub mod qgis;
pub mod qgis_plugin;
pub mod recovery;
pub mod region;
pub mod relink;
pub mod remote;
pub mod replace;
pub mod report;
pub mod reproject;
pub mod restore;
pub mod review;
pub mod rgb;
pub mod runner;
pub mod runs_view;
pub mod sam_tool;
pub mod sam_view;
pub mod search;
pub mod sens_chart;
pub mod sens_methods;
pub mod series_drop;
pub mod settings;
pub mod shade;
pub mod reference_link;
pub mod series_view;
pub mod som_link;
pub mod stale;
pub mod start_page;
pub mod table_view;
pub mod tabs;
pub mod templates;
pub mod thumbs;
pub mod tutorial_models;
pub mod tutorials;
pub mod theme;
pub mod time_estimate;
pub mod tools;
pub mod trace;
pub mod trace_view;
pub mod transition_view;
pub mod undo;
pub mod update;
pub mod value_shape;
pub mod vector_edit;
pub mod vector_tiles;
pub mod vector_view;
pub mod versions_view;
pub mod view_vector;
pub mod watch;
pub mod woe_view;
pub mod written;

use std::path::PathBuf;

pub use app::TerrafluxApp;

/// How frames reach the screen: a frame queued at most (low latency, the window follows the pointer when it is
/// moved), in step with the screen. To try what is smoothest on a machine:
///
/// - `TERRAFLUX_PRESENT`: `vsync` (default) or `novsync` (frames as soon as they are drawn);
/// - `TERRAFLUX_LATENCY`: the frames queued, 1 (default) to 3;
/// - `WGPU_BACKEND`: `dx12`, `vulkan`, `metal` or `gl` (the graphics interface; wgpu's choice by default).
pub fn wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, wgpu::PresentMode};
    let present_mode = match std::env::var("TERRAFLUX_PRESENT").unwrap_or_default().to_lowercase().as_str() {
        "novsync" | "off" | "0" => PresentMode::AutoNoVsync,
        _ => PresentMode::AutoVsync,
    };
    let latency = std::env::var("TERRAFLUX_LATENCY").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).clamp(1, 3);
    WgpuConfiguration {
        surface: SurfaceConfig { present_mode, desired_maximum_frame_latency: Some(latency) },
        ..Default::default()
    }
}

/// Open the application's window (with a model, if given).
pub fn run(model: Option<PathBuf>) -> eframe::Result<()> {
    // an update installing (its script's marker, its process alive): nothing written (settings, layout, the
    // downloads cleaned), the window not opened; the update opens Terraflux when it is done
    if let Some(version) = update::busy() {
        rfd::MessageDialog::new()
            .set_title(t!("Terraflux"))
            .set_description(update::installing_text(&version))
            .set_level(rfd::MessageLevel::Info)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return Ok(());
    }
    terraflux_ops::threads::ensure();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_title("Terraflux")
            .with_icon(logo::window_icon()),
        wgpu_options: wgpu_options(),
        ..Default::default()
    };
    eframe::run_native(
        "Terraflux",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            // the builder's canvas is drawn by the GPU
            if let Some(rs) = &cc.wgpu_render_state {
                canvas_gpu::install(rs);
            }
            let given = model.is_some();
            let mut app = TerrafluxApp::new(model);
            // each model's view kept, and the models open last opened again (no model given, unless turned off)
            app.start_restoring(restore::Store::new(settings::data_dir()), given, settings::get().reopen_last);
            // the edits not saved copied now and then, and those of a Terraflux that ended without saving offered
            app.recovery = Some(recovery::Keeper::new(recovery::dir()));
            // the computer kept from sleeping while a model runs (unless turned off)
            app.awake = Some(awake::Awake::default());
            // the end of a long run told by the system's notifications when Terraflux is in the background
            app.notifications = true;
            // QGIS here without Terraflux's plugin: offered once
            app.qgis_plugin.offer = settings::get().qgis_offer && qgis_plugin::offered(&qgis_plugin::Place::here());
            // the models handed by `terraflux mcp` opened here, not in a window of their own
            let ctx = cc.egui_ctx.clone();
            app.handoff = handoff::listen(move || ctx.request_repaint());
            // another version than the one that ran last: Terraflux was updated (told a while); a newer one asked
            // of GitHub (at most once a day, unless turned off)
            let now = env!("CARGO_PKG_VERSION");
            let before = settings::get().seen_version;
            if let Some(b) = before.as_deref().filter(|b| *b != now) {
                app.updated_from = Some((b.to_string(), std::time::Instant::now()));
            }
            if before.as_deref() != Some(now) {
                settings::update(|s| s.seen_version = Some(now.to_string()));
            }
            update::clean();
            // an update that did not install: told, with its log
            if let Some(e) = update::not_installed() {
                app.updater.fail(e);
                app.update_told = true;
            }
            let ctx = cc.egui_ctx.clone();
            app.updater.check_if_due(move || ctx.request_repaint());
            // the remote libraries of nodes, pulled
            let ctx = cc.egui_ctx.clone();
            node_remotes::pull_all(move || ctx.request_repaint());
            // maximized once shown (made maximized, a window shown after its first frame is not, on Windows)
            app.maximize = Some(0);
            // the panes where they were left
            if let Some(path) = app::layout_file() {
                app.restore_layout(path);
            }
            Ok(Box::new(app))
        }),
    )
}
