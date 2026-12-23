//! Inverse kinematics on bone chains, by selectively damped least squares:
//! S. Buss and J.-S. Kim, "Selectively Damped Least Squares for Inverse Kinematics", Journal of Graphics Tools 10(3), 2005.
use crate::{constraint, graph::*, math::*, path};
use std::f64::consts::FRAC_PI_4;
use xen_core::{glam::DMat3, *};

/// Bones whose chains start at the same root, parents first. `effectors`: position in `bones`, owner bone, constraint number.
#[derive(Clone, Debug)]
pub(crate) struct Tree { pub bones: Vec<usize>, pub effectors: Vec<(usize, usize, usize)> }
/// Trees that share bones, solved one after the other.
#[derive(Clone, Debug)]
pub(crate) struct Group { pub bones: Vec<usize>, pub trees: Vec<Tree> }

pub(crate) fn groups(arm: &ArmInfo, ob: &Object) -> (Vec<Group>, Vec<Option<usize>>) {
    let mut trees: Vec<Tree> = vec![];
    for (i, b) in arm.bones.iter().enumerate() {
        for (n, c) in path::pose_bone(ob, &b.name).constraints.iter().enumerate() {
            if c.kind != "IK" || c.mute || c.props.object("target").is_none() { continue; }
            let Some(tip) = (if c.props.bool("use_tail") { Some(i) } else { b.parent }) else { continue };
            let count = c.props.i32("chain_count").max(0) as usize; let mut chain = vec![tip]; while let Some(p) = arm.bones[chain[chain.len() - 1]].parent { if chain.len() == count { break; } chain.push(p); } chain.reverse();
            let t = match trees.iter().position(|t| t.bones[0] == chain[0]) { Some(k) => &mut trees[k], None => { trees.push(Tree { bones: vec![], effectors: vec![] }); let k = trees.len() - 1; &mut trees[k] } };
            for b in chain { if !t.bones.contains(&b) { t.bones.push(b); } } t.bones.sort_unstable(); t.effectors.push((tip, i, n));
        }
    }
    for t in &mut trees { for e in &mut t.effectors { e.0 = t.bones.binary_search(&e.0).unwrap_or(0); } }
    trees.sort_by_key(|t| t.bones[0]);
    let mut groups: Vec<Group> = vec![];
    for t in trees {
        let (mut hit, keep): (Vec<Group>, Vec<Group>) = groups.into_iter().partition(|g| g.bones.iter().any(|b| t.bones.contains(b))); groups = keep;
        let mut g = Group { bones: vec![], trees: vec![] }; for h in &mut hit { g.bones.append(&mut h.bones); g.trees.append(&mut h.trees); } g.bones.extend(&t.bones); g.trees.push(t); g.bones.sort_unstable(); g.bones.dedup(); groups.push(g);
    }
    // Bones between two chains of a group hang from the first and carry the second: they belong to it too.
    for g in &mut groups { let mut add = vec![]; for &b in &g.bones { let mut p = arm.bones[b].parent; let mut run = vec![]; while let Some(q) = p { if g.bones.contains(&q) { add.append(&mut run); break; } run.push(q); p = arm.bones[q].parent; } } g.bones.extend(add); g.bones.sort_unstable(); g.bones.dedup(); }
    let mut of = vec![None; arm.bones.len()]; for (k, g) in groups.iter().enumerate() { for &b in &g.bones { of[b] = Some(k); } }
    (groups, of)
}

/// One bone while solving. Its rotation is parent's * `rest` * `turn`; scale takes no part.
struct Seg { parent: Option<usize>, rest: DMat3, turn: DMat3, start: DVec3, length: f64, axes: Vec<usize>, limit: [Option<(f64, f64)>; 3], weight: [f64; 3], /// How willingly it stretches, and by how much it has.
    stretch: f64, extra: f64, /// Where it is now.
    head: DVec3, rot: DMat3 }
struct Goal { seg: usize, position: Option<(DVec3, f64)>, rotation: Option<(DMat3, f64)>, pole: Option<(DVec3, f64)>, influence: f64 }

