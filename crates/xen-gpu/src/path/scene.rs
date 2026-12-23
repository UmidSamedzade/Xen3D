//! `xen_render`'s prepared scene in video memory: one pool of words, tables, lights, textures and acceleration structures.
use crate::ctx::Ctx;
use bytemuck::{Pod, Zeroable};
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use wgpu::BufferUsages as U;
use xen_core::{AttrData, Domain, Mesh, Result, Vec3, Vec4, XenError};
use xen_render::{Pass, RenderOptions, camera::{Kind, Pano}, geom::{Geom, Source, element, value}, light::Shape, motion::{Shapes, Track}, rng, scene::{Body, NONE, Prepared, see}, volume::{Field, Method}};
use xen_shade::{Extension, Interpolation, has, texture::TexturePixels, wgsl::Entry};

/// Flag of objects that move while the shutter is open.
const MOVES: u32 = 128;
/// Marks objects that rays kept to one object (subsurface, bevel) are asked of.
const LOCAL: u32 = 64;
/// Mask bit of the objects a bake looks for.
const MARK: u32 = 128;
/// Textures one kernel may index.
pub const MAX_TEXTURES: usize = crate::textures::MAX_TEXTURES as usize;

/// `Params` of common.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Params {
    pub size: [u32; 2], pub origin: [u32; 2], pub window: [u32; 2], pub samples: u32, pub seed: u32, pub bits: u32, pub shared: u32, pub features: u32, pub extra: u32,
    pub max_bounces: u32, pub diffuse_bounces: u32, pub glossy_bounces: u32, pub transmission_bounces: u32, pub transparent_bounces: u32, pub min_light_bounces: u32, pub min_transparent_bounces: u32, pub caustics: u32,
    pub clamp_direct: f32, pub clamp_indirect: f32, pub blur_glossy: f32, pub ao_distance: f32, pub transparent_film: u32, pub sky_shader: u32, pub sky_constant: u32, pub sky_visible: u32, pub sky_color: [f32; 3], pub catchers: u32,
    pub sobol: u32, pub local_lamps: u32, pub solid_lamps: u32, pub suns: u32, pub lamp_count: u32, pub solid_count: u32, pub sun_count: u32, pub glow_of: u32, pub leaf_of: u32, pub node_count: u32, pub distant_count: u32, pub sky_pick: u32,
    pub env_rows: u32, pub env_cols: u32, pub env_value: u32, pub env_w: u32, pub env_h: u32, pub env_total: f32, pub exposure: f32, pub threshold: f32,
    pub cam_world: [[f32; 4]; 4], pub cam_local: [[f32; 4]; 4], pub cam_window: [[f32; 4]; 4], pub cam_center: [f32; 2], pub cam_half: [f32; 2], pub cam_near: f32, pub cam_length: f32, pub cam_focus: f32, pub cam_aperture: f32,
    pub cam_blades: f32, pub cam_rotation: f32, pub cam_squeeze: f32, pub cam_kind: u32, pub cam_pano: [f32; 8], pub cam_dp: f32, pub cam_dd: f32, pub see_through: u32, pub local_count: u32, pub only: u32, pub slots: u32, pub lobes: u32, pub pending: u32,
    pub clear_glass: f32, pub plan: u32, pub names: u32, pub views: u32, pub fast_bounces: u32, pub fast_add: u32, pub fast_distance: f32, pub fast_factor: f32,
    pub opens: f32, pub closes: f32, pub rolling: f32, pub moving: u32, pub cam_way: u32, pub media: u32, pub world_medium: u32, pub volume_bounces: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Inst { world: [[f32; 4]; 3], local: [[f32; 4]; 3], color: [f32; 4], index: f32, random: f32, terminator: f32, shading_offset: f32, tris: u32, corners: u32, faces: u32, normals: u32, slots: u32, tri_slot: u32, glow_base: u32, visible: u32, flags: u32, strands: u32, uv: u32, corner_vert: u32, lit_in: [u32; 2], shades_in: [u32; 2], sets: u32, names: [f32; 2], flow: u32 }
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Shader { function: u32, flags: u32, pass_index: f32, attributes: u32, bases: [u32; 4], glow: [f32; 3], may: u32 }
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Lamp { co: [f32; 3], kind: u32, strength: [f32; 3], eval: f32, dir: [f32; 3], visible: u32, u: [f32; 3], lu: f32, v: [f32; 3], lv: f32, w: [f32; 3], radius: f32, a: f32, b: f32, c: f32, d: f32, flags: u32, shader: u32, emitter: u32, sets: u32, world: [[f32; 4]; 3], local: [[f32; 4]; 3] }
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Node { lo: [f32; 3], power: f32, hi: [f32; 3], spread: f32, axis: [f32; 3], falloff: f32, cos: f32, sin: f32, kid: u32, parent: u32 }
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Distant { dir: [f32; 3], irradiance: f32, angle: f32, aimed: u32, pad: [u32; 2] }

pub struct SceneGpu { pub params: Params, pub params_buffer: wgpu::Buffer, pub layout: wgpu::BindGroupLayout, pub group: wgpu::BindGroup, pub texture_layout: wgpu::BindGroupLayout, pub textures: wgpu::BindGroup, pub hair: bool, pub triangles: u64,
    // The bind group names it, but the driver finds the levels below through it.
    _trees: (wgpu::Tlas, wgpu::Tlas, Vec<wgpu::Blas>) }

