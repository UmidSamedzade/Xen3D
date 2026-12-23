//! Values taken from another geometry: by index, by place, along a ray, on a UV map, along curves.
use super::attrs::{on, Comp, COMPS};
use crate::{curves::*, field::*, geo::*, run::*, value::*};
use rayon::prelude::*;
use std::{collections::{BTreeMap, HashMap}, sync::Arc};
use xen_core::{glam::Vec4, *};
use xen_mesh::query::{Bvh, Hit, KdTree};

fn par<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> { (0..n).into_par_iter().with_min_len(256).map(f).collect() }
fn outs(n: &mut N, f: Vec<Fld>) -> Result<bool> { for (i, f) in f.into_iter().enumerate() { n.out_at(i, f)?; } Ok(true) }
fn nothing(n: &mut N) -> Result<bool> { for (i, o) in n.node.outputs.iter().enumerate() { let z = value_of(&geonodes::zero(&o.kind), &o.kind); n.out_at(i, z)?; } Ok(true) }
/// The first part of a geometry that has elements on a domain.
fn part_with(g: &Geo, d: Dom) -> Option<Comp> { COMPS.into_iter().find(|c| on(g, *c, d, |e| Ok(e.n > 0)).ok().flatten() == Some(true)) }
/// Where a field's attributes live, if they all live on one domain.
fn home(e: &Eval, f: &Fld) -> Option<Dom> {
    let mut left = vec![f.clone()]; let mut d = None;
    while let Some(f) = left.pop() { match &f.op { Op::Attr(n) => { let x = if &**n == "position" { Dom::Point } else { e.stored_raw(n)?.0 }; if d.is_some_and(|d| d != x) { return None; } d = Some(x); } Op::Out(c, _) => left.extend(c.args.iter().cloned()), Op::Const(_) => {} _ => return None } } d
}
/// Values mixed from three elements each, or taken from one.
pub enum At { One(Vec<i32>), Mix(Vec<([u32; 3], [f32; 3])>) }
impl At {
    pub fn pull(&self, c: &Col) -> Col {
        let l = match self { At::One(ix) => return c.take_or_zero(ix), At::Mix(l) => l }; let n = l.len(); let miss = |i: usize| l[i].1 == [0.0; 3];
        match c {
            Col::F(v) => Col::F(par(n, |i| { let (c, w) = &l[i]; (0..3).map(|k| v[c[k] as usize] * w[k]).sum() })), Col::V(v) => Col::V(par(n, |i| { let (c, w) = &l[i]; (0..3).map(|k| v[c[k] as usize] * w[k]).sum() })), Col::C(v) => Col::C(par(n, |i| { let (c, w) = &l[i]; (0..3).map(|k| v[c[k] as usize] * w[k]).sum::<Vec4>() })), Col::I(v) => Col::I(par(n, |i| { let (c, w) = &l[i]; (0..3).map(|k| v[c[k] as usize] as f32 * w[k]).sum::<f32>().round() as i32 })),
            Col::B(v) => Col::B(par(n, |i| { let (c, w) = &l[i]; !miss(i) && (0..3).map(|k| v[c[k] as usize] as u8 as f32 * w[k]).sum::<f32>() >= 0.5 })), Col::Q(v) => Col::Q(par(n, |i| { if miss(i) { return Quat::from_xyzw(0.0, 0.0, 0.0, 0.0); } let (c, w) = &l[i]; if c[1] == c[2] { return super::func::slerp(v[c[0] as usize], v[c[1] as usize], w[1]); } unlog((0..3).map(|k| log(v[c[k] as usize]) * w[k]).sum()) })),
            Col::M(v) if l.iter().all(|x| x.0[1] == x.0[2]) => Col::M(par(n, |i| { if miss(i) { return Mat4::ZERO; } let (c, w) = &l[i]; let (a, b) = (crate::value::srt(&v[c[0] as usize]), crate::value::srt(&v[c[1] as usize])); Mat4::from_scale_rotation_translation(a.0.lerp(b.0, w[1]), super::func::slerp(a.1, b.1, w[1]), a.2.lerp(b.2, w[1])) })),
            o => { let ix: Vec<i32> = l.iter().map(|(c, w)| if *w == [0.0; 3] { -1 } else { c[(0..3).max_by(|a, b| w[*a].total_cmp(&w[*b])).unwrap_or(0)] as i32 }).collect(); o.take_or_zero(&ix) }
        }
    }
}
struct Target { m: Arc<Mesh>, b: Bvh, tris: Vec<LoopTri> }
impl Target {
    fn new(m: Arc<Mesh>) -> Self { let b = Bvh::new(&m); let tris = m.loop_tris(); Self { m, b, tris } }
    /// The corners of a triangle and their shares at a point.
    fn weights(&self, tri: u32, p: Vec3) -> ([u32; 3], [f32; 3]) { let t = self.tris[tri as usize].corners; let q = t.map(|c| self.m.positions[self.m.corner_vert[c as usize] as usize]); (t, bary(q, p)) }
}
pub fn bary(q: [Vec3; 3], p: Vec3) -> [f32; 3] { let (e0, e1, v) = (q[1] - q[0], q[2] - q[0], p - q[0]); let (a, b, c, d, e) = (e0.dot(e0), e0.dot(e1), e1.dot(e1), v.dot(e0), v.dot(e1)); let den = a * c - b * b; if den.abs() < 1e-30 { return [1.0, 0.0, 0.0]; } let (y, z) = ((c * d - b * e) / den, (a * e - b * d) / den); [1.0 - y - z, y, z] }
/// The faces of each group on their own, with their corners' numbers in the whole mesh.
fn grouped(m: &Mesh, g: &[i32]) -> HashMap<i32, (Target, Vec<u32>)> {
    let mut by: BTreeMap<i32, Vec<u32>> = BTreeMap::new(); for (f, k) in g.iter().enumerate() { by.entry(*k).or_default().push(f as u32); }
    by.into_iter().map(|(k, f)| { let mut s = Mesh { positions: m.positions.clone(), face_offsets: vec![0], ..Default::default() }; let mut c0 = vec![]; for f in &f { for c in m.face(*f as usize) { s.corner_vert.push(m.corner_vert[c]); s.corner_edge.push(m.corner_edge[c]); c0.push(c as u32); } s.face_offsets.push(s.corner_vert.len() as u32); } (k, (Target::new(Arc::new(s)), c0)) }).collect()
}
/// Values on the surface: which domain to read, then how.
fn on_surface(m: &Arc<Mesh>, v: &Fld, hit: Vec<HitRow>) -> Result<Col> {
    let mv = MeshV::new(m); let p = Part::Mesh(&mv); let e = Eval::new(&p, Dom::Point); let d = home(&e, v).unwrap_or(Dom::Corner); if d == Dom::Face { let c = e.on(d).full(v)?; return Ok(At::One(hit.iter().map(|h| h.map_or(-1, |h| h.0 as i32)).collect()).pull(&c)); }
    let d2 = if d == Dom::Corner { d } else { Dom::Point }; let c = e.on(d2).full(v)?; if c.is_empty() { return Ok(Col::zeros(v.ty, 1)); } let l = hit.into_iter().map(|h| match h { Some((_, c, w)) => (if d2 == Dom::Point { c.map(|c| m.corner_vert[c as usize]) } else { c }, w), None => ([0; 3], [0.0; 3]) }).collect(); Ok(At::Mix(l).pull(&c))
}
fn by_id(pos: &[Vec3], g: &[i32]) -> HashMap<i32, (KdTree, Vec<Vec3>)> { let mut by: HashMap<i32, Vec<Vec3>> = HashMap::new(); for (p, g) in pos.iter().zip(g) { by.entry(*g).or_default().push(*p); } by.into_iter().map(|(k, v)| (k, (KdTree::new(&v), v))).collect() }
/// A place on the target: face, corners, shares.
type HitRow = Option<(u32, [u32; 3], [f32; 3])>;
/// A search over places that several outputs share.
#[derive(Clone)]
struct Hits { p: Fld, g: Fld, f: Arc<dyn Fn(Vec3, i32) -> HitRow + Send + Sync> }
impl Hits {
    fn new(p: Fld, g: Fld, f: impl Fn(Vec3, i32) -> HitRow + Send + Sync + 'static) -> Hits { Hits { p: cast_to(p, Ty::V), g: cast_to(g, Ty::I), f: Arc::new(f) } }
    fn get(&self, e: &Eval) -> Result<Vec<HitRow>> { let (p, g) = (e.get(&self.p)?, e.get(&self.g)?); let (p, g) = (Vec3::get(&p), i32::get(&g)); let n = if p.len() == 1 && g.len() == 1 { 1 } else { e.n }; Ok(par(n, |i| (self.f)(at(p, i), at(g, i)))) }
    /// The value there, and whether there is anything.
    fn give(self, n: &mut N, m: Arc<Mesh>, v: Fld) -> Result<bool> { let f = whole(&[v.ty, Ty::B], move |e| { let h = self.get(e)?; let ok = Col::B(h.iter().map(|h| h.is_some()).collect()); Ok(vec![on_surface(&m, &v, h)?, ok]) }); outs(n, f) }
}
/// Nearest edge: a tree over edges drawn as flat triangles.
pub struct Edges { b: Bvh, e: Vec<[Vec3; 2]> }
impl Edges {
    pub fn new(p: &[Vec3], e: &[[u32; 2]]) -> Self { Self { b: Bvh::from_tris(p, &e.iter().map(|e| [e[0], e[1], e[1]]).collect::<Vec<_>>()), e: e.iter().map(|e| e.map(|v| p[v as usize])).collect() } }
    pub fn nearest(&self, p: Vec3) -> Option<(u32, Vec3, f32)> { let h = self.b.nearest(p, f32::INFINITY)?; let [a, b] = self.e[h.tri as usize]; let d = b - a; let l = d.length_squared(); let q = a + d * if l > 0.0 { ((p - a).dot(d) / l).clamp(0.0, 1.0) } else { 0.0 }; Some((h.tri, q, q.distance(p))) }
}
type Near = Box<dyn Fn(Vec3, i32) -> Option<(Vec3, f32)> + Send + Sync>;
fn near_points(pos: &[Vec3], id: &[i32], one: bool) -> Near { let t = by_id(pos, id); Box::new(move |p, g| { let (t, q) = t.get(&if one { 0 } else { g })?; let (i, d) = t.nearest(p)?; Some((q[i as usize], d)) }) }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    match id {
        "GeometryNodeSampleIndex" => {
            let g = n.geo("Geometry")?; let (v, at, d, clamp) = (n.fld("Value")?, n.fld("Index")?, n.dom()?, n.flag("clamp")); let ty = v.ty; let Some(c) = part_with(&g, d) else { return nothing(n) };
            let len = on(&g, c, d, |e| Ok(e.n))?.unwrap_or(0) as i32; let col = on(&g, c, d, |e| e.get(&v))?.unwrap_or_else(|| Arc::new(Col::zeros(ty, 1))); let one = col.len() == 1;
            let f = call(&[ty], vec![at], move |a, _| vec![col.take_or_zero(&i32::get(a[0]).iter().map(|i| { let i = if clamp { (*i).clamp(0, len - 1) } else { *i }; if one && i >= 0 && i < len { 0 } else if one { -1 } else { i } }).collect::<Vec<_>>())]); outs(n, f)
        }
        "GeometryNodeSampleNearest" => {
            let g = n.geo("Geometry")?; let (p, d) = (n.fld("Sample Position")?, n.dom()?); let mesh = g.mesh.filter(|m| m.verts_len() > 0);
            let f = match (mesh, d) {
                (m, Dom::Point) => { let pos = m.map(|m| m.positions.clone()).or_else(|| g.points.filter(|p| p.verts_len() > 0).map(|m| m.positions.clone())); let Some(pos) = pos.filter(|p| !p.is_empty()) else { return nothing(n) }; let t = KdTree::new(&pos); map1(p, move |p: Vec3| t.nearest(p).map_or(0, |x| x.0 as i32)) }
                (Some(m), Dom::Edge) if !m.edges.is_empty() => { let t = Edges::new(&m.positions, &m.edges); map1(p, move |p: Vec3| t.nearest(p).map_or(0, |x| x.0 as i32)) }
                (Some(m), Dom::Face | Dom::Corner) if m.faces_len() > 0 => { let t = Target::new(m); let corner = d == Dom::Corner; map1(p, move |p: Vec3| { let Some(h) = t.b.nearest(p, f32::INFINITY) else { return 0 }; if !corner { return h.face as i32; } let mut b = (f32::MAX, 0); for c in t.m.face(h.face as usize) { let d = t.m.positions[t.m.corner_vert[c] as usize].distance_squared(p); if d < b.0 { b = (d, c as i32); } } b.1 }) }
                _ => return nothing(n),
            }; outs(n, vec![f])
        }
        "GeometryNodeSampleNearestSurface" => {
            let g = n.geo("Mesh")?; let (v, gid, p, s) = (n.fld("Value")?, n.fld("Group ID")?, n.fld("Sample Position")?, n.fld("Sample Group ID")?); let Some(m) = g.mesh.filter(|m| m.faces_len() > 0) else { return nothing(n) };
            let hit = if matches!((&gid.op, &s.op), (Op::Const(a), Op::Const(b)) if a == b) { let t = Target::new(m.clone()); Hits::new(p, s, move |p, _| t.b.nearest(p, f32::INFINITY).map(|h| { let (c, w) = t.weights(h.tri, h.position); (h.face, c, w) })) }
            else { let mv = MeshV::new(&m); let q = Part::Mesh(&mv); let t = grouped(&m, &Eval::new(&q, Dom::Face).ints(&gid)?); let cf = m.corner_faces(); Hits::new(p, s, move |p, g| { let (t, c0) = t.get(&g)?; t.b.nearest(p, f32::INFINITY).map(|h| { let (c, w) = t.weights(h.tri, h.position); let c = c.map(|c| c0[c as usize]); (cf[c[0] as usize], c, w) }) }) }; hit.give(n, m, v)
        }
        "GeometryNodeRaycast" => {
            let g = n.geo("Target Geometry")?; let (v, near, p, d, l) = (n.fld("Attribute")?, &*n.text("Interpolation")? == "Nearest", n.fld("Source Position")?, n.fld("Ray Direction")?, n.fld("Ray Length")?); let ty = v.ty; let Some(m) = g.mesh.filter(|m| m.faces_len() > 0) else { return nothing(n) }; let t = Target::new(m);
            let f = whole(&[Ty::B, Ty::V, Ty::V, Ty::F, ty], move |e| {
                let (p, d, l) = (e.get(&p)?, e.get(&d)?, e.get(&l)?); let (p, d, l) = (Vec3::get(&p), Vec3::get(&d), f32::get(&l)); let w = if p.len() == 1 && d.len() == 1 && l.len() == 1 { 1 } else { e.n }; let h: Vec<Option<Hit>> = par(w, |i| { let d = at(d, i).normalize_or_zero(); let l = at(l, i); if d == Vec3::ZERO || l < 0.0 { return None; } t.b.ray_cast(at(p, i), d, l) });
                let s = h.iter().map(|h| h.as_ref().map(|h| { let (c, w) = t.weights(h.tri, h.position); if near { let k = (0..3).max_by(|a, b| w[*a].total_cmp(&w[*b])).unwrap_or(0); let mut o = [0.0; 3]; o[k] = 1.0; (h.face, c, o) } else { (h.face, c, w) } })).collect(); let g = |f: &dyn Fn(&Hit) -> Vec3| h.iter().map(|h| h.as_ref().map_or(Vec3::ZERO, f)).collect::<Vec<_>>();
                Ok(vec![Col::B(h.iter().map(|h| h.is_some()).collect()), Col::V(g(&|h| h.position)), Col::V(g(&|h| { let q = t.tris[h.tri as usize].corners.map(|c| t.m.positions[t.m.corner_vert[c as usize] as usize]); (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero() })), Col::F(h.iter().map(|h| h.as_ref().map_or(0.0, |h| h.distance)).enumerate().map(|(i, d)| if h[i].is_some() { d } else { at(l, i) }).collect()), on_surface(&t.m, &v, s)?])
            }); outs(n, f)
        }
        "GeometryNodeSampleUVSurface" => {
            let g = n.geo("Mesh")?; let (v, uv, p) = (n.fld("Value")?, n.fld("Source UV Map")?, n.fld("Sample UV")?); let Some(m) = g.mesh.filter(|m| m.faces_len() > 0) else { return nothing(n) };
            // The UV map as a flat mesh.
            let uv = { let mv = MeshV::new(&m); let q = Part::Mesh(&mv); Eval::new(&q, Dom::Corner).vecs(&uv)? }; let tris = m.loop_tris(); let flat: Vec<Vec3> = uv.iter().map(|v| Vec3::new(v.x, v.y, 0.0)).collect(); let b = Bvh::from_tris(&flat, &tris.iter().map(|t| t.corners).collect::<Vec<_>>());
            Hits::new(p, k(0i32), move |p, _| { let p = Vec3::new(p.x, p.y, 0.0); let h = b.nearest(p, 1e-4)?; let t = &tris[h.tri as usize]; let w = bary(t.corners.map(|c| flat[c as usize]), p); w.iter().all(|w| *w > -1e-4).then_some((t.face, t.corners, w)) }).give(n, m, v)
        }
        "GeometryNodeProximity" => {
            let g = n.geo("Target")?; let (gid, p, s) = (n.fld("Group ID")?, n.fld("Source Position")?, n.fld("Sample Group ID")?); let one = matches!((&gid.op, &s.op), (Op::Const(a), Op::Const(b)) if a == b); let mut parts: Vec<Near> = vec![];
            if let Some(m) = g.mesh.filter(|m| m.verts_len() > 0) {
                let ids = |d: Dom| -> Result<Vec<i32>> { let mv = MeshV::new(&m); let q = Part::Mesh(&mv); let e = Eval::new(&q, d); if one { Ok(vec![0; e.n]) } else { e.ints(&gid) } };
                match n.prop("target_element") {
                    "POINTS" => parts.push(near_points(&m.positions, &ids(Dom::Point)?, one)),
                    "EDGES" => { let mut by: HashMap<i32, Vec<[u32; 2]>> = HashMap::new(); for (e, g) in m.edges.iter().zip(&ids(Dom::Edge)?) { by.entry(*g).or_default().push(*e); } let t: HashMap<i32, Edges> = by.into_iter().map(|(k, e)| (k, Edges::new(&m.positions, &e))).collect(); parts.push(Box::new(move |p, g| { let (_, q, d) = t.get(&if one { 0 } else { g })?.nearest(p)?; Some((q, d)) })); }
                    _ if one => { let t = Bvh::new(&m); parts.push(Box::new(move |p, _| t.nearest(p, f32::INFINITY).map(|h| (h.position, h.distance)))); }
                    _ => { let t = grouped(&m, &ids(Dom::Face)?); parts.push(Box::new(move |p, g| t.get(&g)?.0.b.nearest(p, f32::INFINITY).map(|h| (h.position, h.distance)))); }
                }
            }
            if let Some(m) = g.points.filter(|m| m.verts_len() > 0) { let id = if one { vec![0; m.verts_len()] } else { let q = Part::Points(&m); Eval::new(&q, Dom::Point).ints(&gid)? }; parts.push(near_points(&m.positions, &id, one)); }
            let f = call(&[Ty::V, Ty::F, Ty::B], vec![cast_to(p, Ty::V), cast_to(s, Ty::I)], move |c, w| { let (p, s) = (Vec3::get(c[0]), i32::get(c[1])); let r: Vec<Option<(Vec3, f32)>> = (0..width(c, w)).map(|i| parts.iter().filter_map(|f| f(at(p, i), at(s, i))).min_by(|a, b| a.1.total_cmp(&b.1))).collect(); vec![Col::V(r.iter().map(|x| x.map_or(Vec3::ZERO, |x| x.0)).collect()), Col::F(r.iter().map(|x| x.map_or(0.0, |x| x.1)).collect()), Col::B(r.iter().map(|x| x.is_some()).collect())] }); outs(n, f)
        }
        "GeometryNodeIndexOfNearest" => {
            let (p, g) = (n.fld("Position")?, n.fld("Group ID")?);
            let f = whole(&[Ty::I, Ty::B], move |e| { let (p, g) = (e.vecs(&p)?, e.ints(&g)?); let mut by: BTreeMap<i32, Vec<u32>> = BTreeMap::new(); for (i, g) in g.iter().enumerate() { by.entry(*g).or_default().push(i as u32); } let mut r = vec![-1i32; p.len()];
                for l in by.values() { let q = gather(&p, l); let t = KdTree::new(&q); let near = par(l.len(), |i| t.nearest_n(q[i], 2).into_iter().find(|x| x.0 != i as u32).map(|x| l[x.0 as usize] as i32)); for (i, x) in l.iter().zip(near) { if let Some(x) = x { r[*i as usize] = x; } } }
                Ok(vec![Col::I(r.clone()), Col::B(r.iter().map(|x| *x >= 0).collect())]) }); outs(n, f)
        }
        "GeometryNodeSampleCurve" => {
            let g = n.geo("Curves")?; let len_mode = n.prop("mode") == "LENGTH"; let all = n.flag("use_all_curves"); let (v, l, ci) = (n.fld("Value")?, n.fld(if len_mode { "Length" } else { "Factor" })?, n.fld("Curve Index")?); let ty = v.ty; let Some(c) = g.curves.filter(|c| !c.is_empty()) else { return nothing(n) };
            let (vals, per_curve) = { let p = Part::Curves(&c); let e = Eval::new(&p, Dom::Point); if home(&e, &v) == Some(Dom::Curve) { (e.on(Dom::Curve).full(&v)?, true) } else { (e.full(&v)?, false) } }; let len = Lengths::new(&c); let vals = if per_curve { vals } else { len.fine.attr(&vals) }; let t = len.fine.tangents(&c); let nor = len.fine.normals(&c, &t); let count = c.len(); let mut sums = vec![0f32]; for i in 0..count { let s = sums[i] + len.total(i); sums.push(s); }
            let f = call(&[ty, Ty::V, Ty::V, Ty::V], vec![cast_to(l, Ty::F), cast_to(ci, Ty::I)], move |a, w| {
                let (l, ci) = (f32::get(a[0]), i32::get(a[1])); let w = width(a, w); let r: Vec<(i32, u32, u32, f32)> = (0..w).map(|i| { let mut x = at(l, i); let k = if all { let t = sums[count]; if !len_mode { x = x.clamp(0.0, 1.0) * t; } let y = x.clamp(0.0, t); let k = (sums.partition_point(|s| *s <= y).max(1) - 1).min(count - 1); x = y - sums[k]; k as i32 } else { let k = at(ci, i); if k < 0 || k as usize >= count { return (-1, 0, 0, 0.0); } if !len_mode { x = x.clamp(0.0, 1.0) * len.total(k as usize); } k }; let (a, b, t) = len.find(k as usize, x); (k, a, b, t) }).collect();
                let two = At::Mix(r.iter().map(|x| if x.0 < 0 { ([0; 3], [0.0; 3]) } else { ([x.1, x.2, x.2], [1.0 - x.3, x.3, 0.0]) }).collect()); let between = |v: &[Vec3], unit: bool| -> Col { Col::V(r.iter().map(|x| if x.0 < 0 { Vec3::ZERO } else { let q = v[x.1 as usize].lerp(v[x.2 as usize], x.3); if unit { q.normalize_or_zero() } else { q } }).collect()) };
                vec![if per_curve { At::One(r.iter().map(|x| x.0).collect()).pull(&vals) } else { two.pull(&vals) }, between(&len.fine.positions, false), between(&t, true), between(&nor, true)]
            }); outs(n, f)
        }
        _ => Ok(false),
    }
}
