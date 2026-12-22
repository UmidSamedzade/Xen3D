//! A small picture buffer (rows top to bottom) with text, for contact sheets and the viewer's panels.
use crate::{cli::{Fail, Res}, font};
use std::{path::Path, sync::Arc};
use xen_core::{Image, Pixels};

#[derive(Clone)]
pub struct Canvas { pub w: u32, pub h: u32, pub px: Vec<[u8; 4]> }
impl Canvas {
    pub fn new(w: u32, h: u32, fill: [u8; 4]) -> Self { Self { w, h, px: vec![fill; w as usize * h as usize] } }
    /// From a renderer's picture, whose rows run bottom to top.
    pub fn from_bottom_up(w: u32, h: u32, px: &[[u8; 4]]) -> Self {
        Self { w, h, px: px.chunks_exact(w as usize).rev().flatten().copied().collect() }
    }
    pub fn blend(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { return; }
        let p = &mut self.px[(y as u32 * self.w + x as u32) as usize];
        // Straight alpha "over".
        let a = c[3] as u32;
        let under = p[3] as u32 * (255 - a) / 255;
        let out = a + under;
        if out == 0 { return; }
        for k in 0..3 { p[k] = ((c[k] as u32 * a + p[k] as u32 * under + out / 2) / out) as u8; }
        p[3] = out as u8;
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 4]) {
        for j in y.max(0)..(y + h).min(self.h as i32) { for i in x.max(0)..(x + w).min(self.w as i32) { self.blend(i, j, c); } }
    }
    /// Puts a layer of the same size on top.
    pub fn over(&mut self, layer: &Canvas) {
        for (i, c) in layer.px.iter().enumerate().take(self.px.len()) {
            match c[3] {
                0 => {}
                255 => self.px[i] = *c,
                _ => self.blend((i as u32 % self.w) as i32, (i as u32 / self.w) as i32, *c),
            }
        }
    }
    pub fn blit(&mut self, src: &Canvas, x: u32, y: u32) {
        let w = src.w.min(self.w.saturating_sub(x)) as usize;
        for j in 0..src.h.min(self.h.saturating_sub(y)) {
            let to = ((y + j) * self.w + x) as usize;
            let from = (j * src.w) as usize;
            self.px[to..to + w].copy_from_slice(&src.px[from..from + w]);
        }
    }
    fn units(k: i32) -> f32 { k as f32 * 7.0 / 6.0 }
    pub fn text_width(s: &str, k: i32) -> i32 {
        let u = Self::units(k);
        s.chars().map(|c| (font::glyph(c).0 + 1.6) * u).sum::<f32>().ceil() as i32
    }
    /// `y` is the top of the capitals, which are 7 * `k` pixels tall. Strokes are anti-aliased.
    pub fn text(&mut self, x: i32, y: i32, s: &str, k: i32, c: [u8; 4]) {
        let u = Self::units(k);
        let half = (k as f32 * 0.6).max(0.65);
        let mut pen = x as f32 + half;
        for ch in s.chars() {
            let (w, strokes) = font::glyph(ch);
            let segments: Vec<[(f32, f32); 2]> = strokes.iter().flat_map(|line| {
                let at = |p: &(f32, f32)| (pen + p.0 * u, y as f32 + half + p.1 * (7.0 * k as f32 - 2.0 * half) / 6.0);
                if line.len() == 1 { vec![[at(&line[0]); 2]] } else { line.windows(2).map(|s| [at(&s[0]), at(&s[1])]).collect() }
            }).collect();
            if !segments.is_empty() {
                let (lo, hi) = segments.iter().flatten().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(a, b), p| ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1))));
                for j in (lo.1 - half - 1.0).floor() as i32..=(hi.1 + half + 1.0).ceil() as i32 {
                    for i in (lo.0 - half - 1.0).floor() as i32..=(hi.0 + half + 1.0).ceil() as i32 {
                        let p = (i as f32 + 0.5, j as f32 + 0.5);
                        let d = segments.iter().map(|[a, b]| {
                            let (ab, ap) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
                            let t = ((ap.0 * ab.0 + ap.1 * ab.1) / (ab.0 * ab.0 + ab.1 * ab.1).max(1e-9)).clamp(0.0, 1.0);
                            (ap.0 - ab.0 * t).hypot(ap.1 - ab.1 * t)
                        }).fold(f32::MAX, f32::min);
                        let cover = (half + 0.5 - d).clamp(0.0, 1.0);
                        if cover > 0.0 { self.blend(i, j, [c[0], c[1], c[2], (f32::from(c[3]) * cover) as u8]); }
                    }
                }
            }
            pen += (w + 1.6) * u;
        }
    }
    /// Text on a dark plate.
    pub fn label(&mut self, x: i32, y: i32, s: &str, k: i32) {
        self.fill(x, y, Self::text_width(s, k) + 4 * k, 11 * k, [16, 17, 20, 200]);
        self.text(x + 2 * k, y + 2 * k, s, k, [235, 236, 240, 255]);
    }
    fn image(&self) -> Image {
        let data: Vec<u8> = self.px.chunks_exact(self.w as usize).rev().flatten().flatten().copied().collect();
        let mut img = Image::generated("picture", 1, 1, [0.0; 4], false);
        (img.width, img.height, img.pixels) = (self.w, self.h, Some(Pixels::U8(Arc::new(data))));
        // Keep alpha only when the picture has some.
        img.file_channels = if self.px.iter().all(|p| p[3] == 255) { 3 } else { 4 };
        img
    }
    pub fn save(&self, path: &Path) -> Res {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(dir)?; }
        Ok(xen_io::image::save(&self.image(), path, &Default::default())?)
    }
    pub fn png(&self) -> Res<Vec<u8>> {
        xen_io::image::encode(&self.image(), "PNG", &Default::default()).map_err(|e| Fail::job(e.to_string()))
    }
}
