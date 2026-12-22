//! BMesh: a mesh whose elements keep their identity (slot numbers) while others are added and removed. Slots are only closed up by operators and on export, and then callers get a table of where each went.
use crate::{doc::err, mesh::*};
use numpy::IntoPyArray;
use pyo3::{IntoPyObjectExt, exceptions::*, prelude::*, types::*};
use smallvec::SmallVec;
use std::{collections::HashMap, sync::Mutex};
use xen_core::*;
use xen_mesh::ops::*;

const NONE: u32 = u32::MAX;
#[derive(Default)]
struct Core { m: Mesh, dead: [Vec<bool>; 3], gone: [usize; 3], ve: Vec<SmallVec<[u32; 6]>>, ec: Vec<SmallVec<[u32; 2]>>, cf: Vec<u32>, map: HashMap<[u32; 2], u32>, linked: bool }
fn key(a: u32, b: u32) -> [u32; 2] { if a < b { [a, b] } else { [b, a] } }
fn dead_err() -> PyErr { PyReferenceError::new_err("BMesh data of type BMVert, BMEdge or BMFace has been removed") }
impl Core {
    fn of(mut m: Mesh) -> Self { if m.face_offsets.is_empty() { m.face_offsets.push(0); } let dead = [vec![false; m.verts_len()], vec![false; m.edges_len()], vec![false; m.faces_len()]]; Self { m, dead, ..Default::default() } }
    /// Adjacency is built when first needed, then kept up to date.
    fn link(&mut self) {
        if self.linked { return; } let m = &self.m; self.ve = vec![SmallVec::new(); m.verts_len()]; self.ec = vec![SmallVec::new(); m.edges_len()]; self.cf = m.corner_faces(); self.map = HashMap::with_capacity(m.edges_len());
        for (i, e) in m.edges.iter().enumerate() { if self.dead[1][i] { continue; } self.ve[e[0] as usize].push(i as u32); self.ve[e[1] as usize].push(i as u32); self.map.insert(key(e[0], e[1]), i as u32); }
        for f in 0..m.faces_len() { if !self.dead[2][f] { for c in m.face(f) { self.ec[m.corner_edge[c] as usize].push(c as u32); } } } self.linked = true;
    }
    fn ok(&self, d: usize, i: u32) -> PyResult<usize> { if self.dead[d].get(i as usize) == Some(&false) { Ok(i as usize) } else { Err(dead_err()) } }
    fn grow(&mut self, d: Domain) { let n = self.m.domain_len(d); for a in self.m.attributes.values_mut().filter(|a| a.domain == d) { a.data.resize(n); } }
    fn vert(&mut self, co: Vec3, like: Option<usize>) -> u32 {
        self.m.positions.push(co); self.dead[0].push(false); if self.linked { self.ve.push(SmallVec::new()); } self.grow(Domain::Point); let i = self.m.verts_len() - 1;
        if !self.m.weights.is_empty() { let w = like.map(|l| self.m.weights[l].clone()).unwrap_or_default(); self.m.weights.push(w); } if let Some(k) = &mut self.m.shape_keys { for k in &mut k.keys { let p = like.map(|l| k.positions[l]).unwrap_or(co); k.positions.push(p); } }
        if let Some(l) = like { self.copy_attrs(Domain::Point, l, i); } i as u32
    }
    fn copy_attrs(&mut self, d: Domain, from: usize, to: usize) { for (n, a) in self.m.attributes.iter_mut().filter(|a| a.1.domain == d) { if n.starts_with("_xen:i") { continue; } macro_rules! c { ($($k:ident)*) => { match &mut a.data { $(AttrData::$k(v) => { let x = v[from].clone(); v[to] = x; })* } } } c!(Bool Int Float Float2 Float3 Color ByteColor Quat Str); } }
    fn edge(&mut self, a: u32, b: u32) -> u32 { self.link(); if let Some(&e) = self.map.get(&key(a, b)) { return e; } let i = self.m.edges.len() as u32; self.m.edges.push([a, b]); self.dead[1].push(false); self.ec.push(SmallVec::new()); self.grow(Domain::Edge); self.ve[a as usize].push(i); self.ve[b as usize].push(i); self.map.insert(key(a, b), i); i }
    fn find_face(&mut self, v: &[u32]) -> Option<u32> {
        self.link(); let mut s = v.to_vec(); s.sort_unstable(); let e = *self.map.get(&key(v[0], v[1]))?;
        self.ec[e as usize].iter().map(|c| self.cf[*c as usize]).find(|f| { let mut g = self.m.face_verts(*f as usize).to_vec(); g.sort_unstable(); g == s })
    }
    fn face(&mut self, v: &[u32]) -> u32 {
        let start = self.m.corners_len() as u32; let f = self.m.faces_len() as u32; let e: Vec<u32> = (0..v.len()).map(|i| self.edge(v[i], v[(i + 1) % v.len()])).collect();
        for (k, (&x, &y)) in v.iter().zip(&e).enumerate() { self.m.corner_vert.push(x); self.m.corner_edge.push(y); self.cf.push(f); self.ec[y as usize].push(start + k as u32); }
        self.m.face_offsets.push(start + v.len() as u32); self.dead[2].push(false); self.grow(Domain::Corner); self.grow(Domain::Face); f
    }
    fn kill_face(&mut self, f: usize) { if self.dead[2][f] { return; } self.link(); for c in self.m.face(f) { let e = self.m.corner_edge[c] as usize; self.ec[e].retain(|x| *x != c as u32); } self.dead[2][f] = true; self.gone[2] += 1; }
    fn kill_edge(&mut self, e: usize) { if self.dead[1][e] { return; } self.link(); for c in self.ec[e].clone() { let f = self.cf[c as usize]; self.kill_face(f as usize); } let [a, b] = self.m.edges[e]; for v in [a, b] { self.ve[v as usize].retain(|x| *x != e as u32); } self.map.remove(&key(a, b)); self.dead[1][e] = true; self.gone[1] += 1; }
    fn kill_vert(&mut self, v: usize) { if self.dead[0][v] { return; } self.link(); for e in self.ve[v].clone() { self.kill_edge(e as usize); } self.dead[0][v] = true; self.gone[0] += 1; }
    /// Closes the gaps; None if there were none, else where each old slot went.
    fn compact(&mut self) -> Option<[Vec<u32>; 3]> {
        if self.gone == [0; 3] { return None; }
        let mut to = [const { vec![] }; 3]; let mut keep = [const { vec![] }; 3];
        for d in 0..3 { let mut n = 0; to[d] = self.dead[d].iter().enumerate().map(|(i, x)| if *x { NONE } else { keep[d].push(i as u32); n += 1; n - 1 }).collect(); }
        let m = &mut self.m; let corners: Vec<u32> = keep[2].iter().flat_map(|&f| m.face(f as usize)).map(|c| c as u32).collect(); let mut off = vec![0u32]; let mut end = 0; for &f in &keep[2] { end += m.face(f as usize).len() as u32; off.push(end); }
        for a in m.attributes.values_mut() { a.data = a.data.gather(match a.domain { Domain::Point => &keep[0], Domain::Edge => &keep[1], Domain::Face => &keep[2], Domain::Corner => &corners }); }
        m.positions = keep[0].iter().map(|&v| m.positions[v as usize]).collect(); if !m.weights.is_empty() { m.weights = keep[0].iter().map(|&v| m.weights[v as usize].clone()).collect(); } if let Some(k) = &mut m.shape_keys { for k in &mut k.keys { k.positions = keep[0].iter().map(|&v| k.positions[v as usize]).collect(); } }
        m.edges = keep[1].iter().map(|&e| m.edges[e as usize].map(|v| to[0][v as usize])).collect(); m.corner_vert = corners.iter().map(|&c| to[0][m.corner_vert[c as usize] as usize]).collect(); m.corner_edge = corners.iter().map(|&c| to[1][m.corner_edge[c as usize] as usize]).collect(); m.face_offsets = off;
        self.dead = [vec![false; keep[0].len()], vec![false; keep[1].len()], vec![false; keep[2].len()]]; self.gone = [0; 3]; self.linked = false; Some(to)
    }
}
fn domain(d: usize) -> Domain { [Domain::Point, Domain::Edge, Domain::Face, Domain::Corner][d] }
const HIDDEN: [&str; 4] = ["_xen:iv", "_xen:ie", "_xen:if", "_xen:il"];

