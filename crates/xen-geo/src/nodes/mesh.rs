//! Elements taken away, parted, copied, sorted and merged; vertices, points and faces turned into one another.
use super::{attrs::{on, Comp, COMPS}, inst::{kind_of, BUILT_IN}};
use crate::{build, field::*, geo::*, run::*, value::*};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::*;
use xen_modify::util::keep;

fn numbers(b: &[bool], v: bool) -> Vec<u32> { b.iter().enumerate().filter(|x| *x.1 == v).map(|x| x.0 as u32).collect() }
fn par<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> { (0..n).into_par_iter().with_min_len(4096).map(f).collect() }
/// Points alone: vertices of a point cloud and their attributes.
pub fn take_points(m: &Mesh, ix: &[u32]) -> Mesh { Mesh { positions: gather(&m.positions, ix), attributes: m.attributes.iter().map(|(k, a)| (k.clone(), Attribute { domain: a.domain, data: a.data.gather(ix) })).collect(), materials: m.materials.clone(), ..Default::default() } }

/// What stays of a mesh when elements of one domain stay.
fn mesh_part(m: &Arc<Mesh>, d: Dom, s: &[bool], mode: &str) -> Arc<Mesh> {
    if s.iter().all(|x| *x) { return m.clone(); } let (nv, ne, nf) = (m.verts_len(), m.edges_len(), m.faces_len());
    let faces_of = |v: Option<&[bool]>, e: Option<&[bool]>| par(nf, |f| m.face(f).all(|c| v.is_none_or(|v| v[m.corner_vert[c] as usize]) && e.is_none_or(|e| e[m.corner_edge[c] as usize]))); let edges_of = |v: &[bool]| par(ne, |i| m.edges[i].iter().all(|x| v[*x as usize]));
    let all = |n: usize| vec![true; n]; let none = |n: usize| vec![false; n];
    let (v, e, f) = match (d, mode) {
        (Dom::Point, "ALL") => (s.to_vec(), edges_of(s), faces_of(Some(s), None)), (Dom::Edge, "ALL") => (none(nv), s.to_vec(), faces_of(None, Some(s))), (_, "ALL") => (none(nv), none(ne), s.to_vec()),
        (Dom::Point, "EDGE_FACE") => (all(nv), edges_of(s), faces_of(Some(s), None)), (Dom::Edge, "EDGE_FACE") => (all(nv), s.to_vec(), faces_of(None, Some(s))), (_, "EDGE_FACE") => (all(nv), none(ne), s.to_vec()),
        (Dom::Point, _) => (all(nv), all(ne), faces_of(Some(s), None)), (Dom::Edge, _) => (all(nv), all(ne), faces_of(None, Some(s))), _ => (all(nv), all(ne), s.to_vec()),
    }; Arc::new(keep(m, &v, &e, &f))
}
/// The points of curves that stay; curves without points go.
pub fn curve_points(c: &Curves, s: &[bool]) -> Curves { let mut o = vec![0u32]; let mut cs = vec![]; let mut n = 0; for i in 0..c.len() { let k = c.span(i).filter(|p| s[*p]).count() as u32; if k > 0 { n += k; o.push(n); cs.push(i as u32); } } c.take(&numbers(s, true), &cs, o) }
/// Keeps the elements for which the field is `want`.
fn filter(g: &Geo, d: Dom, sel: &Fld, want: bool, mode: &str) -> Result<Geo> {
    let mut o = g.clone(); let yes = |e: &Eval| -> Result<Vec<bool>> { let mut b = e.bools(sel)?; if !want { for x in &mut b { *x = !*x; } } Ok(b) };
    if let Some(b) = on(g, Comp::Mesh, d, yes)? { if d != Dom::Corner && let Some(m) = &g.mesh { let r = mesh_part(m, d, &b, mode); o.mesh = (r.verts_len() > 0).then_some(r); } }
    if let Some(b) = on(g, Comp::Curves, d, yes)? { if let Some(c) = &g.curves { let r = if d == Dom::Point { curve_points(c, &b) } else { c.take_curves(&numbers(&b, true)) }; o.curves = (!r.is_empty()).then(|| Arc::new(r)); } }
    if let Some(b) = on(g, Comp::Points, d, yes)? { if let Some(c) = &g.points { let r = take_points(c, &numbers(&b, true)); o.points = (r.verts_len() > 0).then(|| Arc::new(r)); } }
    if let Some(b) = on(g, Comp::Inst, d, yes)? { if let Some(c) = &g.inst { let r = c.take(&numbers(&b, true)); o.inst = (!r.is_empty()).then(|| Arc::new(r)); } } Ok(o)
}

