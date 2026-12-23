//! Bendy bones: a bone cut into segments along a cubic curve between two handles. The rules were measured on Blender (tests/cases/anim_bones.py):
//! the handles have the length that makes the curve a circular arc, and the segments are equally long.
use crate::{bone::bone_matrix, math::*, path};
use xen_core::{glam::DMat3, *};

/// Matrices at the ends of the segments, in the bone's own space: `n + 1` for `n` segments, at rest and posed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bend { pub rest: Vec<DMat4>, pub pose: Vec<DMat4> }

/// One end: the direction in which the curve leaves (or arrives), and the twist about it.
#[derive(Clone, Copy)]
struct Handle { dir: DVec3, roll: f64 }
#[derive(Clone, Copy)]
struct End { handle: Handle, ease: f64, curve: DVec3, scale: DVec3, /// Its scale along the bone without that of the handle bone: all that `use_scale_easing` counts.
    own: f64 }

fn twist(y: DVec3, m: &DMat3) -> f64 { let r = arc(DVec3::Y, y).transpose() * *m; (r.z_axis.x - r.x_axis.z).atan2(r.z_axis.z + r.x_axis.x) }
/// The matrices along the curve for a bone of length `l`.
fn lay(l: f64, n: usize, a: End, b: End) -> Vec<DMat4> {
    const STEPS: usize = 32; let angle = a.handle.dir.angle_between(b.handle.dir); let k = l * if angle < 1e-4 { 1.0 / 3.0 } else { 4.0 / 3.0 * (angle / 4.0).tan() / (2.0 * (angle / 2.0).sin()) };
    let end = DVec3::Y * l; let h1 = a.handle.dir * k * a.ease + a.curve; let p2 = end - b.handle.dir * k * b.ease + b.curve; let at = |u: f64| { let r = 1.0 - u; h1 * (3.0 * r * r * u) + p2 * (3.0 * r * u * u) + end * (u * u * u) };
    let mut len = [0.0; STEPS + 1]; let mut last = DVec3::ZERO; for i in 1..=STEPS { let p = at(i as f64 / STEPS as f64); len[i] = len[i - 1] + p.distance(last); last = p; }
    // Scales along the bone change the lengths of the segments between them.
    let ratio = if a.scale.y > 0.0 && b.scale.y > 0.0 { b.scale.y / a.scale.y } else { 1.0 }; let mut stop = vec![0.0; n + 1]; for i in 0..n { stop[i + 1] = stop[i] + ratio.powf(i as f64 / (n.max(2) - 1) as f64); } let whole = stop[n];
    let mut j = 0; (0..=n).map(|i| {
        let want = stop[i] / whole * len[STEPS]; while j + 1 < STEPS && len[j + 1] < want { j += 1; } let d = len[j + 1] - len[j]; let u = ((j as f64 + if d > 0.0 { (want - len[j]) / d } else { 0.0 }) / STEPS as f64).clamp(0.0, 1.0); let r = 1.0 - u;
        let t = h1 * (r * r) + (p2 - h1) * (2.0 * r * u) + (end - p2) * (u * u); let f = i as f64 / n as f64; let s = a.scale.lerp(b.scale, f);
        compose(scale_cols(&(arc(DVec3::Y, t.try_normalize().unwrap_or(DVec3::Y)) * DMat3::from_rotation_y(a.handle.roll * (1.0 - f) + b.handle.roll * f)), DVec3::new(s.x, 1.0, s.z)), at(u))
    }).collect()
}

struct Side { bone: String, kind: String }
fn count(b: &Bone) -> i32 { b.props.i32("bbone_segments").max(1) }
fn side(arm: &Armature, b: &Bone, start: bool) -> Option<Side> {
    let end = if start { "start" } else { "end" }; let kind = b.props.str(&format!("bbone_handle_type_{end}")); let named = |k: &str| Some(Side { bone: b.props.str(&format!("bbone_custom_handle_{end}")).to_string(), kind: k.into() }).filter(|s| arm.bone(&s.bone).is_some());
    match kind { "ABSOLUTE" | "RELATIVE" | "TANGENT" => named(kind), _ if start => b.parent.clone().filter(|_| b.use_connect).map(|p| Side { bone: p, kind: "AUTO".into() }), _ => arm.bones.iter().find(|c| c.use_connect && c.parent.as_deref() == Some(&b.name)).map(|c| Side { bone: c.name.clone(), kind: "AUTO".into() }) }
}
/// `own` and `other` in armature space without scale; `rest` tells the handle bone's rest place, for handles that count from there.
fn handle(l: f64, own: &DMat4, s: &Side, h: &Bone, other: &DMat4, rest: &DMat4, start: bool) -> Handle {
    let inv = own.inverse(); let m = inv * *other; let len = h.head.distance(h.tail) as f64; let (r, head) = (normalized(&m3(&m)), loc(&m)); let tail = head + m.y_axis.truncate() * len; let end = DVec3::Y * l;
    let smooth = count(h) > 1 && matches!(s.kind.as_str(), "AUTO");
    let dir = match (s.kind.as_str(), start) { ("ABSOLUTE", true) => -head, ("ABSOLUTE", false) => tail - end, ("RELATIVE", _) => { let d = m3(&inv) * (loc(other) - loc(rest)); if d.length_squared() > 1e-16 { d } else { DVec3::Y } } ("AUTO", true) if smooth => end - head, ("AUTO", false) if smooth => tail, _ => r.y_axis };
    let dir = dir.try_normalize().unwrap_or(DVec3::Y); Handle { dir, roll: if smooth && start { 0.0 } else { twist(dir, &r) } }
}

