//! The QGIS plugin's catalogue (qgis/provider/terraflux_processing/catalog.json) against the operators as they are:
//! every tool, input, setting and output exists, of the kind its form gives, and no required one was left out.

use serde_json::Value;
use terraflux_graph::{OpSignature, PortSpec, Type};
use terraflux_ops::Registry;

/// Whether a layer, a table or a value of the form's `kind` is what the port has.
fn fits(kind: &str, t: &Type) -> bool {
    match t {
        Type::Any => true,
        Type::Map | Type::Raster | Type::Stack => matches!(kind, "raster" | "layers"),
        Type::Vector => kind == "vector",
        Type::Table => kind == "table",
        Type::Number | Type::Integer => kind == "number",
        Type::Text => kind == "text",
        Type::Bool => kind == "bool",
        Type::MlModel => kind == "model",
        _ => false,
    }
}

/// The same for a result: some that live in memory are written as a table or a model (`WRITTEN` in the generator).
fn made(kind: &str, t: &Type) -> bool {
    match t {
        Type::Markov | Type::Demand | Type::Regional | Type::Patches | Type::Agents => kind == "table",
        // (a value for each step: maps or rows)
        Type::Series => matches!(kind, "raster" | "table"),
        Type::Glm | Type::Woe => kind == "model",
        _ => fits(kind, t),
    }
}

fn setting_fits(kind: &str, p: &PortSpec) -> bool {
    match kind {
        "bool" => matches!(p.ty, Type::Bool | Type::Any),
        "integer" | "number" => matches!(p.ty, Type::Number | Type::Integer | Type::Any),
        // (a setting of several forms, one of them a word: the kind of load of every class, or one for each)
        "choice" => !p.choices.is_empty() || p.ty == Type::Any,
        "text" | "field" | "file" | "folder" | "new_file" | "path" | "list" | "value" | "by_class" | "table" => {
            matches!(p.ty, Type::Text | Type::Any)
        }
        // (JSON, or a table or a drawing the plugin turns into the setting: the generator knows the kinds)
        _ => p.ty == Type::Any,
    }
}

fn strings(v: &Value) -> Vec<&str> {
    match v {
        Value::String(s) => vec![s],
        Value::Array(a) => a.iter().map(|x| x.as_str().unwrap()).collect(),
        _ => Vec::new(),
    }
}

/// The nodes of a tool made of several operators, and what each has.
struct Flow<'a> {
    flow: &'a Value,
    registry: &'a Registry,
}

impl Flow<'_> {
    fn signature(&self, node: &str) -> Option<OpSignature> {
        self.registry.get(self.flow["nodes"][node].as_str()?).map(|o| o.signature())
    }

    /// The port at `node.name`: also a value inside a setting (`node.name.key`), all the settings or the inputs of any
    /// name of a node (`node.*`), and what a loop is given, carries and collects.
    fn port(&self, part: &str, place: &str) -> Option<PortSpec> {
        let (node, name) = place.split_once('.')?;
        let of_loop = &self.flow["loops"][node];
        if !of_loop.is_null() {
            if part != "outputs" && name == "times" {
                return Some(PortSpec::new("times", Type::Integer, ""));
            }
            let end = of_loop["carry"][name].as_str();
            let end = end.or_else(|| of_loop["collect"][name].as_str().filter(|_| part == "outputs"));
            return self.port("outputs", end?);
        }
        let sig = self.signature(node)?;
        let (name, within) = name.split_once('.').map_or((name, false), |(n, _)| (n, true));
        let (ports, others) = match part {
            "inputs" => (sig.inputs, sig.extra),
            "params" => (sig.params, (name == "*").then_some(Type::Any)),
            _ => (sig.outputs, None),
        };
        let found = ports.into_iter().find(|p| p.name == name);
        let mut p = found.or_else(|| others.map(|t| PortSpec::new(name, t, "")))?;
        if within {
            p.ty = Type::Any;
        }
        Some(p)
    }
}

