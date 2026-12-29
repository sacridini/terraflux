//! What the coastal vulnerability model (`services.coastal_vulnerability`) takes from GEOS, as shapely gives it to the
//! Python library: validity, `buffer(0)`, intersections with their arguments in the order given (it decides where a
//! ring starts), line merging, points along a line, distances. The geometries go in and out through WKB, so the
//! coordinates are GEOS's own.

use terraflux_raster::vector::Geometry;

use super::shapes::Codec;
use super::{G, Geos, Session, geos};
use crate::Result;

/// A session of GEOS with its geometries, destroyed together.
struct Handles<'s, 'a> {
    s: &'s Session<'a>,
    all: Vec<G>,
}

impl Handles<'_, '_> {
    fn keep(&mut self, h: G, what: &str) -> Result<G> {
        if h.is_null() {
            return Err(format!("GEOS could not {what}"));
        }
        self.all.push(h);
        Ok(h)
    }
}

impl Drop for Handles<'_, '_> {
    fn drop(&mut self) {
        for &h in &self.all {
            unsafe { self.s.destroy(h) };
        }
    }
}

fn with<T>(f: impl FnOnce(&'static Geos, &Session<'static>, &Codec<'_, 'static>) -> Result<T>) -> Result<T> {
    let g = geos().map_err(String::from)?;
    let s = g.session()?;
    let codec = Codec::new(&s)?;
    f(g, &s, &codec)
}

/// Whether each geometry is valid (an empty one is).
pub fn valid(geoms: &[Geometry]) -> Result<Vec<bool>> {
    with(|g, s, codec| {
        let mut h = Handles { s, all: Vec::new() };
        geoms
            .iter()
            .map(|geom| {
                if Codec::nothing(geom) {
                    return Ok(true);
                }
                let x = h.keep(unsafe { codec.read(geom) }?, "read a geometry")?;
                Ok(unsafe { (g.api.GEOSisValid_r)(s.ctx, x) } == 1)
            })
            .collect()
    })
}

/// The geometries, the invalid ones buffered by 0 (shapely's `buffer(0)`: 16 segments to a quarter of a circle).
pub fn valid_or_buffered(geoms: &[Geometry]) -> Result<Vec<Geometry>> {
    let ok = valid(geoms)?;
    with(|g, s, codec| {
        let a = &g.api;
        let mut h = Handles { s, all: Vec::new() };
        geoms
            .iter()
            .zip(&ok)
            .map(|(geom, &ok)| {
                if ok {
                    return Ok(geom.clone());
                }
                let x = h.keep(unsafe { codec.read(geom) }?, "read a geometry")?;
                unsafe {
                    let params = (a.GEOSBufferParams_create_r)(s.ctx);
                    if params.is_null() {
                        return Err("GEOS could not make the buffer's parameters".into());
                    }
                    (a.GEOSBufferParams_setQuadrantSegments_r)(s.ctx, params, 16);
                    let b = (a.GEOSBufferWithParams_r)(s.ctx, x, params, 0.0);
                    (a.GEOSBufferParams_destroy_r)(s.ctx, params);
                    let b = h.keep(b, "buffer a geometry")?;
                    codec.write(b)
                }
            })
            .collect()
    })
}

/// Every geometry's intersection with `mask`: `intersection(mask, geometry)` when `mask_first`, else
/// `intersection(geometry, mask)`; empty where they do not meet.
pub fn clip(geoms: &[Geometry], mask: &Geometry, mask_first: bool) -> Result<Vec<Geometry>> {
    with(|g, s, codec| {
        if Codec::nothing(mask) {
            return Ok(vec![Geometry::Empty; geoms.len()]);
        }
        let mut h = Handles { s, all: Vec::new() };
        let m = h.keep(unsafe { codec.read(mask) }?, "read a geometry")?;
        geoms
            .iter()
            .map(|geom| {
                if Codec::nothing(geom) {
                    return Ok(Geometry::Empty);
                }
                let x = h.keep(unsafe { codec.read(geom) }?, "read a geometry")?;
                let (a, b) = if mask_first { (m, x) } else { (x, m) };
                let i = h.keep(unsafe { (g.api.GEOSIntersection_r)(s.ctx, a, b) }, "intersect two geometries")?;
                unsafe { codec.write(i) }
            })
            .collect()
    })
}

