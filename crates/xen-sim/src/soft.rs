//! The Soft Body modifier, on the same fabric as cloth. Measured in Blender 5.2.1: goals pull with spring * goal^4, edges with stiffness / (1 - stiffness) over their length,
//! the medium drags with 0.01 * friction. Unlike Blender's solver, which stops when its step limit is reached, stiff bodies stay stable here at any step.
use crate::{cloth::{group, triangles, volume, Forces}, contact::Surface, fabric::*};
use std::collections::HashSet;
use xen_core::{glam::{Mat4, Vec3}, Mesh, PropBag, Result, XenError};

pub struct Soft { pub fabric: Fabric, target: Vec<Vec3>, rest: Vec<f32>, volume: f32 }
fn stiff(v: f32) -> f32 { let v = v.clamp(0.0, 0.999); v / (1.0 - v) }
impl Soft {
    pub fn new(mesh: &Mesh, to: Mat4, s: &PropBag) -> Result<Self> {
        let n = mesh.verts_len(); if n == 0 { return Err(XenError::invalid("the soft body has no vertices")); } let pos: Vec<Vec3> = mesh.positions.iter().map(|p| to.transform_point3(*p)).collect(); if pos.iter().any(|p| !p.is_finite()) { return Err(XenError::invalid("the soft body has vertices at no finite place")); }
        let named = |k: &str| { let g = s.str(k); if g.is_empty() { None } else { group(mesh, g) } }; let mut f = Fabric { drag: 0.01 * s.f32("friction"), ..Default::default() }; let m = s.f32("mass").max(1e-4); f.mass = match named("vertex_group_mass") { Some(g) => g.iter().map(|w| (m * w).max(1e-4)).collect(), None => vec![m; n] };
        if s.bool("use_goal") {
            let (lo, hi) = (s.f32("goal_min"), s.f32("goal_max")); let g: Vec<f32> = match named("vertex_group_goal") { Some(g) => g.iter().map(|w| lo + (hi - lo) * w).collect(), None => vec![s.f32("goal_default"); n] };
            f.fixed = g.iter().map(|g| *g >= 0.999).collect(); let k = s.f32("goal_spring"); f.goal = g.iter().map(|g| if *g >= 0.999 { 0.0 } else { k * g.max(0.0).powi(4) }).collect(); f.goal_damp = 0.01 * s.f32("goal_friction");
        }
        if s.bool("use_edges") {
            let len = |a: u32, b: u32| pos[a as usize].distance(pos[b as usize]).max(1e-6); let by = named("vertex_group_spring"); let scale = |a: u32, b: u32| by.as_ref().map_or(1.0, |g| (g[a as usize] * g[b as usize]).max(0.0).sqrt()); let short = s.i32("spring_length"); let k = if short > 0 { short as f32 / 100.0 } else { 1.0 };
            let (pull, push, damp) = (stiff(s.f32("pull")), stiff(s.f32("push")), s.f32("damping")); let mut have: HashSet<(u32, u32)> = HashSet::new(); let mut add = |f: &mut Fabric, a: u32, b: u32, pull: f32, push: f32, k: f32| { if a == b || !have.insert((a.min(b), a.max(b))) { return; } let (l, w) = (len(a, b), scale(a, b)); f.springs.push(Spring { a, b, rest: l * k, pull: pull * w / l, push: push * w / l, damp: damp * w, most: f32::INFINITY }); };
            for e in &mesh.edges { add(&mut f, e[0], e[1], pull, push, k); }
            if s.bool("use_stiff_quads") { let c = 0.7 * s.f32("shear"); for q in mesh.iter_faces().filter(|q| q.len() == 4) { add(&mut f, q[0], q[2], pull * c, push * c, 1.0); add(&mut f, q[1], q[3], pull * c, push * c, 1.0); } }
            // Bending: from each vertex to those two edges away.
            let bend = s.f32("bend"); if bend > 0.0 { let b = stiff((bend * 0.1).min(0.99)) * 10.0; let mut next: Vec<Vec<u32>> = vec![vec![]; n]; for e in &mesh.edges { next[e[0] as usize].push(e[1]); next[e[1] as usize].push(e[0]); } for v in 0..n { for (i, a) in next[v].iter().enumerate() { for c in &next[v][i + 1..] {
                // Only what runs on straight enough to be bent.
                if (pos[*a as usize] - pos[v]).normalize_or_zero().dot((pos[*c as usize] - pos[v]).normalize_or_zero()) < -0.5 { add(&mut f, *a, *c, b, b, 1.0); } } } } }
        }
        f.tris = triangles(mesh); if s.bool("use_self_collision") && !mesh.edges.is_empty() { let mean = mesh.edges.iter().map(|e| pos[e[0] as usize].distance(pos[e[1] as usize])).sum::<f32>() / mesh.edges.len() as f32; f.own = Some((mean * s.f32("ball_size").max(0.01) * 0.5, 0.05)); }
        f.friction = 0.01; f.rounds = 2; f.impulse = f32::INFINITY; let volume = volume(&pos, &f.tris); let rest = f.springs.iter().map(|s| s.rest).collect(); f.pos = pos.clone(); f.link(); Ok(Self { fabric: f, target: pos, rest, volume })
    }
    /// As `Cloth::frame`.
    pub fn frame(&mut self, at: &[Vec3], s: &PropBag, gravity: Vec3, forces: &mut Forces, solids: &[Surface]) -> Result<()> {
        if at.len() != self.fabric.pos.len() { return Err(XenError::invalid(format!("the soft body began with {} vertices and now has {}; free its cache", self.fabric.pos.len(), at.len()))); }
        let n = 8; let h = s.f32("speed").max(0.0) / n as f32; let start = std::mem::replace(&mut self.target, at.to_vec()); let mut to = start.clone(); let g = gravity * 0.001; let aero = s.i32("aero") as f32 * 0.0001; let lift = s.str("aerodynamics_type") == "LIFT_FORCE"; let tris = self.fabric.tris.clone(); let mass = self.fabric.mass.clone(); let _ = self.volume;
        for k in 0..n {
            let t = (k + 1) as f32 / n as f32; for ((o, a), b) in to.iter_mut().zip(&start).zip(at) { *o = a.lerp(*b, t); } let near: Vec<Surface> = solids.iter().map(|s| s.over(k as f32 / n as f32, t)).collect();
            self.fabric.step(h, &to, &mut |p, v, out| {
                forces(p, v, out); for (o, m) in out.iter_mut().zip(&mass) { *o += g * *m; }
                if aero > 0.0 { for t in &tris { let c = t.map(|v| p[v as usize]); let u = t.iter().map(|x| v[*x as usize]).sum::<Vec3>() / 3.0; let a = (c[1] - c[0]).cross(c[2] - c[0]); let l = a.length(); if l < 1e-20 { continue; } let d = a / l; let push = if lift { d * (-u.dot(d) * l) } else { -u * (l * (u.normalize_or_zero().dot(d)).abs()) } * aero; for v in t { out[*v as usize] += push; } } }
            }, &near);
        }
        // Permanent stretch, in hundredths of what goes beyond the rest length.
        let plastic = s.i32("plastic") as f32 / 100.0; if plastic > 0.0 { let p = &self.fabric.pos; for (s, r) in self.fabric.springs.iter_mut().zip(&self.rest) { let l = p[s.a as usize].distance(p[s.b as usize]); if (l - s.rest).abs() > 0.02 * r { s.rest += (l - s.rest) * plastic * 0.1; } } } Ok(())
    }
}
