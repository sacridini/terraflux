//! InVEST's coastal vulnerability against the library's references (tests/data/reference/coastal_*.npz and .json,
//! tools/make_coastal_reference.py: the inputs, InVEST's outputs and the library's fetch and waves), with the
//! tolerances of the library's test: everything bit for bit but the fetch, where a ray that crosses several coast
//! edges ends in InVEST where the order of its R-tree leaves it (~1e-8 m), and REI and the local waves carry that.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use terraflux_ops::{Args, Ctx, Key, Map, Outputs, Registry, Stack, Value};
use terraflux_raster::npy::Array;
use terraflux_raster::vector::{Column, Geometry, Vector};
use terraflux_raster::{Band, DataType, Grid, Raster};

const SECTORS: [i32; 16] = [0, 22, 45, 67, 90, 112, 135, 157, 180, 202, 225, 247, 270, 292, 315, 337];

fn have_gdal() -> bool {
    match terraflux_gdal::gdal()
        .map(|_| ())
        .map_err(String::from)
        .and_then(|()| terraflux_gdal::geos::geos().map(|_| ()).map_err(String::from))
    {
        Ok(()) => true,
        Err(e) => {
            eprintln!("skipped: {e}");
            false
        }
    }
}

struct Case {
    z: BTreeMap<String, Array>,
    meta: serde_json::Value,
}

impl Case {
    fn load(name: &str) -> Case {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data/reference");
        let z = terraflux_raster::npy::read_npz(dir.join(format!("{name}.npz"))).unwrap();
        let text = std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
        Case { z, meta: serde_json::from_str(&text).unwrap() }
    }

    fn array(&self, key: &str) -> &[f64] {
        &self.z.get(key).unwrap_or_else(|| panic!("{key}")).data
    }

    fn setting(&self, key: &str) -> Option<f64> {
        match &self.meta["settings"][key] {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(s) => s.parse().ok(),
            _ => None,
        }
    }

    fn crs(epsg: &serde_json::Value) -> String {
        terraflux_gdal::crs_wkt(&format!("EPSG:{}", epsg.as_i64().unwrap())).unwrap()
    }

    fn vector(&self, name: &str) -> Vector {
        let v = &self.meta["vectors"][name];
        let geometries = v["wkb"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| Geometry::from_wkb(&hex::decode(h.as_str().unwrap()).unwrap()).unwrap())
            .collect();
        let attributes = v["columns"]
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, c)| {
                        let c = c.as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
                        (k.clone(), Column::Numbers(c))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Vector { geometries, attributes, crs: Some(Case::crs(&v["epsg"])) }
    }

    /// An input raster: its grid and values, NaN for NoData.
    fn raster(&self, name: &str) -> (Grid, Vec<f64>) {
        let info = &self.meta["rasters"][name];
        let a = &self.z[&format!("in/{name}")];
        let nodata = info["nodata"].as_f64().unwrap();
        let mut grid = Grid::new(a.shape[1], a.shape[0]);
        for (t, v) in grid.transform.iter_mut().zip(info["gt"].as_array().unwrap()) {
            *t = v.as_f64().unwrap();
        }
        grid.geo.wkt = Some(Case::crs(&info["epsg"]));
        (grid, a.data.iter().map(|&v| if v == nodata { f64::NAN } else { v }).collect())
    }

