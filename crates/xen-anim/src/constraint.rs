//! The constraint stack of an object or pose bone.
use crate::{bbone, constraint_more, graph::*, math::*, spline};
use xen_core::{glam::{DMat3, DQuat}, *};

pub(crate) struct Owner { pub object: Id<Object>, pub bone: Option<usize>, pub mode: RotationMode, pub name: String, pub spaces: Spaces, /// World position of the bone's rest head, for envelopes.
    pub rest_head: Option<DVec3> }

/// Applies the stack to `m` (world space). IK is solved on whole chains elsewhere.
pub(crate) fn apply(ev: &mut Evaluator, own: &Owner, mut m: DMat4, cons: &[Constraint]) -> Result<DMat4> {
    for c in cons {
        if c.mute || c.influence <= 0.0 || matches!(c.kind.as_str(), "IK" | "SPLINE_IK") { continue; }
        match one(ev, own, &m, c) {
            Ok(Some(n)) => m = if c.influence < 1.0 { interp(&m, &n, c.influence as f64) } else { n },
            Ok(None) => {}
            Err(e) => {
                let s = |m: String| format!("constraint '{}' of {}: {m}", c.name, own.name);
                ev.problem(match e { XenError::Invalid(m) if m.starts_with("dependency cycle") => return Err(XenError::Invalid(m)), XenError::Unsupported(m) => XenError::Unsupported(s(m)), XenError::NotFound(m) => XenError::NotFound(s(m)), e => XenError::Invalid(s(e.to_string())) })?;
            }
        }
    }
    Ok(m)
}

struct Target { object: Id<Object>, bone: Option<usize>, matrix: DMat4, mode: RotationMode }
/// The target's world matrix; `head_tail` slides along a bone. None: no target set, the constraint does nothing.
fn target(ev: &mut Evaluator, c: &Constraint) -> Result<Option<Target>> {
    let Some(o) = c.props.object("target") else { return Ok(None) }; let b = c.props.str("subtarget").to_string();
    at(ev, o, &b, c.props.f32("head_tail") as f64, c.props.bool("use_bbone_shape")).map(Some)
}
pub(crate) fn at_matrix(ev: &mut Evaluator, o: Id<Object>, bone: &str) -> Result<DMat4> { Ok(at(ev, o, bone, 0.0, false)?.matrix) }
fn at(ev: &mut Evaluator, o: Id<Object>, bone: &str, head_tail: f64, bent: bool) -> Result<Target> {
    ev.ready(DataRef::Object(o))?;
    if bone.is_empty() { return Ok(Target { object: o, bone: None, matrix: ev.world(o)?, mode: ev.rotation_mode(o, None) }); }
    if !matches!(ev.object(o)?.data, ObjectData::Armature(_)) {
        let w = ev.world(o)?; let mut m = w;
        if matches!(ev.object(o)?.data, ObjectData::Mesh(_)) {
            let g = ev.geometry().ok_or_else(|| XenError::unsupported(format!("vertex group '{bone}' as a constraint target where no surfaces are at hand")))?;
            // At the group's middle, Z along its normal and X square to that and to the object's Y.
            if let Some((p, n)) = g.group(ev, o, bone)? { let z = (m3(&w).inverse().transpose() * n).normalize_or_zero(); m = compose(match z.cross(w.y_axis.truncate()).try_normalize() { Some(x) => DMat3::from_cols(x, z.cross(x), z), None => rot_size(&m3(&w)).0 }, w.transform_point3(p)); }
        } else if matches!(ev.object(o)?.data, ObjectData::Block(_)) { return Err(XenError::unsupported(format!("vertex group '{bone}' on something other than a mesh as a constraint target"))); }
        return Ok(Target { object: o, bone: None, matrix: m, mode: ev.rotation_mode(o, None) });
    }
    let i = ev.bone_index(o, bone)?; let mut m = ev.bone(o, i)?; let l = ev.arm_info(o)?.bones[i].length;
    if bent && let Some(x) = ev.bend(o, bone)? { m *= bbone::along(&x.pose, head_tail); } else if head_tail != 0.0 { m = compose(m3(&m), loc(&m) + m.y_axis.truncate() * l * head_tail); }
    Ok(Target { object: o, bone: Some(i), matrix: ev.world(o)? * m, mode: ev.rotation_mode(o, Some(bone)) })
}
/// The matrix "Custom Space" is relative to.
fn custom(ev: &mut Evaluator, c: &Constraint) -> Result<DMat4> {
    let o = c.props.object("space_object").ok_or_else(|| XenError::not_found("the object of its Custom Space (set space_object)"))?; let b = c.props.str("space_subtarget").to_string(); Ok(at(ev, o, &b, 0.0, false)?.matrix)
}
fn target_in_space(ev: &mut Evaluator, own: &Owner, c: &Constraint, t: &Target) -> Result<DMat4> {
    let s = c.props.str("target_space");
    match s {
        "WORLD" | "" => Ok(t.matrix),
        "CUSTOM" => Ok(custom(ev, c)?.inverse() * t.matrix),
        "LOCAL_OWNER_ORIENT" => {
            let sp = ev.target_spaces(t.object, t.bone)?; let m = sp.enter(&t.matrix, "LOCAL"); if t.bone.is_none() { return Ok(m); }
            // Turn the motion from the target's rest axes into the owner's.
            let d = own.spaces.rest_axes().transpose() * sp.rest_axes(); Ok(compose(d * m3(&m) * d.transpose(), d * loc(&m)))
        }
        s => Ok(ev.target_spaces(t.object, t.bone)?.enter(&t.matrix, s)),
    }
}

