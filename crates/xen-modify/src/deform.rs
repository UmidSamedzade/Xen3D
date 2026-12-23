//! Modifiers that move points and leave the faces alone.
use crate::{ModCtx, util::*};
use rayon::prelude::*;
use xen_core::*;
use xen_mesh::query::{Bvh, KdTree};

/// The mesh with new positions; automatic normals follow, custom ones stay as they are.
pub(crate) fn moved(m: &Mesh, p: Vec<Vec3>) -> Mesh { let mut o = m.clone(); o.positions = p; o.shape_keys = None; o }
pub(crate) fn blend(m: &Mesh, w: &Option<Vec<f32>>, f: impl Fn(usize, Vec3, f32) -> Vec3 + Sync) -> Mesh {
    let p = m.positions.par_iter().enumerate().with_min_len(1024).map(|(i, &p)| { let w = w.as_ref().map_or(1.0, |w| w[i]); if w == 0.0 { p } else { f(i, p, w) } }).collect(); moved(m, p)
}
/// Matrix from this object's space to another object's.
pub(crate) fn into_object(ctx: &dyn ModCtx, id: Id<Object>) -> Mat4 { ctx.object_matrix(id).inverse() * ctx.own_matrix() }

/// Each step moves a vertex toward the mean of its edges' middles.
pub fn smooth(m: &Mesh, factor: f32, iterations: u32, axes: [bool; 3], w: &Option<Vec<f32>>) -> Mesh {
    let ve = vert_edges(m); let mask = Vec3::from(axes.map(|a| a as u8 as f32)); let mut p = m.positions.clone();
    for _ in 0..iterations {
        let q: Vec<Vec3> = p.par_iter().enumerate().with_min_len(1024).map(|(i, &v)| {
            let e = ve.get(i); let k = factor * w.as_ref().map_or(1.0, |w| w[i]); if e.is_empty() || k == 0.0 { return v; }
            let mid = e.iter().map(|&e| { let [a, b] = m.edges[e as usize]; (p[a as usize] + p[b as usize]) * 0.5 }).sum::<Vec3>() / e.len() as f32; v + (mid - v) * k * mask
        }).collect(); p = q;
    }
    moved(m, p)
}
pub fn smooth_from(m: &Mesh, p: &PropBag) -> Result<Mesh> { Ok(smooth(m, p.f32("factor"), p.i32("iterations").max(0) as u32, [p.bool("use_x"), p.bool("use_y"), p.bool("use_z")], &group_of(m, p))) }

