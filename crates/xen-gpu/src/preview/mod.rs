//! Raster preview: pictures for checking work, in milliseconds. `Preview` keeps a scene on the GPU for many pictures;
//! `render` and `render_views` are the one-call forms. Rows run bottom to top.
mod material;
mod marks;
mod screen;

pub use marks::{Layer, Marks, Seen, Shape};
pub use screen::{Screen, Ui, UiMesh, UiPicture, UiPoint};

pub use crate::camera::{Axis, Framing, View};
use crate::{camera::{self, Projection}, ctx::{Ctx, ctx}, text::{self, Canvas}, textures};
use bytemuck::{Pod, Zeroable};
use rayon::prelude::*;
use std::{collections::HashMap, sync::{Arc, Mutex}, sync::mpsc};
use wgpu::{BufferUsages as U, TextureFormat as Tf};
use xen_core::{Domain, EvalScene, Id, Mat3, Mat4, Material, Mesh, Object, Result, Vec2, Vec3, XenError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Grey, studio-lit from the viewer.
    #[default] Solid,
    /// Lit by a fixed look, see `PreviewOptions::matcap`.
    Matcap,
    /// Every edge over the solid shading.
    Wire,
    /// World-space shading normals as colours.
    Normals,
    /// Blue fronts, red backs.
    FaceOrientation,
    /// A checker laid on the active UV map; purple where there is none.
    Uv,
    /// Base colour or picture, metal, roughness and emission of each material, studio-lit.
    Material,
    /// The same colours without light.
    Albedo,
    /// One flat colour an object; `id_legend` names them.
    Id,
    /// One flat colour a material.
    MaterialId,
    /// White near, dark far.
    Depth,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Matcap { #[default] Clay, Metal, /// Stripes that show breaks in curvature.
    Zebra }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Background { /// The usual dark grey gradient.
    Studio, /// sRGB, 0..1.
    Color([f32; 3]), Transparent }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overlays {
    pub wire: bool, /// Cyan.
    pub sharp: bool, /// Red.
    pub seam: bool, /// Edges with one face: yellow. With three or more: magenta.
    pub open: bool,
    pub axes: bool, pub grid: bool,
    /// Scales along the edges of orthographic pictures.
    pub ruler: bool,
    /// The subject's bounding box with its dimensions.
    pub bounds: bool,
    /// Each object's name at its centre.
    pub names: bool,
}
#[derive(Clone, Debug)]
pub struct PreviewOptions {
    pub width: u32, pub height: u32, pub style: Style, pub matcap: Matcap, pub overlays: Overlays,
    /// What `render` looks from; `render_views` takes its own list.
    pub view: View, pub framing: Framing,
    /// Samples a side of each pixel, 1 to 4.
    pub supersample: u32,
    /// Strength of ridge, crease and contact shading, 0 to 1.
    pub cavity: f32,
    /// Dark lines where one object or surface ends in front of another.
    pub outline: bool,
    /// Opacity of each surface in see-through pictures; 0 turns that off.
    pub xray: f32,
    pub background: Background,
    /// Pixels.
    pub line_width: f32,
    /// Draw these objects only; empty: all.
    pub only: Vec<Id<Object>>,
    pub show_hidden: bool,
    /// For editors: drawn over the scene.
    pub marks: Option<Arc<Marks>>,
    /// Objects with an outline, and whether each is the active one.
    pub chosen: Vec<(Id<Object>, bool)>,
    /// A grid without end on the ground.
    pub floor: bool,
    /// Objects outside the picture are skipped, and bounds come from boxes: large scenes keep up with the hand.
    pub live: bool,
    /// What colours `Style::Solid`.
    pub tint: Tint,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tint { #[default] Grey, /// Its base colour.
    Material, /// One colour an object.
    Random }
impl Default for PreviewOptions {
    fn default() -> Self { Self { width: 1600, height: 1152, style: Style::Solid, matcap: Matcap::Clay, overlays: Overlays::default(), view: View::SceneCamera, framing: Framing::default(), supersample: 2, cavity: 0.6, outline: true, xray: 0.0, background: Background::Studio, line_width: 1.25, only: vec![], show_hidden: false, marks: None, chosen: vec![], floor: false, live: false, tint: Tint::Grey } }
}
pub type Picture = Vec<[u8; 4]>;

/// One picture from `opt.view`.
pub fn render(scene: &EvalScene, opt: &PreviewOptions) -> Result<Picture> { Ok(render_views(scene, std::slice::from_ref(&opt.view), opt)?.remove(0)) }
/// One picture a view, for one upload.
pub fn render_views(scene: &EvalScene, views: &[View], opt: &PreviewOptions) -> Result<Vec<Picture>> { Preview::new(scene)?.render(views, opt) }
/// The colours of `Style::Id`.
pub fn id_legend(scene: &EvalScene) -> Vec<(Id<Object>, String, [u8; 4])> {
    scene.instances.iter().enumerate().map(|(i, x)| (x.object, scene.doc.objects.get(x.object).map(|o| o.name.clone()).unwrap_or_default(), id_color(i as u32))).collect()
}

/// Hues a golden ratio apart, with changing value, so that neighbours differ.
fn id_color(i: u32) -> [u8; 4] {
    let h = (i as f32 * 0.618_034).fract() * 6.0; let s = 0.55 + 0.25 * (i % 2) as f32; let v = 0.95 - 0.2 * ((i / 2) % 3) as f32;
    let c = |k: f32| { let x = (((h + k) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0); ((1.0 - s + s * x) * v * 255.0).round() as u8 };
    [c(0.0), c(4.0), c(2.0), 255]
}

#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct Globals { view: Mat4, proj: Mat4, half: Vec2, shift: Vec2, size: Vec2, ss: f32, ortho: f32, near: f32, far: f32, ztop: f32, zbottom: f32, style: u32, flags: u32, cavity: f32, xray: f32, bg: [[f32; 4]; 2], pixel: f32, matcap: u32, floor: u32, tint: u32 }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct GpuObject { m: Mat4, n: [[f32; 4]; 3], color: [f32; 4], id: u32, slots: u32, slot_count: u32, mirrored: u32 }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct GpuMaterial { base: [f32; 4], id_color: [f32; 4], emission: [f32; 4], uv0: [f32; 4], uv1: [f32; 4], tex: i32, metallic: f32, roughness: f32, clip: u32 }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex { p: Vec3, n: [i16; 2], slot: u32 }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct Line { a: Vec3, b: Vec3, f: u32 }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct Segment { a: [f32; 4], b: [f32; 4], uv: Vec2 }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct Push { object: u32, mask: u32, color: u32, width: f32, bias: f32, mode: u32 }

const SHARP: u32 = 1; const SEAM: u32 = 2; const OPEN: u32 = 4; const MULTI: u32 = 8; const ANY: u32 = 16;
const NO_UV: Vec2 = Vec2::splat(1e30);

#[derive(Clone)]
struct GpuMesh { mesh: Arc<Mesh>, count: u32, verts: Option<wgpu::Buffer>, uv: Option<wgpu::Buffer>, uv_active: Option<wgpu::Buffer>, edges: Option<(wgpu::Buffer, u32)>, /// UV map a slot, for `uv`.
    maps: Vec<String>, bounds: Option<(Vec3, Vec3)> }
struct Item { index: usize, mesh: usize, object: u32, strands: Option<(wgpu::Buffer, u32, u32)>, /// Whose points `strands` holds.
    hair: Option<Arc<xen_core::Strands>>, id: Id<Object>, hidden: bool, name: String, /// A box in the world around it; None: always drawn.
    bounds: Option<(Vec3, Vec3)> }

/// A scene on the GPU.
pub struct Preview { c: Arc<Ctx>, scene: EvalScene, meshes: Vec<GpuMesh>, items: Vec<Item>, objects: wgpu::Buffer, slots: wgpu::Buffer, materials: wgpu::Buffer, tex: Vec<wgpu::TextureView>, pictures: Vec<Picked>, textures_ready: bool, white: wgpu::TextureView, sampler: wgpu::Sampler, targets: Option<Targets>, marks: Option<marks::Kept>, mask: Option<marks::Mask> }

type Picked = xen_core::Image;
/// The bounds that the framing and the overlays go by.
type Subject = Option<(Vec3, Vec3)>;
/// The same pixels in memory, read the same way.
fn same_picture(a: &Picked, b: &Picked) -> bool {
    use xen_core::Pixels::*; (a.width, a.height) == (b.width, b.height) && a.colorspace == b.colorspace && match (&a.pixels, &b.pixels) { (Some(U8(a)), Some(U8(b))) => Arc::ptr_eq(a, b), (Some(F32(a)), Some(F32(b))) => Arc::ptr_eq(a, b), _ => false }
}

fn oct(n: Vec3) -> [i16; 2] {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-20);
    let (x, y) = if n.z >= 0.0 { (n.x, n.y) } else { ((1.0 - n.y.abs()) * 1f32.copysign(n.x), (1.0 - n.x.abs()) * 1f32.copysign(n.y)) };
    [(x * 32767.0).round() as i16, (y * 32767.0).round() as i16]
}

impl Preview {
    /// Uploads geometry. Pictures are uploaded when a style first needs them.
    pub fn new(scene: &EvalScene) -> Result<Self> { let c = ctx()?; let k = c.clone(); k.job(move || Self::upload(c, scene, None)) }
    /// Takes in a changed scene. Meshes, hair and pictures that are still the same (shared, not merely equal) stay on the GPU.
    pub fn update(&mut self, scene: &EvalScene) -> Result<()> { let c = self.c.clone(); let k = c.clone(); let new = k.job(|| Self::upload(c, scene, Some(self)))?; let (t, m, k) = (self.targets.take(), self.marks.take(), self.mask.take()); *self = Self { targets: t, marks: m, mask: k, ..new }; Ok(()) }

    fn upload(c: Arc<Ctx>, scene: &EvalScene, old: Option<&Self>) -> Result<Self> {
        let mats: Vec<(Id<Material>, material::Simple)> = scene.doc.materials.iter().map(|(i, m)| (i, material::simplify(&scene.doc, m))).collect();
        let index: HashMap<Id<Material>, u32> = mats.iter().enumerate().map(|(i, m)| (m.0, i as u32 + 1)).collect();
        // Meshes shared by several objects are stored once, unless their materials read different UV maps.
        let (mut meshes, mut seen, mut items, mut objects, mut slots) = (Vec::<GpuMesh>::new(), HashMap::new(), vec![], vec![], vec![]);
        for (i, x) in scene.instances.iter().enumerate() {
            let map = |m: &Option<Id<Material>>| m.and_then(|m| index.get(&m)).map(|&k| mats[k as usize - 1].1.uv.clone()).unwrap_or_default();
            let mut maps: Vec<String> = x.materials.iter().map(map).collect(); if maps.is_empty() { maps.push(String::new()); }
            let mesh = *seen.entry((Arc::as_ptr(&x.mesh), maps.clone())).or_insert_with(|| { if let Some(m) = old.and_then(|o| o.meshes.iter().find(|m| Arc::ptr_eq(&m.mesh, &x.mesh) && m.maps == maps)) { meshes.push(m.clone()); return meshes.len() - 1; } meshes.push(GpuMesh { mesh: x.mesh.clone(), count: 0, verts: None, uv: None, uv_active: None, edges: None, maps: maps.clone(), bounds: None }); meshes.len() - 1 });
            let start = slots.len() as u32;
            for k in 0..maps.len() { slots.push(x.materials.get(k).copied().flatten().and_then(|m| index.get(&m)).copied().unwrap_or(0)); }
            let strand_slot = x.strands.as_ref().map(|s| { slots.push(s.material.and_then(|m| index.get(&m)).copied().unwrap_or(0)); slots.len() as u32 - 1 - start });
            let l = Mat3::from_mat4(x.matrix); let det = l.determinant();
            // Cofactors, so a flattened (singular) object still gets normals.
            let nm = Mat3::from_cols(l.y_axis.cross(l.z_axis), l.z_axis.cross(l.x_axis), l.x_axis.cross(l.y_axis)) * if det < 0.0 { -1.0 } else { 1.0 };
            let col = id_color(i as u32).map(|v| v as f32 / 255.0);
            objects.push(GpuObject { m: x.matrix, n: [nm.x_axis, nm.y_axis, nm.z_axis].map(|v| (v / nm.x_axis.length().max(nm.y_axis.length()).max(nm.z_axis.length()).max(1e-30)).extend(0.0).to_array()), color: col, id: i as u32 + 1, slots: start, slot_count: slots.len() as u32 - start, mirrored: (det < 0.0) as u32 });
            let strands = match (&x.strands, strand_slot) {
                (Some(s), Some(slot)) => if let Some((b, n)) = old.and_then(|o| o.items.iter().find(|i| i.hair.as_ref().is_some_and(|h| Arc::ptr_eq(h, s)))).and_then(|i| i.strands.as_ref()).map(|(b, n, _)| (b.clone(), *n)) { Some((b, n, slot)) } else {
                    let mut v = vec![];
                    for (k, w) in s.offsets.windows(2).enumerate() { for j in w[0] as usize + 1..w[1] as usize { if j < s.points.len() { let r = |j: usize| s.radii.get(j).copied().unwrap_or(0.0); v.push(Segment { a: s.points[j - 1].extend(r(j - 1)).to_array(), b: s.points[j].extend(r(j)).to_array(), uv: s.root_uv.get(k).copied().unwrap_or(NO_UV) }); } } }
                    if v.is_empty() { None } else { c.need(v.len() as u64 * 40, "the scene's hair")?; Some((c.buffer("hair", bytemuck::cast_slice(&v), U::VERTEX)?, v.len() as u32, slot)) }
                }
                _ => None,
            };
            items.push(Item { index: i, mesh, object: i as u32, hair: strands.is_some().then(|| x.strands.clone()).flatten(), strands, id: x.object, hidden: x.hide_render, name: scene.doc.objects.get(x.object).map(|o| o.name.clone()).unwrap_or_default(), bounds: None });
        }
        let total: u64 = meshes.iter().filter(|m| m.verts.is_none()).map(|m| (m.mesh.corners_len().saturating_sub(2 * m.mesh.faces_len())) as u64 * 3 * 28).sum();
        c.need(total, "the scene's geometry")?;
        let data: Vec<Vec<Vertex>> = meshes.par_iter().map(|g| {
            if g.verts.is_some() { return vec![]; }
            let m = &g.mesh; let n = m.corner_normals(); let tris = m.loop_tris();
            tris.par_iter().with_min_len(4096).flat_map_iter(|t| { let slot = m.material_index(t.face as usize) as u32; t.corners.map(|k| Vertex { p: m.positions[m.corner_vert[k as usize] as usize], n: oct(n[k as usize]), slot }) }).collect()
        }).collect();
        meshes.par_iter_mut().for_each(|g| if g.bounds.is_none() { g.bounds = g.mesh.positions.par_iter().with_min_len(1 << 16).filter(|p| p.is_finite()).map(|p| (*p, *p)).reduce_with(|a, b| (a.0.min(b.0), a.1.max(b.1))); });
        for i in &mut items { if i.hair.is_none() && let Some((a, b)) = meshes[i.mesh].bounds { let m = &scene.instances[i.index].matrix; i.bounds = camera::corners(a, b).iter().map(|p| m.transform_point3(*p)).map(|p| (p, p)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))); } }
        for (g, d) in meshes.iter_mut().zip(data) { if g.verts.is_none() { g.count = d.len() as u32; }
            if !d.is_empty() { g.verts = Some(c.buffer("vertices", bytemuck::cast_slice(&d), U::VERTEX)?); } }

        let (mut tex_ids, mut gm) = (vec![], vec![GpuMaterial { base: [0.8, 0.8, 0.8, 1.0], id_color: [0.5, 0.5, 0.5, 1.0], emission: [0.0; 4], uv0: [1.0, 0.0, 0.0, 1.0], uv1: [0.0; 4], tex: -1, metallic: 0.0, roughness: 0.5, clip: 0 }]);
        for (k, (_, s)) in mats.iter().enumerate() {
            let tex = s.image.map(|i| tex_ids.iter().position(|&x| x == i).unwrap_or_else(|| { tex_ids.push(i); tex_ids.len() - 1 }) as i32).unwrap_or(-1);
            // 8-bit sRGB decodes in hardware; a float image marked sRGB decodes in the shader.
            let late = s.image.and_then(|i| scene.doc.images.get(i)).is_some_and(|i| i.colorspace == "sRGB" && matches!(i.pixels, Some(xen_core::Pixels::F32(_))));
            gm.push(GpuMaterial { base: s.base, id_color: id_color(k as u32).map(|v| v as f32 / 255.0), emission: [s.emission[0], s.emission[1], s.emission[2], s.emission_textured as u32 as f32], uv0: s.linear, uv1: [s.offset.x, s.offset.y, late as u32 as f32, s.image_alpha as u32 as f32], tex, metallic: s.metallic, roughness: s.roughness, clip: s.clip as u32 });
        }
        if tex_ids.len() > textures::MAX_TEXTURES as usize { return Err(XenError::invalid(format!("{} images are used as base colours; the preview takes at most {}", tex_ids.len(), textures::MAX_TEXTURES))); }
        let buf = |l: &str, d: &[u8]| c.buffer(l, d, U::STORAGE);
        let (objects, slots, materials) = (buf("objects", bytemuck::cast_slice(&objects))?, buf("slots", bytemuck::cast_slice(&slots))?, buf("materials", bytemuck::cast_slice(&gm))?);
        // Pictures keep their numbers when the list and every picture is the same.
        let list: Vec<Picked> = tex_ids.iter().filter_map(|i| scene.doc.images.get(*i).cloned()).collect(); let kept = old.filter(|o| o.textures_ready && o.pictures.len() == list.len() && o.pictures.iter().zip(&list).all(|(a, b)| same_picture(a, b))).map(|o| o.tex.clone());
        let white = textures::upload(&c, &xen_core::Image::generated("white", 1, 1, [1.0; 4], false), false, false)?;
        let sampler = c.device.create_sampler(&wgpu::SamplerDescriptor { address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, anisotropy_clamp: 8, ..Default::default() });
        if total > 32 << 20 { c.wait()?; } else { c.check()?; }
        Ok(Self { c, scene: scene.clone(), meshes, items, objects, slots, materials, textures_ready: tex_ids.is_empty() || kept.is_some(), tex: kept.unwrap_or_default(), pictures: list, white, sampler, targets: None, marks: None, mask: None })
    }

    fn load_textures(&mut self) -> Result<()> {
        if self.textures_ready { return Ok(()); }
        let mut ids = vec![];
        for (_, m) in self.scene.doc.materials.iter() { if let Some(i) = material::simplify(&self.scene.doc, m).image && !ids.contains(&i) { ids.push(i); } }
        let imgs: Vec<_> = ids.iter().filter_map(|i| self.scene.doc.images.get(*i)).collect();
        self.c.need(imgs.iter().map(|i| textures::bytes(i, true)).sum(), "the scene's textures")?;
        self.tex = imgs.iter().map(|i| textures::upload(&self.c, i, true, true)).collect::<Result<_>>()?;
        self.textures_ready = true;
        Ok(())
    }
    fn load_uv(&mut self, k: usize, active: bool) -> Result<()> {
        let g = &mut self.meshes[k]; let slot = if active { &mut g.uv_active } else { &mut g.uv };
        if slot.is_some() || g.count == 0 { return Ok(()); }
        let m = &g.mesh; let main = if active { m.active_uv_map() } else { m.uv_maps.get(m.active_render_uv).and_then(|n| m.uv(n)) };
        let maps: Vec<Option<&[Vec2]>> = g.maps.iter().map(|n| if active || n.is_empty() { main } else { m.uv(n) }).collect();
        let v: Vec<Vec2> = m.loop_tris().par_iter().with_min_len(4096).flat_map_iter(|t| { let u = maps[m.material_index(t.face as usize).min(maps.len() - 1)]; t.corners.map(|c| u.map(|u| u[c as usize]).unwrap_or(NO_UV)) }).collect();
        *slot = Some(self.c.buffer("uvs", bytemuck::cast_slice(&v), U::VERTEX)?);
        Ok(())
    }
    fn load_edges(&mut self, k: usize) -> Result<()> {
        let g = &mut self.meshes[k]; if g.edges.is_some() || g.mesh.edges.is_empty() { return Ok(()); }
        let m = &g.mesh; let (s, q) = (m.bools("sharp_edge", Domain::Edge), m.bools("uv_seam", Domain::Edge));
        let used = m.edge_corners();
        let v: Vec<Line> = m.edges.par_iter().enumerate().with_min_len(4096).map(|(i, e)| {
            let n = used[i].1; let at = |b: Option<&[bool]>, f: u32| if b.is_some_and(|b| b[i]) { f } else { 0 };
            let f = ANY | at(s, SHARP) | at(q, SEAM) | match n { 2 => 0, 0 | 1 => OPEN, _ => MULTI };
            Line { a: m.positions[e[0] as usize], b: m.positions[e[1] as usize], f }
        }).collect();
        g.edges = Some((self.c.buffer("edges", bytemuck::cast_slice(&v), U::VERTEX)?, v.len() as u32));
        Ok(())
    }

    /// One picture a view, all with the same options.
    pub fn render(&mut self, views: &[View], opt: &PreviewOptions) -> Result<Vec<Picture>> { let c = self.c.clone(); c.job(|| self.draw(&c, views, opt)) }

    fn draw(&mut self, c: &Ctx, views: &[View], o: &PreviewOptions) -> Result<Vec<Picture>> {
        let (w, h) = (o.width, o.height); let stride = w.saturating_mul(4).next_multiple_of(256); let (tx, rx) = mpsc::channel(); let mut jobs = vec![];
        let shown = self.encode(c, views, o, &mut |t, p, subject, mut enc| {
            let back = c.empty("picture", stride as u64 * h as u64, U::COPY_DST | U::MAP_READ)?;
            enc.copy_texture_to_buffer(t.out_tex.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &back, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(h) } }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
            c.queue.submit([enc.finish()]);
            let tx = tx.clone(); back.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
            jobs.push((back, p, subject)); Ok(())
        })?;
        c.wait()?;
        for _ in &jobs { match rx.recv() { Ok(Ok(())) => {} e => return Err(XenError::invalid(format!("reading the picture back failed: {e:?}"))) } }
        jobs.into_par_iter().map(|(b, p, subject)| {
            let v = b.slice(..).get_mapped_range().map_err(|e| XenError::invalid(format!("reading the picture back failed: {e}")))?;
            let mut px: Picture = Vec::with_capacity((w * h) as usize);
            for y in (0..h as usize).rev() { px.extend_from_slice(bytemuck::cast_slice(&v[y * stride as usize..][..w as usize * 4])); }
            drop(v);
            self.annotate(&mut px, (w, h), &p, subject, o, &shown);
            Ok(px)
        }).collect()
    }

    /// Records the drawing of each view into `Targets::out` and hands the commands to `done`. Returns the items drawn.
    fn encode(&mut self, c: &Ctx, views: &[View], o: &PreviewOptions, done: &mut dyn FnMut(&Targets, Projection, Subject, wgpu::CommandEncoder) -> Result<()>) -> Result<Vec<usize>> {
        let ss = o.supersample.clamp(1, 4); let size = (o.width, o.height); let max = c.limits.max_texture_dimension_2d;
        if o.width == 0 || o.height == 0 || o.width > max || o.height > max { return Err(XenError::invalid(format!("a preview of {} x {} pixels is not possible; each side must be 1 to {max}", o.width, o.height))); }
        let ss = (1..=ss).rev().find(|s| o.width * s <= max && o.height * s <= max).unwrap_or(1);
        let xray = o.xray > 0.0 && o.style != Style::Depth;
        let shown: Vec<usize> = (0..self.items.len()).filter(|&i| { let x = &self.items[i]; (o.show_hidden || !x.hidden) && (o.only.is_empty() || o.only.contains(&x.id)) }).collect();
        let bounds = if o.live { shown.iter().filter_map(|&i| self.items[i].bounds).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) } else { camera::scene_bounds(&self.scene, &o.only, o.show_hidden) };
        let textured = matches!(o.style, Style::Material | Style::Albedo) || o.style == Style::Solid && o.tint == Tint::Material;
        if textured { self.load_textures()?; }
        let ov = &o.overlays; let wire = ov.wire || o.style == Style::Wire;
        let mut marks: Vec<(u32, [u8; 4], f32)> = vec![];
        if wire { marks.push((ANY, if o.style == Style::Wire || o.style == Style::Solid { [8, 8, 10, 200] } else { [0, 0, 0, 170] }, 1.0)); }
        if ov.sharp { marks.push((SHARP, [0, 225, 255, 255], 1.6)); }
        if ov.seam { marks.push((SEAM, [255, 40, 20, 255], 1.6)); }
        if ov.open { marks.push((OPEN, [255, 210, 0, 255], 2.4)); marks.push((MULTI, [255, 0, 230, 255], 2.4)); }
        for &i in &shown { let k = self.items[i].mesh; if textured || o.style == Style::Uv { self.load_uv(k, !textured)?; }
            if !marks.is_empty() { self.load_edges(k)?; } }

        let key = (o.width, o.height, ss, xray);
        if self.targets.as_ref().is_none_or(|t| t.key != key) {
            self.targets = None;
            c.need(o.width as u64 * o.height as u64 * (ss * ss) as u64 * 40, "a preview of this size")?;
            self.targets = Some(Targets::new(c, key));
        }
        let pipes = c.pipes.get(c); let t = self.targets.as_ref().expect("made above");
        let views_tex: Vec<&wgpu::TextureView> = if textured && !self.tex.is_empty() { self.tex.iter().collect() } else { vec![&self.white] };
        // wgpu keeps binding arrays apart from uniform buffers.
        let tex_bind = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipes.textures, entries: &[e(0, wgpu::BindingResource::Sampler(&self.sampler)), e(1, wgpu::BindingResource::TextureViewArray(&views_tex))] });
        let (w, h) = size;
        for view in views {
            let p = camera::projection(&self.scene, view, &o.framing, size, bounds)?;
            let subject = o.framing.bounds.or(if o.framing.objects.is_empty() { bounds } else { camera::scene_bounds(&self.scene, &o.framing.objects, true) });
            let z = bounds.map(|(a, b)| camera::corners(a, b).iter().map(|q| -p.view.transform_point3(*q).z).fold((f32::MAX, f32::MIN), |(l, h), z| (l.min(z), h.max(z)))).unwrap_or((p.near, p.far));
            let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            let grey = |v: f32| [lin(v), lin(v), lin(v * 1.03), 1.0];
            let bg = match o.background { Background::Studio => match o.style { Style::Id | Style::MaterialId | Style::Depth | Style::Normals | Style::Albedo => [[0.0, 0.0, 0.0, 1.0]; 2], _ => [grey(0.33), grey(0.20)] }, Background::Color(k) => [[lin(k[0]), lin(k[1]), lin(k[2]), 1.0]; 2], Background::Transparent => [[0.0; 4]; 2] };
            let id = match o.style { Style::Solid | Style::Wire => 0, Style::Matcap => 1, Style::Normals => 2, Style::FaceOrientation => 3, Style::Uv => 4, Style::Material => 5, Style::Id => 6, Style::MaterialId => 7, Style::Depth => 8, Style::Albedo => 9 };
            let g = Globals { view: p.view, proj: p.matrix(), half: p.half, shift: p.shift, size: Vec2::new((w * ss) as f32, (h * ss) as f32), ss: ss as f32, ortho: p.ortho as u32 as f32, near: p.near, far: p.far, ztop: z.0.max(p.near), zbottom: z.1.min(p.far), style: id, flags: (o.outline && !matches!(o.style, Style::Id | Style::MaterialId | Style::Normals | Style::Albedo)) as u32, cavity: o.cavity.clamp(0.0, 1.0), xray: if xray { o.xray.min(1.0) } else { 0.0 }, bg, pixel: 2.0 * p.half.x / w as f32, matcap: o.matcap as u32, floor: marks::floor_axis(&p), tint: o.tint as u32 };
            let gb = c.buffer("view", bytemuck::bytes_of(&g), U::UNIFORM)?;
            let bind = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipes.scene, entries: &[
                e(0, gb.as_entire_binding()), e(1, self.objects.as_entire_binding()), e(2, self.slots.as_entire_binding()), e(3, self.materials.as_entire_binding()),
            ] });
            let mut enc = c.device.create_command_encoder(&Default::default());
            // Boxes wholly beyond one side of the picture.
            let all = &shown; let m = p.matrix() * p.view; let shown: Vec<usize> = if !o.live { shown.clone() } else { all.iter().copied().filter(|&i| self.items[i].bounds.is_none_or(|(a, b)| { let q = camera::corners(a, b).map(|q| m * q.extend(1.0)); !(q.iter().all(|q| q.x > q.w) || q.iter().all(|q| q.x < -q.w) || q.iter().all(|q| q.y > q.w) || q.iter().all(|q| q.y < -q.w)) })).collect() };
            {
                let clear = |view, color| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(color), store: wgpu::StoreOp::Store } });
                let zero = wgpu::Color::TRANSPARENT; let one = wgpu::Color::WHITE;
                let a_g = [clear(&t.color, zero), clear(&t.normal, zero), clear(&t.id, zero)]; let a_x = [clear(&t.color, zero), clear(&t.reveal, one)];
                let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("geometry"), color_attachments: if xray { &a_x } else { &a_g }, depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &t.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }), stencil_ops: None }), ..Default::default() });
                r.set_bind_group(0, &bind, &[]); r.set_bind_group(2, &tex_bind, &[]);
                r.set_pipeline(if xray { &pipes.mesh_x } else { &pipes.mesh });
                for &i in &shown {
                    let x = &self.items[i]; let m = &self.meshes[x.mesh]; let Some(v) = &m.verts else { continue };
                    r.set_immediates(0, bytemuck::bytes_of(&Push { object: x.object, mask: 0, color: 0, width: 0.0, bias: 0.0, mode: 0 }));
                    r.set_vertex_buffer(0, v.slice(..));
                    let uv = if textured { m.uv.as_ref() } else { m.uv_active.as_ref() }.filter(|_| textured || o.style == Style::Uv);
                    // Without UVs in use, a zero stride would need another pipeline; the vertex buffer itself serves as any readable data.
                    r.set_vertex_buffer(1, uv.unwrap_or(v).slice(..)); r.draw(0..m.count, 0..1);
                }
                if shown.iter().any(|&i| self.items[i].strands.is_some()) {
                    r.set_pipeline(if xray { &pipes.hair_x } else { &pipes.hair });
                    for &i in &shown { let x = &self.items[i]; if let Some((b, n, slot)) = &x.strands { r.set_immediates(0, bytemuck::bytes_of(&Push { object: x.object, mask: *slot, color: 0, width: 0.0, bias: 0.0, mode: 0 })); r.set_vertex_buffer(0, b.slice(..)); r.draw(0..6, 0..*n); } }
                }
            }
            let world = world_lines(ov, &p, bounds, subject);
            let wb = if world.is_empty() { None } else { Some(c.buffer("guide lines", bytemuck::cast_slice(&world), U::VERTEX)?) };
            {
                let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("shade"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.shaded, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })], ..Default::default() });
                r.set_bind_group(0, &bind, &[]); r.set_bind_group(1, &t.gbuffer, &[]); r.set_pipeline(if xray { &pipes.shade_x } else { &pipes.shade }); r.draw(0..3, 0..1);
            }
            if !marks.is_empty() || wb.is_some() {
                let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("lines"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.shaded, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })], depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &t.depth, depth_ops: None, stencil_ops: None }), ..Default::default() });
                r.set_bind_group(0, &bind, &[]); r.set_bind_group(2, &tex_bind, &[]); r.set_pipeline(&pipes.line);
                if let Some(b) = &wb { r.set_immediates(0, bytemuck::bytes_of(&Push { object: 0, mask: 0, color: 0, width: o.line_width, bias: -2.0, mode: 1 })); r.set_vertex_buffer(0, b.slice(..)); r.draw(0..6, 0..world.len() as u32); }
                for (mask, col, k) in &marks { for &i in &shown {
                    let x = &self.items[i]; let Some((b, n)) = &self.meshes[x.mesh].edges else { continue };
                    r.set_immediates(0, bytemuck::bytes_of(&Push { object: x.object, mask: *mask, color: u32::from_le_bytes(*col), width: o.line_width * k, bias: 2.0 + 1.5 * o.line_width * k, mode: 0 })); r.set_vertex_buffer(0, b.slice(..)); r.draw(0..6, 0..*n);
                } }
            }
            marks::draw(c, &pipes, t, &mut enc, o, &bind, &tex_bind, &self.items, &self.meshes, &shown, &mut self.marks, &mut self.mask, ss)?;
            {
                let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("average"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.out, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })], ..Default::default() });
                r.set_bind_group(0, &bind, &[]); r.set_bind_group(1, &t.shaded_bind, &[]); r.set_pipeline(&pipes.down); r.draw(0..3, 0..1);
            }
            done(t, p, subject, enc)?;
        }
        Ok(shown)
    }

    fn annotate(&self, px: &mut [[u8; 4]], size: (u32, u32), p: &Projection, subject: Option<(Vec3, Vec3)>, o: &PreviewOptions, shown: &[usize]) {
        let mut c = Canvas { px, w: size.0 as i32, h: size.1 as i32 };
        if o.overlays.bounds && let Some((lo, hi)) = subject {
            for (axis, col) in [(0, [255, 130, 130, 255]), (1, [150, 235, 130, 255]), (2, [140, 180, 255, 255])] {
                // Label the edge of the box nearest to the picture's lower right, where it covers least; skip axes seen end-on.
                let best = camera::corners(lo, hi).into_iter().filter(|q| q[axis] == lo[axis]).filter_map(|q| { let mut r = q; r[axis] = hi[axis]; Some((p.project(q, size)?, p.project(r, size)?)) }).max_by(|a, b| { let k = |s: &(Vec2, Vec2)| s.0.x + s.1.x - s.0.y - s.1.y; k(a).total_cmp(&k(b)) });
                if let Some((a, b)) = best && a.distance(b) > 4.0 { let m = (a + b) * 0.5; c.label(m.x as i32, m.y as i32, &format!("{} {}", ["X", "Y", "Z"][axis], text::length(hi[axis] - lo[axis])), col); }
            }
        }
        if o.overlays.names { for &i in shown { let x = &self.items[i]; let inst = &self.scene.instances[x.index]; if let Some((a, b)) = inst.mesh.bounds() && let Some(q) = p.project(inst.matrix.transform_point3((a + b) * 0.5), size) && q.x >= 0.0 && q.y >= 0.0 && q.x < size.0 as f32 && q.y < size.1 as f32 { c.label(q.x as i32, q.y as i32, &x.name, [255; 4]); } } }
        if o.overlays.ruler && let Some(mpp) = p.metres_per_pixel(size) { ruler(&mut c, p, mpp); }
    }
}