/// The number of times each selected element is there, as `start` of its copies.
fn runs(e: &Eval, sel: &Fld, amount: &Fld) -> Result<(Vec<u32>, Vec<u32>, Vec<i32>)> {
    let ix = e.picked(sel)?; let a = e.ints(amount)?; let total: usize = ix.iter().map(|i| a[*i as usize].max(0) as usize).sum(); if total > 1 << 30 { return Err(XenError::invalid("more than a billion copies")); }
    let (mut from, mut copy) = (Vec::with_capacity(total), Vec::with_capacity(total)); for i in &ix { for k in 0..a[*i as usize].max(0) { from.push(*i); copy.push(k); } } Ok((ix, from, copy))
}
/// New ids for copies, so that they differ from one another.
fn copy_ids(a: &mut Attrs, d: Domain, copy: &[i32]) { if let Some(Attribute { domain, data: AttrData::Int(v) }) = a.get_mut("id") && *domain == d { for (x, k) in v.iter_mut().zip(copy) { if *k > 0 { *x = crate::join::hash2(*x, *k); } } } }
fn duplicate(n: &mut N) -> Result<()> {
    let g = Arc::new(n.geo("Geometry")?); let (sel, amount) = (n.fld("Selection")?, n.fld("Amount")?); let d = n.dom()?; let name = n.used("Duplicate Index").then(anonymous); let mark = |a: &mut Attrs, d: Domain, c: Vec<i32>| if let Some(k) = &name { a.insert(k.clone(), Attribute { domain: d, data: AttrData::Int(c) }); };
    let g = if d == Dom::Instance { let mut g = Arc::unwrap_or_clone(g); g.mesh = None; g.curves = None; g.points = None; g.volumes = None; if let Some(i) = &g.inst { let r = on(&g, Comp::Inst, d, |e| runs(e, &sel, &amount))?; if let Some((_, from, copy)) = r { let mut i = i.take(&from); copy_ids(&mut i.attributes, Domain::Point, &copy); mark(&mut i.attributes, Domain::Point, copy); g.inst = Some(Arc::new(i)); } } Arc::new(g) } else { g.each_real(&mut |g| {
        let mut o = Geo { name: g.name.clone(), inst: g.inst.clone(), ..Default::default() };
        match d {
            Dom::Point => { let mut parts = vec![]; for c in [Comp::Mesh, Comp::Points, Comp::Curves] { let Some((_, from, copy)) = on(g, c, d, |e| runs(e, &sel, &amount))? else { continue };
                let mut m = match c { Comp::Mesh => match &g.mesh { Some(m) => { let v = MeshV::new(m); let mut p = point_attributes(&Part::Mesh(&v), &from); p.retain(|k, _| m.attributes.get(k).is_none_or(|a| a.domain == Domain::Point)); Mesh { positions: gather(&m.positions, &from), attributes: p, ..Default::default() } } None => continue }, Comp::Points => match &g.points { Some(m) => take_points(m, &from), None => continue }, _ => match &g.curves { Some(m) => { let own: Vec<u32> = (0..m.len()).flat_map(|k| std::iter::repeat_n(k as u32, m.span(k).len())).collect(); let of: Vec<u32> = from.iter().map(|p| own[*p as usize]).collect(); let mut c = Curves { offsets: (0..=from.len() as u32).collect(), positions: gather(&m.positions, &from), attributes: m.attributes.iter().map(|(k, a)| (k.clone(), Attribute { domain: a.domain, data: a.data.gather(if a.domain == CURVE { &of } else { &from }) })).collect(), materials: m.materials.clone() }; copy_ids(&mut c.attributes, Domain::Point, &copy); mark(&mut c.attributes, Domain::Point, copy); if !from.is_empty() { o.curves = Some(Arc::new(c)); } continue } None => continue } };
                copy_ids(&mut m.attributes, Domain::Point, &copy); mark(&mut m.attributes, Domain::Point, copy); if from.is_empty() { continue; } if c == Comp::Mesh { o.mesh = Some(Arc::new(m)); } else { parts.push(Geo::of_points(m)); } }
                o.points = crate::join::join(parts.into_iter().map(|g| crate::join::Piece { g: Arc::new(g), m: Mat4::IDENTITY, from: None }).collect(), &vec![])?.points; }
            Dom::Edge => if let (Some(m), Some((_, from, copy))) = (&g.mesh, on(g, Comp::Mesh, d, |e| runs(e, &sel, &amount))?) {
                let vs: Vec<u32> = from.iter().flat_map(|e| m.edges[*e as usize]).collect(); let mut r = Mesh { name: m.name.clone(), positions: gather(&m.positions, &vs), edges: (0..from.len() as u32).map(|i| [2 * i, 2 * i + 1]).collect(), ..Default::default() };
                for (k, a) in &m.attributes { let data = match a.domain { Domain::Point => a.data.gather(&vs), Domain::Edge => a.data.gather(&from), _ => continue }; r.attributes.insert(k.clone(), Attribute { domain: a.domain, data }); } groups_of(m, &mut r, &vs); copy_ids(&mut r.attributes, Domain::Point, &copy.iter().flat_map(|c| [*c, *c]).collect::<Vec<_>>()); mark(&mut r.attributes, Domain::Edge, copy); if !from.is_empty() { o.mesh = Some(Arc::new(r)); }
            },
            Dom::Face => if let (Some(m), Some((_, from, copy))) = (&g.mesh, on(g, Comp::Mesh, d, |e| runs(e, &sel, &amount))?) {
                let cs: Vec<u32> = from.iter().flat_map(|f| m.face(*f as usize)).map(|c| c as u32).collect(); let vs: Vec<u32> = cs.iter().map(|c| m.corner_vert[*c as usize]).collect(); let es: Vec<u32> = cs.iter().map(|c| m.corner_edge[*c as usize]).collect(); let mut fo = vec![0u32]; for f in &from { fo.push(fo[fo.len() - 1] + m.face(*f as usize).len() as u32); }
                let mut edges = Vec::with_capacity(cs.len()); for w in fo.windows(2) { for c in w[0]..w[1] { edges.push([c, if c + 1 == w[1] { w[0] } else { c + 1 }]); } } let nc = cs.len() as u32; let mut r = Mesh { name: m.name.clone(), positions: gather(&m.positions, &vs), edges, face_offsets: fo.clone(), corner_vert: (0..nc).collect(), corner_edge: (0..nc).collect(), materials: m.materials.clone(), uv_maps: m.uv_maps.clone(), active_uv: m.active_uv, active_render_uv: m.active_render_uv, active_color: m.active_color.clone(), ..Default::default() };
                for (k, a) in &m.attributes { r.attributes.insert(k.clone(), Attribute { domain: a.domain, data: a.data.gather(match a.domain { Domain::Point => &vs, Domain::Edge => &es, Domain::Face => &from, Domain::Corner => &cs }) }); } groups_of(m, &mut r, &vs); let pc: Vec<i32> = fo.windows(2).zip(&copy).flat_map(|(w, c)| (w[0]..w[1]).map(|_| *c)).collect(); copy_ids(&mut r.attributes, Domain::Point, &pc); mark(&mut r.attributes, Domain::Face, copy); if !from.is_empty() { o.mesh = Some(Arc::new(r)); }
            },
            _ => if let (Some(m), Some((_, from, copy))) = (&g.curves, on(g, Comp::Curves, Dom::Curve, |e| runs(e, &sel, &amount))?) { let mut r = m.take_curves(&from); let pc: Vec<i32> = (0..from.len()).flat_map(|i| std::iter::repeat_n(copy[i], r.span(i).len())).collect(); copy_ids(&mut r.attributes, Domain::Point, &pc); mark(&mut r.attributes, CURVE, copy); if !from.is_empty() { o.curves = Some(Arc::new(r)); } },
        } *g = o; Ok(()) })? };
    n.out("Geometry", Val::Geo(g))?; if let Some(k) = &name { n.out("Duplicate Index", attr(k, Ty::I))?; } Ok(())
}
fn groups_of(m: &Mesh, r: &mut Mesh, vs: &[u32]) { r.vertex_groups = m.vertex_groups.clone(); if !m.weights.is_empty() { r.weights = vs.iter().map(|v| m.weights[*v as usize].clone()).collect(); } }
/// All attributes as points see them, for these points.
pub fn point_attributes(p: &Part, from: &[u32]) -> Attrs { of_domain(p, Dom::Point, from) }
/// All attributes as one domain of a geometry sees them, for these elements; they become a point's.
pub fn of_domain(p: &Part, d: Dom, from: &[u32]) -> Attrs {
    let e = Eval::new(p, d); let mut o = Attrs::default(); let all = from.len() == e.n && from.iter().enumerate().all(|(i, x)| i as u32 == *x);
    let mut add = |k: &String, a: &Attribute, ad: Dom| { let data = if ad == d { if all { a.data.clone() } else { a.data.gather(from) } } else { data_of(e.adapt(&col_of(&a.data), ad, d).take(from), kind_of(&a.data)) }; o.insert(k.clone(), Attribute { domain: Domain::Point, data }); };
    match p { Part::Mesh(m) => { for (k, a) in &m.m.attributes { if !k.starts_with('.') && !matches!(k.as_str(), "sharp_face" | "sharp_edge" | "custom_normal" | "material_index") { add(k, a, dom_of(a.domain, false)); } } for g in &m.m.vertex_groups { if let Some(c) = e.stored(g) { o.insert(g.clone(), Attribute { domain: Domain::Point, data: data_of(c.take(from), "") }); } } }
        Part::Curves(c) => for (k, a) in &c.attributes { if k == "radius" || !BUILT_IN.contains(&k.as_str()) { add(k, a, dom_of(a.domain, true)); } }, Part::Points(m) => for (k, a) in &m.attributes { add(k, a, Dom::Point); }, _ => {} } o
}