/// Implicit fairing (Desbrun, Meyer, Schroeder, Barr 1999): solves (1 + lambda L) x = x0 with cotangent weights.
pub fn laplacian(m: &Mesh, p: &PropBag) -> Result<Mesh> {
    let n = m.verts_len(); let w = group_of(m, p); let (lam, border, norm) = (p.f32("lambda_factor") as f64, p.f32("lambda_border") as f64, p.bool("use_normalized")); let axes = [p.bool("use_x"), p.bool("use_y"), p.bool("use_z")];
    let mut x: Vec<DVec3> = m.positions.iter().map(|p| p.as_dvec3()).collect(); if n == 0 || m.faces_len() == 0 { return Ok(m.clone()); }
    let ec = m.edge_corners(); let rim: Vec<bool> = { let mut v = vec![false; n]; for (e, c) in m.edges.iter().zip(&ec) { if c.1 != 2 { v[e[0] as usize] = true; v[e[1] as usize] = true; } } v };
    let quads: Vec<&[u32]> = m.iter_faces().collect(); let volume = |x: &[DVec3]| m.iter_faces().map(|f| (1..f.len() - 1).map(|i| x[f[0] as usize].dot(x[f[i] as usize].cross(x[f[i + 1] as usize]))).sum::<f64>()).sum::<f64>() / 6.0;
    let near = vert_edges(m); let start = x.clone();
    // The system is set up once, from the shape as it comes; the volume is put back at the end.
    let rows: Vec<(f64, Vec<(u32, f64)>)> = {
        let mut l: Vec<std::collections::BTreeMap<u32, f64>> = vec![Default::default(); n]; let mut area = vec![0.0; n]; let mut span = vec![0.0; n];
        let mut tri = |a: u32, b: u32, c: u32, k: f64| {
            let q = [a, b, c].map(|i| x[i as usize]); let ar = (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5; if ar < 1e-12 { return; }
            for i in 0..3 { let (o, s, t) = (q[i], (i + 1) % 3, (i + 2) % 3); let cot = (q[s] - o).dot(q[t] - o) / (4.0 * ar) * k; let (u, v) = ([a, b, c][s], [a, b, c][t]); *l[u as usize].entry(v).or_default() += cot; *l[v as usize].entry(u).or_default() += cot; }
        };
        for f in &quads {
            // A quad counts as both its splits, a third each (measured from Blender's results).
            if f.len() == 4 { for t in [[0, 1, 2], [0, 2, 3], [0, 1, 3], [1, 2, 3]] { tri(f[t[0]], f[t[1]], f[t[2]], 1.0 / 3.0); } } else { for i in 1..f.len() - 1 { tri(f[0], f[i], f[i + 1], 1.0); } }
        }
        for (f, r) in quads.iter().enumerate() { let a = m.face_area(f) * if r.len() == 4 { 0.5 } else { 1.0 }; for &v in *r { area[v as usize] += a; } }
        for e in &m.edges { if rim[e[0] as usize] && rim[e[1] as usize] { let d = x[e[0] as usize].distance(x[e[1] as usize]).max(1e-12); for &v in e { span[v as usize] += 1.0 / d; } } }
        // Rows: lambda * w_ij / (sum, or 4 areas); on the border a curve's Laplacian along it.
        (0..n).map(|i| {
            let g = w.as_ref().map_or(1.0, |w| w[i]) as f64;
            if rim[i] { let k = 2.0 * border * g; if span[i] <= 0.0 || k == 0.0 { return (1.0, vec![]); } let o: Vec<(u32, f64)> = near.get(i).iter().map(|&e| m.edges[e as usize][0] ^ m.edges[e as usize][1] ^ i as u32).collect::<Vec<_>>().iter().filter(|&&j| rim[j as usize]).map(|&j| (j, k / x[i].distance(x[j as usize]).max(1e-12) / span[i])).collect(); return (1.0 + k, o); }
            let k = lam * g; let s: f64 = l[i].values().sum(); if s.abs() < 1e-12 || k == 0.0 { return (1.0, vec![]); }
            let d = if norm { k / s } else { k / (12.0 * area[i] * s).max(1e-12) }; (1.0 + d * s, l[i].iter().map(|(&j, &c)| (j, c * d)).collect())
        }).collect()
    };
    for _ in 0..p.i32("iterations").max(0) { x = solve(&rows, &x); }
    let c0 = start.iter().fold(DVec3::ZERO, |a, b| a + *b) / n as f64; let v0 = volume(&start);
    for (a, b) in x.iter_mut().zip(&start) { for i in 0..3 { if !axes[i] { a[i] = b[i]; } } }
    if p.bool("use_volume_preserve") { let v1 = volume(&x); if v1.abs() > 1e-12 && v0 / v1 > 0.0 { let k = (v0 / v1).cbrt(); for q in &mut x { let y = c0 + (*q - c0) * k; for i in 0..3 { if axes[i] { q[i] = y[i]; } } } } }
    Ok(moved(m, x.iter().map(|p| p.as_vec3()).collect()))
}
/// BiCGSTAB with a diagonal preconditioner for diag * x_i - sum k_ij x_j = b_i.
fn solve(rows: &[(f64, Vec<(u32, f64)>)], b: &[DVec3]) -> Vec<DVec3> {
    let mul = |x: &[DVec3]| -> Vec<DVec3> { rows.par_iter().zip(x).with_min_len(1024).map(|((d, r), v)| *v - r.iter().fold(DVec3::ZERO, |a, &(j, k)| a + x[j as usize] * k) / *d).collect() };
    let dot = |a: &[DVec3], b: &[DVec3]| a.iter().zip(b).fold(DVec3::ZERO, |s, (a, b)| s + *a * *b); let div = |a: DVec3, b: DVec3| DVec3::new(if b.x != 0.0 { a.x / b.x } else { 0.0 }, if b.y != 0.0 { a.y / b.y } else { 0.0 }, if b.z != 0.0 { a.z / b.z } else { 0.0 });
    let rhs: Vec<DVec3> = b.iter().zip(rows).map(|(b, r)| *b / r.0).collect(); let mut x = b.to_vec(); let ax = mul(&x); let mut r: Vec<DVec3> = rhs.iter().zip(&ax).map(|(a, b)| *a - *b).collect(); let r0 = r.clone();
    let (mut rho, mut alpha, mut om) = (DVec3::ONE, DVec3::ONE, DVec3::ONE); let n = b.len(); let (mut v, mut p) = (vec![DVec3::ZERO; n], vec![DVec3::ZERO; n]); let goal = dot(&rhs, &rhs).element_sum() * 1e-18;
    for _ in 0..2000 {
        if dot(&r, &r).element_sum() <= goal { break; } let rho1 = dot(&r0, &r); let beta = div(rho1, rho) * div(alpha, om); rho = rho1; for i in 0..n { p[i] = r[i] + (p[i] - v[i] * om) * beta; }
        v = mul(&p); alpha = div(rho, dot(&r0, &v)); let s: Vec<DVec3> = r.iter().zip(&v).map(|(r, v)| *r - *v * alpha).collect(); let t = mul(&s); om = div(dot(&t, &s), dot(&t, &t));
        for i in 0..n { x[i] += p[i] * alpha + s[i] * om; r[i] = s[i] - t[i] * om; }
    }
    x
}

/// Smooths, then puts back the detail the rest shape loses to the same smoothing, turned with the surface. `rest`: positions the shape had when it was bound.
pub fn corrective(m: &Mesh, rest: Option<&[Vec3]>, o: &Corrective, w: &Option<Vec<f32>>) -> Result<Mesh> {
    if let Some(r) = rest && r.len() != m.verts_len() { return Err(XenError::invalid(format!("CORRECTIVE_SMOOTH was bound to {} vertices, the mesh has {}", r.len(), m.verts_len()))); }
    let ec = m.edge_corners(); let mut pin = vec![false; m.verts_len()]; if o.pin_boundary { for (e, c) in m.edges.iter().zip(&ec) { if c.1 < 2 { pin[e[0] as usize] = true; pin[e[1] as usize] = true; } } }
    let ve = vert_edges(m);
    let run = |p: &[Vec3]| -> Vec<Vec3> {
        let mut p = p.to_vec();
        for _ in 0..o.iterations { p = (0..p.len()).into_par_iter().with_min_len(1024).map(|i| {
            let k = o.factor * w.as_ref().map_or(1.0, |w| w[i]); let e = ve.get(i); if pin[i] || k == 0.0 || e.is_empty() { return p[i]; }
            let (mut d, mut t) = (Vec3::ZERO, 0.0); for &e in e { let q = p[(m.edges[e as usize][0] ^ m.edges[e as usize][1] ^ i as u32) as usize] - p[i]; let l = if o.length_weighted { q.length() } else { 1.0 }; d += q * l; t += l; }
            if t > 0.0 { p[i] + d / t * if o.length_weighted { 2.0 * k / e.len() as f32 } else { k } } else { p[i] }
        }).collect(); } p
    };
    let s = run(&m.positions); if o.only_smooth { return Ok(moved(m, s)); }
    let rest = rest.unwrap_or(&m.positions); let rs = run(rest); let vc = vert_corners(m); let ring = Rings::new(m);
    // A frame a corner: the edge out, the edge in and their cross product, weighted by the corner's angle.
    let frame = |p: &[Vec3], c: u32| -> Option<(Mat3, f32)> { let at = |c: u32| p[m.corner_vert[c as usize] as usize]; let (o, a, b) = (at(c), at(ring.next(c)), at(ring.prev(c))); let (a, b) = ((a - o).normalize_or_zero(), (b - o).normalize_or_zero()); let n = a.cross(b); let l = n.length(); if l < 1e-9 { return None; } let n = n / l; let t = (a - b).normalize_or(a); Some((Mat3::from_cols(n, t, n.cross(t)), l.atan2(a.dot(b)))) };
    Ok(moved(m, (0..m.verts_len()).into_par_iter().with_min_len(1024).map(|i| {
        let d = rest[i] - rs[i]; let (mut q, mut t) = (Vec3::ZERO, 0.0); for &c in vc.get(i) { if let (Some((a, wa)), Some((b, _))) = (frame(&rs, c), frame(&s, c)) { let _ = wa; q += b * (a.transpose() * d); t += 1.0; } }
        s[i] + if t > 0.0 { q / t * o.scale } else { d * o.scale }
    }).collect()))
}
#[derive(Clone, Debug)]
pub struct Corrective { pub factor: f32, pub iterations: u32, pub scale: f32, pub length_weighted: bool, pub pin_boundary: bool, pub only_smooth: bool }
pub fn corrective_from(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let o = Corrective { factor: p.f32("factor"), iterations: p.i32("iterations").max(0) as u32, scale: p.f32("scale"), length_weighted: p.str("smooth_type") == "LENGTH_WEIGHTED", pin_boundary: p.bool("use_pin_boundary"), only_smooth: p.bool("use_only_smooth") };
    let rest = if o.only_smooth { None } else if p.str("rest_source") == "BIND" { Some(points(p, crate::BIND_REST).ok_or_else(|| XenError::invalid("CORRECTIVE_SMOOTH with rest_source BIND is not bound: call bind first, or use rest_source ORCO"))?) } else { ctx.original_positions() };
    corrective(m, rest.as_deref(), &o, &group_of(m, p))
}
/// Points kept by `bind` in a modifier's settings.
pub fn points(p: &PropBag, key: &str) -> Option<Vec<Vec3>> { match p.get(key) { Some(PropValue::Floats(v)) if v.len() % 3 == 0 => Some(v.chunks_exact(3).map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32)).collect()), _ => None } }

