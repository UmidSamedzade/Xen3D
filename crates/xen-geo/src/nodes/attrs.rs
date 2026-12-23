//! Writing to geometry: attributes, positions, materials, curve settings; and what is counted or summed over it.
use crate::{field::*, geo::*, run::*, value::*};
use std::sync::Arc;
use xen_core::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comp { Mesh, Curves, Points, Inst }
pub const COMPS: [Comp; 4] = [Comp::Mesh, Comp::Curves, Comp::Points, Comp::Inst];
/// Runs `f` over a domain of one component; None where the component is missing or has no such domain.
pub fn on<R>(g: &Geo, c: Comp, dom: Dom, f: impl FnOnce(&Eval) -> Result<R>) -> Result<Option<R>> {
    match c {
        Comp::Mesh => { let (Some(m), Some(_)) = (&g.mesh, dom.mesh()) else { return Ok(None) }; let v = MeshV::new(m); let p = Part::Mesh(&v); f(&Eval::new(&p, dom)).map(Some) }
        Comp::Curves => { let (Some(m), Some(_)) = (&g.curves, dom.curve()) else { return Ok(None) }; let p = Part::Curves(m); f(&Eval::new(&p, dom)).map(Some) }
        Comp::Points => { let (Some(m), Dom::Point) = (&g.points, dom) else { return Ok(None) }; let p = Part::Points(m); f(&Eval::new(&p, dom)).map(Some) }
        Comp::Inst => { let (Some(m), Dom::Instance) = (&g.inst, dom) else { return Ok(None) }; let b = |r: usize| crate::nodes::inst::ref_bounds(&m.refs[r]); let p = Part::Inst(m, &b); f(&Eval::new(&p, dom)).map(Some) }
    }
}
pub fn attributes(g: &mut Geo, c: Comp) -> Option<&mut Attrs> { Some(match c { Comp::Mesh => &mut Arc::make_mut(g.mesh.as_mut()?).attributes, Comp::Curves => &mut Arc::make_mut(g.curves.as_mut()?).attributes, Comp::Points => &mut Arc::make_mut(g.points.as_mut()?).attributes, Comp::Inst => &mut Arc::make_mut(g.inst.as_mut()?).attributes }) }
/// The domain attributes of this component carry.
pub fn stored_domain(c: Comp, d: Dom) -> Domain { match (c, d) { (Comp::Mesh, d) => d.mesh().unwrap_or(Domain::Point), (Comp::Curves, Dom::Curve) => CURVE, _ => Domain::Point } }