fn axis_of(s: &str) -> (usize, f64) { (if s.ends_with('X') { 0 } else if s.ends_with('Y') { 1 } else { 2 }, if s.contains("NEG") { -1.0 } else { 1.0 }) }
/// Asks for `<pre>_x<post>`, `_y` and `_z`, without making strings for it: this runs for every constraint in every frame.
fn each<T>(pre: &str, post: &str, f: impl Fn(&str) -> T) -> [T; 3] {
    let mut b = [0u8; 48]; let (n, m) = (pre.len(), post.len()); if n + m + 2 > b.len() { return ["x", "y", "z"].map(|a| f(&format!("{pre}_{a}{post}"))); }
    b[..n].copy_from_slice(pre.as_bytes()); b[n] = b'_'; b[n + 2..n + 2 + m].copy_from_slice(post.as_bytes()); [b'x', b'y', b'z'].map(|a| { b[n + 1] = a; f(std::str::from_utf8(&b[..n + 2 + m]).unwrap_or("")) })
}
fn xyz(c: &Constraint, pre: &str) -> [bool; 3] { each(pre, "", |k| c.props.bool(k)) }
fn num3(c: &Constraint, pre: &str, post: &str) -> DVec3 { DVec3::from_array(each(pre, post, |k| c.props.f32(k) as f64)) }
fn world_axis(i: usize) -> DVec3 { [DVec3::X, DVec3::Y, DVec3::Z][i] }
/// New rotation, same size.
fn with_rotation(m: &DMat4, r: DMat3) -> DMat4 { compose(scale_cols(&r, sizes(&m3(m))), loc(m)) }
fn clamp_angle(a: f64, lo: f64, hi: f64) -> f64 {
    use std::f64::consts::TAU;
    if hi - lo >= TAU { return a; } if hi < lo { return a.max(lo).min(hi); }
    // Turn the angle by whole circles into the range, else take the nearer limit going round.
    let r = lo + (a - lo).rem_euclid(TAU); if r <= hi { r } else if r - hi < lo + TAU - r { hi } else { lo }
}
pub(crate) fn track_axes(dir: DVec3, up: DVec3, axis: usize, up_axis: usize, neg: f64) -> DMat3 {
    let n = if dir.length() < 1e-12 { DVec3::Z } else { dir.normalize() } * neg;
    let pick = |u: DVec3| (u - n * u.dot(n)).try_normalize().filter(|_| (u - n * u.dot(n)).length() > 1e-6); let u = pick(up).or_else(|| pick(DVec3::Y)).unwrap_or_else(|| n.any_orthonormal_vector());
    if axis == up_axis { return DMat3::IDENTITY; }
    let mut r = DMat3::IDENTITY; let k = 3 - axis - up_axis; *r.col_mut(axis) = n; *r.col_mut(up_axis) = u;
    *r.col_mut(k) = if (axis + 1) % 3 == up_axis { n.cross(u) } else { u.cross(n) }; r
}

