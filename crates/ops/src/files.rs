//! Rasters read and written by nodes of the graph (`raster.read`, `raster.write`): data brought into a model
//! and results kept, as steps of the model like any other.
//!
//! Reading a raster reads its headers only: the node gives [`Rasters`], files on disk read where and as finely
//! as needed (the viewer reads the windows it shows, at the resolution of the screen); an operator that needs
//! a map or a stack in memory gets it read whole when it runs (the engine does it, see [`Rasters::map`]). A
//! folder, or a pattern such as `forest/*.tif`, gives a series: a layer per file, all of the same grid.
//!
//! The paths of these nodes are relative to the model's folder until the model is expanded
//! (`terraflux_graph::submodel::expand` makes them absolute).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use terraflux_graph::{Access, OpSignature, PortSpec, Type};
use terraflux_raster::image::Image;
use terraflux_raster::part::Part;
use terraflux_raster::tiff::{TiledWriter, Window};
use terraflux_raster::{Band, DataType, Grid, Raster};

use crate::check::Check;
use crate::{Args, Ctx, Error, Key, Map, Operator, Outputs, Registry, Result, Stack, Value, outputs};

pub fn register(r: &mut Registry) {
    r.add(Arc::new(Read));
    r.add(Arc::new(Write));
}

/// The most cells a map read whole may have (16 GB as numbers); larger rasters are shown and copied, not held.
pub const MOST_CELLS: usize = 2_000_000_000;

/// A GeoTIFF of a projection of its own (no EPSG code: a country's Albers, ArcGIS's), read by Terraflux itself:
/// its keys do not name the projection, its WKT from GDAL does (when GDAL is there).
pub fn own_crs(path: &Path, geo: &mut terraflux_raster::GeoTags) {
    if geo.wkt.is_none()
        && geo.epsg().is_none()
        && geo.geokeys.is_some()
        && let Ok(d) = terraflux_gdal::Dataset::open(path)
    {
        geo.wkt = d.meta.grid.geo.wkt.clone();
    }
}

/// A raster read whole by Terraflux itself (GeoTIFF), its coordinate system known when it has no EPSG code
/// ([`own_crs`]).
pub fn read_raster(path: &Path) -> std::result::Result<terraflux_raster::Raster, terraflux_raster::Error> {
    let mut r = terraflux_raster::Raster::read(path)?;
    own_crs(path, &mut r.grid.geo);
    Ok(r)
}

/// A raster file read whole for a check run: the window of it and one cell in every few, as the file's metadata
/// say (GeoTIFF by Terraflux, any other format by GDAL).
pub fn read_raster_checked(path: &Path, check: &Check) -> Result<terraflux_raster::Raster> {
    let file = File::open(path)?.checked(check)?;
    let meta = file.meta();
    let bands = (0..meta.bands.len().max(1))
        .map(|b| file.read_band(b).map(|data| Band { name: meta.bands.get(b).and_then(|x| x.name.clone()), data }))
        .collect::<Result<Vec<_>>>()?;
    Ok(Raster { grid: meta.grid.clone(), bands, dtype: meta.dtype, nodata: meta.nodata })
}

/// A raster file: read by Terraflux itself (GeoTIFF: the fastest, exactly), or by GDAL (any other format, and
/// TIFFs Terraflux does not read, such as JPEG-compressed ones).
pub enum File {
    Own(Image),
    Gdal(terraflux_gdal::Dataset),
    /// A part of another file, one cell in every few (a check run).
    View(Box<View>),
}

/// A file seen through a window and a coarser grid ([`Part`]): its cells are the nearest of the file's, its
/// metadata those of the file with the grid of the part, so what reads it never meets the rest of the file.
pub struct View {
    inner: File,
    part: Part,
    meta: Raster,
}

impl View {
    fn new(inner: File, part: Part) -> View {
        let mut meta = inner.meta().clone();
        meta.grid = part.grid(&meta.grid);
        View { inner, part, meta }
    }

    /// A band's cells at every `step`-th row and column of a window of the view.
    fn sample(&self, band: usize, win: Window, step: usize) -> Result<Vec<f32>> {
        let step = step.max(1);
        let s = self.part.step as i64;
        let (ow, oh) = (win.width.div_ceil(step), win.height.div_ceil(step));
        // the file's cell of each of the view's: the middle of its block
        let inside = |k: usize, start: i64, n: usize| {
            let at = start + (k * step) as i64;
            at >= 0 && (at as usize) < n
        };
        let from = Window {
            x0: self.part.col as i64 + win.x0 * s + s / 2,
            y0: self.part.row as i64 + win.y0 * s + s / 2,
            width: win.width * self.part.step,
            height: win.height * self.part.step,
        };
        let mut v = self.inner.sample(band, from, step * self.part.step)?;
        let (cols, rows) = (self.part.columns(), self.part.rows());
        for i in 0..oh {
            for j in 0..ow {
                if !inside(i, win.y0, rows) || !inside(j, win.x0, cols) {
                    v[i * ow + j] = f32::NAN;
                }
            }
        }
        Ok(v)
    }

    /// A window of the view, exactly (NaN outside it): read from the file a few rows of the view at a time.
    fn read_window(&self, band: usize, win: Window) -> Result<Vec<f64>> {
        let mut out = vec![f64::NAN; win.width * win.height];
        let (cols, rows) = (self.part.columns() as i64, self.part.rows() as i64);
        let (c0, c1) = (win.x0.max(0), (win.x0 + win.width as i64).min(cols));
        let (r0, r1) = (win.y0.max(0), (win.y0 + win.height as i64).min(rows));
        if c0 >= c1 || r0 >= r1 {
            return Ok(out);
        }
        let from: Vec<usize> = (c0..c1).map(|c| self.part.source_col(c as usize)).collect();
        let (left, right) = (from[0], from[from.len() - 1]);
        let width = right - left + 1;
        let mut r = r0;
        while r < r1 {
            let end = (r + 16).min(r1);
            let at: Vec<usize> = (r..end).map(|k| self.part.source_row(k as usize)).collect();
            let (top, bottom) = (at[0], at[at.len() - 1]);
            let block = self
                .inner
                .read_window(band, Window { x0: left as i64, y0: top as i64, width, height: bottom - top + 1 })?;
            for (k, &sr) in at.iter().enumerate() {
                let to = (r + k as i64 - win.y0) as usize * win.width + (c0 - win.x0) as usize;
                for (j, &sc) in from.iter().enumerate() {
                    out[to + j] = block[(sr - top) * width + (sc - left)];
                }
            }
            r = end;
        }
        Ok(out)
    }
}

