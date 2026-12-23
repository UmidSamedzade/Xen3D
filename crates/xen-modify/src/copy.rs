//! Modifiers that copy a mesh or join its vertices: mirror, array, screw, weld, triangulate. Orders of vertices, edges and faces are Blender's.
use crate::{ModCtx, util::*}; use xen_core::{AttrData, Domain, Mat3, Mat4, Mesh, PropBag, Quat, Result, Vec2, Vec3, XenError}; use xen_mesh::{ops, query::KdTree};

/// The name of the other side: "arm.L" and "arm.R", "LeftArm" and "RightArm"; None if the name has no side.
fn other_side(n: &str) -> Option<String> {
    let b = n.as_bytes(); let swap = |c: u8| match c { b'L' => Some('R'), b'R' => Some('L'), b'l' => Some('r'), b'r' => Some('l'), _ => None };
    // A trailing number such as ".001" stays behind the side.
    let (stem, num) = match n.rfind('.') { Some(i) if i + 1 < n.len() && b[i + 1..].iter().all(|c| c.is_ascii_digit()) => n.split_at(i), _ => (n, "") }; let s = stem.as_bytes(); let k = s.len(); let sep = |c: u8| matches!(c, b'.' | b'_' | b'-' | b' ');
    if k > 2 && sep(s[k - 2]) && let Some(c) = swap(s[k - 1]) { return Some(format!("{}{c}{num}", &stem[..k - 1])); }
    if k > 2 && sep(s[1]) && let Some(c) = swap(s[0]) { return Some(format!("{c}{}{num}", &stem[1..])); }
    for (a, b) in [("left", "right"), ("Left", "Right"), ("LEFT", "RIGHT")] { for (x, y) in [(a, b), (b, a)] { if stem.len() > x.len() { if let Some(r) = stem.strip_prefix(x) { return Some(format!("{y}{r}{num}")); } if let Some(r) = stem.strip_suffix(x) { return Some(format!("{r}{y}{num}")); } } } }
    None
}
/// `m` followed by `copies` transformed copies; those with `turn` have their faces turned round, the first corner staying first.
fn repeat(m: &Mesh, copies: &[Mat4], turn: bool) -> Mesh {
    let (nv, ne, nf, nc) = (m.verts_len(), m.edges_len(), m.faces_len(), m.corners_len()); let k = copies.len() + 1; let rep = |n: usize| (0..k).flat_map(|_| 0..n as u32).collect::<Vec<u32>>();
    let mut positions = m.positions.clone(); positions.reserve(nv * copies.len()); for t in copies { positions.extend(m.positions.iter().map(|p| t.transform_point3(*p))); }
    let mut cs: Vec<u32> = (0..nc as u32).collect(); cs.reserve(nc * copies.len()); for _ in copies { if turn { for f in 0..nf { let r = m.face(f); cs.push(r.start as u32); cs.extend((r.start + 1..r.end).rev().map(|c| c as u32)); } } else { cs.extend(0..nc as u32); } }
    // The edge after a corner is, once turned, the one before it.
    let corner_edge: Vec<u32> = if !turn { cs.iter().enumerate().map(|(i, &c)| m.corner_edge[c as usize] + (i / nc.max(1) * ne) as u32).collect() } else {
        let mut v = m.corner_edge.clone(); for i in 1..k { for f in 0..nf { v.extend(m.face(f).rev().map(|c| m.corner_edge[c] + (i * ne) as u32)); } } v };
    let mut offsets = m.face_offsets.clone(); if offsets.is_empty() { offsets.push(0); } for i in 1..k { offsets.extend(m.face_offsets.iter().skip(1).map(|o| o + (i * nc) as u32)); }
    let mut o = assemble(m, Parts { positions, verts: Src::One(rep(nv)), edges: (0..k).flat_map(|i| m.edges.iter().map(move |e| e.map(|v| v + (i * nv) as u32))).collect(), edge_src: rep(ne), offsets, corner_vert: cs.iter().enumerate().map(|(i, &c)| m.corner_vert[c as usize] + (i / nc.max(1) * nv) as u32).collect(), corners: Src::One(cs), faces: rep(nf), corner_edge: Some(corner_edge) });
    if let Some(n) = o.vec3s("custom_normal", Domain::Corner) { let mut n = n.to_vec(); for (i, t) in copies.iter().enumerate() { let l = Mat3::from_mat4(*t); let t = l.inverse().transpose() * if turn { 1.0 } else { l.determinant().signum() }; for x in &mut n[(i + 1) * nc..(i + 2) * nc] { *x = (t * *x).normalize_or_zero(); } } let _ = o.set_attr("custom_normal", Domain::Corner, AttrData::Float3(n)); }
    o
}
fn each_uv(o: &mut Mesh, from: usize, f: impl Fn(usize, Vec2) -> Vec2) -> Result<()> { for n in o.uv_maps.clone() { if let Some(uv) = o.uv(&n) { let mut uv = uv.to_vec(); for (c, x) in uv.iter_mut().enumerate().skip(from) { *x = f(c, *x); } o.set_uv(&n, uv)?; } } Ok(()) }