/// Elements of a mesh in another order: `v[i]` is the old number of vertex i, and so on.
pub fn reorder(m: &Mesh, v: Option<Vec<u32>>, e: Option<Vec<u32>>, f: Option<Vec<u32>>) -> Mesh {
    let mut o = m.clone(); let inv = |p: &[u32]| { let mut r = vec![0u32; p.len()]; for (i, x) in p.iter().enumerate() { r[*x as usize] = i as u32; } r };
    if let Some(v) = &v { let r = inv(v); o.positions = gather(&m.positions, v); for e in &mut o.edges { *e = e.map(|x| r[x as usize]); } for c in &mut o.corner_vert { *c = r[*c as usize]; } if !m.weights.is_empty() { o.weights = v.iter().map(|x| m.weights[*x as usize].clone()).collect(); } }
    if let Some(e) = &e { let r = inv(e); o.edges = gather(&o.edges, e); for c in &mut o.corner_edge { *c = r[*c as usize]; } }
    let cs: Option<Vec<u32>> = f.as_ref().map(|f| f.iter().flat_map(|f| m.face(*f as usize)).map(|c| c as u32).collect()); if let (Some(f), Some(cs)) = (&f, &cs) { o.corner_vert = gather(&o.corner_vert, cs); o.corner_edge = gather(&o.corner_edge, cs); let mut fo = vec![0u32]; for x in f { fo.push(fo[fo.len() - 1] + m.face(*x as usize).len() as u32); } o.face_offsets = fo; }
    for a in o.attributes.values_mut() { let p = match a.domain { Domain::Point => &v, Domain::Edge => &e, Domain::Face => &f, Domain::Corner => &cs }; if let Some(p) = p { a.data = a.data.gather(p); } } o
}
/// The order that groups and weights give; what is not selected stays where it is.
fn order(e: &Eval, sel: &Fld, g: &Fld, w: &Fld) -> Result<Option<Vec<u32>>> {
    let ix = e.picked(sel)?; if ix.is_empty() { return Ok(None); } let (g, w) = (e.ints(g)?, e.floats(w)?); let mut s = ix.clone(); s.par_sort_by(|a, b| { let (a, b) = (*a as usize, *b as usize); g[a].cmp(&g[b]).then(w[a].partial_cmp(&w[b]).unwrap_or(std::cmp::Ordering::Equal)).then(a.cmp(&b)) }); let mut o: Vec<u32> = (0..e.n as u32).collect(); for (i, x) in ix.iter().zip(s) { o[*i as usize] = x; } Ok(o.iter().enumerate().any(|(i, x)| i as u32 != *x).then_some(o))
}
fn sort(n: &mut N) -> Result<()> {
    let g = Arc::new(n.geo("Geometry")?); let (sel, gid, w) = (n.fld("Selection")?, n.fld("Group ID")?, n.fld("Sort Weight")?); let d = n.dom()?;
    let one = |g: &mut Geo| -> Result<()> { for c in COMPS {
        if c == Comp::Curves && d == Dom::Point { if let Some(k) = &g.curves { let own = k.owner(); let own = whole1(Ty::I, move |_| Ok(Col::I(own.iter().map(|x| *x as i32).collect()))); let r = on(g, c, d, |e| { let ix = e.picked(&sel)?; let (o, gg, w) = (e.ints(&own)?, e.ints(&gid)?, e.floats(&w)?); let mut s = ix.clone(); s.par_sort_by(|a, b| { let (a, b) = (*a as usize, *b as usize); o[a].cmp(&o[b]).then(gg[a].cmp(&gg[b])).then(w[a].total_cmp(&w[b])).then(a.cmp(&b)) }); let mut p: Vec<u32> = (0..e.n as u32).collect(); for (i, x) in ix.iter().zip(s) { p[*i as usize] = x; } Ok(p) })?; if let Some(p) = r { let all: Vec<u32> = (0..k.len() as u32).collect(); g.curves = Some(Arc::new(k.take(&p, &all, k.offsets.clone()))); } } continue; }
        let Some(Some(o)) = on(g, c, d, |e| order(e, &sel, &gid, &w))? else { continue };
        match c { Comp::Mesh => if let Some(m) = &g.mesh { g.mesh = Some(Arc::new(match d { Dom::Point => reorder(m, Some(o), None, None), Dom::Edge => reorder(m, None, Some(o), None), Dom::Face => reorder(m, None, None, Some(o)), _ => continue })); }, Comp::Curves => if let Some(k) = &g.curves { g.curves = Some(Arc::new(k.take_curves(&o))); }, Comp::Points => if let Some(m) = &g.points { g.points = Some(Arc::new(take_points(m, &o))); }, Comp::Inst => if let Some(i) = &g.inst { g.inst = Some(Arc::new(i.take(&o))); } } } Ok(()) };
    let g = if d == Dom::Instance { let mut g = Arc::unwrap_or_clone(g); one(&mut g)?; Arc::new(g) } else { g.each_real(&mut |g| one(g))? }; n.out_at(0, Val::Geo(g))
}
fn split_up(n: &mut N) -> Result<()> {
    let g = n.geo("Geometry")?; let (sel, gid) = (n.fld("Selection")?, n.fld("Group ID")?); let d = n.dom()?; let mut by: indexmap::IndexMap<i32, Geo> = Default::default(); let mut ids: Vec<i32> = vec![];
    for c in COMPS { let Some((s, i)) = on(&g, c, d, |e| Ok((e.bools(&sel)?, e.ints(&gid)?)))? else { continue }; let mut l: Vec<(i32, u32)> = (0..s.len()).filter(|x| s[*x]).map(|x| (i[x], x as u32)).collect(); l.par_sort_unstable(); let mut parts: Vec<(i32, Vec<u32>)> = vec![]; for (k, x) in l { match parts.last_mut() { Some(p) if p.0 == k => p.1.push(x), _ => parts.push((k, vec![x])) } }
        parts.sort_by_key(|p| p.0 as u32); let made = pieces(&g, c, d, parts);
        for (id, p) in made { let e = by.entry(id).or_insert_with(|| { ids.push(id); Geo { name: g.name.clone(), ..Default::default() } }); if p.mesh.is_some() { e.mesh = p.mesh; } if p.curves.is_some() { e.curves = p.curves; } if p.points.is_some() { e.points = p.points; } if p.inst.is_some() { e.inst = p.inst; } } }
    by.sort_by(|a, _, b, _| (*a as u32).cmp(&(*b as u32))); let mut i = Inst::default(); let ids: Vec<i32> = by.keys().copied().collect(); for (k, (_, g)) in by.into_iter().enumerate() { i.of.push(k as u32); i.mats.push(Mat4::IDENTITY); i.refs.push(Ref::Geo(Arc::new(g))); }
    if n.used("Group ID") { let name = anonymous(); i.attributes.insert(name.clone(), Attribute { domain: Domain::Point, data: AttrData::Int(ids) }); n.out("Group ID", attr(&name, Ty::I))?; } n.out("Instances", if i.is_empty() { Geo::default() } else { Geo::of_inst(i) })
}
/// Pieces of one part of a geometry, each from its own elements.
pub fn pieces(g: &Geo, c: Comp, d: Dom, parts: Vec<(i32, Vec<u32>)>) -> Vec<(i32, Geo)> {
    match c { Comp::Mesh => { let Some(m) = &g.mesh else { return vec![] }; split_mesh(m, d, &parts) } Comp::Curves => { let Some(k) = &g.curves else { return vec![] }; parts.into_par_iter().map(|(id, l)| (id, Geo::of_curves(if d == Dom::Point { let mut b = vec![false; k.positions.len()]; for x in &l { b[*x as usize] = true; } curve_points(k, &b) } else { k.take_curves(&l) }))).collect() } Comp::Points => { let Some(k) = &g.points else { return vec![] }; parts.into_par_iter().map(|(id, l)| (id, Geo::of_points(take_points(k, &l)))).collect() } Comp::Inst => { let Some(k) = &g.inst else { return vec![] }; parts.into_par_iter().map(|(id, l)| (id, Geo::of_inst(k.take(&l)))).collect() } }
}
/// Parts of a mesh, each gathered from its own elements, so that many small parts cost no more than one.
fn split_mesh(m: &Mesh, d: Dom, parts: &[(i32, Vec<u32>)]) -> Vec<(i32, Geo)> {
    let (nv, ne, nf) = (m.verts_len(), m.edges_len(), m.faces_len()); let mut of = vec![-1i32; match d { Dom::Point => nv, Dom::Edge => ne, _ => nf }]; for (k, (_, l)) in parts.iter().enumerate() { for x in l { of[*x as usize] = k as i32; } } let n = parts.len();
    let gather_by = |count: usize, own: &(dyn Fn(usize) -> i32 + Sync)| -> Vec<Vec<u32>> { let mut o = vec![vec![]; n]; for i in 0..count { let k = own(i); if k >= 0 { o[k as usize].push(i as u32); } } o }; let same = |mut i: Box<dyn Iterator<Item = i32> + '_>| { let a = i.next().unwrap_or(-1); if i.all(|b| b == a) { a } else { -1 } };
    let (v, e, f): (Vec<Vec<u32>>, Vec<Vec<u32>>, Vec<Vec<u32>>) = match d {
        Dom::Point => (parts.iter().map(|p| p.1.clone()).collect(), gather_by(ne, &|i| same(Box::new(m.edges[i].iter().map(|x| of[*x as usize])))), gather_by(nf, &|i| same(Box::new(m.face(i).map(|c| of[m.corner_vert[c] as usize]))))),
        Dom::Edge => (vec![], parts.iter().map(|p| p.1.clone()).collect(), gather_by(nf, &|i| same(Box::new(m.face(i).map(|c| of[m.corner_edge[c] as usize]))))), _ => (vec![], vec![], parts.iter().map(|p| p.1.clone()).collect()) };
    (0..n).into_par_iter().map(|k| {
        let fs = &f[k]; let cs: Vec<u32> = fs.iter().flat_map(|f| m.face(*f as usize)).map(|c| c as u32).collect(); let sorted = |mut l: Vec<u32>| { l.sort_unstable(); l.dedup(); l };
        let es = if d == Dom::Face { sorted(cs.iter().map(|c| m.corner_edge[*c as usize]).collect()) } else { e[k].clone() }; let vs = if d == Dom::Point { v[k].clone() } else { sorted(es.iter().flat_map(|e| m.edges[*e as usize]).collect()) }; let at = |l: &[u32], x: u32| l.binary_search(&x).unwrap_or(0) as u32; let mut fo = if fs.is_empty() { vec![] } else { vec![0u32] }; for f in fs { fo.push(fo[fo.len() - 1] + m.face(*f as usize).len() as u32); }
        let mut r = Mesh { name: m.name.clone(), positions: gather(&m.positions, &vs), edges: es.iter().map(|e| m.edges[*e as usize].map(|x| at(&vs, x))).collect(), face_offsets: fo, corner_vert: cs.iter().map(|c| at(&vs, m.corner_vert[*c as usize])).collect(), corner_edge: cs.iter().map(|c| at(&es, m.corner_edge[*c as usize])).collect(), materials: m.materials.clone(), uv_maps: m.uv_maps.clone(), active_uv: m.active_uv, active_render_uv: m.active_render_uv, active_color: m.active_color.clone(), ..Default::default() };
        for (k, a) in &m.attributes { r.attributes.insert(k.clone(), Attribute { domain: a.domain, data: a.data.gather(match a.domain { Domain::Point => &vs, Domain::Edge => &es, Domain::Face => fs, Domain::Corner => &cs }) }); } groups_of(m, &mut r, &vs); (parts[k].0, Geo::of_mesh(r))
    }).collect()
}