    /// An input raster written to a file with its own type and NoData.
    fn file(&self, name: &str, dir: &Path) -> String {
        let info = &self.meta["rasters"][name];
        let dtype = match info["dtype"].as_str().unwrap() {
            "uint8" => DataType::U8,
            "int16" => DataType::I16,
            "float32" => DataType::F32,
            "float64" => DataType::F64,
            t => panic!("{t}"),
        };
        let (grid, _) = self.raster(name);
        let wkt = grid.geo.wkt.clone().unwrap();
        let data = self.array(&format!("in/{name}")).to_vec();
        let path = dir.join(format!("{name}.tif"));
        let raster = Raster {
            grid,
            bands: vec![Band { name: Some(name.to_string()), data }],
            dtype,
            nodata: info["nodata"].as_f64(),
        };
        raster.write(&path).unwrap();
        terraflux_gdal::set_crs(&path, &wkt).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// An input raster as the engine gives a port of rasters one: its file, with its own type and NoData.
    fn read(&self, name: &str, dir: &Path) -> Value {
        rasters(&self.file(name, dir))
    }

    /// The inputs and settings: the rasters as files in `dir`, the habitats' polygons as habitat_polygons, their
    /// rasters by path (`files`) or as habitat_maps (rasters of one grid).
    fn inputs(&self, dir: &Path, files: bool) -> (BTreeMap<String, Value>, serde_json::Map<String, serde_json::Value>) {
        let mut inputs = BTreeMap::new();
        for (port, name) in [("aoi", "aoi"), ("landmass", "landmass"), ("wwiii", "wwiii"), ("shelf_contour", "shelf")] {
            inputs.insert(port.to_string(), Value::Vector(Arc::new(self.vector(name))));
        }
        inputs.insert("bathymetry".into(), self.read("bathymetry", dir));
        inputs.insert("dem".into(), self.read("dem", dir));
        let mut params = serde_json::Map::new();
        for k in ["model_resolution", "max_fetch_distance", "dem_averaging_radius"] {
            params.insert(k.into(), self.setting(k).unwrap().into());
        }
        let case = &self.meta["case"];
        if case["geomorphology"] == true {
            inputs.insert("geomorphology".into(), Value::Vector(Arc::new(self.vector("geomorphology"))));
            params.insert("geomorphology_fill_value".into(), self.setting("geomorphology_fill_value").unwrap().into());
        }
        if case["population"] == true {
            inputs.insert("population".into(), self.read("population", dir));
            params.insert("population_radius".into(), self.setting("population_radius").unwrap().into());
        }
        if case["slr"] == true {
            inputs.insert("slr".into(), Value::Vector(Arc::new(self.vector("slr"))));
            params.insert("slr_field".into(), self.meta["settings"]["slr_field"].clone());
        }
        let mut habitats = Vec::new();
        let (mut polygons, mut ids) = (Vec::new(), Vec::new());
        let mut crs = None;
        let mut maps: Vec<String> = Vec::new();
        for h in self.meta["habitats"].as_array().unwrap() {
            let id = h["id"].as_str().unwrap();
            let mut row = serde_json::json!({"id": id, "rank": h["rank"], "distance": h["distance"]});
            if h["kind"] == "vector" {
                let v = self.vector(id);
                // habitat_polygons is one layer, in one coordinate system
                assert_eq!(crs.get_or_insert_with(|| v.crs.clone()), &v.crs);
                ids.extend(v.geometries.iter().map(|_| id.to_string()));
                polygons.extend(v.geometries);
            } else if files {
                row["path"] = self.file(id, dir).into();
            } else {
                maps.push(id.to_string());
            }
            habitats.push(row);
        }
        params.insert("habitats".into(), habitats.into());
        if !polygons.is_empty() {
            let attributes = vec![("id".to_string(), Column::Texts(ids))];
            let layer = Vector { geometries: polygons, attributes, crs: crs.flatten() };
            inputs.insert("habitat_polygons".into(), Value::Vector(Arc::new(layer)));
        }
        // one file: its band named after the habitat; more: a computed stack
        if let [one] = maps.as_slice() {
            inputs.insert("habitat_maps".into(), self.read(one, dir));
        } else if let Some(first) = maps.first() {
            let stack = Stack {
                grid: Arc::new(self.raster(first).0),
                keys: maps.iter().map(|m| Key::Name(m.clone())).collect(),
                layers: maps.iter().map(|m| Arc::new(self.raster(m).1)).collect(),
            };
            inputs.insert("habitat_maps".into(), Value::Stack(stack));
        }
        (inputs, params)
    }
}

fn rasters(path: &str) -> Value {
    Value::Raster(Arc::new(terraflux_ops::files::Rasters::open(path, None, None).unwrap()))
}

/// A folder of a test's files, removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("terraflux-test-coastal-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn try_run(
    inputs: BTreeMap<String, Value>,
    params: serde_json::Map<String, serde_json::Value>,
) -> Result<Outputs, String> {
    let r = Registry::standard();
    let args = Args { node: "n", inputs, params: &params };
    r.get("services.coastal_vulnerability").unwrap().run(&mut Ctx::default(), &args).map_err(|e| e.to_string())
}