/// Twist, bend, taper and stretch along an axis.
pub fn simple_deform(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let kind = p.str("deform_method"); let ax = match p.str("deform_axis") { "Y" => 1, "Z" => 2, _ => 0 }; let w = group_of(m, p); let bend = kind == "BEND";
    let to = p.object("origin").map_or(Mat4::IDENTITY, |o| into_object(ctx, o)); let back = to.inverse(); let q: Vec<Vec3> = m.positions.iter().map(|v| to.transform_point3(*v)).collect();
    // Bending about Z runs along X; about X or Y along Z.
    let run = if bend { if ax == 2 { 0 } else { 2 } } else { ax };
    let (lo, hi) = q.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v[run]), b.max(v[run]))); if q.is_empty() { return Ok(m.clone()); }
    let [l0, l1] = p.floats::<2>("limits"); let (l0, l1) = (l0.min(l1), l1); let (a, b) = (lo + (hi - lo) * l0, lo + (hi - lo) * l1); let f = if matches!(kind, "TWIST" | "BEND") { p.f32("angle") } else { p.f32("factor") } / (b - a).max(1e-6);
    let lock = [p.bool("lock_x"), p.bool("lock_y"), p.bool("lock_z")]; let (u, v) = ((ax + 1) % 3, (ax + 2) % 3);
    Ok(blend(m, &w, |i, old, k| {
        let mut c = q[i]; for j in 0..3 { if lock[j] && j != run { c[j] = 0.0; } } let mut o = c; let t = c[run].clamp(a, b);
        match kind {
            "TWIST" => { let (s, k) = (f * t).sin_cos(); o[u] = c[u] * k - c[v] * s; o[v] = c[u] * s + c[v] * k; }
            "TAPER" => { let k = 1.0 + f * t; o[u] = c[u] * k; o[v] = c[v] * k; }
            "STRETCH" => { let s = t * t * f - f + 1.0; o[ax] = t * f + c[run]; o[u] = c[u] * s; o[v] = c[v] * s; }
            _ => {
                if f.abs() < 1e-7 { return old; } let (s, k) = (t * f).sin_cos(); let over = c[run] - t;
                // About X: Z runs along and Y leans; about Y: Z and X; about Z: X and Y.
                let side = if ax == 1 { 0 } else { 1 }; let r = c[side] - 1.0 / f; o[run] = -r * s + over * k; o[side] = r * k + 1.0 / f + over * s;
            }
        }
        for j in 0..3 { if lock[j] && j != run { o[j] += q[i][j]; } }
        old + (back.transform_point3(o) - old) * k
    }))
}

