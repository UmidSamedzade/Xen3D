//! Tangents for normal maps. The method and its corner cases are Morten S. Mikkelsen's MikkTSpace (zlib licence), so maps baked with them match
//! Blender, Unreal, Unity and glTF viewers.
use crate::{edit::NONE, poly};
use rayon::prelude::*;
use xen_core::*;

/// MikkTSpace tangents a corner: xyz the tangent, w the bitangent sign (Blender's `bitangent_sign`). Polygons over 4 corners go by their triangles.
pub fn mikktspace(m: &Mesh, uv: &str) -> Result<Vec<[f32; 4]>> {
    let Some(uv) = m.uv(uv) else { return Err(XenError::not_found(format!("UV map '{uv}' on mesh '{}'; it has: {}", m.name, m.uv_maps.join(", ")))) };
    if let Some(i) = uv.iter().position(|u| !u.is_finite()) { return Err(XenError::invalid(format!("the UV of corner {i} is not finite"))); } let normals = m.corner_normals(); tangents(m, uv, &normals)
}
#[derive(Clone, Copy)]
struct Tri { c: [u32; 3], /// Two triangles of one quad share this.
    face: u32, quad: bool, s: Vec3, keep: bool, any: bool, dead: bool }
/// The same from given corner normals.
pub fn tangents(m: &Mesh, uv: &[Vec2], normals: &[Vec3]) -> Result<Vec<[f32; 4]>> {
    let nc = m.corners_len(); if uv.len() != nc || normals.len() != nc { return Err(XenError::invalid("tangents need one UV and one normal a corner")); } let pos = |c: u32| m.positions[m.corner_vert[c as usize] as usize];
    // Corners with equal place, normal and UV are one vertex.
    let vc = crate::edit::vert_corners(m); let same = |a: u32, b: u32| normals[a as usize] == normals[b as usize] && uv[a as usize] == uv[b as usize];
    // Vertices at equal places weld too, as in the original.
    let twin = crate::ops::find_doubles(m, None, 0.0);
    let plain = twin.iter().enumerate().all(|(i, t)| i == *t as usize); let groups = if plain { None } else { Some(crate::edit::Csr::new(twin.len(), || m.corner_vert.iter().enumerate().map(|(c, &v)| (twin[v as usize], c as u32)))) }; let by = groups.as_ref().unwrap_or(&vc);
    let mut rep = vec![NONE; nc]; for v in 0..by.len() as u32 { let r = by.row(v); let mut firsts: SmallVec<[u32; 8]> = SmallVec::new(); for &c in r { let f = match firsts.iter().find(|&&f| same(f, c)) { Some(&f) => f, None => { firsts.push(c); c } }; rep[c as usize] = f; } }
    // Triangles; a quad splits along its shorter UV diagonal.
    let mut raw: Vec<([u32; 3], u32, bool)> = Vec::with_capacity(nc); let lt = if m.iter_faces().any(|f| f.len() > 4) { poly::loop_tris(m) } else { vec![] }; let mut k = 0;
    for f in 0..m.faces_len() { let r = m.face(f); let s = r.start as u32; let f = f as u32; match r.len() { 3 => raw.push(([s, s + 1, s + 2], f, false)), 4 => { let d = |a: u32, b: u32| (uv[(s + b) as usize] - uv[(s + a) as usize]).length_squared(); let (x, y) = (d(0, 2), d(1, 3)); let d02 = if x == y { (pos(s + 3) - pos(s + 1)).length_squared() >= (pos(s + 2) - pos(s)).length_squared() } else { x < y };
            if d02 { raw.push(([s, s + 1, s + 2], f, true)); raw.push(([s, s + 2, s + 3], f, true)); } else { raw.push(([s, s + 1, s + 3], f, true)); raw.push(([s + 1, s + 2, s + 3], f, true)); } }
        _ => { while k < lt.len() && lt[k].face < f { k += 1; } while k < lt.len() && lt[k].face == f { raw.push((lt[k].corners, f, false)); k += 1; } } } }
    let mut tris: Vec<Tri> = raw.into_par_iter().with_min_len(4096).map(|(c, face, quad)| {
        let [p, q, r] = c.map(pos); let [a, b, d] = c.map(|c| uv[c as usize]); let (t1, t2, d1, d2) = (b - a, d - a, q - p, r - p); let area = t1.x * t2.y - t1.y * t2.x; let s = d1 * t2.y - d2 * t1.y; let t = d2 * t1.x - d1 * t2.x; let keep = area > 0.0;
        let tiny = |x: f32| x.abs() <= f32::MIN_POSITIVE; let (ls, lt) = (s.length(), t.length()); let any = tiny(area) || tiny(ls / area.abs()) || tiny(lt / area.abs()); let sg = if keep { 1.0 } else { -1.0 }; Tri { c, face, quad, s: if tiny(area) || tiny(ls) { Vec3::ZERO } else { s * (sg / ls) }, keep, any, dead: p == q || q == r || r == p }
    }).collect();
    // Halves of a quad agree on the UV's handedness.
    for i in 1..tris.len() { let (a, b) = (tris[i - 1], tris[i]); if a.quad && b.quad && a.face == b.face && !a.dead && !b.dead && a.keep != b.keep { let ar = |t: &Tri| { let [a, b, d] = t.c.map(|c| uv[c as usize]); (b - a).perp_dot(d - a).abs() }; let k = if b.any || ar(&a) >= ar(&b) { a.keep } else { b.keep }; tris[i - 1].keep = k; tris[i].keep = k; } }
    // Neighbours over edges between the same welded corners, running opposite ways.
    let nt = tris.len(); let mut next: Vec<[u32; 3]> = vec![[NONE; 3]; nt];
    { let mut head = vec![NONE; nc]; let mut link = vec![NONE; nt * 3];
        for t in (0..nt).rev() { if tris[t].dead { continue; } for i in (0..3).rev() { let (a, b) = (rep[tris[t].c[i] as usize], rep[tris[t].c[(i + 1) % 3] as usize]); let k = a.min(b) as usize; link[t * 3 + i] = head[k]; head[k] = (t * 3 + i) as u32; } }
        for t in 0..nt { if tris[t].dead { continue; } for i in 0..3 { if next[t][i] != NONE { continue; } let (a, b) = (rep[tris[t].c[i] as usize], rep[tris[t].c[(i + 1) % 3] as usize]); let mut e = head[a.min(b) as usize];
            while e != NONE { let (u, j) = (e as usize / 3, e as usize % 3); if u != t && next[u][j] == NONE && rep[tris[u].c[j] as usize] == b && rep[tris[u].c[(j + 1) % 3] as usize] == a { next[t][i] = u as u32; next[u][j] = t as u32; break; } e = link[e as usize]; } } } }
    // Grow a group round each vertex while handedness holds.
    let mut group = vec![[NONE; 3]; nt]; let mut starts = vec![0u32]; let mut members: Vec<(u32, u8)> = Vec::with_capacity(nt * 3); let mut hand: Vec<bool> = vec![]; let mut stack: Vec<u32> = vec![];
    for t in 0..nt { if tris[t].dead || tris[t].any { continue; } for i in 0..3 { if group[t][i] != NONE { continue; } let g = hand.len() as u32; let v = rep[tris[t].c[i] as usize]; let keep = tris[t].keep; hand.push(keep); group[t][i] = g; members.push((t as u32, i as u8)); let (r, l) = (next[t][(i + 2) % 3], next[t][i]); stack.push(r); stack.push(l);
        while let Some(u) = stack.pop() { if u == NONE { continue; } let u = u as usize; let Some(j) = (0..3).find(|&j| rep[tris[u].c[j] as usize] == v) else { continue }; if group[u][j] != NONE { continue; } if tris[u].any && group[u] == [NONE; 3] { tris[u].keep = keep; } if tris[u].keep != keep { continue; } group[u][j] = g; members.push((u as u32, j as u8)); stack.push(next[u][(j + 2) % 3]); stack.push(next[u][j]); }
        starts.push(members.len() as u32); } }
    // Angle-weighted mean of the members' tangents, laid into the vertex's tangent plane.
    let flat = |n: Vec3, v: Vec3| (v - n * n.dot(v)).normalize_or_zero();
    let mean: Vec<Vec3> = (0..hand.len()).into_par_iter().with_min_len(2048).map(|g| { let mut s = Vec3::ZERO; for &(t, i) in &members[starts[g] as usize..starts[g + 1] as usize] { let t = &tris[t as usize]; if t.any { continue; } let i = i as usize; let c = t.c[i]; let n = normals[c as usize]; let (p, a, b) = (pos(c), pos(t.c[(i + 2) % 3]), pos(t.c[(i + 1) % 3])); s += flat(n, t.s) * flat(n, a - p).dot(flat(n, b - p)).clamp(-1.0, 1.0).acos(); } s.normalize_or_zero() }).collect();
    let mut out = vec![[1.0, 0.0, 0.0, -1.0]; nc]; let mut got = vec![0u8; nc];
    for (t, g) in tris.iter().zip(&group) { for i in 0..3 { if t.dead || g[i] == NONE { continue; } let c = t.c[i] as usize; let (v, w) = (mean[g[i] as usize], if hand[g[i] as usize] { 1.0 } else { -1.0 });
        if got[c] == 1 { let o = out[c]; let p = Vec3::new(o[0], o[1], o[2]); let s = if p == v { v } else { (p + v).normalize_or_zero() }; out[c] = [s.x, s.y, s.z, w]; } else if got[c] == 0 { out[c] = [v.x, v.y, v.z, w]; } got[c] += 1; } }
    // Corners of folded triangles borrow from the same vertex elsewhere, or from the quad corner in the same place.
    if tris.iter().any(|t| t.dead) { let mut have = vec![NONE; nc]; for c in 0..nc { if got[c] > 0 && have[rep[c] as usize] == NONE { have[rep[c] as usize] = c as u32; } } for t in tris.iter().filter(|t| t.dead) { for c in t.c { let c = c as usize; if got[c] == 0 { if have[rep[c] as usize] != NONE { out[c] = out[have[rep[c] as usize] as usize]; } else if let Some(o) = m.face(t.face as usize).find(|&o| got[o] > 0 && pos(o as u32) == pos(c as u32)) { out[c] = out[o]; } } } } }
    Ok(out)
}
