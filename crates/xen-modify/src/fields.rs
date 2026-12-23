//! Lattice, Hook, Warp and Wave: points moved by something outside the mesh. Also where a point looks into a texture.
use crate::{ModCtx, deform::{blend, into_object}, texture::Texture, util::*};
use rayon::prelude::*;
use xen_core::*;

/// Weights of the four points around `t` (0 .. 1 between the middle two).
pub fn key_weights(kind: &str, t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t); let card = |f: f32| [-f * t3 + 2.0 * f * t2 - f * t, (2.0 - f) * t3 + (f - 3.0) * t2 + 1.0, (f - 2.0) * t3 + (3.0 - 2.0 * f) * t2 + f * t, f * t3 - f * t2];
    match kind { "KEY_LINEAR" => [0.0, 1.0 - t, t, 0.0], "KEY_CARDINAL" => card(0.71), "KEY_CATMULL_ROM" => card(0.5), _ => [-t3 / 6.0 + t2 / 2.0 - t / 2.0 + 1.0 / 6.0, t3 / 2.0 - t2 + 2.0 / 3.0, -t3 / 2.0 + t2 / 2.0 + t / 2.0 + 1.0 / 6.0, t3 / 6.0] }
}
/// A lattice made ready to bend points: free form deformation (Sederberg & Parry 1986) with a choice of key weights.
pub struct Cage { dims: [i32; 3], lo: Vec3, per: Vec3, kind: [String; 3], /// Move of each point, in the space of what is bent; and its weight.
    delta: Vec<(Vec3, f32)>, to: Mat4, weighted: bool }
impl Cage {
    /// `now`: the lattice's points as they are; `to`: from the bent object's space to the lattice's.
    pub fn new(b: &Block, now: &[Vec3], weights: Option<Vec<f32>>, to: Mat4) -> Result<Self> {
        let BlockData::Lattice(l) = &b.data else { return Err(XenError::invalid(format!("'{}' is not a lattice", b.name))) }; let n: usize = l.dims.iter().map(|d| *d as usize).product();
        if n == 0 || l.rest.len() != n || now.len() != n { return Err(XenError::invalid(format!("lattice '{}' has {} points for {:?}", b.name, now.len(), l.dims))); }
        let (lo, hi) = (l.rest[0], l.rest[n - 1]); let per = Vec3::from_array(std::array::from_fn(|k| if l.dims[k] > 1 && hi[k] != lo[k] { (l.dims[k] - 1) as f32 / (hi[k] - lo[k]) } else { 0.0 })); let back = to.inverse();
        // Hollow lattices leave their inner points out.
        let hollow = b.props.bool("use_outside"); let inner = |i: usize| { let d = l.dims.map(|d| d as usize); let c = [i % d[0], i / d[0] % d[1], i / (d[0] * d[1])]; (0..3).all(|k| c[k] > 0 && c[k] + 1 < d[k]) };
        let mut delta: Vec<(Vec3, f32)> = (0..n).map(|i| (now[i] - l.rest[i], weights.as_ref().map_or(1.0, |w| w[i]))).collect();
        if hollow { let d = l.dims.map(|d| d as usize); for i in 0..n { if inner(i) { delta[i].0 = hollow_fill(&d, i, |j| now[j]) - l.rest[i]; } } }
        for d in &mut delta { d.0 = back.transform_vector3(d.0); }
        Ok(Self { dims: l.dims.map(|d| d as i32), lo, per, kind: ["u", "v", "w"].map(|a| b.props.str(&format!("interpolation_type_{a}")).to_string()), delta, to, weighted: weights.is_some() })
    }
    /// With a vertex group of the lattice's own the strength counts twice, as in Blender.
    pub fn bend(&self, p: Vec3, strength: f32) -> Vec3 {
        let q = (self.to.transform_point3(p) - self.lo) * self.per; let at: [(i32, [f32; 4]); 3] = std::array::from_fn(|k| if self.dims[k] > 1 { let i = q[k].floor(); (i as i32, key_weights(&self.kind[k], q[k] - i)) } else { (0, [0.0, 1.0, 0.0, 0.0]) });
        let clamp = |k: usize, i: i32| i.clamp(0, self.dims[k] - 1); let (mut o, mut f) = (Vec3::ZERO, 0.0);
        for w in 0..4 { let a = at[2].1[w]; if a == 0.0 { continue; } let z = clamp(2, at[2].0 + w as i32 - 1); for v in 0..4 { let b = a * at[1].1[v]; if b == 0.0 { continue; } let y = clamp(1, at[1].0 + v as i32 - 1); for u in 0..4 { let c = b * at[0].1[u]; if c == 0.0 { continue; } let x = clamp(0, at[0].0 + u as i32 - 1); let (d, k) = self.delta[(x + self.dims[0] * (y + self.dims[1] * z)) as usize]; o += d * c; f += k * c; } } }
        p + o * if self.weighted { f * strength * strength } else { strength }
    }
}
/// An inner point's place from the outer ones around it: the mean of the three lines through it.
fn hollow_fill(d: &[usize; 3], i: usize, at: impl Fn(usize) -> Vec3) -> Vec3 {
    let c = [i % d[0], i / d[0] % d[1], i / (d[0] * d[1])]; let ix = |c: [usize; 3]| c[0] + d[0] * (c[1] + d[1] * c[2]); let mut s = Vec3::ZERO;
    for k in 0..3 { let (mut a, mut b) = (c, c); a[k] = 0; b[k] = d[k] - 1; s += at(ix(a)).lerp(at(ix(b)), c[k] as f32 / (d[k] - 1) as f32); } s / 3.0
}
pub fn lattice(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let Some(id) = p.object("object") else { return Ok(m.clone()) }; let doc = ctx.document().ok_or_else(|| XenError::invalid("LATTICE needs the document"))?; let o = doc.objects.get(id).ok_or_else(|| XenError::not_found("the lattice"))?;
    let ObjectData::Block(b) = o.data else { return Err(XenError::invalid(format!("'{}' is not a lattice", o.name))) }; let b = doc.blocks.get(b).ok_or_else(|| XenError::not_found("the lattice's data"))?; let (now, mat) = ctx.object_mesh(id)?;
    let c = Cage::new(b, &now.positions, group(&now, b.props.str("vertex_group"), false), mat.inverse())?; let k = p.f32("strength"); Ok(blend(m, &group_of(m, p), |_, v, w| c.bend(v, k * w)))
}

