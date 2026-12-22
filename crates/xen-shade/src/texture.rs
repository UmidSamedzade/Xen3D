//! Image sampling for CPU hosts, filtered as Cycles does.
use crate::types::*;
use std::sync::Arc;
use xen_core::{doc::Pixels, Document, Image, Result, Vec2, Vec4, XenError};

/// Pixels ready to sample: premultiplied RGBA, rows bottom to top. Bytes are still in the image's own encoding, floats are linear.
#[derive(Clone, Debug)]
pub struct Texture { pub width: u32, pub height: u32, pub pixels: TexturePixels, pub interpolation: Interpolation, pub extension: Extension }
#[derive(Clone, Debug)]
pub enum TexturePixels { U8(Arc<Vec<u8>>), F32(Arc<Vec<f32>>) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Space { Data, Linear, Srgb }
/// The colour space, and whether the program decodes it (byte pixels).
pub(crate) fn encoding(i: &Image) -> Result<(Space, bool)> {
    let s = match i.colorspace.as_str() { "sRGB" => Space::Srgb, "Non-Color" | "Raw" | "raw" | "Generic Data" => Space::Data, "" | "Linear Rec.709" | "Linear" | "Linear BT.709" | "scene_linear" => Space::Linear, o => return Err(XenError::unsupported(format!("colour space '{o}' of image '{}'", i.name))) };
    let bytes = match &i.pixels { Some(Pixels::U8(_)) => true, Some(Pixels::F32(_)) => false, None => { let f = i.filepath.to_ascii_lowercase(); !(f.ends_with(".exr") || f.ends_with(".hdr")) } }; Ok((s, bytes))
}
/// Whether `Texture` holds this image's colours multiplied by alpha, so that they must be divided again when Alpha is used apart.
pub(crate) fn premultiplied(i: &Image) -> bool { matches!(i.alpha_mode.as_str(), "" | "STRAIGHT" | "PREMUL") && !matches!(encoding(i), Ok((Space::Data, _))) }

impl Texture {
    /// The image must have its pixels (`xen_io::image::ensure_loaded`).
    pub fn new(doc: &Document, r: &TextureRef) -> Result<Self> {
        let i = doc.images.get(r.image).ok_or_else(|| XenError::not_found(format!("image {:?}", r.image)))?; let Some(p) = &i.pixels else { return Err(XenError::invalid(format!("image '{}' is not loaded", i.name))) }; let n = i.width as usize * i.height as usize * 4;
        if match p { Pixels::U8(v) => v.len(), Pixels::F32(v) => v.len() } != n || n == 0 { return Err(XenError::invalid(format!("image '{}' has the wrong number of pixels for {}x{}", i.name, i.width, i.height))); }
        let (space, _) = encoding(i)?; let multiply = premultiplied(i) && i.alpha_mode != "PREMUL"; let ignore = i.alpha_mode == "NONE"; let linear = space == Space::Srgb;
        let pixels = match p {
            Pixels::U8(v) => if ignore && v.chunks_exact(4).any(|c| c[3] != 255) { TexturePixels::U8(Arc::new(v.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2], 255]).collect())) } else if multiply && v.chunks_exact(4).any(|c| c[3] != 255) { TexturePixels::U8(Arc::new(v.chunks_exact(4).flat_map(|c| { let m = |x: u8| (x as u32 * c[3] as u32 / 255) as u8; [m(c[0]), m(c[1]), m(c[2]), c[3]] }).collect())) } else { TexturePixels::U8(v.clone()) },
            Pixels::F32(v) => if !linear && !ignore && !(multiply && v.chunks_exact(4).any(|c| c[3] != 1.0)) { TexturePixels::F32(v.clone()) } else {
                TexturePixels::F32(Arc::new(v.chunks_exact(4).flat_map(|c| { let mut q = [c[0], c[1], c[2], if ignore { 1.0 } else { c[3] }]; if linear { for x in &mut q[..3] { *x = crate::color::srgb_to_linear(*x); } }
                if multiply { for k in 0..3 { q[k] *= q[3]; } } q }).collect()))
            },
        };
        Ok(Self { width: i.width, height: i.height, pixels, interpolation: r.interpolation, extension: r.extension })
    }
    #[inline]
    fn texel(&self, x: i32, y: i32) -> Vec4 {
        let (w, h) = (self.width as i32, self.height as i32);
        let wrap = |x: i32, n: i32| -> i32 { match self.extension { Extension::Repeat => x.rem_euclid(n), Extension::Mirror => { let m = x.rem_euclid(2 * n); if m >= n { 2 * n - 1 - m } else { m } } _ => x.clamp(0, n - 1) } };
        if self.extension == Extension::Clip && (x < 0 || y < 0 || x >= w || y >= h) { return Vec4::ZERO; }
        let i = (wrap(y, h) as usize * w as usize + wrap(x, w) as usize) * 4;
        match &self.pixels { TexturePixels::U8(p) => { let p = &p[i..i + 4]; Vec4::new(p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32) * (1.0 / 255.0) } TexturePixels::F32(p) => Vec4::from_slice(&p[i..i + 4]) }
    }
    pub fn sample(&self, uv: Vec2) -> Vec4 {
        if !uv.is_finite() { return Vec4::ZERO; } let (w, h) = (self.width as f32, self.height as f32); let mut uv = uv;
        // Keeps the pixel numbers small enough for exact fractions; beyond three pixels outside nothing changes any more.
        let edge = 3.0 / Vec2::new(w, h); match self.extension { Extension::Repeat => uv -= uv.floor(), Extension::Mirror => uv -= (uv * 0.5).floor() * 2.0, _ => uv = uv.clamp(-edge, edge + 1.0) }
        let p = Vec2::new(uv.x * w, uv.y * h); if self.interpolation == Interpolation::Closest { let p = p.floor(); return self.texel(p.x as i32, p.y as i32); }
        let p = p - 0.5; let f = p.floor(); let t = p - f; let (x, y) = (f.x as i32, f.y as i32);
        if self.interpolation == Interpolation::Linear { let a = self.texel(x, y).lerp(self.texel(x + 1, y), t.x); return a.lerp(self.texel(x, y + 1).lerp(self.texel(x + 1, y + 1), t.x), t.y); }
        // Cubic B-spline.
        let b = |a: f32| [(a * (a * (3.0 - a) - 3.0) + 1.0) / 6.0, (a * a * (3.0 * a - 6.0) + 4.0) / 6.0, (a * (a * (3.0 - 3.0 * a) + 3.0) + 1.0) / 6.0, a * a * a / 6.0]; let (u, v) = (b(t.x), b(t.y)); let mut o = Vec4::ZERO;
        for (j, v) in v.iter().enumerate() { let mut r = Vec4::ZERO; for (i, u) in u.iter().enumerate() { r += self.texel(x + i as i32 - 1, y + j as i32 - 1) * *u; } o += r * *v; } o
    }
}
/// One program's textures, for a host's `texture`.
pub fn textures(doc: &Document, p: &crate::Program) -> Result<Vec<Texture>> { p.textures.iter().map(|t| Texture::new(doc, t)).collect() }