/// Whether each point meets the area (its boundary counts), the area prepared.
pub fn points_intersect(area: &Geometry, points: &[[f64; 2]]) -> Result<Vec<bool>> {
    with(|g, s, codec| {
        if Codec::nothing(area) {
            return Ok(vec![false; points.len()]);
        }
        let a = &g.api;
        let mut h = Handles { s, all: Vec::new() };
        let x = h.keep(unsafe { codec.read(area) }?, "read a geometry")?;
        let prepared = unsafe { (a.GEOSPrepare_r)(s.ctx, x) };
        if prepared.is_null() {
            return Err("GEOS could not prepare a geometry".into());
        }
        let out = points
            .iter()
            .map(|p| {
                let pt = unsafe { (a.GEOSGeom_createPointFromXY_r)(s.ctx, p[0], p[1]) };
                if pt.is_null() {
                    return Err("GEOS could not make a point".to_string());
                }
                let r = unsafe { (a.GEOSPreparedIntersects_r)(s.ctx, prepared, pt) };
                unsafe { s.destroy(pt) };
                match r {
                    0 => Ok(false),
                    1 => Ok(true),
                    _ => Err("GEOS could not test an intersection".to_string()),
                }
            })
            .collect();
        unsafe { (a.GEOSPreparedGeom_destroy_r)(s.ctx, prepared) };
        out
    })
}

/// The lines of the area's intersection with each segment that meets it (`intersection(area, segment)`), where that
/// is a line or lines: points and mixed collections are left out.
pub fn lines_within(area: &Geometry, segments: &[[[f64; 2]; 2]]) -> Result<Vec<Geometry>> {
    with(|g, s, codec| {
        if Codec::nothing(area) {
            return Ok(Vec::new());
        }
        let a = &g.api;
        let mut h = Handles { s, all: Vec::new() };
        let x = h.keep(unsafe { codec.read(area) }?, "read a geometry")?;
        let prepared = unsafe { (a.GEOSPrepare_r)(s.ctx, x) };
        if prepared.is_null() {
            return Err("GEOS could not prepare a geometry".into());
        }
        let out = (|| -> Result<Vec<Geometry>> {
            let mut out = Vec::new();
            for seg in segments {
                let mut one = Handles { s, all: Vec::new() };
                let line = Geometry::LineString(seg.to_vec());
                let l = one.keep(unsafe { codec.read(&line) }?, "read a segment")?;
                match unsafe { (a.GEOSPreparedIntersects_r)(s.ctx, prepared, l) } {
                    0 => continue,
                    1 => {}
                    _ => return Err("GEOS could not test an intersection".into()),
                }
                let i = one.keep(unsafe { (a.GEOSIntersection_r)(s.ctx, x, l) }, "intersect two geometries")?;
                // LineString (1) and MultiLineString (5)
                if matches!(unsafe { (a.GEOSGeomTypeId_r)(s.ctx, i) }, 1 | 5) {
                    match unsafe { codec.write(i) }? {
                        Geometry::LineString(l) => out.push(Geometry::LineString(l)),
                        Geometry::MultiLineString(m) => out.extend(m.into_iter().map(Geometry::LineString)),
                        _ => {}
                    }
                }
            }
            Ok(out)
        })();
        unsafe { (a.GEOSPreparedGeom_destroy_r)(s.ctx, prepared) };
        out
    })
}

/// shapely's `linemerge` of lines (the other geometries are left out): a line, or lines.
pub fn line_merge(parts: &[Geometry]) -> Result<Geometry> {
    let mut lines = Vec::new();
    for p in parts {
        match p {
            Geometry::LineString(l) => lines.push(l.clone()),
            Geometry::MultiLineString(m) => lines.extend(m.iter().cloned()),
            _ => {}
        }
    }
    if lines.is_empty() {
        return Ok(Geometry::Empty);
    }
    with(|g, s, codec| {
        let mut h = Handles { s, all: Vec::new() };
        let x = h.keep(unsafe { codec.read(&Geometry::MultiLineString(lines)) }?, "read the lines")?;
        let m = h.keep(unsafe { (g.api.GEOSLineMerge_r)(s.ctx, x) }, "merge the lines")?;
        unsafe { codec.write(m) }
    })
}