/// 1, 2 or 5 times a power of ten, at least `x`.
fn nice(x: f32) -> f32 { let k = 10f32.powf(x.max(1e-12).log10().floor()); [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * k).find(|v| *v >= x * 0.9999).unwrap_or(10.0 * k) }

/// Ticks in the picture's own plane; numbers are world coordinates when the view runs along an axis, else distances from the centre.
fn ruler(c: &mut Canvas, p: &Projection, mpp: f32) {
    let k = c.scale(); let step = nice(mpp * (60 * k) as f32); let lead = step / 10f32.powf((step * 1.001).log10().floor()); let minor = step / if (1.5..3.0).contains(&lead) { 4.0 } else { 5.0 };
    let band = 14 * k; let (w, h) = (c.w, c.h);
    c.fill(0, 0, w, band, [20, 20, 22, 190]); c.fill(0, band, band, h - band, [20, 20, 22, 190]);
    let white = [235, 235, 235, 255];
    for (dir, len, vertical) in [(p.eye.x_axis.truncate(), w, false), (p.eye.y_axis.truncate(), h, true)] {
        let centre = if vertical { p.shift.y } else { p.shift.x };
        // Along a world axis: its coordinate, which may run backwards. Otherwise the distance from the camera's axis.
        let (axis, along) = (0..3).map(|i| (i, dir[i])).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap_or((0, 1.0)); let on = along.abs() > 0.9999;
        let (sign, mid) = if on { (along.signum(), p.eye.w_axis[axis] + along.signum() * centre) } else { (1.0, centre) };
        let coord = |px: f32| mid + sign * (px - len as f32 * 0.5) * mpp; let to_px = |v: f32| (v - mid) * sign / mpp + len as f32 * 0.5;
        let (a, b) = (coord(0.0).min(coord(len as f32)), coord(0.0).max(coord(len as f32)));
        for i in (a / minor).ceil() as i64..=(b / minor).floor() as i64 {
            let v = i as f32 * minor; let x = to_px(v).round() as i32; let major = i.rem_euclid((step / minor).round() as i64) == 0; let l = if major { 5 * k } else { 2 * k };
            if x < band { continue; }
            if vertical { c.fill(band - l, x, l, 1.max(k / 2), white); } else { c.fill(x, band - l, 1.max(k / 2), l, white); }
            if major { let s = text::length(v); let s = s.trim_end_matches(" mm").to_string(); let tw = Canvas::text_width(&s, k); if vertical { for (n, ch) in s.chars().rev().enumerate() { c.text(2 * k, x + n as i32 * 9 * k - s.len() as i32 * 9 * k / 2 + k, &ch.to_string(), k, white); } } else if x + tw / 2 < w { c.text(x - tw / 2, k, &s, k, white); } }
        }
    }
    c.fill(0, 0, band, band, [20, 20, 22, 255]); let s = "mm"; c.text((band - Canvas::text_width(s, k)) / 2, 4 * k, s, k, white);
    let s = format!("1 px = {}", text::length(mpp)); let tw = Canvas::text_width(&s, k); c.label(w - tw / 2 - 6 * k, band + 8 * k, &s, white);
}

