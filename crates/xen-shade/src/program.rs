//! The compiled form of a node tree and its interpreter.
use crate::{generated, ir::{Ask, Code}, rt, types::*};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use xen_core::{Id, Mat4, Object, Vec2, Vec3};

/// Facts a renderer can rely on without running the program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Info {
    /// Which `has::*` bits the program can ever set.
    pub may: u32,
    /// Most lobes it can produce.
    pub max_closures: u32,
    pub uses_ao: bool, pub uses_bevel: bool, pub uses_bump: bool,
    /// The emission is this constant everywhere (no textures, no view dependence).
    pub constant_emission: Option<[f32; 3]>,
    /// The outcome depends on the ray's kind, depth or length, so results cannot be cached per point.
    pub uses_light_path: bool,
    pub bump_correction: bool,
    /// Bit k: the program can make closures of kind k (`kind::*`).
    pub kinds: u64,
    /// A surface whose material also has a volume (`compile_volume`); `hollow`: it has nothing but the volume, so rays go through as if
    /// nothing were there.
    pub volume: bool, pub hollow: bool,
    /// The outcome depends on where the point is, apart from attributes.
    pub uses_position: bool,
}

/// A typed straight-line program over f32, vec3 and vec4. The same input always gives the same program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    pub textures: Vec<TextureRef>,
    pub attributes: Vec<AttributeRef>,
    /// Objects named by Texture Coordinate nodes.
    pub objects: Vec<Id<Object>>,
    pub info: Info,
    /// Parts of the tree that were ignored, for the caller to show once (e.g. "Volume output is not rendered").
    pub warnings: Vec<String>,
    /// The code, its register numbers and constants.
    pub block: crate::ir::Block,
    /// Colour ramps, curves and skies the code looks up.
    pub data: Vec<f32>,
}

/// Points run at a time.
const LANES: usize = 32;
/// Runs the program at one point. `out` is overwritten; it can be reused between calls without clearing.
pub fn eval(p: &Program, hit: &Hit, host: &dyn Host, out: &mut Closures) { ONE.with_borrow_mut(|r| run(p, std::slice::from_ref(hit), host, std::slice::from_mut(out), r)); }
/// Runs it at many points (any number; 32 at a time inside), several times faster a point than `eval`. Bakes and wavefront renderers
/// should use this. `out` must be as long as `hits`. The host is asked about each hit in turn, so results equal `eval`'s exactly.
pub fn eval_batch(p: &Program, hits: &[Hit], host: &dyn Host, out: &mut [Closures]) {
    let n = hits.len().min(out.len()); let (hits, out) = (&hits[..n], &mut out[..n]);
    if n < 3 { ONE.with_borrow_mut(|r| for (h, o) in hits.chunks(1).zip(out.chunks_mut(1)) { run(p, h, host, o, r); }); return; }
    MANY.with_borrow_mut(|r| for (h, o) in hits.chunks(LANES).zip(out.chunks_mut(LANES)) { run(p, h, host, o, r); });
}
thread_local! { static ONE: RefCell<Vec<[f32; 1]>> = const { RefCell::new(vec![]) }; static MANY: RefCell<Vec<[f32; LANES]>> = const { RefCell::new(vec![]) }; }