/// Writes a track's keys: how many, and where their times and parts are.
fn track(t: Option<&Track>, w: &mut Pool) -> (u32, u32, u32) { let Some(t) = t else { return (0, 0, 0) }; let k = t.numbers(); (k.len() as u32, w.f(&t.times), w.f(k.as_flattened())) }
/// Boxes in the world around everywhere the triangles, hairs or points of an object get to.
fn places(i: &xen_render::scene::Inst) -> Vec<[f32; 6]> {
    let (mut times, turn) = i.track.as_ref().map_or((vec![], 0.0), |t| t.moments()); if let Some(b) = &i.bend { times.extend(&b.times); } times.sort_by(f32::total_cmp); times.dedup(); let poses: Vec<glam::Affine3A> = times.iter().map(|t| i.pose(*t).to_world).collect();
    let count = match &i.shape { Body::Mesh(g) => g.tris.len(), Body::Hair(h) => h.segs.len(), Body::Balls(b) => b.at.len() };
    (0..count as u32).into_par_iter().map(|k| {
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); let mut last: Vec<Vec3> = vec![]; let (mut far, mut step) = (0.0f32, 0.0f32);
        for (t, m) in times.iter().zip(&poses) {
            // Points whose hull holds the shape, and its thickness.
            let (p, r): (Vec<Vec3>, f32) = match &i.shape {
                Body::Mesh(_) => (i.tri(k, *t).to_vec(), 0.0), Body::Balls(b) => { let v = b.at[k as usize]; (vec![v.truncate()], v.w.abs()) }
                Body::Hair(h) => { let [a, b, c, d] = i.bend.as_ref().map_or_else(|| h.segs[k as usize], |b| b.segment(k, *t)).0; let q = [b, b + (c - a) / 6.0, c - (d - b) / 6.0, c]; (q.iter().map(|v| v.truncate()).collect(), q.iter().fold(0.0, |m, v| m.max(v.w.abs()))) }
            };
            let r = r * glam::Mat3::from(m.matrix3).to_cols_array().iter().map(|x| x * x).sum::<f32>().sqrt(); let p: Vec<Vec3> = p.into_iter().map(|p| m.transform_point3(p)).collect(); let c = Vec3::from(m.translation);
            for (n, p) in p.iter().enumerate() { lo = lo.min(*p - r); hi = hi.max(*p + r); far = far.max(p.distance(c)); if let Some(q) = last.get(n) { step = step.max(p.distance(*q)); } } if let Some(q) = last.last() { step = step.max(q.distance(p[p.len() - 1])); } last = p;
        }
        // Between two moments things bulge out of the straight line by the arc's height, and what changes size or shape meanwhile by a little more.
        let pad = turn * turn * far * 0.125 + turn * 0.5 * (step + turn * far) + lo.abs().max(hi.abs()).max_element() * 1e-6; let (lo, hi) = (lo - pad, hi + pad); if lo.is_finite() && hi.is_finite() { [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z] } else { [0.0; 6] }
    }).collect()
}
/// Volumes, see inside.wgsl: how many, then 24 words each. Their attributes are sources like those of surfaces, kinds 10 (place in a box) and 11 (a grid).
fn media(p: &mut Params, s: &Prepared, w: &mut Pool) {
    let mut grids: HashMap<usize, u32> = HashMap::new(); let bits = |v: Vec3| v.to_array().map(f32::to_bits); let mut all = vec![s.media.len() as u32];
    for m in &s.media {
        let mut fields = vec![];
        for f in &m.fields { let mut r = [0u32; 12]; match f {
            Field::Const(v) => r[4..8].copy_from_slice(&v.to_array().map(f32::to_bits)), Field::Box(lo, k) => { r[0] = 10; r[4..7].copy_from_slice(&bits(*lo)); r[8..11].copy_from_slice(&bits(*k)); }
            Field::Grid(g) => { r[0] = 11; r[1] = *grids.entry(Arc::as_ptr(g) as usize).or_insert_with(|| { let at = w.f(&g.values); let mut h: Vec<u32> = g.dims.iter().map(|d| *d as u32).collect(); h.push(g.channels as u32); h.extend(rows(&g.to_index).as_flattened().iter().map(|x| x.to_bits())); h.extend([g.background.to_bits(), g.cubic as u32, at]); w.u(h) }); }
        } fields.extend(r); }
        let at = w.u(fields); let c = &m.cells; let range = w.f(c.range.as_flattened()); let b = if m.inst == NONE { (Vec3::ZERO, Vec3::ZERO) } else { let b = s.insts[m.inst as usize].bounds(); (b.lo, b.hi) };
        all.extend([m.shader, m.inst, at, m.varies as u32 | ((m.method != Method::Equiangular) as u32) << 1 | ((m.method != Method::Distance) as u32) << 2, m.scale.to_bits(), m.group as u32]); all.extend(bits(c.lo)); all.extend(bits(c.scale)); all.extend(c.dims.map(|d| d as u32)); all.extend([range, c.all[0].to_bits(), c.all[1].to_bits()]); all.extend(bits(b.0)); all.extend(bits(b.1));
    } p.media = w.u(all); p.world_medium = s.world_medium;
}
fn halves(x: u64) -> [u32; 2] { [x as u32, (x >> 32) as u32] }
/// The sets of objects that a light is for, its shadows are cast by, and its light group.
fn sets(o: &xen_render::path::Origin) -> u32 { o.lights as u32 | (o.shades as u32) << 8 | (o.group as u32) << 16 }
/// Infinity as WGSL writes it here.
fn inf(x: f32) -> f32 { if x >= 1e30 { 1e30 } else { x } }
fn rows(m: &glam::Affine3A) -> [[f32; 4]; 3] { let c = m.to_cols_array(); [0, 1, 2].map(|r| [c[r], c[r + 3], c[r + 6], c[r + 9]]) }

