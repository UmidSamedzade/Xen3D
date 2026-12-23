//! Spline IK: a chain of bones laid along a curve, root first, each bone turned the short way from where its new parent carries it.
use crate::{constraint, graph::*, math::*, path, spline};
use xen_core::*;

/// `bones` root first; `owner` has constraint number `at`.
#[derive(Clone, Debug)]
pub(crate) struct Chain { pub bones: Vec<usize>, pub owner: usize, pub at: usize }

/// The chains of an armature object; a bone belongs to the first that claims it.
pub(crate) fn chains(arm: &ArmInfo, ob: &Object, taken: &[Option<usize>]) -> (Vec<Chain>, Vec<Option<usize>>) {
    let mut all: Vec<Chain> = vec![]; let mut of = vec![None; arm.bones.len()];
    for (i, b) in arm.bones.iter().enumerate() {
        let Some(at) = path::pose_bone(ob, &b.name).constraints.iter().position(|c| c.kind == "SPLINE_IK" && !c.mute && c.props.object("target").is_some()) else { continue };
        let count = path::pose_bone(ob, &b.name).constraints[at].props.i32("chain_count").max(0) as usize; let mut bones = vec![]; let mut k = Some(i); while let Some(b) = k { if (count > 0 && bones.len() == count) || of[b].is_some() || taken[b].is_some() { break; } bones.push(b); k = arm.bones[b].parent; }
        if bones.is_empty() { continue; } bones.reverse(); for &b in &bones { of[b] = Some(all.len()); } all.push(Chain { bones, owner: i, at });
    }
    (all, of)
}

/// Blender's bulge: how much the sides give for a stretch of `ratio` (new length over old, inverted).
pub(crate) fn bulge(p: &PropBag, ratio: f64) -> f64 {
    let f = |k: &str| p.f32(k) as f64; let mut b = ratio.powf(f("bulge")); let smooth = f("bulge_smooth"); let half = std::f64::consts::FRAC_PI_2;
    // Beyond 1 the bulge meets its limit hard, softly, or a mix.
    if b > 1.0 && p.bool("use_bulge_max") { let top = f("bulge_max").max(1.0); let r = top - 1.0; let soft = 1.0 + r * (if r > 0.0 { (b - 1.0) / r } else { 0.0 }).atan() / half; let hard = b.min(top); b = soft * smooth + hard * (1.0 - smooth); }
    if b < 1.0 && p.bool("use_bulge_min") { let low = f("bulge_min").clamp(0.0, 1.0); let r = 1.0 - low; let soft = 1.0 - r * (if r > 0.0 { (1.0 - b) / r } else { 0.0 }).atan() / half; let hard = b.max(low); b = soft * smooth + hard * (1.0 - smooth); } b
}