fn layer<'a>(out: &'a Outputs, port: &str) -> &'a Vector {
    let Value::Vector(v) = &out[port] else { panic!("{port}") };
    v
}

fn field(out: &Outputs, port: &str, name: &str) -> Vec<f64> {
    layer(out, port).column(name).unwrap_or_else(|| panic!("{port} {name}")).numbers()
}

/// Columns side by side, row by row.
fn table(out: &Outputs, port: &str, names: &[String]) -> Vec<f64> {
    let columns: Vec<Vec<f64>> = names.iter().map(|n| field(out, port, n)).collect();
    (0..columns[0].len()).flat_map(|i| columns.iter().map(move |c| c[i])).collect()
}

fn coordinates(v: &Vector) -> Vec<f64> {
    let mut out = Vec::new();
    for g in &v.geometries {
        g.points(&mut |p| out.extend(p));
    }
    out
}

/// The differences of a case, reported together.
#[derive(Default)]
struct Report {
    failed: Vec<String>,
}

/// The library's tolerance for its exact values off Windows (another C library's mathematics).
const RTOL: f64 = if cfg!(windows) { 0.0 } else { 1e-5 };

impl Report {
    /// Values within `rtol` of the reference plus `atol` (0 and 0: the same bits), NaN where it is.
    fn close(&mut self, got: &[f64], want: &[f64], rtol: f64, atol: f64, what: &str) {
        if got.len() != want.len() {
            return self.failed.push(format!("{what}: {} values, not {}", got.len(), want.len()));
        }
        let (mut bad, mut worst, mut at) = (0, 0.0f64, 0);
        for (k, (&a, &b)) in got.iter().zip(want).enumerate() {
            if a == b || (a.is_nan() && b.is_nan()) {
                continue;
            }
            let d = (a - b).abs();
            if d.is_nan() || d > atol + rtol * b.abs() {
                bad += 1;
                if d.is_nan() || d > worst {
                    (worst, at) = (d, k);
                }
            }
        }
        if bad > 0 {
            self.failed.push(format!(
                "{what}: {bad} of {} differ, the most at {at}: {} not {} ({worst:e})",
                got.len(),
                got[at],
                want[at]
            ));
        }
    }

    /// The same bits on Windows; within [`RTOL`] elsewhere.
    fn exact(&mut self, got: &[f64], want: &[f64], what: &str) {
        self.close(got, want, RTOL, 0.0, what);
    }
}

/// The largest absolute and relative differences (for the report of a run).
fn largest(got: &[f64], want: &[f64]) -> (f64, f64) {
    got.iter().zip(want).filter(|(a, b)| a.is_finite() && b.is_finite()).fold((0.0, 0.0), |(d, r), (a, b)| {
        let x = (a - b).abs();
        (f64::max(d, x), if *b == 0.0 { r } else { f64::max(r, x / b.abs()) })
    })
}