impl File {
    pub fn open(path: &Path) -> Result<File> {
        // on the web: GDAL alone (its /vsicurl/ reads the windows asked for, by ranges of bytes, not the whole file)
        let name = path.to_string_lossy();
        if terraflux_graph::is_remote(&name) {
            let at = terraflux_graph::remote_path(&name).unwrap_or_else(|| name.trim().to_string());
            return terraflux_gdal::Dataset::open(&at).map(File::Gdal).map_err(Error::msg);
        }
        let tiff = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("tif") || e.eq_ignore_ascii_case("tiff"));
        let own = if tiff { Some(Image::open(path)) } else { None };
        match own {
            Some(Ok(mut i)) => {
                own_crs(path, &mut i.meta.grid.geo);
                Ok(File::Own(i))
            }
            other => match terraflux_gdal::Dataset::open(path) {
                Ok(d) => Ok(File::Gdal(d)),
                Err(e) => Err(Error::msg(match other {
                    Some(Err(own)) => format!("{}: {own}; and GDAL: {e}", path.display()),
                    _ => format!("{}: {e}", path.display()),
                })),
            },
        }
    }

    pub fn meta(&self) -> &Raster {
        match self {
            File::Own(i) => &i.meta,
            File::Gdal(d) => &d.meta,
            File::View(v) => &v.meta,
        }
    }

    /// The file for a check run: a window of it, one cell in every few; itself when that changes nothing.
    pub fn checked(self, check: &Check) -> Result<File> {
        let what = self.path().display().to_string();
        let part = check.part_of(&self.meta().grid, &what)?;
        if part.is_whole(&self.meta().grid) {
            return Ok(self);
        }
        Ok(File::View(Box::new(View::new(self, part))))
    }

    /// Whether it is a part of a file, or a coarser one (a check run's).
    pub fn is_view(&self) -> bool {
        matches!(self, File::View(_))
    }

    pub fn path(&self) -> PathBuf {
        match self {
            File::Own(i) => i.path.clone(),
            File::Gdal(d) => PathBuf::from(d.path()),
            File::View(v) => v.inner.path(),
        }
    }

    /// The height of its blocks (strips or tiles).
    pub fn block_rows(&self) -> usize {
        match self {
            File::Own(i) => i.block_rows(),
            File::Gdal(d) => d.block_rows,
            File::View(v) => (v.inner.block_rows() / v.part.step).max(1),
        }
    }

    /// Who reads it: "Terraflux" or GDAL's driver.
    pub fn reader(&self) -> String {
        match self {
            File::Own(_) => "Terraflux".into(),
            File::Gdal(d) => format!("GDAL {}", d.driver),
            File::View(v) => v.inner.reader(),
        }
    }

    /// A band's cells at every `step`-th row and column of a window, as f32 (no-data values as they are).
    pub fn sample(&self, band: usize, win: Window, step: usize) -> Result<Vec<f32>> {
        match self {
            File::Own(i) => i.sample(band, win, step).map_err(|e| Error::msg(e.to_string())),
            File::View(v) => v.sample(band, win, step),
            File::Gdal(d) => {
                let step = step.max(1);
                let (w, h) = (d.meta.grid.width as i64, d.meta.grid.height as i64);
                let (ow, oh) = (win.width.div_ceil(step), win.height.div_ceil(step));
                let mut out = vec![f32::NAN; ow * oh];
                // the output's columns and rows over the image, and the cells they span
                let first = |start: i64| -> usize { if start >= 0 { 0 } else { ((-start) as usize).div_ceil(step) } };
                let (j0, i0) = (first(win.x0), first(win.y0));
                let past = |start: i64, size: i64, n: usize| -> usize {
                    (0..n).take_while(|&k| start + ((k * step) as i64) < size).count()
                };
                let (j1, i1) = (past(win.x0, w, ow), past(win.y0, h, oh));
                if j0 >= j1 || i0 >= i1 {
                    return Ok(out);
                }
                let (x, y) = (win.x0 + (j0 * step) as i64, win.y0 + (i0 * step) as i64);
                let cw = ((win.x0 + (j1 * step) as i64).min(w) - x) as usize;
                let ch = ((win.y0 + (i1 * step) as i64).min(h) - y) as usize;
                let (bw, bh) = (j1 - j0, i1 - i0);
                let v = d.read(band, x as usize, y as usize, cw, ch, bw, bh).map_err(Error::msg)?;
                for r in 0..bh {
                    for c in 0..bw {
                        out[(i0 + r) * ow + j0 + c] = v[r * bw + c] as f32;
                    }
                }
                Ok(out)
            }
        }
    }

    /// A window's cells at full resolution, exactly (no-data values as they are; NaN outside the image).
    pub fn read_window(&self, band: usize, win: Window) -> Result<Vec<f64>> {
        match self {
            File::Own(i) => i.read_window(band, win).map_err(|e| Error::msg(e.to_string())),
            File::View(v) => v.read_window(band, win),
            File::Gdal(d) => {
                let (w, h) = (d.meta.grid.width as i64, d.meta.grid.height as i64);
                let mut out = vec![f64::NAN; win.width * win.height];
                let (x0, y0) = (win.x0.max(0), win.y0.max(0));
                let (x1, y1) = ((win.x0 + win.width as i64).min(w), (win.y0 + win.height as i64).min(h));
                if x0 >= x1 || y0 >= y1 {
                    return Ok(out);
                }
                let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
                let v = d.read(band, x0 as usize, y0 as usize, cw, ch, cw, ch).map_err(Error::msg)?;
                for r in 0..ch {
                    let to = (y0 - win.y0) as usize + r;
                    let at = to * win.width + (x0 - win.x0) as usize;
                    out[at..at + cw].copy_from_slice(&v[r * cw..(r + 1) * cw]);
                }
                Ok(out)
            }
        }
    }

    /// A whole band, exactly.
    pub fn read_band(&self, band: usize) -> Result<Vec<f64>> {
        match self {
            File::Own(i) => i.read_band(band).map_err(|e| Error::msg(e.to_string())),
            File::View(v) => {
                v.read_window(band, Window { x0: 0, y0: 0, width: v.part.columns(), height: v.part.rows() })
            }
            File::Gdal(d) => {
                let (w, h) = (d.meta.grid.width, d.meta.grid.height);
                d.read(band, 0, 0, w, h, w, h).map_err(Error::msg)
            }
        }
    }
}