/// Pulls points toward a sphere, cylinder or box.
pub fn cast(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let kind = p.str("cast_type"); let ob = p.object("object"); let to = ob.map(|o| into_object(ctx, o)); let turn = p.bool("use_transform"); let w = group_of(m, p); let fac = p.f32("factor"); let radius = p.f32("radius"); let ax = Vec3::from([p.bool("use_x"), p.bool("use_y"), p.bool("use_z")].map(|b| b as u8 as f32));
    let centre = to.map_or(Vec3::ZERO, |t| t.inverse().transform_point3(Vec3::ZERO)); let (a, b) = match to { Some(t) if turn => (t, t.inverse()), Some(_) => (Mat4::from_translation(-centre), Mat4::from_translation(centre)), None => (Mat4::IDENTITY, Mat4::IDENTITY) };
    let q: Vec<Vec3> = m.positions.iter().map(|v| a.transform_point3(*v)).collect(); if q.is_empty() { return Ok(m.clone()); } let flat = if kind == "CYLINDER" { Vec3::new(1.0, 1.0, 0.0) } else { Vec3::ONE };
    let mut size = if p.bool("use_radius_as_size") { radius } else { p.f32("size") }; let far = |v: Vec3| (v * flat).length();
    if kind == "CUBOID" {
        let ext = if size > 0.0 { Vec3::splat(size) } else { m.positions.iter().fold(Vec3::ZERO, |a, b| a.max((*b - centre).abs())) };
        return Ok(blend(m, &w, |i, old, k| { let c = q[i]; if radius > 0.0 && c.abs().max_element() > radius { return old; } let r = (c.abs() / ext.max(Vec3::splat(1e-12))).max_element(); if r <= 0.0 { return old; } let t = c / r; let o = c + (t - c) * fac * k * ax; b.transform_point3(o) }));
    }
    if size <= 0.0 { size = m.positions.iter().map(|v| v.distance(centre)).sum::<f32>() / q.len() as f32; if size == 0.0 { size = 10.0; } }
    Ok(blend(m, &w, |i, old, k| { let c = q[i]; let l = far(c); if l < 1e-12 || radius > 0.0 && l > radius { return old; } let t = c * size / l; b.transform_point3(c + (t - c) * fac * k * ax * flat) }))
}

/// Moves points along an axis or their normals, by a texture or evenly.
pub fn displace(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let tex = crate::fields::texture_values(m, p, ctx)?; let dir = p.str("direction"); let w = group_of(m, p); let (k, mid) = (p.f32("strength"), p.f32("mid_level")); let l = Mat3::from_mat4(ctx.own_matrix()).transpose(); let world = p.str("space") == "GLOBAL";
    if dir == "RGB_TO_XYZ" {
        // Without a texture white: every axis by the same.
        return Ok(blend(m, &w, |i, v, w| { let c = tex.as_ref().map_or(Vec3::ONE, |t| if t[i].rgb { Vec3::from_slice(&t[i].color[..3]) } else { Vec3::splat(t[i].intensity) }); let d = (c - mid) * (k * w); v + if world { l * d } else { d } }));
    }
    let n: Vec<Vec3> = match dir {
        "NORMAL" => m.vertex_normals(),
        "CUSTOM_NORMAL" => { let mut v = vec![Vec3::ZERO; m.verts_len()]; for (c, n) in m.corner_normals().into_iter().enumerate() { v[m.corner_vert[c] as usize] += n; } v.into_iter().map(|x| x.normalize_or_zero()).collect() }
        _ => { let a = match dir { "X" => Vec3::X, "Y" => Vec3::Y, _ => Vec3::Z }; let a = if world { l * a } else { a }; vec![a; m.verts_len()] }
    };
    Ok(blend(m, &w, |i, v, w| v + n[i] * ((tex.as_ref().map_or(1.0, |t| t[i].value()) - mid) * k * w)))
}

