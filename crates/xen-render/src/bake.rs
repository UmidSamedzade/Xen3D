//! Baking into textures, as Blender's `object.bake`: an object's own surface, or what is found on other objects along rays from it.
use crate::{bvh::Ray, geom::*, math::*, options::*, path::*, rng::Rng, scene::*, volume::Stack};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::time::{Duration, Instant};
use xen_core::{Domain, EvalInstance, EvalScene, Id, Object, PropBag, Result, XenError};
use xen_shade::{Closures, Hit, kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BakeKind { Combined, Ao, Normal, Position, Uv, Roughness, Emit, Diffuse, Glossy, Transmission,
    /// How much the other objects darken or brighten the surface: its light with them over its light without (1: no difference).
    Shadow, /// The world's colour in the direction of the point as seen from the origin.
    Environment }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis { PosX, PosY, PosZ, NegX, NegY, NegZ }
impl Axis {
    pub fn parse(s: &str) -> Result<Self> { Ok(match s { "POS_X" => Self::PosX, "POS_Y" => Self::PosY, "POS_Z" => Self::PosZ, "NEG_X" => Self::NegX, "NEG_Y" => Self::NegY, "NEG_Z" => Self::NegZ, _ => return Err(XenError::invalid(format!("normal axis '{s}': use POS_X, POS_Y, POS_Z, NEG_X, NEG_Y or NEG_Z"))) }) }
    fn of(self, n: Vec3) -> f32 { match self { Self::PosX => n.x, Self::PosY => n.y, Self::PosZ => n.z, Self::NegX => -n.x, Self::NegY => -n.y, Self::NegZ => -n.z } }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarginType { /// Repeats the colours at the border.
    Extend, /// Continues with the face on the other side of the seam. Tangent space normals mean nothing on another face: they use Extend, as in Blender.
    AdjacentFaces }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NormalSpace { Tangent, Object }

#[derive(Clone, Debug, PartialEq)]
pub struct BakeOptions {
    pub kind: BakeKind, pub selected_to_active: bool, /// How far rays start above the surface, in metres.
    pub cage_extrusion: f32, /// 0: no limit.
    pub max_ray_distance: f32, /// Rays leave along smooth normals from flat faces too, so they join at hard edges.
    pub use_cage: bool, /// An inflated copy of the active object, with the same faces, that rays start on.
    pub cage_object: Option<Id<Object>>, pub margin: u32, pub margin_type: MarginType, pub normal_space: NormalSpace, pub normal_r: Axis, pub normal_g: Axis, pub normal_b: Axis,
    /// Empty the target first. Otherwise only texels of this bake (and free ones in its margin) change.
    pub clear: bool, pub samples: u32, pub seed: u32,
    /// Spread the samples of a selected-to-active bake over the texel. Blender only looks at its centre, whatever the sample count, so `from_scene` turns this off.
    pub antialias: bool,
    /// Lighting that Diffuse, Glossy, Transmission and Combined take in.
    pub direct: bool, pub indirect: bool, pub color: bool, pub emit: bool, pub diffuse: bool, pub glossy: bool, pub transmission: bool,
    /// UV map of the active object to bake into; empty: the active one.
    pub uv_map: String,
    /// What casts shade and occlusion besides the baked surfaces. None: every object that renders, but the active one and the cage when baking from others.
    pub occluders: Option<Vec<Id<Object>>>, /// Reach of the AO kind; 0: unlimited.
    pub ao_distance: f32,
}
impl Default for BakeOptions {
    fn default() -> Self { Self { kind: BakeKind::Combined, selected_to_active: false, cage_extrusion: 0.0, max_ray_distance: 0.0, use_cage: false, cage_object: None, margin: 16, margin_type: MarginType::AdjacentFaces, normal_space: NormalSpace::Tangent, normal_r: Axis::PosX, normal_g: Axis::PosY, normal_b: Axis::PosZ, clear: true, samples: 16, seed: 0, antialias: true, direct: true, indirect: true, color: true, emit: true, diffuse: true, glossy: true, transmission: true, uv_map: String::new(), occluders: None, ao_distance: 10.0 } }
}
impl BakeOptions {
    /// Whether the result is divided by a second sum.
    pub fn divides(&self, lit: bool) -> bool { lit && !self.color || self.kind == BakeKind::Shadow }
    /// The scene's bake settings, for one of Blender's bake types.
    pub fn from_scene(s: &EvalScene, kind: &str) -> Result<Self> {
        let (b, c): (&PropBag, &PropBag) = (s.doc.scene.get("BakeSettings"), s.doc.scene.get("CyclesRenderSettings"));
        let kind = match kind { "COMBINED" => BakeKind::Combined, "AO" => BakeKind::Ao, "NORMAL" => BakeKind::Normal, "POSITION" => BakeKind::Position, "UV" => BakeKind::Uv, "ROUGHNESS" => BakeKind::Roughness, "EMIT" => BakeKind::Emit, "DIFFUSE" => BakeKind::Diffuse, "GLOSSY" => BakeKind::Glossy, "TRANSMISSION" => BakeKind::Transmission, "SHADOW" => BakeKind::Shadow, "ENVIRONMENT" => BakeKind::Environment, _ => return Err(XenError::invalid(format!("unknown bake type '{kind}'"))) };
        Ok(Self { kind, selected_to_active: b.bool("use_selected_to_active"), cage_extrusion: b.f32("cage_extrusion"), max_ray_distance: b.f32("max_ray_distance"), use_cage: b.bool("use_cage"), cage_object: if b.bool("use_cage") { b.object("cage_object") } else { None }, margin: b.i32("margin").max(0) as u32, margin_type: if b.str("margin_type") == "EXTEND" { MarginType::Extend } else { MarginType::AdjacentFaces }, normal_space: if b.str("normal_space") == "OBJECT" { NormalSpace::Object } else { NormalSpace::Tangent }, normal_r: Axis::parse(b.str("normal_r"))?, normal_g: Axis::parse(b.str("normal_g"))?, normal_b: Axis::parse(b.str("normal_b"))?, clear: b.bool("use_clear"), samples: c.i32("samples").max(1) as u32, antialias: false, seed: c.i32("seed") as u32, direct: b.bool("use_pass_direct"), indirect: b.bool("use_pass_indirect"), color: b.bool("use_pass_color"), emit: b.bool("use_pass_emit"), diffuse: b.bool("use_pass_diffuse"), glossy: b.bool("use_pass_glossy"), transmission: b.bool("use_pass_transmission"), ..Self::default() })
    }
}
/// Scene linear pixels, rows bottom to top, and which were baked (margins are not). Empty texels have an alpha of 0, except in tangent
/// space normal maps, where they are flat blue. Hand the same target to several bakes to fill one sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct BakeTarget { pub width: u32, pub height: u32, pub pixels: Vec<[f32; 4]>, pub baked: Vec<bool> }
impl BakeTarget { pub fn new(width: u32, height: u32) -> Self { let n = width as usize * height as usize; Self { width, height, pixels: vec![[0.0; 4]; n], baked: vec![false; n] } } }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BakeStats { /// Texels whose centre lies on a face, and those among them that got a value.
    pub texels: u64, pub covered: u64, /// Texels none of whose rays met a source object.
    pub missed: u64, /// Texels under more than one face of this bake, and texels an earlier bake into the target had filled.
    pub overlapped: u64, pub overwritten: u64, /// Faces with an area but (almost) none in the UV map.
    pub no_uv_faces: Vec<u32>, pub prepare: Duration, pub trace: Duration }

/// The low-poly side of a bake.
pub struct Low<'a> { pub i: &'a EvalInstance, pub geom: std::sync::Arc<Geom>, /// In texels, by triangle.
    pub uv: Vec<[Vec2; 3]>, pub m: Mat4, pub normals: Mat3, pub cage: Option<(std::sync::Arc<Geom>, Mat4)>, tangents: Vec<[f32; 4]>, /// Empty when rays leave along flat normals.
    pub vertex_normals: Vec<Vec3>, /// Some edges are sharp: rays then follow the normals of the corners.
    split: bool, name: String }
#[derive(Clone, Copy)]
pub struct Texel { pub at: u32, pub tri: u32, pub u: f32, pub v: f32 }

fn find<'a>(s: &'a EvalScene, id: Id<Object>, what: &str) -> Result<&'a EvalInstance> { s.instances.iter().find(|i| i.object == id && i.mesh.faces_len() > 0).ok_or_else(|| XenError::not_found(format!("{what} object '{}' has no mesh with faces to bake", s.doc.objects.get(id).map_or("?", |o| &o.name)))) }
impl<'a> Low<'a> {
    fn new(s: &'a EvalScene, active: Id<Object>, opt: &BakeOptions, w: f32, h: f32) -> Result<Self> {
        let i = find(s, active, "the active")?; let m = &i.mesh; let name = if opt.uv_map.is_empty() { m.uv_maps.get(m.active_uv).cloned() } else { Some(opt.uv_map.clone()) }.ok_or_else(|| XenError::invalid("the active object has no UV map: unwrap it first"))?;
        let uvs = m.uv(&name).ok_or_else(|| XenError::not_found(format!("UV map '{name}'")))?; let geom = Geom::of(m); let uv = geom.corners.iter().map(|c| c.map(|c| uvs[c as usize] * Vec2::new(w, h))).collect();
        let cage = opt.cage_object.map(|c| -> Result<_> { let c = find(s, c, "the cage")?; let g = Geom::of(&c.mesh); if g.tris.len() != geom.tris.len() { return Err(XenError::invalid(format!("the cage must have the same faces as the active object: it has {} triangles, not {}", g.tris.len(), geom.tris.len()))); } Ok((g, c.matrix)) }).transpose()?;
        let normal = opt.kind == BakeKind::Normal && opt.normal_space == NormalSpace::Tangent;
        // As Blender's pictures show: a mesh with all of its edges sharp goes by its vertices again.
        let sharp = |n: &str, d: Domain| m.bools(n, d).map_or((false, false), |s| (s.contains(&true), !s.contains(&false))); let (e, f) = (sharp("sharp_edge", Domain::Edge), sharp("sharp_face", Domain::Face)); let split = (e.0 || f.0 || m.attributes.contains_key("custom_normal")) && !e.1 && !f.1;
        Ok(Self { split, tangents: if normal { xen_mesh::tangent::mikktspace(m, &name)? } else { vec![] }, vertex_normals: if opt.selected_to_active && opt.cage_object.is_none() { m.vertex_normals() } else { vec![] }, name, i, geom, uv, m: i.matrix, normals: Mat3::from_mat4(i.matrix).inverse().transpose(), cage })
    }
    /// Texel centres on the faces. Shared borders belong to one side only.
    fn cover(&self, w: usize, h: usize, stats: &mut BakeStats, target: &BakeTarget) -> Vec<Texel> {
        let clip = |v: f64, n: usize| v.clamp(0.0, n as f64) as usize; let n = self.i.mesh.faces_len();
        // Only the part of the sheet that the map covers is looked at: many parts often share one sheet.
        let (lo, hi) = self.uv.iter().flatten().filter(|p| p.is_finite()).fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p))); let (ox, oy) = (clip(lo.x as f64 - 1.0, w), clip(lo.y as f64 - 1.0, h)); let (cw, ch) = (clip(hi.x as f64 + 2.0, w).saturating_sub(ox), clip(hi.y as f64 + 2.0, h).saturating_sub(oy)); let mut own = vec![u32::MAX; cw * ch]; let mut double = vec![false; cw * ch]; let (mut flat, mut area) = (vec![0.0f64; n], vec![0.0f64; n]);
        for (t, p) in self.uv.iter().enumerate() {
            let q = p.map(|p| p.as_dvec2()); let f = self.geom.face[t] as usize; let s = (q[1] - q[0]).perp_dot(q[2] - q[0]); if s.is_finite() { flat[f] += s.abs() * 0.5; } let [a, b, c] = self.geom.tris[t]; area[f] += (b - a).cross(c - a).length() as f64 * 0.5; if s == 0.0 || !s.is_finite() { continue; }
            let (lo, hi) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2])); let (x0, x1, y0, y1) = (clip((lo.x - 0.5).ceil(), w), clip((hi.x - 0.5).floor() + 1.0, w), clip((lo.y - 0.5).ceil(), h), clip((hi.y - 0.5).floor() + 1.0, h));
            let sg = s.signum(); let edges = [(q[1], q[2]), (q[2], q[0]), (q[0], q[1])].map(|(a, b)| { let d = (b - a) * sg; (a, d, d.y < 0.0 || (d.y == 0.0 && d.x > 0.0)) });
            for y in y0..y1 { for x in x0..x1 { let c = glam::DVec2::new(x as f64 + 0.5, y as f64 + 0.5); if edges.iter().all(|(a, d, keep)| { let e = d.perp_dot(c - *a); e > 0.0 || (e == 0.0 && *keep) }) { let i = (y - oy) * cw + x - ox; let o = &mut own[i]; if *o != u32::MAX && !double[i] { double[i] = true; stats.overlapped += 1; } *o = t as u32; } } }
        }
        let total = area.iter().sum::<f64>().max(1e-300); stats.no_uv_faces = (0..n).filter(|&f| area[f] / total > 1e-9 && flat[f] < 1e-6).map(|f| f as u32).collect();
        let v: Vec<Texel> = own.par_chunks(cw.max(1)).enumerate().flat_map_iter(|(y, row)| row.iter().enumerate().filter(|x| *x.1 != u32::MAX).map(move |(x, &t)| { let (x, y) = (x + ox, y + oy); let (u, v) = self.weights(t, Vec2::new(x as f32 + 0.5, y as f32 + 0.5)); Texel { at: (y * w + x) as u32, tri: t, u, v } })).collect();
        stats.texels = v.len() as u64; stats.overwritten = v.iter().filter(|t| target.baked[t.at as usize]).count() as u64; v
    }
    /// Barycentrics of a point of the sheet, pulled onto the triangle.
    fn weights(&self, t: u32, p: Vec2) -> (f32, f32) {
        let q = self.uv[t as usize].map(|p| p.as_dvec2()); let (a, b, c) = (q[1] - q[0], q[2] - q[0], p.as_dvec2() - q[0]); let s = a.perp_dot(b); let (u, v) = ((c.perp_dot(b) / s).clamp(0.0, 1.0), (a.perp_dot(c) / s).clamp(0.0, 1.0)); let k = (u + v).max(1.0); ((u / k) as f32, (v / k) as f32)
    }
    fn point(&self, t: usize, u: f32, v: f32) -> Vec3 { let [a, b, c] = self.geom.tris[t]; blend(a, b, c, u, v) }
    /// The ray that looks for the source surface below a point.
    fn ray(&self, t: usize, u: f32, v: f32, opt: &BakeOptions) -> Ray {
        let p = self.point(t, u, v); let tmax = if opt.max_ray_distance > 0.0 { opt.max_ray_distance } else { f32::INFINITY };
        if let Some((g, m)) = &self.cage { let [a, b, c] = g.tris[t]; let o = m.transform_point3(blend(a, b, c, u, v)); let q = self.m.transform_point3(p); let d = (q - o).try_normalize().unwrap_or(-(self.normals * self.geom.flat(t)).normalize_or(Vec3::Z)); return Ray { o, d, tmin: 0.0, tmax, time: 0.0 }; }
        let smooth = opt.use_cage || self.geom.smooth_normal(t, u, v).is_some(); let n = if !smooth || self.vertex_normals.is_empty() { self.geom.flat(t) } else { let k = self.geom.corners[t].map(|c| self.vertex_normals[self.i.mesh.corner_vert[c as usize] as usize]); blend(k[0], k[1], k[2], u, v).normalize_or_zero() }; let n = if self.split && !opt.use_cage { self.geom.smooth_normal(t, u, v).unwrap_or(n) } else { n };
        Ray { o: self.m.transform_point3(p + n * opt.cage_extrusion), d: -(self.normals * n).normalize_or(Vec3::Z), tmin: 0.0, tmax, time: 0.0 }
    }
    /// A world normal as the three stored numbers -1..1, before the axes are swapped.
    fn encode(&self, x: &Texel, n: Vec3, opt: &BakeOptions) -> Vec3 {
        // Blender takes the plain inverse here; under a non-uniform scale that is not quite the normal, but maps have to match.
        if opt.normal_space == NormalSpace::Object { return (Mat3::from_mat4(self.m).inverse() * n).normalize_or_zero(); } let local = (Mat3::from_mat4(self.m).transpose() * n).normalize_or_zero(); let t = x.tri as usize; let k = self.geom.corners[t];
        let nn = self.geom.smooth_normal(t, x.u, x.v).unwrap_or_else(|| self.geom.flat(t)); let tan = k.map(|c| { let q = self.tangents[c as usize]; Vec3::new(q[0], q[1], q[2]) }); let tan = blend(tan[0], tan[1], tan[2], x.u, x.v); let sign = self.tangents[k[0] as usize][3];
        let f = Mat3::from_cols(tan, nn.cross(tan) * sign, nn); if f.determinant().abs() < 1e-12 { return Vec3::Z; } (f.inverse() * local).normalize_or(Vec3::Z)
    }
}