/// Writes a field to an attribute of the selected elements; the others keep what they had, or `rest`.
pub fn write(g: &mut Geo, c: Comp, dom: Dom, name: &str, kind: &str, sel: &Fld, v: &Fld, rest: Option<Col>) -> Result<bool> {
    let r = on(g, c, dom, |e| { let new = e.full(v)?; if e.all(sel) { return Ok(new); } let pick = e.picked(sel)?; let mut old = match e.stored_raw(name) { Some((d, o)) if d == dom => cast(&o, new.ty()), _ => match &rest { Some(r) => r.clone().full(e.n), None => Col::zeros(new.ty(), e.n) } }; let from = new.take(&pick); old.scatter(&pick, &from); Ok(old) })?;
    let Some(col) = r else { return Ok(false) };
    match (c, name) {
        (Comp::Mesh | Comp::Points, "position") => if let (Col::V(v), Some(m)) = (&col, if c == Comp::Mesh { &mut g.mesh } else { &mut g.points }) { Arc::make_mut(m).positions = v.clone(); return Ok(true); },
        (Comp::Curves, "position") => if let (Col::V(v), Some(m)) = (&col, &mut g.curves) { Arc::make_mut(m).positions = v.clone(); return Ok(true); },
        (Comp::Inst, "position") => if let (Col::V(v), Some(m)) = (&col, &mut g.inst) { for (m, v) in Arc::make_mut(m).mats.iter_mut().zip(v) { m.w_axis = v.extend(1.0); } return Ok(true); },
        (Comp::Inst, "instance_transform") => if let (Col::M(v), Some(m)) = (&col, &mut g.inst) { Arc::make_mut(m).mats = v.clone(); return Ok(true); },
        (Comp::Mesh, _) => if let Some(m) = &mut g.mesh {
            let m = Arc::make_mut(m); let d = stored_domain(c, dom);
            if let (Some(k), Domain::Point, Col::F(v)) = (m.vertex_groups.iter().position(|x| x == name), d, &col) { m.weights.resize(m.positions.len(), Default::default()); for (w, x) in m.weights.iter_mut().zip(v) { match w.iter_mut().find(|w| w.0 == k as u16) { Some(w) => w.1 = *x, None => if *x > 0.0 { w.push((k as u16, *x)); } } } return Ok(true); }
            if d == Domain::Corner && kind == "FLOAT2" && !is_anonymous(name) && !m.uv_maps.iter().any(|u| u == name) { m.uv_maps.push(name.into()); } else if (d != Domain::Corner || kind != "FLOAT2") && let Some(k) = m.uv_maps.iter().position(|u| u == name) { m.uv_maps.remove(k); m.active_uv = m.active_uv.min(m.uv_maps.len().saturating_sub(1)); m.active_render_uv = m.active_render_uv.min(m.uv_maps.len().saturating_sub(1)); }
        },
        _ => {}
    }
    if let Some(a) = attributes(g, c) { put_attr(a, name, stored_domain(c, dom), col, kind); } Ok(true)
}

pub fn matches(pattern: &str, name: &str) -> bool { match pattern.split_once('*') { None => pattern == name, Some((a, b)) => name.len() >= a.len() + b.len() && name.starts_with(a) && name.ends_with(b) } }
/// Attributes that a geometry cannot be without.
pub fn fixed(c: Comp, name: &str) -> bool { name == "position" || c == Comp::Inst && name == "instance_transform" || c == Comp::Curves && matches!(name, "curve_type") }
pub fn drop_from(g: &mut Geo, c: Comp, f: &dyn Fn(&str) -> bool) {
    let has = |a: &Attrs| a.keys().any(|k| !is_anonymous(k) && f(is_matrix_part(k).unwrap_or(k))); let any = match c { Comp::Mesh => g.mesh.as_ref().is_some_and(|m| has(&m.attributes) || m.vertex_groups.iter().any(|v| f(v))), Comp::Curves => g.curves.as_ref().is_some_and(|m| has(&m.attributes)), Comp::Points => g.points.as_ref().is_some_and(|m| has(&m.attributes)), Comp::Inst => g.inst.as_ref().is_some_and(|m| has(&m.attributes)) }; if !any { return; }
    if let Some(a) = attributes(g, c) { a.retain(|k, _| is_anonymous(k) || fixed(c, k) || !f(is_matrix_part(k).unwrap_or(k))); }
    if c == Comp::Mesh && let Some(m) = &mut g.mesh { let m = Arc::make_mut(m); m.uv_maps.retain(|u| m.attributes.contains_key(u)); m.active_uv = m.active_uv.min(m.uv_maps.len().saturating_sub(1)); m.active_render_uv = m.active_render_uv.min(m.uv_maps.len().saturating_sub(1)); while let Some(k) = m.vertex_groups.iter().position(|v| f(v)) { m.vertex_groups.remove(k); for w in &mut m.weights { w.retain(|w| w.0 != k as u16); for w in w.iter_mut() { if w.0 > k as u16 { w.0 -= 1; } } } } }
}