/// One constraint at full influence: world matrix in, world matrix out. None: it does not apply.
fn one(ev: &mut Evaluator, own: &Owner, world: &DMat4, c: &Constraint) -> Result<Option<DMat4>> {
    let p = &c.props; let f = |k: &str| p.f32(k) as f64;
    if c.kind == "ARMATURE" { return armature(ev, own, world, c).map(Some); }
    let needs = !matches!(c.kind.as_str(), "LIMIT_LOCATION" | "LIMIT_ROTATION" | "LIMIT_SCALE" | "MAINTAIN_VOLUME" | "PIVOT" | "ACTION");
    let t = target(ev, c)?; if needs && t.is_none() { return Ok(None); }
    // Child Of takes a bone in pose space and gives a world matrix; its inverse holds the armature's place.
    let os = if c.kind == "CHILD_OF" && own.bone.is_some() { "POSE" } else if c.kind == "ACTION" { if own.bone.is_some() { "LOCAL" } else { "WORLD" } } else if p.str("owner_space").is_empty() { "WORLD" } else { p.str("owner_space") }; let cs = if os == "CUSTOM" { Some(custom(ev, c)?) } else { None };
    let m = match cs { Some(s) => s.inverse() * *world, None => own.spaces.enter(world, os) };
    let tm = match &t { Some(t) => target_in_space(ev, own, c, t)?, None => DMat4::IDENTITY }; let (o3, ol) = (m3(&m), loc(&m)); let tl = loc(&tm);
    let own_order = order_of(own.mode);
    let out = match c.kind.as_str() {
        "COPY_LOCATION" => {
            let (on, inv) = (xyz(c, "use"), xyz(c, "invert")); let mut l = ol;
            for i in 0..3 { if on[i] { l[i] = tl[i] * if inv[i] { -1.0 } else { 1.0 } + if p.bool("use_offset") { ol[i] } else { 0.0 }; } } compose(o3, l)
        }
        "COPY_ROTATION" => {
            let order = euler_order(p.str("euler_order")).unwrap_or(own_order); let (on, inv) = (xyz(c, "use"), xyz(c, "invert")); let mix = if p.bool("use_offset") && p.str("mix_mode") == "REPLACE" { "OFFSET" } else { p.str("mix_mode") };
            let (or, osz) = rot_size(&o3); let mut tr = rot_size(&m3(&tm)).0; if (tr.x_axis.dot(tr.y_axis)).abs() + tr.y_axis.dot(tr.z_axis).abs() + tr.x_axis.dot(tr.z_axis).abs() > 1e-9 { tr = orthogonalize(&tr, 1, true); }
            let oe = mat_euler(&or, order); let te = mat_euler_near(&tr, order, oe);
            let e = |f: &dyn Fn(usize, f64) -> f64, off: DVec3| { let mut e = off; for i in 0..3 { if on[i] { e[i] = f(i, te[i] * if inv[i] { -1.0 } else { 1.0 }); } } e };
            let r = match mix {
                // The older way of adding: axis after axis, the owner's angle turns the target's rotation as it is by then.
                "OFFSET" => { let mut e = te; for i in 0..3 { if !on[i] { e[i] = oe[i]; continue; } e = mat_euler_near(&(euler_mat(e, order) * axis_rot(i, oe[i])), order, e); if inv[i] { e[i] = -e[i]; } } euler_mat(e, order) }
                "ADD" => euler_mat(e(&|i, v| v + oe[i], oe), order),
                "BEFORE" => euler_mat(e(&|_, v| v, DVec3::ZERO), order) * or, "AFTER" => or * euler_mat(e(&|_, v| v, DVec3::ZERO), order),
                _ => if on == [true; 3] && inv == [false; 3] { tr } else { euler_mat(e(&|_, v| v, oe), order) },
            };
            compose(scale_cols(&r, osz), ol)
        }
        "COPY_SCALE" => {
            let on = xyz(c, "use"); let (os, mut s) = (sizes(&o3), sizes(&m3(&tm))); if on == [false; 3] { return Ok(None); }
            if p.bool("use_make_uniform") { let t = if on == [true; 3] { m3(&tm).determinant().abs() } else { (0..3).map(|i| if on[i] { s[i] } else { 1.0 }).product() }; s = DVec3::splat(t.cbrt()); }
            let pw = f("power"); s = s.powf(pw); if p.bool("use_offset") { s = if p.bool("use_add") { s + os - DVec3::ONE } else { s * os }; }
            let on = if p.bool("use_make_uniform") { [true; 3] } else { on }; let mut k = DVec3::ONE; for i in 0..3 { if on[i] && os[i] != 0.0 { k[i] = s[i] / os[i]; } } compose(scale_cols(&o3, k), ol)
        }
        "COPY_TRANSFORMS" => {
            let tm = if p.bool("remove_target_shear") { compose(orthogonalize(&m3(&tm), 1, false), tl) } else { tm };
            constraint_more::mix(match p.str("mix_mode") { "" => "REPLACE", s => s }, &m, &tm)
        }
        "CHILD_OF" => {
            let (l, r, s) = (xyz(c, "use_location"), xyz(c, "use_rotation"), xyz(c, "use_scale")); let mut par = tm; let mut inv = match p.get("inverse_matrix") { Some(PropValue::Floats(v)) => mat_from_rows(v), _ => None }.unwrap_or(DMat4::IDENTITY);
            if [l, r, s] != [[true; 3]; 3] {
                // Switched-off channels are dropped from the parent and from the stored inverse alike.
                let order = t.as_ref().map(|t| order_of(t.mode)).unwrap_or(RotationMode::Xyz); let pick = |on: [bool; 3], v: DVec3, d: f64| DVec3::from_array([0, 1, 2].map(|i| if on[i] { v[i] } else { d }));
                let cut = |m: &DMat4, order: RotationMode| { let (q, z) = rot_size(&m3(m)); compose(scale_cols(&euler_mat(pick(r, mat_euler(&q, order), 0.0), order), pick(s, z, 1.0)), pick(l, loc(m), 0.0)) }; par = cut(&tm, order); inv = cut(&inv, own_order);
            }
            // "Set Inverse" is still to be done: the owner stays where it is, and the inverse is noted.
            if p.bool("set_inverse_pending") { let v = mat_to_rows(&(par.inverse() * match &own.spaces { Spaces::Bone { world, .. } => *world, _ => DMat4::IDENTITY })); ev.learn(own, c, "inverse_matrix", PropValue::Floats(v)); return Ok(None); }
            let mut m = par * inv * m; for i in 0..3 { if !l[i] { m.w_axis[i] = ol[i]; } } if own.bone.is_some() { return Ok(Some(m)); } m
        }
        "DAMPED_TRACK" => { let (a, n) = axis_of(p.str("track_axis")); let d = tl - ol; let v = o3.col(a) * n; if d.length() < 1e-12 { return Ok(None); } compose(damped(v, d, &o3, a) * o3, ol) }
        "TRACK_TO" => {
            let (a, n) = axis_of(p.str("track_axis")); let (u, _) = axis_of(p.str("up_axis")); let up = if p.bool("use_target_z") { tm.z_axis.truncate() } else { DVec3::Z };
            if a == u { return Err(XenError::invalid("its track axis and up axis are the same; choose another up_axis")); } with_rotation(&m, track_axes(tl - ol, up, a, u, n))
        }
        "LOCKED_TRACK" => {
            let ((a, n), (k, _)) = (axis_of(p.str("track_axis")), axis_of(p.str("lock_axis"))); if a == k { return Err(XenError::invalid("its track axis and lock axis are the same")); }
            let r = normalized(&o3); let lock = r.col(k); let d = tl - ol; let Some(v) = (d - lock * d.dot(lock)).try_normalize() else { return Ok(None) }; let v = v * n; let mut w = DMat3::IDENTITY; *w.col_mut(k) = lock; *w.col_mut(a) = v; let j = 3 - a - k;
            *w.col_mut(j) = if (a + 1) % 3 == k { v.cross(lock) } else { lock.cross(v) };
            with_rotation(&m, w)
        }
        "STRETCH_TO" => { if f("rest_length") == 0.0 { let y = m.y_axis.truncate().length(); if y > 0.0 { ev.learn(own, c, "rest_length", (ol.distance(tl) / y).into()); } } stretch(c, &m, tl)? }
        "LIMIT_LOCATION" => { let (lo, hi, a, b) = (num3(c, "min", ""), num3(c, "max", ""), xyz(c, "use_min"), xyz(c, "use_max")); let mut l = ol; for i in 0..3 { if a[i] { l[i] = l[i].max(lo[i]); } if b[i] { l[i] = l[i].min(hi[i]); } } compose(o3, l) }
        "LIMIT_ROTATION" => {
            let order = euler_order(p.str("euler_order")).unwrap_or(own_order); let (r, s) = rot_size(&orthogonalize(&o3, 1, false)); let mut e = mat_euler(&r, order); let (lo, hi, on) = (num3(c, "min", ""), num3(c, "max", ""), xyz(c, "use_limit"));
            for i in 0..3 { if on[i] { e[i] = if p.bool("use_legacy_behavior") { e[i].max(lo[i]).min(hi[i]) } else { clamp_angle(e[i], lo[i], hi[i]) }; } } compose(scale_cols(&euler_mat(e, order), s), ol)
        }
        "LIMIT_SCALE" => { let (lo, hi, a, b) = (num3(c, "min", ""), num3(c, "max", ""), xyz(c, "use_min"), xyz(c, "use_max")); let s = sizes(&o3); let mut k = DVec3::ONE; for i in 0..3 { let mut v = s[i]; if a[i] { v = v.max(lo[i]); } if b[i] { v = v.min(hi[i]); } if s[i] != 0.0 { k[i] = v / s[i]; } } compose(scale_cols(&o3, k), ol) }
        "LIMIT_DISTANCE" => {
            let d = ol.distance(tl); let r = f("distance"); if r == 0.0 { ev.learn(own, c, "distance", d.into()); } if r == 0.0 || d == 0.0 { return Ok(None); }
            let go = match p.str("limit_mode") { "LIMITDIST_OUTSIDE" => d < r, "LIMITDIST_ONSURFACE" => true, _ => d > r }; if !go { return Ok(None); } compose(o3, tl + (ol - tl) * (r / d))
        }
        "MAINTAIN_VOLUME" => {
            // The free axis keeps its scale; the other two share one factor, whose rule depends on what counts as undeformed.
            let a = axis_of(p.str("free_axis")).0; let s = sizes(&o3); let d = match p.str("mode") { "UNIFORM" => s[a].powi(3), "SINGLE_AXIS" => s[a], _ => s.element_product() }; if d <= 0.0 { return Ok(None); }
            let mut k = DVec3::splat((f("volume") / d).sqrt()); k[a] = 1.0; compose(scale_cols(&o3, k), ol)
        }
        "FLOOR" => {
            let (a, n) = axis_of(p.str("floor_location")); let flat = p.bool("use_rotation"); let (mut l, h) = if flat { (tm.inverse().transform_point3(ol), 0.0) } else { (ol, tl[a]) };
            let lim = h + f("offset"); if (l[a] - lim) * n >= 0.0 { return Ok(None); } l[a] = lim; compose(o3, if flat { tm.transform_point3(l) } else { l })
        }
        "PIVOT" => {
            let r = rot_size(&o3).0; let range = p.str("rotation_range");
            if range != "ALWAYS_ACTIVE" { let e = mat_euler(&r, own_order); let i = axis_of(range).0; if (range.starts_with('N') && e[i] > 0.0) || (!range.starts_with('N') && e[i] < 0.0) { return Ok(None); } }
            let off = DVec3::from_array(p.floats::<3>("offset").map(|x| x as f64)); let pivot = if t.is_some() { tl + off } else if p.bool("use_relative_location") { ol + off } else { off }; // Only the part of the arm across the turn's axis swings.
            let (axis, angle) = quat(&o3).to_axis_angle(); let pivot = if angle != 0.0 { pivot - axis * (pivot - ol).dot(axis) } else { pivot }; compose(o3, pivot + r * (ol - pivot))
        }
        "TRANSFORM" => transform(c, &m, &tm, own_order)?,
        "FOLLOW_PATH" => match follow(ev, c, &m, &t)? { Some(m) => m, None => return Ok(None) },
        "SHRINKWRAP" => match shrinkwrap(ev, own, c, &m, &t, cs)? { Some(m) => m, None => return Ok(None) },
        "ACTION" => match constraint_more::action(ev, own, c, &m, t.is_some().then_some(tm))? { Some(m) => m, None => return Ok(None) },
        "CLAMP_TO" => match constraint_more::clamp_to(ev, c, &m)? { Some(m) => m, None => return Ok(None) }, "GEOMETRY_ATTRIBUTE" => match constraint_more::attribute(ev, c, &m)? { Some(m) => m, None => return Ok(None) },
        "TRANSFORM_CACHE" => return Err(XenError::unsupported("constraint TRANSFORM_CACHE: Alembic and USD caches are not read while evaluating; import the file's animation instead")),
        k => return Err(XenError::unsupported(format!("constraint type {k}"))),
    };
    Ok(Some(leave(own, cs, os, &out)))
}
fn leave(own: &Owner, cs: Option<DMat4>, space: &str, m: &DMat4) -> DMat4 { match cs { Some(s) => s * *m, None => own.spaces.leave(m, space) } }