impl Evaluator<'_> {
    pub(crate) fn solve_chain(&mut self, o: Id<Object>, arm: &std::sync::Arc<ArmInfo>, chain: &Chain) -> Result<Vec<DMat4>> {
        let name = arm.bones[chain.owner].name.clone(); let cons = self.bone_constraints(o, &name)?; let c = &cons[chain.at]; let p = &c.props; let w = c.influence as f64;
        let above = match arm.bones[chain.bones[0]].parent { Some(q) => Some((q, self.bone(o, q)?)), None => None };
        // Where the bones are without the curve: their sizes stay what counts below.
        let mut old: Vec<DMat4> = Vec::with_capacity(chain.bones.len()); for (k, &b) in chain.bones.iter().enumerate() { let up = if k == 0 { above } else { Some((chain.bones[k - 1], old[k - 1])) }; old.push(self.bone_before_ik_on(o, arm, b, up)?); }
        if w <= 0.0 { return Ok(old); }
        let wrong = |m: String| XenError::invalid(format!("Spline IK '{}' of bone '{name}': {m}", c.name)); let Some(target) = p.object("target") else { return Ok(old) }; // With a chain offset Blender takes the curve as if its object were not moved.
        let to = self.world(o)?.inverse() * if p.bool("use_chain_offset") { DMat4::IDENTITY } else { constraint::at_matrix(self, target, "")? };
        let ObjectData::Curve(cu) = self.object(target)?.data else { return Err(wrong("its target is not a curve".into())) }; self.settle(DataRef::Curve(cu))?; let line = spline::Path::new(self.curve(cu).ok_or_else(|| wrong("its curve was deleted".into()))?).map_err(|e| wrong(e.to_string()))?;
        let at = |u: f64| { let q = line.at(u.clamp(0.0, 1.0)); (to.transform_point3(q.position), q.radius) }; let n = chain.bones.len(); let len = |k: usize| arm.bones[chain.bones[k]].length; let total: f64 = (0..n).map(len).sum(); let bound = p.get("joint_bindings").and_then(|v| v.as_floats()).filter(|v| v.len() == n + 1).map(|v| v.to_vec());
        let joints: Vec<f64> = match bound { Some(v) => v, None => { let mut u = vec![0.0]; for k in 0..n { u.push(u[k] + if p.bool("use_even_divisions") || total == 0.0 { 1.0 / n as f64 } else { len(k) / total }); } u } };
        let (fit, sides) = (p.str("y_scale_mode"), p.str("xz_scale_mode")); let mut out: Vec<DMat4> = Vec::with_capacity(n); let mut u = joints[0]; let mut shift = DVec3::ZERO; let mut last = at(u).0; let mut near = line.at(u.clamp(0.0, 1.0)).position;
        for (k, &b) in chain.bones.iter().enumerate() {
            let info = &arm.bones[b]; let base = if k == 0 { old[0] } else { let q = &out[k - 1]; let carried = compose(scale_cols(&normalized(&m3(q)), sizes(&m3(&old[k - 1]))), loc(q)); let mut m = self.bone_before_ik_on(o, arm, b, Some((chain.bones[k - 1], carried)))?; // The tail of the bone before takes the head along.
                m.w_axis += (q.y_axis - carried.y_axis) * len(k - 1); m };
            let size = sizes(&m3(&base)); let (head, r0) = at(u); let (tail, r1, reach);
            if fit == "FIT_CURVE" || fit.is_empty() { let v = joints[k + 1]; let q = at(v); (tail, r1) = q; reach = tail.distance(head); u = v; }
            else {
                // The bone keeps a length of its own: its tail is where a ball of that radius about the joint meets the curve, in the curve's own space.
                let want = len(k) * if fit == "BONE_ORIGINAL" { size.y } else { 1.0 }; let q = along(&line, u, near, want); u = q.0; near = q.1; tail = to.transform_point3(q.1); r1 = at(u).1; reach = tail.distance(last);
            }
            let from = if fit == "FIT_CURVE" || fit.is_empty() { head } else { last }; let dir = (tail - from).normalize_or(base.y_axis.truncate().normalize_or_zero()); last = tail;
            let y = if len(k) > 0.0 { reach / len(k) } else { 1.0 }; let mut s = DVec3::new(1.0, y, 1.0);
            let own = p.bool("use_original_scale"); let side = |e: f64| if own { size.y / y } else { 1.0 / y }.max(0.0).powf(e);
            let k3 = match sides { "BONE_ORIGINAL" => 1.0, "INVERSE_PRESERVE" => if y > 0.0 { side(1.0) } else { 1.0 }, "VOLUME_PRESERVE" => if y > 0.0 { bulge(p, side(1.0)).sqrt() } else { 1.0 }, _ => 1.0 };
            let keep = matches!(sides, "BONE_ORIGINAL") || (own && matches!(sides, "INVERSE_PRESERVE" | "VOLUME_PRESERVE")); s.x = k3 * if keep { size.x } else { 1.0 }; s.z = k3 * if keep { size.z } else { 1.0 };
            if p.bool("use_curve_radius") { s.x *= (r0 + r1) * 0.5; s.z *= (r0 + r1) * 0.5; }
            let y0 = base.y_axis.truncate().normalize_or_zero(); let turn = arc(y0, dir); let turn = if w < 1.0 { let q = glam::DQuat::from_mat3(&turn); let (a, r) = if q.w < 0.0 { -q } else { q }.to_axis_angle(); glam::DMat3::from_axis_angle(a, r * w) } else { turn };
            if k == 0 && p.bool("use_chain_offset") { shift = loc(&base) - head; }
            let place = if k > 0 && (info.connected || w < 1.0) { loc(&base) } else { loc(&base).lerp(head + shift, w) }; out.push(compose(scale_cols(&(turn * normalized(&m3(&base))), size.lerp(s, w)), place));
        }
        Ok(out)
    }
}
/// The first point of the path beyond `u` that lies `want` from `from`: its place on the path (above 1: on the straight line past its end) and where it is.
fn along(line: &spline::Path, u: f64, from: DVec3, want: f64) -> (f64, DVec3) {
    let at = |u: f64| line.at(u.min(1.0)).position; let steps = 512; let mut lo = u;
    if u < 1.0 { for i in 1..=steps { let hi = u + (1.0 - u) * i as f64 / steps as f64; if at(hi).distance(from) >= want { let (mut a, mut b) = (lo, hi); for _ in 0..50 { let m = (a + b) * 0.5; if at(m).distance(from) >= want { b = m } else { a = m } } return (b, at(b)); } lo = hi; } }
    // Past the end: straight on.
    let e = line.at(1.0); let (p, d) = (e.position, e.tangent.normalize_or_zero()); let p = if u > 1.0 { from } else { p }; let q = p - from; let b = q.dot(d); let c = q.length_squared() - want * want; let t = -b + (b * b - c).max(0.0).sqrt(); (2.0, p + d * t.max(0.0))
}
