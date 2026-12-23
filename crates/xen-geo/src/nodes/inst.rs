//! Copies: where they come from, how they move, and how they become real geometry; whole geometries joined, split and moved.
use super::attrs::{on, Comp};
use crate::{field::*, geo::*, join::*, run::*, value::*};
use std::sync::Arc;
use xen_core::*;

/// Box around what a reference holds, in its own space. Objects and collections need the scene: see `Host`.
pub fn ref_bounds(r: &Ref) -> Option<(Vec3, Vec3)> { match r { Ref::Geo(g) => bounds(g, false, &|r| Ok(match r { Ref::Geo(g) => vec![(g.clone(), Mat4::IDENTITY)], _ => vec![] })).ok().flatten(), _ => None } }
type Box3 = Option<(Vec3, Vec3)>;
fn hull(a: Box3, b: Box3) -> Box3 { match (a, b) { (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))), (a, b) => a.or(b) } }
fn around(p: impl Iterator<Item = Vec3>) -> Box3 { p.fold(None, |b, p| hull(b, Some((p, p)))) }
/// `radius`: curves and points count with their thickness.
pub fn bounds(g: &Geo, radius: bool, look: Look) -> Result<Box3> {
    let thick = |p: &[Vec3], r: Vec<f32>| around(p.iter().zip(r).flat_map(|(p, r)| [*p - Vec3::splat(r), *p + Vec3::splat(r)])); let mut b = g.mesh.as_ref().and_then(|m| around(m.positions.iter().copied()));
    if let Some(c) = &g.curves { let f = crate::curves::Fine::new(c); b = hull(b, if radius { let r = f.attr(&Col::F(c.radius())); thick(&f.positions, f32::get(&r).to_vec()) } else { around(f.positions.iter().copied()) }); }
    if let Some(p) = &g.points { b = hull(b, if radius { thick(&p.positions, match p.attributes.get("radius") { Some(Attribute { data: AttrData::Float(r), .. }) => r.clone(), _ => vec![0.01; p.verts_len()] }) } else { around(p.positions.iter().copied()) }); }
    for (_, v) in g.volumes.iter().flat_map(|v| v.iter()) { if let Some((lo, hi)) = v.active_box() { b = hull(b, corners(lo.as_vec3() - 0.5, hi.as_vec3() + 0.5, &v.matrix)); } }
    if let Some(i) = &g.inst { let mut each: Vec<Box3> = vec![]; for r in &i.refs { let mut x = None; for (g, m) in look(r)? { if let Some((lo, hi)) = bounds(&g, radius, look)? { x = hull(x, if m == Mat4::IDENTITY { Some((lo, hi)) } else { corners(lo, hi, &m) }); } } each.push(x); } for k in 0..i.len() { if let Some((lo, hi)) = each[i.of[k] as usize] { b = hull(b, corners(lo, hi, &i.mats[k])); } } } Ok(b)
}
fn corners(lo: Vec3, hi: Vec3, m: &Mat4) -> Box3 { around((0..8).map(|i| m.transform_point3(Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })))) }

/// What a copy is of, from the scene where it is an object or a collection.
pub fn look_in<'a>(host: &'a dyn Host) -> impl Fn(&Ref) -> Result<Vec<(Arc<Geo>, Mat4)>> + 'a {
    move |r| Ok(match r { Ref::Geo(g) => vec![(g.clone(), Mat4::IDENTITY)], Ref::Object(o) => vec![(Arc::new(host.geometry(*o)?), Mat4::IDENTITY)], Ref::Collection(c) => { let off = host.doc().collections.get(*c).map_or(Vec3::ZERO, |c| c.instance_offset); let mut v = vec![]; for o in members(host, *c) { v.push((Arc::new(host.geometry(o)?), Mat4::from_translation(-off) * host.matrix(o))); } v } })
}
fn shown(host: &dyn Host, o: Id<Object>) -> bool { host.doc().objects.get(o).is_some_and(|o| !o.props.bool(if host.render() { "hide_render" } else { "hide_viewport" })) }
/// Objects of a collection and of those in it, each once.
pub fn members(host: &dyn Host, c: Id<Collection>) -> Vec<Id<Object>> {
    let mut out = vec![]; let mut seen = std::collections::HashSet::new(); let mut left = vec![c]; let mut been = std::collections::HashSet::new();
    while let Some(c) = left.pop() { if !been.insert(c) { continue; } let Some(c) = host.doc().collections.get(c) else { continue }; if if host.render() { c.hide_render } else { c.hide_viewport } { continue; } for o in &c.objects { if shown(host, *o) && seen.insert(*o) { out.push(*o); } } left.extend(c.children.iter().rev()); } out
}