/// Shortest turn of `from` onto `to`; when they are opposite, about the owner's next axis.
fn damped(from: DVec3, to: DVec3, m: &DMat3, axis: usize) -> DMat3 {
    let (a, b) = (from.normalize_or_zero(), to.normalize_or_zero()); if a.cross(b).length() < 1e-9 && a.dot(b) < 0.0 && let Some(n) = m.col((axis + 1) % 3).try_normalize() { let n = (n - a * n.dot(a)).normalize_or(a.any_orthonormal_vector()); return DMat3::from_axis_angle(n, std::f64::consts::PI); } arc(a, b)
}

fn stretch(c: &Constraint, m: &DMat4, tl: DVec3) -> Result<DMat4> {
    let p = &c.props; let f = |k: &str| p.f32(k) as f64; let o = if p.str("keep_axis") == "SWING_Y" { orthogonalize(&m3(m), 1, false) } else { m3(m) }; let (o3, ol, s) = (normalized(&o), loc(m), sizes(&o)); let v = tl - ol; let d = v.length(); if d == 0.0 || s.y == 0.0 { return Ok(*m); }
    let v = v / d; let d = d / s.y; let rest = if p.f32("rest_length") == 0.0 { d } else { f("rest_length") };
    let b = crate::splineik::bulge(p, rest / d);
    let k = match p.str("volume") { "VOLUME_X" => DVec3::new(b, d / rest, 1.0), "VOLUME_Z" => DVec3::new(1.0, d / rest, b), "NO_VOLUME" => DVec3::new(1.0, d / rest, 1.0), _ => DVec3::new(b.sqrt(), d / rest, b.sqrt()) };
    let r = match p.str("keep_axis") {
        "PLANE_X" => { let z = o3.x_axis.cross(v).normalize_or_zero(); DMat3::from_cols(v.cross(z), v, z) }
        "PLANE_Z" => { let x = v.cross(o3.z_axis).normalize_or_zero(); DMat3::from_cols(x, v, x.cross(v)) }
        _ => damped(o3.y_axis, v, &o3, 1) * o3,
    };
    Ok(compose(scale_cols(&r, s * k), ol))
}