/// Bakes `active` into the target. With `selected_to_active` the values come from the `selected` objects. Trees of unchanged meshes are kept
/// between calls, so baking several maps or parts one after another costs only their rays and shaders.
pub fn bake(scene: &EvalScene, active: Id<Object>, selected: &[Id<Object>], target: &mut BakeTarget, opt: &BakeOptions) -> Result<BakeStats> { bake_with(scene, active, selected, target, opt, &|s| s.build_trees(), &|j| Ok(sample(j))) }
/// What the sampling part of a bake works from.
pub struct BakeJob<'a> { pub scene: &'a Prepared, pub options: &'a RenderOptions, pub bake: &'a BakeOptions, pub low: &'a Low<'a>, pub texels: &'a [Texel], /// Instances to look for when baking from others, and the active object's own.
    pub from: &'a [bool], pub own: Option<usize>, pub only: Only, /// Trace light rather than run shaders alone.
    pub lit: bool, pub samples: u32, /// Move the samples about in the texel; the first is always at its centre.
    pub jitter: bool, pub size: [u32; 2] }
/// Per texel the sum over the samples that found a surface and their number; and what `BakeOptions::divides` asks for: the sum of the plain colour, or for Shadow of the light without the other objects.
pub type BakeSums = (Vec<(Vec3, u32)>, Vec<Vec3>);
/// `bake` with another way to sample. `ready` may build trees; `trace` does the work.
pub fn bake_with(scene: &EvalScene, active: Id<Object>, selected: &[Id<Object>], target: &mut BakeTarget, opt: &BakeOptions, ready: &dyn Fn(&mut Prepared), trace: &dyn Fn(&BakeJob) -> Result<BakeSums>) -> Result<BakeStats> {
    let start = Instant::now(); let (w, h) = (target.width as usize, target.height as usize); if w == 0 || h == 0 || target.pixels.len() != w * h || target.baked.len() != w * h { return Err(XenError::invalid("the bake target is empty or its buffers do not fit its size")); }
    let sources: Vec<Id<Object>> = selected.iter().copied().filter(|s| *s != active).collect(); if opt.selected_to_active { if sources.is_empty() { return Err(XenError::invalid("selected to active: give at least one other object to bake from")); } for s in &sources { let i = scene.instances.iter().any(|i| i.object == *s); if !i { find(scene, *s, "the source")?; } } }
    let mut stats = BakeStats::default(); let low = Low::new(scene, active, opt, w as f32, h as f32)?; let tangent = opt.kind == BakeKind::Normal && opt.normal_space == NormalSpace::Tangent;
    if opt.clear { target.pixels.fill(if tangent { [0.5, 0.5, 1.0, 1.0] } else if opt.kind == BakeKind::Shadow { [1.0; 4] } else { [0.0; 4] }); target.baked.fill(false); }
    let texels = low.cover(w, h, &mut stats, target);
    let source = |i: &EvalInstance| if opt.selected_to_active { sources.contains(&i.object) } else { i.object == active };
    let keep = |i: &EvalInstance| source(i) || match &opt.occluders { Some(o) => o.contains(&i.object), None => !i.hide_render && (!opt.selected_to_active || i.object != active) && Some(i.object) != opt.cage_object };
    let lit = matches!(opt.kind, BakeKind::Combined | BakeKind::Shadow) || (matches!(opt.kind, BakeKind::Diffuse | BakeKind::Glossy | BakeKind::Transmission) && (opt.direct || opt.indirect));
    let mut ro = RenderOptions { passes: vec![], denoise: false, adaptive_threshold: None, ao_distance: opt.ao_distance, clamp_indirect: 0.0, ..RenderOptions::from_scene(scene) }; if !opt.indirect && opt.kind != BakeKind::Shadow { ro.max_bounces = 0; }
    let mut s = Prepared::with(scene, &ro, false, lit || opt.kind == BakeKind::Environment, &keep)?; ready(&mut s); let from: Vec<bool> = s.insts.iter().map(|i| sources.contains(&i.object) && i.geom().is_some()).collect(); let own = s.insts.iter().position(|i| i.object == active && i.geom().is_some()); if !opt.selected_to_active && own.is_none() { return Err(XenError::invalid("the active object has no size: its matrix is flat")); }
    if opt.kind == BakeKind::Shadow { for (k, i) in s.insts.iter_mut().enumerate() { if from[k] || Some(k) == own { i.visible |= (i.visible & see::ALL) << see::CATCHER_SHIFT; } i.origin.hidden = false; } for l in &mut s.lamps { l.origin.hidden = false; } }
    let plain_light = opt.kind == BakeKind::Shadow; let all = matches!(opt.kind, BakeKind::Combined | BakeKind::Shadow); let only = Only { emit: all && (opt.emit || plain_light), direct: opt.direct || plain_light, indirect: opt.indirect || plain_light, diffuse: if all { opt.diffuse || plain_light } else { opt.kind == BakeKind::Diffuse }, glossy: if all { opt.glossy || plain_light } else { opt.kind == BakeKind::Glossy }, transmission: if all { opt.transmission || plain_light } else { opt.kind == BakeKind::Transmission } };
    stats.prepare = start.elapsed(); let begin = Instant::now(); let jitter = !opt.selected_to_active || opt.antialias;
    // The same spot again and again gives the same value, unless the shader itself draws random numbers.
    let same = !jitter && !lit && opt.kind != BakeKind::Ao && !s.shaders.iter().any(|s| s.program.info.uses_ao || s.program.info.uses_bevel); let samples = if opt.kind == BakeKind::Position || same { 1 } else { opt.samples.max(1) };
    let (sums, plain) = trace(&BakeJob { scene: &s, options: &ro, bake: opt, low: &low, texels: &texels, from: &from, own, only, lit, samples, jitter, size: [target.width, target.height] })?; if sums.len() != texels.len() || (opt.divides(lit) && plain.len() != texels.len()) { return Err(XenError::invalid("the bake returned another number of texels")); }
    let done: Vec<Vec4> = sums.par_iter().enumerate().map(|(i, s)| {
        if s.1 == 0 { return Vec4::ZERO; } let mut v = s.0 / s.1 as f32; if opt.divides(lit) { let p = plain[i] / s.1 as f32; v = if opt.kind == BakeKind::Shadow { Vec3::select(p.cmpgt(Vec3::ZERO), v / p, Vec3::ONE) } else { safe_div(v, p) }; }
        if opt.kind == BakeKind::Normal { let e = low.encode(&texels[i], v.normalize_or_zero(), opt); v = Vec3::new(opt.normal_r.of(e), opt.normal_g.of(e), opt.normal_b.of(e)) * 0.5 + 0.5; } finite(v).extend(1.0)
    }).collect();
    for ((x, v), (_, n)) in texels.iter().zip(&done).zip(&sums) { if *n == 0 { stats.missed += 1; continue; } stats.covered += 1; target.pixels[x.at as usize] = v.to_array(); target.baked[x.at as usize] = true; }
    if opt.margin > 0 { let hit: Vec<Texel> = texels.iter().zip(&sums).filter(|x| x.1.1 > 0).map(|x| *x.0).collect(); margin(target, &low, &hit, opt); } stats.trace = begin.elapsed(); Ok(stats)
}
/// The CPU's way: texels in groups, points sorted by shader.
fn sample(job: &BakeJob) -> BakeSums {
    let BakeJob { scene: s, options: ro, bake: opt, low, texels, from, own, only, lit, samples, jitter, size } = *job; let w = size[0] as usize; let plan = crate::passes::Plan::new(&RenderOptions { passes: vec![], ..Default::default() }); let tracer = Tracer { scene: s, opt: ro, extra: false, ao: false, only: Some(only), plan: &plan };
    let starts = |points: &[(u32, u32, Found, Vec3, Vec3, Rng)]| -> Vec<Path> { points.iter().map(|(_, k, f, p, n, rng)| { let mut r = *rng; r.next_bounce(); let mut p = Path::camera(*k, 1, Ray { o: *p + *n, d: -*n, tmin: 0.0, tmax: f32::INFINITY, time: 0.0 }, r, 0.0, 0.0, false); p.on = (f.inst, f.prim); p.from = p.ray.o; p }).collect() };
    const PART: usize = 256;
    let done: Vec<BakeSums> = texels.par_chunks(PART).map_init(|| (Scratch::default(), vec![Closures::default(); 64]), |(scratch, cls), part| {
        let mut sum = vec![(Vec3::ZERO, 0u32); part.len()]; let mut extra = vec![Vec3::ZERO; if opt.divides(lit) { part.len() } else { 0 }];
        // Up to a few thousand points at a time.
        let step = (4096 / part.len()).max(1) as u32; let mut n0 = 0;
        // A normal bake looks at one spot again and again only for what the shader draws at random. Where all lobes simply follow the surface that cannot change it: one sample tells.
        let early = opt.kind == BakeKind::Normal && !jitter && samples > 1; let mut settled = vec![false; part.len()];
        while n0 < samples {
            let n1 = if early && n0 == 0 { 1 } else { (n0 + step).min(samples) }; let mut points: Vec<(u32, u32, Found, Vec3, Vec3, Rng)> = Vec::with_capacity(part.len() * (n1 - n0) as usize);
            for (k, x) in part.iter().enumerate() { if settled[k] { continue; } let mut last: Option<(Found, Hit)> = None; for n in n0..n1 {
                let rng = Rng::from_seed(crate::rng::hash2(x.at, opt.seed), n); let (mut u, mut v) = (x.u, x.v); if n > 0 && jitter { let r = rng.get2(dim::FILTER); (u, v) = low.weights(x.tri, Vec2::new((x.at as usize % w) as f32 + r.x, (x.at as usize / w) as f32 + r.y)); }
                if !jitter && let Some((f, q)) = &last { points.push((s.insts[f.inst as usize].slot(f.prim).shader, k as u32, *f, q.position, q.normal, rng)); continue; }
                let found = if opt.selected_to_active { let r = low.ray(x.tri as usize, u, v, opt); s.nearest_of(&r, from) } else { Some(Found { t: 1.0, u, v, inst: own.unwrap_or(0) as u32, prim: x.tri, time: 0.0 }) };
                let Some(mut f) = found else { if jitter { continue } break }; f.t = 1.0; let q = s.surface(f.inst, f.prim, f.u, f.v, 0.0); last = Some((f, q)); points.push((s.insts[f.inst as usize].slot(f.prim).shader, k as u32, f, q.position, q.normal, rng));
            } }
            if lit {
                let mut tile = Tile { core: vec![Core::default(); part.len()], extra: vec![], catch: vec![], more: vec![], ids: vec![] };
                let mut paths = starts(&points); let first: Vec<Found> = points.iter().map(|p| p.2).collect();
                tracer.run_from(&mut paths, &first, &mut tile, scratch); for (_, k, ..) in &points { sum[*k as usize].1 += 1; } for (s, c) in sum.iter_mut().zip(&tile.core) { s.0 += c.rgb; }
            }
            if opt.kind == BakeKind::Shadow {
                // The same paths again, meeting only the baked objects.
                let mut tile = Tile { core: vec![Core::default(); part.len()], extra: vec![], catch: vec![Catch::default(); part.len()], more: vec![], ids: vec![] }; let first: Vec<Found> = points.iter().map(|p| p.2).collect(); let mut paths = starts(&points); for p in &mut paths { p.flags |= f::CATCHER_PASS | f::CATCHER_HIT; }
                tracer.run_from(&mut paths, &first, &mut tile, scratch); for (e, c) in extra.iter_mut().zip(&tile.catch) { *e += c.catcher; }
            } else if !lit || !opt.color {
                points.sort_by_key(|p| (p.0, p.1));
                for g in points.chunk_by(|a, b| a.0 == b.0) { for c in g.chunks(64) {
                    let sh = &s.shaders[c[0].0 as usize]; let rngs: Vec<ShadeRng> = c.iter().map(|p| { let mut r = p.5; r.next_bounce(); ShadeRng { rng: r, sharp: f32::MAX } }).collect();
                    let hits: Vec<Hit> = c.iter().enumerate().map(|(j, p)| { let dp = low.spacing(&part[p.1 as usize]); let mut q = s.hit(&p.2, p.3 + p.4, -p.4, dp); q.seed = j as u32; q.flags |= xen_shade::flag::CAMERA; if sh.bump_correction { q.flags |= xen_shade::flag::BUMP_CORRECTION; } q }).collect();
                    // Values that do not depend on the material need no shader.
                    let bare = matches!(opt.kind, BakeKind::Position | BakeKind::Uv | BakeKind::Ao | BakeKind::Environment);
                    if !bare { let host = Shading::new(s, &rngs); host.shader.set(c[0].0); xen_shade::eval_batch(&sh.program, &hits, &host, &mut cls[..c.len()]); }
                    for (j, p) in c.iter().enumerate() {
                        let (q, cl) = (&hits[j], &cls[j]); if lit { extra[p.1 as usize] += color(cl, q, opt.kind); continue; }
                        let v = match opt.kind {
                            BakeKind::Position => q.position, BakeKind::Uv => s.uv(q), BakeKind::Environment => { let sky = &s.sky; match (sky.constant, sky.shader) { (Some(c), _) => c, (_, Some(k)) => tracer.glow(k, &sky_hit(q.position.normalize_or(Vec3::Z), xen_shade::flag::CAMERA, 0.0), scratch), _ => Vec3::ZERO } } BakeKind::Normal => { if early && cl.lobes().iter().all(|c| c.normal.distance_squared(q.normal) < 1e-10) { settled[p.1 as usize] = true; } mean_normal(cl, q) } BakeKind::Emit => finite(cl.emission), BakeKind::Roughness => Vec3::splat(roughness(cl)),
                            BakeKind::Ao => { let (d, _) = cos_hemisphere(q.normal, rngs[j].rng.get2(dim::AO_PASS)); let (at, me) = tracer.start(q, d); s.transmittance(&Ray { o: at, d, tmin: 0.0, tmax: if opt.ao_distance > 0.0 { opt.ao_distance } else { f32::INFINITY }, time: 0.0 }, see::SHADOW, me, me, ro.transparent_bounces, q, 0.0, &Stack::default(), &rngs[j].rng, scratch) }
                            _ => color(cl, q, opt.kind),
                        };
                        let e = &mut sum[p.1 as usize]; e.0 += finite(v); e.1 += 1;
                    }
                } }
            }
            n0 = n1;
        }
        (sum, extra)
    }).collect();
    let mut out: BakeSums = (Vec::with_capacity(texels.len()), vec![]); for (a, b) in done { out.0.extend(a); out.1.extend(b); } out
}
impl Low<'_> {
    /// Width of a texel on the surface, in metres.
    pub fn spacing(&self, x: &Texel) -> f32 { let q = self.uv[x.tri as usize]; let a = (q[1] - q[0]).perp_dot(q[2] - q[0]).abs(); let [p, b, c] = self.geom.tris[x.tri as usize].map(|p| self.m.transform_point3(p)); if a > 0.0 { ((b - p).cross(c - p).length() / a).sqrt() } else { 0.0 } }
}
fn mean_normal(cl: &Closures, h: &Hit) -> Vec3 { let n: Vec3 = cl.lobes().iter().filter(|c| c.kind != kind::TRANSPARENT && c.kind != kind::RAY_PORTAL).map(|c| c.normal * avg(c.weight).abs()).sum(); n.normalize_or(h.normal) }
/// Roughness as set in the nodes, weighted over the lobes.
fn roughness(cl: &Closures) -> f32 {
    let (mut r, mut s) = (0.0, 0.0); for c in cl.lobes() { let v = if matches!(c.kind, kind::OREN_NAYAR | kind::ROUGH_TRANSLUCENT) { c.param } else if is_microfacet(c.kind) { safe_sqrt(c.alpha_x * c.alpha_y).sqrt() } else if is_subsurface(c.kind) || is_diffuse(c.kind) { continue } else if c.kind == kind::TRANSPARENT { 0.0 } else { 1.0 }; let w = avg(c.weight).abs(); r += v * w; s += w; } if s > 0.0 { r / s } else { 1.0 }
}
fn color(cl: &Closures, h: &Hit, k: BakeKind) -> Vec3 {
    cl.lobes().iter().map(|c| { let (d, t, g) = (is_diffuse(c.kind) || is_subsurface(c.kind), is_transmission(c.kind), is_glass(c.kind)); let full = |r, t| if is_subsurface(c.kind) { c.weight } else { xen_shade::bsdf::albedo(c, h, r, t) };
        match k { BakeKind::Diffuse if d => full(true, true), BakeKind::Glossy if !d && !t && c.kind < kind::TRANSPARENT => full(true, false), BakeKind::Transmission if t || g => full(false, true), _ => Vec3::ZERO } }).sum()
}

