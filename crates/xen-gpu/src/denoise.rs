//! The denoiser of `xen_render::denoise` on the GPU: the same filter, same result. OpenImageDenoise is used instead when its library is at hand.
use crate::ctx::{Ctx, ctx};
use glam::Vec3;
use rayon::prelude::*;
use wgpu::{BufferUsages as U, ComputePass, ComputePipeline};
use xen_core::{Result, XenError};
use xen_render::{Frame, Pass, film::Guides, oidn};

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Go { mode: u32, w: u32, h: u32, a: u32, b: u32, c: u32, d: u32, to: u32, radius: u32, patch: u32, first: u32, k: f32 }

// Planes. The first four are where `gather` looks for the guides.
const ALBEDO: u32 = 0; const ALBEDO_VAR: u32 = 1; const NORMAL: u32 = 2; const NORMAL_VAR: u32 = 3; const LIGHT: u32 = 4; const HALF: u32 = 5; const VAR: u32 = 7; const D: u32 = 8; const D2: u32 = 9; const SUM: u32 = 10; const TRY: u32 = 11; const ERR: u32 = 15; const T: u32 = 11; const CALM: u32 = 16; const BASE: u32 = 18; const ONE: u32 = 19;
const PLANES: u32 = 21;
/// Rows beyond a strip that its result can depend on.
const REACH: usize = 40;

/// Cleans the combined pass. The frame must have been rendered with `denoise`, which keeps the guides this needs.
pub fn denoise(f: &mut Frame) -> Result<()> {
    if oidn::has_library() { return xen_render::denoise(f); }
    let start = std::time::Instant::now(); let c = ctx()?; let g = f.guides.take().ok_or_else(|| XenError::invalid("this frame has no denoising data: render it with denoise = true"))?;
    let (w, h) = (f.width as usize, f.height as usize); let px = f.passes.get_mut(&Pass::Combined).ok_or_else(|| XenError::invalid("the frame has no combined pass"))?; if g.a.len() != w * h || px.len() != w * h { return Err(XenError::invalid("the denoising data does not fit the frame")); }
    c.job(|| strips(&c, w, h, None, |e, lo, hi, y, top| { let o = e.run(&From::Frame(&g), w, lo, hi)?; px[y * w..top * w].par_iter_mut().zip(&o[(y - lo) * w..]).for_each(|(p, o)| if o[..3].iter().all(|x| x.is_finite()) { for k in 0..3 { p[k] = o[k].max(0.0); } }); Ok(()) }))?;
    f.stats.denoiser = Some("xen"); f.stats.denoise = start.elapsed(); Ok(())
}

/// The finished picture from film sums that are still on the GPU. Call it inside a job.
pub fn of_film(c: &Ctx, core: &wgpu::Buffer, guides: &wgpu::Buffer, w: usize, h: usize, exposure: f32) -> Result<Vec<[f32; 4]>> {
    let mut out = Vec::with_capacity(w * h); strips(c, w, h, Some([core, guides]), |e, lo, hi, y, top| { let o = e.run(&From::Film(exposure), w, lo, hi)?; if (lo, hi) == (y, top) && out.is_empty() { out = o; } else { out.extend_from_slice(&o[(y - lo) * w..(top - lo) * w]); } Ok(()) })?; Ok(out)
}
/// Pictures too large for one buffer are done in strips that overlap by the filter's reach: `f` gets the rows to work on and those to keep.
fn strips(c: &Ctx, w: usize, h: usize, film: Option<[&wgpu::Buffer; 2]>, mut f: impl FnMut(&Filter, usize, usize, usize, usize) -> Result<()>) -> Result<()> {
    let (total, free) = c.memory(); let most = c.limits.max_storage_buffer_binding_size.min(c.limits.max_buffer_size).min(if total == 0 { 1 << 30 } else { free.saturating_sub(256 << 20) * 3 / 4 }) / (PLANES as u64 * 16 * w as u64); let rows = (most as usize).min(h);
    if rows < h && rows < REACH * 3 { c.need(PLANES as u64 * 16 * (w * REACH * 3) as u64, "denoising")?; return Err(XenError::invalid("the picture is too wide to denoise on this GPU; use the CPU renderer")); }
    let step = if rows == h { h } else { rows - 2 * REACH }; let e = Filter::new(c, w, rows, film)?; let mut y = 0; while y < h { let top = (y + step).min(h); f(&e, y.saturating_sub(REACH), (top + REACH).min(h), y, top)?; y = top; } Ok(())
}