/// Moves points onto or near another object's surface.
pub fn shrinkwrap(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(id) = p.object("target") else { return Ok(m.clone()) }; let (t, mat) = ctx.object_mesh(id)?; let w = group_of(m, p); let off = p.f32("offset"); let how = p.str("wrap_method"); if t.verts_len() == 0 { return Ok(m.clone()); }
    if p.i32("subsurf_levels") > 0 && how == "PROJECT" { let d = crate::subsurf::subsurf(m, &crate::subsurf::SubsurfParams { levels: p.i32("subsurf_levels") as u32, ..Default::default() })?; let s = shrinkwrap(&d, &{ let mut q = p.clone(); q.set("subsurf_levels", 0i64)?; q }, ctx)?; return Ok(moved(m, s.positions[..m.verts_len()].to_vec())); }
    let mut t = (*t).clone(); t.transform(&mat);
    if how == "NEAREST_VERTEX" { let k = KdTree::new(&t.positions); return Ok(blend(m, &w, |_, v, w| { let Some((i, d)) = k.nearest(v) else { return v }; let q = t.positions[i as usize]; if d > 1e-6 { let to = q + (v - q) * (off / d); v + (to - v) * w } else { v } })); }
    let bvh = Bvh::new(&t); let tris = t.loop_tris(); let need = how == "TARGET_PROJECT" || matches!(p.str("wrap_mode"), "ABOVE_SURFACE" | "OUTSIDE_SURFACE"); let cn = if need { t.corner_normals() } else { vec![] }; let vn = t.vertex_normals();
    let bary = |h: &xen_mesh::query::Hit| { let c = tris[h.tri as usize].corners; let [a, b, d] = c.map(|c| t.positions[t.corner_vert[c as usize] as usize]); (c, barycentric(h.position, a, b, d)) };
    // Placement of a point relative to the surface point q with normal n.
    let mode = p.str("wrap_mode"); let place = |v: Vec3, q: Vec3, n: Vec3, soft: Vec3| -> Vec3 {
        let d = v - q; let l = d.length(); let out = d.dot(n) >= 0.0;
        match mode {
            "INSIDE" => { let s = d.dot(n); if s <= -off && !out { v } else if l > 1e-9 { q + d * (if out { -off } else { off } / l) } else { q - n * off } }
            "OUTSIDE" => { let s = if out { l } else { -l }; if s >= off { v } else if l > 1e-9 { q + d * (if out { off } else { -off } / l) } else { q + n * off } }
            "OUTSIDE_SURFACE" => if l < 1e-9 { q + n * off } else { q + d * ((if out { off } else { -off }) / l) },
            "ABOVE_SURFACE" => q + soft * off,
            _ => if l > 1e-9 && off != 0.0 { q + d * (off / l) } else { q },
        }
    };
    if how == "PROJECT" {
        let (pos, neg) = (p.bool("use_positive_direction"), p.bool("use_negative_direction")); let ax = Vec3::from([p.bool("use_project_x"), p.bool("use_project_y"), p.bool("use_project_z")].map(|b| b as u8 as f32)); let lim = if p.f32("project_limit") > 0.0 { p.f32("project_limit") } else { f32::MAX }; let cull = p.str("cull_face"); let inv = p.bool("use_invert_cull");
        let aux = match p.object("auxiliary_target") { Some(a) => { let (a, mat) = ctx.object_mesh(a)?; let mut a = (*a).clone(); a.transform(&mat); Some(Bvh::new(&a)) } None => None }; let nv = m.vertex_normals();
        return Ok(blend(m, &w, |i, v, k| {
            let dir = if ax == Vec3::ZERO { nv[i] } else { ax.normalize() }; if dir == Vec3::ZERO { return v; } let mut best: Option<(f32, Vec3, Vec3)> = None;
            for (on, d, flip) in [(pos, dir, false), (neg, -dir, true)] { if !on { continue; } for b in [Some(&bvh), aux.as_ref()].into_iter().flatten() {
                let far = best.map_or(lim, |b| b.0); let face = |h: &xen_mesh::query::Hit| { let back = h.normal.dot(d) > 0.0; let c = if flip && inv { match cull { "FRONT" => "BACK", "BACK" => "FRONT", c => c } } else { cull }; !(c == "FRONT" && !back || c == "BACK" && back) };
                if let Some(h) = b.ray_cast(v, d, far) && h.distance < far && face(&h) { best = Some((h.distance, h.position, h.normal)); }
            } }
            let Some((_, q, n)) = best else { return v }; let to = if off == 0.0 && mode == "ON_SURFACE" { q } else { place(v, q, n, n) }; v + (to - v) * k
        }));
    }
    Ok(blend(m, &w, |_, v, k| {
        let mut hit = bvh.nearest(v, f32::INFINITY); let mut soft = Vec3::ZERO;
        if how == "TARGET_PROJECT" && let Some((q, n)) = along_normals(&t, &tris, &vn, &bvh, v) { return v + (place(v, q, n, n) - v) * k; }
        let Some(h) = hit.take() else { return v }; if need { let (c, b) = bary(&h); soft = (0..3).fold(Vec3::ZERO, |a, i| a + cn[c[i] as usize] * b[i]).normalize_or(h.normal); }
        v + (place(v, h.position, h.normal, soft) - v) * k
    }))
}
pub fn barycentric(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let (u, v, w) = ((b - a).as_dvec3(), (c - a).as_dvec3(), (p - a).as_dvec3()); let (uu, uv, vv, wu, wv) = (u.dot(u), u.dot(v), v.dot(v), w.dot(u), w.dot(v)); let d = uu * vv - uv * uv; if d.abs() < 1e-300 { return [1.0, 0.0, 0.0]; }
    let (s, t) = ((wu * vv - wv * uv) / d, (wv * uu - wu * uv) / d); [(1.0 - s - t) as f32, s as f32, t as f32]
}
/// The nearest surface point whose smooth normal points at v (Newton on the bilinear system over a triangle), among the triangles near the closest point.
fn along_normals(t: &Mesh, tris: &[LoopTri], vn: &[Vec3], bvh: &Bvh, v: Vec3) -> Option<(Vec3, Vec3)> {
    let first = bvh.nearest(v, f32::INFINITY)?; let mut best: Option<(f32, Vec3, Vec3)> = None; let reach = first.distance * 1.5 + 1e-4;
    for h in bvh.nearest_range(v, reach.max(first.distance + 1e-3)) {
        let c = tris[h.tri as usize].corners.map(|c| t.corner_vert[c as usize] as usize); let p = c.map(|i| t.positions[i].as_dvec3()); let n = c.map(|i| vn[i].as_dvec3()); let x = v.as_dvec3(); let (mut a, mut b, mut d) = (1.0 / 3.0, 1.0 / 3.0, h.distance as f64 * h.normal.dot(v - h.position).signum() as f64);
        let mut ok = false; for _ in 0..30 {
            let w = 1.0 - a - b; let q = p[0] * w + p[1] * a + p[2] * b; let k = n[0] * w + n[1] * a + n[2] * b; let r = q + k * d - x; if r.length() < 1e-7 { ok = true; break; }
            let j = glam::DMat3::from_cols(p[1] - p[0] + (n[1] - n[0]) * d, p[2] - p[0] + (n[2] - n[0]) * d, k); if j.determinant().abs() < 1e-18 { break; } let s = j.inverse() * r; a -= s.x; b -= s.y; d -= s.z;
        }
        let w = 1.0 - a - b; if !ok || a < -1e-6 || b < -1e-6 || w < -1e-6 { continue; } let q = (p[0] * w + p[1] * a + p[2] * b).as_vec3(); let l = q.distance(v); if best.is_none_or(|x| l < x.0) { best = Some((l, q, (n[0] * w + n[1] * a + n[2] * b).as_vec3().normalize_or_zero())); }
    }
    best.map(|b| (b.1, b.2))
}