fn statistic(n: &mut N) -> Result<()> {
    let g = n.geo("Geometry")?; let (sel, v, dom) = (n.fld("Selection")?, n.fld("Attribute")?, n.dom()?); let mut all: Option<Col> = None;
    for c in COMPS { if let Some(x) = on(&g, c, dom, |e| { let x = e.full(&v)?; Ok(if e.all(&sel) { x } else { x.take(&e.picked(&sel)?) }) })? { match &mut all { Some(a) => a.append(&x), None => all = Some(x) } } }
    fn stats(v: &mut [f32]) -> [f32; 8] { if v.is_empty() { return [0.0; 8]; } let s: f32 = v.iter().sum(); let n = v.len(); let mean = s / n as f32; v.sort_by(f32::total_cmp); let med = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) * 0.5 }; let var = if n <= 1 { 0.0 } else { v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / n as f32 }; [mean, med, s, v[0], v[n - 1], v[n - 1] - v[0], var.sqrt(), var] }
    match all { Some(Col::V(v)) => { let r: [[f32; 8]; 3] = std::array::from_fn(|a| stats(&mut v.iter().map(|x| x[a]).collect::<Vec<_>>())); for i in 0..8 { n.out_at(i, k(Vec3::new(r[0][i], r[1][i], r[2][i])))?; } } c => { let mut x = match c { Some(Col::F(v)) => v, _ => vec![] }; let r = stats(&mut x); let vector = n.node.outputs[0].kind == "VECTOR"; for (i, r) in r.into_iter().enumerate() { n.out_at(i, if vector { k(Vec3::splat(r)) } else { k(r) })?; } } } Ok(())
}
/// A setter that writes one attribute: input, name, domain, component.
fn setter(id: &str) -> Option<(&'static str, &'static str, Dom, &'static [Comp])> { use Comp::*; Some(match id {
    "GeometryNodeSetCurveRadius" => ("Radius", "radius", Dom::Point, &[Curves]), "GeometryNodeSetPointRadius" => ("Radius", "radius", Dom::Point, &[Points]), "GeometryNodeSetCurveTilt" => ("Tilt", "tilt", Dom::Point, &[Curves]), "GeometryNodeSetSplineCyclic" => ("Cyclic", "cyclic", Dom::Curve, &[Curves]), "GeometryNodeSetSplineResolution" => ("Resolution", "resolution", Dom::Curve, &[Curves]),
    "GeometryNodeSetMaterialIndex" => ("Material Index", "material_index", Dom::Face, &[Mesh]), "GeometryNodeSetNURBSOrder" => ("Order", "nurbs_order", Dom::Curve, &[Curves]), "GeometryNodeSetNURBSWeight" => ("Weight", "nurbs_weight", Dom::Point, &[Curves]), "GeometryNodeSetID" => ("ID", "id", Dom::Point, &[Mesh, Curves, Points, Inst]), _ => return None }) }

