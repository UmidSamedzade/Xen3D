//! Modifiers that play something back: Build, Mesh Cache. Orders, rounding and time rules were measured from Blender 5.2.1.
use crate::{ModCtx, util::*};
use xen_core::*;

/// The order Blender's random build takes: the drand48 generator (POSIX), swapping each place, last first, with any other.
fn shuffled(n: usize, seed: i32) -> Vec<u32> {
    let mut x = ((seed.max(1) as u64) << 16) | 0x330e; let mut v: Vec<u32> = (0..n as u32).collect(); for i in (0..n).rev() { x = x.wrapping_mul(0x5DEECE66D).wrapping_add(0xB) & ((1 << 48) - 1); v.swap(i, (x >> 17) as usize % n); } v
}
/// The first part of the faces, or of the edges while no face is there yet, or of the vertices of a mesh without edges.
pub fn build(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let t = ((ctx.frame() - p.f32("frame_start")) / p.f32("frame_duration").max(1e-6)).clamp(0.0, 1.0); let t = if p.bool("use_reverse") { 1.0 - t } else { t }; let part = |n: usize| (n as f32 * t) as usize; let random = p.bool("use_random_order"); let order = |n: usize| if random { shuffled(n, p.i32("seed")) } else { (0..n as u32).collect() };
    let (nf, ne) = (part(m.faces_len()), part(m.edges_len())); let (mut to, mut verts) = (vec![NONE; m.verts_len()], vec![]); let mut take = |v: u32| { if to[v as usize] == NONE { to[v as usize] = verts.len() as u32; verts.push(v); } }; let (mut faces, mut edges): (Vec<u32>, Vec<u32>) = (vec![], vec![]);
    if nf > 0 { faces = order(m.faces_len())[..nf].to_vec(); for f in &faces { m.face_verts(*f as usize).iter().for_each(|v| take(*v)); } edges = (0..m.edges_len() as u32).filter(|e| m.edges[*e as usize].iter().all(|v| to[*v as usize] != NONE)).collect(); }
    else if ne > 0 { edges = order(m.edges_len())[..ne].to_vec(); for e in &edges { m.edges[*e as usize].iter().for_each(|v| take(*v)); } }
    else { for v in &order(m.verts_len())[..part(m.verts_len())] { take(*v); } }
    let mut offsets = vec![0]; let (mut corners, mut corner_vert, mut corner_edge) = (vec![], vec![], vec![]); let mut back = vec![NONE; m.edges_len()]; for (i, e) in edges.iter().enumerate() { back[*e as usize] = i as u32; }
    for f in &faces { for c in m.face(*f as usize) { corners.push(c as u32); corner_vert.push(to[m.corner_vert[c] as usize]); corner_edge.push(back[m.corner_edge[c] as usize]); } offsets.push(corners.len() as u32); }
    Ok(assemble(m, Parts { positions: verts.iter().map(|v| m.positions[*v as usize]).collect(), verts: Src::One(verts), edges: edges.iter().map(|e| m.edges[*e as usize].map(|v| to[v as usize])).collect(), edge_src: edges, offsets, corner_vert, corners: Src::One(corners), faces, corner_edge: Some(corner_edge) }))
}