/// Strength at a distance: 1 at 0, nothing from the radius on. `curve` serves type CURVE.
pub struct Falloff<'a> { kind: &'a str, radius: f32, curve: Option<xen_shade::ramp::Curve> }
impl<'a> Falloff<'a> {
    pub fn of(p: &'a PropBag) -> Self { let kind = p.str("falloff_type"); Self { kind, radius: p.f32("falloff_radius"), curve: (kind == "CURVE").then(|| match p.get("falloff_curve") { Some(PropValue::Curves(c)) if !c.curves.is_empty() => xen_shade::ramp::Curve::new(&c.curves[0], c.extend != "HORIZONTAL"), _ => xen_shade::ramp::Curve::new(&default_falloff(), false) }) } }
    pub fn at(&self, d: f32) -> f32 {
        if self.kind == "NONE" { return 1.0; } if d >= self.radius { return 0.0; } if self.kind == "CONSTANT" { return 1.0; } let f = 1.0 - d / self.radius;
        match self.kind { "CURVE" => self.curve.as_ref().map_or(f, |c| c.at(f)), "SHARP" => f * f, "SMOOTH" => f * f * (3.0 - 2.0 * f), "ROOT" => f.sqrt(), "SPHERE" => (2.0 * f - f * f).max(0.0).sqrt(), "INVERSE_SQUARE" => f * (2.0 - f), _ => f }
    }
}
/// The curve a new modifier has.
pub fn default_falloff() -> Vec<CurvePoint> { [(0.0, 0.0), (1.0, 1.0)].map(|(x, y)| CurvePoint { x, y, handle: "AUTO".into() }).to_vec() }

/// World matrix of an object, or of its bone when one is named.
fn place(ctx: &dyn ModCtx, id: Id<Object>, bone: &str) -> Mat4 { let m = ctx.object_matrix(id); if bone.is_empty() { m } else { ctx.bone_matrix(id, bone).map_or(m, |b| m * b) } }
fn matrix(p: &PropBag, k: &str) -> Mat4 { let f = p.floats::<16>(k); Mat4::from_cols_array(&f).transpose() }
/// Follows an object from where it was when it was hooked.
pub fn hook(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let list = match p.get("vertex_indices") { Some(PropValue::Floats(v)) => Some(v), _ => None }; let g = group_of(m, p); let named = !p.str("vertex_group").is_empty(); if list.is_none_or(|l| l.is_empty()) && !named { return Ok(m.clone()); }
    let Some(id) = p.object("object") else { return Ok(m.clone()) }; let to = ctx.own_matrix().inverse() * place(ctx, id, p.str("subtarget")) * matrix(p, "matrix_inverse"); let f = Falloff::of(p); let k = p.f32("strength"); let c = Vec3::from_array(p.floats::<3>("center")); let near = f.kind != "NONE" && f.radius > 0.0;
    let even = p.bool("use_falloff_uniform"); let turn = Mat3::from_mat4(ctx.own_matrix());
    let on = list.map(|l| { let mut on = vec![false; m.verts_len()]; for i in l { if let Some(x) = on.get_mut(*i as usize) { *x = true; } } on }); if named && g.is_none() && list.is_none_or(|l| l.is_empty()) { return Ok(m.clone()); }
    Ok(blend(m, &g, |i, v, w| {
        if on.as_ref().is_some_and(|o| !o.is_empty() && !o[i]) && list.is_some_and(|l| !l.is_empty()) { return v; }
        let d = v - c; let d = if even { turn * d } else { d }; let k = k * w * if near { f.at(d.length()) } else { 1.0 }; if k == 0.0 { v } else { v.lerp(to.transform_point3(v), k) }
    }))
}

/// `k` times a rotation, also beyond the whole of it.
fn turned(q: Quat, k: f32) -> Quat { let q = if q.w < 0.0 { -q } else { q }; let (axis, angle) = q.to_axis_angle(); Quat::from_axis_angle(axis, angle * k) }
/// Takes what lies around one object to another.
pub fn warp(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let (Some(a), Some(b)) = (p.object("object_from"), p.object("object_to")) else { return Ok(m.clone()) }; let own = ctx.own_matrix(); let (a, b) = (place(ctx, a, p.str("bone_from")), place(ctx, b, p.str("bone_to"))); let mut k = p.f32("strength"); if k == 0.0 { return Ok(m.clone()); }
    let around = own.inverse() * a; let mut by = a.inverse() * b;
    // Backwards: turned and scaled the other way about the first object, and moved the other way.
    if k < 0.0 { k = -k; by = Mat4::from_mat3_translation(Mat3::from_mat4(by).inverse(), -by.w_axis.truncate()); } let to = around * by * around.inverse(); let into = around.inverse(); let c = own.inverse().transform_point3(a.w_axis.truncate()); let f = Falloff::of(p); let keep = p.bool("use_volume_preserve"); let tex = texture_values(m, p, ctx)?; let (s, q, t) = by.to_scale_rotation_translation();
    Ok(blend(m, &group_of(m, p), |i, v, w| {
        let k = k * w * f.at(v.distance(c)) * tex.as_ref().map_or(1.0, |t| t[i].value()); if k == 0.0 { return v; }
        if keep { around.transform_point3(turned(q, k) * (Vec3::ONE.lerp(s, k) * into.transform_point3(v)) + t * k) } else { v.lerp(to.transform_point3(v), k) }
    }))
}

/// Ripples that run out from a place.
pub fn wave(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let time = ctx.frame() - p.f32("time_offset"); let (width, narrow, speed) = (p.f32("width"), p.f32("narrowness"), p.f32("speed")); let floor = (-(width * narrow).powi(2)).exp(); let mut high = p.f32("height"); let (life, damp) = (p.f32("lifetime"), p.f32("damping_time"));
    if life != 0.0 { let x = time - life; if x > damp { return Ok(m.clone()); } if x > 0.0 { high *= 1.0 - (x / damp).sqrt(); } } if high == 0.0 || width <= 0.0 { return Ok(m.clone()); }
    let start = match p.object("start_position_object") { Some(o) => { let c = (ctx.own_matrix().inverse() * ctx.object_matrix(o)).w_axis; [c.x, c.y] } None => [p.f32("start_position_x"), p.f32("start_position_y")] };
    let (ux, uy, cyclic, r) = (p.bool("use_x"), p.bool("use_y"), p.bool("use_cyclic"), p.f32("falloff_radius")); let front = time * speed; let axes = Vec3::from([p.bool("use_normal_x"), p.bool("use_normal_y"), p.bool("use_normal_z")].map(|b| b as u8 as f32));
    let n = p.bool("use_normal").then(|| m.vertex_normals()); let tex = texture_values(m, p, ctx)?; if !ux && !uy { return Ok(m.clone()); }
    Ok(blend(m, &group_of(m, p), |i, v, w| {
        let (x, y) = (v.x - start[0], v.y - start[1]); let far = match (ux, uy) { (true, true) => x.hypot(y), (true, false) => x, _ => y }; let mut d = far - front;
        if cyclic { if d > width { return v; } d = (d - width) % (2.0 * width) + width; }
        if d.abs() >= width { return v; } let mut h = high * ((-(d * narrow).powi(2)).exp() - floor); if r != 0.0 { let l = match (ux, uy) { (true, true) => x.hypot(y), (true, false) => x.abs(), _ => y.abs() }; if l > r { return v; } h *= 1.0 - l / r; }
        let h = h * w * tex.as_ref().map_or(1.0, |t| t[i].value()); match &n { Some(n) => v + n[i] * axes * h, None => v + Vec3::Z * h }
    }))
}

/// Where each vertex looks into a modifier's texture: LOCAL GLOBAL OBJECT UV. `p` may name the settings otherwise (weight modifiers), hence the keys.
pub fn texture_points(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx, keys: [&str; 4]) -> Result<Vec<Vec3>> {
    let [coords, object, bone, uv] = keys;
    Ok(match p.str(coords) {
        "GLOBAL" => { let o = ctx.own_matrix(); m.positions.par_iter().map(|v| o.transform_point3(*v)).collect() }
        "OBJECT" if p.object(object).is_some() => { let id = p.object(object).unwrap_or_else(|| unreachable!()); let b = p.str(bone); let t = if b.is_empty() { into_object(ctx, id) } else { place(ctx, id, b).inverse() * ctx.own_matrix() }; m.positions.par_iter().map(|v| t.transform_point3(*v)).collect() }
        "UV" if !m.uv_maps.is_empty() => {
            let name = p.str(uv); let u = m.uv(name).or_else(|| m.active_uv_map()).ok_or_else(|| XenError::invalid("the mesh has no UV map for the texture"))?; let mut o = vec![Vec3::ZERO; m.verts_len()]; let mut seen = vec![false; m.verts_len()];
            for (c, &v) in m.corner_vert.iter().enumerate() { if !std::mem::replace(&mut seen[v as usize], true) { o[v as usize] = Vec3::new(u[c].x * 2.0 - 1.0, u[c].y * 2.0 - 1.0, 0.0); } } o
        }
        _ => m.positions.clone(),
    })
}
/// The texture's samples a vertex; None without a texture.
pub fn texture_values(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Option<Vec<crate::texture::Sample>>> { samples(m, p, ctx, "texture", ["texture_coords", "texture_coords_object", "texture_coords_bone", "uv_layer"]) }
pub fn samples(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx, key: &str, keys: [&str; 4]) -> Result<Option<Vec<crate::texture::Sample>>> {
    let Some(DataRef::Block(id)) = p.get(key).and_then(|v| v.as_ref()) else { return Ok(None) }; let doc = ctx.document().ok_or_else(|| XenError::invalid("a texture needs the document"))?;
    let t = Texture::new(doc, id)?; let at = texture_points(m, p, ctx, keys)?; Ok(Some(at.par_iter().with_min_len(256).map(|v| t.eval(*v)).collect()))
}