pub fn mirror(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let (axes, cut, side) = (flags3(p, "use_axis"), flags3(p, "use_bisect_axis"), flags3(p, "use_bisect_flip_axis")); let to = p.object("mirror_object").map(|o| ctx.object_matrix(o).inverse() * ctx.own_matrix()); let back = to.map(|t| t.inverse());
    let (mu, mv) = (p.bool("use_mirror_u"), p.bool("use_mirror_v")); let udim = p.bool("use_mirror_udim"); let shift = Vec2::new(p.f32("offset_u"), p.f32("offset_v")); let about = Vec2::new(p.f32("mirror_offset_u"), p.f32("mirror_offset_v")); let mut o = m.clone();
    for a in 0..3 {
        if !axes[a] { continue; } let mut s = Vec3::ONE; s[a] = -1.0; let mut t = Mat4::from_scale(s); if let (Some(to), Some(back)) = (to, back) { t = back * t * to; }
        if cut[a] {
            let (mut co, mut no) = (Vec3::ZERO, Vec3::AXES[a]); if let (Some(to), Some(back)) = (to, back) { co = back.transform_point3(co); no = Mat3::from_mat4(to).transpose() * no; no = no.normalize_or(Vec3::AXES[a]); }
            ops::bisect_plane(&mut o, co, no, !side[a], side[a], p.f32("bisect_threshold"))?;
        }
        let (nv, nc) = (o.verts_len(), o.corners_len()); let mut r = repeat(&o, &[t], true);
        if mu || mv || shift != Vec2::ZERO { each_uv(&mut r, nc, |_, uv| { let f = |x: f32, on: bool, k: f32| if !on { x } else if udim { let b = x.floor(); b + 1.0 - (x - b) + k } else { 1.0 - x + k }; Vec2::new(f(uv.x, mu, about.x), f(uv.y, mv, about.y)) + shift })?; }
        if p.bool("use_mirror_vertex_groups") && !r.weights.is_empty() {
            let swap: Vec<u16> = r.vertex_groups.iter().enumerate().map(|(i, n)| other_side(n).and_then(|n| r.vertex_groups.iter().position(|x| *x == n)).unwrap_or(i) as u16).collect();
            if swap.iter().enumerate().any(|(i, s)| i != *s as usize) { for w in &mut r.weights[nv..] { for x in w.iter_mut() { x.0 = swap[x.0 as usize]; } w.sort_by_key(|x| x.0); } }
        }
        if p.bool("use_mirror_merge") {
            let d = p.f32("merge_threshold"); let mut to: Vec<u32> = (0..2 * nv as u32).collect(); let mut any = false;
            for v in 0..nv { if r.positions[v].distance(r.positions[v + nv]) <= d { to[v + nv] = v as u32; any = true; let q = (r.positions[v] + r.positions[v + nv]) * 0.5; r.positions[v] = q; r.positions[v + nv] = q; } }
            if any { r = merge(&r, &to); }
        }
        o = r;
    }
    Ok(o)
}

