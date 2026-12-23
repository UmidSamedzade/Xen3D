//! The splines of a curve as arrays, for the operators that edit them.
use crate::doc::{err, Loc, Struct};
use crate::parts::{read, write};
use crate::mesh::{take_f32, to_v3};
use numpy::PyArray1;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use xen_core::*;

const HANDLES: [&str; 5] = ["FREE", "AUTO", "VECTOR", "ALIGNED", "AUTO_CLAMPED"];

/// Every spline as a dict: settings, and flat arrays co (x y z w), left, right, tl, tr (numbers of the handle types), radius, tilt, flags.
#[pyfunction]
fn splines_read<'p>(py: Python<'p>, c: &Bound<'p, Struct>) -> PyResult<Vec<Bound<'p, PyDict>>> {
    let list = read(c, |d, id, _| match id { Some(DataRef::Curve(i)) => Ok(d.curves.get(i).ok_or_else(|| err(XenError::invalid("the curve was removed")))?.splines.clone()), _ => Err(err(XenError::invalid("expected a curve"))) })?;
    list.iter().map(|s| {
        let o = PyDict::new(py); let p = &s.points; let v3 = |f: fn(&SplinePoint) -> Vec3| PyArray1::from_vec(py, p.iter().flat_map(|p| f(p).to_array()).collect::<Vec<f32>>()); let ty = |f: fn(&SplinePoint) -> &String| PyArray1::from_vec(py, p.iter().map(|p| HANDLES.iter().position(|h| h == f(p)).unwrap_or(0) as u8).collect::<Vec<_>>());
        o.set_item("kind", &s.kind)?; o.set_item("cyclic", s.cyclic)?; o.set_item("order", s.order)?; o.set_item("endpoint", s.use_endpoint)?; o.set_item("bezier", s.use_bezier)?; o.set_item("resolution", s.resolution)?; o.set_item("smooth", s.smooth)?; o.set_item("material", s.material_index)?;
        o.set_item("co", PyArray1::from_vec(py, p.iter().flat_map(|p| [p.co.x, p.co.y, p.co.z, p.w]).collect::<Vec<f32>>()))?; o.set_item("left", v3(|p| p.handle_left))?; o.set_item("right", v3(|p| p.handle_right))?; o.set_item("tl", ty(|p| &p.handle_left_type))?; o.set_item("tr", ty(|p| &p.handle_right_type))?;
        o.set_item("radius", PyArray1::from_vec(py, p.iter().map(|p| p.radius).collect::<Vec<_>>()))?; o.set_item("tilt", PyArray1::from_vec(py, p.iter().map(|p| p.tilt).collect::<Vec<_>>()))?; o.set_item("flags", PyArray1::from_vec(py, p.iter().map(|p| p.flags).collect::<Vec<_>>()))?; Ok(o)
    }).collect()
}
/// Replaces all splines by such dicts.
#[pyfunction]
fn splines_write(c: &Bound<'_, Struct>, list: Vec<Bound<'_, PyDict>>) -> PyResult<()> {
    let mut out = Vec::with_capacity(list.len());
    for o in &list {
        let get = |k: &str| -> PyResult<Bound<'_, PyAny>> { o.get_item(k)?.ok_or_else(|| PyValueError::new_err(format!("a spline without '{k}'"))) }; let floats = |k: &str| take_f32(&get(k)?); let small = |k: &str| -> PyResult<Vec<usize>> { Ok(floats(k)?.into_iter().map(|x| x as usize).collect()) };
        let (co, l, r, tl, tr, ra, ti, fl) = (floats("co")?, to_v3(&floats("left")?), to_v3(&floats("right")?), small("tl")?, small("tr")?, floats("radius")?, floats("tilt")?, small("flags")?); let n = co.len() / 4;
        if co.len() % 4 != 0 || [l.len(), r.len(), tl.len(), tr.len(), ra.len(), ti.len(), fl.len()].iter().any(|x| *x != n) { return Err(PyValueError::new_err("the arrays of a spline differ in length")); } let ty = |i: usize| HANDLES.get(i).copied().unwrap_or("FREE").to_string();
        let points = (0..n).map(|i| SplinePoint { co: Vec3::new(co[4 * i], co[4 * i + 1], co[4 * i + 2]), w: co[4 * i + 3], handle_left: l[i], handle_right: r[i], handle_left_type: ty(tl[i]), handle_right_type: ty(tr[i]), radius: ra[i], tilt: ti[i], flags: fl[i] as u8 }).collect();
        out.push(Spline { kind: get("kind")?.extract()?, points, cyclic: get("cyclic")?.extract()?, order: get("order")?.extract()?, use_endpoint: get("endpoint")?.extract()?, use_bezier: get("bezier")?.extract()?, resolution: get("resolution")?.extract()?, smooth: get("smooth")?.extract()?, material_index: get("material")?.extract()?, across: None });
    }
    write(c, |d, id, _| match id { Some(DataRef::Curve(i)) => {
        let c = d.curves.get_mut(i).ok_or_else(|| err(XenError::invalid("the curve was removed")))?;
        // The arrays say nothing of a surface's second direction: it stays with a patch that keeps its points.
        if c.kind == "SURFACE" {
            if c.splines.len() != out.len() || c.splines.iter().zip(&out).any(|(a, b)| a.points.len() != b.points.len()) { return Err(err(XenError::unsupported("adding or removing points of surface patches with curve operators"))); }
            for (a, b) in c.splines.iter().zip(&mut out) { b.across = a.across.clone(); }
        }
        c.splines = out; Ok(())
    } _ => Err(err(XenError::invalid("expected a curve"))) })
}
/// Places the computed handles of one point; an aligned handle follows the other side, the left one when both are aligned.
fn lay(s: &mut Spline, i: usize) {
    let n = s.points.len(); let q = &s.points[i]; let auto = |t: &str| t.starts_with("AUTO"); let fixed = |t: &str| auto(t) || t == "VECTOR"; let (tl, tr) = (q.handle_left_type.as_str(), q.handle_right_type.as_str()); if tl == "FREE" && tr == "FREE" { return; }
    let p = q.co; let at = |j: usize| s.points[j].co; let (a, b) = if n == 1 { (p - Vec3::X, p + Vec3::X) } else { (if i > 0 { at(i - 1) } else if s.cyclic { at(n - 1) } else { 2.0 * p - at(1) }, if i + 1 < n { at(i + 1) } else if s.cyclic { at(0) } else { 2.0 * p - at(n - 2) }) };
    let (al, ar) = if n == 1 { (a, b) } else { let t = (b - p).normalize_or_zero() + (p - a).normalize_or_zero(); let k = (t.length() * 2.5614).max(1e-30); (p - t * p.distance(a) / k, p + t * b.distance(p) / k) };
    let place = |t: &str, old: Vec3, free: Vec3, next: Vec3| if auto(t) { free } else if t == "VECTOR" { p + (next - p) / 3.0 } else { old }; let (mut l, mut r) = (place(tl, q.handle_left, al, a), place(tr, q.handle_right, ar, b));
    let turn = |h: Vec3, o: Vec3| { let d = (p - o).normalize_or_zero(); if d == Vec3::ZERO { h } else { p + d * h.distance(p) } }; if tl == "ALIGNED" { l = turn(l, r); } else if tr == "ALIGNED" && (fixed(tl) || tl == "FREE") { r = turn(r, l); }
    let q = &mut s.points[i]; q.handle_left = l; q.handle_right = r;
}
/// After a value was set: the handles that depend on it are placed again, as Blender does.
pub fn lay_after(d: &mut Document, id: Option<DataRef>, loc: &Loc, name: &str) {
    let Some(DataRef::Curve(c)) = id else { return }; let (i, j) = match loc { Loc::Point(i, j) if name == "co" || name.starts_with("handle_") => (*i, Some(*j)), Loc::Spline(i) if name == "use_cyclic_u" => (*i, None), _ => return };
    let Some(s) = d.curves.get_mut(c).and_then(|c| c.splines.get_mut(i)) else { return }; let n = s.points.len(); if s.kind != "BEZIER" || n == 0 { return; }
    match j { None => { lay(s, 0); lay(s, n - 1); } Some(j) => { lay(s, j); if name == "co" && n > 1 { lay(s, (j + 1) % n); lay(s, (j + n - 1) % n); } } }
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { m.add_function(wrap_pyfunction!(splines_read, m)?)?; m.add_function(wrap_pyfunction!(splines_write, m)?)?; Ok(()) }
