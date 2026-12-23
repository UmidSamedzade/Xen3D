//! The Cloth modifier: a fabric made from a mesh and Blender's settings. How stiffness, damping, mass and pins act was measured in Blender 5.2.1:
//! springs pull with stiffness / mean edge length, folds with 0.05 * stiffness * face area, pins of part weight with 10 * stiffness * weight^4, air drags with 0.01.
use crate::{contact::Surface, fabric::*};
use std::collections::HashSet;
use xen_core::{glam::{Mat4, Vec3}, Mesh, PropBag, Result, XenError};

/// A vertex group's weights; None: there is no such group.
pub fn group(m: &Mesh, name: &str) -> Option<Vec<f32>> { let g = m.vertex_groups.iter().position(|g| g == name)? as u16; Some((0..m.verts_len()).map(|v| m.weights.get(v).and_then(|w| w.iter().find(|w| w.0 == g)).map_or(0.0, |w| w.1)).collect()) }
/// Triangles by their vertices.
pub fn triangles(m: &Mesh) -> Vec<[u32; 3]> { m.loop_tris().iter().map(|t| t.corners.map(|c| m.corner_vert[c as usize])).collect() }

pub struct Cloth { pub fabric: Fabric, pins: Vec<f32>, press: Vec<f32>, rest: Vec<f32>, shape: Vec<Vec3>, target: Vec<Vec3>, volume: f32, s: PropBag, sewn: usize, shrink: Vec<f32> }
/// The forces of a step of the cloth clock: places, speeds in units a frame, and where to add them.
pub type Forces<'a> = dyn FnMut(&[Vec3], &[Vec3], &mut [Vec3]) + 'a;

