//! Geometries put together: joined as they are, or copies made real.
use crate::{curves::split, geo::*, value::*};
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use xen_core::*;

/// A geometry in its place, with what its copies carry.
pub struct Piece { pub g: Arc<Geo>, pub m: Mat4, /// Which copy it is, for attributes; None: nothing to carry.
    pub from: Option<u32> }
/// Attributes that copies hand to what they are made of, one value a piece.
pub type Carry = Vec<(String, Col)>;

fn rank(d: &AttrData) -> u8 { match d { AttrData::Bool(_) => 0, AttrData::Int(_) => 1, AttrData::Float(_) => 2, AttrData::Float2(_) => 3, AttrData::Float3(_) => 4, AttrData::Quat(_) => 5, AttrData::ByteColor(_) => 6, AttrData::Color(_) => 7, AttrData::Str(_) => 8 } }
fn kind(d: &AttrData) -> &'static str { match d { AttrData::Bool(_) => "BOOLEAN", AttrData::Int(_) => "INT", AttrData::Float(_) => "FLOAT", AttrData::Float2(_) => "FLOAT2", AttrData::Float3(_) => "FLOAT_VECTOR", AttrData::Quat(_) => "QUATERNION", AttrData::ByteColor(_) => "BYTE_COLOR", AttrData::Color(_) => "FLOAT_COLOR", AttrData::Str(_) => "STRING" } }
fn blank(k: &AttrData, n: usize) -> AttrData { match k { AttrData::Bool(_) => AttrData::Bool(vec![false; n]), AttrData::Int(_) => AttrData::Int(vec![0; n]), AttrData::Float(_) => AttrData::Float(vec![0.0; n]), AttrData::Float2(_) => AttrData::Float2(vec![Vec2::ZERO; n]), AttrData::Float3(_) => AttrData::Float3(vec![Vec3::ZERO; n]), AttrData::Quat(_) => AttrData::Quat(vec![[1.0, 0.0, 0.0, 0.0]; n]), AttrData::ByteColor(_) => AttrData::ByteColor(vec![[0; 4]; n]), AttrData::Color(_) => AttrData::Color(vec![[0.0; 4]; n]), AttrData::Str(_) => AttrData::Str(vec![String::new(); n]) } }
/// Copies `from` into its stretch of `to`; stretches do not overlap.
fn fill(to: &mut AttrData, offsets: &[u32], from: &(dyn Fn(usize) -> Option<std::borrow::Cow<'static, AttrData>> + Sync)) {
    fn go<T: Clone + Send + Sync + 'static>(to: &mut [T], offsets: &[u32], get: impl Fn(usize) -> Option<std::borrow::Cow<'static, AttrData>> + Sync, un: impl Fn(&AttrData) -> Option<&Vec<T>> + Sync) { split(offsets, to).into_par_iter().enumerate().for_each(|(i, s)| { if let Some(d) = get(i) { if let Some(v) = un(&d) { if v.len() == s.len() { s.clone_from_slice(v); } else if v.len() == 1 { s.fill(v[0].clone()); } } } }); }
    macro_rules! g { ($($k:ident)*) => { match to { $(AttrData::$k(v) => go(v, offsets, from, |d| if let AttrData::$k(v) = d { Some(v) } else { None }),)* } } } g!(Bool Int Float Float2 Float3 Quat ByteColor Color Str)
}
/// All attributes of the parts, each as long as the whole. `order`: how much a domain holds, to choose where parts differ.
fn attributes(parts: &[&Attrs], offsets: &HashMap<Domain, Vec<u32>>, adapt: &(dyn Fn(usize, &Col, Domain, Domain) -> Col + Sync), carry: &Carry, froms: &[Option<u32>], to: Domain, skip: &dyn Fn(&str) -> bool) -> Attrs {
    let mut names: IndexMap<String, (Domain, AttrData)> = IndexMap::new(); let mut seen = std::collections::HashSet::new();
    for a in parts { if !seen.insert(*a as *const Attrs) { continue; } for (k, x) in a.iter() { if skip(k) { continue; } match names.get_mut(k) { None => { names.insert(k.clone(), (x.domain, blank(&x.data, 0))); } Some(n) => { if n.0 != x.domain { n.0 = if n.0 == Domain::Edge && x.domain == Domain::Edge { n.0 } else if offsets.contains_key(&Domain::Corner) { Domain::Corner } else { Domain::Point }; } if rank(&x.data) > rank(&n.1) { n.1 = blank(&x.data, 0); } } } } }
    let mut out: Attrs = IndexMap::new();
    for (k, (d, t)) in names {
        let o = &offsets[&d]; let n = *o.last().unwrap_or(&0) as usize; let mut data = blank(&t, n); let same = parts.iter().all(|a| a.get(&k).is_none_or(|x| x.domain == d && rank(&x.data) == rank(&t))); let own = carry.iter().find(|c| c.0 == k);
        let get = |i: usize| -> Option<std::borrow::Cow<'static, AttrData>> { let Some(x) = parts[i].get(&k) else { return own.zip(froms[i]).map(|(c, f)| std::borrow::Cow::Owned(data_of(c.1.at(f as usize), kind(&t)))) }; let c = col_of(&x.data); let c = if x.domain == d { c } else { adapt(i, &c, x.domain, d) }; Some(std::borrow::Cow::Owned(data_of(cast(&c, col_of(&blank(&t, 0)).ty()), kind(&t)))) };
        if same && own.is_none() { copy(&mut data, o, parts, &k); } else { fill(&mut data, o, &get); } out.insert(k, Attribute { domain: d, data });
    }
    for (k, c) in carry { if out.contains_key(k) || skip(k) { continue; } let o = &offsets[&to]; let mut ix = vec![0u32; *o.last().unwrap_or(&0) as usize]; split(o, &mut ix).into_par_iter().zip(froms).for_each(|(s, f)| s.fill(f.unwrap_or(0))); put_attr(&mut out, k, to, c.take(&ix), ""); } out
}
/// The plain case: every part has the attribute with the same type and domain, or none.
fn copy(to: &mut AttrData, offsets: &[u32], parts: &[&Attrs], k: &str) {
    fn go<T: Clone + Send + Sync>(to: &mut [T], offsets: &[u32], parts: &[&Attrs], k: &str, un: impl Fn(&AttrData) -> Option<&Vec<T>> + Sync) { let mut last: Option<(*const Attrs, Option<&Vec<T>>)> = None; let v: Vec<Option<&Vec<T>>> = parts.iter().map(|a| { let p = *a as *const Attrs; match last { Some((q, v)) if q == p => v, _ => { let v = a.get(k).and_then(|x| un(&x.data)); last = Some((p, v)); v } } }).collect(); split(offsets, to).into_par_iter().zip(v).with_min_len(64).for_each(|(s, v)| if let Some(v) = v { if v.len() == s.len() { s.clone_from_slice(v); } }); }
    macro_rules! g { ($($t:ident)*) => { match to { $(AttrData::$t(v) => go(v, offsets, parts, k, |d| if let AttrData::$t(v) = d { Some(v) } else { None }),)* } } } g!(Bool Int Float Float2 Float3 Quat ByteColor Color Str)
}
fn sums(n: impl Iterator<Item = usize>) -> Result<Vec<u32>> { let mut o = vec![0u32]; let mut s = 0usize; for x in n { s += x; if s > u32::MAX as usize / 2 { return Err(XenError::invalid("the geometry has more than two billion elements")); } o.push(s as u32); } Ok(o) }
/// Materials of all parts, each once, and each part's numbers in that list.
fn materials(parts: &[&Vec<Option<Id<Material>>>]) -> (Vec<Option<Id<Material>>>, Vec<Vec<i32>>) { let mut all: Vec<Option<Id<Material>>> = vec![]; let l = parts.iter().map(|m| m.iter().map(|m| match all.iter().position(|a| a == m) { Some(i) => i as i32, None => { all.push(*m); all.len() as i32 - 1 } }).collect()).collect(); (all, l) }
/// Material numbers after joining, where any part has one that is not 0.
fn slots(maps: &[Vec<i32>], count: usize, offsets: &[u32], attrs: &[&Attrs]) -> Option<Vec<i32>> {
    if count < 2 { return None; } let mut v = vec![0i32; *offsets.last().unwrap_or(&0) as usize]; split(offsets, &mut v).into_par_iter().enumerate().for_each(|(i, s)| { let m = &maps[i]; let at = |k: i32| m.get(k.max(0) as usize).copied().unwrap_or(0); match attrs[i].get("material_index") { Some(Attribute { data: AttrData::Int(x), .. }) if x.len() == s.len() => for (s, x) in s.iter_mut().zip(x) { *s = at(*x); }, _ => s.fill(at(0)) } }); Some(v)
}
fn moved(to: &mut [Vec3], from: &[Vec3], m: &Mat4) { if *m == Mat4::IDENTITY { to.copy_from_slice(from); } else { for (t, f) in to.iter_mut().zip(from) { *t = m.transform_point3(*f); } } }