/// Each vertex of `b` onto the nearest of `a` within `d`.
fn pairs(a: &[Vec3], b: &[Vec3], d: f32) -> Vec<Option<u32>> { let kd = KdTree::new(a); b.iter().map(|q| kd.nearest(*q).filter(|h| h.1 <= d).map(|h| h.0)).collect() }

pub fn array(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some((lo, hi)) = m.bounds() else { return Ok(m.clone()) }; let mut d = Vec3::ZERO;
    if p.bool("use_relative_offset") { d += (hi - lo) * Vec3::from(p.floats::<3>("relative_offset_displace")); } if p.bool("use_constant_offset") { d += Vec3::from(p.floats::<3>("constant_offset_displace")); }
    let mut step = Mat4::from_translation(d); if p.bool("use_object_offset") && let Some(id) = p.object("offset_object") { step *= ctx.own_matrix().inverse() * ctx.object_matrix(id); }
    let length = match p.str("fit_type") {
        "FIT_LENGTH" => Some(p.f32("fit_length")),
        "FIT_CURVE" => Some(match p.object("curve") { None => 0.0, Some(id) => crate::deform::curve_length(ctx, id)? }), _ => None
    };
    let n = match length { None => p.i32("count").max(1) as usize, Some(l) => { let s = step.w_axis.truncate().length(); if s > 1e-6 { ((l + 1e-6) / s).max(0.0) as usize + 1 } else { 1 } } };
    if n.saturating_mul(m.corners_len().max(m.verts_len())) > 1_000_000_000 { return Err(XenError::invalid(format!("{n} copies of '{}' are too many", m.name))); }
    let mut at = vec![]; let mut t = Mat4::IDENTITY; for _ in 1..n { t = step * t; at.push(t); }
    let turn = step.determinant() < 0.0; let nv = m.verts_len(); let nc = m.corners_len(); let mut o = repeat(m, &at, false); if turn { let nf = m.faces_len(); let w: Vec<bool> = (0..o.faces_len()).map(|f| f / nf.max(1) % 2 == 1).collect(); o.flip_faces(Some(&w)); }
    let shift = Vec2::new(p.f32("offset_u"), p.f32("offset_v")); if shift != Vec2::ZERO { each_uv(&mut o, nc, |c, uv| uv + shift * (c / nc) as f32)?; }
    let join = p.bool("use_merge_vertices"); let dist = p.f32("merge_threshold"); let mut to: Vec<u32> = (0..o.verts_len() as u32).collect();
    if join {
        let mut map: Vec<Option<u32>> = vec![]; let rigid = !p.bool("use_object_offset");
        for i in 1..n { if i == 1 || !rigid { map = pairs(&o.positions[(i - 1) * nv..i * nv], &o.positions[i * nv..(i + 1) * nv], dist); } for (v, h) in map.iter().enumerate() { if let Some(h) = h { to[i * nv + v] = ((i - 1) * nv) as u32 + h; } } }
        // The ring's end meets its start.
        if p.bool("use_merge_vertices_cap") && n > 1 { let l = (n - 1) * nv; for (v, h) in pairs(&o.positions[..nv], &o.positions[l..], dist).into_iter().enumerate() { if let Some(h) = h && to[l + v] == (l + v) as u32 { to[l + v] = h; } } }
    }
    for (name, first) in [("start_cap", true), ("end_cap", false)] {
        let Some(id) = p.object(name) else { continue }; let (cap, _) = ctx.object_mesh(id)?; let mut cap = (*cap).clone(); cap.transform(&if first { step.inverse() } else { step * at.last().copied().unwrap_or(Mat4::IDENTITY) });
        let b = o.verts_len(); let s = if first { 0 } else { (n - 1) * nv }; o.append(&cap); to.extend(b as u32..o.verts_len() as u32); if join { for (v, h) in pairs(&o.positions[s..s + nv], &cap.positions, dist).into_iter().enumerate() { if let Some(h) = h { to[b + v] = s as u32 + h; } } }
    }
    Ok(if to.iter().enumerate().any(|(i, t)| i != *t as usize) { merge(&o, &to) } else { o })
}

