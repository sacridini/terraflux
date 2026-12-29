//! Brazil's Forest Code against the law's numbers worked by hand: the exact distances (against brute force), the
//! margins of rivers by width and of lakes by area, springs, the consolidated areas' narrower margins by fiscal
//! modules, and the Reserva Legal's balance with art. 15's APP and art. 67's small properties.

use std::sync::Arc;

use terraflux_ops::forest_code::{consolidated_lake, consolidated_river, nearest, river_margin};
use terraflux_ops::{Args, Ctx, Map, Outputs, Registry, Table, Value};
use terraflux_raster::Grid;
use terraflux_raster::vector::{Geometry, Vector};

fn run(op: &str, inputs: Vec<(&str, Value)>, params: serde_json::Value) -> Outputs {
    let r = Registry::standard();
    let params = params.as_object().cloned().unwrap_or_default();
    let args =
        Args { node: "n", inputs: inputs.into_iter().map(|(k, v)| (k.to_string(), v)).collect(), params: &params };
    r.get(op).unwrap().run(&mut Ctx::default(), &args).unwrap_or_else(|e| panic!("{op}: {e}"))
}

fn table(v: &Value) -> &Table {
    let Value::Table(t) = v else { panic!("{v:?}") };
    t
}

fn map(v: &Value) -> &Map {
    let Value::Map(m) = v else { panic!("{v:?}") };
    m
}

#[test]
fn distances_are_exact() {
    let (ny, nx) = (23, 31);
    let mut f = vec![false; ny * nx];
    let mut state = 7u64;
    for c in f.iter_mut() {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *c = (state >> 33).is_multiple_of(17);
    }
    for (dx, dy) in [(10.0, 10.0), (30.0, 12.5)] {
        let (d, near) = nearest(&f, ny, nx, dx, dy);
        for i in 0..ny * nx {
            let (r, c) = ((i / nx) as f64, (i % nx) as f64);
            let best = (0..ny * nx)
                .filter(|&j| f[j])
                .map(|j| (((j % nx) as f64 - c) * dx).hypot(((j / nx) as f64 - r) * dy))
                .fold(f64::INFINITY, f64::min);
            assert!((d[i] - best).abs() < 1e-9, "{dx} {dy} at {i}: {} {best}", d[i]);
            let j = near[i].unwrap();
            let dj = (((j % nx) as f64 - c) * dx).hypot(((j / nx) as f64 - r) * dy);
            assert!((dj - best).abs() < 1e-9, "the nearest cell at {i}");
        }
    }
}

#[test]
fn the_laws_widths() {
    assert_eq!(
        [5.0, 10.0, 49.0, 50.0, 51.0, 200.0, 600.0, 601.0].map(river_margin),
        [30.0, 50.0, 50.0, 50.0, 100.0, 100.0, 200.0, 500.0]
    );
    assert_eq!([0.5, 1.0, 1.5, 3.0, 4.0, 9.0].map(|m| consolidated_river(m, 20.0)), [5.0, 5.0, 8.0, 15.0, 15.0, 20.0]);
    assert_eq!([1.0, 2.0, 4.0, 4.5].map(consolidated_lake), [5.0, 8.0, 15.0, 30.0]);
}

/// A grid of cells of 10 m, a river along column 0 and a lake in the corner.
fn grid(nx: usize, ny: usize) -> Arc<Grid> {
    let mut g = Grid::new(nx, ny);
    g.transform = [0.0, 10.0, 0.0, ny as f64 * 10.0, 0.0, -10.0];
    Arc::new(g)
}