/// Points `on` are those that may merge: they come after the others.
fn merge_points(m: &Mesh, to: &[u32], on: &[bool]) -> Mesh {
    let n = to.len();
    let mut num = vec![u32::MAX; n]; let mut lists: Vec<Vec<u32>> = vec![]; for i in (0..n).filter(|i| !on[*i]).chain((0..n).filter(|i| on[*i])) { let r = to[i] as usize; if num[r] == u32::MAX { num[r] = lists.len() as u32; lists.push(vec![]); } lists[num[r] as usize].push(i as u32); }
    let mix = |c: &Col| crate::geo::mix(c, lists.len(), false, |i, f| for x in &lists[i] { f(*x); }); let v3 = |c: Col| if let Col::V(v) = c { v } else { vec![] };
    Mesh { positions: v3(mix(&Col::V(m.positions.clone()))), attributes: m.attributes.iter().map(|(k, a)| (k.clone(), Attribute { domain: a.domain, data: if k == "id" { a.data.gather(&lists.iter().map(|l| l[0]).collect::<Vec<_>>()) } else { data_of(mix(&col_of(&a.data)), kind_of(&a.data)) } })).collect(), materials: m.materials.clone(), ..Default::default() }
}

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    match id {
        "GeometryNodeDeleteGeometry" => { let g = Arc::new(n.geo("Geometry")?); let sel = n.fld("Selection")?; let (d, mode) = (n.dom()?, n.prop("mode")); let g = if d == Dom::Instance { Arc::new(filter(&g, d, &sel, false, mode)?) } else { g.each_real(&mut |g| { *g = filter(g, d, &sel, false, mode)?; Ok(()) })? }; n.out_at(0, Val::Geo(g))?; }
        "GeometryNodeSeparateGeometry" => { let g = Arc::new(n.geo("Geometry")?); let sel = n.fld("Selection")?; let d = n.dom()?; for (i, want) in [(0, true), (1, false)] { if n.used(&n.node.outputs[i].identifier) || n.want == i { let g = g.clone(); let g = if d == Dom::Instance { Arc::new(filter(&g, d, &sel, want, "ALL")?) } else { g.each_real(&mut |g| { *g = filter(g, d, &sel, want, "ALL")?; Ok(()) })? }; n.out_at(i, Val::Geo(g))?; } } }
        "GeometryNodeDuplicateElements" => duplicate(n)?, "GeometryNodeSortElements" => sort(n)?, "GeometryNodeSplitToInstances" => split_up(n)?,
        "GeometryNodeMergeByDistance" => {
            let g = Arc::new(n.geo("Geometry")?); let (sel, all, d) = (n.fld("Selection")?, &*n.text("Mode")? == "All", n.f32("Distance")?.max(0.0));
            let g = g.each_real(&mut |g| { if let Some(m) = &g.mesh { let s = on(g, Comp::Mesh, Dom::Point, |e| e.picked(&sel))?.unwrap_or_default(); let to = if all { super::mesh_ops::clusters(&m.positions, &s, d, None) } else { super::mesh_ops::connected(m, &m.positions, &s, d) }; if let Some(r) = super::mesh_ops::weld(m, &to)? { g.mesh = Some(Arc::new(r)); } }
                if all && let Some(m) = &g.points { let s = on(g, Comp::Points, Dom::Point, |e| e.picked(&sel))?.unwrap_or_default(); let to = super::mesh_ops::clusters(&m.positions, &s, d, None); let mut sel = vec![false; to.len()]; for i in s { sel[i as usize] = true; } g.points = Some(Arc::new(merge_points(m, &to, &sel))); } Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodeMergePoints" => {
            let g = Arc::new(n.geo("Geometry")?); let (sel, mid) = (n.fld("Selection")?, n.fld("Merge ID")?);
            let by = |e: &Eval| -> Result<Vec<u32>> { let (s, i) = (e.picked(&sel)?, e.ints(&mid)?); let mut to: Vec<u32> = (0..e.n as u32).collect(); let mut first = std::collections::HashMap::new(); for x in s { to[x as usize] = *first.entry(i[x as usize]).or_insert(x); } Ok(to) };
            let g = g.each_real(&mut |g| { if let (Some(m), Some(to)) = (&g.mesh, on(g, Comp::Mesh, Dom::Point, by)?) { if let Some(r) = super::mesh_ops::weld(m, &to)? { g.mesh = Some(Arc::new(r)); } } if let (Some(m), Some(to)) = (&g.points, on(g, Comp::Points, Dom::Point, by)?) { let s = on(g, Comp::Points, Dom::Point, |e| e.bools(&sel))?.unwrap_or_default(); g.points = Some(Arc::new(merge_points(m, &to, &s))); } Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodeMeshToPoints" => {
            let g = Arc::new(n.geo("Mesh")?); let (sel, p, r) = (n.fld("Selection")?, n.fld("Position")?, n.fld("Radius")?); let d = match n.prop("mode") { "VERTICES" => Dom::Point, "EDGES" => Dom::Edge, "FACES" => Dom::Face, _ => Dom::Corner };
            let g = g.each_real(&mut |g| { let r = on(g, Comp::Mesh, d, |e| { let ix = e.picked(&sel)?; let v = e.many(&[&p, &r])?; let mut a = of_domain(e.part, d, &ix); a.shift_remove("radius"); a.insert("radius".into(), Attribute { domain: Domain::Point, data: AttrData::Float(f32::get(&v[1].take(&ix)).iter().map(|r| r.max(0.0)).collect()) }); Ok(Mesh { positions: Vec3::get(&v[0].take(&ix)).to_vec(), attributes: a, materials: g.mesh.as_ref().map(|m| m.materials.clone()).unwrap_or_default(), ..Default::default() }) })?; *g = Geo { name: g.name.clone(), points: r.filter(|m| m.verts_len() > 0).map(Arc::new), inst: g.inst.clone(), ..Default::default() }; Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodePointsToVertices" => {
            let g = Arc::new(n.geo("Points")?); let sel = n.fld("Selection")?; let g = g.each_real(&mut |g| { let r = match (&g.points, on(g, Comp::Points, Dom::Point, |e| e.picked(&sel))?) { (Some(p), Some(ix)) if !ix.is_empty() => { let mut m = take_points(p, &ix); m.attributes.shift_remove("radius"); Some(Arc::new(m)) }, _ => None }; *g = Geo { name: g.name.clone(), mesh: r, inst: g.inst.clone(), ..Default::default() }; Ok(()) })?; n.out_at(0, Val::Geo(g))?;
        }
        "GeometryNodePoints" => { let c = n.i32("Count")?; let (p, r) = (n.fld("Position")?, n.fld("Radius")?); if c <= 0 { n.out_at(0, Geo::default())?; return Ok(true); } let part = Part::Plain; let e = Eval::plain(&part, c as usize); n.out_at(0, Geo::of_points(build::points(e.vecs(&p)?, e.floats(&r)?)))?; }
        _ => return Ok(false),
    }
    Ok(true)
}