/// New armature-space matrices for the tree's bones, given their matrices before IK and that of the root's parent.
pub(crate) fn solve(ev: &mut Evaluator, o: Id<Object>, arm: &ArmInfo, tree: &Tree, now: &[DMat4], root_parent: Option<DMat4>) -> Result<Vec<DMat4>> {
    let inv = ev.world(o)?.inverse(); let mut goals: Vec<Goal> = vec![]; let (mut iterations, mut stretch) = (0usize, false);
    for &(seg, owner, n) in &tree.effectors {
        let name = &arm.bones[owner].name; let cons = ev.bone_constraints(o, name)?; let Some(c) = cons.get(n) else { continue }; if c.mute || c.influence <= 0.0 { continue; }
        let wrap = |e: XenError| match e { XenError::NotFound(m) => XenError::NotFound(format!("IK constraint '{}' of bone '{name}': {m}", c.name)), e => e };
        // The type of the constraint, its limit mode, locks and reference axis are for the iTaSC solver; the standard one leaves them out (measured).
        let Some(t) = c.props.object("target") else { continue }; let sub = c.props.str("subtarget").to_string(); let k = c.influence as f64;
        let m = inv * constraint::at_matrix(ev, t, &sub).map_err(wrap)?; let tip = &now[seg]; let end = loc(tip) + tip.y_axis.truncate() * arm.bones[tree.bones[seg]].length; let (mut goal, mut rot) = (loc(&m), rot_size(&m3(&m)).0);
        let pole = match c.props.object("pole_target") { Some(p) => { let s = c.props.str("pole_subtarget").to_string(); Some((loc(&(inv * constraint::at_matrix(ev, p, &s).map_err(wrap)?)), c.props.f32("pole_angle") as f64)) } None => None };
        // With a pole the finished rotations are blended; without one, the goal itself moves.
        if pole.is_none() && k < 1.0 { goal = end.lerp(goal, k); rot = DMat3::from_quat(quat(&m3(tip)).slerp(quat(&rot), k)); }
        goals.push(Goal { seg, position: c.props.bool("use_location").then_some((goal, c.props.f32("weight") as f64)), rotation: c.props.bool("use_rotation").then_some((rot, c.props.f32("orient_weight") as f64)), pole, influence: if pole.is_some() { k } else { 1.0 } });
        iterations = iterations.max(c.props.i32("iterations").max(0) as usize); stretch |= c.props.bool("use_stretch");
    }
    goals.retain(|g| g.position.is_some() || g.rotation.is_some()); if goals.is_empty() { return Ok(now.to_vec()); }
    let ob = ev.object(o)?; let mut segs: Vec<Seg> = Vec::with_capacity(tree.bones.len()); let mut before = Vec::with_capacity(tree.bones.len());
    for (k, &b) in tree.bones.iter().enumerate() {
        let info = &arm.bones[b]; let pb = path::pose_bone(ob, &info.name); let on = |s: &str| path::bone_prop(pb, s).and_then(|v| v.as_bool()).unwrap_or(false); let num = |s: &str| path::bone_prop(pb, s).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let parent = info.parent.and_then(|p| tree.bones.binary_search(&p).ok()); let r = rot_size(&m3(&now[k])).0; let joint = normalized(&m3(&info.offset));
        // The root's frame is fixed, so it goes into `rest`.
        let (rest, turn, start) = match parent {
            Some(p) => { let q = rot_size(&m3(&now[p])).0; (joint, (q * joint).transpose() * r, q.transpose() * (loc(&now[k]) - loc(&now[p]))) }
            None => { let rest = root_parent.map(|m| rot_size(&m3(&m)).0).unwrap_or(DMat3::IDENTITY) * joint; (rest, rest.transpose() * r, loc(&now[k])) }
        };
        let mut s = Seg { parent, rest, turn, start, length: info.length * now[k].y_axis.truncate().length(), axes: vec![], limit: [None; 3], weight: [1.0; 3], stretch: if stretch { num("ik_stretch") } else { 0.0 }, extra: 0.0, head: DVec3::ZERO, rot: DMat3::IDENTITY };
        for (a, x) in ["x", "y", "z"].iter().enumerate() { if !on(&format!("lock_ik_{x}")) { s.axes.push(a); s.weight[a] = 1.0 - num(&format!("ik_stiffness_{x}")).clamp(0.0, 0.99); } if on(&format!("use_ik_limit_{x}")) { s.limit[a] = Some((num(&format!("ik_min_{x}")), num(&format!("ik_max_{x}")))); } }
        before.push(turn); s.turn = confine(&s, turn); segs.push(s);
    }
    // Lengths are counted in chain lengths, so that turning, stretching and moving weigh alike at any size.
    let unit = goals.iter().map(|g| { let mut on = vec![false; segs.len()]; let mut k = Some(g.seg); while let Some(i) = k { on[i] = true; k = segs[i].parent; } chain(&segs, &on).0 }).fold(0.0, f64::max); let unit = if unit > 0.0 { unit } else { 1.0 };
    for s in &mut segs { s.length /= unit; s.start /= unit; } for g in &mut goals { if let Some(p) = &mut g.position { p.0 /= unit; } if let Some(p) = &mut g.pole { p.0 /= unit; } }
    let whole = iterate(&mut segs, &goals, iterations);
    for s in &mut segs { s.length *= unit; s.start *= unit; s.extra *= unit; }
    // Each bone turns by the change of its own rotation, before its own scale.
    let k = goals.iter().map(|g| g.influence).fold(1.0, f64::min); let mut out: Vec<DMat4> = Vec::with_capacity(segs.len()); let mut shift: Vec<DVec3> = Vec::with_capacity(segs.len());
    for (i, s) in segs.iter().enumerate() {
        let mut d = match s.parent { Some(_) => before[i].transpose() * s.turn, None => (s.rest * before[i]).transpose() * whole * s.rest * s.turn };
        if k < 1.0 { d = DMat3::from_quat(xen_core::glam::DQuat::IDENTITY.slerp(quat(&d), k)); }
        let m = match s.parent { Some(p) => out[p] * now[p].inverse() * now[i], None => now[i] } * { let z = sizes(&m3(&now[i])); let z = if z.min_element() > 1e-9 { z } else { DVec3::ONE }; DMat4::from_mat3(scale_cols(&(DMat3::from_diagonal(DVec3::ONE / z) * d), z)) };
        shift.push(match s.parent { Some(p) => shift[p] + m3(&out[p]).y_axis.normalize_or_zero() * segs[p].extra * k, None => DVec3::ZERO }); out.push(m);
    }
    for (i, s) in segs.iter().enumerate() { let y = if s.length > 0.0 { 1.0 + s.extra * k / s.length } else { 1.0 }; if y != 1.0 || shift[i] != DVec3::ZERO { out[i] = compose(scale_cols(&m3(&out[i]), DVec3::splat(y)), loc(&out[i]) + shift[i]); } }
    Ok(out)
}