fn transform(c: &Constraint, m: &DMat4, tm: &DMat4, own_order: RotationMode) -> Result<DMat4> {
    let p = &c.props; let suffix = |k: &str| match p.str(k) { "ROTATION" => "_rot", "SCALE" => "_scale", _ => "" }; let (fs, ts) = (suffix("map_from"), suffix("map_to"));
    let v = match fs { "_rot" => { let q = rot_channels(&m3(tm), own_order, p.str("from_rotation_mode"), true); DVec3::new(q[1], q[2], q[3]) } "_scale" => { let (_, s) = rot_size(&m3(tm)); s } _ => loc(tm) };
    let (lo, hi, a, b) = (num3(c, "from_min", fs), num3(c, "from_max", fs), num3(c, "to_min", ts), num3(c, "to_max", ts)); let mut n = DVec3::ZERO;
    for (i, k) in ["map_to_x_from", "map_to_y_from", "map_to_z_from"].iter().enumerate() {
        let j = axis_of(p.str(k)).0; let mut s = if hi[j] != lo[j] { (v[j] - lo[j]) / (hi[j] - lo[j]) } else { 0.0 }; if !p.bool("use_motion_extrapolate") { s = s.clamp(0.0, 1.0); } n[i] = a[i] + s * (b[i] - a[i]);
    }
    let (r, s) = rot_size(&m3(m)); let l = loc(m);
    Ok(match ts {
        "" => compose(m3(m), if p.str("mix_mode") == "REPLACE" { n } else { l + n }),
        "_scale" => compose(scale_cols(&r, if p.str("mix_mode_scale") == "MULTIPLY" { s * n } else { n }), l),
        _ => { let o = euler_order(p.str("to_euler_order")).unwrap_or(own_order); let r = match p.str("mix_mode_rot") { "REPLACE" => euler_mat(n, o), "BEFORE" => euler_mat(n, o) * r, "AFTER" => r * euler_mat(n, o), _ => euler_mat(mat_euler(&r, o) + n, o) }; compose(scale_cols(&r, s), l) }
    })
}