/// Mean value coordinates (Floater 2003) of a point in the plane of a polygon.
pub fn mean_value(p: Vec3, ring: &[Vec3], n: Vec3) -> Vec<f32> {
    let k = ring.len(); let d: Vec<DVec3> = ring.iter().map(|q| { let d = (*q - p).as_dvec3(); d - n.as_dvec3() * d.dot(n.as_dvec3()) }).collect(); let r: Vec<f64> = d.iter().map(|d| d.length()).collect(); let size = r.iter().copied().fold(0.0, f64::max).max(1e-30);
    if let Some(i) = r.iter().position(|r| *r < 1e-7 * size) { return (0..k).map(|j| (i == j) as u8 as f32).collect(); }
    let half: Vec<f64> = (0..k).map(|i| { let j = (i + 1) % k; let (s, c) = (d[i].cross(d[j]).dot(n.as_dvec3()), d[i].dot(d[j])); (r[i] * r[j] - c) / if s.abs() < 1e-14 * size * size { f64::NAN } else { s } }).collect();
    // On an edge: between its two ends.
    if let Some(i) = (0..k).find(|&i| half[i].is_nan() && d[i].dot(d[(i + 1) % k]) < 0.0) { let j = (i + 1) % k; let t = r[i] / (r[i] + r[j]); return (0..k).map(|x| if x == i { 1.0 - t } else if x == j { t } else { 0.0 } as f32).collect(); }
    let t = |x: f64| if x.is_nan() { 0.0 } else { x }; let w: Vec<f64> = (0..k).map(|i| (t(half[(i + k - 1) % k]) + t(half[i])) / r[i]).collect(); let s: f64 = w.iter().sum(); w.iter().map(|x| (x / s) as f32).collect()
}