/// Points along each line, `ceil(length / spacing)` of them at equal fractions of its length from its start
/// (shapely's `line_interpolate_point(line, fractions, normalized=True)`).
pub fn points_along(lines: &Geometry, spacing: f64) -> Result<Vec<[f64; 2]>> {
    let lines: Vec<Vec<[f64; 2]>> = match lines {
        Geometry::LineString(l) => vec![l.clone()],
        Geometry::MultiLineString(m) => m.clone(),
        _ => return Ok(Vec::new()),
    };
    with(|g, s, codec| {
        let a = &g.api;
        let mut out = Vec::new();
        for line in lines {
            let mut h = Handles { s, all: Vec::new() };
            let x = h.keep(unsafe { codec.read(&Geometry::LineString(line)) }?, "read a line")?;
            let mut length = 0.0;
            if unsafe { (a.GEOSLength_r)(s.ctx, x, &mut length) } == 0 {
                return Err("GEOS could not measure a line".into());
            }
            let n = (length / spacing).ceil() as usize;
            for i in 0..n {
                let p = unsafe { (a.GEOSInterpolateNormalized_r)(s.ctx, x, i as f64 / n as f64) };
                let p = h.keep(p, "interpolate along a line")?;
                match unsafe { codec.write(p) }? {
                    Geometry::Point(xy) => out.push(xy),
                    _ => return Err("GEOS gave no point along a line".into()),
                }
            }
        }
        Ok(out)
    })
}

/// The distance from each point to a geometry (GEOS's).
pub fn distances(points: &[[f64; 2]], to: &Geometry) -> Result<Vec<f64>> {
    with(|g, s, codec| {
        let a = &g.api;
        let mut h = Handles { s, all: Vec::new() };
        let x = h.keep(unsafe { codec.read(to) }?, "read a geometry")?;
        points
            .iter()
            .map(|p| {
                let pt = unsafe { (a.GEOSGeom_createPointFromXY_r)(s.ctx, p[0], p[1]) };
                if pt.is_null() {
                    return Err("GEOS could not make a point".to_string());
                }
                let mut d = 0.0;
                let ok = unsafe { (a.GEOSDistance_r)(s.ctx, pt, x, &mut d) };
                unsafe { s.destroy(pt) };
                if ok == 0 { Err("GEOS could not measure a distance".to_string()) } else { Ok(d) }
            })
            .collect()
    })
}

/// Whether each point has one of the geometries within `distance` of it (GEOS's distance).
pub fn within_distance(points: &[[f64; 2]], geoms: &[Geometry], distance: f64) -> Result<Vec<bool>> {
    with(|g, s, codec| {
        let a = &g.api;
        let mut h = Handles { s, all: Vec::new() };
        let mut held = Vec::new();
        for geom in geoms.iter().filter(|x| !Codec::nothing(x)) {
            let Some(b) = geom.bounds() else { continue };
            held.push((b, h.keep(unsafe { codec.read(geom) }?, "read a geometry")?));
        }
        points
            .iter()
            .map(|p| {
                let pt = unsafe { (a.GEOSGeom_createPointFromXY_r)(s.ctx, p[0], p[1]) };
                if pt.is_null() {
                    return Err("GEOS could not make a point".to_string());
                }
                let mut near = false;
                for &(b, x) in &held {
                    // farther than the distance from the bounds: from the geometry too
                    let dx = (b[0] - p[0]).max(p[0] - b[2]).max(0.0);
                    let dy = (b[1] - p[1]).max(p[1] - b[3]).max(0.0);
                    if dx > distance || dy > distance {
                        continue;
                    }
                    let mut d = 0.0;
                    if unsafe { (a.GEOSDistance_r)(s.ctx, pt, x, &mut d) } == 0 {
                        unsafe { s.destroy(pt) };
                        return Err("GEOS could not measure a distance".to_string());
                    }
                    if d <= distance {
                        near = true;
                        break;
                    }
                }
                unsafe { s.destroy(pt) };
                Ok(near)
            })
            .collect()
    })
}
