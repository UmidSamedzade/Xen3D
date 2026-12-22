//! The preview in a window: drawn and shown on the GPU, without a trip through memory.
use super::{Preview, PreviewOptions, View, e};
use crate::ctx::{Ctx, ctx};
use std::sync::Arc;
use wgpu::{BufferUsages as U, TextureFormat as Tf, TextureUsages as Tu};
use xen_core::{Result, XenError};

const SHADER: &str = "
struct At { origin: vec2f, premultiplied: u32, pad: u32 };
var<immediate> at: At;
@group(0) @binding(0) var layer: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0); }
@fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let c = textureLoad(layer, vec2i(p.xy - at.origin), 0); if at.premultiplied == 1u { return c; } return vec4f(c.rgb * c.a, c.a);
}";

struct Layer { bind: wgpu::BindGroup, /// x, y, width, height from the top left, in pixels.
    rect: [u32; 4], premultiplied: bool }

/// Lays pictures over each other in a target of one format.
struct Stack { c: Arc<Ctx>, layout: wgpu::BindGroupLayout, pipeline: wgpu::RenderPipeline, size: (u32, u32), picture: Option<Layer>, labels: Option<Layer>, ui: Option<Layer> }
impl Stack {
    fn new(c: Arc<Ctx>, format: Tf, size: (u32, u32)) -> Self {
        let sh = c.shader("screen", SHADER);
        let layout = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("layer"), entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None }] });
        let pl = c.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 16 });
        let pipeline = c.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen"), layout: Some(&pl), vertex: wgpu::VertexState { module: &sh, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] }, primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &sh, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }), multiview_mask: None, cache: c.cache.as_ref(),
        });
        c.pipelines_changed();
        Self { c, layout, pipeline, size, picture: None, labels: None, ui: None }
    }
    fn layer(&self, view: &wgpu::TextureView, rect: [u32; 4], premultiplied: bool) -> Layer {
        Layer { bind: self.c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.layout, entries: &[e(0, wgpu::BindingResource::TextureView(view))] }), rect, premultiplied }
    }
    /// A layer from pixels, rows top to bottom.
    fn upload(&self, px: &[u8], rect: [u32; 4], premultiplied: bool) -> Layer {
        let size = wgpu::Extent3d { width: rect[2], height: rect[3], depth_or_array_layers: 1 };
        let t = self.c.device.create_texture(&wgpu::TextureDescriptor { label: Some("layer"), size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: Tf::Rgba8Unorm, usage: Tu::TEXTURE_BINDING | Tu::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
        self.c.queue.write_texture(t.as_image_copy(), px, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(rect[2] * 4), rows_per_image: Some(rect[3]) }, size);
        self.layer(&t.create_view(&Default::default()), rect, premultiplied)
    }

    /// Draws the 3D view and takes in new interface pixels.
    fn update(&mut self, preview: &mut Preview, view: &View, opt: &PreviewOptions, rect: [u32; 4], ui: Option<&[u8]>) -> Result<()> {
        if !Arc::ptr_eq(&preview.c, &self.c) { return Err(XenError::invalid("this Preview and this Screen belong to different GPU devices, as happens after the driver restarts; make both again")); }
        if let Some(px) = ui {
            let want = self.size.0 as usize * self.size.1 as usize * 4;
            if px.len() != want { return Err(XenError::invalid(format!("the interface picture has {} bytes; a window of {} x {} pixels needs {want}", px.len(), self.size.0, self.size.1))); }
            self.ui = Some(self.upload(px, [0, 0, self.size.0, self.size.1], false));
        }
        self.labels = None;
        if rect[2] == 0 || rect[3] == 0 { self.picture = None; return Ok(()); }
        let o = PreviewOptions { width: rect[2], height: rect[3], ..opt.clone() }; let c = self.c.clone(); let mut drawn = None;
        let shown = preview.encode(&c, std::slice::from_ref(view), &o, &mut |t, p, subject, enc| { c.queue.submit([enc.finish()]); drawn = Some((self.layer(&t.out, rect, false), p, subject)); Ok(()) })?;
        let Some((picture, p, subject)) = drawn else { return Ok(()) }; self.picture = Some(picture);
        if o.overlays.bounds || o.overlays.names || o.overlays.ruler {
            // Painting on clear black leaves colours multiplied by their cover.
            let mut px = vec![[0u8; 4]; rect[2] as usize * rect[3] as usize]; preview.annotate(&mut px, (rect[2], rect[3]), &p, subject, &o, &shown);
            let up: Vec<[u8; 4]> = px.chunks_exact(rect[2] as usize).rev().flatten().copied().collect(); self.labels = Some(self.upload(bytemuck::cast_slice(&up), rect, true));
        }
        Ok(())
    }

    fn compose(&self, target: &wgpu::TextureView) -> wgpu::CommandEncoder {
        let mut enc = self.c.device.create_command_encoder(&Default::default());
        let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("screen"), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() });
        r.set_pipeline(&self.pipeline);
        for l in [&self.picture, &self.labels, &self.ui].into_iter().flatten() {
            let [x, y, w, h] = l.rect; if x >= self.size.0 || y >= self.size.1 { continue; }
            r.set_scissor_rect(x, y, w.min(self.size.0 - x), h.min(self.size.1 - y)); r.set_bind_group(0, &l.bind, &[]);
            r.set_immediates(0, bytemuck::bytes_of(&[(x as f32).to_bits(), (y as f32).to_bits(), l.premultiplied as u32, 0])); r.draw(0..3, 0..1);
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

/// A window that shows a `Preview` with an interface drawn over it.
pub struct Screen { stack: Stack, surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration }
impl Screen {
    /// `window`: for example an `Arc<winit::window::Window>`. Sizes are in pixels.
    pub fn new(window: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32) -> Result<Self> {
        let c = ctx()?; let k = c.clone();
        let surface = c.instance.create_surface(window).map_err(|e| XenError::unsupported(format!("drawing into this window ({e}); show read-back pictures from Preview::render instead")))?;
        k.job(move || {
            let caps = surface.get_capabilities(&c.adapter);
            // Our colours are encoded already, so the format must not encode them again.
            let format = [Tf::Bgra8Unorm, Tf::Rgba8Unorm].into_iter().find(|f| caps.formats.contains(f)).ok_or_else(|| XenError::unsupported(format!("drawing into this window with '{}'; show read-back pictures from Preview::render instead", c.info.name)))?;
            let mut config = surface.get_default_config(&c.adapter, width.max(1), height.max(1)).ok_or_else(|| XenError::unsupported("drawing into this window; show read-back pictures from Preview::render instead"))?;
            config.format = format; config.view_formats = vec![]; config.present_mode = wgpu::PresentMode::AutoVsync; config.desired_maximum_frame_latency = 1;
            if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) { config.alpha_mode = wgpu::CompositeAlphaMode::Opaque; }
            surface.configure(&c.device, &config);
            Ok(Self { stack: Stack::new(c, format, (config.width, config.height)), surface, config })
        })
    }
    /// The interface picture is dropped: give a new one with the next `present`. A size of 0, as minimised windows have, is ignored.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 || (width, height) == self.stack.size { return Ok(()); }
        let c = self.stack.c.clone(); let max = c.limits.max_texture_dimension_2d;
        if width > max || height > max { return Err(XenError::invalid(format!("a window of {width} x {height} pixels is not possible; each side can be at most {max}"))); }
        c.job(|| { (self.config.width, self.config.height) = (width, height); self.surface.configure(&c.device, &self.config); self.stack.size = (width, height); self.stack.ui = None; Ok(()) })
    }
    /// Draws `view` into `rect` (x, y, width, height from the top left) and the interface over it, then shows both at the next refresh.
    /// `ui`: RGBA with straight alpha, the window's size, rows top to bottom; `None` keeps the last one.
    /// The width and height in `opt` are not used. Nothing is shown while the window is covered or minimised.
    pub fn present(&mut self, preview: &mut Preview, view: &View, opt: &PreviewOptions, rect: [u32; 4], ui: Option<&[u8]>) -> Result<()> {
        use wgpu::CurrentSurfaceTexture as T; let c = self.stack.c.clone();
        c.job(|| {
            self.stack.update(preview, view, opt, rect, ui)?;
            for again in [true, false] {
                let (t, stale) = match self.surface.get_current_texture() {
                    T::Success(t) => (t, false), T::Suboptimal(t) => (t, true), T::Timeout | T::Occluded => return Ok(()),
                    T::Outdated | T::Lost if again => { self.surface.configure(&c.device, &self.config); continue; }
                    x => return Err(XenError::invalid(format!("the window's surface was lost ({x:?}); make a new Screen"))),
                };
                c.queue.submit([self.stack.compose(&t.texture.create_view(&Default::default())).finish()]); c.queue.present(t);
                if stale { self.surface.configure(&c.device, &self.config); } return Ok(());
            }
            Ok(())
        })
    }
    /// What the last `present` showed: RGBA, the window's size, rows top to bottom.
    pub fn read_back(&self) -> Result<Vec<u8>> { let c = self.stack.c.clone(); c.job(|| self.stack.read_back(self.config.format)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::{Axis, Overlays};
    use crate::common::*;
    use xen_core::{Mat4, Vec3};

    fn scene() -> xen_core::EvalScene { let mut b = Builder::new(); b.add(cube(Vec3::ONE), None, Mat4::IDENTITY); b.build() }
    #[test]
    fn layers_land_where_asked() {
        let s = scene(); let mut p = Preview::new(&s).unwrap(); let c = p.c.clone(); let (w, h) = (300u32, 200u32); let rect = [40, 20, 160, 120];
        let o = PreviewOptions { width: 160, height: 120, view: View::Axis(Axis::Front), overlays: Overlays { ruler: true, bounds: true, ..Default::default() }, ..Default::default() };
        let want = p.render(std::slice::from_ref(&o.view), &o).unwrap().remove(0);
        let mut ui = vec![0u8; (w * h * 4) as usize]; for i in 0..50 { ui[i * 4..][..4].copy_from_slice(&[200, 100, 0, 128]); } let k = ((25 * w + 60) * 4) as usize; ui[k..k + 4].copy_from_slice(&[0, 255, 0, 255]);
        for format in [Tf::Bgra8Unorm, Tf::Rgba8Unorm] {
            let got = c.job(|| { let mut st = Stack::new(c.clone(), format, (w, h)); st.update(&mut p, &o.view, &o, rect, Some(&ui))?; st.read_back(format) }).unwrap(); let at = |x: u32, y: u32| &got[((y * w + x) * 4) as usize..][..4];
            assert_eq!(at(60, 25), [0, 255, 0, 255]); assert_eq!(at(250, 100), [0, 0, 0, 255]); assert!(at(10, 0).iter().zip([100u8, 50, 0]).all(|(a, b)| a.abs_diff(b) <= 1));
            for y in 0..120 { for x in 0..160 { if (x, y) == (20, 5) { continue; } let (a, b) = (at(x + 40, y + 20), want[((119 - y) * 160 + x) as usize]); assert!((0..3).all(|i| a[i].abs_diff(b[i]) <= 3), "{x} {y}: {a:?} {b:?}"); } }
        }
    }
    #[test]
    fn a_view_may_leave_the_window() {
        let mut p = Preview::new(&scene()).unwrap(); let c = p.c.clone(); let mut st = Stack::new(c.clone(), Tf::Rgba8Unorm, (64, 64)); let (o, v) = (PreviewOptions::default(), View::Axis(Axis::Front));
        for r in [[50, 50, 100, 100], [100, 0, 10, 10], [0, 0, 0, 0]] { c.job(|| { st.update(&mut p, &v, &o, r, None)?; st.read_back(Tf::Rgba8Unorm) }).unwrap(); }
        assert!(c.job(|| st.update(&mut p, &v, &o, [0, 0, 64, 64], Some(&[0; 12]))).is_err());
    }
    #[test]
    fn an_updated_preview_draws_as_a_new_one() {
        let make = |x: f32, extra: bool| { let mut b = Builder::new(); b.add(cube(Vec3::ONE), None, Mat4::from_translation(Vec3::X * x)); if extra { b.add(sphere(24, 12, 0.6), None, Mat4::from_translation(Vec3::Y)); } b.build() };
        let (a, mut b) = (make(0.0, false), make(1.5, true)); b.instances[0].mesh = a.instances[0].mesh.clone();
        let o = PreviewOptions { width: 200, height: 150, view: View::Orbit { azimuth: 30.0, elevation: 20.0, ortho: false }, overlays: Overlays { wire: true, ..Default::default() }, ..Default::default() }; let v = [o.view.clone()];
        let mut p = Preview::new(&a).unwrap(); p.render(&v, &o).unwrap(); let kept = p.meshes[0].verts.clone().unwrap(); p.update(&b).unwrap(); assert_eq!(p.meshes[0].verts, Some(kept)); assert!(p.meshes[0].edges.is_some());
        assert!(p.render(&v, &o).unwrap() == Preview::new(&b).unwrap().render(&v, &o).unwrap());
    }
}