fn meshes(p: &[(&Mesh, Mat4, Option<u32>)], carry: &Carry) -> Result<Mesh> {
    let vo = sums(p.iter().map(|x| x.0.verts_len()))?; let eo = sums(p.iter().map(|x| x.0.edges_len()))?; let fo = sums(p.iter().map(|x| x.0.faces_len()))?; let co = sums(p.iter().map(|x| x.0.corners_len()))?; let end = |o: &[u32]| o[o.len() - 1] as usize; let mut m = Mesh { name: p[0].0.name.clone(), ..Default::default() };
    m.positions = vec![Vec3::ZERO; end(&vo)]; split(&vo, &mut m.positions).into_par_iter().zip(p).with_min_len(64).for_each(|(s, x)| moved(s, &x.0.positions, &x.1));
    m.edges = vec![[0; 2]; end(&eo)]; split(&eo, &mut m.edges).into_par_iter().enumerate().with_min_len(64).for_each(|(i, s)| for (s, e) in s.iter_mut().zip(&p[i].0.edges) { *s = [e[0] + vo[i], e[1] + vo[i]]; });
    m.corner_vert = vec![0; end(&co)]; split(&co, &mut m.corner_vert).into_par_iter().enumerate().with_min_len(64).for_each(|(i, s)| for (s, e) in s.iter_mut().zip(&p[i].0.corner_vert) { *s = e + vo[i]; }); m.corner_edge = vec![0; end(&co)]; split(&co, &mut m.corner_edge).into_par_iter().enumerate().with_min_len(64).for_each(|(i, s)| for (s, e) in s.iter_mut().zip(&p[i].0.corner_edge) { *s = e + eo[i]; });
    if end(&fo) > 0 { m.face_offsets = vec![0; end(&fo) + 1]; split(&fo, &mut m.face_offsets).into_par_iter().enumerate().with_min_len(64).for_each(|(i, s)| for (s, e) in s.iter_mut().zip(&p[i].0.face_offsets) { *s = e + co[i]; }); let l = m.face_offsets.len() - 1; m.face_offsets[l] = co[co.len() - 1]; }
    // Among several, faces of a mesh without slots use an empty one.
    let none = vec![None]; let (mats, maps) = materials(&p.iter().map(|x| if p.len() > 1 && x.0.materials.is_empty() && x.0.faces_len() > 0 { &none } else { &x.0.materials }).collect::<Vec<_>>()); m.materials = mats; let attrs: Vec<&Attrs> = p.iter().map(|x| &x.0.attributes).collect(); let froms: Vec<Option<u32>> = p.iter().map(|x| x.2).collect(); let offsets: HashMap<Domain, Vec<u32>> = [(Domain::Point, vo.clone()), (Domain::Edge, eo), (Domain::Face, fo.clone()), (Domain::Corner, co)].into();
    m.attributes = attributes(&attrs, &offsets, &|i, c, a, b| MeshV::new(p[i].0).adapt(c, dom_of(a, false), dom_of(b, false)), carry, &froms, Domain::Point, &|k| k == "material_index"); if let Some(v) = slots(&maps, m.materials.len(), &fo, &attrs) { m.attributes.insert("material_index".into(), Attribute { domain: Domain::Face, data: AttrData::Int(v) }); } else if attrs.iter().any(|a| a.contains_key("material_index")) && m.materials.len() < 2 { let _ = &maps; }
    for x in p { for u in &x.0.uv_maps { if !m.uv_maps.contains(u) { m.uv_maps.push(u.clone()); } } for g in &x.0.vertex_groups { if !m.vertex_groups.contains(g) { m.vertex_groups.push(g.clone()); } } } if !m.vertex_groups.is_empty() { m.weights = Vec::with_capacity(end(&vo)); for x in p { let map: Vec<u16> = x.0.vertex_groups.iter().map(|g| m.vertex_groups.iter().position(|h| h == g).unwrap_or(0) as u16).collect(); if x.0.weights.is_empty() { m.weights.resize(m.weights.len() + x.0.verts_len(), Default::default()); } else { m.weights.extend(x.0.weights.iter().map(|w| w.iter().map(|w| (map[w.0 as usize], w.1)).collect())); } } }
    Ok(m)
}
fn curves(p: &[(&Curves, Mat4, Option<u32>)], carry: &Carry) -> Result<Curves> {
    let po = sums(p.iter().map(|x| x.0.positions.len()))?; let co = sums(p.iter().map(|x| x.0.len()))?; let mut c = Curves { offsets: vec![0; co[co.len() - 1] as usize + 1], positions: vec![Vec3::ZERO; po[po.len() - 1] as usize], ..Default::default() }; split(&po, &mut c.positions).into_par_iter().zip(p).for_each(|(s, x)| moved(s, &x.0.positions, &x.1)); split(&co, &mut c.offsets).into_par_iter().enumerate().for_each(|(i, s)| for (s, o) in s.iter_mut().zip(&p[i].0.offsets) { *s = o + po[i]; }); let l = c.offsets.len() - 1; c.offsets[l] = po[po.len() - 1];
    let (mats, maps) = materials(&p.iter().map(|x| &x.0.materials).collect::<Vec<_>>()); c.materials = mats; let attrs: Vec<&Attrs> = p.iter().map(|x| &x.0.attributes).collect(); let froms: Vec<Option<u32>> = p.iter().map(|x| x.2).collect(); let offsets: HashMap<Domain, Vec<u32>> = [(Domain::Point, po.clone()), (CURVE, co.clone())].into();
    c.attributes = attributes(&attrs, &offsets, &|i, v, a, b| p[i].0.adapt(v, dom_of(a, true), dom_of(b, true)), carry, &froms, Domain::Point, &|k| k == "material_index"); if let Some(v) = slots(&maps, c.materials.len(), &co, &attrs) { c.attributes.insert("material_index".into(), Attribute { domain: CURVE, data: AttrData::Int(v) }); }
    // Curves without these settings have their usual values, not zeros.
    let usual = |c: &mut Curves, k: &str, d: Domain, z: Col, o: &[u32]| { if !c.attributes.contains_key(k) { return; } for i in 0..p.len() { if !p[i].0.attributes.contains_key(k) { if let Some((_, mut v)) = get_attr(&c.attributes, k) { v.scatter(&(o[i]..o[i + 1]).collect::<Vec<_>>(), &z); c.set(k, d, v); } } } }; usual(&mut c, "radius", Domain::Point, Col::F(vec![0.01]), &po); usual(&mut c, "resolution", CURVE, Col::I(vec![12]), &co); usual(&mut c, "nurbs_order", CURVE, Col::I(vec![4]), &co); usual(&mut c, "nurbs_weight", Domain::Point, Col::F(vec![1.0]), &po);
    for (i, x) in p.iter().enumerate() { if x.1 != Mat4::IDENTITY { for k in ["handle_left", "handle_right"] { if let Some(Attribute { data: AttrData::Float3(v), .. }) = c.attributes.get_mut(k) { for v in &mut v[po[i] as usize..po[i + 1] as usize] { *v = x.1.transform_point3(*v); } } } } } Ok(c)
}
fn points(p: &[(&Mesh, Mat4, Option<u32>)], carry: &Carry) -> Result<Mesh> {
    let o = sums(p.iter().map(|x| x.0.verts_len()))?; let mut m = Mesh { positions: vec![Vec3::ZERO; o[o.len() - 1] as usize], ..Default::default() }; split(&o, &mut m.positions).into_par_iter().zip(p).with_min_len(64).for_each(|(s, x)| moved(s, &x.0.positions, &x.1)); m.materials = materials(&p.iter().map(|x| &x.0.materials).collect::<Vec<_>>()).0;
    let attrs: Vec<&Attrs> = p.iter().map(|x| &x.0.attributes).collect(); let froms: Vec<Option<u32>> = p.iter().map(|x| x.2).collect(); m.attributes = attributes(&attrs, &[(Domain::Point, o)].into(), &|_, c, _, _| c.clone(), carry, &froms, Domain::Point, &|_| false); Ok(m)
}
fn instances(p: &[(&Inst, Mat4, Option<u32>)], carry: &Carry) -> Result<Inst> {
    let o = sums(p.iter().map(|x| x.0.len()))?; let mut r = Inst::default(); for (i, _, _) in p { let map: Vec<u32> = i.refs.iter().map(|x| match r.refs.iter().rposition(|y| same(x, y)) { Some(k) => k as u32, None => { r.refs.push(x.clone()); r.refs.len() as u32 - 1 } }).collect(); r.of.extend(i.of.iter().map(|x| map[*x as usize])); }
    for x in p { r.mats.extend(x.0.mats.iter().map(|m| x.1 * *m)); } let attrs: Vec<&Attrs> = p.iter().map(|x| &x.0.attributes).collect(); let froms: Vec<Option<u32>> = p.iter().map(|x| x.2).collect(); r.attributes = attributes(&attrs, &[(Domain::Point, o)].into(), &|_, c, _, _| c.clone(), carry, &froms, Domain::Point, &|_| false); Ok(r)
}
/// Whether two references are to the very same thing.
pub fn same(a: &Ref, b: &Ref) -> bool { match (a, b) { (Ref::Object(a), Ref::Object(b)) => a == b, (Ref::Collection(a), Ref::Collection(b)) => a == b, (Ref::Geo(a), Ref::Geo(b)) => Arc::ptr_eq(a, b), _ => false } }

