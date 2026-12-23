//! What an editor draws over the scene: lines, faces and dots in the world, the floor grid, outlines of chosen objects,
//! and which object each pixel shows.
use super::{GpuMesh, Item, Line, Pipes, Preview, PreviewOptions, Push, Targets, View, e};
use crate::ctx::Ctx;
use std::{ops::Range, sync::Arc};
use wgpu::{BufferUsages as U, TextureFormat as Tf};
use xen_core::{Id, Object, Result, Vec3, XenError};

/// Colours are sRGB with straight alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape { /// Width in pixels; two points a line.
    Lines(f32), /// Three points a triangle. `Lit` ones are shaded and hide what is behind them; the others let it through.
    Faces, Lit, /// Squares and discs, so many pixels wide.
    Squares(f32), Discs(f32) }
#[derive(Clone, Debug)]
pub struct Layer { pub shape: Shape, /// Over everything else, but hiding one another.
    pub front: bool, /// Pixels towards the viewer.
    pub lift: f32, pub points: Vec<(Vec3, [u8; 4])> }
/// Layers in the order they are drawn. The picture keeps them on the GPU as long as it is given the same `Arc`.
#[derive(Clone, Debug, Default)]
pub struct Marks { pub layers: Vec<Layer> }
impl Marks {
    /// The layer to add points to; made when the last one is of another kind.
    pub fn layer(&mut self, shape: Shape, front: bool, lift: f32) -> &mut Vec<(Vec3, [u8; 4])> {
        let same = self.layers.iter().position(|l| l.shape == shape && l.front == front && l.lift == lift);
        let i = same.unwrap_or_else(|| { self.layers.push(Layer { shape, front, lift, points: vec![] }); self.layers.len() - 1 }); &mut self.layers[i].points
    }
}

pub(super) struct Kept { of: Arc<Marks>, all: Option<wgpu::Buffer>, at: Vec<(Range<u64>, u32)> }
/// Points become 16 bytes each, lines 28 for two.
fn upload(c: &Ctx, m: &Arc<Marks>) -> Result<Kept> {
    let mut bytes: Vec<u8> = vec![]; let mut at = vec![];
    for l in &m.layers {
        let from = bytes.len() as u64; let n = match l.shape {
            Shape::Lines(_) => { let v: Vec<Line> = l.points.as_chunks::<2>().0.iter().map(|[a, b]| Line { a: a.0, b: b.0, f: u32::from_le_bytes(a.1) }).collect(); bytes.extend_from_slice(bytemuck::cast_slice(&v)); v.len() }
            _ => { for (p, c) in &l.points { bytes.extend_from_slice(bytemuck::bytes_of(p)); bytes.extend_from_slice(c); } l.points.len() }
        }; at.push((from..bytes.len() as u64, n as u32));
    }
    Ok(Kept { of: m.clone(), all: if bytes.is_empty() { None } else { Some(c.buffer("marks", &bytes, U::VERTEX)?) }, at })
}

/// Pipelines of this file, made when an editor first draws.
pub(super) struct Tools { face: wgpu::RenderPipeline, lit: wgpu::RenderPipeline, dot: wgpu::RenderPipeline, floor: wgpu::RenderPipeline, mask: wgpu::RenderPipeline, outline: wgpu::RenderPipeline }
impl Tools {
    pub fn new(c: &Ctx, p: &Pipes) -> Self {
        use wgpu::{BlendFactor as Bf, CompareFunction as C, VertexFormat as F}; let sh = c.shader("preview", include_str!("shader.wgsl"));
        let layout = |g: &[Option<&wgpu::BindGroupLayout>]| c.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: g, immediate_size: std::mem::size_of::<Push>() as u32 });
        let (plain, post, both) = (layout(&[Some(&p.scene)]), layout(&[Some(&p.scene), Some(&p.gbuffer)]), layout(&[Some(&p.scene), Some(&p.gbuffer), Some(&p.textures)]));
        let part = |src_factor, dst_factor| wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
        let over = Some(wgpu::BlendState { color: part(Bf::SrcAlpha, Bf::OneMinusSrcAlpha), alpha: part(Bf::One, Bf::OneMinusSrcAlpha) });
        let at = |offset, shader_location, format| wgpu::VertexAttribute { format, offset, shader_location }; let pc = [at(0, 0, F::Float32x3), at(12, 1, F::Uint32)]; let (vs, us) = ([at(0, 0, F::Float32x3), at(12, 1, F::Snorm16x2), at(16, 2, F::Uint32)], [at(0, 3, F::Float32x2)]);
        let vb = |array_stride, step_mode, attributes| Some(wgpu::VertexBufferLayout { array_stride, step_mode, attributes }); let (v, i) = (wgpu::VertexStepMode::Vertex, wgpu::VertexStepMode::Instance);
        let make = |label, layout, vs, buffers: &[Option<wgpu::VertexBufferLayout>], fs, format, blend, write, cmp| c.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label), layout: Some(layout), vertex: wgpu::VertexState { module: &sh, entry_point: Some(vs), compilation_options: Default::default(), buffers }, primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: Tf::Depth32Float, depth_write_enabled: Some(write), depth_compare: Some(cmp), stencil: Default::default(), bias: Default::default() }), multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &sh, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }), multiview_mask: None, cache: c.cache.as_ref(),
        });
        let half = Tf::Rgba16Float; c.pipelines_changed();
        Self {
            face: make("faces", &plain, "vs_face", &[vb(16, v, &pc)], "fs_face", half, over, false, C::GreaterEqual), lit: make("lit faces", &plain, "vs_face", &[vb(16, v, &pc)], "fs_face", half, over, true, C::GreaterEqual), dot: make("dots", &plain, "vs_dot", &[vb(16, i, &pc)], "fs_dot", half, over, false, C::GreaterEqual),
            floor: make("floor", &post, "vs_full", &[], "fs_floor", half, over, false, C::Always), mask: make("mask", &both, "vs_mesh", &[vb(20, v, &vs), vb(8, v, &us)], "fs_mask", Tf::Rgba8Unorm, None, true, C::GreaterEqual), outline: make("outline", &post, "vs_full", &[], "fs_outline", half, over, false, C::Always),
        }
    }
}
pub(super) struct Mask { key: (u32, u32), color: wgpu::TextureView, depth: wgpu::TextureView, bind: wgpu::BindGroup }

