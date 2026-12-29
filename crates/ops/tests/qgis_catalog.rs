//! The QGIS plugin's catalogue (qgis/provider/terraflux_processing/catalog.json) against the operators as they are:
//! every tool, input, setting and output exists, of the kind its form gives, and no required one was left out.

use terraflux_graph::{PortSpec, Type};
use terraflux_ops::Registry;

fn file_kind(t: &Type) -> &'static str {
    match t {
        Type::Map | Type::Raster | Type::Stack => "raster",
        Type::Vector => "vector",
        Type::Table => "table",
        Type::Number | Type::Integer => "number",
        _ => "none",
    }
}

fn setting_fits(kind: &str, p: &PortSpec) -> bool {
    match kind {
        "bool" => p.ty == Type::Bool,
        "integer" => matches!(p.ty, Type::Integer | Type::Any),
        "number" => matches!(p.ty, Type::Number | Type::Integer | Type::Any),
        "choice" => !p.choices.is_empty(),
        "text" | "list" | "value" | "by_class" | "table" | "field" => matches!(p.ty, Type::Text | Type::Any),
        _ => false,
    }
}

#[test]
fn the_qgis_tools_are_the_operators_as_they_are() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../qgis/provider/terraflux_processing/catalog.json");
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let registry = Registry::standard();
    let mut bad = Vec::new();
    for t in j["tools"].as_array().unwrap() {
        let op = t["op"].as_str().unwrap();
        let Some(o) = registry.get(op) else {
            bad.push(format!("{op}: no such operator"));
            continue;
        };
        let sig = o.signature();
        for (part, ports) in [("inputs", &sig.inputs), ("params", &sig.params), ("outputs", &sig.outputs)] {
            let given = t[part].as_array().unwrap();
            for e in given {
                let (name, kind) = (e["name"].as_str().unwrap(), e["kind"].as_str().unwrap());
                match ports.iter().find(|p| p.name == name) {
                    None => bad.push(format!("{op}: {part} has no {name}")),
                    Some(p) if part == "params" => {
                        if !setting_fits(kind, p) {
                            bad.push(format!("{op}: the setting {name} is not a {kind}"));
                        }
                        let choices = |v: &serde_json::Value| -> Vec<String> {
                            v.as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect()
                        };
                        if kind == "choice" && choices(&e["choices"]) != p.choices {
                            bad.push(format!("{op}: the choices of {name} are {:?}", p.choices));
                        }
                    }
                    // (several rasters are a stack, or the rasters of a series)
                    Some(p) if kind == "layers" && file_kind(&p.ty) == "raster" => {}
                    Some(p) if p.ty == Type::Any && kind == "raster" => {}
                    Some(p) if file_kind(&p.ty) != kind => bad.push(format!("{op}: {part} {name} is not a {kind}")),
                    Some(_) => {}
                }
            }
            for p in ports.iter().filter(|p| p.required && part != "outputs") {
                if !given.iter().any(|e| e["name"] == p.name.as_str()) {
                    bad.push(format!("{op}: {part} lacks {}, required", p.name));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "run tools/make_qgis_catalog.py (after website/tools/refresh_data.py):\n{}",
        bad.join("\n")
    );
}