/// A tool made of several operators: every port it shows, joins or sets exists, of the kind its form gives, and each
/// node has what it requires.
fn of_several(t: &Value, registry: &Registry, bad: &mut Vec<String>) {
    let (name, flow) = (t["name"].as_str().unwrap(), &t["flow"]);
    let of = Flow { flow, registry };
    let mut given = std::collections::BTreeSet::new();
    // (a value inside a setting gives the setting)
    let mut gives = |place: &str| given.insert(place.splitn(3, '.').take(2).collect::<Vec<_>>().join("."));
    for (part, shown) in [("inputs", "inputs"), ("params", "settings")] {
        for e in t[part].as_array().unwrap() {
            let kind = e["kind"].as_str().unwrap();
            for place in strings(&flow[shown][e["name"].as_str().unwrap()]) {
                match of.port(part, place) {
                    None => bad.push(format!("{name}: no {place}")),
                    Some(p) if part == "params" && !setting_fits(kind, &p) => {
                        bad.push(format!("{name}: the setting {place} is not a {kind}"));
                    }
                    Some(p) if part == "inputs" && !fits(kind, &p.ty) => {
                        bad.push(format!("{name}: {place} is not a {kind}"));
                    }
                    Some(_) => {}
                }
                gives(place);
            }
        }
    }
    for (to, from) in flow["wires"].as_object().unwrap() {
        // (`@step`, `@landscape`: what a loop gives its nodes)
        let lost = strings(from).into_iter().any(|f| !f.starts_with('@') && of.port("outputs", f).is_none());
        if of.port("inputs", to).is_none() || lost {
            bad.push(format!("{name}: no {to} or no {from}"));
        }
        gives(to);
    }
    for (part, key) in [("params", "fixed"), ("inputs", "given")] {
        for place in flow[key].as_object().into_iter().flat_map(|o| o.keys()) {
            if of.port(part, place).is_none() {
                bad.push(format!("{name}: no {place}"));
            }
            gives(place);
        }
    }
    for e in t["outputs"].as_array().unwrap() {
        let (kind, place) =
            (e["kind"].as_str().unwrap(), flow["results"][e["name"].as_str().unwrap()].as_str().unwrap());
        if !of.port("outputs", place).is_some_and(|p| made(kind, &p.ty)) {
            bad.push(format!("{name}: {place} is not a {kind}"));
        }
    }
    for node in flow["nodes"].as_object().unwrap().keys() {
        let Some(sig) = of.signature(node) else {
            bad.push(format!("{name}: {node} is of no operator"));
            continue;
        };
        for p in sig.inputs.iter().chain(&sig.params).filter(|p| p.required) {
            if !given.contains(&format!("{node}.{}", p.name)) && !given.contains(&format!("{node}.*")) {
                bad.push(format!("{name}: nothing gives {node}.{}", p.name));
            }
        }
    }
    for (node, l) in flow["loops"].as_object().into_iter().flatten() {
        for port in l["carry"].as_object().into_iter().flat_map(|c| c.keys().map(String::as_str)).chain(["times"]) {
            if !given.contains(&format!("{node}.{port}")) {
                bad.push(format!("{name}: nothing gives {node}.{port}"));
            }
        }
    }
}

#[test]
fn the_qgis_tools_are_the_operators_as_they_are() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../qgis/provider/terraflux_processing/catalog.json");
    let j: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let registry = Registry::standard();
    let mut bad = Vec::new();
    for t in j["tools"].as_array().unwrap() {
        let op = t["op"].as_str().unwrap();
        if !t["flow"].is_null() {
            of_several(t, &registry, &mut bad);
            continue;
        }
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
                    // (an input of any name, as the maps of raster.calc's expression)
                    None if part == "inputs" && sig.extra.as_ref().is_some_and(|t| fits(kind, t)) => {}
                    None => bad.push(format!("{op}: {part} has no {name}")),
                    Some(p) if part == "params" => {
                        if !setting_fits(kind, p) {
                            bad.push(format!("{op}: the setting {name} is not a {kind}"));
                        }
                        let choices = |v: &Value| -> Vec<String> {
                            v.as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect()
                        };
                        if kind == "choice" && !p.choices.is_empty() && choices(&e["choices"]) != p.choices {
                            bad.push(format!("{op}: the choices of {name} are {:?}", p.choices));
                        }
                    }
                    Some(p) if part == "outputs" && made(kind, &p.ty) => {}
                    Some(p) if !fits(kind, &p.ty) => bad.push(format!("{op}: {part} {name} is not a {kind}")),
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