fn world_lines(ov: &Overlays, p: &Projection, bounds: Option<(Vec3, Vec3)>, subject: Option<(Vec3, Vec3)>) -> Vec<Line> {
    let mut v = vec![]; let rgba = |c: [u8; 4]| u32::from_le_bytes(c);
    let (lo, hi) = bounds.unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
    let reach = nice(lo.abs().max(hi.abs()).truncate().max_element().max((hi - lo).max_element()) * 1.2);
    if ov.grid {
        // The grid lies on the ground, or on the picture plane's axis plane when seen edge-on.
        let d = p.eye.z_axis.truncate(); let edge_on = p.ortho && d.z.abs() < 0.01; let (u, w) = if !edge_on { (Vec3::X, Vec3::Y) } else if d.y.abs() >= d.x.abs() { (Vec3::X, Vec3::Z) } else { (Vec3::Y, Vec3::Z) };
        let step = reach / 20.0;
        for i in -20i32..=20 { if i == 0 && ov.axes { continue; } let c = rgba(if i % 5 == 0 { [150, 150, 155, 130] } else { [130, 130, 135, 60] }); let t = i as f32 * step; v.push(Line { a: u * t - w * reach, b: u * t + w * reach, f: c }); v.push(Line { a: w * t - u * reach, b: w * t + u * reach, f: c }); }
    }
    if ov.axes { for (d, c) in [(Vec3::X, [235, 60, 70, 255]), (Vec3::Y, [120, 200, 50, 255]), (Vec3::Z, [60, 130, 240, 255])] { v.push(Line { a: Vec3::ZERO, b: d * reach, f: rgba(c) }); v.push(Line { a: Vec3::ZERO, b: -d * reach, f: rgba([c[0], c[1], c[2], 90]) }); } }
    if ov.bounds && let Some((a, b)) = subject { let c = camera::corners(a, b); for i in 0..8usize { for k in [1, 2, 4] { if i & k == 0 { v.push(Line { a: c[i], b: c[i | k], f: rgba([255, 190, 70, 230]) }); } } } }
    v
}