/// One geometry out of many. Copies inside them stay copies.
pub fn join(p: Vec<Piece>, carry: &Carry) -> Result<Geo> {
    if p.len() == 1 && p[0].m == Mat4::IDENTITY && (carry.is_empty() || p[0].from.is_none()) { return Ok(p.into_iter().next().map(|p| Arc::unwrap_or_clone(p.g)).unwrap_or_default()); }
    let mut g = Geo { name: p.iter().map(|p| p.g.name.as_str()).find(|n| !n.is_empty()).unwrap_or("").into(), ..Default::default() }; macro_rules! part { ($f:ident, $make:ident) => { let l: Vec<_> = p.iter().filter_map(|p| Some((&**p.g.$f.as_ref()?, p.m, p.from))).collect(); if !l.is_empty() { g.$f = Some(Arc::new(if l.len() == 1 && l[0].1 == Mat4::IDENTITY && (carry.is_empty() || l[0].2.is_none()) { l[0].0.clone() } else { $make(&l, carry)? })); } } }
    part!(mesh, meshes); part!(curves, curves); part!(points, points); part!(inst, instances); let v: Vec<(String, Arc<crate::grid::Grid>)> = p.iter().flat_map(|p| p.g.volumes.iter().flat_map(|v| v.iter()).map(|(n, v)| (n.clone(), if p.m == Mat4::IDENTITY { v.clone() } else { Arc::new(crate::grid::Grid { matrix: p.m * v.matrix, ..(**v).clone() }) }))).collect(); if !v.is_empty() || p.iter().any(|p| p.g.volumes.is_some()) { g.volumes = Some(Arc::new(v)); }
    for x in &p { if let Some(b) = &x.g.bundle { let mut all = g.bundle.take().map(Arc::unwrap_or_clone).unwrap_or_default(); for (k, v) in b.iter() { all.entry(k.clone()).or_insert_with(|| v.clone()); } g.bundle = Some(Arc::new(all)); } } Ok(g)
}
/// Moves a geometry and everything in it.
pub fn transform(g: &mut Geo, m: &Mat4) {
    if *m == Mat4::IDENTITY { return; } let normal = Mat3::from_mat4(*m).inverse().transpose(); let turn = |a: &mut Attrs| if let Some(Attribute { data: AttrData::Float3(v), .. }) = a.get_mut("custom_normal") { for v in v { *v = (normal * *v).normalize_or_zero(); } };
    if let Some(x) = &mut g.mesh { let x = Arc::make_mut(x); x.positions.par_iter_mut().with_min_len(4096).for_each(|p| *p = m.transform_point3(*p)); turn(&mut x.attributes); } if let Some(x) = &mut g.points { Arc::make_mut(x).positions.par_iter_mut().with_min_len(4096).for_each(|p| *p = m.transform_point3(*p)); }
    if let Some(x) = &mut g.curves { let x = Arc::make_mut(x); x.positions.par_iter_mut().with_min_len(4096).for_each(|p| *p = m.transform_point3(*p)); for k in ["handle_left", "handle_right"] { if let Some(Attribute { data: AttrData::Float3(v), .. }) = x.attributes.get_mut(k) { for v in v { *v = m.transform_point3(*v); } } } turn(&mut x.attributes); }
    if let Some(x) = &mut g.inst { Arc::make_mut(x).mats.par_iter_mut().with_min_len(4096).for_each(|p| *p = *m * *p); } if let Some(v) = &mut g.volumes { for (_, v) in Arc::make_mut(v) { let g = Arc::make_mut(v); g.matrix = *m * g.matrix; } }
}