#[test]
fn margins_of_rivers_lakes_and_springs() {
    let (nx, ny) = (80, 40);
    let g = grid(nx, ny);
    let rivers: Vec<f64> = (0..nx * ny).map(|i| f64::from(u8::from(i % nx == 0))).collect();
    // a river 12 m wide in the top half, 5 m in the bottom
    let width: Vec<f64> = (0..nx * ny).map(|i| if i / nx < 20 { 12.0 } else { 5.0 }).collect();
    let out = run(
        "forest_code.app",
        vec![
            ("rivers", Value::Map(Map::new(g.clone(), rivers.clone()))),
            ("river_width", Value::Map(Map::new(g.clone(), width))),
        ],
        serde_json::json!({}),
    );
    let app = map(&out["app"]);
    // from the channel's edge (5 m from its centre): 50 m where it is 12 m wide, 30 m where 5 m
    let row = |r: usize| (0..nx).filter(|&c| app.data[r * nx + c] == 1.0).count();
    assert_eq!(row(5), 5); // columns 1-5: centres at 10-50 m, edges 5-45 m from the channel's edge
    assert_eq!(row(30), 3);
    assert_eq!(app.data[0], 0.0, "the channel is not its margin");

    // consolidated, in a property of 2 fiscal modules (80 x 40 cells of 0.01 ha = 32 ha, modules of 16 ha): 8 m
    let props = vec![1.0; nx * ny];
    let out = run(
        "forest_code.app",
        vec![
            ("rivers", Value::Map(Map::new(g.clone(), rivers.clone()))),
            ("properties", Value::Map(Map::new(g.clone(), props))),
            ("consolidated", Value::Map(Map::new(g.clone(), vec![1.0; nx * ny]))),
        ],
        serde_json::json!({"fiscal_module": 16}),
    );
    let app = map(&out["app"]);
    assert_eq!((0..nx).filter(|&c| app.data[c] == 1.0).count(), 1); // the first column: 5 m from the edge

    // a lake of 9 cells (0.09 ha): 50 m; a spring: 50 m around it
    let mut lake = vec![0.0; nx * ny];
    for r in 10..13 {
        for c in 40..43 {
            lake[r * nx + c] = 1.0;
        }
    }
    let spring = Vector { geometries: vec![Geometry::Point([705.0, 205.0])], attributes: vec![], crs: None };
    let out = run(
        "forest_code.app",
        vec![("lakes", Value::Map(Map::new(g.clone(), lake))), ("springs", Value::Vector(Arc::new(spring)))],
        serde_json::json!({}),
    );
    let app = map(&out["app"]);
    let at = |r: usize, c: usize| app.data[r * nx + c];
    assert_eq!(at(11, 47), 2.0); // 50 m from the lake's centre column 42: 45 m from its edge
    assert_eq!(at(11, 48), 0.0);
    assert_eq!(at(19, 70), 3.0); // the spring's cell (column 70, row 19)
    assert_eq!(at(19, 75), 3.0); // 50 m
    assert_eq!(at(19, 76), 0.0);
    let t = table(&out["table"]);
    assert_eq!(t.rows[1][0], 2.0);
}

/// A property of 5 x 10 cells of 10 m (0.5 ha) with a river along column 0, consolidated, in modules of `module` ha.
fn art_61b(module: f64) -> Outputs {
    let (nx, ny) = (5, 10);
    let g = grid(nx, ny);
    let rivers: Vec<f64> = (0..nx * ny).map(|i| f64::from(u8::from(i % nx == 0))).collect();
    run(
        "forest_code.app",
        vec![
            ("rivers", Value::Map(Map::new(g.clone(), rivers))),
            ("properties", Value::Map(Map::new(g.clone(), vec![7.0; nx * ny]))),
            ("consolidated", Value::Map(Map::new(g, vec![1.0; nx * ny]))),
        ],
        serde_json::json!({"fiscal_module": module}),
    )
}