#[derive(Default)]
struct Pool { w: Vec<u32> }
impl Pool {
    fn at(&self) -> u32 { self.w.len() as u32 }
    fn u(&mut self, d: impl IntoIterator<Item = u32>) -> u32 { let a = self.at(); self.w.extend(d); a }
    fn f(&mut self, d: &[f32]) -> u32 { let a = self.at(); self.w.extend_from_slice(bytemuck::cast_slice(d)); a }
}
/// Where a mesh's shape lies in the pool.
#[derive(Clone, Copy)]
struct Placed { tris: u32, corners: u32, faces: u32, normals: u32, count: u32, blas: usize }

/// Values of an attribute as numbers, `n` for each element: 1 grey, 2 (x, y, 0, 1), 3 (x, y, z, 1), 4 as they are.
fn numbers(a: &AttrData, each: impl Iterator<Item = usize>, out: &mut Pool) -> (u32, u32) {
    let n = match a { AttrData::Bool(_) | AttrData::Int(_) | AttrData::Float(_) => 1, AttrData::Float2(_) => 2, AttrData::Float3(_) => 3, _ => 4 }; let at = out.at();
    for i in each { let v = value(a, i).to_array(); out.f(&v[..n as usize]); } (at, n)
}

pub fn upload(c: &Ctx, s: &Prepared, o: &RenderOptions, entries: &[Entry], data: &[f32], points: Option<&super::Points>) -> Result<SceneGpu> {
    let mut w = Pool::default(); let mut p = Params { sobol: w.u(rng::SOBOL[2].iter().flatten().map(|x| x.reverse_bits())), ..Default::default() };
    let mut placed: HashMap<usize, Placed> = HashMap::new(); let mut insts = vec![]; let mut verts: HashMap<usize, u32> = HashMap::new(); let mut attrs: HashMap<(usize, usize, bool), (u32, u32)> = HashMap::new(); let mut arrays: HashMap<usize, u32> = HashMap::new();
    let aovs = o.aovs.len(); let mut boxes: Vec<[f32; 6]> = vec![]; let mut blas_of = vec![]; let mut tri_blas: Vec<(u32, u32)> = vec![]; let mut shapes: Vec<Arc<Geom>> = vec![]; let mut hair_blas: Vec<(u32, u32)> = vec![];
    let mut corner_vert = |m: &Arc<Mesh>, w: &mut Pool| *verts.entry(Arc::as_ptr(m) as usize).or_insert_with(|| w.u(m.corner_vert.iter().copied()));
    for i in &s.insts {
        let mut g = Inst { world: rows(&i.to_world), local: rows(&i.to_local), color: i.info.color.to_array(), index: i.info.index, random: i.info.random, terminator: i.terminator, shading_offset: i.shading_offset, glow_base: i.glow_base, visible: i.visible, flags: i.holdout as u32 | (i.catcher as u32) << 1 | (i.corners_first as u32) << 3 | (i.origin.hidden as u32) << 4, tri_slot: NONE, uv: NONE, lit_in: halves(i.lit_in), shades_in: halves(i.shades_in), sets: sets(&i.origin), names: i.names, flow: NONE, ..Default::default() };
        match &i.shape {
            Body::Mesh(m) => {
                let q = *placed.entry(Arc::as_ptr(m) as usize).or_insert_with(|| {
                    // The hardware reads the triangles as vertices from this same pool, so they start at a multiple of three words.
                    while w.w.len() % 3 != 0 { w.w.push(0); } let tris = w.f(bytemuck::cast_slice(&m.tris)); let corners = w.u(m.corners.iter().flatten().copied());
                    let faces = w.u(m.face.iter().zip(&m.smooth).map(|(f, s)| f | (*s as u32) << 31)); let normals = w.f(bytemuck::cast_slice(&m.normals)); tri_blas.push((tris / 3, m.tris.len() as u32 * 3)); shapes.push(m.clone()); Placed { tris, corners, faces, normals, count: m.tris.len() as u32, blas: tri_blas.len() - 1 }
                });
                (g.tris, g.corners, g.faces, g.normals) = (q.tris, q.corners, q.faces, q.normals); blas_of.push((false, q.blas));
                if !i.tri_slot.is_empty() { g.tri_slot = w.u(i.tri_slot.chunks(2).map(|c| c[0] as u32 | (*c.get(1).unwrap_or(&0) as u32) << 16)); }
                debug_assert_eq!(q.count as usize, m.tris.len());
            }
            Body::Balls(b) => {
                g.flags |= 4 | 64; g.tris = w.f(bytemuck::cast_slice(&b.at.iter().map(|v| v.to_array()).collect::<Vec<_>>())); let first = boxes.len() as u32;
                for p in &b.at { let (c, r) = (p.truncate(), p.w.abs()); let (lo, hi) = if p.is_finite() { (c - r, c + r) } else { (Vec3::ZERO, Vec3::ZERO) }; boxes.push([lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]); } hair_blas.push((first, b.at.len() as u32)); blas_of.push((true, hair_blas.len() - 1));
            }
            Body::Hair(h) => {
                g.flags |= 4 | (h.round as u32) << 5; g.tris = w.f(bytemuck::cast_slice(&h.segs.iter().flat_map(|s| s.0).map(|v| v.to_array()).collect::<Vec<[f32; 4]>>())); let st = i.strands.as_ref().ok_or_else(|| XenError::invalid("hair without strands"))?;
                if s.shaders.iter().any(|h| h.flat_hair()) { g.normals = w.f(&h.place.iter().flat_map(|&(k, n)| { let a = (st.offsets[k as usize] + n) as usize; [h.across[a], h.across[a + 1]] }).flat_map(|v| v.to_array()).collect::<Vec<f32>>()); }
                // Strand, segment, segments of the strand, its length.
                let len: Vec<(u32, f32)> = st.offsets.windows(2).map(|o| { let (a, b) = (o[0] as usize, o[1] as usize); ((b - a).max(2) as u32 - 1, st.points[a..b].windows(2).map(|w| w[0].distance(w[1])).sum()) }).collect();
                g.corners = w.u(h.place.iter().flat_map(|&(t, k)| { let (n, l) = len[t as usize]; [t, k, n, l.to_bits()] })); g.strands = w.f(bytemuck::cast_slice(&st.root_uv)); if st.root_uv.is_empty() { g.strands = NONE; }
                let first = boxes.len() as u32;
                for q in &h.segs { let [a, b, c, d] = q.0; let k = [b, b + (c - a) / 6.0, c - (d - b) / 6.0, c]; let r = k.iter().fold(0.0f32, |m, p| m.max(p.w.abs())); let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN); for p in k { lo = lo.min(p.truncate() - r); hi = hi.max(p.truncate() + r); } if !(lo.is_finite() && hi.is_finite()) { (lo, hi) = (Vec3::ZERO, Vec3::ZERO); } boxes.push([lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]); }
                hair_blas.push((first, h.segs.len() as u32)); blas_of.push((true, hair_blas.len() - 1));
            }
        }
        // Attribute sources: kind, numbers an element, where, through which map; a constant or an origin; a scale.
        let mut slots = vec![]; let m = &i.mesh; let mesh = Arc::as_ptr(m) as usize;
        let mut source = |src: &Source, w: &mut Pool| -> [u32; 12] {
            let mut r = [0u32; 12]; let v4 = |r: &mut [u32; 12], at: usize, v: Vec4| for (k, x) in v.to_array().iter().enumerate() { r[at + k] = x.to_bits(); };
            match src {
                Source::Const(v) => v4(&mut r, 4, *v), Source::Hair => r[0] = 5, Source::Ball => r[0] = 8, Source::BallRandom => r[0] = 9, Source::RootUv => r[0] = 6,
                Source::Uv(k) => { let (at, n) = *attrs.entry((mesh, *k, false)).or_insert_with(|| { let d = &m.attributes[*k].data; numbers(d, 0..d.len(), w) }); r[..3].copy_from_slice(&[1, n, at]); }
                Source::Mesh(k, d) => {
                    let edge = *d == Domain::Edge; let (at, n) = *attrs.entry((mesh, *k, edge)).or_insert_with(|| { let a = &m.attributes[*k].data; if edge { numbers(a, (0..m.corner_vert.len()).map(|c| element(m, Domain::Edge, c as u32, 0)), w) } else { numbers(a, 0..a.len(), w) } });
                    r[..3].copy_from_slice(&[match d { Domain::Point => 2, Domain::Face => 3, _ => 1 }, n, at]); if *d == Domain::Point { r[3] = corner_vert(m, w); }
                }
                Source::Point(d) => { let at = *arrays.entry(Arc::as_ptr(d) as usize).or_insert_with(|| w.f(bytemuck::cast_slice(&d.iter().map(|v| v.to_array()).collect::<Vec<_>>()))); r[..4].copy_from_slice(&[2, 4, at, corner_vert(m, w)]); }
                Source::Corner(d) => { let at = *arrays.entry(Arc::as_ptr(d) as usize).or_insert_with(|| w.f(bytemuck::cast_slice(&d.iter().map(|v| v.to_array()).collect::<Vec<_>>()))); r[..3].copy_from_slice(&[7, 4, at]); }
                Source::Generated(d, lo, k) => { let at = *arrays.entry(Arc::as_ptr(d) as usize).or_insert_with(|| w.f(bytemuck::cast_slice(d))); r[..4].copy_from_slice(&[4, 3, at, corner_vert(m, w)]); v4(&mut r, 4, lo.extend(0.0)); v4(&mut r, 8, k.extend(0.0)); }
            } r
        };
        // Programs of AOV outputs have attributes of their own; words before the material's tell where.
        for q in &i.slots { let more: Vec<u32> = if aovs == 0 { vec![] } else { let at: HashMap<u32, u32> = q.more.iter().map(|(k, l)| { let r: Vec<u32> = l.iter().flat_map(|x| source(x, &mut w)).collect(); (*k, w.u(r)) }).collect(); let mine = &s.shaders[q.shader as usize].aovs; (0..aovs).rev().map(|n| mine.iter().find(|a| a.0 as usize == n).and_then(|a| at.get(&a.1)).copied().unwrap_or(NONE)).collect() };
            let r: Vec<u32> = q.sources.iter().flat_map(|x| source(x, &mut w)).collect(); w.u(more); let at = w.u(r); slots.extend([q.shader, at, q.medium]); }
        if let Some(k) = i.geom().and_then(|_| m.uv_maps.get(m.active_render_uv).or(m.uv_maps.first())).and_then(|n| m.attributes.get_index_of(n)).filter(|k| matches!(m.attributes[*k].data, AttrData::Float2(_))) { let r = source(&Source::Uv(k), &mut w); g.uv = w.u(r); }
        g.slots = w.u(slots);
        // Rays kept to one object are asked of those with subsurface scattering, bevels or local AO.
        if i.slots.iter().any(|q| { let h = &s.shaders[q.shader as usize].program.info; q.medium != NONE || h.may & has::BSSRDF != 0 || h.uses_bevel || h.uses_ao }) { g.visible |= LOCAL; }
        // Where it was a frame ago and will be in one, for the Vector pass.
        if o.passes.contains(&Pass::Vector) && let Some(m) = &i.flow {
            let turns = m.matrices.len() == 3; let bends = m.positions.len() == 3 && i.geom().is_some(); let at = |k: usize, w: &mut Pool| if bends { w.f(bytemuck::cast_slice(&m.positions[k])) } else { NONE }; let (a, b) = (at(0, &mut w), at(2, &mut w)); let cv = if bends { corner_vert(&i.mesh, &mut w) } else { NONE };
            g.flow = w.u([a, b, cv]); for k in [0, 2] { let t = if turns { glam::Affine3A::from_mat4(m.matrices[k]) } else { i.to_world }; w.f(rows(&t).as_flattened()); }
        }
        // Under an open shutter it is boxes to the hardware, one around all places of each triangle, hair or point.
        if i.track.is_some() || i.bend.is_some() {
            let (n, a, b) = track(i.track.as_ref(), &mut w); let mut head = [n, a, b, 0, 0, 0, 0, 0, 0];
            if let Some(b) = &i.bend { head[3] = b.times.len() as u32; head[4] = w.f(&b.times); match &b.shapes {
                Shapes::Mesh(k) => { head[5] = w.at(); head[6] = k[0].tris.len() as u32 * 9; for k in k { w.f(bytemuck::cast_slice(&k.tris)); } head[7] = w.at(); head[8] = k[0].normals.len() as u32 * 3; for k in k { w.f(bytemuck::cast_slice(&k.normals)); } }
                Shapes::Hair(k) => { head[5] = w.at(); head[6] = k[0].len() as u32 * 16; for k in k { w.f(&k.iter().flat_map(|s| s.0).flat_map(|v| v.to_array()).collect::<Vec<_>>()); } }
            } }
            g.flow = w.u(head); g.flags |= MOVES; let first = boxes.len() as u32; boxes.extend(places(i)); hair_blas.push((first, boxes.len() as u32 - first)); if let Some(b) = blas_of.last_mut() { *b = (true, hair_blas.len() - 1); }
        }
        insts.push(g);
    }
    media(&mut p, s, &mut w);
    // The passes: where they go, light group of the sky and mist; name and AOV programs of each shader; the camera a frame ago, now and in one.
    p.plan = w.u([s.sky.group as u32, o.mist[0].to_bits(), o.mist[1].to_bits(), o.mist[2].to_bits()].into_iter().chain(xen_render::passes::Plan::new(o).table())); p.names = w.u(s.shaders.iter().flat_map(|h| std::iter::once(h.name.to_bits()).chain((0..aovs).map(|n| h.aovs.iter().find(|a| a.0 as usize == n).map_or(NONE, |a| a.1)))).collect::<Vec<_>>());
    p.views = s.camera.as_ref().map_or(NONE, |c| w.f(c.views().map(|m| rows(&m)).as_flattened().as_flattened()));
    p.cam_way = match s.camera.as_ref().and_then(|c| c.way()) { Some(t) => { let (n, a, b) = track(Some(t), &mut w); w.u([n, a, b]) } None => NONE }; if let Some([a, b]) = o.shutter { (p.opens, p.closes, p.moving) = (a, b, 1); } p.rolling = o.rolling_shutter.unwrap_or(-1.0);
    // Lights.
    p.local_lamps = w.u(s.local_lamps.iter().copied()); p.solid_lamps = w.u(s.solid_lamps.iter().copied()); p.suns = w.u(s.suns.iter().copied()); p.glow_of = w.u(s.glow_of.iter().copied()); p.leaf_of = w.u(s.lights.leaf_of.iter().copied());
    (p.local_count, p.lamp_count, p.solid_count, p.sun_count) = (s.local_lamps.len() as u32, s.lamps.len() as u32, s.solid_lamps.len() as u32, s.suns.len() as u32);
    let lamps: Vec<Lamp> = s.lamps.iter().zip(&s.lamp_emitter).map(|(l, e)| {
        let mut g = Lamp { co: l.co.to_array(), strength: l.strength.to_array(), eval: l.eval, visible: l.visible, flags: (l.shadow as u32) << 2 | (l.origin.hidden as u32) << 3, shader: l.program.map_or(NONE, |k| k as u32), emitter: *e, sets: sets(&l.origin), world: rows(&glam::Affine3A::from_mat4(l.info.to_world)), local: rows(&glam::Affine3A::from_mat4(l.info.to_object)), ..Default::default() };
        match &l.shape {
            Shape::Point { radius, sphere } => { g.radius = *radius; g.flags |= *sphere as u32; }
            Shape::Spot { radius, sphere, dir, cos_half, smooth, spread, to_local } => { g.kind = 1; g.radius = *radius; g.flags |= *sphere as u32; g.dir = dir.to_array(); (g.a, g.b, g.c) = (*cos_half, inf(*smooth), *spread); (g.u, g.v, g.w) = (to_local.x_axis.to_array(), to_local.y_axis.to_array(), to_local.z_axis.to_array()); }
            Shape::Area { u, v, lu, lv, dir, inv_area, round, tan_half, norm } => { g.kind = 2; g.flags |= (*round as u32) << 1; (g.u, g.v, g.lu, g.lv, g.dir) = (u.to_array(), v.to_array(), *lu, *lv, dir.to_array()); (g.a, g.b, g.c) = (inf(*tan_half), *norm, *inv_area); }
            Shape::Sun { angle, one_minus_cos, pdf } => { g.kind = 3; (g.a, g.b, g.c) = (*angle, *one_minus_cos, *pdf); }
        } g
    }).collect();
    let nodes: Vec<Node> = s.lights.nodes.iter().map(|n| Node { lo: n.e.bounds.lo.to_array(), power: n.e.power, hi: n.e.bounds.hi.to_array(), spread: n.e.spread, axis: n.e.axis.to_array(), falloff: n.e.falloff, cos: n.cos, sin: n.sin, kid: n.kid, parent: n.parent }).collect();
    let distants: Vec<Distant> = s.lights.distant.iter().map(|d| Distant { dir: d.dir.unwrap_or(Vec3::Z).to_array(), irradiance: d.irradiance, angle: d.angle, aimed: d.dir.is_some() as u32, pad: [0; 2] }).collect();
    let glows: Vec<[u32; 2]> = s.glows.iter().map(|g| [g.inst, g.prim]).collect(); (p.node_count, p.distant_count, p.sky_pick) = (nodes.len() as u32, distants.len() as u32, s.sky_pick.map_or(NONE, |k| k as u32));
    // Shaders, their other objects and textures.
    let mut others: Vec<xen_shade::ObjectInfo> = vec![]; let mut tex: Vec<(&xen_shade::Texture, usize)> = vec![]; let mut tex_of: HashMap<usize, usize> = HashMap::new(); let mut table: Vec<u32> = vec![];
    for sh in &s.shaders {
        others.extend(&sh.others);
        for t in &sh.textures {
            let key = match &t.pixels { TexturePixels::U8(d) => Arc::as_ptr(d) as usize, TexturePixels::F32(d) => Arc::as_ptr(d) as usize }; let k = *tex_of.entry(key).or_insert_with(|| { tex.push((t, key)); tex.len() - 1 });
            table.extend([k as u32, t.width, t.height, match t.interpolation { Interpolation::Closest => 0, Interpolation::Linear => 1, _ => 2 } | match t.extension { Extension::Repeat => 0, Extension::Extend => 1, Extension::Clip => 2, Extension::Mirror => 3 } << 4]);
        }
    }
    let shaders: Vec<Shader> = s.shaders.iter().zip(entries).map(|(h, e)| Shader { function: e.function, flags: h.see_through as u32 | (h.glow.is_some() as u32) << 1 | (h.bump_correction as u32) << 2 | (h.program.info.uses_bump as u32) << 3 | (h.flat_hair() as u32) << 4 | (h.hollow as u32) << 5, pass_index: h.pass_index, attributes: h.program.attributes.len() as u32, bases: e.bases, glow: h.glow.unwrap_or(Vec3::ZERO).to_array(), may: h.program.info.may }).collect();
    if shaders.len() != s.shaders.len() { return Err(XenError::invalid("a shader has no compiled function")); }
    // Tables: the pixel filter first, then the background's map.
    let mut tab: Vec<f32> = s.camera.as_ref().map_or(vec![0.0; 1025], |c| c.table.clone()); if tab.len() != 1025 { return Err(XenError::invalid("the pixel filter table has the wrong size")); }
    if let Some(m) = &s.sky.map { (p.env_w, p.env_h, p.env_total) = (m.w as u32, m.h as u32, m.total); p.env_rows = tab.len() as u32; tab.extend(&m.rows); p.env_cols = tab.len() as u32; tab.extend(&m.cols); p.env_value = tab.len() as u32; tab.extend(&m.value); }
    options(&mut p, s, o);
    // Does it fit? Acceleration structures take up to about 90 bytes a triangle while they are built.
    let count: u64 = tri_blas.iter().map(|b| b.1 as u64 / 3).sum::<u64>() + boxes.len() as u64; let tex_bytes: u64 = tex.iter().map(|(t, _)| t.width as u64 * t.height as u64 * if matches!(t.pixels, TexturePixels::U8(_)) { 4 } else { 16 }).sum();
    let bytes = w.w.len() as u64 * 4 + tab.len() as u64 * 4 + data.len() as u64 * 4 + count * 90 + (insts.len() * size_of::<Inst>()) as u64 + tex_bytes + (boxes.len() * 24) as u64; c.need(bytes + (256 << 20), "the scene")?;
    if tex.len() > MAX_TEXTURES { return Err(XenError::invalid(format!("the scene uses {} pictures; the GPU renderer takes at most {MAX_TEXTURES}. Join some into atlases or use the CPU renderer", tex.len()))); }
    for (i, _) in insts.iter_mut().zip(points.map_or(&[][..], |p| &p.marked)).filter(|x| *x.1) { i.visible |= MARK; }
    let b = |l: &str, d: &[u8]| c.buffer(l, d, U::STORAGE); let words = c.buffer("geometry", bytemuck::cast_slice(&w.w), U::STORAGE | U::BLAS_INPUT)?;
    let buffers = [b("parameters", bytemuck::bytes_of(&p))?, words, b("objects", bytemuck::cast_slice(&insts))?, b("shaders", bytemuck::cast_slice(&shaders))?, b("tables", bytemuck::cast_slice(&tab))?, b("lamps", bytemuck::cast_slice(&lamps))?, b("light tree", bytemuck::cast_slice(&nodes))?, b("distant lights", bytemuck::cast_slice(&distants))?, b("glowing triangles", bytemuck::cast_slice(&glows))?, b("shader constants", bytemuck::cast_slice(data))?, b("other objects", bytemuck::cast_slice(&others))?, b("picture table", bytemuck::cast_slice(&table))?];
    let trees = trees(c, &buffers[1], &insts, points.filter(|p| p.alone).map(|p| p.own), &blas_of, (&tri_blas, &hair_blas), (&shapes, &boxes))?;
    let storage = |k: u32| wgpu::BindGroupLayoutEntry { binding: k, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None };
    let accel = |k: u32| wgpu::BindGroupLayoutEntry { binding: k, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::AccelerationStructure { vertex_return: false }, count: None };
    let slot = |k: usize| if k < 9 { k as u32 } else { k as u32 + 2 };
    let mut le: Vec<_> = (0..buffers.len()).map(|k| storage(slot(k))).collect(); le.extend([accel(9), accel(10)]);
    let layout = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("scene"), entries: &le });
    let mut e: Vec<_> = buffers.iter().enumerate().map(|(k, b)| wgpu::BindGroupEntry { binding: slot(k), resource: b.as_entire_binding() }).collect(); e.extend([wgpu::BindGroupEntry { binding: 9, resource: trees.0.as_binding() }, wgpu::BindGroupEntry { binding: 10, resource: trees.1.as_binding() }]);
    let group = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("scene"), layout: &layout, entries: &e });
    let (texture_layout, textures) = pictures(c, &tex.iter().map(|t| t.0).collect::<Vec<_>>())?; let [params_buffer, ..] = buffers;
    Ok(SceneGpu { params: p, params_buffer, layout, group, texture_layout, textures, hair: !boxes.is_empty(), triangles: s.insts.iter().filter_map(|i| i.geom()).map(|g: &Geom| g.tris.len() as u64).sum(), _trees: trees })
}

