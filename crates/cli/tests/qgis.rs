//! `terraflux qgis`: the plugin put into QGIS's profiles, checked, repaired and taken out, in a folder of profiles made
//! here (never the user's: `TERRAFLUX_QGIS_PROFILES`).

use std::path::Path;
use std::process::Command;

fn run(home: &Path, args: &[&str]) -> (bool, String, String) {
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qgis/provider");
    let out = Command::new(env!("CARGO_BIN_EXE_terraflux"))
        .args(["--threads", "2", "qgis"])
        .args(args)
        .env("TERRAFLUX_QGIS_PROFILES", home)
        .env("TERRAFLUX_QGIS_TOOLS", tools)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.success(), text(out.stdout), text(out.stderr))
}

#[test]
fn installed_checked_repaired_and_taken_out() {
    let home = std::env::temp_dir().join(format!("terraflux cli qgis {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    let (ok, _, said) = run(&home, &["install"]);
    assert!(!ok && said.contains("open QGIS once"), "{said}");

    let profile = home.join("QGIS3/profiles/default");
    std::fs::create_dir_all(profile.join("QGIS")).unwrap();
    std::fs::write(profile.join("QGIS/QGIS3.ini"), "[PythonPlugins]\r\nterraflux=true\r\n").unwrap();
    let (ok, out, _) = run(&home, &["status"]);
    assert!(ok && out.contains("WRONG  QGIS 3, profile default") && out.contains("terraflux qgis repair"), "{out}");
    let (ok, out, said) = run(&home, &["install"]);
    assert!(ok && out.contains("the plugin is in"), "{out}{said}");
    let plugin = profile.join("python/plugins/terraflux");
    std::fs::remove_file(plugin.join("locate.py")).unwrap();
    let (ok, out, said) = run(&home, &["repair", "--json"]);
    assert!(ok, "{out}{said}");
    let checks: Vec<serde_json::Value> = serde_json::from_str(&out).unwrap();
    assert!(checks.len() == 3 && checks.iter().all(|c| c["state"] == "good"), "{out}");
    assert!(plugin.join("locate.py").is_file());
    let (ok, out, _) = run(&home, &["uninstall"]);
    assert!(ok && out.contains("taken out") && !plugin.exists(), "{out}");
    let _ = std::fs::remove_dir_all(&home);
}