/// The bones whose matrices shape a bone's bend, itself first; none for bones of one segment.
pub fn neighbours(arm: &Armature, name: &str) -> Vec<String> { match arm.bone(name) { Some(b) if count(b) > 1 => std::iter::once(b.name.clone()).chain([true, false].into_iter().filter_map(|s| side(arm, b, s).map(|s| s.bone))).collect(), _ => vec![] } }
/// None for bones of one segment. `pose` gives the posed matrices (armature space), `props` the pose bones' own settings.
pub fn bend(arm: &Armature, ob: Option<&Object>, name: &str, pose: &dyn Fn(&str) -> Option<DMat4>) -> Option<Bend> {
    let b = arm.bone(name)?; let n = count(b) as usize; if n < 2 { return None; }
    let p = ob.map(|o| path::pose_bone(o, name)); let len = b.head.distance(b.tail) as f64; let (start, end) = (side(arm, b, true), side(arm, b, false)); let rest_of = |n: &str| arm.bone(n).map(bone_matrix).unwrap_or(DMat4::IDENTITY);
    let v3 = |g: &PropBag, k: &str| g.get(k).and_then(|v| v.as_floats()).filter(|v| v.len() == 3).map(|v| DVec3::new(v[0], v[1], v[2])).unwrap_or(DVec3::ONE); let bits = |k: &str| b.props.get(k).and_then(|v| v.as_floats()).map(|v| [0, 1, 2].map(|i| v.get(i).is_some_and(|x| *x != 0.0))).unwrap_or([false; 3]);
    let make = |posed: bool| {
        let place = |n: &str| if posed { pose(n).unwrap_or_else(|| rest_of(n)) } else { rest_of(n) }; let own = place(name); let s = if posed { sizes(&m3(&own)) } else { DVec3::ONE }; let l = len * s.y; let bare = compose(normalized(&m3(&own)), loc(&own));
        let get = |k: &str| b.props.f32(k) as f64 + if posed { p.and_then(|p| path::bone_prop(p, k)).and_then(|v| v.as_f64()).unwrap_or(0.0) } else { 0.0 };
        let one = |side: &Option<Side>, at_start: bool| {
            let (a, io) = if at_start { ("start", "in") } else { ("end", "out") }; let mut h = Handle { dir: DVec3::Y, roll: 0.0 }; let mut scale = v3(&b.props, &format!("bbone_scale{io}")); let mut ease = get(&format!("bbone_ease{io}")); if posed && let Some(p) = p { scale *= path::bone_prop(p, &format!("bbone_scale{io}")).and_then(|v| v.as_floats()).filter(|v| v.len() == 3).map(|v| DVec3::new(v[0], v[1], v[2])).unwrap_or(DVec3::ONE); }
            let own = scale.y; let mut curve = DVec3::new(get(&format!("bbone_curve{io}x")), 0.0, get(&format!("bbone_curve{io}z"))) * s;
            if let Some(sd) = side && let Some(hb) = arm.bone(&sd.bone) {
                let m = place(&sd.bone); h = handle(l, &bare, sd, hb, &m, &rest_of(&sd.bone), at_start);
                if posed { let z = ob.and_then(|o| o.pose.get(&sd.bone)).map(|p| p.trs.scale.as_dvec3()).unwrap_or(DVec3::ONE); let on = bits(&format!("bbone_handle_use_scale_{a}")); for i in 0..3 { if on[i] { scale[i] *= z[i]; } } if b.props.bool(&format!("bbone_handle_use_ease_{a}")) { ease *= z.y; curve *= z.y; } }
            }
            h.roll += get(&format!("bbone_roll{io}")); End { handle: h, ease, curve, scale, own }
        };
        let (mut a, mut z) = (one(&start, true), one(&end, false));
        // The twist at the end of the parent carries on where asked to.
        if b.props.bool("use_endroll_as_inroll") && let Some(q) = start.as_ref().and_then(|s| arm.bone(&s.bone)) { a.handle.roll += q.props.f32("bbone_rollout") as f64 + if posed { ob.and_then(|o| path::bone_prop(path::pose_bone(o, &q.name), "bbone_rollout")).and_then(|v| v.as_f64()).unwrap_or(0.0) } else { 0.0 }; }
        if b.props.bool("use_scale_easing") { for e in [&mut a, &mut z] { e.ease *= e.own; e.curve *= e.own; } } let mut out = lay(l, n, a, z); if s != DVec3::ONE { let (up, down) = (DMat4::from_scale(s), DMat4::from_scale(DVec3::ONE / s.max(DVec3::splat(1e-12)))); for m in &mut out { *m = down * *m * up; } } out
    };
    Some(Bend { rest: make(false), pose: make(true) })
}
/// The matrix at `u` of 0..1 along the posed bone, between those of the segments' ends.
pub fn along(m: &[DMat4], u: f64) -> DMat4 { let n = m.len() - 1; let f = (u * n as f64).clamp(0.0, n as f64); let i = (f as usize).min(n - 1); m[i] * (1.0 - (f - i as f64)) + m[i + 1] * (f - i as f64) }
