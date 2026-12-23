//! Between surfaces and grids: Mesh to Volume, Volume to Mesh, Volume Displace. Grid placement, bands and reach were measured from Blender 5.2.1.
use crate::{ModCtx, texture::Texture};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::*;

const B: usize = 8;
/// A fog of `density` inside a closed mesh, fading over `band` from the surface inwards. Voxel centres lie on multiples of `voxel`.
pub fn fog(m: &Mesh, voxel: f32, density: f32, band: f32) -> Result<VolumeGrid> {
    if !(voxel > 0.0 && voxel.is_finite()) { return Err(XenError::invalid("a volume needs a voxel size above 0")); } let v = voxel as f64; let band = band.max(voxel) as f64;
    let mut g = VolumeGrid { name: "density".into(), matrix: Mat4::from_scale(Vec3::splat(voxel)), ..Default::default() }; let Some((lo, hi)) = m.bounds() else { return Ok(g) }; if m.faces_len() == 0 { return Ok(g); }
    let (lo, hi) = ((lo.as_dvec3() / v - 1e-5).ceil().as_i64vec3(), (hi.as_dvec3() / v + 1e-5).floor().as_i64vec3()); let d = hi - lo + 1; if d.min_element() <= 0 { return Ok(g); } let n = d.to_array().map(|x| x as usize);
    if n.iter().map(|x| *x as f64).product::<f64>() > 1.5e9 { return Err(XenError::invalid(format!("a volume of {} x {} x {} voxels is too large; use a larger voxel size", n[0], n[1], n[2]))); }
    let field = xen_sdf::MeshField::new(m)?; let at = |x: usize, y: usize, z: usize| DVec3::new((lo.x + x as i64) as f64, (lo.y + y as i64) as f64, (lo.z + z as i64) as f64) * v; let nb = n.map(|x| x.div_ceil(B)); let mut values = vec![0f32; n[0] * n[1] * n[2]];
    values.par_chunks_mut(n[0] * n[1] * B).enumerate().for_each(|(bz, slab)| { let depth = slab.len() / (n[0] * n[1]); let parts: Vec<(usize, usize, Vec<f32>)> = (0..nb[0] * nb[1]).into_par_iter().filter_map(|i| {
        let (bx, by) = (i % nb[0], i / nb[0]); let (sx, sy) = ((n[0] - bx * B).min(B), (n[1] - by * B).min(B)); let (a, b) = (at(bx * B, by * B, bz * B), at(bx * B + sx - 1, by * B + sy - 1, bz * B + depth - 1)); let c = (a + b) * 0.5; let r = (b - a).length() * 0.5;
        // Far from the surface a whole block is alike.
        let far = field.distance_within(c, (r + band) * 1.0001); if far >= r + band { return field.inside(c).then(|| (bx, by, vec![density; sx * sy * depth])); }
        let mut o = Vec::with_capacity(sx * sy * depth); for z in 0..depth { for y in 0..sy { let mut last: Option<(f64, bool)> = None; for x in 0..sx { let p = at(bx * B + x, by * B + y, bz * B + z); let d = field.distance_within(p, band); let inside = match last { Some((e, s)) if field.watertight() && e > v * 1.0001 => s, _ => field.inside(p) }; last = Some((d, inside)); o.push(if inside { (d / band).min(1.0) as f32 * density } else { 0.0 }); } } } Some((bx, by, o))
    }).collect(); for (bx, by, o) in parts { let sx = (n[0] - bx * B).min(B); for (k, row) in o.chunks(sx).enumerate() { let sy = (n[1] - by * B).min(B); let (y, z) = (k % sy, k / sy); let s = (z * n[1] + by * B + y) * n[0] + bx * B; slab[s..s + sx].copy_from_slice(row); } } });
    g.dims = n.map(|x| x as u32); g.matrix = Mat4::from_scale_rotation_translation(Vec3::splat(voxel), Quat::IDENTITY, at(0, 0, 0).as_vec3()); g.values = Arc::new(values); Ok(crop(g))
}
/// Without layers of nothing but background around it.
pub fn crop(g: VolumeGrid) -> VolumeGrid {
    let (n, c) = (g.dims.map(|d| d as usize), g.channels.max(1) as usize); if g.values.is_empty() || n.contains(&0) { return VolumeGrid { dims: [0; 3], values: Default::default(), ..g }; } let on = |x: usize, y: usize, z: usize| g.values[(x + n[0] * (y + n[1] * z)) * c..][..c].iter().any(|v| *v != g.background);
    let zs: Vec<Option<[usize; 6]>> = (0..n[2]).into_par_iter().map(|z| { let mut b: Option<[usize; 6]> = None; for y in 0..n[1] { for x in 0..n[0] { if on(x, y, z) { let q = b.get_or_insert([x, y, z, x, y, z]); q[0] = q[0].min(x); q[1] = q[1].min(y); q[3] = q[3].max(x); q[4] = q[4].max(y); } } } b }).collect();
    let Some(b) = zs.into_iter().flatten().reduce(|a, b| std::array::from_fn(|k| if k < 3 { a[k].min(b[k]) } else { a[k].max(b[k]) })) else { return VolumeGrid { dims: [0; 3], values: Default::default(), ..g } };
    let d = [b[3] - b[0] + 1, b[4] - b[1] + 1, b[5] - b[2] + 1]; if d == n { return g; } let mut v = Vec::with_capacity(d[0] * d[1] * d[2] * c); for z in b[2]..=b[5] { for y in b[1]..=b[4] { let s = (b[0] + n[0] * (y + n[1] * z)) * c; v.extend_from_slice(&g.values[s..s + d[0] * c]); } }
    VolumeGrid { dims: d.map(|x| x as u32), matrix: g.matrix * Mat4::from_translation(Vec3::new(b[0] as f32, b[1] as f32, b[2] as f32)), values: Arc::new(v), ..g }
}
/// Reads a grid between its voxels.
pub struct Reader<'a> { v: &'a [f32], n: [i32; 3], c: usize, out: f32 }
impl<'a> Reader<'a> {
    pub fn new(g: &'a VolumeGrid) -> Self { Self { v: &g.values, n: g.dims.map(|d| d as i32), c: g.channels.max(1) as usize, out: g.background } }
    #[inline] pub fn voxel(&self, i: [i32; 3], k: usize) -> f32 { if (0..3).any(|a| i[a] < 0 || i[a] >= self.n[a]) { return self.out; } self.v[(i[0] as usize + self.n[0] as usize * (i[1] as usize + self.n[1] as usize * i[2] as usize)) * self.c + k] }
    /// `p` in voxels.
    pub fn at(&self, p: Vec3, k: usize) -> f32 {
        let f = p.floor(); let t = p - f; let i = f.as_ivec3(); if (0..3).any(|a| i[a] < -1 || i[a] >= self.n[a]) { return self.out; } let s = |x, y, z| self.voxel([i.x + x, i.y + y, i.z + z], k); let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        l(l(l(s(0, 0, 0), s(1, 0, 0), t.x), l(s(0, 1, 0), s(1, 1, 0), t.x), t.y), l(l(s(0, 0, 1), s(1, 0, 1), t.x), l(s(0, 1, 1), s(1, 1, 1), t.x), t.y), t.z)
    }
}
/// The object MESH_TO_VOLUME turns into a grid named "density".
pub fn from_mesh(p: &PropBag, ctx: &dyn ModCtx) -> Result<Vec<VolumeGrid>> {
    let Some(id) = p.object("object") else { return Ok(vec![]) }; let (m, mat) = ctx.object_mesh(id)?; let mut m = (*m).clone(); m.transform(&mat); let Some((lo, hi)) = m.bounds() else { return Ok(vec![]) };
    let voxel = if p.str("resolution_mode") == "VOXEL_SIZE" { p.f32("voxel_size") } else { (hi - lo).length() / p.i32("voxel_amount").max(1) as f32 }; Ok(vec![fog(&m, voxel, p.f32("density"), p.f32("interior_band_width"))?])
}
/// The surface where a grid passes `threshold`, in place of the mesh.
pub fn to_mesh(m: &Mesh, p: &PropBag, ctx: &dyn ModCtx) -> Result<Mesh> {
    let mut none = Mesh { name: m.name.clone(), materials: m.materials.clone(), custom: m.custom.clone(), face_offsets: vec![0], ..Default::default() }; let Some(id) = p.object("object") else { return Ok(m.clone()) }; let v = ctx.object_volumes(id)?; let (_, mat) = ctx.object_mesh(id)?; let Some(g) = v.iter().find(|g| g.name == p.str("grid_name")) else { return Ok(none) };
    if g.values.is_empty() { return Ok(none); } if g.channels > 1 { return Err(XenError::unsupported(format!("VOLUME_TO_MESH on the vector grid '{}'", g.name))); }
    let edge = g.matrix.x_axis.truncate().length(); let size = match p.str("resolution_mode") { "VOXEL_SIZE" => p.f32("voxel_size"), "VOXEL_AMOUNT" => { let d = g.dims.map(|d| d.saturating_sub(1).max(1)); d[0].max(d[1]).max(d[2]) as f32 * edge / p.i32("voxel_amount").max(1) as f32 } _ => 0.0 };
    let r = surface(g, size, p.f32("threshold"), p.f32("adaptivity"))?; none.positions = r.positions; none.edges = r.edges; none.face_offsets = r.face_offsets; none.corner_vert = r.corner_vert; none.corner_edge = r.corner_edge; none.transform(&mat); if mat.determinant() < 0.0 { none.flip_faces(None); }
    if !p.bool("use_smooth_shade") && none.faces_len() > 0 { none.set_attr("sharp_face", Domain::Face, AttrData::Bool(vec![true; none.faces_len()]))?; } Ok(none)
}
/// As a mesh in the grid's object space, after sampling at `size` if that is above 0. Faces point out of the fog, or out of the solid of a level set.
pub fn surface(g: &VolumeGrid, size: f32, iso: f32, adaptivity: f32) -> Result<Mesh> {
    let read = Reader::new(g); let n = g.dims.map(|d| d as usize); let (values, dims, to) = if size > 0.0 {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY); for i in 0..8 { let c = g.matrix.transform_point3(Vec3::new(if i & 1 == 0 { -1.0 } else { n[0] as f32 }, if i & 2 == 0 { -1.0 } else { n[1] as f32 }, if i & 4 == 0 { -1.0 } else { n[2] as f32 })); lo = lo.min(c); hi = hi.max(c); }
        let (a, b) = ((lo / size).floor(), (hi / size).ceil()); let d = (b - a + 1.0).to_array().map(|x| x as usize); if d.iter().map(|x| *x as f64).product::<f64>() > 1.5e9 { return Err(XenError::invalid("VOLUME_TO_MESH: too many voxels; use a larger voxel size")); } let to = Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::IDENTITY, a * size); let into = g.matrix.inverse() * to;
        let mut v = vec![0f32; d[0] * d[1] * d[2]]; v.par_chunks_mut(d[0]).enumerate().for_each(|(r, row)| { let (y, z) = (r % d[1], r / d[1]); for (x, o) in row.iter_mut().enumerate() { *o = read.at(into.transform_point3(Vec3::new(x as f32, y as f32, z as f32)), 0); } }); (v, d, to)
    } else {
        // One layer of background around, where the surface may lie.
        let d = n.map(|x| x + 2); let mut v = vec![g.background; d[0] * d[1] * d[2]]; v.par_chunks_mut(d[0] * d[1]).enumerate().skip(1).take(n[2]).for_each(|(z, s)| for y in 0..n[1] { let f = n[0] * (y + n[1] * (z - 1)); s[(y + 1) * d[0] + 1..][..n[0]].copy_from_slice(&g.values[f..f + n[0]]); }); (v, d, g.matrix * Mat4::from_translation(Vec3::splat(-1.0)))
    };
    // Inside is what lies below in a level set, above in a fog: that is turned around.
    let fog = !g.level_set; let values = if fog { let mut v = values; v.par_iter_mut().for_each(|x| *x = -*x); v } else { values };
    let grid = xen_sdf::Grid::new(Vec3::ZERO, 1.0, dims, values)?; let mut m = xen_sdf::to_quads(&grid, if fog { -iso } else { iso }, adaptivity.clamp(0.0, 1.0))?; m.transform(&to); if to.determinant() < 0.0 { m.flip_faces(None); } Ok(m)
}
/// Moves what each voxel shows by a texture's colour.
pub fn displace(g: &VolumeGrid, p: &PropBag, ctx: &dyn ModCtx) -> Result<VolumeGrid> {
    let Some(DataRef::Block(t)) = p.get("texture").and_then(|v| v.as_ref()) else { return Ok(g.clone()) }; let doc = ctx.document().ok_or_else(|| XenError::invalid("a texture needs the document"))?; let tex = Texture::new(doc, t)?; let k = p.f32("strength"); let mid = Vec3::from_array(p.floats::<3>("texture_mid_level")); if g.values.is_empty() { return Ok(g.clone()); }
    let edge = g.matrix.x_axis.truncate().length().max(1e-9); let grow = (p.f32("texture_sample_radius") * k.abs() * 0.5 / edge - 1e-4).ceil().clamp(0.0, 200.0) as usize; let c = g.channels.max(1) as usize;
    let look = match p.str("texture_map_mode") { "GLOBAL" => ctx.own_matrix(), "OBJECT" => p.object("texture_map_object").map_or(Mat4::IDENTITY, |o| ctx.object_matrix(o).inverse() * ctx.own_matrix()), _ => Mat4::IDENTITY };
    let n = g.dims.map(|d| d as usize); let d = n.map(|x| x + 2 * grow); let mut on = vec![false; d[0] * d[1] * d[2]]; for z in 0..n[2] { for y in 0..n[1] { for x in 0..n[0] { let i = x + n[0] * (y + n[1] * z); if g.values[i * c..(i + 1) * c].iter().any(|v| *v != g.background) { on[x + grow + d[0] * (y + grow + d[1] * (z + grow))] = true; } } } }
    for _ in 0..grow { let old = on.clone(); let step = [1, d[0], d[0] * d[1]]; on.par_iter_mut().enumerate().for_each(|(i, o)| if !*o { let at = [i % d[0], i / d[0] % d[1], i / (d[0] * d[1])]; *o = (0..3).any(|a| at[a] > 0 && old[i - step[a]] || at[a] + 1 < d[a] && old[i + step[a]]); }); }
    let to = g.matrix * Mat4::from_translation(Vec3::splat(-(grow as f32))); let back = g.matrix.inverse(); let read = Reader::new(g); let mut v = vec![g.background; on.len() * c];
    v.par_chunks_mut(c).enumerate().with_min_len(256).for_each(|(i, o)| { if !on[i] { return; } let q = to.transform_point3(Vec3::new((i % d[0]) as f32, (i / d[0] % d[1]) as f32, (i / (d[0] * d[1])) as f32)); let s = tex.eval(look.transform_point3(q)); let col = if s.rgb { Vec3::from_slice(&s.color[..3]) } else { Vec3::splat(s.intensity) }; let r = back.transform_point3(q - (col - mid) * k); for (n, o) in o.iter_mut().enumerate() { *o = read.at(r, n); } });
    Ok(crop(VolumeGrid { dims: d.map(|x| x as u32), matrix: to, values: Arc::new(v), ..g.clone() }))
}
