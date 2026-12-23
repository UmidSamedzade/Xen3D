//! Modifiers that change data on the mesh: masks, weights, UV maps, transfer from another mesh.
use crate::{ModCtx, util::*};
use rayon::prelude::*;
use xen_core::*;
use xen_mesh::query::{Bvh, KdTree};

/// Keeps what lies in a vertex group. `smooth`: cuts faces where the weight crosses the threshold.
pub fn mask(m: &Mesh, w: &[f32], threshold: f32, smooth: bool) -> Result<Mesh> {
    let on: Vec<bool> = w.iter().map(|w| *w > threshold).collect(); let whole = |f: usize| m.face_verts(f).iter().all(|&v| on[v as usize]);
    if !smooth { let e: Vec<bool> = m.edges.iter().map(|e| on[e[0] as usize] && on[e[1] as usize]).collect(); let f: Vec<bool> = (0..m.faces_len()).map(whole).collect(); return Ok(keep(m, &on, &e, &f)); }
    let mut index = vec![NONE; m.verts_len()]; let (mut pos, mut vs) = (vec![], vec![]); for v in 0..m.verts_len() { if on[v] { index[v] = pos.len() as u32; pos.push(m.positions[v]); vs.push(Mix::from_slice(&[(v as u32, 1.0)])); } }
    let mut cut = vec![NONE; m.edges_len()]; let mut part = vec![0f32; m.edges_len()]; let (mut edges, mut es) = (vec![], vec![]);
    for (e, &[a, b]) in m.edges.iter().enumerate() { let (x, y) = (on[a as usize], on[b as usize]); if x && y { edges.push([index[a as usize], index[b as usize]]); es.push(e as u32); } else if x != y {
        let (wa, wb) = (w[a as usize], w[b as usize]); let t = ((threshold - wa) / (wb - wa)).clamp(0.0, 1.0); part[e] = t; cut[e] = pos.len() as u32; pos.push(m.positions[a as usize].lerp(m.positions[b as usize], t)); vs.push(Mix::from_slice(&[(a, 1.0 - t), (b, t)]));
        let q = [cut[e], if x { index[a as usize] } else { index[b as usize] }]; edges.push(if x { [q[1], q[0]] } else { q }); es.push(e as u32); } }
    let (mut offsets, mut cv, mut cs, mut fs) = (vec![0u32], vec![], vec![], vec![]);
    for f in 0..m.faces_len() {
        let r = m.face(f); let n = r.len(); let at = |i: usize| r.start + i % n; let inside = |i: usize| on[m.corner_vert[at(i)] as usize]; if !(0..n).any(inside) { continue; }
        if whole(f) { for c in r { cv.push(index[m.corner_vert[c] as usize]); cs.push(Mix::from_slice(&[(c as u32, 1.0)])); } offsets.push(cv.len() as u32); fs.push(f as u32); continue; }
        // One polygon for each run of kept corners.
        for s in 0..n { if !inside(s) || inside(s + n - 1) { continue; }
            let mut put = |i: usize| { let e = m.corner_edge[at(i)] as usize; let t = if m.edges[e][0] == m.corner_vert[at(i)] { part[e] } else { 1.0 - part[e] }; cv.push(cut[e]); cs.push(Mix::from_slice(&[(at(i) as u32, 1.0 - t), (at(i + 1) as u32, t)])); };
            put(s + n - 1); let mut i = s; let start = offsets[offsets.len() - 1] as usize; let mut run = vec![]; while inside(i) { run.push(i); i += 1; } let last = i - 1; for i in run { cv.push(index[m.corner_vert[at(i)] as usize]); cs.push(Mix::from_slice(&[(at(i) as u32, 1.0)])); }
            { let e = m.corner_edge[at(last)] as usize; let t = if m.edges[e][0] == m.corner_vert[at(last)] { part[e] } else { 1.0 - part[e] }; cv.push(cut[e]); cs.push(Mix::from_slice(&[(at(last) as u32, 1.0 - t), (at(last + 1) as u32, t)])); }
            if cv.len() - start < 3 { cv.truncate(start); cs.truncate(start); } else { offsets.push(cv.len() as u32); fs.push(f as u32); } }
    }
    Ok(assemble(m, Parts { positions: pos, verts: Src::Mix(vs), edges, edge_src: es, offsets, corner_vert: cv, corners: Src::Mix(cs), faces: fs, corner_edge: None }))
}
pub fn mask_from(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    if p.str("mode") == "ARMATURE" { return Err(XenError::unsupported("MASK by armature: use mode VERTEX_GROUP")); }
    match group(m, p.str("vertex_group"), false) { Some(w) => { let inv = p.bool("invert_vertex_group"); let t = p.f32("threshold"); if inv && !p.bool("use_smooth") { let on: Vec<f32> = w.iter().map(|w| if *w > t { 0.0 } else { 1.0 }).collect(); return mask(m, &on, 0.0, false); } let (w, t) = if inv { (w.iter().map(|w| -w).collect(), -t) } else { (w, t) }; mask(m, &w, t, p.bool("use_smooth")) } None => Ok(m.clone()) }
}