struct Header { frames: usize, times: Vec<f32>, start: f32, rate: f32, data: u64, big: bool }
fn header(f: &mut std::fs::File, pc2: bool, verts: usize, name: &str) -> Result<Header> {
    use std::io::Read; let bad = |s: &str| XenError::invalid(format!("MESH_CACHE: {name}: {s}")); let mut read = |n: usize| { let mut b = vec![0u8; n]; f.read_exact(&mut b).map_err(|_| bad("the file ends too early")).map(|_| b) };
    let count = |n: i32, points: i32| if n < 1 { Err(bad("no frames")) } else if points as usize != verts { Err(bad(&format!("the vertex count differs: {points} in the file, {verts} in the mesh"))) } else { Ok(n as usize) };
    if pc2 { let b = read(32)?; if &b[..12] != b"POINTCACHE2\0" { return Err(bad("not a PC2 file")); } let i = |k: usize| i32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]); let frames = count(i(28), i(16))?; Ok(Header { frames, times: vec![], start: f32::from_bits(i(20) as u32), rate: f32::from_bits(i(24) as u32), data: 32, big: false }) }
    else { let b = read(8)?; let i = |k: usize| i32::from_be_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]); let frames = count(i(0), i(4))?; let t = read(frames.min(1 << 24) * 4)?; Ok(Header { frames, times: t.chunks_exact(4).map(|c| f32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect(), start: 0.0, rate: 1.0, data: 8 + 4 * frames as u64, big: true }) }
}
fn axes(p: &PropBag) -> Mat3 {
    let a = |k: &str| { let s = p.str(k); let v = match s.as_bytes().last() { Some(b'X') => Vec3::X, Some(b'Y') => Vec3::Y, _ => Vec3::Z }; if s.starts_with("NEG") { -v } else { v } }; let (f, u) = (a("forward_axis"), a("up_axis")); let m = if f.dot(u) != 0.0 { Mat3::IDENTITY } else { Mat3::from_cols(f.cross(u), f, u) };
    Mat3::from_diagonal(Vec3::from_array(flags3(p, "flip_axis").map(|b| if b { -1.0 } else { 1.0 }))) * m
}
pub fn cache(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    use std::io::{Read, Seek}; if p.str("filepath").is_empty() || m.positions.is_empty() { return Ok(m.clone()); } let doc = ctx.document(); let path = doc.map_or_else(|| p.str("filepath").into(), |d| d.abspath(p.str("filepath"))); let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let io = |e: std::io::Error| XenError::invalid(format!("MESH_CACHE: {name}: {e}")); let mut f = std::fs::File::open(&path).map_err(io)?; let h = header(&mut f, p.str("cache_format") == "PC2", m.verts_len(), &name)?; let fps = doc.map_or(24.0, |d| { let r = d.scene.get("RenderSettings"); r.i32("fps").max(1) as f32 / r.f32("fps_base").max(1e-6) }); let last = (h.frames - 1) as f32;
    let mode = p.str("time_mode"); let t = if p.str("play_mode") == "CUSTOM" { p.f32(match mode { "TIME" => "eval_time", "FACTOR" => "eval_factor", _ => "eval_frame" }) } else { p.f32("frame_scale") * ctx.frame() / if mode == "FRAME" { 1.0 } else { fps } - p.f32("frame_start") };
    let at = match mode {
        "FACTOR" => t.clamp(0.0, 1.0) * h.frames as f32,
        "TIME" if h.times.is_empty() => (t / fps - h.start) / if h.rate == 0.0 { 1.0 } else { h.rate },
        "TIME" => { let k = h.times.partition_point(|x| *x <= t); if k == 0 { 0.0 } else if k == h.frames { last } else { let (a, b) = (h.times[k - 1], h.times[k]); (k - 1) as f32 + (t - a) / (b - a).max(1e-9) } }
        _ => t,
    }; let at = if at.is_finite() { at.clamp(0.0, last) } else { 0.0 };
    let mut read = |k: usize| -> Result<Vec<Vec3>> { let mut b = vec![0u8; m.verts_len() * 12]; f.seek(std::io::SeekFrom::Start(h.data + k as u64 * b.len() as u64)).and_then(|_| f.read_exact(&mut b)).map_err(io)?; let n = |c: &[u8]| { let c = [c[0], c[1], c[2], c[3]]; if h.big { f32::from_be_bytes(c) } else { f32::from_le_bytes(c) } }; Ok(b.chunks_exact(12).map(|c| Vec3::new(n(c), n(&c[4..]), n(&c[8..]))).collect()) };
    let mut q = if p.str("interpolation") == "NONE" || at.fract() == 0.0 { read(at.round() as usize)? } else { let (a, b, t) = (read(at as usize)?, read(at as usize + 1)?, at.fract()); a.iter().zip(&b).map(|(a, b)| a.lerp(*b, t)).collect() };
    let turn = axes(p); if p.str("deform_mode") == "INTEGRATE" { let same = ctx.original_positions().is_none_or(|o| o.iter().zip(&m.positions).all(|(a, b)| a.distance_squared(*b) < 1e-12)); if !same { return Err(XenError::unsupported("MESH_CACHE: deform_mode INTEGRATE on a mesh that is deformed before it")); } }
    let (w, k) = (group_of(m, p), p.f32("factor")); for (i, (q, o)) in q.iter_mut().zip(&m.positions).enumerate() { *q = o.lerp(turn * *q, k * w.as_ref().map_or(1.0, |w| w[i])); } Ok(Mesh { positions: q, ..m.clone() })
}