fn check(name: &str) {
    if !have_gdal() {
        return;
    }
    let c = Case::load(name);
    let dir = Folder::new(name);
    // the full case has two habitat rasters of different grids: by path; the others as habitat_maps
    let (inputs, params) = c.inputs(&dir.0, name == "coastal_full");
    let out = try_run(inputs, params).unwrap();
    let mut r = Report::default();
    let names = |key: &str| -> Vec<String> { serde_json::from_value(c.meta[key].clone()).unwrap() };

    r.exact(&coordinates(layer(&out, "exposure")), c.array("out/shore_xy"), "shore_xy");
    r.exact(&field(&out, "exposure", "shore_id"), c.array("out/shore_id"), "shore_id");
    let n = c.array("out/shore_id").len();
    for k in names("exposure_fields") {
        r.exact(&field(&out, "exposure", &k), c.array(&format!("out/exposure_{k}")), &k);
    }
    for k in ["surge", "relief", "slr"] {
        if names("intermediate_fields").iter().any(|f| f == k) {
            r.exact(&field(&out, "intermediate", k), c.array(&format!("out/intermediate_{k}")), k);
        }
    }
    let Value::Table(protection) = &out["habitat_protection"] else { panic!() };
    assert_eq!(protection.columns, names("habitat_protection_header"));
    r.exact(&protection.rows.concat(), c.array("out/habitat_protection"), "habitat_protection");

    // fetch and waves. Off Windows the case in longitude and latitude is not InVEST's projection bit for bit
    // (another PROJ and C library): the library's looser tolerances there
    let same_projection = name != "coastal_lonlat" || cfg!(windows);
    let (rtol, atol) = if same_projection { (1e-9, 1e-7) } else { (1e-6, 1e-6) };
    let exact_if_same = |r: &mut Report, got: &[f64], want: &[f64], what: &str| {
        if same_projection { r.exact(got, want, what) } else { r.close(got, want, 1e-5, 0.0, what) }
    };
    let by_sector = |p: &str| -> Vec<String> { SECTORS.iter().map(|d| format!("{p}_{d}")).collect() };
    let fdepth = table(&out, "fetch", &by_sector("fdepth"));
    exact_if_same(&mut r, &fdepth, c.array("out/fdepth"), "fdepth");
    let at_shore = table(&out, "fetch", &names("wwiii_at_shore_fields"));
    exact_if_same(&mut r, &at_shore, c.array("out/wwiii_at_shore"), "wwiii_at_shore");
    let fdist = table(&out, "fetch", &by_sector("fdist"));
    r.close(&fdist, c.array("out/fdist"), 0.0, atol, "fdist");
    let same = fdist.iter().zip(c.array("out/fdist")).filter(|(a, b)| a == b).count();
    let most = same as f64 > 0.9 * fdist.len() as f64;
    assert!(!same_projection || most, "{same} of {} fetch lengths are InVEST's", fdist.len());
    r.close(&field(&out, "fetch", "REI"), c.array("out/rei"), rtol, 1e-9, "REI");
    let ends: Vec<f64> = coordinates(layer(&out, "fetch_rays"));
    r.close(&ends, c.array("out/ray_ends"), 0.0, atol, "ray_ends");
    exact_if_same(&mut r, &field(&out, "wave_energies", "E_ocean"), c.array("out/wave_E_ocean"), "E_ocean");
    for k in ["E_local", "Eo_El_diff", "maxH_local", "minH_local", "maxT_local", "minT_local"] {
        r.close(&field(&out, "wave_energies", k), c.array(&format!("out/wave_{k}")), rtol, 1e-12, k);
    }
    let Some(Column::Texts(kind)) = layer(&out, "wave_energies").column("max_E_type") else { panic!() };
    assert_eq!(*kind, names("max_E_type"));
    r.close(&field(&out, "intermediate", "wind"), c.array("out/intermediate_wind"), rtol, 1e-9, "wind");
    r.close(&field(&out, "intermediate", "wave"), c.array("out/intermediate_wave"), rtol, 1e-12, "wave");

    // the library's own values: the same kernels, the waves by the system's tanh and not numpy's
    r.exact(&fdist, c.array("lib/fdist"), "the library's fdist");
    r.exact(&ends, c.array("lib/ray_ends"), "the library's ray_ends");
    r.exact(&fdepth, c.array("lib/fdepth"), "the library's fdepth");
    r.exact(&field(&out, "fetch", "REI"), c.array("lib/rei"), "the library's REI");
    for k in ["E_ocean", "E_local", "Eo_El_diff", "maxH_local", "minH_local", "maxT_local", "minT_local"] {
        let got = field(&out, "wave_energies", k);
        let want = c.array(&format!("lib/{k}"));
        let (d, rel) = largest(&got, want);
        if d > 0.0 {
            println!("{name} {k} against the library: {d:e} ({rel:e} relative)");
        }
        let lib_rtol = if cfg!(windows) { 1e-12 } else { rtol };
        r.close(&got, want, lib_rtol, 1e-12, &format!("the library's {k}"));
    }

    // the rasters
    let raster = |r: &mut Report, port: &str, key: &str| {
        let Value::Map(m) = &out[port] else { panic!("{port}") };
        let info = &c.meta[format!("raster_{key}")];
        let gt: Vec<f64> = serde_json::from_value(info["gt"].clone()).unwrap();
        r.exact(&m.grid.transform, &gt, &format!("{port}'s grid"));
        let nodata = info["nodata"].as_f64().unwrap();
        let want: Vec<f64> =
            c.array(&format!("out/raster_{key}")).iter().map(|&v| if v == nodata { f64::NAN } else { v }).collect();
        r.exact(&m.data, &want, port);
    };
    raster(&mut r, "bathymetry", "negative_bathymetry");
    raster(&mut r, "relief", "positive_dem");
    if c.meta["case"]["population"] == true {
        raster(&mut r, "population", "clipped_projected_pop");
    } else {
        assert!(!out.contains_key("population"));
    }
    if c.meta["case"]["geomorphology"] == true {
        let missing = field(&out, "missing_geomorphology", "shore_id");
        r.exact(&missing, c.array("out/geomorphology_missing"), "missing_geomorphology");
    } else {
        assert!(!out.contains_key("missing_geomorphology"));
    }
    assert_eq!(layer(&out, "exposure").len(), n);
    assert!(r.failed.is_empty(), "{name}:\n{}", r.failed.join("\n"));
}