/// How a weight between 0 and 1 is bent.
pub fn falloff(kind: &str, x: f32) -> f32 { match kind { "SHARP" => x * x, "SMOOTH" => x * x * (3.0 - 2.0 * x), "ROOT" => x.max(0.0).sqrt(), "ICON_SPHERECURVE" => (2.0 * x - x * x).max(0.0).sqrt(), "STEP" => (x >= 0.5) as u8 as f32, _ => x } }
/// The bend the props ask for, their own curve included.
fn bend(p: &PropBag) -> Result<Box<dyn Fn(f32) -> f32 + Sync>> {
    let k = p.str("falloff_type").to_string(); let turn = p.bool("invert_falloff"); let end = move |x: f32| if turn { 1.0 - x } else { x };
    match k.as_str() { "RANDOM" => Err(XenError::unsupported("falloff_type RANDOM: Blender's random numbers cannot be told")), "CURVE" => { let c = match p.get("map_curve") { Some(PropValue::Curves(c)) if !c.curves.is_empty() => xen_shade::ramp::Curve::new(&c.curves[0], c.extend != "HORIZONTAL"), _ => xen_shade::ramp::Curve::new(&crate::fields::default_falloff(), false) }; Ok(Box::new(move |x| end(c.at(x)))) } _ => Ok(Box::new(move |x| end(falloff(&k, x)))) }
}
fn group_index(m: &Mesh, name: &str) -> Option<u16> { m.vertex_groups.iter().position(|n| n == name).map(|i| i as u16) }
/// A group's weight a vertex; None where the vertex is not in it.
fn members(m: &Mesh, g: u16) -> Vec<Option<f32>> { (0..m.verts_len()).into_par_iter().with_min_len(4096).map(|v| m.weights.get(v).and_then(|w| w.iter().find(|x| x.0 == g)).map(|x| x.1)).collect() }
fn set_weight(w: &mut VertWeights, g: u16, x: Option<f32>) { match x { Some(x) => match w.iter_mut().find(|q| q.0 == g) { Some(q) => q.1 = x, None => { w.push((g, x)); w.sort_by_key(|q| q.0); } }, None => w.retain(|q| q.0 != g) } }
/// Mixes new weights with the old by the mask settings.
fn masked(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx, list: &[usize], old: &[f32], new: &mut [f32]) -> Result<()> {
    let k = p.f32("mask_constant"); let tex = if p.str("mask_vertex_group").is_empty() { crate::fields::samples(m, p, ctx, "mask_texture", ["mask_tex_mapping", "mask_tex_map_object", "mask_tex_map_bone", "mask_tex_uv_layer"])? } else { None };
    if let Some(t) = tex { let how = p.str("mask_tex_use_channel"); for (i, v) in list.iter().enumerate() { let s = &t[*v]; let [r, g, b, a] = if s.rgb { s.color } else { [s.intensity, s.intensity, s.intensity, 1.0] }; let f = k * match how { "RED" => r, "GREEN" => g, "BLUE" => b, "ALPHA" => a, "HUE" => hsv(r, g, b)[0], "SAT" => hsv(r, g, b)[1], "VAL" => hsv(r, g, b)[2], _ => s.value() }; new[i] = old[i] * (1.0 - f) + new[i] * f; } return Ok(()); }
    let g = group(m, p.str("mask_vertex_group"), p.bool("invert_mask_vertex_group")); for (i, v) in list.iter().enumerate() { let f = k * g.as_ref().map_or(1.0, |g| g[*v]); new[i] = old[i] * (1.0 - f) + new[i] * f; } Ok(())
}
fn hsv(r: f32, g: f32, b: f32) -> [f32; 3] { let (hi, lo) = (r.max(g).max(b), r.min(g).min(b)); let d = hi - lo; let h = if d <= 0.0 { 0.0 } else if hi == r { ((g - b) / d).rem_euclid(6.0) } else if hi == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 }; [h / 6.0, if hi > 0.0 { d / hi } else { 0.0 }, hi] }
fn spread(w: &mut [f32]) { let (lo, hi) = w.iter().fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x))); if hi - lo > 1e-9 { for x in w { *x = (*x - lo) / (hi - lo); } } }
fn store(m: &Mesh, g: u16, list: &[usize], w: &[f32]) -> Mesh { let mut to = vec![None; m.verts_len()]; for (&v, x) in list.iter().zip(w) { to[v] = Some(x.clamp(0.0, 1.0)); } with_weights(m, |v, w| if to[v].is_some() { set_weight(w, g, to[v]); }) }
/// The mesh with each vertex's weights changed by `f`.
fn with_weights(m: &Mesh, f: impl Fn(usize, &mut VertWeights) + Sync) -> Mesh { let mut o = m.clone(); o.weights.resize(m.verts_len(), Default::default()); o.weights.par_iter_mut().enumerate().with_min_len(4096).for_each(|(v, w)| f(v, w)); o }

