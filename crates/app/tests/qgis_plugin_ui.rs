//! The QGIS plugin's window and its offer (a part of the `ui` tests), in profiles made here, never the user's.

use super::*;
use terraflux_app::qgis_plugin::{Check, Place, State};

#[test]
fn the_qgis_plugin_is_offered_added_and_removed() {
    let dir = tmp("qgis-plugin-ui");
    let _ = std::fs::remove_dir_all(&dir);
    for q in ["QGIS3", "QGIS4"] {
        std::fs::create_dir_all(dir.join(q).join("profiles/default")).unwrap();
    }
    let program = dir.join("terraflux");
    std::fs::write(&program, "").unwrap();
    let mut h = harness(new_app(None));
    h.state_mut().qgis_plugin.place = Some(Place { program: program.clone(), roots: vec![dir.clone()] });
    h.state_mut().qgis_plugin.offer = true;
    h.run_steps(3);
    shot(&mut h, "qgis-plugin-offer");
    h.get_by_label("Add to QGIS").click();
    until(&mut h, "the plugin added", |a| a.qgis_plugin.checks.is_some());
    assert!(h.state().qgis_plugin.open && !h.state().qgis_plugin.offer);
    let put = |q: &str| dir.join(q).join("profiles/default/python/plugins/terraflux");
    assert!(put("QGIS3").join("plugin.py").is_file() && put("QGIS4").join("program.txt").is_file());
    h.run_steps(2);
    // one of them broken: told, and repaired by the button
    std::fs::remove_file(put("QGIS4").join("plugin.py")).unwrap();
    h.state_mut().qgis_plugin.checks = None;
    until(&mut h, "checked", |a| a.qgis_plugin.checks.is_some());
    h.run_steps(2);
    shot(&mut h, "qgis-plugin-broken");
    h.get_by_label("Repair").click();
    until(&mut h, "repaired", |_| put("QGIS4").join("plugin.py").is_file());
    until(&mut h, "checked again", |a| a.qgis_plugin.checks.as_ref().is_some_and(|c| !c.iter().any(|c| c.repair)));
    h.run_steps(2);
    h.get_by_label("Remove from QGIS").click();
    until(&mut h, "taken out", |_| !put("QGIS3").exists() && !put("QGIS4").exists());
    // all well, for the picture; opened by the Help menu
    h.state_mut().qgis_plugin.open = false;
    h.run_steps(2);
    h.get_by_label("Help").click();
    h.run_steps(2);
    h.get_by_label("QGIS plugin...").click();
    until(&mut h, "checked from the menu", |a| a.qgis_plugin.checks.is_some());
    let good = |what: &str, why: &str| Check { what: what.into(), state: State::Good, why: why.into(), repair: false };
    h.state_mut().qgis_plugin.checks = Some(vec![
        good("Terraflux", "Terraflux 1.72.0 runs a model (C:/Programs/Terraflux/terraflux.exe)."),
        good("QGIS tools", "The tools are in C:/Programs/Terraflux/qgis."),
        good("QGIS 3, profile default", "The plugin is installed and on."),
        Check { state: State::Note, ..good("QGIS 4, profile default", terraflux_app::qgis_plugin::ENABLE) },
    ]);
    h.run_steps(3);
    shot(&mut h, "qgis-plugin-window");
    let _ = std::fs::remove_dir_all(&dir);
}