pub fn weld(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    let d = p.f32("merge_threshold").max(0.0); let on: Option<Vec<u32>> = group_of(m, p).map(|w| (0..w.len() as u32).filter(|v| w[*v as usize] > 0.0).collect()); let n = m.verts_len();
    fn root(t: &[u32], mut v: u32) -> u32 { while t[v as usize] != v { v = t[v as usize]; } v }
    let to: Vec<u32> = if p.str("mode") != "CONNECTED" { ops::find_doubles(m, on.as_deref(), d) } else {
        // Edge by edge in their order; a group stands at the mean of its points.
        let ok: Option<Vec<bool>> = on.map(|l| { let mut b = vec![false; n]; for v in l { b[v as usize] = true; } b }); let mut to: Vec<u32> = (0..n as u32).collect(); let mut at: Vec<(Vec3, f32)> = m.positions.iter().map(|p| (*p, 1.0)).collect();
        let sides = m.edge_corners(); let loose = p.bool("loose_edges");
        for (i, e) in m.edges.iter().enumerate() {
            if (loose && sides[i].1 > 0) || ok.as_ref().is_some_and(|b| !b[e[0] as usize] || !b[e[1] as usize]) { continue; } let (a, b) = (root(&to, e[0]), root(&to, e[1])); if a == b { continue; } let (a, b) = (a.min(b), a.max(b)); let ((p, k), (q, l)) = (at[a as usize], at[b as usize]);
            if p.distance(q) <= d { to[b as usize] = a; at[a as usize] = ((p * k + q * l) / (k + l), k + l); }
        }
        to
    };
    let root: Vec<u32> = (0..n as u32).map(|v| root(&to, v)).collect(); if root.iter().enumerate().all(|(i, r)| i == *r as usize) { return Ok(m.clone()); }
    // What is left stands at the mean of what became it, and so does its data.
    let mut mix: Vec<Mix> = vec![Mix::new(); n]; for (v, r) in root.iter().enumerate() { mix[*r as usize].push((v as u32, 1.0)); } for (v, x) in mix.iter_mut().enumerate() { if x.is_empty() { x.push((v as u32, 1.0)); } let k = 1.0 / x.len() as f32; for y in x.iter_mut() { y.1 = k; } }
    let mut o = m.clone(); let src = Src::Mix(mix); if let AttrData::Float3(p) = src.pull(&AttrData::Float3(m.positions.clone())) { o.positions = p; } for a in o.attributes.values_mut() { if a.domain == Domain::Point { a.data = src.pull(&a.data); } } if !o.weights.is_empty() { o.weights = mix_weights(&m.weights, &src); }
    ops::weld(&mut o, &root)?; Ok(o)
}

pub fn triangulate(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    let quad = match p.str("quad_method") { "BEAUTY" => ops::QuadMethod::Beauty, "FIXED" => ops::QuadMethod::Fixed, "FIXED_ALTERNATE" => ops::QuadMethod::Alternate, "LONGEST_DIAGONAL" => ops::QuadMethod::LongEdge, _ => ops::QuadMethod::ShortEdge }; let ngon = if p.str("ngon_method") == "CLIP" { ops::NgonMethod::EarClip } else { ops::NgonMethod::Beauty };
    let least = p.i32("min_vertices").max(4) as usize; let which: Option<Vec<u32>> = (least > 4).then(|| (0..m.faces_len() as u32).filter(|f| m.face(*f as usize).len() >= least).collect()); let mut o = m.clone();
    if !p.bool("keep_custom_normals") { o.attributes.shift_remove("custom_normal"); } ops::triangulate(&mut o, which.as_deref(), quad, ngon)?;
    // One triangle takes the old face's place, the first of a quad and the last of a larger face; the others follow after all faces.
    let (mut keep, mut rest) = (Vec::with_capacity(m.faces_len()), vec![]); let mut at = 0u32;
    for f in 0..m.faces_len() { let n = m.face(f).len(); let k = if n < least || n < 4 { 1 } else { n as u32 - 2 }; let own = if k > 2 { at + k - 1 } else { at }; keep.push(own); rest.extend((at..at + k).filter(|x| *x != own)); at += k; }
    if at as usize != o.faces_len() || rest.is_empty() { return Ok(o); } keep.extend(rest); Ok(order_faces(&o, keep))
}
/// The mesh with its faces in another order.
fn order_faces(m: &Mesh, order: Vec<u32>) -> Mesh {
    let cs: Vec<u32> = order.iter().flat_map(|&f| m.face(f as usize)).map(|c| c as u32).collect(); let mut offsets = Vec::with_capacity(order.len() + 1); offsets.push(0); for &f in &order { offsets.push(offsets[offsets.len() - 1] + m.face(f as usize).len() as u32); }
    let mut o = m.clone(); o.corner_vert = cs.iter().map(|&c| m.corner_vert[c as usize]).collect(); o.corner_edge = cs.iter().map(|&c| m.corner_edge[c as usize]).collect(); o.face_offsets = offsets;
    for a in o.attributes.values_mut() { match a.domain { Domain::Face => a.data = a.data.gather(&order), Domain::Corner => a.data = a.data.gather(&cs), _ => {} } } o
}