/// A layer of [`Rasters`]: its name, its file and band, its no-data value.
#[derive(Debug, Clone)]
pub struct Layer {
    pub name: String,
    pub image: usize,
    pub band: usize,
    pub nodata: Option<f64>,
}

/// Rasters on disk of one grid, by layer: a file's bands, or a band of each file of a series.
pub struct Rasters {
    pub grid: Arc<Grid>,
    pub layers: Vec<Layer>,
    pub images: Vec<Arc<File>>,
    /// The layer a map of these rasters is (the band chosen).
    pub chosen: usize,
    /// Whether that band was asked for (`raster.read`'s `band`): a port of any value (map algebra's) takes it
    /// alone, as a map, not every band as a stack.
    pub picked: bool,
    /// Whether the files are of different grids (tiles of a region, say): each layer is on its file's grid, and
    /// they make no stack.
    pub mixed: bool,
    /// The bands read whole so far, by file and band: shared by the views of the same rasters (another layer
    /// chosen, the chosen layer alone), so a band is read once whichever port asks for it.
    whole: Whole,
}

/// The bands read whole, by file and band, shared by the views of the same rasters.
type Whole = Arc<Mutex<HashMap<(usize, usize), Arc<Vec<f64>>>>>;

impl std::fmt::Debug for Rasters {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let paths: Vec<PathBuf> = self.images.iter().map(|i| i.path()).collect();
        write!(f, "Rasters({} x {}, {} layers, {paths:?})", self.grid.width, self.grid.height, self.layers.len())
    }
}

/// The extensions of the rasters a folder's files are taken as (GeoTIFF, and GDAL's usual formats).
pub const RASTER_EXTENSIONS: [&str; 16] =
    ["tif", "tiff", "img", "vrt", "nc", "jp2", "hdf", "h5", "asc", "grd", "rst", "sdat", "dem", "bil", "ecw", "kea"];

/// The extensions of the files of vector features GDAL reads (a folder's: not `.json`, often of something else).
pub const VECTOR_EXTENSIONS: [&str; 8] = ["gpkg", "shp", "geojson", "json", "fgb", "kml", "gml", "parquet"];