pub fn weight_edit(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(g) = group_index(m, p.str("vertex_group")) else { return Ok(m.clone()) }; let kind = bend(p)?; let old = members(m, g); let (add, rem, d) = (p.bool("use_add"), p.bool("use_remove"), p.f32("default_weight"));
    let base: Vec<f32> = old.par_iter().map(|w| w.unwrap_or(d)).collect(); let mut new: Vec<f32> = base.par_iter().map(|&w| kind(w)).collect(); let all: Vec<usize> = (0..m.verts_len()).collect(); masked(m, p, ctx, &all, &base, &mut new)?; if p.bool("normalize") { spread(&mut new); }
    let limit = p.f32("remove_threshold"); let from = p.f32("add_threshold"); Ok(with_weights(m, |v, w| { let x = new[v].clamp(0.0, 1.0); if old[v].is_some() { set_weight(w, g, if rem && x <= limit { None } else { Some(x) }); } else if add && x >= from { set_weight(w, g, Some(x)); } }))
}
pub fn weight_mix(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(a) = group_index(m, p.str("vertex_group_a")) else { return Ok(m.clone()) }; let b = group_index(m, p.str("vertex_group_b")); let (wa, wb) = (members(m, a), b.map(|b| members(m, b)).unwrap_or_else(|| vec![None; m.verts_len()]));
    let list: Vec<usize> = (0..m.verts_len()).filter(|&v| { let (x, y) = (wa[v].is_some(), wb[v].is_some()); match p.str("mix_set") { "ALL" => true, "A" => x, "B" => y, "OR" => x || y, _ => x && y } }).collect();
    let flip = |x: f32, k: &str| if p.bool(k) { 1.0 - x } else { x }; let old: Vec<f32> = list.iter().map(|&v| wa[v].unwrap_or(p.f32("default_weight_a"))).collect();
    let mut new: Vec<f32> = list.iter().zip(&old).map(|(&v, &x)| { let (x, y) = (flip(x, "invert_vertex_group_a"), flip(wb[v].unwrap_or(p.f32("default_weight_b")), "invert_vertex_group_b"));
        match p.str("mix_mode") { "ADD" => x + y, "SUB" => x - y, "MUL" => x * y, "DIV" => if y.abs() > 1e-7 { x / y } else { (x > 0.0) as u8 as f32 * f32::MAX }, "DIF" => (x - y).abs(), "AVG" => (x + y) * 0.5, "MIN" => x.min(y), "MAX" => x.max(y), _ => y } }).collect();
    masked(m, p, ctx, &list, &old, &mut new)?; if p.bool("normalize") { spread(&mut new); } Ok(store(m, a, &list, &new))
}
pub fn weight_proximity(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let (Some(g), Some(id)) = (group_index(m, p.str("vertex_group")), p.object("target")) else { return Ok(m.clone()) }; let kind = bend(p)?; let old = members(m, g); let list: Vec<usize> = (0..m.verts_len()).filter(|&v| old[v].is_some()).collect(); let own = ctx.own_matrix();
    let d: Vec<f32> = if p.str("proximity_mode") == "GEOMETRY" {
        // Distances are measured in world space.
        let (t, mat) = ctx.object_mesh(id)?; let pts: Vec<Vec3> = t.positions.iter().map(|q| (own * mat).transform_point3(*q)).collect(); let kinds = p.flags("proximity_geometry"); let has = |k: &str| kinds.contains(&k);
        let mut w = Mesh { positions: pts.clone(), ..(*t).clone() }; w.name = String::new(); let kd = has("VERTEX").then(|| KdTree::new(&pts)); let bvh = has("FACE").then(|| Bvh::new(&w));
        let wires = has("EDGE").then(|| { let q: Vec<Vec3> = t.edges.iter().flat_map(|e| { let (a, b) = (pts[e[0] as usize], pts[e[1] as usize]); [a, b, b] }).collect(); Bvh::from_tris(&q, &(0..t.edges_len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect::<Vec<_>>()) });
        list.par_iter().map(|&v| { let q = own.transform_point3(m.positions[v]); let mut d = f32::MAX; if let Some(k) = &kd && let Some(x) = k.nearest(q) { d = d.min(x.1); } for b in [&bvh, &wires].into_iter().flatten() { if let Some(h) = b.nearest(q, f32::INFINITY) { d = d.min(h.distance); } } d }).collect()
    } else { let x = own.w_axis.truncate().distance(ctx.object_matrix(id).w_axis.truncate()); vec![x; list.len()] };
    let (lo, hi) = (p.f32("min_dist"), p.f32("max_dist")); let before: Vec<f32> = list.iter().map(|&v| old[v].unwrap_or(0.0)).collect();
    let mut new: Vec<f32> = d.iter().map(|&d| { let x = if (hi - lo).abs() < 1e-9 { (d > lo) as u8 as f32 } else { ((d - lo) / (hi - lo)).clamp(0.0, 1.0) }; kind(x) }).collect();
    masked(m, p, ctx, &list, &before, &mut new)?; if p.bool("normalize") { spread(&mut new); } Ok(store(m, g, &list, &new))
}

fn layer(m: &Mesh, name: &str) -> Option<String> { if m.uv_maps.iter().any(|u| u == name) { Some(name.into()) } else { m.uv_maps.get(m.active_uv).cloned() } }
/// Turns, scales and moves a UV map, by numbers and from one object's place to another's.
pub fn uv_warp(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(name) = layer(m, p.str("uv_layer")) else { return Ok(m.clone()) }; let w = group_of(m, p); if !p.str("bone_from").is_empty() || !p.str("bone_to").is_empty() { return Err(XenError::unsupported("UV_WARP between bones")); }
    let c = Vec2::from(p.floats::<2>("center")); let (off, sc, rot) = (Vec2::from(p.floats::<2>("offset")), Vec2::from(p.floats::<2>("scale")), p.f32("rotation")); let ax = |k: &str| match p.str(k) { "Y" => 1, "Z" => 2, _ => 0 }; let (u, v) = (ax("axis_u"), ax("axis_v"));
    let ob = match (p.object("object_from"), p.object("object_to")) { (Some(a), Some(b)) => Some(ctx.object_matrix(b).inverse() * ctx.object_matrix(a)), _ => None };
    let mut o = m.clone(); let cv = m.corner_vert.clone(); if let Some(Attribute { data: AttrData::Float2(q), .. }) = o.attributes.get_mut(&name) { for (x, &vert) in q.iter_mut().zip(&cv) {
        let d = *x - c + off; let (sn, cs) = rot.sin_cos(); let mut r = Vec2::new(d.x * cs - d.y * sn, d.x * sn + d.y * cs) * sc; if let Some(t) = &ob { let mut k = Vec3::ZERO; k[u] = r.x; k[v] = r.y; let k = t.transform_point3(k); r = Vec2::new(k[u], k[v]); }
        let k = w.as_ref().map_or(1.0, |w| w[vert as usize]); *x = x.lerp(r + c, k); } }
    Ok(o)
}
/// UVs seen from projector objects; each face takes the projector it faces most. `projectors`: the object, further ones as raw settings "projectors_1" ...
pub fn uv_project(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(name) = layer(m, p.str("uv_layer")) else { return Ok(m.clone()) }; let mut ids = vec![]; if let Some(i) = p.object("projectors") { ids.push(i); } for k in 1..10 { if let Some(i) = p.object(&format!("projectors_{k}")) { ids.push(i); } } if ids.is_empty() { return Ok(m.clone()); }
    let (ax, ay) = (p.f32("aspect_x").max(1e-6), p.f32("aspect_y").max(1e-6)); let (sx, sy) = (p.f32("scale_x").max(1e-6), p.f32("scale_y").max(1e-6)); let own = ctx.own_matrix(); let doc = ctx.document();
    let views: Vec<(Mat4, Vec3, Option<(f32, f32)>)> = ids.iter().map(|&i| { let w = ctx.object_matrix(i); let cam = doc.and_then(|d| match d.objects.get(i)?.data { ObjectData::Camera(c) => d.cameras.get(c), _ => None }).map(|c| if c.props.str("type") == "ORTHO" { (0.0, c.props.f32("ortho_scale")) } else { (c.props.f32("lens") / c.props.f32("sensor_width").max(1e-6), 0.0) }); (w.inverse() * own, (own.inverse() * w).transform_vector3(Vec3::Z).normalize_or_zero(), cam) }).collect();
    let fnorm = m.face_normals(); let mut o = m.clone(); let Some(Attribute { data: AttrData::Float2(q), .. }) = o.attributes.get_mut(&name) else { return Ok(m.clone()) };
    for f in 0..m.faces_len() { let mut best = 0; let mut d = f32::MIN; for (i, v) in views.iter().enumerate() { let x = v.1.dot(fnorm[f]); if x > d { d = x; best = i; } } let (t, _, cam) = &views[best];
        for c in m.face(f) { let k = t.transform_point3(m.positions[m.corner_vert[c] as usize]);
            q[c] = match cam { None => Vec2::new(k.x, k.y) * 0.5 + 0.5, Some((lens, size)) => { let s = if *size > 0.0 { 1.0 / size } else { lens / (-k.z).max(1e-6) }; let big = ax.max(ay); Vec2::new(k.x * s * big / ax / sx + 0.5, k.y * s * big / ay / sy + 0.5) } }; } }
    Ok(o)
}

/// Where a mapped element takes its data from: elements of the source and their shares.
fn transfer_points(src: &Mesh, pts: &[Vec3], dirs: &[Vec3], how: &str, max: f32) -> Vec<Mix> {
    let near = |a: Vec3, b: Vec3| a.distance(b) <= max; let one = |v: u32| Mix::from_slice(&[(v, 1.0)]);
    let bvh = (how.starts_with("POLY")).then(|| Bvh::new(src)); let kd = (how == "NEAREST").then(|| KdTree::new(&src.positions));
    let wires = how.starts_with("EDGE").then(|| { let q: Vec<Vec3> = src.edges.iter().flat_map(|e| { let (a, b) = (src.positions[e[0] as usize], src.positions[e[1] as usize]); [a, b, b] }).collect(); Bvh::from_tris(&q, &(0..src.edges_len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect::<Vec<_>>()) });
    pts.par_iter().zip(dirs).with_min_len(256).map(|(&p, &n)| match how {
        "NEAREST" => kd.as_ref().and_then(|k| k.nearest(p)).filter(|x| x.1 <= max).map_or(Mix::new(), |x| one(x.0)),
        "EDGE_NEAREST" | "EDGEINTERP_NEAREST" => { let Some(h) = wires.as_ref().and_then(|w| w.nearest(p, max)) else { return Mix::new() }; let [a, b] = src.edges[h.tri as usize]; let (x, y) = (src.positions[a as usize], src.positions[b as usize]); let d = y - x; let t = ((p - x).dot(d) / d.length_squared().max(1e-20)).clamp(0.0, 1.0); if how == "EDGE_NEAREST" { one(if x.distance_squared(p) <= y.distance_squared(p) { a } else { b }) } else { Mix::from_slice(&[(a, 1.0 - t), (b, t)]) } }
        _ => { let b = bvh.as_ref(); let h = if how.ends_with("NORPROJ") { let (f, g) = (b.and_then(|b| b.ray_cast(p, n, max)), b.and_then(|b| b.ray_cast(p, -n, max))); match (f, g) { (Some(f), Some(g)) => Some(if g.distance < f.distance { g } else { f }), (f, g) => f.or(g) } } else { b.and_then(|b| b.nearest(p, max)) };
            let Some(h) = h else { return Mix::new() }; if !near(h.position, p) { return Mix::new(); } let v = src.face_verts(h.face as usize); if how == "POLY_NEAREST" { let q = v.iter().copied().min_by(|&a, &b| src.positions[a as usize].distance_squared(p).total_cmp(&src.positions[b as usize].distance_squared(p))).unwrap_or(0); return one(q); }
            let ring: Vec<Vec3> = v.iter().map(|&i| src.positions[i as usize]).collect(); v.iter().copied().zip(crate::deform::mean_value(h.position, &ring, h.normal)).collect() }
    }).collect()
}
/// The same for face corners: which corner of the source, or shares of one face's corners.
fn transfer_corners(src: &Mesh, m: &Mesh, to_src: &Mat4, normals: &[Vec3], how: &str, max: f32) -> Vec<Mix> {
    let face = m.corner_faces(); let fnorm = m.face_normals(); let turn = Mat3::from_mat4(*to_src); let sn = src.corner_normals(); let sf = src.face_normals(); let vc = vert_corners(src); let sface = src.corner_faces(); let p = |c: usize| to_src.transform_point3(m.positions[m.corner_vert[c] as usize]);
    let bvh = Bvh::new(src); let kd = KdTree::new(&src.positions);
    (0..m.corners_len()).into_par_iter().with_min_len(256).map(|c| {
        let q = p(c); match how {
            "NEAREST_NORMAL" | "NEAREST_POLYNOR" => { let Some((v, d)) = kd.nearest(q) else { return Mix::new() }; if d > max { return Mix::new(); } let n = (turn * if how == "NEAREST_NORMAL" { normals[c] } else { fnorm[face[c] as usize] }).normalize_or_zero(); let mut best = (f32::MIN, NONE); for &k in vc.get(v as usize) { let x = if how == "NEAREST_NORMAL" { sn[k as usize] } else { sf[sface[k as usize] as usize] }.dot(n); if x > best.0 + 1e-6 { best = (x, k); } } if best.1 == NONE { Mix::new() } else { Mix::from_slice(&[(best.1, 1.0)]) } }
            _ => { let h = if how == "POLYINTERP_LNORPROJ" { let n = (turn * normals[c]).normalize_or_zero(); let (f, g) = (bvh.ray_cast(q, n, max), bvh.ray_cast(q, -n, max)); match (f, g) { (Some(f), Some(g)) => Some(if g.distance < f.distance { g } else { f }), (f, g) => f.or(g) } } else { bvh.nearest(q, max) };
                let Some(h) = h else { return Mix::new() }; let r = src.face(h.face as usize); if how == "NEAREST_POLY" { let k = r.clone().min_by(|&a, &b| src.positions[src.corner_vert[a] as usize].distance_squared(q).total_cmp(&src.positions[src.corner_vert[b] as usize].distance_squared(q))).unwrap_or(r.start); return Mix::from_slice(&[(k as u32, 1.0)]); }
                let ring: Vec<Vec3> = r.clone().map(|k| src.positions[src.corner_vert[k] as usize]).collect(); r.map(|k| k as u32).zip(crate::deform::mean_value(h.position, &ring, h.normal)).collect() }
        }
    }).collect()
}
fn mix_value(mode: &str, a: f32, b: f32, k: f32) -> f32 { let r = match mode { "ADD" => a + b, "SUB" => a - b, "MUL" => a * b, "ABOVE_THRESHOLD" => return if a >= k { b } else { a }, "BELOW_THRESHOLD" => return if a <= k { b } else { a }, _ => b }; a + (r - a) * k }

/// Copies data from another mesh: groups, bevel weights, creases, marks, normals, UV maps, colours. Layers the destination lacks are not made: in Blender that is a separate step too.
pub fn data_transfer(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(id) = p.object("object") else { return Ok(m.clone()) }; let (src, mat) = ctx.object_mesh(id)?; let mut out = m.clone(); let to_src = if p.bool("use_object_transform") { mat.inverse() } else { Mat4::IDENTITY };
    let max = if p.bool("use_max_distance") { p.f32("max_distance") } else { f32::INFINITY }; let (mode, fac) = (p.str("mix_mode"), p.f32("mix_factor")); let w = group_of(m, p); let share = |v: u32| fac * w.as_ref().map_or(1.0, |w| w[v as usize]); let turn = Mat3::from_mat4(to_src);
    let topo = |n: usize, k: usize, what: &str| -> Result<Vec<Mix>> { if n == k { Ok((0..n as u32).map(|i| Mix::from_slice(&[(i, 1.0)])).collect()) } else { Err(XenError::invalid(format!("DATA_TRANSFER by topology: {what} numbers differ, {k} and {n}"))) } };
    let floats = |out: &mut Mesh, name: &str, d: Domain, map: &[Mix], at: &dyn Fn(usize) -> f32| -> Result<()> {
        // Like Blender, only layers that the destination already has are written.
        let Some(s) = src.attr(name) else { return Ok(()) }; if out.attr(name).is_none_or(|a| a.domain != d) { return Ok(()); } let mixed = s.data.mix(map); let n = map.len(); let has = |i: usize| !map[i].is_empty();
        match mixed { AttrData::Float(v) => { let mut o = out.floats(name, d).map(|v| v.to_vec()).unwrap_or_else(|| vec![0.0; n]); for i in 0..n { if has(i) { o[i] = mix_value(mode, o[i], v[i], at(i)); } } out.set_attr(name, d, AttrData::Float(o)) }
            AttrData::Bool(v) => { let mut o = out.bools(name, d).map(|v| v.to_vec()).unwrap_or_else(|| vec![false; n]); for i in 0..n { if has(i) { o[i] = mix_value(mode, o[i] as u8 as f32, v[i] as u8 as f32, at(i)) >= 0.5; } } out.set_attr(name, d, AttrData::Bool(o)) } _ => Ok(()) }
    };
    if p.bool("use_vert_data") && !p.flags("data_types_verts").is_empty() {
        let pts: Vec<Vec3> = m.positions.iter().map(|q| to_src.transform_point3(*q)).collect(); let how = p.str("vert_mapping"); let map = if how == "TOPOLOGY" { topo(m.verts_len(), src.verts_len(), "vertex")? } else { let n: Vec<Vec3> = m.vertex_normals().iter().map(|n| (turn * *n).normalize_or_zero()).collect(); transfer_points(&src, &pts, &n, how, max) };
        for t in p.flags("data_types_verts") { match t {
            "BEVEL_WEIGHT_VERT" => floats(&mut out, "bevel_weight_vert", Domain::Point, &map, &|i| share(i as u32))?,
            "VGROUP_WEIGHTS" => {
                let mixed = mix_weights(&src.weights, &Src::Mix(map.clone())); if src.weights.is_empty() { continue; } let ids: Vec<Option<u16>> = src.vertex_groups.iter().map(|n| group_index(&out, n)).collect(); out.weights.resize(m.verts_len(), Default::default());
                for (v, l) in mixed.iter().enumerate() { if map[v].is_empty() { continue; } for (g, id) in ids.iter().enumerate() { let Some(id) = id else { continue }; let new = l.iter().find(|x| x.0 as usize == g).map(|x| x.1); let old = out.weights[v].iter().find(|x| x.0 == *id).map(|x| x.1); if new.is_none() && old.is_none() { continue; } set_weight(&mut out.weights[v], *id, Some(mix_value(mode, old.unwrap_or(0.0), new.unwrap_or(0.0), share(v as u32)).clamp(0.0, 1.0))); } }
            }
            "COLOR_VERTEX" => { let names: Vec<String> = src.attributes.iter().filter(|(_, a)| a.domain == Domain::Point && matches!(a.data, AttrData::Color(_) | AttrData::ByteColor(_))).map(|a| a.0.clone()).collect(); for n in names { copy_whole(&mut out, &src, &n, Domain::Point, &map)?; } }
            t => return Err(XenError::unsupported(format!("DATA_TRANSFER of {t}"))),
        } }
    }
    if p.bool("use_edge_data") && !p.flags("data_types_edges").is_empty() {
        let how = p.str("edge_mapping"); let mid = |m: &Mesh, e: usize| (m.positions[m.edges[e][0] as usize] + m.positions[m.edges[e][1] as usize]) * 0.5;
        let map: Vec<Mix> = match how {
            "TOPOLOGY" => topo(m.edges_len(), src.edges_len(), "edge")?,
            // The two nearest vertices' edge that fits best, by the distance of its ends.
            "VERT_NEAREST" => { let kd = KdTree::new(&src.positions); let ve = vert_edges(&src); (0..m.edges_len()).into_par_iter().map(|e| { let [a, b] = m.edges[e].map(|v| to_src.transform_point3(m.positions[v as usize])); let mut best = (f32::INFINITY, NONE); for (x, y) in [(a, b), (b, a)] { if let Some((v, d)) = kd.nearest(x) && d <= max { for &k in ve.get(v as usize) { let o = src.edges[k as usize][0] ^ src.edges[k as usize][1] ^ v; let t = d + src.positions[o as usize].distance(y); if t < best.0 { best = (t, k); } } } } if best.1 == NONE { Mix::new() } else { Mix::from_slice(&[(best.1, 1.0)]) } }).collect() }
            "NEAREST" => { let q: Vec<Vec3> = src.edges.iter().flat_map(|e| { let (a, b) = (src.positions[e[0] as usize], src.positions[e[1] as usize]); [a, b, b] }).collect(); let b = Bvh::from_tris(&q, &(0..src.edges_len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect::<Vec<_>>()); (0..m.edges_len()).into_par_iter().map(|e| b.nearest(to_src.transform_point3(mid(m, e)), max).map_or(Mix::new(), |h| Mix::from_slice(&[(h.tri, 1.0)]))).collect() }
            "POLY_NEAREST" => { let b = Bvh::new(&src); (0..m.edges_len()).into_par_iter().map(|e| { let q = to_src.transform_point3(mid(m, e)); let Some(h) = b.nearest(q, max) else { return Mix::new() }; let k = src.face(h.face as usize).map(|c| src.corner_edge[c]).min_by(|&x, &y| mid(&src, x as usize).distance_squared(q).total_cmp(&mid(&src, y as usize).distance_squared(q))); k.map_or(Mix::new(), |k| Mix::from_slice(&[(k, 1.0)])) }).collect() }
            k => return Err(XenError::unsupported(format!("DATA_TRANSFER edge_mapping {k}"))),
        };
        let at = |e: usize| m.edges[e].iter().map(|&v| share(v)).sum::<f32>() * 0.5;
        for t in p.flags("data_types_edges") { let n = match t { "SHARP_EDGE" => "sharp_edge", "SEAM" => "uv_seam", "CREASE" => "crease_edge", "BEVEL_WEIGHT_EDGE" => "bevel_weight_edge", t => return Err(XenError::unsupported(format!("DATA_TRANSFER of {t}"))) }; floats(&mut out, n, Domain::Edge, &map, &at)?; }
    }
    if p.bool("use_poly_data") && !p.flags("data_types_polys").is_empty() {
        let how = p.str("poly_mapping"); let n = m.face_normals(); let b = Bvh::new(&src); let sn = src.face_normals();
        let map: Vec<Mix> = if how == "TOPOLOGY" { topo(m.faces_len(), src.faces_len(), "face")? } else { (0..m.faces_len()).into_par_iter().map(|f| { let q = to_src.transform_point3(m.face_center(f)); let d = (turn * n[f]).normalize_or_zero(); let hit = match how {
            "NORMAL" => { let v: Vec<u32> = b.nearest_range(q, max.min(1e9)).iter().map(|h| h.face).collect(); v.into_iter().max_by(|&x, &y| sn[x as usize].dot(d).total_cmp(&sn[y as usize].dot(d))) }
            "POLYINTERP_PNORPROJ" => { let (x, y) = (b.ray_cast(q, d, max), b.ray_cast(q, -d, max)); match (x, y) { (Some(x), Some(y)) => Some(if y.distance < x.distance { y.face } else { x.face }), (x, y) => x.or(y).map(|h| h.face) } }
            _ => b.nearest(q, max).map(|h| h.face) }; hit.map_or(Mix::new(), |f| Mix::from_slice(&[(f, 1.0)])) }).collect() };
        for t in p.flags("data_types_polys") { if t != "SMOOTH" { return Err(XenError::unsupported(format!("DATA_TRANSFER of {t}"))); }
            if src.attr("sharp_face").is_none() { let mut o = out.bools("sharp_face", Domain::Face).map(|v| v.to_vec()).unwrap_or_else(|| vec![false; m.faces_len()]); for (x, k) in o.iter_mut().zip(&map) { if !k.is_empty() { *x = false; } } out.set_attr("sharp_face", Domain::Face, AttrData::Bool(o))?; } else { if out.attr("sharp_face").is_none() { out.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![false; m.faces_len()]))?; } floats(&mut out, "sharp_face", Domain::Face, &map, &|f| m.face_verts(f).iter().map(|&v| share(v)).sum::<f32>() / m.face(f).len() as f32)?; } }
    }
    if p.bool("use_loop_data") && !p.flags("data_types_loops").is_empty() {
        let how = p.str("loop_mapping"); let own = m.corner_normals(); let map = if how == "TOPOLOGY" { topo(m.corners_len(), src.corners_len(), "corner")? } else { transfer_corners(&src, m, &to_src, &own, how, max) };
        for t in p.flags("data_types_loops") { match t {
            "CUSTOM_NORMAL" => {
                let sn = src.corner_normals(); let back = Mat3::from_mat4(to_src).transpose(); // Normals go back by the inverse transpose of the way there.
                let n: Vec<Vec3> = (0..m.corners_len()).map(|c| { if map[c].is_empty() { return own[c]; } let x = (back * map[c].iter().fold(Vec3::ZERO, |a, &(i, k)| a + sn[i as usize] * k)).normalize_or(own[c]); let k = share(m.corner_vert[c]); let a = own[c]; let to = match mode { "ADD" => a + x, "SUB" => a - x, "MUL" => a * x, _ => x }.normalize_or(a); if k >= 1.0 { to } else { (a + (to - a) * k).normalize_or(a) } }).collect();
                out.set_attr("custom_normal", Domain::Corner, AttrData::Float3(n))?;
            }
            "UV" => for n in &src.uv_maps { let Some(s) = src.attr(n) else { continue }; let AttrData::Float2(v) = s.data.mix(&map) else { continue }; let mut o = match out.uv(n) { Some(o) => o.to_vec(), None => continue }; for c in 0..o.len() { if !map[c].is_empty() { let k = share(m.corner_vert[c]); o[c] = o[c].lerp(v[c], k); } } out.set_uv(n, o)?; },
            "COLOR_CORNER" => { let names: Vec<String> = src.attributes.iter().filter(|(_, a)| a.domain == Domain::Corner && matches!(a.data, AttrData::Color(_) | AttrData::ByteColor(_))).map(|a| a.0.clone()).collect(); for n in names { copy_whole(&mut out, &src, &n, Domain::Corner, &map)?; } }
            t => return Err(XenError::unsupported(format!("DATA_TRANSFER of {t}"))),
        } }
    }
    Ok(out)
}
/// Replaces an attribute by the mapped one.
fn copy_whole(out: &mut Mesh, src: &Mesh, name: &str, d: Domain, map: &[Mix]) -> Result<()> { let Some(a) = src.attr(name) else { return Ok(()) }; if out.attr(name).is_none_or(|x| x.domain != d) { return Ok(()); } out.set_attr(name, d, a.data.mix(map)) }