/// The axis the floor stands across: up, unless the view runs along the ground without perspective.
pub(super) fn floor_axis(p: &crate::camera::Projection) -> u32 { let d = p.eye.z_axis.truncate().abs(); if !p.ortho || d.z > 0.001 { 2 } else if d.y > 0.999 { 1 } else if d.x > 0.999 { 0 } else { 2 } }

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(c: &Ctx, pipes: &Pipes, t: &Targets, enc: &mut wgpu::CommandEncoder, o: &PreviewOptions, bind: &wgpu::BindGroup, tex: &wgpu::BindGroup, items: &[Item], meshes: &[GpuMesh], shown: &[usize], kept: &mut Option<Kept>, mask: &mut Option<Mask>, ss: u32) -> Result<()> {
    let tools = pipes.tools.get_or_init(|| Tools::new(c, pipes));
    match &o.marks { None => *kept = None, Some(m) => if kept.as_ref().is_none_or(|k| !Arc::ptr_eq(&k.of, m)) { *kept = Some(upload(c, m)?); } }
    let chosen: Vec<(usize, bool)> = shown.iter().filter_map(|&i| o.chosen.iter().find(|s| s.0 == items[i].id).map(|s| (i, s.1))).collect();
    if !chosen.is_empty() {
        let (w, h) = (o.width * ss, o.height * ss);
        if mask.as_ref().is_none_or(|m| m.key != (w, h)) {
            let make = |label, format| c.device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[], texture_binding_view_dimension: None }).create_view(&Default::default());
            let (color, depth) = (make("mask", Tf::Rgba8Unorm), make("mask depth", Tf::Depth32Float)); let tv = wgpu::BindingResource::TextureView;
            let b = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipes.gbuffer, entries: &[e(0, tv(&color)), e(1, tv(&t.normal)), e(2, tv(&t.id)), e(3, tv(&depth)), e(4, tv(&t.reveal))] }); *mask = Some(Mask { key: (w, h), color, depth, bind: b });
        }
        if let Some(m) = &*mask {
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("mask"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &m.color, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })], depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &m.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }), ..Default::default() });
            r.set_pipeline(&tools.mask); r.set_bind_group(0, bind, &[]); r.set_bind_group(1, &t.gbuffer, &[]); r.set_bind_group(2, tex, &[]);
            for (i, active) in &chosen { let x = &items[*i]; let g = &meshes[x.mesh]; let Some(v) = &g.verts else { continue }; r.set_immediates(0, bytemuck::bytes_of(&Push { object: x.object, mask: *i as u32 % 254 + 1, color: if *active { 255 } else { 1 }, width: 0.0, bias: 0.0, mode: 0 })); r.set_vertex_buffer(0, v.slice(..)); r.set_vertex_buffer(1, v.slice(..)); r.draw(0..g.count, 0..1); }
        }
    }
    let empty = kept.as_ref().is_none_or(|k| k.all.is_none()); if empty && chosen.is_empty() && !o.floor { return Ok(()); }
    let front = o.marks.as_ref().is_some_and(|m| m.layers.iter().any(|l| l.front));
    for over in [false, true] {
        if over && !front { break; }
        let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("marks"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &t.shaded, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: if over { &t.over } else { &t.depth }, depth_ops: over.then_some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }), ..Default::default() });
        r.set_bind_group(0, bind, &[]);
        if !over && o.floor { r.set_bind_group(1, &t.gbuffer, &[]); r.set_pipeline(&tools.floor); r.draw(0..3, 0..1); }
        if !over && !chosen.is_empty() && let Some(m) = &*mask { r.set_bind_group(1, &m.bind, &[]); r.set_pipeline(&tools.outline); r.draw(0..3, 0..1); }
        if let (Some(m), Some(k)) = (&o.marks, &*kept) && let Some(b) = &k.all { for (l, (at, n)) in m.layers.iter().zip(&k.at) {
            if l.front != over || *n == 0 { continue; } let (width, mode) = match l.shape { Shape::Lines(w) => (w, 1), Shape::Faces => (0.0, 0), Shape::Lit => (0.0, 1), Shape::Squares(w) => (w, 0), Shape::Discs(w) => (w, 2) };
            // Lit faces must write depth; where the scene's own depth is only read, they go without.
            r.set_pipeline(match l.shape { Shape::Lines(_) => &pipes.line, Shape::Faces => &tools.face, Shape::Lit => if over { &tools.lit } else { &tools.face }, _ => &tools.dot }); if matches!(l.shape, Shape::Lines(_)) { r.set_bind_group(2, tex, &[]); }
            r.set_immediates(0, bytemuck::bytes_of(&Push { object: 0, mask: 0, color: 0, width, bias: l.lift, mode })); r.set_vertex_buffer(0, b.slice(at.clone()));
            match l.shape { Shape::Faces | Shape::Lit => r.draw(0..*n, 0..1), _ => r.draw(0..6, 0..*n) }
        } }
    }
    Ok(())
}