fn options(p: &mut Params, s: &Prepared, o: &RenderOptions) {
    let [x0, y0, x1, y1] = o.window(); let pattern = rng::Pattern::new(o.width, o.height, o.samples.max(1), o.seed);
    (p.size, p.origin, p.window, p.samples) = ([o.width, o.height], [x0, y0], [x1 - x0, y1 - y0], o.samples.max(1)); (p.seed, p.bits, p.shared) = (pattern.seed, pattern.bits, pattern.shared as u32);
    (p.max_bounces, p.diffuse_bounces, p.glossy_bounces, p.transmission_bounces, p.transparent_bounces) = (o.max_bounces, o.diffuse_bounces, o.glossy_bounces, o.transmission_bounces, o.transparent_bounces); (p.min_light_bounces, p.min_transparent_bounces) = (o.min_light_bounces + 1, o.min_transparent_bounces + 1); p.volume_bounces = o.volume_bounces; p.caustics = o.caustics_reflective as u32 | (o.caustics_refractive as u32) << 1;
    (p.clamp_direct, p.clamp_indirect, p.blur_glossy, p.ao_distance, p.exposure) = (o.clamp_direct, o.clamp_indirect, o.blur_glossy, o.ao_distance, o.exposure); p.transparent_film = o.transparent_film as u32; p.clear_glass = o.transparent_glass.map_or(-1.0, |r| r.powi(4)); p.catchers = s.catchers as u32; p.see_through = s.see_through as u32;
    p.sky_shader = s.sky.shader.unwrap_or(NONE); p.sky_visible = if s.sky.shader.is_some() { s.sky.visible } else { 0 }; if let Some(k) = s.sky.constant { p.sky_constant = 1; p.sky_color = k.to_array(); }
    if s.sky.shader.is_none() { p.sky_constant = 1; }
    p.fast_bounces = NONE; if let Some(g) = o.fast_gi { (p.fast_bounces, p.fast_add, p.fast_distance, p.fast_factor) = (if g.add { NONE } else { g.bounces }, g.add as u32, inf(g.distance), g.factor); }
    let Some(c) = &s.camera else { return }; let i = &s.camera_info; (p.cam_world, p.cam_local, p.cam_window) = (i.to_world.to_cols_array_2d(), i.to_camera.to_cols_array_2d(), i.to_window.to_cols_array_2d());
    (p.cam_center, p.cam_half, p.cam_near, p.cam_length, p.cam_focus, p.cam_aperture, p.cam_blades, p.cam_rotation, p.cam_squeeze) = (c.center.to_array(), c.half.to_array(), c.near, inf(c.length), c.focus, c.aperture, c.blades, c.rotation, c.squeeze);
    (p.cam_dp, p.cam_dd) = if matches!(c.kind, Kind::Orthographic) { (c.pixel, 0.0) } else { (0.0, c.pixel) }; let q = &mut p.cam_pano;
    p.cam_kind = match &c.kind {
        Kind::Perspective => 0, Kind::Orthographic => 1, Kind::Panorama(Pano::Equirect(r)) => { q[..4].copy_from_slice(r); 2 } Kind::Panorama(Pano::Cubemap) => 3, Kind::Panorama(Pano::Mirrorball) => 4, Kind::Panorama(Pano::Equidistant { fov }) => { q[0] = *fov; 5 }
        Kind::Panorama(Pano::Equisolid { lens, fov, w, h }) => { q[..4].copy_from_slice(&[*lens, *fov, *w, *h]); 6 } Kind::Panorama(Pano::Polynomial { k, fov, w, h }) => { q.copy_from_slice(&[k[0], *fov, *w, *h, k[1], k[2], k[3], k[4]]); 7 } Kind::Panorama(Pano::Cylinder(r)) => { q[..4].copy_from_slice(r); 8 }
    };
}