fn e(binding: u32, resource: wgpu::BindingResource) -> wgpu::BindGroupEntry { wgpu::BindGroupEntry { binding, resource } }

struct Targets { key: (u32, u32, u32, bool), color: wgpu::TextureView, normal: wgpu::TextureView, id: wgpu::TextureView, reveal: wgpu::TextureView, depth: wgpu::TextureView, over: wgpu::TextureView, id_tex: wgpu::Texture, depth_tex: wgpu::Texture, shaded: wgpu::TextureView, out: wgpu::TextureView, out_tex: wgpu::Texture, gbuffer: wgpu::BindGroup, shaded_bind: wgpu::BindGroup }
impl Targets {
    fn new(c: &Ctx, key: (u32, u32, u32, bool)) -> Self {
        let (w, h, ss, xray) = key;
        let make = |label, format, k: u32, used: bool, usage| c.device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: if used { wgpu::Extent3d { width: w * k, height: h * k, depth_or_array_layers: 1 } } else { wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 } }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage, view_formats: &[], texture_binding_view_dimension: None });
        let bind = wgpu::TextureUsages::TEXTURE_BINDING; let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let color = view(&make("colour", Tf::Rgba16Float, ss, true, bind)); let normal = view(&make("normal", Tf::Rgba16Float, ss, !xray, bind)); let copy = wgpu::TextureUsages::COPY_SRC; let id_tex = make("id", Tf::R32Uint, ss, !xray, bind | copy); let id = view(&id_tex); let reveal = view(&make("reveal", Tf::R16Float, ss, xray, bind));
        let depth_tex = make("depth", Tf::Depth32Float, ss, true, bind | copy); let depth = view(&depth_tex); let over = view(&make("depth in front", Tf::Depth32Float, ss, true, bind)); let shaded = view(&make("shaded", Tf::Rgba16Float, ss, true, bind));
        let out_tex = make("picture", Tf::Rgba8Unorm, 1, true, wgpu::TextureUsages::COPY_SRC | bind); let out = view(&out_tex);
        let l = &c.pipes.get(c).gbuffer; let tv = wgpu::BindingResource::TextureView;
        let group = |first| c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: l, entries: &[e(0, tv(first)), e(1, tv(&normal)), e(2, tv(&id)), e(3, tv(&depth)), e(4, tv(&reveal))] });
        let (gbuffer, shaded_bind) = (group(&color), group(&shaded));
        Self { key, color, normal, id, reveal, depth, over, id_tex, depth_tex, shaded, out, out_tex, gbuffer, shaded_bind }
    }
}