/// Follows another mesh's surface from the shape both had at `rest` (this mesh's points and the target's, in this object's space).
pub fn surface_deform(m: &Mesh, now: &Mesh, rest: &[Vec3], target_rest: &[Vec3], falloff: f32, strength: f32, w: &Option<Vec<f32>>) -> Result<Mesh> {
    if rest.len() != m.verts_len() || target_rest.len() != now.verts_len() { return Err(XenError::invalid("SURFACE_DEFORM: the number of vertices changed since it was bound")); }
    let mut old = now.clone(); old.positions = target_rest.to_vec(); let bvh = Bvh::new(&old); let vf = vert_corners(&old); let face_of = old.corner_faces(); let (n0, n1) = (old.face_normals(), now.face_normals());
    let size = |x: &Mesh, f: usize| { let v = x.face_verts(f); let c = x.face_center(f); (v.iter().map(|&i| x.positions[i as usize].distance(c)).sum::<f32>() / v.len() as f32).max(1e-12) };
    Ok(blend(m, w, |i, v, k| {
        let p = rest[i]; let Some(h) = bvh.nearest(p, f32::INFINITY) else { return v };
        // The nearest face and those around it, each weighted down by its distance to the power of the falloff.
        let mut faces: SmallVec<[u32; 16]> = SmallVec::from_slice(&[h.face]); for &q in old.face_verts(h.face as usize) { for &c in vf.get(q as usize) { let f = face_of[c as usize]; if !faces.contains(&f) { faces.push(f); } } }
        let (mut sum, mut total) = (Vec3::ZERO, 0.0f64);
        for f in faces {
            let f = f as usize; let ring: Vec<Vec3> = old.face_verts(f).iter().map(|&q| old.positions[q as usize]).collect(); let mv = mean_value(p, &ring, n0[f]); if mv.iter().any(|x| !x.is_finite() || *x < -1e-4) { continue; }
            let base = ring.iter().zip(&mv).fold(Vec3::ZERO, |a, (q, w)| a + *q * *w); let high = (p - base).dot(n0[f]); let to = now.face_verts(f).iter().zip(&mv).fold(Vec3::ZERO, |a, (&q, w)| a + now.positions[q as usize] * *w) + n1[f] * (high * size(now, f) / size(&old, f));
            let dist = p.distance(old.face_center(f)).max(1e-9) as f64 / size(&old, f) as f64; let k = dist.powf(-falloff as f64); sum += to * k as f32; total += k;
        }
        if total <= 0.0 { let f = h.face as usize; let ring: Vec<Vec3> = old.face_verts(f).iter().map(|&q| old.positions[q as usize]).collect(); let mv = mean_value(h.position, &ring, n0[f]); let to = now.face_verts(f).iter().zip(&mv).fold(Vec3::ZERO, |a, (&q, w)| a + now.positions[q as usize] * *w); return v + (to + Quat::from_rotation_arc(n0[f], n1[f]) * (p - h.position) - v) * (k * strength); }
        v + (sum / total as f32 - v) * (k * strength)
    }))
}
pub fn surface_deform_from(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(id) = p.object("target") else { return Ok(m.clone()) }; let (Some(rest), Some(tr)) = (points(p, crate::BIND_REST), points(p, crate::BIND_TARGET)) else { return Err(XenError::invalid("SURFACE_DEFORM is not bound: call bind first")) };
    let (t, mat) = ctx.object_mesh(id)?; let mut t = (*t).clone(); t.transform(&mat); surface_deform(m, &t, &rest, &tr, p.f32("falloff"), p.f32("strength"), &group_of(m, p))
}

/// A curve as a path: points with turned frames and how far along each lies.
struct Path { /// Frames as rotations that take X along the path and Z up.
    turn: Vec<Quat>, p: Vec<Vec3>, /// First and last stretch.
    ends: [Vec3; 2], radius: f32, at: Vec<f32>, cyclic: bool }
