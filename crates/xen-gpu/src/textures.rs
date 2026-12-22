//! Document images as GPU textures.
use crate::ctx::Ctx;
use rayon::prelude::*;
use xen_core::{Image, Pixels, Result, XenError};

/// Textures one shader stage may index.
pub(crate) const MAX_TEXTURES: u32 = 1024;

fn half(f: f32) -> u16 {
    // Rounded to nearest even; overflow goes to the largest finite value, since infinities break filtering.
    if f.is_nan() { return 0; }
    let f = f.clamp(-65504.0, 65504.0); let b = f.to_bits(); let sign = (b >> 16) as u16 & 0x8000; let e = ((b >> 23) & 255) as i32 - 112; let m = b & 0x7FFFFF;
    if e <= 0 { if e < -10 { return sign; } let m = m | 0x800000; let s = (14 - e) as u32; let r = m >> s; let rest = m & ((1 << s) - 1); let h = 1 << (s - 1); return sign | (r + (rest > h || (rest == h && r & 1 == 1)) as u32) as u16; }
    let r = ((e as u32) << 10) | (m >> 13); let rest = m & 0x1FFF;
    sign | (r + (rest > 0x1000 || (rest == 0x1000 && r & 1 == 1)) as u32) as u16
}

pub(crate) fn bytes(img: &Image, mips: bool) -> u64 {
    let per = match img.pixels { Some(Pixels::F32(_)) => 8, _ => 4 };
    let n = img.width as u64 * img.height as u64 * per; if mips { n * 4 / 3 } else { n }
}

/// One texture for sampling with (u, v) as they are: row 0 is v = 0. 8-bit sRGB images decode in hardware when `decode`; the caller
/// converts everything else. Missing pixels show as magenta, as in Blender.
pub(crate) fn upload(c: &Ctx, img: &Image, mips: bool, decode: bool) -> Result<wgpu::TextureView> {
    let max = c.limits.max_texture_dimension_2d;
    if img.width > max || img.height > max { return Err(XenError::invalid(format!("image '{}' is {} x {}; this GPU takes at most {max} pixels a side. Scale it down or use the CPU renderer", img.name, img.width, img.height))); }
    let want = img.width as usize * img.height as usize * 4;
    let srgb = decode && img.colorspace == "sRGB";
    let (w, h, fmt, data): (u32, u32, _, std::borrow::Cow<[u8]>) = match &img.pixels {
        Some(Pixels::U8(p)) if want > 0 && p.len() == want => (img.width, img.height, if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm }, p.as_slice().into()),
        Some(Pixels::F32(p)) if want > 0 && p.len() == want => (img.width, img.height, wgpu::TextureFormat::Rgba16Float, bytemuck::cast_slice(&p.par_iter().map(|&f| half(f)).collect::<Vec<u16>>()).to_vec().into()),
        Some(_) => return Err(XenError::invalid(format!("image '{}' says {} x {} but its pixel data does not match that size", img.name, img.width, img.height))),
        None => (1, 1, wgpu::TextureFormat::Rgba8Unorm, vec![255, 0, 255, 255].into()),
    };
    let levels = if mips { 32 - w.max(h).leading_zeros() } else { 1 };
    let t = c.device.create_texture(&wgpu::TextureDescriptor { label: Some(&img.name), size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: levels, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: fmt, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
    let per = if fmt == wgpu::TextureFormat::Rgba16Float { 8 } else { 4 };
    let write = |level: u32, w: u32, h: u32, d: &[u8]| c.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &t, mip_level: level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, d, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * per), rows_per_image: Some(h) }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    write(0, w, h, &data);
    if levels > 1 {
        // Box-filtered in the stored encoding: a preview does not need more.
        let mut cur: Vec<[f32; 4]> = match &img.pixels { Some(Pixels::F32(p)) => p.par_chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect(), _ => data.par_chunks_exact(4).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]).collect() };
        let (mut cw, mut ch) = (w as usize, h as usize);
        for level in 1..levels {
            let (nw, nh) = ((cw / 2).max(1), (ch / 2).max(1));
            let next: Vec<[f32; 4]> = (0..nw * nh).into_par_iter().with_min_len(4096).map(|i| {
                let (x, y) = (i % nw * 2, i / nw * 2); let mut o = [0.0; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let p = cur[(y + dy).min(ch - 1) * cw + (x + dx).min(cw - 1)]; for k in 0..4 { o[k] += p[k] * 0.25; } }
                o
            }).collect();
            if per == 8 { let v: Vec<u16> = next.par_iter().flat_map_iter(|p| p.map(half)).collect(); write(level, nw as u32, nh as u32, bytemuck::cast_slice(&v)); } else { let v: Vec<u8> = next.par_iter().flat_map_iter(|p| p.map(|x| (x + 0.5) as u8)).collect(); write(level, nw as u32, nh as u32, &v); }
            cur = next; (cw, ch) = (nw, nh);
        }
    }
    c.queue.submit([]);
    Ok(t.create_view(&Default::default()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn halves() {
        for (f, h) in [(0.0, 0), (1.0, 0x3C00), (-2.0, 0xC000), (0.5, 0x3800), (65504.0, 0x7BFF), (1e9, 0x7BFF), (6.1035156e-5, 0x0400), (5.9604645e-8, 1), (0.1, 0x2E66), (1.0 / 3.0, 0x3555)] { assert_eq!(super::half(f), h, "{f}"); }
    }
}