/// Whether a file name matches a pattern of `*` (any text) and `?` (a character), ignoring case.
pub(crate) fn matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) =
        (pattern.to_lowercase().chars().collect(), name.to_lowercase().chars().collect());
    // the classic two-pointer match with backtracking to the last star
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            mark = j;
            i += 1;
        } else if let Some(s) = star {
            i = s + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

/// The files a path names: itself, the rasters of a folder, or those matching a pattern (`*` and `?` in the
/// file's name or in its folders' names: `runs/*/landuse.tif`, a file of each run).
pub fn files_of(path: &str) -> Result<Vec<PathBuf>> {
    // (a file on the web: its address, not a pattern, whatever `?` it holds)
    if let Some(at) = terraflux_graph::remote_path(path) {
        return Ok(vec![PathBuf::from(at)]);
    }
    let p = Path::new(path);
    let raster = |q: &Path| {
        q.extension().is_some_and(|e| {
            let e = e.to_string_lossy().to_lowercase();
            RASTER_EXTENSIONS.contains(&e.as_str())
        })
    };
    let entries = |dir: &Path| -> Result<Vec<PathBuf>> {
        let d = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
        let mut v: Vec<PathBuf> = std::fs::read_dir(d)
            .map_err(|e| Error::msg(format!("{}: {e}", d.display())))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        v.sort();
        Ok(v)
    };
    let wild = |c: &std::path::Component| c.as_os_str().to_string_lossy().contains(['*', '?']);
    let found = if p.components().any(|c| wild(&c)) {
        // folder by folder: the names matching each pattern
        let parts: Vec<_> = p.components().collect();
        let mut at = vec![PathBuf::new()];
        for (k, c) in parts.iter().enumerate() {
            let last = k + 1 == parts.len();
            let mut next = Vec::new();
            for dir in &at {
                if wild(c) {
                    let pattern = c.as_os_str().to_string_lossy();
                    for q in entries(dir)? {
                        let name = q.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        if matches(&pattern, &name) && if last { q.is_file() && raster(&q) } else { q.is_dir() } {
                            next.push(q);
                        }
                    }
                } else {
                    let q = dir.join(c.as_os_str());
                    if !last || q.is_file() {
                        next.push(q);
                    }
                }
            }
            at = next;
        }
        at
    } else if p.is_dir() {
        entries(p)?.into_iter().filter(|q| q.is_file() && raster(q)).collect()
    } else {
        vec![p.to_path_buf()]
    };
    if found.is_empty() {
        return Err(Error::msg(format!("{path}: no raster")));
    }
    Ok(found)
}

/// The name of each file of a series: its stem, or its folder's name when the stems are all the same (a file
/// of each run).
fn series_names(files: &[PathBuf]) -> Vec<String> {
    let stem = |f: &PathBuf| f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let same = files.len() > 1 && files.iter().all(|f| stem(f) == stem(&files[0]));
    files
        .iter()
        .map(|f| match f.parent().and_then(Path::file_name) {
            Some(d) if same => d.to_string_lossy().into_owned(),
            _ => stem(f),
        })
        .collect()
}

impl Rasters {
    /// The rasters a path names (a file, a folder, a pattern), headers only; `band` chooses the layer of the
    /// map (by name, by 0-based number or as #1, #2...), `nodata` replaces the files' no-data value.
    pub fn open(path: &str, band: Option<&str>, nodata: Option<f64>) -> Result<Rasters> {
        Rasters::open_files(path, files_of(path)?, band, nodata)
    }

    /// The rasters of some files (those `path` names, or some of them).
    pub fn open_files(path: &str, files: Vec<PathBuf>, band: Option<&str>, nodata: Option<f64>) -> Result<Rasters> {
        Rasters::open_files_checked(path, files, band, nodata, None)
    }

    /// The rasters of some files for a check run (`check`): each file through the window and the coarser grid.
    pub fn open_files_checked(
        path: &str,
        files: Vec<PathBuf>,
        band: Option<&str>,
        nodata: Option<f64>,
        check: Option<&Check>,
    ) -> Result<Rasters> {
        if files.is_empty() {
            return Err(Error::msg(format!("{path}: no raster")));
        }
        let images: Vec<Arc<File>> = files
            .iter()
            .map(|f| {
                let file = File::open(f)?;
                match check {
                    Some(c) => file.checked(c),
                    None => Ok(file),
                }
                .map(Arc::new)
            })
            .collect::<Result<_>>()?;
        let grid = images[0].meta().grid.clone();
        let mut layers = Vec::new();
        if images.len() == 1 {
            let m = images[0].meta();
            for (b, name) in m.band_names().into_iter().enumerate() {
                layers.push(Layer { name, image: 0, band: b, nodata: nodata.or(m.nodata) });
            }
        } else {
            // every band of every file: a file's name, and its band's when it has more than one
            for (i, (img, stem)) in images.iter().zip(series_names(&files)).enumerate() {
                let names = img.meta().band_names();
                let many = names.len() > 1;
                for (b, band) in names.into_iter().enumerate() {
                    let name = if many { format!("{stem} {band}") } else { stem.clone() };
                    layers.push(Layer { name, image: i, band: b, nodata: nodata.or(img.meta().nodata) });
                }
            }
        }
        let chosen = match band {
            None => 0,
            Some(b) => match layers.iter().position(|l| l.name == b) {
                Some(i) => i,
                // (#2: the second band, also where a band is named by a number: a class's)
                None => b
                    .strip_prefix('#')
                    .map_or_else(|| b.parse::<usize>().ok(), |n| n.parse::<usize>().ok()?.checked_sub(1))
                    .filter(|&i| i < layers.len())
                    .ok_or_else(|| Error::msg(format!("{path} has no band {b:?}")))?,
            },
        };
        let mixed = images.iter().any(|i| !i.meta().grid.same_as(&grid));
        Ok(Rasters {
            grid: Arc::new(grid),
            layers,
            images,
            chosen,
            picked: band.is_some(),
            mixed,
            whole: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// The paths of the files, in order, for another machine to open the same rasters ([`Rasters::open_files`]);
    /// none when one is a part of a file (a check run's), which only this run has.
    pub fn paths(&self) -> Option<Vec<PathBuf>> {
        if self.images.iter().any(|i| i.is_view()) {
            return None;
        }
        Some(self.images.iter().map(|i| i.path()).collect())
    }

    /// The same rasters, another layer the map.
    pub fn choose(&self, layer: usize) -> Rasters {
        Rasters {
            grid: self.grid.clone(),
            layers: self.layers.clone(),
            images: self.images.clone(),
            chosen: layer.min(self.layers.len().saturating_sub(1)),
            picked: self.picked,
            mixed: self.mixed,
            whole: self.whole.clone(),
        }
    }

    /// The same rasters, their band asked for (or not).
    pub fn picking(mut self, picked: bool) -> Rasters {
        self.picked = picked;
        self
    }

    /// The chosen layer alone: what a map of these rasters is, on disk (a port of any value takes it as a map,
    /// not as a stack of every band).
    pub fn only_chosen(&self) -> Rasters {
        let k = self.chosen.min(self.layers.len().saturating_sub(1));
        Rasters {
            grid: Arc::new(self.grid_of(k).clone()),
            layers: self.layers.get(k).cloned().into_iter().collect(),
            images: self.images.clone(),
            chosen: 0,
            picked: self.picked,
            mixed: false,
            whole: self.whole.clone(),
        }
    }

    pub fn cells(&self) -> usize {
        self.grid.width * self.grid.height
    }

    /// Whether the rasters are parts of files, or coarser (a check run's): the files on disk are not what they hold.
    pub fn is_view(&self) -> bool {
        self.images.iter().any(|i| i.is_view())
    }

    /// The same rasters as files of their own (in the cache, named by the file, the part and its time), for an
    /// operator that works on the files themselves (GDAL's utilities, the tiled analyses): they then see the part
    /// and not the whole of the file. Itself when none is a view.
    pub fn materialized(&self) -> Result<Rasters> {
        if !self.is_view() {
            return Ok(self.choose(self.chosen).picking(self.picked));
        }
        let images = self
            .images
            .iter()
            .map(|f| -> Result<Arc<File>> {
                let File::View(v) = &**f else { return Ok(f.clone()) };
                let mut h = std::collections::hash_map::DefaultHasher::new();
                let src = v.inner.path();
                src.hash(&mut h);
                if let Ok(m) = std::fs::metadata(&src) {
                    (m.len(), m.modified().ok()).hash(&mut h);
                }
                (v.part.col, v.part.row, v.part.width, v.part.height, v.part.step).hash(&mut h);
                let at = crate::prepare::cache_dir().join(format!("view-{:016x}.tif", h.finish()));
                if at.is_file() {
                    crate::cache::touch(&at);
                } else {
                    let bands = (0..v.meta.bands.len().max(1))
                        .map(|b| {
                            let name = v.meta.bands.get(b).and_then(|x| x.name.clone());
                            f.read_band(b).map(|data| Band { name, data })
                        })
                        .collect::<Result<Vec<_>>>()?;
                    let raster =
                        Raster { grid: v.meta.grid.clone(), bands, dtype: v.meta.dtype, nodata: v.meta.nodata };
                    // (made under another name and renamed, so that a file there is never half-made)
                    let name = at.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let tmp = at.with_file_name(format!(".part-{}-{name}", std::process::id()));
                    crate::prepare::write_with_crs(&raster, &tmp)?;
                    std::fs::rename(&tmp, &at).map_err(|e| Error::msg(format!("{}: {e}", at.display())))?;
                }
                File::open(&at).map(Arc::new)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Rasters {
            grid: self.grid.clone(),
            layers: self.layers.clone(),
            images,
            chosen: self.chosen,
            picked: self.picked,
            mixed: self.mixed,
            whole: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// Whether the files are on the web (read over the network, by windows).
    pub fn is_remote(&self) -> bool {
        self.images.iter().any(|i| terraflux_graph::is_remote(&i.path().to_string_lossy()))
    }

    /// The grid of a layer (its file's).
    pub fn grid_of(&self, layer: usize) -> &Grid {
        &self.images[self.layers[layer].image].meta().grid
    }

    /// Refused when the files are of different grids.
    fn one_grid(&self, what: &str) -> Result<()> {
        if self.mixed {
            return Err(Error::msg(format!(
                "the files of {} are of different grids: {what} needs one (put them on one grid with raster.match, \
                 or join them with raster.mosaic)",
                self.images[0].path().parent().map_or(String::new(), |p| p.display().to_string())
            )));
        }
        Ok(())
    }

    pub fn dtype(&self) -> DataType {
        self.images[0].meta().dtype
    }

    /// A layer's cells at every `step`-th row and column of a window, as f32, NaN where there is no value.
    pub fn sample(&self, layer: usize, win: Window, step: usize) -> Result<Vec<f32>> {
        let l = &self.layers[layer];
        let mut v = self.images[l.image].sample(l.band, win, step)?;
        if let Some(nd) = l.nodata.filter(|n| !n.is_nan()) {
            let nd = nd as f32;
            for x in v.iter_mut() {
                if *x == nd {
                    *x = f32::NAN;
                }
            }
        }
        Ok(v)
    }

    /// A layer's cells in a window at full resolution, exactly, NaN where there is no value.
    pub fn window(&self, layer: usize, win: Window) -> Result<Vec<f64>> {
        let l = &self.layers[layer];
        let v = self.images[l.image].read_window(l.band, win)?;
        Ok(Band { name: None, data: v }.masked(l.nodata))
    }

    /// A layer read whole (once), NaN where there is no value; refused beyond [`MOST_CELLS`].
    pub fn read(&self, layer: usize) -> Result<Arc<Vec<f64>>> {
        let key = (self.layers[layer].image, self.layers[layer].band);
        if let Some(v) = self.whole.lock().unwrap().get(&key) {
            return Ok(v.clone());
        }
        let cells = self.grid_of(layer).cells();
        if cells > MOST_CELLS {
            return Err(Error::msg(format!(
                "{} has {:.1} billion cells ({:.0} GB as numbers): too many to hold in memory; it can be shown, \
                 copied and cut, and analysed in tiles",
                self.images[self.layers[layer].image].path().display(),
                cells as f64 / 1e9,
                cells as f64 * 8.0 / 1e9
            )));
        }
        let l = &self.layers[layer];
        let data = self.images[l.image].read_band(l.band)?;
        let data = Arc::new(Band { name: None, data }.masked(l.nodata));
        self.whole.lock().unwrap().insert(key, data.clone());
        Ok(data)
    }

    /// The chosen layer as a map (read whole).
    pub fn map(&self) -> Result<Map> {
        Ok(Map { grid: Arc::new(self.grid_of(self.chosen).clone()), data: self.read(self.chosen)? })
    }

    /// Every layer as a stack (read whole).
    pub fn stack(&self) -> Result<Stack> {
        self.one_grid("a stack")?;
        let layers = (0..self.layers.len()).map(|i| self.read(i)).collect::<Result<_>>()?;
        Ok(Stack {
            grid: self.grid.clone(),
            keys: self.layers.iter().map(|l| Key::Name(l.name.clone())).collect(),
            layers,
        })
    }
}

/// A value as an operator's port of type `want` takes it: rasters on disk read whole into a map (the chosen
/// layer) or a stack; others as they are.
pub fn as_port(v: Value, want: Type) -> Result<Value> {
    match (v, want) {
        (Value::Raster(r), Type::Stack) => Ok(Value::Stack(r.stack()?)),
        // (a part of a file, a check run's: the files themselves are not what an operator on files may read)
        (Value::Raster(r), Type::Raster) if r.is_view() => Ok(Value::Raster(Arc::new(r.materialized()?))),
        (Value::Raster(r), Type::Raster) => Ok(Value::Raster(r)),
        // a port of any value: every band of rasters of many (a stack), not only the first; the band asked for
        // alone, a map
        (Value::Raster(r), Type::Any) if r.layers.len() > 1 && !r.picked => Ok(Value::Stack(r.stack()?)),
        (Value::Raster(r), _) => Ok(Value::Map(r.map()?)),
        (v, _) => Ok(v),
    }
}

/// The metadata item that names a map of a series of maps of different grids (the files of a folder run once per
/// file, each on its own grid, make no stack to keep their names): never written to a file.
pub const LAYER_ITEM: &str = "terraflux_layer";

/// The name a map carries ([`LAYER_ITEM`]).
pub fn layer_name(v: &Value) -> Option<&str> {
    match v {
        Value::Map(m) => m.grid.geo.item(LAYER_ITEM),
        _ => None,
    }
}

/// A map named ([`LAYER_ITEM`]).
pub fn named(m: &Map, name: &str) -> Map {
    let mut grid = (*m.grid).clone();
    grid.geo.set_item(LAYER_ITEM, Some(name));
    Map { grid: Arc::new(grid), data: m.data.clone() }
}

/// A file name of a layer's file: `{name}` in it replaced by the layer's name (the characters a file name cannot
/// hold made `_`), or the layer's name put before the file's when it has none (`mspa/out.tif`:
/// `mspa/clc_r0c0_out.tif`).
pub fn layer_path(path: &str, name: &str) -> String {
    let name = file_name(name);
    if path.contains("{name}") {
        return path.replace("{name}", &name);
    }
    let p = Path::new(path);
    let file = p.file_name().map_or(String::new(), |f| f.to_string_lossy().into_owned());
    p.with_file_name(format!("{name}_{file}")).to_string_lossy().into_owned()
}

/// The layers of a value, by name, where one map is taken (a node runs once per layer, `raster.write` writes a file
/// per layer): a stack's, the bands of rasters on disk (each alone; none when one was chosen, `raster.read`'s
/// `band`), the maps of a series (by the names they carry, else a loop's steps, named 1, 2...); none for one map.
pub fn layers(v: &Value) -> Option<Vec<(String, Value)>> {
    match v {
        Value::Stack(s) => Some(
            s.keys
                .iter()
                .zip(&s.layers)
                .map(|(k, l)| (k.to_string(), Value::Map(Map { grid: s.grid.clone(), data: l.clone() })))
                .collect(),
        ),
        Value::Raster(r) if r.layers.len() > 1 && !r.picked => Some(
            r.layers
                .iter()
                .enumerate()
                .map(|(i, l)| (l.name.clone(), Value::Raster(Arc::new(r.choose(i).only_chosen()))))
                .collect(),
        ),
        Value::Series(items)
            if !items.is_empty() && items.iter().all(|v| matches!(v, Value::Map(_) | Value::Raster(_))) =>
        {
            Some(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (layer_name(v).map_or_else(|| (i + 1).to_string(), String::from), v.clone()))
                    .collect(),
            )
        }
        _ => None,
    }
}

struct Read;

impl Operator for Read {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "raster.read",
            "A raster: a file, or a folder or a pattern (forest/*.tif) for every raster in it as one stack (a \
             layer per band of each file, by the files' names; files of different grids are shown, and made one \
             grid by raster.match before they are a stack). Only their headers are read: they are shown at once \
             whatever their size, and read whole when a node needs them: one band where a node takes a raster \
             (the band chosen, else the first), every band where it takes a stack.",
            Access::Global,
        )
        .output(PortSpec::new("raster", Type::Raster, "the raster (or the stack of its bands, of the files)"))
        .param(PortSpec::new(
            "path",
            Type::Text,
            "a file, a folder (a stack) or a pattern, relative to the model's folder",
        ))
        .param(PortSpec::optional(
            "band",
            Type::Text,
            "the band where a node takes a raster or any value (map algebra), by name, by 0-based number, or as #1, \
             #2... whatever the names (default the first)",
        ))
        .param(PortSpec::optional("nodata", Type::Number, "a no-data value replacing the files'"))
        .param(PortSpec::optional(
            "first",
            Type::Integer,
            "a folder: only its first files, this many (to try the nodes after it on a few before all)",
        ))
        .param(PortSpec::optional(
            "workers",
            Type::Integer,
            "a folder whose files the nodes after it run on one by one: how many files at the same time (default \
             the threads; fewer for large files, each in memory while it runs)",
        ))
    }

    fn run(&self, ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let path: String = args.param("path", String::new())?;
        if path.is_empty() {
            return Err(Error::msg(format!("node {:?}: choose the file", args.node)));
        }
        let band = match args.params.get("band") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(b)) => Some(b.clone()),
            Some(v) => Some(v.to_string()),
        };
        let mut files = files_of(&path)?;
        if let Some(n) = args.opt_param::<usize>("first")? {
            files.truncate(n.max(1));
        }
        // (a check run: each file through the window and the coarser grid)
        let r =
            Rasters::open_files_checked(&path, files, band.as_deref(), args.opt_param::<f64>("nodata")?, ctx.check())?;
        // the rasters on disk, read whole only where a node needs a map (the band chosen) or a stack (every band);
        // the band chosen follows them through the operators that make new files of them
        Ok(outputs([("raster", Value::Raster(Arc::new(r)))]))
    }
}

struct Write;

impl Operator for Write {
    fn signature(&self) -> OpSignature {
        OpSignature::new(
            "raster.write",
            "Write a map, a stack (a band per map), the series of maps of a loop (a band per step) or rasters on \
             disk (copied in blocks, whatever their size) to a GeoTIFF file, in the smallest type that holds the \
             values unless one is given. With {name} in the file's name, a file per layer, {name} the layer's name \
             (mspa/{name}_mspa.tif: forest_2010_mspa.tif, forest_2020_mspa.tif...). Maps of different grids (the \
             files of a folder of tiles or regions, run one by one) make no file together: a file each, also \
             without {name}, each one's name before the file's (mspa/mspa.tif: mspa/clc_r0c0_mspa.tif...).",
            Access::Global,
        )
        .input(PortSpec::new("value", Type::Raster, "a map, a stack, a series of maps or rasters"))
        .output(PortSpec::new("path", Type::Text, "the file written (with {name}: a series of the files)"))
        .param(PortSpec::new(
            "path",
            Type::Text,
            "the file, relative to the model's folder (.tif); {name} in it: a file per layer, named by it",
        ))
        .param(
            PortSpec::optional("type", Type::Text, "the cell type: u8, i16, i32, f32, f64...")
                .choices(["u8", "i8", "u16", "i16", "u32", "i32", "u64", "i64", "f32", "f64"]),
        )
        .param(PortSpec::optional(
            "product",
            Type::Text,
            "the product of GuidosToolbox the map is (MSPA, FAD...), written as terraflux_product: by default that \
             of the operator that made it",
        ))
    }

    fn run(&self, _ctx: &mut Ctx, args: &Args) -> Result<Outputs> {
        let path: String = args.param("path", String::new())?;
        if path.is_empty() {
            return Err(Error::msg(format!("node {:?}: choose the file", args.node)));
        }
        let wanted = match args.opt_param::<String>("type")? {
            Some(t) => Some(DataType::parse(&t).ok_or_else(|| Error::msg(format!("unknown cell type {t:?}")))?),
            None => None,
        };
        let value = args.get("value").ok_or_else(|| Error::msg(format!("node {:?}: connect a value", args.node)))?;
        let product: Option<String> = args.opt_param::<String>("product")?.filter(|p| !p.is_empty());
        // a file per layer, `{name}` its name; also without it for maps of different grids (the files of a
        // folder of tiles, of regions), which make no file together: their names before the file's
        if path.contains("{name}") || of_grids(value) {
            let each = layers(value).unwrap_or_else(|| {
                let name = match value {
                    Value::Raster(r) => r.layers.get(r.chosen).map_or("1".into(), |l| l.name.clone()),
                    v => layer_name(v).unwrap_or("1").into(),
                };
                vec![(name, value.clone())]
            });
            let written = each
                .iter()
                .map(|(name, v)| {
                    write_raster(args.node, &layer_path(&path, name), v, wanted, product.as_deref()).map(Value::Text)
                })
                .collect::<Result<Vec<_>>>()?;
            return Ok(outputs([("path", Value::Series(written))]));
        }
        let written = write_raster(args.node, &path, value, wanted, product.as_deref())?;
        Ok(outputs([("path", Value::Text(written))]))
    }
}

/// Whether a value is maps of different grids: a series of them, or rasters on disk of files of different grids.
fn of_grids(v: &Value) -> bool {
    match v {
        Value::Series(items) => {
            let mut grids = items.iter().map(|x| match x {
                Value::Map(m) => Some(&m.grid),
                _ => None,
            });
            match grids.next().flatten() {
                Some(first) => grids.any(|g| g.is_some_and(|g| !g.same_as(first))),
                None => false,
            }
        }
        Value::Raster(r) => r.mixed && r.layers.len() > 1 && !r.picked,
        _ => false,
    }
}

/// A layer's name as a file's: the characters a file name cannot hold made `_`.
pub fn file_name(name: &str) -> String {
    name.chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect()
}

/// A map, a stack, a series of maps or rasters on disk written to a GeoTIFF (`path` made a .tif): the file written.
fn write_raster(
    node: &str,
    path: &str,
    value: &Value,
    wanted: Option<DataType>,
    product: Option<&str>,
) -> Result<String> {
    let path = Path::new(path).with_extension("tif");
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| Error::msg(format!("{}: {e}", dir.display())))?;
    }
    if let Value::Raster(r) = value {
        copy_as(r, &path, wanted, product)?;
        return Ok(path.to_string_lossy().into_owned());
    }
    let (grid, layers): (_, Vec<(Option<String>, &[f64])>) = match value {
        Value::Map(m) => (&*m.grid, vec![(None, m.data.as_slice())]),
        Value::Stack(s) => {
            (&*s.grid, s.keys.iter().zip(&s.layers).map(|(k, l)| (Some(k.to_string()), l.as_slice())).collect())
        }
        Value::Series(items) if !items.is_empty() && items.iter().all(|v| matches!(v, Value::Map(_))) => {
            let Value::Map(first) = &items[0] else { unreachable!() };
            let layers = items
                .iter()
                .enumerate()
                .filter_map(|(i, v)| match v {
                    Value::Map(m) => Some((Some(format!("{}", i + 1)), m.data.as_slice())),
                    _ => None,
                })
                .collect();
            (&*first.grid, layers)
        }
        v => return Err(Error::msg(format!("node {node:?}: a {:?} is not a raster", v.ty()))),
    };
    let refs: Vec<&[f64]> = layers.iter().map(|(_, d)| *d).collect();
    let (dtype, nodata) = DataType::fitting(&refs, wanted);
    // the product the values are, not that of the maps they were made from
    let mut grid = grid.clone();
    grid.geo.set_product(product);
    grid.geo.set_item(LAYER_ITEM, None);
    let raster = Raster {
        grid,
        bands: layers.into_iter().map(|(name, d)| Band { name, data: d.to_vec() }).collect(),
        dtype,
        nodata,
    };
    crate::prepare::write_with_crs(&raster, &path)?;
    Ok(path.to_string_lossy().into_owned())
}

/// A GeoTIFF written row by row, in order, never whole in memory: the rows are kept until they make a row of TIFF
/// tiles (512 x 512), which is then written; at most 512 rows and those of a push are held. One band, or several
/// pushed side by side.
pub struct RowsWriter {
    out: TiledWriter,
    grid: Grid,
    path: PathBuf,
    /// Each band's rows not yet written.
    pending: Vec<Vec<f64>>,
    done: usize,
}

impl RowsWriter {
    const TILE: usize = 512;

    pub fn create(path: &Path, grid: &Grid, name: &str, dtype: DataType, nodata: Option<f64>) -> Result<RowsWriter> {
        Self::create_bands(path, grid, &[name], dtype, nodata)
    }

    /// A GeoTIFF of a band per name.
    pub fn create_bands(
        path: &Path,
        grid: &Grid,
        names: &[&str],
        dtype: DataType,
        nodata: Option<f64>,
    ) -> Result<RowsWriter> {
        let bands = names.iter().map(|n| Some(n.to_string())).collect();
        let out = TiledWriter::create(path, grid, bands, dtype, nodata, Self::TILE, Some(6))
            .map_err(|e| Error::msg(format!("{}: {e}", path.display())))?;
        let pending = vec![Vec::new(); names.len()];
        Ok(RowsWriter { out, grid: grid.clone(), path: path.to_path_buf(), pending, done: 0 })
    }

    /// The next rows (a multiple of the width).
    pub fn push(&mut self, rows: impl IntoIterator<Item = f64>) -> Result<()> {
        self.pending[0].extend(rows);
        self.flush(false)
    }

    /// The next rows of every band, as many of each.
    pub fn push_bands(&mut self, rows: &[&[f64]]) -> Result<()> {
        if rows.len() != self.pending.len() || rows.iter().any(|r| r.len() != rows[0].len()) {
            return Err(Error::msg(format!("{}: as many rows of every band", self.path.display())));
        }
        for (p, r) in self.pending.iter_mut().zip(rows) {
            p.extend_from_slice(r);
        }
        self.flush(false)
    }

    fn flush(&mut self, last: bool) -> Result<()> {
        let (nx, ny, t) = (self.grid.width, self.grid.height, Self::TILE);
        while self.pending[0].len() >= t * nx || (last && !self.pending[0].is_empty()) {
            let h = t.min(ny - self.done);
            if self.pending[0].len() < h * nx {
                return Err(Error::msg(format!("{}: rows missing", self.path.display())));
            }
            for col in 0..nx.div_ceil(t) {
                let (x0, w) = (col * t, t.min(nx - col * t));
                let tiles: Vec<Vec<f64>> = self
                    .pending
                    .iter()
                    .map(|p| (0..h).flat_map(|y| p[y * nx + x0..y * nx + x0 + w].iter().copied()).collect())
                    .collect();
                let tiles: Vec<&[f64]> = tiles.iter().map(Vec::as_slice).collect();
                self.out
                    .write_tile(col, self.done / t, &tiles)
                    .map_err(|e| Error::msg(format!("{}: {e}", self.path.display())))?;
            }
            for p in &mut self.pending {
                p.drain(..h * nx);
            }
            self.done += h;
        }
        Ok(())
    }

    /// The last rows written and the file closed (with the grid's coordinate system).
    pub fn finish(mut self) -> Result<()> {
        self.flush(true)?;
        if self.done != self.grid.height {
            return Err(Error::msg(format!("{}: {} of {} rows", self.path.display(), self.done, self.grid.height)));
        }
        let err = |e: terraflux_raster::Error| Error::msg(format!("{}: {e}", self.path.display()));
        self.out.finish().map_err(err)?;
        // a CRS GDAL read (no GeoTIFF keys) given to the file by GDAL
        if self.grid.geo.geokeys.is_none()
            && let Some(wkt) = &self.grid.geo.wkt
        {
            terraflux_gdal::set_crs(&self.path, wkt).map_err(Error::msg)?;
        }
        Ok(())
    }
}

/// Copy rasters on disk to a tiled GeoTIFF, a band per layer, a band of blocks at a time (whatever their size);
/// in their type unless one is given.
pub fn copy(r: &Rasters, path: &Path, wanted: Option<DataType>) -> Result<()> {
    copy_as(r, path, wanted, None)
}

/// [`copy`], the product the rasters are written as terraflux_product (none: the files' own).
pub fn copy_as(r: &Rasters, path: &Path, wanted: Option<DataType>, product: Option<&str>) -> Result<()> {
    const TILE: usize = 256;
    r.one_grid("writing them to one file")?;
    let (w, h) = (r.grid.width, r.grid.height);
    let dtype = wanted.unwrap_or_else(|| r.dtype());
    // the no-data value: NaN for floats, else the files' or one outside the type's values
    let nodata = if dtype.is_float() {
        Some(f64::NAN)
    } else {
        r.layers[0].nodata.filter(|n| !n.is_nan()).or(Some(dtype.range().1))
    };
    // the layers' names as the bands' descriptions, but for a band that had none (its number stood for it)
    let names = r
        .layers
        .iter()
        .map(|l| {
            let described =
                r.images.get(l.image).and_then(|i| i.meta().bands.get(l.band)).is_none_or(|b| b.name.is_some());
            (described || l.name != l.band.to_string()).then(|| l.name.clone())
        })
        .collect();
    let err = |e: terraflux_raster::Error| Error::msg(format!("{}: {e}", path.display()));
    let mut grid = (*r.grid).clone();
    if product.is_some() {
        grid.geo.set_product(product);
    }
    let mut out = TiledWriter::create(path, &grid, names, dtype, nodata, TILE, Some(6)).map_err(err)?;
    for row in 0..h.div_ceil(TILE) {
        let rows = TILE.min(h - row * TILE);
        let win = Window { x0: 0, y0: (row * TILE) as i64, width: w, height: rows };
        let blocks: Vec<Vec<f64>> = (0..r.layers.len()).map(|l| r.window(l, win)).collect::<Result<_>>()?;
        for col in 0..w.div_ceil(TILE) {
            let (x0, cols) = (col * TILE, TILE.min(w - col * TILE));
            let tiles: Vec<Vec<f64>> = blocks
                .iter()
                .map(|b| {
                    let mut t = Vec::with_capacity(cols * rows);
                    for y in 0..rows {
                        t.extend_from_slice(&b[y * w + x0..y * w + x0 + cols]);
                    }
                    t
                })
                .collect();
            let refs: Vec<&[f64]> = tiles.iter().map(Vec::as_slice).collect();
            out.write_tile(col, row, &refs).map_err(err)?;
        }
    }
    out.finish().map_err(err)?;
    // a CRS GDAL read (no GeoTIFF keys) given to the file by GDAL
    if r.grid.geo.geokeys.is_none()
        && let Some(wkt) = &r.grid.geo.wkt
    {
        terraflux_gdal::set_crs(path, wkt).map_err(Error::msg)?;
    }
    Ok(())
}