fn path(c: &Curve) -> Result<Option<Path>> {
    // The centre line as the curve converter samples it: no body, no caps.
    let mut line = c.clone(); line.splines.truncate(1); if line.splines.is_empty() { return Ok(None); } let cyclic = line.splines[0].cyclic; for (k, v) in [("bevel_depth", 0.0), ("extrude", 0.0), ("offset", 0.0)] { line.props.set(k, v)?; } line.props.set("dimensions", "3D")?; line.bevel_object = None;
    let sp = &line.splines[0]; let tilted = sp.points.iter().any(|p| p.tilt != 0.0); if tilted { return Err(XenError::unsupported("CURVE along a tilted curve")); } let r0 = sp.points.first().map_or(1.0, |p| p.radius); if sp.points.iter().any(|p| p.radius != r0) { return Err(XenError::unsupported("CURVE along a curve with varying radius")); }
    let m = xen_mesh::curve::curve_to_mesh(&line, None)?; let mut p = m.positions; if p.len() < 2 { return Ok(None); }
    // Closed Bezier paths start at their last control point.
    if cyclic && sp.kind == "BEZIER" && let Some(l) = sp.points.last() { let k = (0..p.len()).min_by(|&a, &b| p[a].distance_squared(l.co).total_cmp(&p[b].distance_squared(l.co))).unwrap_or(0); p.rotate_left(k); }
    if cyclic { p.push(p[0]); } let n = p.len();
    let mut at = vec![0.0]; for i in 1..n { at.push(at[i - 1] + p[i].distance(p[i - 1])); } if at[n - 1] <= 0.0 { return Ok(None); }
    let seg = |i: usize| (p[i + 1] - p[i]).normalize_or_zero(); let mut dir: Vec<Vec3> = (0..n).map(|i| { let (a, b) = (if i > 0 { seg(i - 1) } else if cyclic { seg(n - 2) } else { seg(0) }, if i + 1 < n { seg(i) } else if cyclic { seg(0) } else { seg(n - 2) }); (a + b).normalize_or(b) }).collect();
    let ends = [seg(0), seg(n - 2)];
    if sp.kind == "BEZIER" && !cyclic && let (Some(a), Some(b), [_, c, ..], [.., d, _]) = (sp.points.first(), sp.points.last(), &sp.points[..], &sp.points[..]) {
        // At the open ends the frame follows the handles.
        let own = |t: &str| !matches!(t, "AUTO" | "AUTO_CLAMPED" | "VECTOR"); dir[0] = (if own(&a.handle_right_type) { a.handle_right - a.co } else { c.co - a.co }).normalize_or(ends[0]); dir[n - 1] = (b.co - if own(&b.handle_left_type) { b.handle_left } else { d.co }).normalize_or(ends[1]);
    }
    let first = { let t = dir[0]; let u = Vec3::Z - t * t.z; if u.length_squared() > 1e-10 { u.normalize() } else { Vec3::new(0.0, -t.z.signum(), 0.0) } };
    let mut up = vec![first]; for i in 1..n { let u = Quat::from_rotation_arc(dir[i - 1], dir[i]) * up[i - 1]; up.push((u - dir[i] * u.dot(dir[i])).normalize_or(first)); }
    if cyclic { let (u, t) = (up[n - 1], dir[0]); let a = u.cross(up[0]).dot(t).atan2(u.dot(up[0])); for i in 0..n { up[i] = Quat::from_axis_angle(dir[i], a * at[i] / at[n - 1]) * up[i]; } }
    let turn: Vec<Quat> = (0..n).map(|i| Quat::from_mat3(&Mat3::from_cols(dir[i], up[i].cross(dir[i]), up[i]))).collect();
    Ok(Some(Path { turn, ends, radius: r0, p, at, cyclic }))
}
/// Length of a curve object's first spline, in its own space.
pub fn curve_length(ctx: &dyn ModCtx, id: xen_core::Id<xen_core::Object>) -> Result<f32> {
    let doc = ctx.document().ok_or_else(|| XenError::unsupported("reading a curve without a document"))?; let ob = doc.objects.get(id).ok_or_else(|| XenError::not_found("the modifier's curve object"))?;
    let ObjectData::Curve(c) = ob.data else { return Err(XenError::invalid("the modifier's curve object is not a curve")) }; Ok(path(doc.curves.get(c).ok_or_else(|| XenError::not_found("the modifier's curve"))?)?.map_or(0.0, |p| p.at[p.at.len() - 1]))
}
/// Bends the mesh along a curve: the axis becomes the way along it.
pub fn curve_deform(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(id) = p.object("object") else { return Ok(m.clone()) }; let doc = ctx.document().ok_or_else(|| XenError::unsupported("CURVE without a document to read the curve from"))?; let ob = doc.objects.get(id).ok_or_else(|| XenError::not_found("the CURVE modifier's object"))?;
    let ObjectData::Curve(c) = ob.data else { return Err(XenError::invalid("the CURVE modifier's object is not a curve")) }; let c = doc.curves.get(c).ok_or_else(|| XenError::not_found("the CURVE modifier's curve"))?; let Some(path) = path(c)? else { return Ok(m.clone()) };
    let to = into_object(ctx, id); let back = to.inverse(); let w = group_of(m, p); let s = p.str("deform_axis"); let ax = match s.as_bytes().last() { Some(b'Y') => 1, Some(b'Z') => 2, _ => 0 }; let neg = s.starts_with("NEG"); let total = path.at[path.at.len() - 1]; let n = path.p.len();
    Ok(blend(m, &w, |_, v, k| {
        let c = to.transform_point3(v); let mut d = c[ax]; if neg { d = -d; } if path.cyclic { d = d.rem_euclid(total); }
        let i = path.at.partition_point(|&x| x <= d).clamp(1, n - 1) - 1; let t = (d - path.at[i]) / (path.at[i + 1] - path.at[i]).max(1e-12); let u = t.clamp(0.0, 1.0);
        let mut base = path.p[i].lerp(path.p[i + 1], u);
        if t < 0.0 { base += path.ends[0] * d; } else if t > 1.0 { base += path.ends[1] * (d - total); }
        let f = Mat3::from_quat(path.turn[i].slerp(path.turn[i + 1], u)); let (side, up) = (f.y_axis, f.z_axis); let r = path.radius;
        // Which way the mesh's other two axes turn is Blender's, measured for all six directions.
        let o = match (ax, neg) { (0, false) => side * c.y + up * c.z, (0, true) => side * -c.z - up * c.y, (1, false) => side * c.z + up * c.x, (1, true) => side * -c.x - up * c.z, (_, false) => side * c.x + up * c.y, (_, true) => side * -c.y - up * c.x };
        v + (back.transform_point3(base + o * r) - v) * k
    }))
}
