//! The preview in a window: drawn and shown on the GPU, without a trip through memory.
use super::{Preview, PreviewOptions, View, e};
use crate::ctx::{Ctx, ctx};
use bytemuck::{Pod, Zeroable};
use std::{collections::HashMap, sync::Arc};
use wgpu::{BufferUsages as U, TextureFormat as Tf, TextureUsages as Tu};
use xen_core::{Result, XenError};

const SHADER: &str = "
struct At { size: vec2f, origin: vec2f };
var<immediate> at: At;
@group(0) @binding(0) var layer: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0); }
@fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f { let c = textureLoad(layer, vec2i(p.xy - at.origin), 0); return vec4f(c.rgb * c.a, c.a); }
struct P { @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) color: vec4f };
@vertex fn vs_ui(@location(0) p: vec2f, @location(1) uv: vec2f, @location(2) c: vec4f) -> P { return P(vec4f(p.x / at.size.x * 2.0 - 1.0, 1.0 - p.y / at.size.y * 2.0, 0.0, 1.0), uv, c); }
@fragment fn fs_ui(p: P) -> @location(0) vec4f { return p.color * textureSample(layer, samp, p.uv); }";

/// A corner of the interface: its place, its place in the picture (0 to 1), and an sRGB colour multiplied by its cover.
#[repr(C)] #[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct UiPoint { pub at: [f32; 2], pub uv: [f32; 2], pub color: [u8; 4] }
/// Triangles that show one picture. `clip`: left, top, right, bottom in pixels; places are in units of `Ui::scale` pixels.
pub struct UiMesh<'a> { pub clip: [f32; 4], pub indices: &'a [u32], pub points: &'a [UiPoint], pub picture: u64 }
/// A new picture, or with `at` a part of one there already. RGBA, colours multiplied by their cover, rows top to bottom.
pub struct UiPicture<'a> { pub id: u64, pub size: [u32; 2], pub at: Option<[u32; 2]>, pub pixels: &'a [u8], pub smooth: bool }
/// An interface to lay over the 3D view.
#[derive(Default)]
pub struct Ui<'a> { pub scale: f32, pub meshes: Vec<UiMesh<'a>>, pub pictures: Vec<UiPicture<'a>>, /// Pictures no longer needed after this frame.
    pub drop: Vec<u64> }