#[test]
fn art_61b_caps_the_recomposition() {
    let col = |t: &Table, n: &str| t.rows[0][t.columns.iter().position(|c| c == n).unwrap()];
    // 1.5 modules: 8 m (column 1, 20% of the property) capped at 10%: 5 cells, the ties by index
    let out = art_61b(0.5 / 1.5);
    let t = table(&out["properties"]);
    assert_eq!((col(t, "property"), col(t, "cap_pct"), col(t, "capped")), (7.0, 10.0, 1.0));
    assert!((col(t, "modules") - 1.5).abs() < 1e-9);
    assert!((col(t, "app_ha") - 0.1).abs() < 1e-9 && (col(t, "recompose_ha") - 0.05).abs() < 1e-9);
    let rec = map(&out["recompose"]);
    assert_eq!(rec.data.iter().filter(|v| **v == 1.0).count(), 5);
    assert!((0..5).all(|r| rec.data[r * 5 + 1] == 1.0));
    assert_eq!(map(&out["app"]).data.iter().filter(|v| **v == 1.0).count(), 10, "app is not capped");

    // 3 modules: 15 m (columns 1 and 2, 40%) capped at 20%: the 10 cells of column 1, the nearest
    let out = art_61b(0.5 / 3.0 - 1e-4);
    let t = table(&out["properties"]);
    assert_eq!((col(t, "cap_pct"), col(t, "capped")), (20.0, 1.0));
    assert!((col(t, "app_ha") - 0.2).abs() < 1e-9 && (col(t, "recompose_ha") - 0.1).abs() < 1e-9);
    let rec = map(&out["recompose"]);
    for i in 0..50 {
        assert_eq!(rec.data[i], f64::from(u8::from(i % 5 == 1)), "cell {i}");
    }

    // 5 modules: 20 m, no cap
    let out = art_61b(0.1 - 1e-6);
    let t = table(&out["properties"]);
    assert!(col(t, "cap_pct").is_nan());
    assert_eq!(col(t, "capped"), 0.0);
    assert!((col(t, "recompose_ha") - 0.2).abs() < 1e-9);
    assert_eq!(map(&out["recompose"]).data.iter().filter(|v| **v == 1.0).count(), 20);

    // without properties: no art. 61-B outputs
    let g = grid(5, 10);
    let rivers: Vec<f64> = (0..50).map(|i| f64::from(u8::from(i % 5 == 0))).collect();
    let out = run("forest_code.app", vec![("rivers", Value::Map(Map::new(g, rivers)))], serde_json::json!({}));
    assert!(!out.contains_key("recompose") && !out.contains_key("properties"));
}

#[test]
fn the_reserva_legal_balance() {
    // two properties of 100 cells of 1 ha (cells of 100 m): 1 with 30 ha of vegetation (10 of them in APP), 2 with 10
    let (nx, ny) = (20, 10);
    let mut g = Grid::new(nx, ny);
    g.transform = [0.0, 100.0, 0.0, 1000.0, 0.0, -100.0];
    let g = Arc::new(g);
    let props: Vec<f64> = (0..200).map(|i| if i % nx < 10 { 1.0 } else { 2.0 }).collect();
    let veg: Vec<f64> = (0..200)
        .map(|i| {
            let (r, c) = (i / nx, i % nx);
            f64::from(u8::from((c < 10 && r < 3) || (c >= 10 && r < 1)))
        })
        .collect();
    let app: Vec<f64> = (0..200).map(|i| f64::from(u8::from(i / nx == 0))).collect();
    let m = |v: &Vec<f64>| Value::Map(Map::new(g.clone(), v.clone()));
    let out = run(
        "forest_code.reserve",
        vec![("properties", m(&props)), ("vegetation", m(&veg)), ("app", m(&app))],
        serde_json::json!({"share": 20}),
    );
    let t = table(&out["table"]);
    let col = |n: &str, r: usize| t.rows[r][t.columns.iter().position(|c| c == n).unwrap()];
    assert_eq!((col("area_ha", 0), col("native_ha", 0), col("app_native_ha", 0)), (100.0, 30.0, 10.0));
    assert_eq!((col("required_ha", 0), col("surplus_ha", 0), col("deficit_ha", 0)), (20.0, 10.0, 0.0));
    assert_eq!((col("counted_ha", 1), col("deficit_ha", 1)), (10.0, 10.0));
    // without counting the APP (art. 15 not used): property 1 counts 20, property 2 none
    let out = run(
        "forest_code.reserve",
        vec![("properties", m(&props)), ("vegetation", m(&veg)), ("app", m(&app))],
        serde_json::json!({"share": 20, "count_app": false}),
    );
    let t2 = table(&out["table"]);
    assert_eq!((t2.rows[0][8], t2.rows[1][9]), (20.0, 20.0));
    // art. 67: modules of 30 ha (property 2 has 3.3), the vegetation of 2008 the same as now: no deficit
    let out = run(
        "forest_code.reserve",
        vec![("properties", m(&props)), ("vegetation", m(&veg)), ("app", m(&app)), ("vegetation_2008", m(&veg))],
        serde_json::json!({"share": 20, "fiscal_module": 30}),
    );
    let t3 = table(&out["table"]);
    assert_eq!((t3.rows[1][7], t3.rows[1][9]), (10.0, 0.0));
    let bal = map(&out["balance"]);
    assert_eq!((bal.data[0], bal.data[15]), (10.0, 0.0));
}