/// The nearest rotation the joint's free axes and limits allow.
fn confine(s: &Seg, r: DMat3) -> DMat3 {
    let free = |a: usize| s.axes.contains(&a); let lim = |a: usize, v: f64| match s.limit[a] { Some((lo, hi)) => v.max(lo).min(hi), None => v };
    if s.axes.len() == 3 && s.limit == [None; 3] { return r; }
    let q = quat(&r);
    match (free(0), free(1), free(2)) {
        (false, false, false) => DMat3::IDENTITY,
        (true, false, false) => axis_rot(0, lim(0, swing_twist(q, 0).1)), (false, false, true) => axis_rot(2, lim(2, swing_twist(q, 2).1)), (false, true, false) => axis_rot(1, lim(1, swing_twist(q, 1).1)),
        (x, twist, z) => {
            // A swing across the bone, then a twist about it.
            let (sw, tw) = swing_twist(q, 1); let v = sw.to_scaled_axis(); let v = DVec3::new(if x { lim(0, v.x) } else { 0.0 }, 0.0, if z { lim(2, v.z) } else { 0.0 });
            DMat3::from_quat(xen_core::glam::DQuat::from_scaled_axis(v)) * if twist { axis_rot(1, lim(1, tw)) } else { DMat3::IDENTITY }
        }
    }
}
fn place(segs: &mut [Seg], whole: &DMat3) {
    for i in 0..segs.len() {
        let (pr, head) = match segs[i].parent { Some(p) => { let q = &segs[p]; (q.rot, q.head + q.rot * (segs[i].start + DVec3::Y * q.extra)) } None => (*whole, segs[i].start) };
        let s = &mut segs[i]; s.head = head; s.rot = pr * s.rest * s.turn;
    }
}
/// Length of a chain, gaps between bones included, and its number of joints.
fn chain(segs: &[Seg], on: &[bool]) -> (f64, usize) {
    segs.iter().zip(on).filter(|x| *x.1).fold((0.0, 0), |(l, n), (s, _)| (l + s.length + s.parent.map_or(0.0, |p| (s.start - DVec3::Y * segs[p].length).length()), n + 1 + (s.stretch > 0.0) as usize))
}
fn end(s: &Seg) -> DVec3 { s.head + s.rot.y_axis * (s.length + s.extra) }