fn run<const L: usize>(p: &Program, hits: &[Hit], host: &dyn Host, out: &mut [Closures], regs: &mut Vec<[f32; L]>) {
    let (b, n) = (&p.block, hits.len()); for (h, o) in hits.iter().zip(out.iter_mut()) { o.clear(); o.normal = h.normal; }
    if regs.len() < b.registers as usize { regs.resize(b.registers as usize, [0.0; L]); } for (r, c) in regs.iter_mut().zip(&b.consts) { *r = [*c; L]; }
    // The material's own setting travels with the hit.
    let mut own; let wants = p.info.bump_correction; let set = |h: &Hit| (h.flags & flag::BUMP_CORRECTION != 0) == wants;
    let hits: &[Hit] = if hits.iter().all(set) { hits } else { own = [Hit::default(); L]; for (a, h) in own.iter_mut().zip(hits) { *a = *h; a.flags = h.flags & !flag::BUMP_CORRECTION | if wants { flag::BUMP_CORRECTION } else { 0 }; } &own[..n] };
    for op in &b.ops {
        let a = &b.args[op.at as usize..];
        match op.code { Code::Fn(f) => if !fast::<L>(f, a, op.to, regs, n, &p.data, hits, out) { generated::run::<L>(f, a, op.to, regs, n, &p.data, hits, out) }, Code::Ask(q) => ask::<L>(q, a, op.to as usize, regs, host, hits, out) }
    }
}
/// The eight-at-a-time versions, for whole batches on processors that have them.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn fast<const L: usize>(f: generated::Fn, a: &[u32], to: u32, regs: &mut [[f32; L]], n: usize, ctx: &[f32], hits: &[Hit], out: &mut [Closures]) -> bool {
    #[cfg(target_arch = "x86_64")]
    if L == LANES && n > 2 && let Ok(r) = bytemuck::try_cast_slice_mut::<f32, [f32; LANES]>(regs.as_flattened_mut()) { return crate::simd::run(f, a, to, r, n, ctx, hits, out); }
    let _ = (f, a, to, regs, n, ctx, hits, out); false
}
#[inline(always)]
fn fill<const L: usize, const K: usize>(r: &mut [[f32; L]], to: usize, hits: &[Hit], f: impl Fn(usize, &Hit) -> [f32; K]) { let r = &mut r[to..to + K]; for (l, h) in hits.iter().enumerate() { let v = f(l, h); for k in 0..K { r[k][l] = v[k]; } } }
fn rows(m: Mat4, r: [usize; 3]) -> [f32; 12] { let t = m.transpose(); let v = r.map(|i| t.col(i)); std::array::from_fn(|i| v[i / 4][i % 4]) }
fn ask<const L: usize>(q: Ask, a: &[u32], to: usize, r: &mut [[f32; L]], host: &dyn Host, hits: &[Hit], out: &mut [Closures]) {
    let imm = |i: usize| f32::from_bits(a[i]);
    match q {
        Ask::Position => { let (x, y) = (imm(0), imm(1)); if x == 0.0 && y == 0.0 { fill(r, to, hits, |_, h| h.position.to_array()) } else { fill(r, to, hits, |_, h| (h.position + h.dpdx * x + h.dpdy * y).to_array()) } }
        Ask::Normal => fill(r, to, hits, |_, h| h.normal.to_array()), Ask::Ng => fill(r, to, hits, |_, h| h.ng.to_array()), Ask::Incoming => fill(r, to, hits, |_, h| h.incoming.to_array()),
        Ask::Dpdu => fill(r, to, hits, |_, h| h.dpdu.to_array()), Ask::Dpdv => fill(r, to, hits, |_, h| h.dpdv.to_array()), Ask::Dpdx => fill(r, to, hits, |_, h| h.dpdx.to_array()), Ask::Dpdy => fill(r, to, hits, |_, h| h.dpdy.to_array()),
        Ask::RayLength => fill(r, to, hits, |_, h| [h.ray_length]), Ask::Flags => fill(r, to, hits, |_, h| [h.flags as f32]), Ask::RayDepth => fill(r, to, hits, |_, h| [h.ray_depth as f32]), Ask::DiffuseDepth => fill(r, to, hits, |_, h| [h.diffuse_depth as f32]),
        Ask::GlossyDepth => fill(r, to, hits, |_, h| [h.glossy_depth as f32]), Ask::TransparentDepth => fill(r, to, hits, |_, h| [h.transparent_depth as f32]), Ask::TransmissionDepth => fill(r, to, hits, |_, h| [h.transmission_depth as f32]),
        Ask::Uv => { let (x, y) = (imm(0), imm(1)); fill(r, to, hits, |_, h| if x == 0.0 && y == 0.0 { [h.u, h.v] } else { let s = side(h); shifted(h, h.dpdx * (x * s) + h.dpdy * (y * s)) }) }
        Ask::Attribute => { let o = Vec2::new(imm(1), imm(2)); fill(r, to, hits, |_, h| host.attribute(h, a[0], if o == Vec2::ZERO { o } else { o * side(h) }).to_array()) }
        Ask::Texture => { let uv = [r[a[1] as usize], r[a[1] as usize + 1]]; fill(r, to, hits, |l, _| host.texture(a[0], Vec2::new(uv[0][l], uv[1][l])).to_array()) }
        Ask::ToWorld => fill(r, to, hits, |_, h| rows(host.object(h).to_world, [0, 1, 2])), Ask::ToObject => fill(r, to, hits, |_, h| rows(host.object(h).to_object, [0, 1, 2])),
        Ask::ObjectProps => fill(r, to, hits, |_, h| { let o = host.object(h); [o.color.x, o.color.y, o.color.z, o.color.w, o.index, o.random] }),
        Ask::OtherToObject => { let m = rows(host.other_object(a[0]).to_object, [0, 1, 2]); fill(r, to, hits, |_, _| m) }
        Ask::ToCamera => { let m = rows(host.camera().to_camera, [0, 1, 2]); fill(r, to, hits, |_, _| m) } Ask::CameraToWorld => { let m = rows(host.camera().to_world, [0, 1, 2]); fill(r, to, hits, |_, _| m) } Ask::ToWindow => { let m = rows(host.camera().to_window, [0, 1, 3]); fill(r, to, hits, |_, _| m) }
        Ask::Ao => { let (v, d): ([[f32; L]; 3], _) = (rt::get(r, a[0]), r[a[1] as usize]); fill(r, to, hits, |l, h| [host.ao(h, Vec3::new(v[0][l], v[1][l], v[2][l]), d[l], a[2], a[3] != 0, a[4] != 0)]) }
        Ask::Bevel => { let d = r[a[0] as usize]; fill(r, to, hits, |l, h| host.bevel(h, d[l], a[1]).to_array()) }
        Ask::Wireframe => { let d = r[a[0] as usize]; let o = Vec2::new(imm(2), imm(3)); fill(r, to, hits, |l, h| [host.wireframe(h, d[l], a[1] != 0, o) as u32 as f32]) }
        Ask::Raycast => { let (p, d): ([[f32; L]; 3], [[f32; L]; 3]) = (rt::get(r, a[0]), rt::get(r, a[1])); let far = r[a[2] as usize]; let v = |v: &[[f32; L]; 3], l: usize| Vec3::new(v[0][l], v[1][l], v[2][l]); let bump = imm(4) != 0.0 || imm(5) != 0.0;
            fill(r, to, hits, |l, h| match host.raycast(h, v(&p, l), v(&d, l), far[l], a[3] != 0, bump) { Some((t, own, n)) => [1.0, own as u32 as f32, t, n.x, n.y, n.z], None => [0.0, 0.0, far[l], 0.0, 0.0, 0.0] }) }
        Ask::SetNormal => { let v: [[f32; L]; 3] = rt::get(r, a[0]); for (l, o) in out.iter_mut().enumerate() { o.normal = Vec3::new(v[0][l], v[1][l], v[2][l]); } }
    }
}
/// Barycentrics after moving the point by `d` within the triangle's plane.
/// Cycles turns the triangle's edges round on back faces but not the pixel's footprint, so attributes under bump move the other way there.
fn side(h: &Hit) -> f32 { if h.flags & flag::BACKFACING != 0 { -1.0 } else { 1.0 } }
fn shifted(h: &Hit, d: Vec3) -> [f32; 2] { let r = generated::xen_shift_uv(h.dpdu, h.dpdv, d); [h.u + r.x, h.v + r.y] }