#[test]
fn coastal_with_every_input_matches_invest() {
    check("coastal_full");
}

#[test]
fn coastal_with_the_required_inputs_matches_invest() {
    check("coastal_required");
}

#[test]
fn coastal_in_longitude_and_latitude_matches_invest() {
    check("coastal_lonlat");
}

#[test]
fn coastal_is_the_same_with_one_thread_and_four() {
    if !have_gdal() {
        return;
    }
    let c = Case::load("coastal_required");
    let dir = Folder::new("threads");
    let run = |threads| {
        terraflux_ops::threads::set_kernel_threads(threads);
        let (inputs, params) = c.inputs(&dir.0, false);
        try_run(inputs, params).unwrap()
    };
    let (a, b) = (run(1), run(4));
    for port in ["exposure", "fetch", "wave_energies"] {
        let (a, b) = (layer(&a, port), layer(&b, port));
        assert_eq!(a.attributes.len(), b.attributes.len());
        for ((name, x), (_, y)) in a.attributes.iter().zip(&b.attributes) {
            match (x, y) {
                (Column::Numbers(x), Column::Numbers(y)) => {
                    assert!(x.iter().zip(y).all(|(x, y)| x.to_bits() == y.to_bits()), "{port} {name}");
                }
                _ => assert_eq!(x, y, "{port} {name}"),
            }
        }
    }
}

/// A computed population of whole numbers is as a float32 file of them: no warp rounds it.
#[test]
fn coastal_does_not_round_a_computed_population_of_whole_numbers() {
    if !have_gdal() {
        return;
    }
    let c = Case::load("coastal_full");
    let dir = Folder::new("population");
    let (inputs, params) = c.inputs(&dir.0, true);
    let (grid, data) = c.raster("population");
    let whole: Vec<f64> = data.iter().map(|v| v.round()).collect();
    let file = dir.0.join("whole.tif");
    let nodata = c.meta["rasters"]["population"]["nodata"].as_f64().unwrap();
    let filled = whole.iter().map(|&v| if v.is_nan() { nodata } else { v }).collect();
    let band = Band { name: None, data: filled };
    let raster = Raster { grid: grid.clone(), bands: vec![band], dtype: DataType::F32, nodata: Some(nodata) };
    raster.write(&file).unwrap();
    terraflux_gdal::set_crs(&file, grid.geo.wkt.as_ref().unwrap()).unwrap();
    let run = |population: Value| {
        let mut i = inputs.clone();
        i.insert("population".into(), population);
        try_run(i, params.clone()).unwrap()
    };
    let of_file = run(rasters(&file.to_string_lossy()));
    let of_map = run(Value::Map(Map::new(Arc::new(grid), whole)));
    let cells = |out: &Outputs| {
        let Value::Map(m) = &out["population"] else { panic!() };
        m.data.clone()
    };
    let (a, b) = (cells(&of_file), cells(&of_map));
    assert!(a.iter().any(|v| v.is_finite() && v.fract() != 0.0), "the warp of the population gives fractions");
    assert_eq!(a.len(), b.len());
    assert!(a.iter().zip(b.iter()).all(|(a, b)| a.to_bits() == b.to_bits()), "the map's population was rounded");
    assert_eq!(field(&of_file, "exposure", "population"), field(&of_map, "exposure", "population"));
}