/// Where the halves of the noisy picture and its guides come from; the film with its exposure.
enum From<'a> { Frame(&'a Guides), Film(f32) }
struct Filter<'a> { c: &'a Ctx, px: wgpu::Buffer, back: wgpu::Buffer, group: wgpu::BindGroup, pipes: [ComputePipeline; 5] }
impl<'a> Filter<'a> {
    fn new(c: &'a Ctx, w: usize, h: usize, film: Option<[&wgpu::Buffer; 2]>) -> Result<Self> {
        let n = (w * h) as u64 * 16; let px = c.empty("denoising", n * PLANES as u64, U::STORAGE | U::COPY_DST | U::COPY_SRC)?; let back = c.empty("denoised", n, U::MAP_READ | U::COPY_DST)?;
        let layout = c.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("denoising"), entries: &[0, 1, 2].map(|binding| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }, count: None }) });
        let none = [c.empty("no film", 256, U::STORAGE)?, c.empty("no guides", 256, U::STORAGE)?]; let [core, guides] = film.unwrap_or([&none[0], &none[1]]);
        let group = c.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("denoising"), layout: &layout, entries: &[&px, core, guides].iter().enumerate().map(|(k, b)| wgpu::BindGroupEntry { binding: k as u32, resource: b.as_entire_binding() }).collect::<Vec<_>>() });
        let pl = c.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("denoising"), bind_group_layouts: &[Some(&layout)], immediate_size: 48 }); let mut parts = include_str!("denoise.wgsl").split("//#"); let head = parts.next().unwrap_or(""); let parts: Vec<&str> = parts.collect();
        let pipes: Vec<ComputePipeline> = parts.par_iter().map(|p| { let (name, code) = p.split_once('\n').unwrap_or((p, "")); c.kernel(name, &format!("{head}{code}"), &pl) }).collect(); c.check()?;
        Ok(Self { c, px, back, group, pipes: pipes.try_into().map_err(|_| XenError::invalid("the denoiser has five kernels"))? })
    }
    fn run(&self, from: &From, w: usize, lo: usize, hi: usize) -> Result<Vec<[f32; 4]>> {
        let (n, h) = (w * (hi - lo), (hi - lo) as u32); let part = lo * w..hi * w;
        let put = |plane: u32, f: &(dyn Fn(usize) -> Vec3 + Sync)| { let v: Vec<[f32; 4]> = part.clone().into_par_iter().map(|i| f(i).extend(0.0).to_array()).collect(); self.c.queue.write_buffer(&self.px, plane as u64 * n as u64 * 16, bytemuck::cast_slice(&v)); };
        let go = Go { w: w as u32, h, ..Default::default() }; let pass = |f: &dyn Fn(&mut ComputePass)| { let mut e = self.c.device.create_command_encoder(&Default::default()); { let mut q = e.begin_compute_pass(&Default::default()); q.set_bind_group(0, &self.group, &[]); f(&mut q); } self.c.queue.submit([e.finish()]); };
        let on = |q: &mut ComputePass, k: usize, g: Go| { q.set_pipeline(&self.pipes[k]); q.set_immediates(0, bytemuck::bytes_of(&g)); q.dispatch_workgroups(g.w.div_ceil(8), g.h.div_ceil(8), 1); };
        let point = |q: &mut ComputePass, mode, a, b, c, to| on(q, 0, Go { mode, a, b, c, to, ..go }); let blur = |q: &mut ComputePass, a, r, to| { on(q, 1, Go { a, to: D2, patch: r, ..go }); on(q, 1, Go { mode: 1, a: D2, to, patch: r, ..go }); };
        // Non-local means: `value` averaged by how alike `guide` (variance `var`) is, into plane `to`, a few offsets a submission.
        let means = |value: u32, guide: u32, var: u32, (radius, patch, k): (u32, u32, f32), fits: bool, to: u32| -> Result<()> {
            let side = 2 * radius + 1; let firsts: Vec<u32> = (0..side * side).step_by(4).collect();
            for part in firsts.chunks(12) { pass(&|q| for &first in part { on(q, 2, Go { a: guide, b: var, to: D, radius, first, k, ..go }); on(q, 1, Go { a: D, to: D2, patch, ..go }); on(q, 3, Go { mode: fits as u32, a: value, c: D2, to: SUM, radius, patch, first, ..go }); }); self.c.wait()?; }
            pass(&|q| point(q, 5, SUM, value, 0, to)); self.c.check()
        };
        // The guides carry noise of their own: clean them first.
        let load = |mode, to, b| if let From::Film(k) = *from { pass(&|q| on(q, 4, Go { mode, to, b, d: (lo * w) as u32, k, ..go })); };
        for (mode, m, var, half) in [(0, ALBEDO, ALBEDO_VAR, ONE), (1, NORMAL, NORMAL_VAR, T)] {
            if let From::Frame(g) = from { let v = if mode == 0 { &g.albedo } else { &g.normal }; put(half, &|i| v[i][0]); put(half + 1, &|i| v[i][1]); } load(mode, half, half + 1);
            pass(&|q| { point(q, 0, half, half + 1, 0, m); point(q, 1, half, half + 1, 0, D); blur(q, D, 1, var); }); means(m, m, var, (3, 1, 0.8), false, T)?;
            pass(&|q| { point(q, 2, m, T, var, D); blur(q, D, 1, var); point(q, 0, T, T, 0, m); });
        }
        // Light = colour / albedo, so that textures are not blurred with the noise. Each half goes by its own albedo: at edges the noise of the two is the same and falls out.
        if let From::Frame(g) = from { put(HALF, &|i| g.a[i]); put(HALF + 1, &|i| g.b[i]); } load(2, HALF, HALF + 1);
        pass(&|q| { point(q, 4, ONE, ONE + 1, 0, BASE); for k in 0..2 { point(q, 3, HALF + k, ONE + k, 0, HALF + k); } point(q, 0, HALF, HALF + 1, 0, LIGHT); for k in 0..2 { point(q, 9, HALF + k, HALF + 1 - k, 0, CALM + k); } point(q, 6, CALM, CALM + 1, 0, D); blur(q, D, 3, VAR); });
        // Each half is averaged with weights from the other one, so that noise cannot vouch for itself; then again, told by the first result of the other half.
        // Twice in all, over a wide and a narrow window.
        for (n, radius, patch) in [(0, 7, 3), (1, 3, 1)] {
            let to = TRY + 2 * n; for k in 0..2 { means(HALF + k, CALM + 1 - k, VAR, (3, patch, 0.5), true, ONE + k)?; } pass(&|q| { point(q, 6, ONE, ONE + 1, 0, D); blur(q, D, 3, ERR); });
            for k in 0..2 { means(HALF + k, ONE + 1 - k, ERR, (radius, patch, 1.0), true, to + k)?; } pass(&|q| { point(q, 10, to, to + 1, 0, D); point(q, 10, to + 1, to, 0, D2); point(q, 11, D, D, 0, to); point(q, 11, D2, D2, 0, to + 1); });
        }
        // What each one gets wrong shows against the other half, whose noise is known; the picture is made of the best of them.
        pass(&|q| { point(q, 7, TRY, 0, 0, D); blur(q, D, 3, ERR); point(q, 8, TRY, ERR, 0, SUM); if let From::Film(k) = *from { on(q, 4, Go { mode: 4, a: SUM, to: SUM, d: (lo * w) as u32, k, ..go }); } });
        let mut e = self.c.device.create_command_encoder(&Default::default());
        e.copy_buffer_to_buffer(&self.px, SUM as u64 * n as u64 * 16, &self.back, 0, n as u64 * 16); self.c.queue.submit([e.finish()]); self.c.read(&self.back, |b| bytemuck::cast_slice(&b[..n * 16]).to_vec())
    }
}