struct Pipes { scene: wgpu::BindGroupLayout, textures: wgpu::BindGroupLayout, gbuffer: wgpu::BindGroupLayout, mesh: wgpu::RenderPipeline, mesh_x: wgpu::RenderPipeline, hair: wgpu::RenderPipeline, hair_x: wgpu::RenderPipeline, shade: wgpu::RenderPipeline, shade_x: wgpu::RenderPipeline, line: wgpu::RenderPipeline, down: wgpu::RenderPipeline, tools: std::sync::OnceLock<marks::Tools> }
#[derive(Default)]
pub(crate) struct PipeCache(Mutex<Option<Arc<Pipes>>>);
impl PipeCache {
    pub fn clear(&self) { *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None; }
    fn get(&self, c: &Ctx) -> Arc<Pipes> { self.0.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| { c.pipelines_changed(); Arc::new(Pipes::new(c)) }).clone() }
}
impl Pipes {
    fn new(c: &Ctx) -> Self {
        use wgpu::{BindingType as B, ShaderStages as S, VertexFormat as F, TextureSampleType as T};
        let sh = c.shader("preview", include_str!("shader.wgsl"));
        let l = |binding, visibility, ty, count| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count };
        let store = B::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None };
        let tex = |t| B::Texture { sample_type: t, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let scene = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("scene"), entries: &[
            l(0, S::VERTEX_FRAGMENT, B::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, None), l(1, S::VERTEX_FRAGMENT, store, None), l(2, S::FRAGMENT, store, None), l(3, S::FRAGMENT, store, None),
        ] });
        let textures = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("textures"), entries: &[
            l(0, S::FRAGMENT, B::Sampler(wgpu::SamplerBindingType::Filtering), None), l(1, S::FRAGMENT, tex(T::Float { filterable: true }), std::num::NonZeroU32::new(textures::MAX_TEXTURES)),
        ] });
        let fl = T::Float { filterable: false };
        let gbuffer = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("g-buffer"), entries: &[l(0, S::FRAGMENT, tex(fl), None), l(1, S::FRAGMENT, tex(fl), None), l(2, S::FRAGMENT, tex(T::Uint), None), l(3, S::FRAGMENT, tex(T::Depth), None), l(4, S::FRAGMENT, tex(fl), None)] });
        let layout = |g: &[Option<&wgpu::BindGroupLayout>]| c.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: g, immediate_size: std::mem::size_of::<Push>() as u32 });
        let (geo, post) = (layout(&[Some(&scene), None, Some(&textures)]), layout(&[Some(&scene), Some(&gbuffer)]));
        let at = |offset, shader_location, format| wgpu::VertexAttribute { format, offset, shader_location };
        let (vs, us, ls, hs) = ([at(0, 0, F::Float32x3), at(12, 1, F::Snorm16x2), at(16, 2, F::Uint32)], [at(0, 3, F::Float32x2)], [at(0, 0, F::Float32x3), at(12, 1, F::Float32x3), at(24, 2, F::Uint32)], [at(0, 0, F::Float32x4), at(16, 1, F::Float32x4), at(32, 2, F::Float32x2)]);
        let vb = |array_stride, step_mode, attributes| Some(wgpu::VertexBufferLayout { array_stride, step_mode, attributes });
        let (m, i) = (wgpu::VertexStepMode::Vertex, wgpu::VertexStepMode::Instance);
        let (mesh_v, line_v, hair_v) = ([vb(20, m, &vs[..]), vb(8, m, &us[..])], [vb(28, i, &ls[..])], [vb(40, i, &hs[..])]);
        let target = |format, blend| Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL });
        let part = |src_factor, dst_factor| wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
        use wgpu::BlendFactor as Bf; let both = |c| Some(wgpu::BlendState { color: c, alpha: c });
        let g_t = [target(Tf::Rgba16Float, None), target(Tf::Rgba16Float, None), target(Tf::R32Uint, None)];
        let x_t = [target(Tf::Rgba16Float, both(part(Bf::One, Bf::One))), target(Tf::R16Float, both(part(Bf::Zero, Bf::OneMinusSrc)))];
        let over = [target(Tf::Rgba16Float, Some(wgpu::BlendState { color: part(Bf::SrcAlpha, Bf::OneMinusSrcAlpha), alpha: part(Bf::One, Bf::OneMinusSrcAlpha) }))];
        let make = |label, layout, v, buffers: &[Option<wgpu::VertexBufferLayout>], f, targets: &[Option<wgpu::ColorTargetState>], depth: Option<(bool, wgpu::CompareFunction)>| c.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label), layout: Some(layout), vertex: wgpu::VertexState { module: &sh, entry_point: Some(v), compilation_options: Default::default(), buffers }, primitive: Default::default(),
            depth_stencil: depth.map(|(write, cmp)| wgpu::DepthStencilState { format: Tf::Depth32Float, depth_write_enabled: Some(write), depth_compare: Some(cmp), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(), fragment: Some(wgpu::FragmentState { module: &sh, entry_point: Some(f), compilation_options: Default::default(), targets }), multiview_mask: None, cache: c.cache.as_ref(),
        });
        use wgpu::CompareFunction as C;
        std::thread::scope(|s| {
            // Compiled side by side: a first start without a cache waits for the slowest, not the sum.
            let a = s.spawn(|| make("mesh", &geo, "vs_mesh", &mesh_v, "fs_g", &g_t, Some((true, C::GreaterEqual)))); let b = s.spawn(|| make("mesh x-ray", &geo, "vs_mesh", &mesh_v, "fs_xray", &x_t, Some((false, C::Always))));
            let d = s.spawn(|| make("hair", &geo, "vs_strand", &hair_v, "fs_g", &g_t, Some((true, C::GreaterEqual)))); let f = s.spawn(|| make("hair x-ray", &geo, "vs_strand", &hair_v, "fs_xray", &x_t, Some((false, C::Always))));
            let plain = [target(Tf::Rgba16Float, None)]; let shade = make("shade", &post, "vs_full", &[], "fs_shade", &plain, None); let shade_x = make("shade x-ray", &post, "vs_full", &[], "fs_shade_xray", &plain, None);
            let line = make("line", &geo, "vs_line", &line_v, "fs_line", &over, Some((false, C::GreaterEqual))); let down = make("average", &post, "vs_full", &[], "fs_down", &[target(Tf::Rgba8Unorm, None)], None);
            let j = |h: std::thread::ScopedJoinHandle<wgpu::RenderPipeline>| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p));
            Self { mesh: j(a), mesh_x: j(b), hair: j(d), hair_x: j(f), shade, shade_x, line, down, tools: Default::default(), scene: scene.clone(), textures: textures.clone(), gbuffer: gbuffer.clone() }
        })
    }
}