// -- the library's references (tools/make_forest_code_reference.py) ---------------------------------------------------

fn reference(what: &str) -> serde_json::Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/data/reference/forest_code.json");
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    j[what].clone()
}

fn numbers(v: &serde_json::Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}

fn square(j: &serde_json::Value) -> Arc<Grid> {
    let (n, cell) = (j["n"].as_u64().unwrap() as usize, j["cell"].as_f64().unwrap());
    let mut g = Grid::new(n, n);
    g.transform = [0.0, cell, 0.0, n as f64 * cell, 0.0, -cell];
    Arc::new(g)
}

fn same(got: &[f64], want: &serde_json::Value, what: &str) {
    let want = numbers(want);
    assert_eq!(got.len(), want.len(), "{what}");
    for (i, (a, b)) in got.iter().zip(&want).enumerate() {
        let ok = (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-9 * b.abs().max(1.0);
        assert!(ok, "{what} at {i}: {a} {b}");
    }
}

#[test]
fn the_tablelands_are_the_library_s() {
    let j = reference("tableland");
    let dem = Value::Map(Map::new(square(&j), numbers(&j["dem"])));
    for c in j["cases"].as_array().unwrap() {
        let out = run("surface.tableland", vec![("dem", dem.clone())], c["params"].clone());
        let name = c["params"].to_string();
        same(&map(&out["app"]).data, &c["app"], &format!("{name} app"));
        same(&map(&out["tableland"]).data, &c["tableland"], &format!("{name} tableland"));
        same(&table(&out["table"]).rows.concat(), &c["table"], &format!("{name} table"));
    }
}

/// The strip of a mesa by hand: 100 m inside its brink all around, nothing on the cliff or its foot; and as a kind of
/// APP of its own.
#[test]
fn the_strip_of_a_mesa() {
    let (nx, ny) = (60usize, 40usize);
    let mut g = Grid::new(nx, ny);
    g.transform = [0.0, 25.0, 0.0, 1000.0, 0.0, -25.0];
    let g = Arc::new(g);
    let within = |k: usize, m: usize| {
        let (r, c) = (k / nx, k % nx);
        (10 + m..30 - m).contains(&r) && (15 + m..45 - m).contains(&c)
    };
    let z = (0..nx * ny).map(|k| if within(k, 0) { 620.0 } else { 500.0 }).collect();
    let out = run("surface.tableland", vec![("dem", Value::Map(Map::new(g, z)))], serde_json::json!({}));
    let app = map(&out["app"]);
    for k in 0..nx * ny {
        assert_eq!(app.data[k] == 1.0, within(k, 0) && !within(k, 4), "{k}");
    }
    let kinds = run("forest_code.app", vec![("tablelands", out["app"].clone())], serde_json::json!({}));
    assert_eq!(map(&kinds["app"]).data.iter().filter(|v| **v == 9.0).count(), 600 - 12 * 22);
}

#[test]
fn the_compensation_is_the_library_s() {
    let j = reference("compensate");
    let g = square(&j);
    let get = |k: &str| Value::Map(Map::new(g.clone(), numbers(&j["maps"][k])));
    for (k, c) in j["cases"].as_array().unwrap().iter().enumerate() {
        let mut inputs = vec![("properties", get("properties")), ("vegetation", get("vegetation"))];
        let mut params = c["reserve"].clone();
        if params.as_object_mut().unwrap().remove("without_2008").is_none() {
            inputs.push(("vegetation_2008", get("vegetation_2008")));
        }
        params["share"] = 50.into();
        let r = run("forest_code.reserve", inputs, params);
        same(&table(&r["table"]).rows.concat(), &c["balance_table"], &format!("case {k} reserve"));
        let mut inputs = vec![("properties", get("properties")), ("reserve", r["table"].clone())];
        for m in c["maps"].as_array().unwrap() {
            let m = m.as_str().unwrap();
            inputs.push((m, get(m)));
        }
        let out = run("forest_code.compensate", inputs, c["params"].clone());
        for t in ["pairs", "properties", "biomes"] {
            same(&table(&out[t]).rows.concat(), &c[t], &format!("case {k} {t}"));
        }
        same(&map(&out["balance"]).data, &c["balance"], &format!("case {k} balance"));
    }
}