pub fn screw(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let nv = m.verts_len(); if nv == 0 { return Ok(m.clone()); } let ax = match p.str("axis") { "X" => 0, "Y" => 1, _ => 2 }; let steps = p.i32(if ctx.render() { "render_steps" } else { "steps" }).max(1) as usize; let iter = p.i32("iterations").max(1) as usize;
    if (p.bool("use_stretch_u") || p.bool("use_stretch_v")) && !m.uv_maps.is_empty() { return Err(XenError::unsupported("SCREW stretching UVs (use_stretch_u, use_stretch_v)")); }
    let (mut angle, mut rise) = (p.f32("angle"), p.f32("screw_offset")); let (mut c, mut dir) = (Vec3::ZERO, Vec3::AXES[ax]);
    if let Some(id) = p.object("object") { let t = ctx.own_matrix().inverse() * ctx.object_matrix(id); c = t.transform_point3(Vec3::ZERO); dir = t.transform_vector3(dir).normalize_or(dir); if p.bool("use_object_screw_offset") { let q = c - dir * c.dot(dir); rise = (c - q).dot(dir); angle = angle.abs(); } }
    let total = steps * iter; let round = iter == 1 && rise == 0.0 && (angle.abs() - std::f32::consts::TAU).abs() < 1e-4 && steps > 2; let rings = if round { total } else { total + 1 };
    if rings.saturating_mul(nv.max(m.edges_len())) > 500_000_000 { return Err(XenError::invalid(format!("{rings} steps of '{}' are too many", m.name))); }
    let turn = |k: usize| { let t = k as f32 / steps as f32; let q = Quat::from_axis_angle(dir, angle * t); move |v: Vec3| c + q * (v - c) + dir * (rise * t) };
    // Each edge runs the way the last face that uses it walks it.
    let mut edges = m.edges.clone(); let mut from: Vec<Option<(u32, u32, u32)>> = vec![None; edges.len()]; for f in 0..m.faces_len() { let r = m.face(f); for a in r.clone() { let b = if a + 1 == r.end { r.start } else { a + 1 }; let e = m.corner_edge[a] as usize; edges[e] = [m.corner_vert[a], m.corner_vert[b]]; from[e] = Some((f as u32, a as u32, b as u32)); } }
    let mut flip = vec![p.bool("use_normal_flip"); edges.len()];
    if p.bool("use_normal_calculate") && m.faces_len() == 0 {
        // Edges of a chain run one way, so that faces look away from the axis.
        let ve = vert_edges(m); let far = |v: u32| { let d = m.positions[v as usize] - c; (d - dir * d.dot(dir)).length_squared() }; let mut seen = vec![false; edges.len()];
        for s in 0..edges.len() {
            if seen[s] { continue; } seen[s] = true; let mut chain = vec![s]; let mut i = 0;
            while i < chain.len() { let e = chain[i]; i += 1; for (k, v) in edges[e].into_iter().enumerate() { let l = ve.get(v as usize); if l.len() != 2 { continue; } for &x in l { let x = x as usize; if seen[x] { continue; } seen[x] = true; if edges[x][1 - k] != v { edges[x].reverse(); } chain.push(x); } } }
            // Which way the farthest point's edges run along the axis decides; a face made of (a, b) looks outward if b lies lower.
            let top = chain.iter().flat_map(|&e| edges[e]).fold(edges[s][0], |a, b| if far(b) > far(a) { b } else { a }); let up: f32 = chain.iter().filter(|&&e| edges[e].contains(&top)).map(|&e| (m.positions[edges[e][1] as usize] - m.positions[edges[e][0] as usize]).normalize_or_zero().dot(dir)).sum();
            if (up > 0.0) != (angle < 0.0) { for &e in &chain { edges[e].reverse(); } }
        }
    }
    if angle < 0.0 && m.faces_len() > 0 { for f in &mut flip { *f = !*f; } }
    let mut positions = Vec::with_capacity(rings * nv); for k in 0..rings { let t = turn(k); positions.extend(m.positions.iter().map(|v| t(*v))); }
    let ne = edges.len(); let mut out: Vec<[u32; 2]> = edges.clone(); let mut es: Vec<u32> = (0..ne as u32).collect(); for k in 1..rings { for v in 0..nv { out.push([(k * nv + v) as u32, ((k - 1) * nv + v) as u32]); es.push(NONE); } } if round { for v in 0..nv { out.push([v as u32, ((rings - 1) * nv + v) as u32]); es.push(NONE); } }
    let bands = if round { rings } else { rings - 1 }; let (mut cv, mut cs, mut fs, mut ks) = (vec![], vec![], vec![], vec![]);
    for (i, e) in edges.iter().enumerate() {
        for k in 1..rings { out.push(e.map(|v| (k * nv) as u32 + v)); es.push(i as u32); }
        for k in 0..bands { let j = (k + 1) % rings; let (a, b) = ((k * nv) as u32, (j * nv) as u32); let mut q = [(e[0] + a, 0), (e[1] + a, 1), (e[1] + b, 1), (e[0] + b, 0)]; if flip[i] { q.reverse(); } for (v, s) in q { cv.push(v); cs.push(match from[i] { Some((_, x, y)) => if s == 0 { x } else { y }, None => NONE }); } fs.push(from[i].map_or(NONE, |x| x.0)); ks.push(k as u32); }
    }
    let offsets: Vec<u32> = (0..=fs.len() as u32).map(|i| i * 4).collect(); let verts = (0..rings).flat_map(|_| 0..nv as u32).collect(); let mut o = assemble(m, Parts { positions, verts: Src::One(verts), edges: out, edge_src: es, offsets, corner_vert: cv, corners: Src::One(cs), faces: fs.clone(), corner_edge: None });
    o.attributes.shift_remove("custom_normal"); let share = angle / std::f32::consts::TAU / steps as f32; let first = nv as u32;
    { let last = rings - 1; let vert = o.corner_vert.clone(); each_uv(&mut o, 0, |c, uv| { let k = ks[c / 4]; let far = if round && k as usize == last { vert[c] < first } else { vert[c] / first > k }; uv + Vec2::new((k + far as u32) as f32 * share, 0.0) })?; }
    let flat = m.bools("sharp_face", Domain::Face); let plain = !p.bool("use_smooth_shade"); let s: Vec<bool> = fs.iter().map(|f| if *f == NONE { plain } else { flat.is_some_and(|s| s[*f as usize]) }).collect(); o.set_attr("sharp_face", Domain::Face, AttrData::Bool(s))?;
    if p.bool("use_merge_vertices") {
        // Points on the axis stand still: their copies become one.
        let d = p.f32("merge_threshold"); let mut to: Vec<u32> = (0..o.verts_len() as u32).collect(); let mut any = false; for k in 1..rings { for v in 0..nv { let (a, b) = ((k - 1) * nv + v, k * nv + v); if o.positions[a].distance(o.positions[b]) <= d { to[b] = a as u32; any = true; } } }
        if round { let l = (rings - 1) * nv; for v in 0..nv { if to[l + v] as usize == l + v && o.positions[v].distance(o.positions[l + v]) <= d { to[l + v] = v as u32; any = true; } } } if any { o = merge(&o, &to); }
    }
    Ok(o)
}