/// Copies of one thing (or of the copies in it) on points. `mats` and `take`: a place and the number of a point for each copy.
fn on_points(e: &Eval, sel: &Fld, g: &Geo, pick: &Fld, which: &Fld, rot: &Fld, scale: &Fld, out: &mut Inst) -> Result<()> {
    let ix = e.picked(sel)?; if ix.is_empty() { return Ok(()); } let r = e.many(&[rot, scale, which])?; let (rot, scale, which) = (Quat::get(&r[0]), Vec3::get(&r[1]), i32::get(&r[2])); let pos = e.get(&position())?; let pos = Vec3::get(&pos);
    use rayon::prelude::*; let place = |i: &u32| { let i = *i as usize; Mat4::from_scale_rotation_translation(at(scale, i), at(rot, i), at(pos, i)) }; let base = out.refs.len() as u32; let mut from = ix.clone();
    let pick = e.get(pick)?; let pick = bool::get(&pick); if if pick.len() == 1 { pick[0] } else { ix.par_iter().any(|i| pick[*i as usize]) } {
        // Some copies are of the whole, some of one of the copies in it.
        let whole = ix.iter().any(|i| !at(pick, *i as usize)); let i = g.inst.as_ref().filter(|i| !i.is_empty()); let first = base + whole as u32; if whole { out.refs.push(Ref::Geo(Arc::new(g.clone()))); } if let Some(i) = i { out.refs.extend(i.refs.iter().cloned()); } from.clear();
        for k in &ix { if !at(pick, *k as usize) { out.of.push(base); out.mats.push(place(k)); from.push(*k); } else if let Some(i) = i { let w = at(which, *k as usize).rem_euclid(i.len() as i32) as usize; out.of.push(first + i.of[w]); out.mats.push(place(k) * i.mats[w]); from.push(*k); } }
    }
    else { out.refs.push(match &g.inst { Some(i) if i.len() == 1 && i.mats[0] == Mat4::IDENTITY && g.mesh.is_none() && g.curves.is_none() && g.points.is_none() && g.volumes.is_none() => i.refs[i.of[0] as usize].clone(), _ => Ref::Geo(Arc::new(g.clone())) }); out.of.resize(out.of.len() + ix.len(), base); if out.mats.is_empty() { out.mats = ix.par_iter().with_min_len(4096).map(place).collect(); } else { out.mats.par_extend(ix.par_iter().with_min_len(4096).map(place)); } }
    let start = out.mats.len() - from.len(); let n = out.mats.len(); let attrs: Vec<(String, Attribute)> = match e.part { Part::Mesh(m) => { let from: Vec<u32> = std::mem::take(&mut from); let mut o = vec![]; let mut seen = std::collections::HashSet::new(); for (k, a) in &m.m.attributes { let base = is_matrix_part(k).unwrap_or(k); if k.starts_with('.') || base == "position" || !seen.insert(k.clone()) || m.m.vertex_groups.contains(k) { continue; } let data = if a.domain == Domain::Point { a.data.gather(&from) } else { data_of(e.adapt(&col_of(&a.data), dom_of(a.domain, false), Dom::Point).take(&from), kind_of(&a.data)) }; o.push((k.clone(), Attribute { domain: Domain::Point, data })); }
            for g in &m.m.vertex_groups { if let Some(c) = e.stored(g) { o.push((g.clone(), Attribute { domain: Domain::Point, data: data_of(c.take(&from), "") })); } } o }
        Part::Curves(c) => c.attributes.iter().filter(|(k, _)| !BUILT_IN.contains(&k.as_str())).map(|(k, a)| (k.clone(), Attribute { domain: Domain::Point, data: if a.domain == Domain::Point { a.data.gather(&from) } else { data_of(e.adapt(&col_of(&a.data), Dom::Curve, Dom::Point).take(&from), kind_of(&a.data)) } })).collect(), Part::Points(m) => m.attributes.iter().filter(|(k, _)| k.as_str() != "radius").map(|(k, a)| (k.clone(), Attribute { domain: Domain::Point, data: a.data.gather(&from) })).collect(), _ => vec![] };
    grow(&mut out.attributes, start, n, attrs); Ok(())
}
/// Curve attributes that only mean something on curves.
pub const BUILT_IN: [&str; 14] = ["radius", "tilt", "curve_type", "cyclic", "resolution", "normal_mode", "custom_normal", "handle_left", "handle_right", "handle_type_left", "handle_type_right", "nurbs_order", "nurbs_weight", "knots_mode"];
pub fn kind_of(d: &AttrData) -> &'static str { match d { AttrData::Float2(_) => "FLOAT2", AttrData::ByteColor(_) => "BYTE_COLOR", _ => "" } }
/// Puts attributes of elements `start..n` behind those there are; what either side lacks is zero.
pub fn grow(a: &mut Attrs, start: usize, n: usize, new: Vec<(String, Attribute)>) {
    if start == 0 { for (k, x) in new { a.insert(k, x); } return; }
    for (k, x) in new { let k2 = kind_of(&x.data); let c = col_of(&x.data); let mut all = match a.get(&k) { Some(o) => cast(&col_of(&o.data), c.ty()), None => Col::zeros(c.ty(), start) }; if all.len() == start { all.append(&c); } a.insert(k, Attribute { domain: x.domain, data: data_of(all, k2) }); }
    for (_, x) in a.iter_mut() { if x.data.len() < n { let mut c = col_of(&x.data); c.append(&Col::zeros(c.ty(), n - c.len())); let k = kind_of(&x.data); x.data = data_of(c, k); } }
}
fn turn(g: Arc<Geo>, f: impl Fn(&Eval, &mut [Mat4]) -> Result<()>) -> Result<Geo> { let mut g = Arc::unwrap_or_clone(g); if let Some(i) = &g.inst { let mut m = i.mats.clone(); on(&g, Comp::Inst, Dom::Instance, |e| f(e, &mut m))?; if let Some(i) = &mut g.inst { Arc::make_mut(i).mats = m; } } Ok(g) }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let host = n.r.host;
    match id {
        "GeometryNodeJoinGeometry" => { let l = n.vals("Geometry")?; let mut p = vec![]; for v in l { match v { Val::Geo(g) => p.push(g), Val::List(l) => for i in 0..l.len() { if let Val::Geo(g) = l.at(i) { p.push(g); } }, _ => {} } } let g = join(p.into_iter().map(|g| Piece { g, m: Mat4::IDENTITY, from: None }).collect(), &vec![])?; n.out_at(0, g)?; }
        "GeometryNodeGeometryToInstance" => { let g = n.geo("Geometry")?; n.out_at(0, Geo::of_inst(Inst::one(Ref::Geo(Arc::new(g)))))?; }
        "GeometryNodeSeparateComponents" => { let g = n.geo("Geometry")?; let b = |g: Geo| Geo { name: String::new(), bundle: None, ..g }; n.out("Mesh", b(Geo { mesh: g.mesh, ..Default::default() }))?; n.out("Curve", b(Geo { curves: g.curves, ..Default::default() }))?; n.out("Grease Pencil", Geo::default())?; n.out("Point Cloud", b(Geo { points: g.points, ..Default::default() }))?; n.out("Volume", b(Geo { volumes: g.volumes, ..Default::default() }))?; n.out("Instances", b(Geo { inst: g.inst, ..Default::default() }))?; }
        "GeometryNodeGetGeometryComponent" => {
            let mut g = n.geo("Geometry")?; let (t, rm) = (n.text("Type")?, n.bool("Remove")?); let mut c = Geo::default(); match &*t { "Mesh" => { c.mesh = g.mesh.clone(); if rm { g.mesh = None; } } "Curve" => { c.curves = g.curves.clone(); if rm { g.curves = None; } } "Point Cloud" => { c.points = g.points.clone(); if rm { g.points = None; } } "Volume" => { c.volumes = g.volumes.clone(); if rm { g.volumes = None; } } "Instances" => { c.inst = g.inst.clone(); if rm { g.inst = None; } } _ => {} } let has = !c.is_empty(); n.out("Geometry", g)?; n.out("Component", c)?; n.out("Exists", k(has))?;
        }
        "GeometryNodeBoundBox" => {
            let g = n.geo("Geometry")?; let r = n.bool("Use Radius")?; let look = look_in(host); let own = bounds(&Geo { inst: None, ..g.clone() }, r, &look)?; let (lo, hi) = own.unwrap_or_default(); n.out("Min", k(lo))?; n.out("Max", k(hi))?;
            let boxed = |b: Box3| b.map(|(lo, hi)| { let (mut m, uv) = super::prims::cube(hi - lo, [2, 2, 2]); m.uv_maps = vec!["uv_map".into()]; m.attributes.insert("uv_map".into(), Attribute { domain: Domain::Corner, data: AttrData::Float2(uv) }); crate::build::flat(&mut m); for p in &mut m.positions { *p += (lo + hi) * 0.5; } m }); let mut out = Geo { mesh: boxed(own).map(Arc::new), ..Default::default() }; if let Some(i) = &g.inst { let mut i = (**i).clone(); for x in &mut i.refs { let mut b = None; for (g, m) in look(x)? { if let Some((lo, hi)) = bounds(&g, r, &look)? { b = hull(b, corners(lo, hi, &m)); } } *x = Ref::Geo(Arc::new(Geo { mesh: boxed(b).map(Arc::new), ..Default::default() })); } out.inst = Some(Arc::new(i)); } n.out("Bounding Box", out)?;
        }
        "GeometryNodeTransform" => {
            let mut g = n.geo("Geometry")?; let m = if &*n.text("Mode")? == "Matrix" { n.one::<Mat4>("Transform")? } else { let r = n.one::<Quat>("Rotation")?; Mat4::from_scale_rotation_translation(n.vec("Scale")?, r, n.vec("Translation")?) }; transform(&mut g, &m); n.out_at(0, g)?;
        }
        "GeometryNodeInstanceOnPoints" => {
            let g = Arc::new(n.geo("Points")?); let i = n.geo("Instance")?; let (sel, pick, which, rot, scale) = (n.fld("Selection")?, n.fld("Pick Instance")?, n.fld("Instance Index")?, n.fld("Rotation")?, n.fld("Scale")?);
            let g = g.each_real(&mut |g| { let old = g.inst.clone(); let mut out = Inst::default(); for c in [Comp::Mesh, Comp::Points, Comp::Curves] { on(g, c, Dom::Point, |e| on_points(e, &sel, &i, &pick, &which, &rot, &scale, &mut out))?; } g.mesh = None; g.curves = None; g.points = None; g.inst = if out.is_empty() { old } else { match old.filter(|o| !o.is_empty()) { None => Some(Arc::new(out)), Some(o) => join(vec![Piece { g: Arc::new(Geo { inst: Some(o), ..Default::default() }), m: Mat4::IDENTITY, from: None }, Piece { g: Arc::new(Geo::of_inst(out)), m: Mat4::IDENTITY, from: None }], &vec![])?.inst } }; Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodeInstancesToPoints" => {
            let g = n.geo("Instances")?; let (sel, p, r) = (n.fld("Selection")?, n.fld("Position")?, n.fld("Radius")?); let o = on(&g, Comp::Inst, Dom::Instance, |e| { let ix = e.picked(&sel)?; let v = e.many(&[&p, &r])?; let mut m = crate::build::points(Vec3::get(&v[0].take(&ix)).to_vec(), f32::get(&v[1].take(&ix)).iter().map(|r| r.max(0.0)).collect()); if let Part::Inst(i, _) = e.part { for (k, a) in &i.attributes { if k != "radius" { m.attributes.insert(k.clone(), Attribute { domain: Domain::Point, data: a.data.gather(&ix) }); } } } Ok(m) })?; n.out_at(0, Geo { points: o.filter(|m| !m.positions.is_empty()).map(Arc::new), ..Default::default() })?;
        }
        "GeometryNodeRotateInstances" => { let g = Arc::new(n.geo("Instances")?); let (sel, r, p, l) = (n.fld("Selection")?, n.fld("Rotation")?, n.fld("Pivot Point")?, n.fld("Local Space")?); let g = turn(g, |e, m| { let v = e.many(&[&r, &p, &l])?; for i in e.picked(&sel)? { let i = i as usize; let (q, p, l) = (at(Quat::get(&v[0]), i), at(Vec3::get(&v[1]), i), at(bool::get(&v[2]), i)); m[i] = if l { let (s, r, t) = srt(&m[i]); let _ = s; let about = Mat4::from_translation(p) * Mat4::from_quat(q) * Mat4::from_translation(-p); let _ = (r, t); m[i] * about } else { Mat4::from_translation(p) * Mat4::from_quat(q) * Mat4::from_translation(-p) * m[i] }; } Ok(()) })?; n.out_at(0, g)?; }
        "GeometryNodeScaleInstances" => { let g = Arc::new(n.geo("Instances")?); let (sel, r, p, l) = (n.fld("Selection")?, n.fld("Scale")?, n.fld("Center")?, n.fld("Local Space")?); let g = turn(g, |e, m| { let v = e.many(&[&r, &p, &l])?; for i in e.picked(&sel)? { let i = i as usize; let (s, p, l) = (at(Vec3::get(&v[0]), i), at(Vec3::get(&v[1]), i), at(bool::get(&v[2]), i)); let about = Mat4::from_translation(p) * Mat4::from_scale(s) * Mat4::from_translation(-p); m[i] = if l { m[i] * about } else { about * m[i] }; } Ok(()) })?; n.out_at(0, g)?; }
        "GeometryNodeTranslateInstances" => { let g = Arc::new(n.geo("Instances")?); let (sel, t, l) = (n.fld("Selection")?, n.fld("Translation")?, n.fld("Local Space")?); let g = turn(g, |e, m| { let v = e.many(&[&t, &l])?; for i in e.picked(&sel)? { let i = i as usize; let t = at(Vec3::get(&v[0]), i); if at(bool::get(&v[1]), i) { m[i] *= Mat4::from_translation(t); } else { m[i].w_axis += t.extend(0.0); } } Ok(()) })?; n.out_at(0, g)?; }
        "GeometryNodeRealizeInstances" => {
            let g = n.geo("Geometry")?; let (sel, all, d) = (n.fld("Selection")?, n.fld("Realize All")?, n.fld("Depth")?); let look = look_in(host);
            let how = on(&g, Comp::Inst, Dom::Instance, |e| { let (s, a, mut d) = (e.bools(&sel)?, e.bools(&all)?, e.ints(&d)?); let keep: Vec<bool> = (0..e.n).map(|i| !s[i] || !a[i] && d[i] <= 0).collect(); for i in 0..e.n { if a[i] { d[i] = 0; } } Ok((keep, d)) })?; let g = match how { Some((keep, d)) => realize(g, &look, Some(&keep), Some(&d))?, None => g }; n.out_at(0, g)?;
        }
        "GeometryNodeObjectInfo" => {
            let o = n.object("Object")?; let as_inst = n.bool("As Instance")?; let own = host.own(); let rel = n.prop("transform_space") == "RELATIVE"; let Some(o) = o else { n.out("Transform", k(Mat4::IDENTITY))?; n.out("Location", k(Vec3::ZERO))?; n.out("Rotation", k(Quat::IDENTITY))?; n.out("Scale", k(Vec3::ZERO))?; n.out("Geometry", Geo::default())?; return Ok(true) };
            let m = if rel { own.map_or(Mat4::IDENTITY, |s| host.matrix(s).inverse()) * host.matrix(o) } else { host.matrix(o) }; let (s, r, t) = srt(&m); n.out("Transform", k(m))?; n.out("Location", k(t))?; n.out("Rotation", k(r))?; n.out("Scale", k(s))?;
            if n.node.outputs[n.want].identifier == "Geometry" { if Some(o) == own { n.note("Geometry cannot be retrieved from the modifier object".into()); n.out("Geometry", Geo::default())?; return Ok(true); } let g = if as_inst { let mut i = Inst::one(Ref::Object(o)); if rel { i.mats[0] = m; } Geo::of_inst(i) } else { let mut g = host.geometry(o)?; if rel { transform(&mut g, &m); } g }; n.out("Geometry", g)?; }
        }
        "GeometryNodeCollectionInfo" => {
            let c = match n.val("Collection")? { Val::Ref(DataRef::Collection(c)) => host.doc().collections.get(c).map(|x| (c, x)), _ => None }; let (sep, reset) = (n.bool("Separate Children")?, n.bool("Reset Children")?); let Some((c, x)) = c else { n.out_at(0, Geo::default())?; return Ok(true) }; let doc = host.doc();
            let inv = if n.prop("transform_space") == "RELATIVE" { host.own().map_or(Mat4::IDENTITY, |s| host.matrix(s).inverse()) } else { Mat4::IDENTITY }; let rel = n.prop("transform_space") == "RELATIVE"; let mut i = Inst::default(); let mut add = |r: Ref, m: Mat4| { i.of.push(i.refs.len() as u32); i.refs.push(r); i.mats.push(m); };
            if sep { let mut l: Vec<(&str, Ref, Mat4)> = vec![]; for o in &x.objects { if shown(host, *o) { l.push((doc.objects.get(*o).map_or("", |o| &o.name), Ref::Object(*o), host.matrix(*o))); } } for k in &x.children { if let Some(q) = doc.collections.get(*k) { l.push((&q.name, Ref::Collection(*k), Mat4::from_translation(q.instance_offset))); } } l.sort_by(|a, b| natural(a.0, b.0)); for (_, r, m) in l { add(r, if reset { Mat4::IDENTITY } else if rel { inv * m } else { Mat4::from_translation(-x.instance_offset) * m }); } }
            else { add(Ref::Collection(c), if rel { inv * Mat4::from_translation(x.instance_offset) } else { Mat4::IDENTITY }); } n.out_at(0, Geo::of_inst(i))?;
        }
        "GeometryNodeCollectionChildren" => {
            let c = match n.val("Collection")? { Val::Ref(DataRef::Collection(c)) => Some(c), _ => None }; let deep = n.bool("Recursive")?; let doc = host.doc(); let (mut cs, mut os) = (vec![], vec![]); let mut left: std::collections::VecDeque<_> = c.into_iter().collect(); let mut seen = std::collections::HashSet::new();
            while let Some(c) = left.pop_front() { let Some(x) = doc.collections.get(c) else { continue }; for o in &x.objects { if !os.contains(o) { os.push(*o); } } for k in &x.children { if seen.insert(*k) { cs.push(*k); if deep { left.push_back(*k); } } } } n.out("Collections", Val::List(Arc::new(List::Items(cs.into_iter().map(|c| Val::Ref(DataRef::Collection(c))).collect()))))?; n.out("Objects", Val::List(Arc::new(List::Items(os.into_iter().map(|c| Val::Ref(DataRef::Object(c))).collect()))))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
/// Names in the order of Blender's lists: runs of digits by their number, letters whatever their case.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (x, y): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect()); let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() { if x[i].is_ascii_digit() && y[j].is_ascii_digit() { let num = |v: &[char], i: &mut usize| { let s = *i; while *i < v.len() && v[*i].is_ascii_digit() { *i += 1; } v[s..*i].iter().collect::<String>().parse::<u64>().unwrap_or(u64::MAX) }; let o = num(&x, &mut i).cmp(&num(&y, &mut j)); if o.is_ne() { return o; } } else { let o = x[i].to_lowercase().cmp(y[j].to_lowercase()); if o.is_ne() { return o; } i += 1; j += 1; } } (x.len() - i).cmp(&(y.len() - j)).then_with(|| a.cmp(b))
}