struct Drawn { clip: [u32; 4], from: u32, count: u32, base: i32, picture: u64 }
/// The 3D view and the interface in a target of one format.
struct Stack { c: Arc<Ctx>, layout: wgpu::BindGroupLayout, layer: wgpu::RenderPipeline, ui: wgpu::RenderPipeline, smooth: wgpu::Sampler, sharp: wgpu::Sampler, size: (u32, u32), picture: Option<(wgpu::BindGroup, [u32; 4])>, pictures: HashMap<u64, (wgpu::Texture, wgpu::BindGroup)>, points: Option<wgpu::Buffer>, indices: Option<wgpu::Buffer>, drawn: Vec<Drawn>, scale: f32 }
impl Stack {
    fn new(c: Arc<Ctx>, format: Tf, size: (u32, u32)) -> Self {
        use wgpu::{ShaderStages as S, VertexFormat as F}; let sh = c.shader("screen", SHADER); let l = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: S::FRAGMENT, ty, count: None };
        let layout = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("layer"), entries: &[l(0, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }), l(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering))] });
        let pl = c.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 16 });
        let at = |offset, shader_location, format| wgpu::VertexAttribute { format, offset, shader_location }; let points = [at(0, 0, F::Float32x2), at(8, 1, F::Float32x2), at(16, 2, F::Unorm8x4)];
        let make = |label, vs, fs, buffers: &[Option<wgpu::VertexBufferLayout>]| c.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label), layout: Some(&pl), vertex: wgpu::VertexState { module: &sh, entry_point: Some(vs), compilation_options: Default::default(), buffers }, primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &sh, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }), multiview_mask: None, cache: c.cache.as_ref(),
        });
        let (layer, ui) = (make("screen", "vs", "fs", &[]), make("interface", "vs_ui", "fs_ui", &[Some(wgpu::VertexBufferLayout { array_stride: 20, step_mode: wgpu::VertexStepMode::Vertex, attributes: &points })]));
        let sampler = |f, m| c.device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: f, min_filter: f, mipmap_filter: m, ..Default::default() }); let (smooth, sharp) = (sampler(wgpu::FilterMode::Linear, wgpu::MipmapFilterMode::Linear), sampler(wgpu::FilterMode::Nearest, wgpu::MipmapFilterMode::Nearest));
        c.pipelines_changed();
        Self { c, layout, layer, ui, smooth, sharp, size, picture: None, pictures: HashMap::new(), points: None, indices: None, drawn: vec![], scale: 1.0 }
    }
    fn bind(&self, view: &wgpu::TextureView, smooth: bool) -> wgpu::BindGroup { self.c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.layout, entries: &[e(0, wgpu::BindingResource::TextureView(view)), e(1, wgpu::BindingResource::Sampler(if smooth { &self.smooth } else { &self.sharp }))] }) }

    /// Draws the 3D view, unless `view` is None: then the last one stays (or nothing, for an empty `rect`).
    fn update(&mut self, view: Option<(&mut Preview, &View, &PreviewOptions)>, rect: [u32; 4]) -> Result<()> {
        if rect[2] == 0 || rect[3] == 0 { self.picture = None; return Ok(()); }
        let Some((preview, view, opt)) = view else { if self.picture.as_ref().is_some_and(|p| p.1 != rect) { self.picture = None; } return Ok(()) };
        if !Arc::ptr_eq(&preview.c, &self.c) { return Err(XenError::invalid("this Preview and this Screen belong to different GPU devices, as happens after the driver restarts; make both again")); }
        let o = PreviewOptions { width: rect[2], height: rect[3], ..opt.clone() }; let c = self.c.clone(); let mut drawn = None;
        preview.encode(&c, std::slice::from_ref(view), &o, &mut |t, _, _, enc| { c.queue.submit([enc.finish()]); drawn = Some((self.bind(&t.out, false), rect)); Ok(()) })?;
        self.picture = drawn; Ok(())
    }
    /// Shows pixels in place of the 3D view: RGBA, rows top to bottom.
    fn show(&mut self, pixels: &[u8], rect: [u32; 4]) -> Result<()> { let t = self.upload(&UiPicture { id: 0, size: [rect[2], rect[3]], at: None, pixels, smooth: false })?; let b = self.bind(&t.create_view(&Default::default()), false); self.picture = Some((b, rect)); Ok(()) }
    fn upload(&self, p: &UiPicture) -> Result<wgpu::Texture> {
        let [w, h] = p.size; if p.pixels.len() != w as usize * h as usize * 4 || w == 0 || h == 0 { return Err(XenError::invalid(format!("a picture of {w} x {h} pixels cannot have {} bytes", p.pixels.len()))); }
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }; let old = p.at.and_then(|_| self.pictures.get(&p.id)); if let (Some([x, y]), Some((t, _))) = (p.at, old) && (x + w > t.width() || y + h > t.height()) { return Err(XenError::invalid("a part of an interface picture lies outside it")); }
        let t = match old { Some((t, _)) => t.clone(), None => self.c.device.create_texture(&wgpu::TextureDescriptor { label: Some("layer"), size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: Tf::Rgba8Unorm, usage: Tu::TEXTURE_BINDING | Tu::COPY_DST, view_formats: &[], texture_binding_view_dimension: None }) };
        let [x, y] = if old.is_some() { p.at.unwrap_or_default() } else { [0, 0] };
        self.c.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All }, p.pixels, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) }, size); Ok(t)
    }
    fn interface(&mut self, ui: &Ui) -> Result<()> {
        for p in &ui.pictures { let t = self.upload(p)?; if p.at.is_none() || !self.pictures.contains_key(&p.id) { let b = self.bind(&t.create_view(&Default::default()), p.smooth); self.pictures.insert(p.id, (t, b)); } }
        let (mut points, mut indices): (Vec<UiPoint>, Vec<u32>) = (vec![], vec![]); self.drawn.clear(); self.scale = if ui.scale > 0.0 { ui.scale } else { 1.0 };
        for m in &ui.meshes {
            let k = [m.clip[0], m.clip[1], m.clip[2], m.clip[3]].map(|v| v.round().max(0.0) as u32); let (x1, y1) = (k[2].min(self.size.0), k[3].min(self.size.1)); if x1 <= k[0] || y1 <= k[1] || m.indices.is_empty() { continue; }
            if m.indices.iter().any(|i| *i as usize >= m.points.len()) { return Err(XenError::invalid("an interface triangle has a corner that does not exist")); }
            self.drawn.push(Drawn { clip: [k[0], k[1], x1 - k[0], y1 - k[1]], from: indices.len() as u32, count: m.indices.len() as u32, base: points.len() as i32, picture: m.picture }); points.extend_from_slice(m.points); indices.extend_from_slice(m.indices);
        }
        for (slot, bytes, usage) in [(&mut self.points, bytemuck::cast_slice::<_, u8>(&points), U::VERTEX), (&mut self.indices, bytemuck::cast_slice(&indices), U::INDEX)] {
            if bytes.is_empty() { continue; } let n = bytes.len() as u64; if slot.as_ref().is_none_or(|b| b.size() < n) { *slot = Some(self.c.empty("interface", n.next_power_of_two().max(1 << 16), usage | U::COPY_DST)?); } if let Some(b) = slot { self.c.queue.write_buffer(b, 0, bytes); }
        }
        Ok(())
    }

    fn compose(&self, target: &wgpu::TextureView) -> wgpu::CommandEncoder {
        let mut enc = self.c.device.create_command_encoder(&Default::default());
        let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("screen"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() });
        let (w, h) = self.size;
        if let Some((b, [x, y, pw, ph])) = &self.picture && *x < w && *y < h {
            r.set_pipeline(&self.layer); r.set_scissor_rect(*x, *y, (*pw).min(w - x), (*ph).min(h - y)); r.set_bind_group(0, b, &[]); r.set_immediates(0, bytemuck::bytes_of(&[w as f32, h as f32, *x as f32, *y as f32])); r.draw(0..3, 0..1);
        }
        if let (Some(p), Some(i)) = (&self.points, &self.indices) {
            r.set_pipeline(&self.ui); r.set_vertex_buffer(0, p.slice(..)); r.set_index_buffer(i.slice(..), wgpu::IndexFormat::Uint32); r.set_immediates(0, bytemuck::bytes_of(&[w as f32 / self.scale, h as f32 / self.scale, 0.0, 0.0]));
            for d in &self.drawn { let Some((_, b)) = self.pictures.get(&d.picture) else { continue }; let [x, y, cw, ch] = d.clip; if x >= w || y >= h { continue; } r.set_scissor_rect(x, y, cw.min(w - x), ch.min(h - y)); r.set_bind_group(0, b, &[]); r.draw_indexed(d.from..d.from + d.count, d.base, 0..1); }
        }
        drop(r); enc
    }
    /// The same layers as RGBA, rows top to bottom.
    fn read_back(&self, format: Tf) -> Result<Vec<u8>> {
        let (w, h) = self.size; let c = &self.c; let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }; let stride = (w * 4).next_multiple_of(256);
        let t = c.device.create_texture(&wgpu::TextureDescriptor { label: Some("screen copy"), size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: Tu::RENDER_ATTACHMENT | Tu::COPY_SRC, view_formats: &[], texture_binding_view_dimension: None });
        let mut enc = self.compose(&t.create_view(&Default::default())); let back = c.empty("screen copy", stride as u64 * h as u64, U::COPY_DST | U::MAP_READ)?;
        enc.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &back, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(h) } }, size);
        c.queue.submit([enc.finish()]);
        let swap = format == Tf::Bgra8Unorm;
        c.read(&back, |v| { let mut out = Vec::with_capacity((w * h * 4) as usize); for row in v.chunks_exact(stride as usize) { out.extend_from_slice(&row[..w as usize * 4]); } if swap { for p in out.as_chunks_mut::<4>().0 { p.swap(0, 2); } } out })
    }
}