/// The habitats as InVEST's table of files, the protection distance by its name.
#[test]
fn coastal_takes_invests_habitat_table() {
    if !have_gdal() {
        return;
    }
    let c = Case::load("coastal_required");
    let dir = Folder::new("table");
    let (mut inputs, mut params) = c.inputs(&dir.0, false);
    let want = try_run(inputs.clone(), params.clone()).unwrap();
    let mut text = String::from("id,path,rank,protection distance (m)\n");
    for h in c.meta["habitats"].as_array().unwrap() {
        let id = h["id"].as_str().unwrap();
        let file = if h["kind"] == "vector" {
            let file = format!("{id}.gpkg");
            terraflux_gdal::write_vector(dir.0.join(&file), id, &c.vector(id)).unwrap();
            file
        } else {
            c.file(id, &dir.0);
            format!("{id}.tif")
        };
        text += &format!("{id},{file},{},{}\n", h["rank"], h["distance"]);
    }
    let table = dir.0.join("habitats.csv");
    std::fs::write(&table, text).unwrap();
    params.insert("habitats".into(), table.to_string_lossy().into_owned().into());
    inputs.remove("habitat_polygons");
    inputs.remove("habitat_maps");
    let got = try_run(inputs, params).unwrap();
    assert_eq!(field(&got, "exposure", "exposure"), field(&want, "exposure", "exposure"));
}

#[test]
fn coastal_checks_its_inputs() {
    if !have_gdal() {
        return;
    }
    let c = Case::load("coastal_required");
    let dir = Folder::new("checks");
    let (inputs, params) = c.inputs(&dir.0, false);
    let says = |inputs: &BTreeMap<String, Value>, params: &serde_json::Map<String, serde_json::Value>, text: &str| {
        let e = try_run(inputs.clone(), params.clone()).map(|_| ()).unwrap_err();
        assert!(e.contains(text), "{e:?} lacks {text:?}");
    };
    let with = |key: &str, v: serde_json::Value| {
        let mut p = params.clone();
        p.insert(key.into(), v);
        p
    };
    let input = |key: &str, v: Value| {
        let mut i = inputs.clone();
        i.insert(key.into(), v);
        i
    };
    says(&inputs, &with("model_resolution", 0.into()), "must be > 0");
    says(&inputs, &with("population_radius", 100.into()), "population and population_radius together");
    says(&inputs, &with("geomorphology_fill_value", 3.into()), "geomorphology_fill_value together");
    says(&inputs, &with("slr_field", "trend".into()), "slr and slr_field together");
    let reef = |rank: i64, distance: f64| serde_json::json!([{"id": "reef", "rank": rank, "distance": distance}]);
    says(&inputs, &with("habitats", reef(7, 100.0)), "the rank goes from 1 to 5, got 7");
    says(&inputs, &with("habitats", reef(1, -1.0)), "the protection distance must be >= 0");
    says(
        &inputs,
        &with("habitats", serde_json::json!([{"id": "kelp", "rank": 1, "distance": 1}])),
        "habitat 'kelp': give its data, rank and protection distance",
    );
    let aoi = terraflux_gdal::reproject_vector(&c.vector("aoi"), "EPSG:4326").unwrap();
    says(&input("aoi", Value::Vector(Arc::new(aoi))), &params, "projected CRS");
    let mut far = c.vector("wwiii");
    for g in &mut far.geometries {
        let Geometry::Point(p) = g else { panic!() };
        p[0] += 5e6;
    }
    says(&input("wwiii", Value::Vector(Arc::new(far))), &params, "no Wave Watch III point");
    let mut lacking = c.vector("wwiii");
    lacking.attributes.retain(|(n, _)| n != "REI_V22");
    says(&input("wwiii", Value::Vector(Arc::new(lacking))), &params, "lack the field(s) ['REI_V22']");
    let mut inland = c.vector("aoi");
    for g in &mut inland.geometries {
        let Geometry::Polygon(rings) = g else { panic!() };
        rings.iter_mut().flatten().for_each(|p| p[0] -= 3e4);
    }
    says(&input("aoi", Value::Vector(Arc::new(inland))), &params, "no shoreline was found");
}