/// What copies are of, as geometry; the objects themselves come from the scene.
pub type Look<'a> = &'a dyn Fn(&Ref) -> Result<Vec<(Arc<Geo>, Mat4)>>;
/// Makes copies real down to a depth. `keep`: copies of the outermost level that stay.
pub fn realize(g: Geo, look: Look, keep: Option<&[bool]>, depth: Option<&[i32]>) -> Result<Geo> {
    let Some(i) = g.inst.clone() else { return Ok(g) }; if i.is_empty() { return Ok(Geo { inst: None, ..g }); }
    let mut out: Vec<Piece> = vec![]; let rest = Geo { inst: None, ..g }; if !rest.is_empty() { out.push(Piece { g: Arc::new(rest), m: Mat4::IDENTITY, from: None }); } let mut names: IndexMap<String, Col> = IndexMap::new(); let ids = matches!(i.attributes.get("id"), Some(Attribute { data: AttrData::Int(_), .. }));
    // Per level, the attributes of copies that no inner copy sets itself.
    struct W<'x> { look: Look<'x>, out: Vec<Piece>, rows: Vec<Row>, inst: Vec<Arc<Inst>>, seen: HashMap<(usize, u32), Vec<(Arc<Geo>, Mat4)>>, ids: Vec<i32> } struct Row { above: u32, level: u32, index: u32 }
    fn walk(w: &mut W, i: &Arc<Inst>, m: Mat4, above: u32, keep: Option<&[bool]>, depth: Option<&[i32]>, left: i32, id: i32) -> Result<()> {
        let level = w.inst.len() as u32; w.inst.push(i.clone()); let at = Arc::as_ptr(i) as usize; let own = match i.attributes.get("id") { Some(Attribute { data: AttrData::Int(v), .. }) => Some(v), _ => None };
        for r in 0..i.refs.len() as u32 { if !w.seen.contains_key(&(at, r)) && i.of.contains(&r) { let l = (w.look)(&i.refs[r as usize])?; w.seen.insert((at, r), l); } }
        for k in 0..i.len() { if keep.is_some_and(|x| x[k]) { continue; } let row = w.rows.len() as u32; w.rows.push(Row { above, level, index: k as u32 }); let hid = own.map_or(id, |v| hash2(id, v[k])); w.ids.push(hid); let left = depth.map_or(left, |d| d[k]); let here = m * i.mats[k]; let l = w.seen[&(at, i.of[k])].clone();
            for (g, t) in l { let m = here * t; if let Some(j) = g.inst.as_ref().filter(|j| !j.is_empty()) { let j = j.clone(); if left > 1 || left <= 0 { walk(w, &j, m, row, None, None, left - 1, hid)?; } else { w.out.push(Piece { g: Arc::new(Geo { inst: Some(j), ..Default::default() }), m, from: Some(row) }); } if g.mesh.is_some() || g.curves.is_some() || g.points.is_some() || g.volumes.is_some() { w.out.push(Piece { g: Arc::new(Geo { inst: None, ..(*g).clone() }), m, from: Some(row) }); } } else { w.out.push(Piece { g, m, from: Some(row) }); } } } Ok(())
    }
    let mut w = W { look, out, rows: vec![], inst: vec![], seen: HashMap::new(), ids: vec![] }; walk(&mut w, &i, Mat4::IDENTITY, u32::MAX, keep, depth, 0, 0)?; let W { mut out, rows, inst, ids: hid, .. } = w;
    for i in &inst { for (k, a) in &i.attributes { let base = is_matrix_part(k).unwrap_or(k); if base != "id" && !names.contains_key(base) { if let Some((_, c)) = get_attr(&i.attributes, base) { let _ = a; names.insert(base.into(), Col::zeros(c.ty(), 1)); } } } }
    let mut carry: Carry = vec![]; for (k, z) in names { let mut col = Col::zeros(z.ty(), rows.len()); let have: Vec<Option<Col>> = inst.iter().map(|i| get_attr(&i.attributes, &k).map(|x| cast(&x.1, z.ty()))).collect(); // the innermost copy that has it decides
        if inst.len() == 1 { if let Some(h) = &have[0] { let ix: Vec<u32> = rows.iter().map(|r| r.index).collect(); col = h.take(&ix); } } else { for r in 0..rows.len() { let mut at = r as u32; while at != u32::MAX { let q = &rows[at as usize]; if let Some(h) = &have[q.level as usize] { col.scatter(&[r as u32], &h.at(q.index as usize)); break; } at = q.above; } } } carry.push((k, col)); }
    let some_id = ids || inst.iter().any(|i| i.attributes.contains_key("id")); if some_id { for p in &mut out { let Some(r) = p.from else { continue }; let mut g = (*p.g).clone(); let h = hid[r as usize]; let set = |a: &mut Attrs, n: usize| { let v = match a.get("id") { Some(Attribute { data: AttrData::Int(v), .. }) => v.iter().map(|x| hash2(h, *x)).collect(), _ => (0..n as i32).map(|x| hash2(h, x)).collect() }; a.insert("id".into(), Attribute { domain: Domain::Point, data: AttrData::Int(v) }); }; if let Some(m) = &mut g.mesh { let m = Arc::make_mut(m); let n = m.verts_len(); set(&mut m.attributes, n); } if let Some(m) = &mut g.points { let m = Arc::make_mut(m); let n = m.verts_len(); set(&mut m.attributes, n); } if let Some(m) = &mut g.curves { let m = Arc::make_mut(m); let n = m.positions.len(); set(&mut m.attributes, n); } p.g = Arc::new(g); } }
    if let Some(k) = keep { let ix: Vec<u32> = (0..i.len() as u32).filter(|x| k[*x as usize]).collect(); if !ix.is_empty() { out.push(Piece { g: Arc::new(Geo::of_inst(i.take(&ix))), m: Mat4::IDENTITY, from: None }); } }
    if out.is_empty() { return Ok(Geo::default()); } join(out, &carry)
}
/// Bob Jenkins' lookup3 (public domain) of two words.
pub fn hash3(a: [u32; 3]) -> u32 { xen_shade::generated::hash3(a[0], a[1], a[2]) }
pub fn hash2(a: i32, b: i32) -> i32 { xen_shade::generated::hash2(a as u32, b as u32) as i32 }