/// Where shapes start in a buffer, and how many of its elements they take.
type Spans<'a> = &'a [(u32, u32)];
/// Trees over the triangles and hairs of each shape, and over the placed objects: all of them, and only the shadow catchers.
fn trees(c: &Ctx, words: &wgpu::Buffer, insts: &[Inst], alone: Option<u32>, of: &[(bool, usize)], (tris, hairs): (Spans, Spans), (shapes, boxes): (&[Arc<Geom>], &[[f32; 6]])) -> Result<(wgpu::Tlas, wgpu::Tlas, Vec<wgpu::Blas>)> {
    use wgpu::*; let geo = AccelerationStructureGeometryFlags::OPAQUE; let fast = AccelerationStructureFlags::PREFER_FAST_TRACE; let boxes = c.buffer("hair boxes", bytemuck::cast_slice(boxes), U::BLAS_INPUT)?;
    if insts.len() as u32 > c.limits.max_tlas_instance_count || insts.len() >= 1 << 24 { return Err(XenError::invalid(format!("the scene has {} objects; this GPU takes at most {}", insts.len(), c.limits.max_tlas_instance_count.min((1 << 24) - 1)))); }
    let ts: Vec<_> = tris.iter().map(|&(_, n)| BlasTriangleGeometrySizeDescriptor { vertex_format: VertexFormat::Float32x3, vertex_count: n, index_format: None, index_count: None, flags: geo }).collect(); let hs: Vec<_> = hairs.iter().map(|&(_, n)| BlasAABBGeometrySizeDescriptor { primitive_count: n, flags: geo }).collect();
    if let Some(t) = tris.iter().map(|t| t.1 / 3).chain(hairs.iter().map(|h| h.1)).max().filter(|n| *n > c.limits.max_blas_primitive_count) { return Err(XenError::invalid(format!("one mesh has {t} triangles; this GPU takes at most {}. Split it or use the CPU renderer", c.limits.max_blas_primitive_count))); }
    let make = |sizes| c.device.create_blas(&CreateBlasDescriptor { label: Some("shape"), flags: fast, update_mode: AccelerationStructureUpdateMode::Build }, sizes);
    let (mut blas, mut fresh): (Vec<Blas>, Vec<bool>) = ts.iter().zip(shapes).map(|(t, g)| c.shape(g, || make(BlasGeometrySizeDescriptors::Triangles { descriptors: vec![t.clone()] }))).unzip(); fresh.resize(ts.len() + hs.len(), true); blas.extend(hs.iter().map(|h| make(BlasGeometrySizeDescriptors::AABBs { descriptors: vec![h.clone()] })));
    let mut tlas = [insts.len().max(1), insts.iter().filter(|i| i.flags & 2 != 0).count().max(1)].map(|n| c.device.create_tlas(&CreateTlasDescriptor { label: Some("scene"), flags: fast, update_mode: AccelerationStructureUpdateMode::Build, max_instances: n as u32 })); let mut n = 0;
    for (k, (i, (hair, b))) in insts.iter().zip(of).enumerate() {
        let b = &blas[if *hair { ts.len() + b } else { *b }]; let m: [f32; 12] = if i.flags & MOVES != 0 { [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0] } else { bytemuck::cast(i.world) }; let put = |mask: u32| Some(TlasInstance::new(b, m, k as u32, mask as u8, 0, AccelerationStructureInstanceFlags::empty()));
        // An `alone` bake sees the marked objects and its own only.
        tlas[0][k] = put(if alone.is_some_and(|own| i.visible & MARK == 0 && own != k as u32) { 0 } else { i.visible & (see::ALL | LOCAL | MARK) }); if i.flags & 2 != 0 { tlas[1][n] = put(i.visible >> see::CATCHER_SHIFT & see::ALL); n += 1; }
    }
    let entries: Vec<BlasBuildEntry> = blas.iter().enumerate().filter(|x| fresh[x.0]).map(|(k, b)| BlasBuildEntry { blas: b, geometry: if k < ts.len() { BlasGeometries::TriangleGeometries(vec![BlasTriangleGeometry { size: &ts[k], vertex_buffer: words, first_vertex: tris[k].0, vertex_stride: 12, index_buffer: None, first_index: None, transform_buffer: None, transform_buffer_offset: None }]) } else { let h = k - ts.len(); BlasGeometries::AabbGeometries(vec![BlasAabbGeometry { size: &hs[h], stride: 24, aabb_buffer: &boxes, primitive_offset: hairs[h].0 * 24 }]) } }).collect();
    let mut e = c.device.create_command_encoder(&Default::default()); e.build_acceleration_structures(entries.iter(), tlas.iter()); c.queue.submit([e.finish()]); c.check()?; let [a, b] = tlas; Ok((a, b, blas))
}