/// Turns the whole chain about its root so that it points at the goal, with the root's side (at the pole angle) facing the pole.
fn face_pole(segs: &mut [Seg], g: &Goal, whole: DMat3) -> DMat3 {
    let (Some((pole, angle)), Some((goal, _))) = (g.pole, g.position) else { return whole }; place(segs, &whole);
    let root = &segs[0]; let look = |dir: DVec3, up: DVec3| { let s = dir.cross(up).normalize_or_zero(); DMat3::from_cols(s, s.cross(dir), -dir) };
    let from = look((end(&segs[g.seg]) - root.head).normalize_or_zero(), root.rot.x_axis * angle.cos() + root.rot.z_axis * angle.sin()); let to = look((goal - root.head).normalize_or_zero(), (pole - root.head).normalize_or_zero());
    let r = to * from.transpose() * whole; if (r.determinant() - 1.0).abs() < 1e-6 { r } else { whole }
}

/// Moves the joints toward the goals. Returns the turn of the whole chain about its root that the pole asks for.
fn iterate(segs: &mut [Seg], goals: &[Goal], max: usize) -> DMat3 {
    let pole = if goals.iter().filter(|g| g.position.is_some()).count() == 1 { goals.iter().find(|g| g.pole.is_some() && g.position.is_some()) } else { None };
    let mut whole = DMat3::IDENTITY; if let Some(g) = pole { whole = face_pole(segs, g, whole); }
    // Degrees of freedom: (segment, axis; 3 is stretch).
    let dofs: Vec<(usize, usize)> = segs.iter().enumerate().flat_map(|(i, s)| s.axes.iter().map(move |a| (i, *a)).chain((s.stretch > 0.0).then_some((i, 3)))).collect();
    let above: Vec<Vec<bool>> = goals.iter().map(|g| { let mut v = vec![false; segs.len()]; let mut k = Some(g.seg); while let Some(i) = k { v[i] = true; k = segs[i].parent; } v }).collect();
    // A far goal is approached in steps of half the mean joint length; a bone that stretches is two joints.
    let reach: Vec<f64> = above.iter().map(|v| { let (l, n) = chain(segs, v); l / (2 * n.max(1)) as f64 }).collect();
    let rows = goals.iter().map(|g| g.position.is_some() as usize * 3 + g.rotation.is_some() as usize * 3).sum::<usize>();
    let ease: Vec<f64> = dofs.iter().map(|&(s, a)| if a < 3 { segs[s].weight[a] } else { segs[s].stretch * segs[s].stretch }).collect();
    let (mut j, mut e) = (vec![0.0; rows * dofs.len()], vec![0.0; rows]); let n = dofs.len(); if n == 0 { return whole; }
    for it in 0..max {
        place(segs, &whole); let mut row = 0;
        for (g, (above, reach)) in goals.iter().zip(above.iter().zip(&reach)) {
            let tip = end(&segs[g.seg]); let mut put = |row: usize, w: f64, err: DVec3, f: &dyn Fn(&Seg, usize) -> DVec3| for r in 0..3 { e[row + r] = err[r] * w; for (k, &(s, a)) in dofs.iter().enumerate() { j[(row + r) * n + k] = if above[s] { f(&segs[s], a)[r] * w * ease[k].sqrt() } else { 0.0 }; } };
            if let Some((p, w)) = g.position { let mut d = p - tip; if d.length() > *reach { d *= reach / d.length(); } put(row, w.max(0.0).sqrt(), d, &|s, a| if a < 3 { s.rot.col(a).cross(tip - s.head) } else { s.rot.y_axis }); row += 3; }
            if let Some((r, w)) = g.rotation { let d = r * segs[g.seg].rot.transpose(); let v = DVec3::new(d.y_axis.z - d.z_axis.y, d.z_axis.x - d.x_axis.z, d.x_axis.y - d.y_axis.x) * 0.5; put(row, w.max(0.0).sqrt(), v, &|s, a| if a < 3 { s.rot.col(a) } else { DVec3::ZERO }); row += 3; }
        }
        let step = sdls(&j, &e, rows, &ease); let mut norm = 0f64; let mut turn = vec![DVec3::ZERO; segs.len()];
        for (k, &(s, a)) in dofs.iter().enumerate() { norm = norm.max(step[k].abs() * if a < 3 { 1.0 } else { 100.0 }); if a < 3 { turn[s][a] = step[k]; } else { let q = &mut segs[s]; q.extra = (q.extra + step[k]).max(0.001 - q.length); } }
        for (s, t) in segs.iter_mut().zip(&turn) { let l = t.length(); if l > 0.0 { let r = s.turn * DMat3::from_axis_angle(*t / l, l); s.turn = confine(s, r); } }
        if norm < 1e-3 && it > 10 { break; }
    }
    whole
}

