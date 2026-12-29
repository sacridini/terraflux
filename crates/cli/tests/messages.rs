//! `terraflux run --messages json`: what a run tells a program (the QGIS plugin), a JSON object a line.

use std::process::Command;

use serde_json::Value;

fn run(dir: &std::path::Path, model: &str) -> (bool, Vec<Value>) {
    std::fs::write(dir.join("m.toml"), model).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_terraflux"))
        .args(["--threads", "2", "run", "m.toml", "--messages", "json", "--no-journal"])
        .current_dir(dir)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stderr).unwrap();
    let events = text.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect();
    (out.status.success(), events)
}

fn of<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events.iter().filter(|e| e["event"] == kind).collect()
}

#[test]
fn a_run_told_to_a_program() {
    let dir = std::env::temp_dir().join(format!("terraflux-cli-messages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (ok, events) = run(
        &dir,
        r#"format = "terraflux/1"
[[nodes]]
id = "drawn"
op = "nlm.random"
params = { rows = 20, columns = 20, seed = 1 }
[[nodes]]
id = "twice"
op = "raster.calc"
inputs = { a = "drawn.map" }
params = { expression = "a * 2" }
[outputs.map]
from = "twice.map"
"#,
    );
    assert!(ok, "{events:?}");
    assert_eq!(of(&events, "node").iter().map(|e| e["at"].as_str().unwrap()).collect::<Vec<_>>(), ["drawn", "twice"]);
    let shares: Vec<f64> = of(&events, "progress").iter().map(|e| e["share"].as_f64().unwrap()).collect();
    assert!(shares.windows(2).all(|w| w[0] <= w[1]) && shares.last() == Some(&1.0), "{shares:?}");
    let wrote = of(&events, "wrote");
    assert_eq!(wrote.len(), 1);
    assert_eq!(wrote[0]["output"], "map");
    assert!(dir.join(wrote[0]["path"].as_str().unwrap()).is_file());
    assert_eq!(events.last().unwrap()["event"], "done");

    let (ok, events) = run(
        &dir,
        "format = \"terraflux/1\"\n[[nodes]]\nid = \"a\"\nop = \"raster.read\"\nparams = { path = \"none.tif\" }\n[outputs.a]\nfrom = \"a.raster\"\n",
    );
    assert!(!ok);
    assert!(events.last().unwrap()["message"].as_str().unwrap().contains("none.tif"), "{events:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
