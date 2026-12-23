//! `xen_render::bake` with its rays and shaders on the GPU. Coverage, cages, normal spaces and margins are xen-render's own code.
use super::{Engine, Points, Programs, Setup, film};
use crate::ctx::{Ctx, ctx};
use glam::Vec3;
use rayon::prelude::*;
use xen_core::{Domain, EvalScene, Id, Object, Result};
use xen_render::bake::{BakeJob, BakeKind, BakeOptions, BakeStats, BakeSums, BakeTarget, bake_with};

/// Like `xen_render::bake::bake`, on the GPU.
pub fn bake(scene: &EvalScene, active: Id<Object>, selected: &[Id<Object>], target: &mut BakeTarget, opt: &BakeOptions) -> Result<BakeStats> { let c = ctx()?; let r = bake_with(scene, active, selected, target, opt, &|_| {}, &|j| { let t = std::time::Instant::now(); let r = trace(&c, j); film::note("rays", t); r }); if let Ok(s) = &r { film::say(|| format!("bake: preparing {:.1?}, rays and margins {:.1?}", s.prepare, s.trace)); } r }

fn trace(c: &Ctx, j: &BakeJob) -> Result<BakeSums> {
    if j.texels.is_empty() { return Ok((vec![], vec![])); } let color = match j.bake.kind { BakeKind::Position => 0, BakeKind::Uv => 1, BakeKind::Normal => 2, BakeKind::Emit => 3, BakeKind::Roughness => 4, BakeKind::Ao => 5, BakeKind::Diffuse => 6, BakeKind::Glossy => 7, BakeKind::Transmission => 8, BakeKind::Environment => 10, BakeKind::Combined | BakeKind::Shadow => 9 };
    let begin = std::time::Instant::now(); let mut p = film::programs(j.scene)?; film::note("programs", begin); let at = p.data.len() as u32; let t = table(j, at); p.data.extend(t.into_iter().map(f32::from_bits)); film::note("table", begin); let o = j.only; let only = 64 | o.emit as u32 | (o.direct as u32) << 1 | (o.indirect as u32) << 2 | (o.diffuse as u32) << 3 | (o.glossy as u32) << 4 | (o.transmission as u32) << 5;
    c.job(|| {
        let main = run(c, j, &p, at, if j.lit { (only, None) } else { (0, Some(color)) }, false)?; if !j.bake.divides(j.lit) { return Ok((main, vec![])); }
        // For Shadow the same paths again, meeting only the baked objects.
        let extra = if j.bake.kind == BakeKind::Shadow { run(c, j, &p, at, (only, None), true)? } else { run(c, j, &p, at, (0, Some(color)), false)? }; Ok((main, extra.into_iter().map(|x| x.0).collect()))
    })
}
/// All samples of all texels: sums and how many samples met a surface.
fn run(c: &Ctx, j: &BakeJob, p: &Programs, table: u32, (only, value): (u32, Option<u32>), alone: bool) -> Result<Vec<(Vec3, u32)>> {
    const ROUND: u32 = 16; let n = j.texels.len() as u32; let points = Points { table, own: j.own.unwrap_or(0) as u32, marked: j.from.to_vec(), value, alone }; let begin = std::time::Instant::now(); let bits = |b: &wgpu::Buffer, e: &Engine| e.fetch::<u32>(b, n as usize);
    let mut e = Engine::new(c, j.scene, j.options, p, Setup { area: n as u64, want: n as u64 * j.samples.min(ROUND) as u64, record: false, only, bake: Some(&points) })?; c.queue.write_buffer(&e.pixels, 0, bytemuck::cast_slice(&(0..n).collect::<Vec<u32>>()));
    let mut at = 0; while at < j.samples { let k = (j.samples - at).min(ROUND).min(e.slots); e.sample(n, e.slots / k, at, k)?; at += k; } e.tell(); film::note("samples", begin);
    let core: Vec<film::Core> = e.fetch(&e.film[0], n as usize)?; let met = bits(&e.film[4], &e)?; Ok(core.iter().zip(met).map(|(c, n)| (c.rgb, n)).collect())
}
/// What the `bake` kernel reads, see there. `at`: its place in the constants.
fn table(j: &BakeJob, at: u32) -> Vec<u32> {
    let (l, o) = (j.low, j.bake);
    // The rule of xen-render's `Low::new`.
    let m = &l.i.mesh; let sharp = |n: &str, d: Domain| m.bools(n, d).map_or((false, false), |s| (s.contains(&true), !s.contains(&false))); let (edge, face) = (sharp("sharp_edge", Domain::Edge), sharp("sharp_face", Domain::Face));
    let split = !o.use_cage && (edge.0 || face.0 || m.attributes.contains_key("custom_normal")) && !edge.1 && !face.1;
    let mut t: Vec<u32> = vec![]; let f = |v: &[f32], t: &mut Vec<u32>| t.extend(v.iter().map(|x| x.to_bits())); let head = 29;
    t.extend([j.size[0], j.size[1], o.seed, o.selected_to_active as u32 | (l.cage.is_some() as u32) << 1 | (j.jitter as u32) << 2 | (split as u32) << 3]); f(&[o.cage_extrusion, if o.max_ray_distance > 0.0 { o.max_ray_distance } else { f32::INFINITY }], &mut t); t.extend([at + head, at + head + 5 * j.texels.len() as u32]);
    for c in [l.m.x_axis, l.m.y_axis, l.m.z_axis, l.m.w_axis] { f(&c.truncate().to_array(), &mut t); } f(&l.normals.to_cols_array(), &mut t); debug_assert_eq!(t.len(), head as usize);
    // Only triangles that have texels are written.
    let mut index = vec![u32::MAX; l.geom.tris.len()]; let mut used = vec![]; for x in j.texels { let i = &mut index[x.tri as usize]; if *i == u32::MAX { *i = used.len() as u32; used.push(x.tri as usize); } }
    // Own surfaces are looked up by triangle, so there the numbers must stay.
    if !o.selected_to_active { used = (0..l.geom.tris.len()).collect(); } let from = t.len(); t.resize(from + 5 * j.texels.len(), 0); t[from..].par_chunks_mut(5).with_min_len(4096).zip(j.texels).for_each(|(t, x)| t.copy_from_slice(&[x.at, if o.selected_to_active { index[x.tri as usize] } else { x.tri }, x.u.to_bits(), x.v.to_bits(), l.spacing(x).to_bits()]));
    for i in used {
        for p in l.geom.tris[i] { f(&p.to_array(), &mut t); } let q = l.uv[i]; for p in [q[0], q[1] - q[0], q[2] - q[0]] { f(&p.to_array(), &mut t); }
        if let Some((g, m)) = &l.cage { for p in g.tris[i] { f(&m.transform_point3(p).to_array(), &mut t); } continue; }
        // Rays leave along the smooth normals, or straight up from flat faces. Where only some edges are sharp they follow the normals of the corners.
        if split && let [Some(a), Some(b), Some(c)] = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].map(|(u, v)| l.geom.smooth_normal(i, u, v)) { for n in [a, b, c] { f(&n.to_array(), &mut t); } continue; }
        let smooth = !l.vertex_normals.is_empty() && (o.use_cage || l.geom.smooth_normal(i, 0.3, 0.3).is_some()); for c in l.geom.corners[i] { let n = if smooth { l.vertex_normals[l.i.mesh.corner_vert[c as usize] as usize] } else { l.geom.flat(i) }; f(&n.to_array(), &mut t); }
    } t
}