/// A window that shows a `Preview` with an interface drawn over it; or no window, for pictures of one.
pub struct Screen { stack: Stack, surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>, format: Tf }
impl Screen {
    /// `window`: for example an `Arc<winit::window::Window>`. Sizes are in pixels.
    pub fn new(window: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32) -> Result<Self> {
        let c = ctx()?; let k = c.clone();
        let surface = c.instance.create_surface(window).map_err(|e| XenError::unsupported(format!("drawing into this window ({e}); show read-back pictures of Screen::hidden instead")))?;
        k.job(move || {
            let caps = surface.get_capabilities(&c.adapter);
            // Our colours are encoded already, so the format must not encode them again.
            let format = [Tf::Bgra8Unorm, Tf::Rgba8Unorm].into_iter().find(|f| caps.formats.contains(f)).ok_or_else(|| XenError::unsupported(format!("drawing into this window with '{}'; show read-back pictures of Screen::hidden instead", c.info.name)))?;
            let mut config = surface.get_default_config(&c.adapter, width.max(1), height.max(1)).ok_or_else(|| XenError::unsupported("drawing into this window; show read-back pictures of Screen::hidden instead"))?;
            config.format = format; config.view_formats = vec![]; config.present_mode = wgpu::PresentMode::AutoVsync; config.desired_maximum_frame_latency = 1;
            if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) { config.alpha_mode = wgpu::CompositeAlphaMode::Opaque; }
            surface.configure(&c.device, &config);
            Ok(Self { stack: Stack::new(c, format, (config.width, config.height)), surface: Some((surface, config)), format })
        })
    }
    /// Without a window: `present` draws, `read_back` gives the picture.
    pub fn hidden(width: u32, height: u32) -> Result<Self> { let c = ctx()?; let k = c.clone(); k.job(move || Ok(Self { stack: Stack::new(c, Tf::Rgba8Unorm, (width.max(1), height.max(1))), surface: None, format: Tf::Rgba8Unorm })) }
    /// A size of 0, as minimised windows have, is ignored.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 || (width, height) == self.stack.size { return Ok(()); }
        let c = self.stack.c.clone(); let max = c.limits.max_texture_dimension_2d;
        if width > max || height > max { return Err(XenError::invalid(format!("a window of {width} x {height} pixels is not possible; each side can be at most {max}"))); }
        c.job(|| { if let Some((s, k)) = &mut self.surface { (k.width, k.height) = (width, height); s.configure(&c.device, k); } self.stack.size = (width, height); Ok(()) })
    }
    /// The largest side of a picture.
    pub fn most(&self) -> u32 { self.stack.c.limits.max_texture_dimension_2d }
    /// Puts pixels (RGBA, rows top to bottom) where the 3D view goes, for the next `present` without one.
    pub fn show(&mut self, pixels: &[u8], rect: [u32; 4]) -> Result<()> { let c = self.stack.c.clone(); c.job(|| self.stack.show(pixels, rect)) }
    /// Draws a view into `rect` (x, y, width, height from the top left) and the interface over it, then shows both at the next refresh.
    /// Without a view the last one stays. The width and height in the options are not used. Nothing is shown while the window is covered or minimised.
    pub fn present(&mut self, view: Option<(&mut Preview, &View, &PreviewOptions)>, rect: [u32; 4], ui: &Ui) -> Result<()> {
        use wgpu::CurrentSurfaceTexture as T; let c = self.stack.c.clone();
        c.job(|| {
            self.stack.update(view, rect)?; self.stack.interface(ui)?;
            if let Some((surface, config)) = &self.surface { for again in [true, false] {
                let (t, stale) = match surface.get_current_texture() {
                    T::Success(t) => (t, false), T::Suboptimal(t) => (t, true), T::Timeout | T::Occluded => break,
                    T::Outdated | T::Lost if again => { surface.configure(&c.device, config); continue; }
                    x => return Err(XenError::invalid(format!("the window's surface was lost ({x:?}); make a new Screen"))),
                };
                c.queue.submit([self.stack.compose(&t.texture.create_view(&Default::default())).finish()]); c.queue.present(t);
                if stale { surface.configure(&c.device, config); } break;
            } }
            for p in &ui.drop { self.stack.pictures.remove(p); }
            Ok(())
        })
    }
    /// What the last `present` showed: RGBA, the window's size, rows top to bottom.
    pub fn read_back(&self) -> Result<Vec<u8>> { let c = self.stack.c.clone(); c.job(|| self.stack.read_back(self.format)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::{Axis, Marks, Overlays, Shape};
    use crate::common::*;
    use xen_core::{Mat4, Vec3};

    fn scene() -> xen_core::EvalScene { let mut b = Builder::new(); b.add(cube(Vec3::ONE), None, Mat4::IDENTITY); b.build() }
    fn quad(a: [f32; 2], b: [f32; 2], color: [u8; 4]) -> Vec<UiPoint> { [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]].map(|at| UiPoint { at, uv: [0.5, 0.5], color }).to_vec() }
    #[test]
    fn layers_land_where_asked() {
        let s = scene(); let mut p = Preview::new(&s).unwrap(); let (w, h) = (300u32, 200u32); let rect = [40, 20, 160, 120];
        let o = PreviewOptions { width: 160, height: 120, view: View::Axis(Axis::Front), overlays: Overlays { wire: true, ..Default::default() }, ..Default::default() };
        let want = p.render(std::slice::from_ref(&o.view), &o).unwrap().remove(0);
        // Half cover over black in the corner, and a solid green square in the view; places count in units of two pixels.
        let (a, b) = (quad([0.0, 0.0], [10.0, 5.0], [100, 50, 0, 128]), quad([30.0, 12.0], [32.0, 14.0], [0, 255, 0, 255])); let i = [0, 1, 2, 0, 2, 3]; let white = [255u8; 16];
        let ui = Ui { scale: 2.0, pictures: vec![UiPicture { id: 7, size: [2, 2], at: None, pixels: &white, smooth: true }], meshes: vec![UiMesh { clip: [0.0, 0.0, 12.0, 300.0], indices: &i, points: &a, picture: 7 }, UiMesh { clip: [0.0, 0.0, 300.0, 200.0], indices: &i, points: &b, picture: 7 }], drop: vec![] };
        for format in [Tf::Bgra8Unorm, Tf::Rgba8Unorm] {
            let c = p.c.clone(); let got = c.job(|| { let mut st = Stack::new(c.clone(), format, (w, h)); st.update(Some((&mut p, &o.view, &o)), rect)?; st.interface(&ui)?; st.read_back(format) }).unwrap(); let at = |x: u32, y: u32| &got[((y * w + x) * 4) as usize..][..4];
            assert_eq!(at(61, 25), [0, 255, 0, 255]); assert_eq!(at(250, 100), [0, 0, 0, 255]); assert_eq!(at(5, 5)[..3], [100, 50, 0]); assert_eq!(at(14, 5)[..3], [0, 0, 0], "clipped");
            for y in 0..120 { for x in 0..160 { if (18..26).contains(&x) && (2..10).contains(&y) { continue; } let (a, b) = (at(x + 40, y + 20), want[((119 - y) * 160 + x) as usize]); assert!((0..3).all(|i| a[i].abs_diff(b[i]) <= 1), "{x} {y}: {a:?} {b:?}"); } }
        }
    }
    #[test]
    fn a_view_may_leave_the_window() {
        let mut p = Preview::new(&scene()).unwrap(); let mut s = Screen::hidden(64, 64).unwrap(); let (o, v) = (PreviewOptions::default(), View::Axis(Axis::Front));
        for r in [[50, 50, 100, 100], [100, 0, 10, 10], [0, 0, 0, 0]] { s.present(Some((&mut p, &v, &o)), r, &Ui::default()).unwrap(); s.read_back().unwrap(); }
        assert!(s.show(&[0; 12], [0, 0, 64, 64]).is_err()); s.show(&[9; 16], [3, 4, 2, 2]).unwrap(); s.present(None, [3, 4, 2, 2], &Ui::default()).unwrap(); let g = s.read_back().unwrap(); assert_eq!((g[(4 * 64 + 3) * 4], g[(4 * 64 + 5) * 4]), (0, 0)); // 9 of 255 cover of 9 is nothing
    }
    #[test]
    fn an_updated_preview_draws_as_a_new_one() {
        let make = |x: f32, extra: bool| { let mut b = Builder::new(); b.add(cube(Vec3::ONE), None, Mat4::from_translation(Vec3::X * x)); if extra { b.add(sphere(24, 12, 0.6), None, Mat4::from_translation(Vec3::Y)); } b.build() };
        let (a, mut b) = (make(0.0, false), make(1.5, true)); b.instances[0].mesh = a.instances[0].mesh.clone();
        let o = PreviewOptions { width: 200, height: 150, view: View::Orbit { azimuth: 30.0, elevation: 20.0, ortho: false }, overlays: Overlays { wire: true, ..Default::default() }, ..Default::default() }; let v = [o.view.clone()];
        let mut p = Preview::new(&a).unwrap(); p.render(&v, &o).unwrap(); let kept = p.meshes[0].verts.clone().unwrap(); p.update(&b).unwrap(); assert_eq!(p.meshes[0].verts, Some(kept)); assert!(p.meshes[0].edges.is_some());
        assert!(p.render(&v, &o).unwrap() == Preview::new(&b).unwrap().render(&v, &o).unwrap());
        // Skipping what is out of sight changes nothing one can see.
        let close = [View::Free { matrix: Mat4::from_translation(Vec3::new(1.5, 0.2, 3.0)), size: 12.0, ortho: false }]; let live = PreviewOptions { live: true, ..o.clone() }; assert!(p.render(&close, &o).unwrap() == p.render(&close, &live).unwrap());
    }
    #[test]
    fn marks_and_outlines_show_where_they_are() {
        // A unit cube seen from the front, 40 pixels a metre.
        let s = scene(); let id = s.instances[0].object; let mut p = Preview::new(&s).unwrap(); let v = [View::Free { matrix: Mat4::from_translation(Vec3::new(0.0, -5.0, 0.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), size: 3.0, ortho: true }];
        let o = PreviewOptions { width: 160, height: 120, outline: false, cavity: 0.0, ..Default::default() }; let at = |k: &Vec<[u8; 4]>, x: usize, y: usize| k[(119 - y) * 160 + x]; let plain = p.render(&v, &o).unwrap().remove(0);
        let half = s.instances[0].mesh.bounds().unwrap().1.x; let edge = 80 + (half * 40.0) as usize;
        let k = p.render(&v, &PreviewOptions { chosen: vec![(id, true)], ..o.clone() }).unwrap().remove(0); let e = at(&k, edge, 60); assert!(e[0] > 200 && e[0] > e[2] + 80, "an orange border: {e:?}"); assert_eq!(at(&k, 80, 60), at(&plain, 80, 60)); assert_eq!(at(&k, 5, 5), at(&plain, 5, 5));
        // Inside the cube: hidden, unless in front of everything.
        for front in [false, true] { let mut m = Marks::default(); let q = |x: f32, z: f32| (Vec3::new(x, 0.0, z), [0, 255, 0, 255]); m.layer(Shape::Discs(9.0), front, 0.0).push(q(0.0, 0.0)); m.layer(Shape::Lines(3.0), front, 0.0).extend([q(-1.5, 1.2), q(1.5, 1.2)]); m.layer(Shape::Lit, front, 0.0).extend([q(-1.8, -1.3), q(-1.0, -1.3), q(-1.4, -0.9)]);
            let k = p.render(&v, &PreviewOptions { marks: Some(m.into()), ..o.clone() }).unwrap().remove(0); let green = |p: [u8; 4]| p[1] > 120 && p[0] < 90; assert_eq!(green(at(&k, 80, 60)), front); assert!(green(at(&k, 80, 12)), "{:?}", at(&k, 80, 12)); assert!(green(at(&k, 24, 108)), "{:?}", at(&k, 24, 108)); }
        let k = p.render(&v, &PreviewOptions { floor: true, ..o.clone() }).unwrap().remove(0); assert!(at(&k, 30, 60)[0] > at(&plain, 30, 60)[0] + 30, "the X axis runs beside the cube: {:?}", at(&k, 30, 60)); assert_eq!(at(&k, 80, 60), at(&plain, 80, 60));
        let seen = p.seen(&v[0], &o).unwrap(); assert_eq!((seen.object(80, 60), seen.object(3, 3)), (Some(id), None)); assert!((seen.distance(80, 60) - (5.0 - half)).abs() < 0.02 && seen.distance(3, 3).is_infinite(), "{}", seen.distance(80, 60));
    }
}