fn armature(ev: &mut Evaluator, own: &Owner, world: &DMat4, c: &Constraint) -> Result<DMat4> {
    let (dq, env, here) = (c.props.bool("use_deform_preserve_volume"), c.props.bool("use_bone_envelopes"), c.props.bool("use_current_location"));
    let at = if here { loc(world) } else { own.rest_head.unwrap_or(loc(world)) }; let mut sum = Blend::new(dq); let mut any = false;
    for t in &c.targets {
        let Some(o) = t.object else { continue }; any = true; let i = ev.bone_index(o, &t.bone)?; let info = ev.arm_info(o)?; let b = &info.bones[i]; let w = ev.world(o)?; let pose = ev.bone(o, i)?; let mut k = t.weight as f64;
        if env { let ob = ev.object(o)?; if let ObjectData::Armature(a) = ob.data && let Some(bone) = ev.armature(a).and_then(|a| a.bones.get(i)) { k *= crate::skin::envelope(bone, w.inverse().transform_point3(at)); } }
        if k > 0.0 { let rest = w * b.rest; let rest = if dq { compose(orthogonalize(&m3(&rest), 1, true), loc(&rest)) } else { rest }; sum.add(&rest, &(w * pose * b.rest_inv * w.inverse()), at, k); }
    }
    if !any { return Ok(*world); }
    match sum.finish() { Some(m) => Ok(m * *world), None => Ok(*world) }
}