fn top(g: Arc<Geo>, f: &mut dyn FnMut(&mut Geo) -> Result<()>) -> Result<Arc<Geo>> { let mut g = Arc::unwrap_or_clone(g); f(&mut g)?; Ok(Arc::new(g)) }
pub fn run(n: &mut N, id: &str) -> Result<bool> {
    if let Some((input, name, dom, comps)) = setter(id) {
        let g = Arc::new(n.geo(&n.node.inputs[0].identifier.clone())?); let (mut sel, v) = (n.fld("Selection")?, n.fld(input)?); if name.starts_with("nurbs_") { sel = map2(sel, attr("curve_type", Ty::I), |s: bool, t: i32| s && t == 3); }
        let v = match input { "Resolution" => map1(v, |r: i32| r.max(1)), "Order" => map1(v, |r: i32| r.clamp(2, 127)), "Material Index" => map1(v, |r: i32| r.max(0)), _ => v };
        let g = (if input == "ID" { top } else { Geo::each_real })(g, &mut |g| { for c in comps { let nurbs = name.starts_with("nurbs_"); if nurbs && !g.curves.as_ref().is_some_and(|c| c.types().contains(&3)) { continue; } let d = match (c, dom) { (Comp::Curves, Dom::Face) => Dom::Curve, (Comp::Inst, _) => Dom::Instance, (_, d) => d }; let rest = match name { "radius" => Some(Col::F(vec![0.01])), "resolution" => Some(Col::I(vec![12])), "nurbs_order" => Some(Col::I(vec![4])), "nurbs_weight" => Some(Col::F(vec![1.0])), _ => None }; write(g, *c, d, name, "", &sel, &v, rest)?; } Ok(()) })?;
        n.out_at(0, Val::Geo(g))?; return Ok(true);
    }
    let geo: Val = match id {
        "GeometryNodeSetPosition" => {
            let g = Arc::new(n.geo("Geometry")?); let moved = n.linked("Position"); let (sel, p, o) = (n.fld("Selection")?, n.fld("Position")?, n.fld("Offset")?); let still = matches!(&o.op, Op::Const(Col::V(v)) if v[0] == Vec3::ZERO); let to = if still { p } else if moved { map2(p, o, |a: Vec3, b: Vec3| a + b) } else { map2(position(), o, |a: Vec3, b: Vec3| a + b) };
            // Copies are moved, not what is in them.
            let mut g = Arc::unwrap_or_clone(g); { let g = &mut g;
                // Handles go with their points.
                let before = match &g.curves { Some(c) if c.types().contains(&2) => Some(c.positions.clone()), _ => None };
                for (c, d) in [(Comp::Mesh, Dom::Point), (Comp::Points, Dom::Point), (Comp::Curves, Dom::Point), (Comp::Inst, Dom::Instance)] { write(g, c, d, "position", "", &sel, &to, None)?; }
                if let (Some(b), Some(c)) = (before, &mut g.curves) { let c = Arc::make_mut(c); let d: Vec<Vec3> = c.positions.iter().zip(&b).map(|(a, b)| *a - *b).collect(); for k in ["handle_left", "handle_right"] { if let Some(Attribute { data: AttrData::Float3(h), .. }) = c.attributes.get_mut(k) { for (h, d) in h.iter_mut().zip(&d) { *h += *d; } } } crate::curves::auto_handles(c); } } Val::from(g)
        }
        "GeometryNodeStoreNamedAttribute" => {
            let g = Arc::new(n.geo("Geometry")?); let name = n.text("Name")?; let (sel, v, dom, kind) = (n.fld("Selection")?, n.fld("Value")?, n.dom()?, n.prop("data_type")); if name.is_empty() { return n.out_at(0, Val::Geo(g)).map(|_| true); }
            if &*name == "position" && (v.ty != Ty::V || !matches!(dom, Dom::Point | Dom::Instance)) { n.note("the attribute 'position' holds vectors on points only".into()); return n.out_at(0, Val::Geo(g)).map(|_| true); }
            let mut hit = false; let r = g.each_real(&mut |g| { for c in COMPS { hit |= write(g, c, dom, &name, kind, &sel, &v, None)?; } Ok(()) })?; if !hit { n.note(format!("no geometry with the domain {} to store '{name}' on", n.prop("domain"))); } Val::Geo(r)
        }
        "GeometryNodeCaptureAttribute" => {
            let g = Arc::new(n.geo("Geometry")?); let sel = n.fld("Selection")?; let dom = n.dom()?; let mut l = vec![];
            for (i, s) in n.node.inputs.iter().enumerate() { if i > 0 && s.kind != "CUSTOM" && s.identifier != "Selection" { let o = s.identifier.replace("Value", "Attribute"); let Some(o) = n.node.outputs.iter().position(|x| x.identifier == o || x.identifier == s.identifier) else { continue }; if !n.plan().uses.contains_key(&(n.i as u32, o as u32)) { continue; } let v = n.fld_at(i)?; let name = anonymous(); let ty = v.ty; n.out_at(o, attr(&name, ty))?; l.push((name, v)); } }
            if n.used("Selection") { let name = anonymous(); n.out("Selection", attr(&name, Ty::B))?; l.push((name, sel.clone())); }
            Val::Geo(g.each_real(&mut |g| { for c in COMPS {
                let cols = on(g, c, dom, |e| { let v: Vec<&Fld> = l.iter().map(|x| &x.1).collect(); let mut c: Vec<Col> = e.many(&v)?.into_iter().map(|c| Arc::unwrap_or_clone(c).full(e.n)).collect(); if !e.all(&sel) { let p = e.picked(&sel)?; for c in &mut c { let mut z = Col::zeros(c.ty(), e.n); let from = c.take(&p); z.scatter(&p, &from); *c = z; } } Ok(c) })?;
                if let (Some(cols), Some(a)) = (cols, attributes(g, c)) { for ((name, _), v) in l.iter().zip(cols) { put_attr(a, name, stored_domain(c, dom), v, ""); } } } Ok(()) })?)
        }
        "GeometryNodeRemoveAttribute" => { let g = Arc::new(n.geo("Geometry")?); let (p, w) = (n.text("Name")?, &*n.text("Pattern Mode")? == "Wildcard"); Val::Geo(g.each_real(&mut |g| { for c in COMPS { drop_from(g, c, &|k| if w { matches(&p, k) } else { *k == *p }); } Ok(()) })?) }
        "GeometryNodeRenameAttribute" => {
            let g = Arc::new(n.geo("Geometry")?); let (old, new, over, prefix) = (n.text("Old")?, n.text("New")?, n.bool("Overwrite")?, &*n.text("Mode")? == "Prefix");
            Val::Geo(g.each_real(&mut |g| { for c in COMPS { let Some(a) = attributes(g, c) else { continue }; let names: Vec<String> = a.keys().filter(|k| !is_anonymous(k)).map(|k| is_matrix_part(k).unwrap_or(k).to_string()).collect::<indexmap::IndexSet<_>>().into_iter().filter(|k| if prefix { k.starts_with(&*old) && !old.is_empty() } else { **k == *old }).filter(|k| !fixed(c, k)).collect(); let mut moved = vec![];
                for k in names { let to = if prefix { format!("{new}{}", &k[old.len()..]) } else { new.to_string() }; if to.is_empty() || to == k || a.contains_key(&to) && !over { continue; } drop_attr(a, &to); if let Some(i) = a.get_index_of(&k) { let v = a[i].clone(); a.shift_remove_index(i); a.shift_insert(i.min(a.len()), to.clone(), v); } else { for i in 0..4 { if let Some(v) = a.shift_remove(&matrix_part(&k, i)) { a.insert(matrix_part(&to, i), v); } } } moved.push((k, to)); }
                if c == Comp::Mesh && let Some(m) = &mut g.mesh { let m = Arc::make_mut(m); for (k, to) in moved { m.uv_maps.retain(|u| *u != to); for u in &mut m.uv_maps { if *u == k { u.clone_from(&to); } } } } } Ok(()) })?)
        }
        "GeometryNodeAttributeStatistic" => { statistic(n)?; return Ok(true); }
        "GeometryNodeAttributeDomainSize" => {
            let g = n.geo("Geometry")?; let mut o = |k: &str, v: usize| n.out(k, crate::field::k(v as i32)); for k in ["Point Count", "Edge Count", "Face Count", "Face Corner Count", "Spline Count", "Instance Count", "Layer Count"] { o(k, 0)?; }
            match n.prop("component") { "MESH" => if let Some(m) = &g.mesh { for (k, v) in [("Point Count", m.verts_len()), ("Edge Count", m.edges_len()), ("Face Count", m.faces_len()), ("Face Corner Count", m.corners_len())] { n.out(k, crate::field::k(v as i32))?; } }, "POINTCLOUD" => n.out("Point Count", crate::field::k(g.points.as_ref().map_or(0, |p| p.verts_len()) as i32))?, "CURVE" => if let Some(c) = &g.curves { n.out("Point Count", crate::field::k(c.positions.len() as i32))?; n.out("Spline Count", crate::field::k(c.len() as i32))?; }, "INSTANCES" => n.out("Instance Count", crate::field::k(g.inst.as_ref().map_or(0, |i| i.len()) as i32))?, _ => {} } return Ok(true);
        }
        "GeometryNodeSetMaterial" => {
            let g = Arc::new(n.geo("Geometry")?); let (sel, mat) = (n.fld("Selection")?, n.material("Material")?);
            Val::Geo(g.each_real(&mut |g| {
                for (c, d) in [(Comp::Mesh, Dom::Face), (Comp::Curves, Dom::Curve)] { let Some((ix, len)) = on(g, c, d, |e| Ok((e.picked(&sel)?, e.n)))? else { continue }; let full = ix.len() == len; if ix.is_empty() { continue; }
                    let mats = match c { Comp::Mesh => g.mesh.as_mut().map(|m| &mut Arc::make_mut(m).materials), _ => g.curves.as_mut().map(|m| &mut Arc::make_mut(m).materials) }; let Some(mats) = mats else { continue };
                    let slot = if full { *mats = vec![mat]; 0 } else { if mats.is_empty() { mats.push(None); } match mats.iter().position(|m| *m == mat) { Some(i) => i, None => { mats.push(mat); mats.len() - 1 } } };
                    if full { if let Some(a) = attributes(g, c) { a.shift_remove("material_index"); } } else { write(g, c, d, "material_index", "", &sel, &k(slot as i32), None)?; } }
                if let Some(p) = &mut g.points { let hit = { let q = Part::Points(p); let e = Eval::new(&q, Dom::Point); !e.picked(&sel)?.is_empty() }; if hit { Arc::make_mut(p).materials = vec![mat]; } } Ok(())
            })?)
        }
        "GeometryNodeReplaceMaterial" => { let g = Arc::new(n.geo("Geometry")?); let (a, b) = (n.material("Old")?, n.material("New")?); let f = |v: &mut Vec<Option<Id<Material>>>| for m in v { if *m == a { *m = b; } }; Val::Geo(g.each_real(&mut |g| { if let Some(m) = &mut g.mesh { f(&mut Arc::make_mut(m).materials); } if let Some(m) = &mut g.points { f(&mut Arc::make_mut(m).materials); } if let Some(m) = &mut g.curves { f(&mut Arc::make_mut(m).materials); } Ok(()) })?) }
        "GeometryNodeSetShadeSmooth" => { let g = Arc::new(n.geo("Geometry")?); let (sel, v) = (n.fld("Selection")?, n.fld("Shade Smooth")?); let edge = n.prop("domain") == "EDGE"; let v = map1(v, |s: bool| !s); Val::Geo(g.each_real(&mut |g| write(g, Comp::Mesh, if edge { Dom::Edge } else { Dom::Face }, if edge { "sharp_edge" } else { "sharp_face" }, "", &sel, &v, None).map(|_| ()))?) }
        "GeometryNodeSetMeshNormal" => {
            let g = Arc::new(n.geo("Mesh")?); let mode = n.prop("mode"); let dom = n.dom()?;
            if mode == "SHARPNESS" { let (rm, e, f) = (n.bool("Remove Custom")?, n.fld("Edge Sharpness")?, n.fld("Face Sharpness")?); Val::Geo(g.each_real(&mut |g| { if rm { drop_from(g, Comp::Mesh, &|k| k == "custom_normal"); } let all = k(true); write(g, Comp::Mesh, Dom::Edge, "sharp_edge", "", &all, &e, None)?; write(g, Comp::Mesh, Dom::Face, "sharp_face", "", &all, &f, None)?; Ok(()) })?) }
            else if mode == "FREE" { let v = n.fld("Custom Normal")?; Val::Geo(g.each_real(&mut |g| { let Some(c) = on(g, Comp::Mesh, dom, |e| { let v = Col::V(e.vecs(&v)?.iter().map(|v| v.normalize_or_zero()).collect()); Ok(e.adapt(&v, dom, Dom::Corner)) })? else { return Ok(()) }; if let Some(a) = attributes(g, Comp::Mesh) { put_attr(a, "custom_normal", Domain::Corner, c, ""); } Ok(()) })?) }
            else { return n.unsupported("custom normals given in tangent space"); }
        }
        "GeometryNodeSetGeometryName" => { let mut g = n.geo("Geometry")?; g.name = n.text("Name")?.to_string(); g.into() }
        "GeometryNodeSetGeometryBundle" => { let mut g = n.geo("Geometry")?; if let Val::Bundle(b) = n.val("Bundle")? { let mut o = g.bundle.map(Arc::unwrap_or_clone).unwrap_or_default(); for (k, v) in b.iter() { o.insert(k.clone(), v.clone()); } g.bundle = (!o.is_empty()).then(|| Arc::new(o)); } g.into() }
        "GeometryNodeGetGeometryBundle" => { let mut g = n.geo("Geometry")?; let b = g.bundle.clone().unwrap_or_default(); if n.bool("Remove")? { g.bundle = None; } n.out("Bundle", Val::Bundle(b))?; g.into() }
        "GeometryNodeGetAttributeNames" => {
            let g = n.geo("Geometry")?; let (ft, ty, fd, dm) = (n.bool("Filter Data Type")?, n.text("Data Type")?, n.bool("Filter Domain")?, n.text("Domain")?); let want = if fd { Some(Dom::parse(&dm)?) } else { None }; let mut names: indexmap::IndexSet<String> = Default::default(); let kd = |d: &AttrData| match d { AttrData::Bool(_) => "Boolean", AttrData::Int(_) => "Integer", AttrData::Float(_) => "Float", AttrData::Float2(_) => "2D Vector", AttrData::Float3(_) => "Vector", AttrData::Color(_) => "Color", AttrData::ByteColor(_) => "Byte Color", AttrData::Quat(_) => "Quaternion", AttrData::Str(_) => "String" };
            for (a, curves, inst) in [(g.mesh.as_ref().map(|m| &m.attributes), false, false), (g.points.as_ref().map(|m| &m.attributes), false, false), (g.curves.as_ref().map(|m| &m.attributes), true, false), (g.inst.as_ref().map(|m| &m.attributes), false, true)] { let Some(a) = a else { continue }; let mut add = |k: &str, t: &str, d: Dom| if (!ft || *t == *ty) && want.is_none_or(|w| w == d) { names.insert(k.to_string()); }; if !inst { add("position", "Vector", Dom::Point); } else { add("instance_transform", "4x4 Matrix", Dom::Instance); } for (k, x) in a { let d = if inst { Dom::Instance } else { dom_of(x.domain, curves) }; if let Some(b) = is_matrix_part(k) { if !is_anonymous(b) { add(b, "4x4 Matrix", d); } } else if !is_anonymous(k) { add(k, kd(&x.data), d); } } }
            names.sort(); Val::List(Arc::new(List::Col(Col::S(names.iter().map(|s| s.as_str().into()).collect()))))
        }
        "GeometryNodeToolSetSelection" => { let g = Arc::new(n.geo("Geometry")?); let sel = n.fld("Selection")?; let dom = n.dom()?; Val::Geo(g.each_real(&mut |g| { let all = k(true); for c in [Comp::Mesh, Comp::Curves, Comp::Points] { if c == Comp::Mesh { let Some(m) = on(g, c, dom, |e| { let b = Col::B(e.bools(&sel)?); let v = |d: Dom| e.adapt(&b, dom, d); Ok([v(Dom::Point), v(Dom::Edge), v(Dom::Face)]) })? else { continue }; if let Some(a) = attributes(g, c) { for ((k, d), v) in [(".select_vert", Domain::Point), (".select_edge", Domain::Edge), (".select_poly", Domain::Face)].into_iter().zip(m) { put_attr(a, k, d, v, ""); } } } else { write(g, c, dom, ".selection", "", &all, &sel, None)?; } } Ok(()) })?) }
        "GeometryNodeToolSetFaceSet" => { let g = Arc::new(n.geo("Mesh")?); let (sel, v) = (n.fld("Selection")?, n.fld("Face Set")?); Val::Geo(g.each_real(&mut |g| write(g, Comp::Mesh, Dom::Face, ".sculpt_face_set", "", &sel, &v, None).map(|_| ()))?) }
        _ => return Ok(false),
    };
    n.out_at(0, geo)?; Ok(true)
}