/// Domains are numbered 0 vertices, 1 edges, 2 faces, 3 loops.
#[pyclass(frozen, module = "_xen3d")] pub struct BMeshCore { c: Mutex<Core> }
type Maps = Option<(Vec<u32>, Vec<u32>, Vec<u32>)>;
fn maps(t: Option<[Vec<u32>; 3]>) -> Maps { t.map(|[a, b, c]| (a, b, c)) }
macro_rules! core { ($s:ident) => { crate::mu::lock(&$s.c) } }
#[pymethods]
impl BMeshCore {
    #[new] #[pyo3(signature = (mesh=None))] fn new(mesh: Option<&Bound<'_, PyAny>>) -> PyResult<Self> { let m = mesh.map(get).transpose()?.map(|m| (*m).clone()).unwrap_or_default(); Ok(Self { c: Mutex::new(Core::of(m)) }) }
    fn clone_core(&self) -> Self { let mut c = core!(self); let _ = &mut c; let n = Core { m: c.m.clone(), dead: c.dead.clone(), gone: c.gone, ..Default::default() }; Self { c: Mutex::new(n) } }
    /// Adds another mesh's elements.
    fn append(&self, mesh: &Bound<'_, PyAny>) -> PyResult<Maps> { let o = get(mesh)?; let mut c = core!(self); let t = c.compact(); if c.m.verts_len() == 0 && c.m.materials.is_empty() && c.m.attributes.is_empty() { let name = std::mem::take(&mut c.m.name); let mut m = (*o).clone(); m.name = name; *c = Core::of(m); } else { let keep = c.m.materials.clone(); let mut o = (*o).clone(); o.materials.clone_from(&keep); let mut m = std::mem::take(&mut c.m); m.append(&o); m.materials = keep; *c = Core::of(m); } Ok(maps(t)) }
    /// The mesh without gaps and hidden columns.
    fn finish(&self) -> (MeshData, Maps) { let mut c = core!(self); let t = c.compact(); let mut m = c.m.clone(); m.attributes.retain(|k, _| !k.starts_with("_xen:i") && !k.starts_with("_xen:t")); (MeshData::wrap(m), maps(t)) }
    fn len(&self, d: usize) -> usize { let c = core!(self); if d == 3 { (0..c.m.faces_len()).filter(|f| !c.dead[2][*f]).map(|f| c.m.face(f).len()).sum() } else { c.dead[d].len() - c.gone[d] } }
    fn slots(&self, d: usize) -> usize { let c = core!(self); if d == 3 { c.m.corners_len() } else { c.dead[d].len() } }
    fn alive(&self, d: usize, i: u32) -> bool { let c = core!(self); if d == 3 { let k = c.m.face_offsets.partition_point(|o| *o <= i); return k > 0 && c.dead[2].get(k - 1) == Some(&false); } c.ok(d, i).is_ok() }
    /// Live slots in order.
    fn ids(&self, d: usize) -> Vec<u32> { let c = core!(self); c.dead[d].iter().enumerate().filter(|x| !x.1).map(|x| x.0 as u32).collect() }
    fn new_vert(&self, co: [f32; 3], like: Option<usize>) -> u32 { core!(self).vert(co.into(), like) }
    fn new_edge(&self, a: u32, b: u32) -> PyResult<u32> { let mut c = core!(self); c.ok(0, a)?; c.ok(0, b)?; if a == b { return Err(PyValueError::new_err("edges.new(verts): expected 2 different verts")); } c.link(); if c.map.contains_key(&key(a, b)) { return Err(PyValueError::new_err("edges.new(): this edge exists")); } Ok(c.edge(a, b)) }
    fn new_face(&self, v: Vec<u32>, like: Option<u32>) -> PyResult<u32> {
        let mut c = core!(self); for &x in &v { c.ok(0, x)?; } if v.len() < 3 { return Err(PyValueError::new_err(format!("faces.new(verts): expected 3 or more verts, got {}", v.len()))); } let mut s = v.clone(); s.sort_unstable(); if s.windows(2).any(|w| w[0] == w[1]) { return Err(PyValueError::new_err("faces.new(verts): found the same BMVert used multiple times")); }
        if c.find_face(&v).is_some() { return Err(PyValueError::new_err("faces.new(verts): face already exists")); } let f = c.face(&v); if let Some(l) = like { c.copy_attrs(Domain::Face, l as usize, f as usize); } else { let n = c.m.faces_len(); let a = c.m.attributes.entry("sharp_face".into()).or_insert_with(|| Attribute { domain: Domain::Face, data: AttrData::Bool(vec![false; n]) }); if let AttrData::Bool(b) = &mut a.data { b[f as usize] = true; } } Ok(f)
    }
    fn find_edge(&self, a: u32, b: u32) -> Option<u32> { let mut c = core!(self); c.link(); c.map.get(&key(a, b)).copied() }
    fn find_face(&self, v: Vec<u32>) -> Option<u32> { if v.len() < 3 { None } else { core!(self).find_face(&v) } }
    fn kill(&self, d: usize, i: u32) -> PyResult<()> { let mut c = core!(self); let i = c.ok(d, i)?; match d { 0 => c.kill_vert(i), 1 => c.kill_edge(i), _ => c.kill_face(i) } Ok(()) }
    /// Neighbours: `what` is ve vf vl, ev ef el, fv fe fl, lv le lf ln lp lr (next, previous, radial next).
    fn near<'p>(&self, py: Python<'p>, what: &str, i: u32) -> PyResult<Bound<'p, PyAny>> {
        let mut c = core!(self); c.link(); let c = &*c; let m = &c.m; let u = i as usize; let faces = |l: &mut dyn Iterator<Item = u32>| { let mut o: Vec<u32> = vec![]; for x in l { let f = c.cf[x as usize]; if !o.contains(&f) { o.push(f); } } o };
        let around = |v: usize| -> Vec<u32> { let mut o = vec![]; for &e in &c.ve[v] { for &l in &c.ec[e as usize] { let r = m.face(c.cf[l as usize] as usize); let l = if m.corner_vert[l as usize] as usize == v { l } else if l as usize + 1 == r.end { r.start as u32 } else { l + 1 }; if m.corner_vert[l as usize] as usize == v && !o.contains(&l) { o.push(l); } } } o };
        if let Some(d) = match &what[..1] { "v" => Some(0), "e" => Some(1), "f" => Some(2), _ => None } { c.ok(d, i)?; } else if m.corners_len() <= u { return Err(dead_err()); }
        let one = |x: u32| x.into_bound_py_any(py); let many = |x: Vec<u32>| x.into_bound_py_any(py);
        match what {
            "ve" => many(c.ve[u].to_vec()), "vl" => many(around(u)), "vf" => many(faces(&mut around(u).into_iter())), "ev" => many(m.edges[u].to_vec()), "el" => many(c.ec[u].to_vec()), "ef" => many(faces(&mut c.ec[u].iter().copied())),
            "fv" => many(m.face_verts(u).to_vec()), "fe" => many(m.corner_edge[m.face(u)].to_vec()), "fl" => many(m.face(u).map(|x| x as u32).collect()), "lv" => one(m.corner_vert[u]), "le" => one(m.corner_edge[u]), "lf" => one(c.cf[u]),
            "ln" | "lp" => { let r = m.face(c.cf[u] as usize); one(if what == "ln" { if u + 1 == r.end { r.start } else { u + 1 } } else if u == r.start { r.end - 1 } else { u - 1 } as u32) }
            "lr" => { let l = &c.ec[m.corner_edge[u] as usize]; let k = l.iter().position(|x| *x == i).unwrap_or(0); one(l[(k + 1) % l.len()]) } _ => Err(PyValueError::new_err("unknown neighbourhood")),
        }
    }
    fn count(&self, what: &str, i: u32) -> PyResult<usize> { let mut c = core!(self); c.link(); Ok(match what { "ve" => c.ve[c.ok(0, i)?].len(), "el" => c.ec[c.ok(1, i)?].len(), _ => return Err(PyValueError::new_err("unknown count")) }) }
    fn co(&self, i: u32) -> PyResult<[f32; 3]> { let c = core!(self); Ok(c.m.positions[c.ok(0, i)?].to_array()) }
    fn set_co(&self, i: u32, v: [f32; 3]) -> PyResult<()> { let mut c = core!(self); let i = c.ok(0, i)?; c.m.positions[i] = v.into(); Ok(()) }
    /// Edges v0-v1 (as stored), the vertices either side of an edge manifold test and so on are derived in Python; these need whole faces.
    fn face_info(&self, i: u32) -> PyResult<([f32; 3], [f32; 3], f64)> { let c = core!(self); let i = c.ok(2, i)?; Ok((c.m.face_normal(i).to_array(), c.m.face_center(i).to_array(), c.m.face_area(i))) }
    fn vert_normal(&self, v: u32) -> PyResult<[f32; 3]> { let mut c = core!(self); c.ok(0, v)?; c.link(); let mut n = Vec3::ZERO; let mut seen: SmallVec<[u32; 8]> = SmallVec::new(); for &e in &c.ve[v as usize] { for &l in &c.ec[e as usize] { let f = c.cf[l as usize]; if seen.contains(&f) { continue; } seen.push(f); let r = c.m.face(f as usize); if let Some(k) = r.clone().find(|k| c.m.corner_vert[*k] == v) { n += c.m.face_normal(f as usize) * c.m.corner_angle(&r, k); } } } Ok(if n == Vec3::ZERO { c.m.positions[v as usize].normalize_or_zero() } else { n.normalize_or_zero() }.to_array()) }
    fn flip(&self, f: u32) -> PyResult<()> { let mut c = core!(self); let f = c.ok(2, f)?; let r = c.m.face(f); let m = &mut c.m; let mut w = vec![false; m.faces_len()]; w[f] = true; let _ = r; m.flip_faces(Some(&w)); c.linked = false; Ok(()) }
    // Attribute columns.
    fn get_attr<'p>(&self, py: Python<'p>, name: &str, i: usize) -> PyResult<Option<Bound<'p, PyAny>>> {
        let c = core!(self); let Some(a) = c.m.attr(name) else { return Ok(None) }; let oob = dead_err;
        Ok(Some(match &a.data { AttrData::Bool(v) => v.get(i).ok_or_else(oob)?.into_bound_py_any(py)?, AttrData::Int(v) => v.get(i).ok_or_else(oob)?.into_bound_py_any(py)?, AttrData::Float(v) => v.get(i).ok_or_else(oob)?.into_bound_py_any(py)?, AttrData::Float2(v) => v.get(i).ok_or_else(oob)?.to_array().into_bound_py_any(py)?, AttrData::Float3(v) => v.get(i).ok_or_else(oob)?.to_array().into_bound_py_any(py)?, AttrData::Color(v) | AttrData::Quat(v) => v.get(i).ok_or_else(oob)?.into_bound_py_any(py)?, AttrData::ByteColor(v) => v.get(i).ok_or_else(oob)?.map(|x| x as f32 / 255.0).into_bound_py_any(py)?, AttrData::Str(v) => v.get(i).ok_or_else(oob)?.into_bound_py_any(py)? }))
    }
    /// Writes one value; `make` is the domain in which a missing column of that type is made (else it is an error).
    #[pyo3(signature = (name, i, v, make=None))] fn set_attr(&self, name: &str, i: usize, v: &Bound<'_, PyAny>, make: Option<usize>) -> PyResult<()> {
        let mut c = core!(self); let c = &mut *c;
        if !c.m.attributes.contains_key(name) { let d = domain(make.ok_or_else(|| PyKeyError::new_err(format!("no layer '{name}'")))?); let n = c.m.domain_len(d); let data = if v.is_instance_of::<PyBool>() { AttrData::Bool(vec![false; n]) } else if v.is_instance_of::<PyInt>() { AttrData::Int(vec![if name.starts_with("_xen:i") { -1 } else { 0 }; n]) } else { AttrData::Float(vec![0.0; n]) }; c.m.attributes.insert(name.into(), Attribute { domain: d, data }); }
        let Some(a) = c.m.attributes.get_mut(name) else { return Err(dead_err()) }; macro_rules! s { ($v:expr, $x:expr) => { *$v.get_mut(i).ok_or_else(dead_err)? = $x } } let f = |n: usize| -> PyResult<Vec<f32>> { let f = crate::mu::floats(v)?.to_vec(); if f.len() == n { Ok(f) } else { Err(PyValueError::new_err(format!("expected {n} numbers, got {}", f.len()))) } };
        match &mut a.data { AttrData::Bool(x) => s!(x, v.is_truthy()?), AttrData::Int(x) => s!(x, v.extract()?), AttrData::Float(x) => s!(x, v.extract()?), AttrData::Float2(x) => { let f = f(2)?; s!(x, Vec2::new(f[0], f[1])) } AttrData::Float3(x) => { let f = f(3)?; s!(x, Vec3::new(f[0], f[1], f[2])) } AttrData::Color(x) | AttrData::Quat(x) => { let f = f(4)?; s!(x, [f[0], f[1], f[2], f[3]]) } AttrData::ByteColor(x) => { let f = f(4)?; s!(x, std::array::from_fn(|k| (f[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8)) } AttrData::Str(x) => s!(x, v.extract()?) } Ok(())
    }
    /// Numbers the live elements 0, 1, 2 ... as `index_update` does.
    fn number(&self, d: usize) { let mut c = core!(self); let mut n = 0; let v: Vec<i32> = if d == 3 { let mut v = vec![-1; c.m.corners_len()]; for f in 0..c.m.faces_len() { if !c.dead[2][f] { for k in c.m.face(f) { v[k] = n; n += 1; } } } v } else { c.dead[d].iter().map(|x| if *x { -1 } else { n += 1; n - 1 }).collect() }; c.m.attributes.insert(HIDDEN[d].into(), Attribute { domain: domain(d), data: AttrData::Int(v) }); }
    fn weights(&self, v: u32) -> PyResult<Vec<(u16, f32)>> { let c = core!(self); let i = c.ok(0, v)?; Ok(c.m.weights.get(i).map(|w| w.to_vec()).unwrap_or_default()) }
    fn set_weight(&self, v: u32, g: u16, w: Option<f32>) -> PyResult<()> { let mut c = core!(self); let i = c.ok(0, v)?; let n = c.m.verts_len(); if c.m.weights.is_empty() { c.m.weights.resize(n, Default::default()); } let l = &mut c.m.weights[i]; l.retain(|x| x.0 != g); if let Some(w) = w { l.push((g, w)); l.sort_by_key(|x| x.0); } Ok(()) }
    /// Layers: (name, type) in a domain.
    fn layers(&self, d: usize) -> Vec<(String, String)> { core!(self).m.attributes.iter().filter(|a| a.1.domain == domain(d) && !a.0.starts_with("_xen:")).map(|(n, a)| (n.clone(), match a.data { AttrData::Bool(_) => "bool", AttrData::Int(_) => "int", AttrData::Float(_) => "float", AttrData::Float2(_) => "uv", AttrData::Float3(_) => "float_vector", AttrData::Color(_) => "float_color", AttrData::ByteColor(_) => "color", AttrData::Quat(_) => "quat", AttrData::Str(_) => "string" }.into())).collect() }
    fn add_layer(&self, d: usize, kind: &str, name: &str) -> PyResult<String> {
        let mut c = core!(self); let n = c.m.domain_len(domain(d)); let name = unique_name(name, |s| c.m.attributes.contains_key(s)); if kind == "uv" { if d != 3 { return Err(PyValueError::new_err("UV layers belong to loops")); } c.m.set_uv(&name, vec![]).map_err(err)?; return Ok(name); }
        let data = match kind { "bool" => AttrData::Bool(vec![false; n]), "int" => AttrData::Int(vec![0; n]), "float" => AttrData::Float(vec![0.0; n]), "float_vector" => AttrData::Float3(vec![Vec3::ZERO; n]), "float_color" => AttrData::Color(vec![[0.0; 4]; n]), "color" => AttrData::ByteColor(vec![[255; 4]; n]), "string" => AttrData::Str(vec![String::new(); n]), k => return Err(PyValueError::new_err(format!("no layer type '{k}'"))) }; c.m.set_attr(&name, domain(d), data).map_err(err)?; Ok(name)
    }
    fn drop_layer(&self, name: &str) { let mut c = core!(self); c.m.attributes.shift_remove(name); c.m.uv_maps.retain(|u| u != name); let n = c.m.uv_maps.len().saturating_sub(1); c.m.active_uv = c.m.active_uv.min(n); c.m.active_render_uv = c.m.active_render_uv.min(n); }
    fn uv_layers(&self) -> (Vec<String>, usize) { let c = core!(self); (c.m.uv_maps.clone(), c.m.active_uv) }
    fn shapes(&self) -> Vec<String> { core!(self).m.shape_keys.as_ref().map(|k| k.keys.iter().map(|k| k.name.clone()).collect()).unwrap_or_default() }
    #[pyo3(signature = (name, v, set=None))] fn shape_co(&self, name: &str, v: u32, set: Option<[f32; 3]>) -> PyResult<[f32; 3]> { let mut c = core!(self); let i = c.ok(0, v)?; let k = c.m.shape_keys.as_mut().and_then(|k| k.keys.iter_mut().find(|k| k.name == name)).ok_or_else(|| PyKeyError::new_err("no such shape key"))?; if let Some(s) = set { k.positions[i] = s.into(); } Ok(k.positions[i].to_array()) }
    fn transform(&self, m: &Bound<'_, PyAny>, only: Option<Vec<u32>>) -> PyResult<()> { let x = mat4(m)?; let mut c = core!(self); match only { None => c.m.positions.iter_mut().for_each(|p| *p = x.transform_point3(*p)), Some(v) => for i in v { let i = c.ok(0, i)?; c.m.positions[i] = x.transform_point3(c.m.positions[i]); } } Ok(()) }
    fn volume(&self) -> (f64, Maps) { let mut c = core!(self); let t = c.compact(); (c.m.volume(), maps(t)) }
    /// Triangles as loop triples, over live faces.
    fn tris<'p>(&self, py: Python<'p>) -> (Bound<'p, PyAny>, Maps) { let mut c = core!(self); let t = c.compact(); (c.m.loop_tris().iter().flat_map(|t| t.corners).collect::<Vec<u32>>().into_pyarray(py).into_any(), maps(t)) }
    /// Bevels the given edges (or vertices); options are the BEVEL modifier's properties. Returns the slot tables and the new faces.
    #[allow(clippy::type_complexity)]
    fn bevel(&self, py: Python<'_>, verts: Vec<u32>, edges: Vec<u32>, kw: &Bound<'_, PyDict>) -> PyResult<((Vec<u32>, Vec<u32>, Vec<u32>), Vec<u32>)> {
        let mut p = Modifier::new("bevel", "BEVEL").map_err(err)?.props; for (k, v) in kw { p.set(&k.extract::<String>()?, crate::doc::from_py(&v)?).map_err(err)?; } p.set("limit_method", "WEIGHT").map_err(err)?; let mut o = xen_modify::bevel::BevelParams::from_props(&p).map_err(err)?; o.weight_edge = "_xen:tbe".into(); o.weight_vert = "_xen:tbv".into();
        let mut c = core!(self); if c.gone != [0; 3] { return Err(PyRuntimeError::new_err("close the gaps first (finish)")); } let mut m = c.m.clone(); let (nv, ne) = (m.verts_len(), m.edges_len());
        let mark = |n: usize, l: &[u32]| { let mut w = vec![0.0f32; n]; for &i in l { if let Some(x) = w.get_mut(i as usize) { *x = 1.0; } } AttrData::Float(w) }; m.set_attr("_xen:tbe", Domain::Edge, mark(ne, &edges)).map_err(err)?; m.set_attr("_xen:tbv", Domain::Point, mark(nv, &verts)).map_err(err)?;
        let (report, t) = py.detach(|| xen_mesh::edit::tracked(&mut m, |m| { let (b, r) = xen_modify::bevel::bevel_report(m, &o)?; *m = b; Ok(r) })).map_err(err)?; crate::bridge::warn(py, report.warning().as_slice())?; m.attributes.shift_remove("_xen:tbe"); m.attributes.shift_remove("_xen:tbv");
        let mut old = vec![false; m.faces_len()]; for &f in &t.faces { if f != NONE { old[f as usize] = true; } } let new = (0..m.faces_len() as u32).filter(|f| !old[*f as usize]).collect(); *c = Core::of(m); Ok(((t.verts, t.edges, t.faces), new))
    }
    /// Runs an operator. Elements are slot numbers; returns (where old slots went, made vertices, edges, faces, extra number).
    #[allow(clippy::type_complexity)]
    fn op(&self, py: Python<'_>, name: String, kw: &Bound<'_, PyDict>) -> PyResult<((Vec<u32>, Vec<u32>, Vec<u32>), Vec<u32>, Vec<u32>, Vec<u32>, usize)> {
        let list = |k: &str| -> PyResult<Option<Vec<u32>>> { kw.get_item(k)?.map(|v| v.extract()).transpose() }; let f = |k: &str, d: f32| -> PyResult<f32> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d)) }; let b = |k: &str, d: bool| -> PyResult<bool> { kw.get_item(k)?.map(|v| v.is_truthy()).unwrap_or(Ok(d)) }; let u = |k: &str, d: u32| -> PyResult<u32> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d)) }; let s = |k: &str, d: &str| -> PyResult<String> { kw.get_item(k)?.map(|v| v.extract()).unwrap_or(Ok(d.into())) }; let v = |k: &str, d: Vec3| -> PyResult<Vec3> { kw.get_item(k)?.map(|v| crate::mu::floats(&v).map(|f| Vec3::new(f[0], f[1], f[2]))).unwrap_or(Ok(d)) };
        let mut c = core!(self); let gaps = c.compact(); let fix = |d: usize, l: Option<Vec<u32>>| -> PyResult<Option<Vec<u32>>> { l.map(|l| l.into_iter().map(|i| match &gaps { None => Ok(i), Some(t) => t[d].get(i as usize).copied().filter(|x| *x != NONE).ok_or_else(dead_err) }).collect()).transpose() };
        let (vs, es, fs) = (fix(0, list("verts")?)?, fix(1, list("edges")?)?, fix(2, list("faces")?)?); let (va, ea, fa) = (vs.clone().unwrap_or_default(), es.clone().unwrap_or_default(), fs.clone().unwrap_or_default()); let geom = Geom { verts: va.clone(), edges: ea.clone(), faces: fa.clone() }; let none = Geom::default;
        type Run = Box<dyn FnOnce(&mut Mesh) -> Result<(Geom, usize)> + Send>; let plain = |g: Result<()>| g.map(|_| (Geom::default(), 0));
        let faces = |f: Result<Vec<u32>>| f.map(|faces| (Geom { faces, ..Default::default() }, 0));
        let run: Run = match name.as_str() {
            "remove_doubles" => { let d = f("dist", 0.0)?; Box::new(move |m| remove_doubles(m, vs.as_deref(), d).map(|n| (none(), n))) } "recalc_face_normals" => Box::new(move |m| plain(recalc_face_normals(m, fs.as_deref()))), "reverse_faces" => Box::new(move |m| plain(reverse_faces(m, fs.as_deref()))), "dissolve_degenerate" => { let d = f("dist", 0.0)?; Box::new(move |m| plain(dissolve_degenerate(m, es.as_deref(), d))) }
            "delete" => { let x = match s("context", "VERTS")?.as_str() { "VERTS" => DeleteContext::Verts, "EDGES" => DeleteContext::Edges, "FACES_ONLY" => DeleteContext::FacesOnly, "EDGES_FACES" => DeleteContext::EdgesFaces, "FACES" => DeleteContext::Faces, "FACES_KEEP_BOUNDARY" => DeleteContext::FacesKeepBoundary, x => return Err(PyTypeError::new_err(format!("delete: context '{x}' is unknown"))) }; Box::new(move |m| plain(delete(m, &geom, x))) }
            "triangulate" => { let q = match s("quad_method", "BEAUTY")?.as_str() { "FIXED" => QuadMethod::Fixed, "ALTERNATE" | "FIXED_ALTERNATE" => QuadMethod::Alternate, "SHORT_EDGE" | "SHORTEST_DIAGONAL" => QuadMethod::ShortEdge, "LONG_EDGE" | "LONGEST_DIAGONAL" => QuadMethod::LongEdge, _ => QuadMethod::Beauty }; let n = if s("ngon_method", "BEAUTY")? == "EAR_CLIP" { NgonMethod::EarClip } else { NgonMethod::Beauty }; Box::new(move |m| plain(triangulate(m, fs.as_deref(), q, n))) }
            "join_triangles" => { let o = JoinOptions { cmp_seam: b("cmp_seam", false)?, cmp_sharp: b("cmp_sharp", false)?, cmp_uvs: b("cmp_uvs", false)?, cmp_vcols: b("cmp_vcols", false)?, cmp_materials: b("cmp_materials", false)?, angle_face: f("angle_face_threshold", 0.0)?, angle_shape: f("angle_shape_threshold", 0.0)? }; Box::new(move |m| plain(join_triangles(m, fs.as_deref(), &o))) }
            "dissolve_limit" => { let d: Vec<String> = kw.get_item("delimit")?.map(|v| v.try_iter()?.map(|x| x?.extract()).collect::<PyResult<_>>()).transpose()?.unwrap_or_default(); let o = LimitOptions { angle: f("angle_limit", 0.0)?, delimit: Delimit::from_flags(d.iter().map(|s| s.as_str())).map_err(err)?, boundaries: b("use_dissolve_boundaries", false)? }; Box::new(move |m| plain(dissolve_limit_ex(m, &o, vs.as_deref(), es.as_deref()))) }
            "dissolve_verts" => Box::new(move |m| plain(dissolve_verts(m, &va))), "dissolve_edges" => { let x = b("use_verts", false)?; Box::new(move |m| plain(dissolve_edges(m, &ea, x))) } "dissolve_faces" => { let x = b("use_verts", false)?; Box::new(move |m| plain(dissolve_faces(m, &fa, x))) }
            "bisect_plane" => { let (p, n, i, o, d) = (v("plane_co", Vec3::ZERO)?, v("plane_no", Vec3::Z)?, b("clear_inner", false)?, b("clear_outer", false)?, f("dist", 0.0)?); if fs.as_ref().is_some_and(|x| x.len() < c.m.faces_len()) { return Err(err(XenError::unsupported("bmesh.ops.bisect_plane on part of the mesh; pass all of its geometry"))); } Box::new(move |m| bisect_plane(m, p, n, i, o, d).map(|g| (g, 0))) }
            "duplicate" => Box::new(move |m| duplicate(m, &geom).map(|g| (g, 0))), "split" => Box::new(move |m| split(m, &geom).map(|g| (g, 0))), "split_edges" => Box::new(move |m| plain(split_edges(m, &ea))),
            "bridge_loops" => { let o = BridgeOptions { pairs: b("use_pairs", false)?, cyclic: b("use_cyclic", false)?, merge: b("use_merge", false)?, merge_factor: f("merge_factor", 0.5)?, twist_offset: kw.get_item("twist_offset")?.map(|v| v.extract()).unwrap_or(Ok(0))? }; Box::new(move |m| bridge_loops(m, &ea, &o).map(|g| (g, 0))) }
            "holes_fill" => { let n = u("sides", 0)?; Box::new(move |m| faces(fill_holes_edges(m, &ea, n))) } "edgeloop_fill" | "contextual_create" => Box::new(move |m| faces(edge_loop_fill(m, &ea))),
            "extrude_face_region" => { let o = ExtrudeOptions { keep_orig: b("use_keep_orig", false)?, flip_normals: b("use_normal_flip", false)? }; Box::new(move |m| extrude_face_region(m, &fa, &o).map(|g| (g, 0))) } "extrude_discrete_faces" => Box::new(move |m| faces(extrude_discrete_faces(m, &fa))), "extrude_edge_only" => Box::new(move |m| extrude_edge_only(m, &ea).map(|g| (g, 0))), "extrude_vert_indiv" => Box::new(move |m| extrude_vert_indiv(m, &va).map(|g| (g, 0))),
            "spin" => { let o = SpinOptions { cent: v("cent", Vec3::ZERO)?, axis: v("axis", Vec3::Z)?, dvec: v("dvec", Vec3::ZERO)?, angle: f("angle", 0.0)?, steps: u("steps", 1)?, merge: b("use_merge", false)?, duplicate: b("use_duplicate", false)?, flip_normals: b("use_normal_flip", false)? }; Box::new(move |m| spin(m, &geom, &o).map(|g| (g, 0))) }
            "inset_individual" | "inset_region" => { let o = InsetOptions { thickness: f("thickness", 0.0)?, depth: f("depth", 0.0)?, even_offset: b("use_even_offset", false)?, interpolate: b("use_interpolate", false)?, relative_offset: b("use_relative_offset", false)?, boundary: b("use_boundary", false)?, outset: b("use_outset", false)? }; let one = name == "inset_individual"; Box::new(move |m| faces(if one { inset_individual(m, &fa, &o) } else { inset_region(m, &fa, &o) })) }
            "subdivide_edges" => { let o = SubdivideOptions { cuts: u("cuts", 1)?, grid_fill: b("use_grid_fill", false)?, smooth: f("smooth", 0.0)?, only_quads: b("use_only_quads", false)?, single_edge: b("use_single_edge", false)? }; Box::new(move |m| subdivide_edges(m, &ea, &o).map(|g| (g, 0))) }
            "poke" => { let (o, r) = (f("offset", 0.0)?, b("use_relative_offset", false)?); let k = match s("center_mode", "MEAN_WEIGHTED")?.as_str() { "MEAN" => PokeCenter::Mean, "BOUNDS" => PokeCenter::Bounds, _ => PokeCenter::MeanWeighted }; Box::new(move |m| poke(m, &fa, o, k, r).map(|g| (g, 0))) }
            "connect_verts" | "connect_vert_pair" => Box::new(move |m| connect_verts(m, &va).map(|edges| (Geom { edges, ..Default::default() }, 0))), "collapse" => Box::new(move |m| plain(collapse(m, &ea))), "convex_hull" => Box::new(move |m| convex_hull(m, vs.as_deref()).map(|g| (g, 0))),
            "symmetrize" => { let (d, x) = (s("direction", "-X")?, f("dist", 0.0)?); Box::new(move |m| plain(symmetrize(m, &d, x))) } "mirror" => { let x = kw.get_item("matrix")?.map(|m| mat4(&m)).transpose()?.unwrap_or(Mat4::IDENTITY); let d = f("merge_dist", 0.0)?; let a = match s("axis", "X")?.as_str() { "Y" => 1, "Z" => 2, _ => 0 }; Box::new(move |m| mirror(m, &geom, &x, d, a).map(|g| (g, 0))) }
            "weld_verts" => { let t = fix(0, list("target")?)?.unwrap_or_default(); if t.len() != c.m.verts_len() { return Err(PyValueError::new_err("weld_verts: one target a vertex")); } Box::new(move |m| plain(weld(m, &t))) }
            n => return Err(err(XenError::unsupported(format!("bmesh.ops.{n}")))),
        };
        // A failed operator must not leave a half-changed mesh.
        let mut m = c.m.clone(); let ((g, n), t) = py.detach(|| xen_mesh::edit::tracked(&mut m, run)).map_err(err)?; *c = Core::of(m);
        let [a, b2, d] = match gaps { None => [t.verts, t.edges, t.faces], Some([a, b, d]) => { let j = |x: Vec<u32>, y: &[u32]| x.into_iter().map(|i| if i == NONE { NONE } else { y[i as usize] }).collect::<Vec<_>>(); [j(a, &t.verts), j(b, &t.edges), j(d, &t.faces)] } };
        Ok(((a, b2, d), g.verts, g.edges, g.faces, n))
    }
}