/// What each pixel shows: rows from the top, one sample a pixel.
#[derive(Clone, Debug, Default)]
pub struct Seen { pub width: u32, pub height: u32, objects: Vec<Id<Object>>, ids: Vec<u32>, depth: Vec<f32>, near: f32, far: f32, ortho: bool }
impl Seen {
    pub fn object(&self, x: u32, y: u32) -> Option<Id<Object>> { if x >= self.width || y >= self.height { return None; } let i = self.ids[(y * self.width + x) as usize]; if i == 0 { None } else { self.objects.get(i as usize - 1).copied() } }
    /// Metres along the direction of sight, infinite where nothing is.
    pub fn distance(&self, x: u32, y: u32) -> f32 {
        if x >= self.width || y >= self.height { return f32::INFINITY; } let d = self.depth[(y * self.width + x) as usize]; if d <= 0.0 { return f32::INFINITY; }
        if self.ortho { self.far - d * (self.far - self.near) } else { self.near * self.far / (d * (self.far - self.near) + self.near) }
    }
}
impl Preview {
    /// Draws only which object is where, for clicks and boxes. Styles and overlays do not matter.
    pub fn seen(&mut self, view: &View, opt: &PreviewOptions) -> Result<Seen> {
        let c = self.c.clone(); let (w, h) = (opt.width, opt.height); let o = PreviewOptions { style: super::Style::Id, supersample: 1, xray: 0.0, marks: None, chosen: vec![], floor: false, overlays: Default::default(), ..opt.clone() };
        c.job(|| {
            let keep = self.targets.take(); let stride = (w * 4).next_multiple_of(256); let mut out = None;
            let r = self.encode(&c, std::slice::from_ref(view), &o, &mut |t, p, _, mut enc| {
                let back = c.empty("seen", stride as u64 * h as u64 * 2, U::COPY_DST | U::MAP_READ)?;
                for (k, (tex, aspect)) in [(&t.id_tex, wgpu::TextureAspect::All), (&t.depth_tex, wgpu::TextureAspect::DepthOnly)].into_iter().enumerate() {
                    enc.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: Default::default(), aspect }, wgpu::TexelCopyBufferInfo { buffer: &back, layout: wgpu::TexelCopyBufferLayout { offset: k as u64 * stride as u64 * h as u64, bytes_per_row: Some(stride), rows_per_image: Some(h) } }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
                }
                c.queue.submit([enc.finish()]); out = Some((back, p)); Ok(())
            }); self.targets = keep; r?;
            let Some((back, p)) = out else { return Err(XenError::invalid("nothing was drawn")) };
            let (ids, depth) = c.read(&back, |v| { let rows = |k: usize| v[k * stride as usize * h as usize..].chunks_exact(stride as usize).take(h as usize).flat_map(|r| r[..w as usize * 4].as_chunks::<4>().0); (rows(0).map(|b| u32::from_le_bytes(*b) & 0x7fff_ffff).collect(), rows(1).map(|b| f32::from_le_bytes(*b)).collect()) })?;
            Ok(Seen { width: w, height: h, objects: self.items.iter().map(|i| i.id).collect(), ids, depth, near: p.near, far: p.far, ortho: p.ortho })
        })
    }
}