impl Cloth {
    /// `mesh` is the shape it starts in; `rest` the one it wants to have, by default the same. Both are taken to the world by `to`.
    pub fn new(mesh: &Mesh, rest: Option<&[Vec3]>, to: Mat4, s: &PropBag, hit: &PropBag) -> Result<Self> {
        let n = mesh.verts_len(); if n == 0 { return Err(XenError::invalid("the cloth has no vertices")); } let pos: Vec<Vec3> = mesh.positions.iter().map(|p| to.transform_point3(*p)).collect(); if pos.iter().any(|p| !p.is_finite()) { return Err(XenError::invalid("the cloth has vertices at no finite place")); }
        let shape: Vec<Vec3> = match rest { Some(r) if r.len() == n => r.iter().map(|p| to.transform_point3(*p)).collect(), _ => pos.clone() };
        let named = |k: &str| { let g = s.str(k); if g.is_empty() { None } else { group(mesh, g) } }; let pins = named("vertex_group_mass").unwrap_or_default(); let mut f = Fabric { mass: vec![s.f32("mass").max(1e-4); n], drag: 0.01 * s.f32("air_damping"), ..Default::default() };
        // Lengths may be drawn in, everywhere or by a group.
        let shrink: Vec<f32> = { let (lo, hi) = (s.f32("shrink_min"), s.f32("shrink_max")); match named("vertex_group_shrink") { Some(g) => g.iter().map(|w| 1.0 - (lo + (hi - lo) * w)).collect(), None if lo != 0.0 => vec![1.0 - lo; n], None => vec![] } };
        let within = |k: &str, k2: &str, g: &Option<Vec<f32>>, v: &[u32]| { let a = s.f32(k); match g { Some(g) => { let w = v.iter().map(|v| g[*v as usize]).sum::<f32>() / v.len() as f32; a + (s.f32(k2).max(a) - a) * w } None => a } };
        let (gs, gh, gb) = (named("vertex_group_structural_stiffness"), named("vertex_group_shear_stiffness"), named("vertex_group_bending")); let mut faced = vec![false; mesh.edges_len()]; for e in &mesh.corner_edge { faced[*e as usize] = true; }
        let faces = mesh.faces_len() > 0; let sewing = s.bool("use_sewing_springs"); let len = |a: u32, b: u32| shape[a as usize].distance(shape[b as usize]); let cloth: Vec<[u32; 2]> = mesh.edges.iter().zip(&faced).filter(|(_, f)| **f || !faces).map(|(e, _)| *e).collect();
        let mean = if cloth.is_empty() { 1.0 } else { (cloth.iter().map(|e| len(e[0], e[1]) as f64).sum::<f64>() / cloth.len() as f64) as f32 }.max(1e-6); let any = f32::INFINITY;
        for &[a, b] in &cloth { f.springs.push(Spring { a, b, rest: len(a, b), pull: within("tension_stiffness", "tension_stiffness_max", &gs, &[a, b]) / mean, push: within("compression_stiffness", "compression_stiffness_max", &gs, &[a, b]) / mean, damp: s.f32("tension_damping"), most: any }); }
        for q in mesh.iter_faces() { for i in 0..q.len() { for j in i + 2..q.len() { if q.len() > 3 && (i, j) != (0, q.len() - 1) && j - i <= q.len() / 2 + 1 { let k = within("shear_stiffness", "shear_stiffness_max", &gh, &[q[i], q[j]]) / mean; if k > 0.0 { f.springs.push(Spring { a: q[i], b: q[j], rest: len(q[i], q[j]), pull: k, push: k, damp: s.f32("shear_damping"), most: any }); } } } } }
        let bend = s.f32("bending_stiffness"); let linear = s.str("bending_model") == "LINEAR";
        if faces && (bend > 0.0 || gb.is_some()) {
            // The two faces of each inner edge, and the way the edge runs in the first.
            let mut at: Vec<Vec<(u32, u32)>> = vec![vec![]; mesh.edges_len()]; for c in 0..mesh.faces_len() { for k in mesh.face(c) { at[mesh.corner_edge[k] as usize].push((c as u32, k as u32)); } }
            let area: Vec<f32> = (0..mesh.faces_len()).map(|q| { let v = mesh.face_verts(q); let o = shape[v[0] as usize]; (1..v.len() - 1).map(|i| (shape[v[i] as usize] - o).cross(shape[v[i + 1] as usize] - o)).sum::<Vec3>().length() * 0.5 }).collect(); let mut done = HashSet::new();
            for x in &at {
                let &[(fa, ca), (fb, cb)] = &x[..] else { continue }; let turn = |f: u32, c: u32, by: usize| { let r = mesh.face(f as usize); mesh.corner_vert[r.start + (c as usize - r.start + by) % r.len()] }; let (a, b) = (turn(fa, ca, 0), turn(fa, ca, 1)); let (la, lb) = (mesh.face(fa as usize).len(), mesh.face(fb as usize).len()); let same = turn(fb, cb, 0) == a;
                // The neighbours of both ends in each face.
                let (a1, b1) = (turn(fa, ca, la - 1), turn(fa, ca, 2)); let (p, q) = (turn(fb, cb, lb - 1), turn(fb, cb, 2)); let (a2, b2) = if same { (p, q) } else { (q, p) };
                if linear { for (x, y) in [(a1, a2), (b1, b2)] { if x != y && done.insert((x.min(y), x.max(y))) { let k = within("bending_stiffness", "bending_stiffness_max", &gb, &[x, y]) / mean; f.springs.push(Spring { a: x, b: y, rest: len(x, y), pull: k, push: k, damp: s.f32("bending_damping"), most: any }); } } continue; }
                // Both ends' corners, each for half: with quads one pair alone would let the strip twist.
                let mean_area = 0.5 * (area[fa as usize] + area[fb as usize]); let mut pairs = vec![(a1, a2), (b1, b2)]; pairs.retain(|(c, d)| c != d); pairs.dedup(); let part = 0.05 * mean_area / pairs.len().max(1) as f32;
                for (c, d) in pairs { let v = [a, b, c, d]; let Some((rest, _)) = fold(v.map(|v| shape[v as usize])) else { continue }; f.hinges.push(Hinge { v, rest, stiff: part * within("bending_stiffness", "bending_stiffness_max", &gb, &v), damp: part * s.f32("bending_damping") }); }
            }
        }
        if s.bool("use_internal_springs") { inner(mesh, &shape, s, named("vertex_group_intern"), mean, &mut f)?; }
        let rest_len: Vec<f32> = f.springs.iter().map(|s| s.rest).collect(); let sewn = f.springs.len();
        if sewing && faces { let most = s.f32("sewing_force_max"); for (e, _) in mesh.edges.iter().zip(&faced).filter(|(_, f)| !**f) { f.springs.push(Spring { a: e[0], b: e[1], rest: 0.0, pull: s.f32("tension_stiffness").max(1.0) / mean, push: 0.0, damp: s.f32("tension_damping"), most: if most > 0.0 { most * 0.01 } else { any } }); } }
        f.tris = triangles(mesh); f.fixed = (0..n).map(|v| pins.get(v).is_some_and(|w| *w >= 0.999)).collect(); if pins.iter().any(|w| *w > 0.0 && *w < 0.999) { let k = 10.0 * s.f32("pin_stiffness"); f.goal = pins.iter().map(|w| if *w < 0.999 { k * w.powi(4) } else { 0.0 }).collect(); f.goal_damp = 0.01 * s.f32("goal_friction"); }
        if hit.bool("use_self_collision") { f.own = Some((hit.f32("self_distance_min"), 0.01 * hit.f32("self_friction"))); } let skip = |k: &str| group(mesh, hit.str(k)).map(|g| g.iter().map(|w| *w > 0.0).collect()).unwrap_or_default(); f.own_skip = skip("vertex_group_self_collisions"); f.skip = skip("vertex_group_object_collisions");
        f.gap = hit.f32("distance_min"); f.friction = 0.01; f.rounds = hit.i32("collision_quality").max(1) as u32; let clamp = hit.f32("impulse_clamp"); f.impulse = if clamp > 0.0 { clamp } else { any };
        let press = named("vertex_group_pressure").unwrap_or_default(); let target = pos.clone(); f.pos = pos; f.link(); f.rest_shape(&shape); let volume = volume(&shape, &f.tris); let mut c = Self { fabric: f, pins, press, rest: rest_len, shape, target, volume, s: s.clone(), sewn, shrink }; c.lengths(); Ok(c)
    }
    fn lengths(&mut self) { for (s, r) in self.fabric.springs[..self.sewn].iter_mut().zip(&self.rest) { s.rest = r * if self.shrink.is_empty() { 1.0 } else { 0.5 * (self.shrink[s.a as usize] + self.shrink[s.b as usize]) }; } }
    /// One frame. `at`: where the mesh without cloth now is in the world, which leads the pins. `solids` as they move over this frame. Settings may have changed since the last one.
    pub fn frame(&mut self, at: &[Vec3], s: &PropBag, gravity: Vec3, forces: &mut Forces, solids: &[Surface]) -> Result<()> {
        if at.len() != self.fabric.pos.len() { return Err(XenError::invalid(format!("the cloth began with {} vertices and now has {}; free its cache", self.fabric.pos.len(), at.len()))); }
        if s.values != self.s.values { self.s = s.clone(); } let f = &self.s; let n = f.i32("quality").max(1); let h = f.f32("time_scale").max(0.0) / n as f32;
        if f.bool("use_dynamic_mesh") { self.shape.copy_from_slice(at); let p = &self.shape; for (s, r) in self.fabric.springs[..self.sewn].iter().zip(&mut self.rest) { *r = p[s.a as usize].distance(p[s.b as usize]); } for q in &mut self.fabric.hinges { if let Some((a, _)) = fold(q.v.map(|v| p[v as usize])) { q.rest = a; } } self.volume = volume(p, &self.fabric.tris); self.lengths(); }
        let f = &self.s; let press = f.bool("use_pressure").then(|| (f.f32("uniform_pressure_force"), f.f32("pressure_factor"), f.f32("fluid_density"), if f.bool("use_pressure_volume") { let v = f.f32("target_volume"); Some(if v > 0.0 { v } else { self.volume }) } else { None }));
        let (tris, by) = (std::mem::take(&mut self.fabric.tris), &self.press); let mass = f.f32("mass").max(1e-4); let g = gravity * 0.001; let start = self.target.clone(); let mut to = start.clone();
        for k in 0..n {
            let t = (k + 1) as f32 / n as f32; for ((o, a), b) in to.iter_mut().zip(&start).zip(at) { *o = a.lerp(*b, t); } let near: Vec<Surface> = solids.iter().map(|s| s.over(k as f32 / n as f32, t)).collect(); self.fabric.tris = tris.clone();
            self.fabric.step(h, &to, &mut |p, v, out| {
                forces(p, v, out); for o in out.iter_mut() { *o += g * mass; }
                if let Some((even, factor, density, aim)) = press {
                    let even = even + aim.map_or(0.0, |t| (t / volume(p, &tris).max(1e-9) - 1.0) * 10.0); let top = if density != 0.0 { p.iter().map(|p| p.z).fold(f32::NEG_INFINITY, f32::max) } else { 0.0 };
                    for t in &tris { let c = t.map(|v| p[v as usize]); let w = if by.is_empty() { 1.0 } else { t.iter().map(|v| by[*v as usize]).sum::<f32>() / 3.0 }; let deep = density * 9.81 * (top - (c[0].z + c[1].z + c[2].z) / 3.0); let x = (c[1] - c[0]).cross(c[2] - c[0]) * (factor * w * (even + deep) / PRESS); for v in t { out[*v as usize] += x; } }
                }
            }, &near);
        }
        self.fabric.tris = tris; self.target.copy_from_slice(at); Ok(())
    }
    pub fn pinned(&self) -> &[f32] { &self.pins }
}
/// Of the sixfold of each face's area (its doubled area over three corners) that pushes a corner; fitted to a sphere under pressure.
const PRESS: f32 = 6.0;
pub fn volume(p: &[Vec3], t: &[[u32; 3]]) -> f32 { let o = p.first().copied().unwrap_or_default(); (t.iter().map(|t| { let [a, b, c] = t.map(|v| (p[v as usize] - o).as_dvec3()); a.dot(b.cross(c)) }).sum::<f64>() / 6.0) as f32 }