/// One selectively damped step for J * step = e. Rows come in threes, one three an effector part. `ease` weighs the joints
/// (1: free, near 0: stiff); J's columns already carry its square root.
fn sdls(j: &[f64], e: &[f64], rows: usize, ease: &[f64]) -> Vec<f64> {
    let n = ease.len(); let (left, right) = svd(j, rows, n); let mut step = vec![0.0; n];
    // How far each joint moves the effectors.
    let speed: Vec<f64> = (0..n).map(|k| (0..rows / 3).map(|b| (0..3).map(|r| j[(b * 3 + r) * n + k].powi(2)).sum::<f64>().sqrt()).sum()).collect();
    for i in 0..rows {
        let (u, v) = (&left[i * rows..(i + 1) * rows], &right[i * n..(i + 1) * n]); let w = v.iter().map(|x| x * x).sum::<f64>().sqrt(); if w <= 1e-10 { continue; } let v: Vec<f64> = v.iter().map(|x| x / w).collect();
        let alpha = u.iter().zip(e).map(|(a, b)| a * b).sum::<f64>() / w; let parts: f64 = u.chunks(3).map(|c| (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()).sum(); let m = speed.iter().zip(&v).map(|(s, v)| s * v.abs()).sum::<f64>() / w;
        let gamma = FRAC_PI_4 * if parts < m { parts / m } else { 1.0 }; let most = v.iter().zip(ease).fold(0.0, |a: f64, (x, w)| a.max((x * alpha).abs() * w.sqrt())); let damp = if most > gamma { gamma / most } else { 1.0 };
        // A little less than the full step, so that oscillations die out.
        for ((s, x), w) in step.iter_mut().zip(&v).zip(ease) { *s += 0.8 * (damp / w).min(1.0) * x * alpha; }
    }
    for (s, w) in step.iter_mut().zip(ease) { *s *= w; }
    let most = step.iter().fold(0.0, |a: f64, x| a.max(x.abs())); if most > FRAC_PI_4 { let f = FRAC_PI_4 / (FRAC_PI_4 + most); for s in &mut step { *s *= f; } }
    step
}
/// Singular value decomposition by one-sided Jacobi rotations: turns the rows of J until they are orthogonal.
/// Row i of the first result is the i-th left singular vector; row i of the second the right one times its singular value.
fn svd(j: &[f64], rows: usize, n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut a = j.to_vec(); let mut u = vec![0.0; rows * rows]; for i in 0..rows { u[i * rows + i] = 1.0; }
    let turn = |m: &mut [f64], w: usize, p: usize, q: usize, c: f64, s: f64| for k in 0..w { let (x, y) = (m[p * w + k], m[q * w + k]); m[p * w + k] = c * x - s * y; m[q * w + k] = s * x + c * y; };
    for _ in 0..60 {
        let mut done = true;
        for p in 0..rows { for q in p + 1..rows {
            let (mut x, mut y, mut z) = (0.0, 0.0, 0.0); for k in 0..n { let (b, c) = (a[p * n + k], a[q * n + k]); x += b * b; y += c * c; z += b * c; }
            if z.abs() <= 1e-15 * (x * y).sqrt() || z == 0.0 { continue; } done = false;
            let t = (y - x) / (2.0 * z); let t = (if t < 0.0 { -1.0 } else { 1.0 }) / (t.abs() + (t * t + 1.0).sqrt()); let c = 1.0 / (t * t + 1.0).sqrt(); turn(&mut a, n, p, q, c, t * c); turn(&mut u, rows, p, q, c, t * c);
        } }
        if done { break; }
    }
    (u, a)
}