/// Weighted mean of transforms: of matrices, or of dual quaternions, which keep volume around twisting joints.
pub struct Blend { dq: bool, m: DMat4, w: f64, real: DQuat, dual: DQuat, scale: DMat4, scaled: f64 }
impl Blend {
    pub fn new(dq: bool) -> Self { let z = DQuat::from_xyzw(0.0, 0.0, 0.0, 0.0); Self { dq, m: DMat4::ZERO, w: 0.0, real: z, dual: z, scale: DMat4::ZERO, scaled: 0.0 } }
    /// `rest` is the bone's rest matrix, along whose axes scale is taken; `at` the point about to be moved.
    pub fn add(&mut self, rest: &DMat4, m: &DMat4, at: DVec3, w: f64) { if self.dq { self.add_dq(&DualQuat::new(rest, m), at, w) } else { self.m += *m * w; self.w += w; } }
    pub fn add_dq(&mut self, q: &DualQuat, at: DVec3, w: f64) {
        self.w += w; let s = if self.real.dot(q.real) < 0.0 { -w } else { w }; let mut dual = q.dual;
        // What the scale does to the point's position joins the rigid part, so the mean of the scales works about the point itself.
        if let Some(mut m) = q.scale { let d = m.transform_point3(at) - at; dual += q.real * DQuat::from_xyzw(d.x, d.y, d.z, 0.0) * 0.5; m.w_axis -= d.extend(0.0); self.scale += m * w; self.scaled += w; }
        self.real += q.real * s; self.dual += dual * s;
    }
    /// None when the weights sum to nothing.
    pub fn finish(&self) -> Option<DMat4> {
        if self.w <= 0.0 { return None; } if !self.dq { return Some(self.m * (1.0 / self.w)); }
        let l = self.real.length(); if l == 0.0 { return None; } let (r, d) = (self.real * (1.0 / l), self.dual * (1.0 / l)); let t = (d * r.conjugate()) * 2.0; let m = compose(DMat3::from_quat(r), DVec3::new(t.x, t.y, t.z));
        Some(if self.scaled > 0.0 { m * ((self.scale + DMat4::IDENTITY * (self.w - self.scaled)) * (1.0 / self.w)) } else { m })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct DualQuat { pub real: DQuat, pub dual: DQuat, pub scale: Option<DMat4> }
impl DualQuat {
    /// Splits a deform matrix into a rigid motion and, first, a scale about the bone's rest frame.
    pub fn new(rest: &DMat4, m: &DMat4) -> Self {
        let pose = *m * *rest; let s = sizes(&m3(&pose)); let rigid = (s - sizes(&m3(rest))).abs().max_element() < 1e-4 && m3(m).determinant() > 0.0;
        let (basis, scale) = if rigid { (*m, None) } else { let b = compose(frame_y(&m3(&pose)), loc(&pose)) * rest.inverse(); (b, Some(b.inverse() * *m)) };
        let q = quat(&m3(&basis)); let t = loc(&basis); Self { real: q, dual: DQuat::from_xyzw(t.x, t.y, t.z, 0.0) * q * 0.5, scale }
    }
}

fn follow(ev: &mut Evaluator, c: &Constraint, m: &DMat4, t: &Option<Target>) -> Result<Option<DMat4>> {
    let Some(t) = t else { return Ok(None) }; let ObjectData::Curve(cu) = ev.object(t.object)?.data else { return Err(XenError::invalid("its target is not a curve")) };
    ev.settle(DataRef::Curve(cu))?; let curve = ev.curve(cu).ok_or_else(|| XenError::not_found("the target's curve data"))?; let p = &c.props; let len = curve.props.f32("path_duration").max(1.0) as f64;
    let path = spline::Path::new(curve)?;
    let mut u = if p.bool("use_fixed_location") { p.f32("offset_factor") as f64 } else { let time = curve.props.f32("eval_time") as f64 / len; let time = if curve.props.bool("use_path_clamp") { time.clamp(0.0, 1.0) } else { time }; time - p.f32("offset") as f64 / len };
    if !path.cyclic { u = u.clamp(0.0, 1.0); }
    let s = path.at(u); let mut r = DMat3::IDENTITY; if p.bool("use_curve_follow") { let ((a, n), (b, _)) = (axis_of(p.str("forward_axis")), axis_of(p.str("up_axis"))); if a == b { return Err(XenError::invalid("its forward axis and up axis are the same")); } r = track_axes(s.tangent, s.up, a, b, n); }
    if p.bool("use_curve_radius") { r *= s.radius; }
    let o = t.matrix * compose(r, s.position) * *m; if p.bool("use_curve_radius") { return Ok(Some(o)); }
    // Undo what the curve object's own scale did.
    let (a, b) = (sizes(&m3(m)), sizes(&m3(&o))); let k = DVec3::from_array([0, 1, 2].map(|i| if b[i] != 0.0 { a[i] / b[i] } else { 1.0 })); Ok(Some(compose(scale_cols(&m3(&o), k), loc(&o))))
}

fn shrinkwrap(ev: &mut Evaluator, own: &Owner, c: &Constraint, m: &DMat4, t: &Option<Target>, cs: Option<DMat4>) -> Result<Option<DMat4>> {
    let Some(t) = t else { return Ok(None) }; let p = &c.props; let Some(g) = ev.geometry() else { return Err(XenError::invalid("Shrinkwrap needs evaluated meshes: use xen_eval, not xen_anim alone")) };
    if cs.is_some() || !matches!(p.str("owner_space"), "WORLD" | "") { return Err(XenError::unsupported("Shrinkwrap with an owner space other than World")); }
    let (inv, co) = (t.matrix.inverse(), loc(m)); let l = inv.transform_point3(co); let dist = p.f32("distance") as f64; let world_normal = |n: DVec3| m3(&t.matrix).inverse().transpose() * n;
    // Distances are measured in the target's space, for Project in the owner's; `space` leads from there to the world.
    let (space, at, hit, normal, turn) = match p.str("shrinkwrap_type") {
        "NEAREST_VERTEX" => { let Some(h) = g.nearest(ev, t.object, l, true)? else { return Ok(None) }; let d = l.distance(h.position); return Ok(Some(compose(m3(m), t.matrix.transform_point3(if d > 1e-12 { l.lerp(h.position, (d - dist) / d) } else { h.position })))); }
        "NEAREST_SURFACE" => { let Some(h) = g.nearest(ev, t.object, l, false)? else { return Ok(None) }; (t.matrix, l, h.position, h.normal, world_normal(h.normal)) }
        "PROJECT" => {
            let (a, n) = axis_of(p.str("project_axis")); let axis = world_axis(a) * n;
            let d = match p.str("project_axis_space") { "WORLD" => axis, "LOCAL" => match &own.spaces { Spaces::Object { .. } => rot_size(&m3(m)).0 * axis, s => m3(&s.leave(&DMat4::IDENTITY, "LOCAL")) * axis }, s => m3(&own.spaces.leave(&DMat4::IDENTITY, s)) * axis }.normalize_or_zero(); let limit = p.f32("project_limit") as f64; let mut best: Option<(f64, SurfaceHit)> = None;
            for s in if p.bool("use_project_opposite") { vec![1.0, -1.0] } else { vec![1.0] } {
                let dl = m3(&inv) * (d * s);
                for h in g.ray(ev, t.object, l, dl)? {
                    let front = h.flat.dot(dl) < 0.0; let invert = s < 0.0 && p.bool("use_invert_cull"); let cull = p.str("cull_face"); if (cull == "FRONT" && front != invert) || (cull == "BACK" && front == invert) { continue; }
                    let k = t.matrix.transform_point3(h.position).distance(co); if limit > 0.0 && k > limit { break; } if best.is_none_or(|b| k < b.0) { best = Some((k, h)); } break;
                }
            }
            let Some((_, h)) = best else { return Ok(None) }; if m3(m).determinant().abs() < 1e-30 { return Ok(None); } let w = world_normal(h.normal); (*m, DVec3::ZERO, m.inverse().transform_point3(t.matrix.transform_point3(h.position)), (m3(m).transpose() * w).normalize_or_zero(), w)
        }
        k => return Err(XenError::unsupported(format!("Shrinkwrap mode {k}"))),
    };
    let off = at - hit; let side = off.dot(normal); let out = off.normalize_or_zero() * dist;
    let l = match p.str("wrap_mode") {
        "INSIDE" => if side > 0.0 { hit - out } else if off.length() < dist { hit + out } else { at }, "OUTSIDE" => if side < 0.0 { hit - out } else if off.length() < dist { hit + out } else { at }, "OUTSIDE_SURFACE" => if side >= 0.0 { hit + out } else { hit - out }, "ABOVE_SURFACE" => hit + normal * dist, _ => hit + out,
    };
    // Blender takes the normal into the owner's space as a normal but back as a direction, so an unevenly scaled owner does not
    // track it exactly.
    let l = space.transform_point3(l); if !p.bool("use_track_normal") { return Ok(Some(compose(m3(m), l))); } let (a, s) = axis_of(p.str("track_axis")); let to = m3(m) * (m3(m).transpose() * turn);
    Ok(Some(compose(arc(m3(m).col(a) * s, to) * m3(m), l)))
}