/// A part of the sheet: the texels that a bake and its margin can touch.
struct Part { x: usize, y: usize, w: usize, h: usize, sheet: usize }
impl Part { fn at(&self, i: usize) -> usize { (i / self.w + self.y) * self.sheet + i % self.w + self.x } }
/// Colours the texels around what was baked (`texels`). Texels that any bake filled stay as they are.
fn margin(t: &mut BakeTarget, low: &Low, texels: &[Texel], opt: &BakeOptions) {
    let (sw, sh, m) = (t.width as usize, t.height as usize, opt.margin as usize); let tangent = opt.kind == BakeKind::Normal && opt.normal_space == NormalSpace::Tangent; if texels.is_empty() { return; }
    let (x0, x1, y0, y1) = texels.iter().fold((sw, 0, sh, 0), |(a, b, c, d), x| { let (x, y) = (x.at as usize % sw, x.at as usize / sw); (a.min(x), b.max(x), c.min(y), d.max(y)) }); let (x, y) = (x0.saturating_sub(m + 2), y0.saturating_sub(m + 2));
    let part = Part { x, y, w: (x1 + m + 3).min(sw) - x, h: (y1 + m + 3).min(sh) - y, sheet: sw }; let (w, h) = (part.w, part.h); let mut mine = vec![false; w * h]; for x in texels { mine[(x.at as usize / sw - part.y) * w + x.at as usize % sw - part.x] = true; }
    let across = opt.margin_type == MarginType::AdjacentFaces && !tangent; let start: Vec<usize> = (0..w * h).into_par_iter().with_min_len(1 << 14).filter(|&i| mine[i] && around(i, w, h, 8).any(|(j, _)| !mine[j])).collect();
    // Both kinds grow by straight steps, the one that looks at the adjoining faces by one more, as Blender's pictures show. Where no face adjoins that kind
    // goes only half as far: up to m + 2 when a straight step is 2 and one across 3.
    let near: Vec<usize> = if across { rings(start.clone(), &mine, w, h, m + 2, |straight| if straight { 2 } else { 3 }).into_iter().flatten().collect() } else { vec![] };
    let rings = rings(start, &mine, w, h, m + across as usize, |straight| if straight { 1 } else { usize::MAX }); let mut ready = mine.clone(); let mut open = vec![false; if across { w * h } else { 0 }];
    if across { adjacent(t, &part, &mine, &mut ready, &mut open, low, texels, &rings); for i in near { open[i] = false; } }
    // What is left gets the mean of the neighbours that have a colour, straight ones counting double.
    let mut fill = |ring: &[usize], ready: &mut [bool], open: &[bool]| {
        let (px, have) = (&t.pixels, &*ready);
        let new: Vec<Option<[f32; 4]>> = ring.par_iter().with_min_len(256).map(|&i| { if have[i] || open.get(i).is_some_and(|o| *o) { return None; } let (mut s, mut n) = (Vec4::ZERO, 0.0); for (j, k) in around(i, w, h, 8) { if have[j] { s += Vec4::from_array(px[part.at(j)]) * k; n += k; } } (n > 0.0).then(|| (s / n).to_array()) }).collect();
        for (&i, v) in ring.iter().zip(new) { if let Some(v) = v { ready[i] = true; let i = part.at(i); if !t.baked[i] { t.pixels[i] = v; } } }
    };
    for ring in &rings[1..] { fill(ring, &mut ready, &open); }
    // Holes between islands close where three more straight steps fill them wholly; bigger ones stay as they are.
    if across { for ring in holes(&ready, &part, rings.iter().flatten().copied(), t.height as usize, 3) { fill(&ring, &mut ready, &[]); } }
}
/// Rings of texels without a colour that `steps` straight steps from those that have one close wholly.
fn holes(ready: &[bool], part: &Part, from: impl Iterator<Item = usize>, sheet_h: usize, steps: usize) -> Vec<Vec<usize>> {
    let (w, h) = (part.w, part.h); let mut step = vec![0usize; w * h]; let mut rings: Vec<Vec<usize>> = vec![from.filter(|&i| ready[i]).collect()];
    for k in 1..=steps { let mut next = vec![]; for &i in &rings[k - 1] { for (j, _) in around(i, w, h, 4) { if !ready[j] && step[j] == 0 { step[j] = k; next.push(j); } } } rings.push(next); } rings.remove(0);
    // A hole that goes on beyond those steps, or out of this part of the sheet, does not close.
    let mut seen = vec![false; w * h]; let mut closes = vec![false; w * h];
    for &i in rings.iter().flatten() {
        if seen[i] { continue; } seen[i] = true; let mut all = vec![i]; let mut at = 0; let mut whole = true;
        while at < all.len() { let i = all[at]; at += 1; let (x, y) = (i % w, i / w); whole &= !(x == 0 && part.x > 0 || y == 0 && part.y > 0 || x + 1 == w && part.x + w < part.sheet || y + 1 == h && part.y + h < sheet_h); for (j, _) in around(i, w, h, 4) { if ready[j] || seen[j] { continue; } if step[j] == 0 { whole = false; } else { seen[j] = true; all.push(j); } } }
        for i in all { closes[i] = whole; }
    }
    for r in &mut rings { r.retain(|&i| closes[i]); } rings
}
/// Texels by their distance from the first ones, up to `reach`.
fn rings(first: Vec<usize>, inside: &[bool], w: usize, h: usize, reach: usize, step: impl Fn(bool) -> usize) -> Vec<Vec<usize>> {
    let mut dist: Vec<usize> = inside.iter().map(|i| if *i { 0 } else { usize::MAX }).collect(); let mut rings = vec![vec![]; reach + 1]; rings[0] = first;
    for d in 0..=reach {
        let ring = std::mem::take(&mut rings[d]); let ring: Vec<usize> = ring.into_iter().filter(|&i| dist[i] == d).collect();
        for &i in &ring { for (j, k) in around(i, w, h, 8) { let e = d.saturating_add(step(k == 2.0)); if e <= reach && e < dist[j] { dist[j] = e; rings[e].push(j); } } } rings[d] = ring;
    } rings
}
/// The first `n` neighbours of a texel within the sheet, with their weights.
fn around(i: usize, w: usize, h: usize, n: usize) -> impl Iterator<Item = (usize, f32)> {
    let (x, y) = ((i % w) as isize, (i / w) as isize);
    AROUND[..n].iter().filter_map(move |&(dx, dy)| { let (a, b) = (x + dx, y + dy); (a >= 0 && b >= 0 && a < w as isize && b < h as isize).then(|| (b as usize * w + a as usize, if dx == 0 || dy == 0 { 2.0 } else { 1.0 })) })
}
const AROUND: [(isize, isize); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
/// `open`: those that no face adjoins, or one off the sheet. Texels beyond a seam take the colour of the face that the seam joins to, from as far inside it as they lie outside.
fn adjacent(t: &mut BakeTarget, part: &Part, mine: &[bool], ready: &mut [bool], open: &mut [bool], low: &Low, texels: &[Texel], rings: &[Vec<usize>]) {
    let (w, h) = (part.w, part.h); let m = &low.i.mesh; let faces = m.corner_faces(); let Some(uvs) = m.uv(&low.name) else { return }; let size = Vec2::new(t.width as f32, t.height as f32);
    let mut by_edge: Vec<[u32; 2]> = vec![[u32::MAX; 2]; m.edges_len()]; for (c, &e) in m.corner_edge.iter().enumerate() { let s = &mut by_edge[e as usize]; if s[0] == u32::MAX { s[0] = c as u32; } else if s[1] == u32::MAX { s[1] = c as u32; } }
    let after = |c: u32| { let r = m.face(faces[c as usize] as usize); let n = c as usize + 1; if n == r.end { r.start } else { n } };
    // The face each texel is nearest to, spread outwards.
    let mut near = vec![u32::MAX; w * h]; for x in texels { near[(x.at as usize / part.sheet - part.y) * w + x.at as usize % part.sheet - part.x] = low.geom.face[x.tri as usize]; } let fresh: Vec<usize> = rings[1..].iter().flatten().copied().collect();
    for &i in &fresh { if let Some((j, _)) = around(i, w, h, 8).find(|(j, _)| near[*j] != u32::MAX) { near[i] = near[j]; } }
    let old = &t.pixels; let new: Vec<(Option<[f32; 4]>, bool)> = fresh.par_iter().with_min_len(64).map(|&i| { let mut alone = false; let c = (|| {
        if t.baked[part.at(i)] || near[i] == u32::MAX { return None; } let p = Vec2::new((i % w + part.x) as f32 + 0.5, (i / w + part.y) as f32 + 0.5); let f = near[i] as usize; let mut best: Option<(f32, u32, f32)> = None;
        for c in m.face(f) { let (a, b) = (uvs[c] * size, uvs[after(c as u32)] * size); let e = b - a; let k = ((p - a).dot(e) / e.length_squared().max(1e-20)).clamp(0.0, 1.0); let d = (a + e * k).distance(p); if best.is_none_or(|q| d < q.0) { best = Some((d, c as u32, k)); } }
        let (d, c, k) = best?; let pair = by_edge[m.corner_edge[c as usize] as usize]; let o = if pair[0] == c { pair[1] } else { pair[0] }; if o == u32::MAX { alone = true; return None; }
        let n = after(o) as u32; let k = if m.corner_vert[c as usize] == m.corner_vert[o as usize] { k } else { 1.0 - k }; let (a, b) = (uvs[o as usize] * size, uvs[n as usize] * size); let e = b - a; let mine_len = (uvs[after(c)] * size - uvs[c as usize] * size).length(); if e.length() < 1e-6 || mine_len < 1e-6 { return None; }
        let r = m.face(faces[o as usize] as usize); let mid = r.clone().map(|c| uvs[c]).sum::<Vec2>() / r.len() as f32 * size; let side = e.perp() / e.length(); let side = if side.dot(mid - a) < 0.0 { -side } else { side }; let q = a + e * k + side * (d * e.length() / mine_len);
        if q.x < 0.0 || q.y < 0.0 || q.x >= size.x || q.y >= size.y { alone = true; return None; } let (x, y) = ((q.x as usize).wrapping_sub(part.x), (q.y as usize).wrapping_sub(part.y)); if x >= w || y >= h { return None; } let j = y * w + x; mine[j].then(|| old[part.at(j)]) })(); (c, alone)
    }).collect();
    for (&i, (v, alone)) in fresh.iter().zip(new) { open[i] = alone; if let Some(v) = v { t.pixels[part.at(i)] = v; ready[i] = true; } }
}