/// Pictures as a bindable array; the kernels filter them themselves, exactly as `xen_shade::Texture::sample` does.
fn pictures(c: &Ctx, all: &[&xen_shade::Texture]) -> Result<(wgpu::BindGroupLayout, wgpu::BindGroup)> {
    use wgpu::*; let max = c.limits.max_texture_dimension_2d; let mut views = vec![];
    for t in all {
        if t.width > max || t.height > max { return Err(XenError::invalid(format!("a picture is {} x {}; this GPU takes at most {max} pixels a side. Scale it down or use the CPU renderer", t.width, t.height))); }
        let (format, per, data): (_, _, &[u8]) = match &t.pixels { TexturePixels::U8(d) => (TextureFormat::Rgba8Unorm, 4, d.as_slice()), TexturePixels::F32(d) => (TextureFormat::Rgba32Float, 16, bytemuck::cast_slice(d.as_slice())) }; let size = Extent3d { width: t.width, height: t.height, depth_or_array_layers: 1 };
        let x = c.device.create_texture(&TextureDescriptor { label: Some("picture"), size, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format, usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
        c.queue.write_texture(x.as_image_copy(), data, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(t.width * per), rows_per_image: None }, size); c.queue.submit([]); views.push(x.create_view(&Default::default()));
    }
    if views.is_empty() { let size = Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }; views.push(c.device.create_texture(&TextureDescriptor { label: Some("no picture"), size, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format: TextureFormat::Rgba8Unorm, usage: TextureUsages::TEXTURE_BINDING, view_formats: &[], texture_binding_view_dimension: None }).create_view(&Default::default())); }
    let layout = c.device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some("pictures"), entries: &[BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::COMPUTE, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: false }, view_dimension: TextureViewDimension::D2, multisampled: false }, count: std::num::NonZeroU32::new(MAX_TEXTURES as u32) }] });
    let group = c.device.create_bind_group(&BindGroupDescriptor { label: Some("pictures"), layout: &layout, entries: &[BindGroupEntry { binding: 0, resource: BindingResource::TextureViewArray(&views.iter().collect::<Vec<_>>()) }] }); Ok((layout, group))
}