/// Springs straight through the body, from each vertex along its inward normal to what it meets.
fn inner(mesh: &Mesh, shape: &[Vec3], s: &PropBag, by: Option<Vec<f32>>, mean: f32, f: &mut Fabric) -> Result<()> {
    let m = Mesh { positions: shape.to_vec(), ..mesh.clone() }; let tree = xen_mesh::query::Bvh::new(&m); let normals = m.vertex_normals(); let far = s.f32("internal_spring_max_length"); let far = if far > 0.0 { far } else { f32::INFINITY }; let cos = s.f32("internal_spring_max_diversion").cos(); let mut done = HashSet::new();
    for (i, (p, n)) in shape.iter().zip(&normals).enumerate() {
        let d = -*n; if d == Vec3::ZERO { continue; } let Some(h) = tree.ray_cast(*p + d * mean * 1e-3, d, far) else { continue }; if s.bool("internal_spring_normal_check") && h.normal.dot(d) <= 0.0 { continue; }
        let Some(j) = m.face_verts(h.face as usize).iter().copied().filter(|v| *v as usize != i && (shape[*v as usize] - *p).normalize_or_zero().dot(d) >= cos).min_by(|a, b| shape[*a as usize].distance_squared(h.position).total_cmp(&shape[*b as usize].distance_squared(h.position))) else { continue };
        let (a, b) = (i as u32, j); if !done.insert((a.min(b), a.max(b))) { continue; } let w = by.as_ref().map_or(0.0, |g| 0.5 * (g[a as usize] + g[b as usize])); let mix = |k: &str| { let x = s.f32(k); x + (s.f32(&format!("{k}_max")).max(x) - x) * w };
        f.springs.push(Spring { a, b, rest: shape[a as usize].distance(shape[b as usize]), pull: mix("internal_tension_stiffness") / mean, push: mix("internal_compression_stiffness") / mean, damp: s.f32("tension_damping"), most: f32::INFINITY });
    } Ok(())
}
