//! Keys and masks.
use crate::{blur::*, color::{from_ycc, to_ycc, to_yuv}, eval::*, image::*, shade::rgb_to_hsv};
use rayon::prelude::*;
use std::sync::Arc;
use xen_core::{value::PropValue, Result};

fn grey(v: f32) -> P { [v, v, v, 1.0] }
fn ramp(v: f32, lo: f32, hi: f32) -> f32 { if hi > lo { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { (v > hi) as u8 as f32 } }
/// The key colour's strongest channel.
fn strongest(k: P) -> usize { if k[0] > k[1] && k[0] > k[2] { 0 } else if k[1] >= k[2] { 1 } else { 2 } }
/// How far the channel stands above a mix of the other two, and that mix.
fn above(c: P, i: usize, balance: f32) -> (f32, f32) { let (a, b) = match i { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) }; let m = c[a] * (1.0 - balance) + c[b] * balance; (c[i] - m, m) }
/// MurmurHash3 of a name as the number that stands for it in a cryptomatte (Friedman & Jones 2015).
pub fn crypto_id(name: &str) -> f32 {
    let b = name.as_bytes(); let mut h = 0u32; let mix = |k: u32| k.wrapping_mul(0xcc9e_2d51).rotate_left(15).wrapping_mul(0x1b87_3593); let mut c = b.chunks_exact(4);
    for k in &mut c { h = (h ^ mix(u32::from_le_bytes([k[0], k[1], k[2], k[3]]))).rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64); }
    let mut k = 0; for (i, v) in c.remainder().iter().enumerate() { k |= (*v as u32) << (8 * i); } h ^= mix(k); h ^= b.len() as u32; h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b); h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35); h ^= h >> 16;
    let e = h >> 23 & 255; if e == 0 || e == 255 { h ^= 1 << 23; } f32::from_bits(h)
}

impl<'a> Ev<'a> {
    pub fn matte(&mut self, at: At<'a>) -> Result<Option<Vec<Value>>> {
        let n = at.node; let kind = n.idname.strip_prefix("CompositorNode").unwrap_or(&n.idname);
        macro_rules! get { ($($k:literal),*) => { ($(self.get(at, $k)?),*) } }
        // The picture under a matte, and the matte itself, never above the picture's own alpha.
        let keyed = |c: &Value, m: Value| { let m = Self::pix(Ty::Float, [c, &m], |[c, m]| grey(m[0].min(c[3]))); Ok(Some(vec![Self::pix(Ty::Color, [c, &m], |[c, m]| c.map(|v| v * m[0])), m])) };
        match kind {
            "ChannelMatte" => {
                let (c, lo, hi, space, limit) = get!("Image", "Minimum", "Maximum", "Color Space", "Limit Method"); let space = space.text.unwrap_or_else(|| "RGB".into()); let names: [&str; 3] = match &*space { "HSV" => ["H", "S", "V"], "YUV" => ["Y", "U", "V"], "YCbCr" => ["Y", "Cb", "Cr"], _ => ["R", "G", "B"] };
                let pick = |s: &str| names.iter().position(|n| *n == s).unwrap_or(0); let k = pick(&self.menu(at, &format!("{space} Key Channel"))?); let l = pick(&self.menu(at, &format!("{space} Limit Channel"))?); let most = limit.text.as_deref() == Some("Max"); let sp: u8 = match &*space { "HSV" => 1, "YUV" => 2, "YCbCr" => 3, _ => 0 };
                let m = Self::pix(Ty::Float, [&c, &lo, &hi], |[c, lo, hi]| { let v = match sp { 1 => rgb_to_hsv(c), 2 => to_yuv(c), 3 => to_ycc(c, 1), _ => [c[0], c[1], c[2]] }; let o = if most { v[(k + 1) % 3].max(v[(k + 2) % 3]) } else { v[l] }; grey(ramp(1.0 - (v[k] - o), lo[0], hi[0])) }); keyed(&c, m)
            }
            "ChromaMatte" => {
                let (c, k, lo, hi, f) = get!("Image", "Key Color", "Minimum", "Maximum", "Falloff"); let two = |c: P| { let y = to_ycc(c, 1); [y[1] * 2.0 - 1.0, y[2] * 2.0 - 1.0] };
                let m = Self::pix(Ty::Float, [&c, &k, &lo, &hi, &f], |[c, k, lo, hi, f]| { let (c, k) = (two(c), two(k)); let l = k[0].hypot(k[1]); let (s, t) = if l > 0.0 { (k[1] / l, k[0] / l) } else { (0.0, 1.0) }; let (x, z) = (c[0] * t + c[1] * s, c[1] * t - c[0] * s); let a = z.abs().atan2(x); grey(if a < lo[0] * 0.5 { 0.0 } else if a < hi[0] * 0.5 { let in_ = x - z.abs() / (hi[0] * 0.5).tan(); if f[0] > 0.0 { 1.0 - (in_ / f[0]).clamp(0.0, 1.0) } else { 0.0 } } else { 1.0 }) }); keyed(&c, m)
            }
            "ColorMatte" => { let (c, k, h, s, v) = get!("Image", "Key Color", "Hue", "Saturation", "Value"); let m = Self::pix(Ty::Float, [&c, &k, &h, &s, &v], |[c, k, h, s, v]| { let (a, b) = (rgb_to_hsv(c), rgb_to_hsv(k)); let d = (a[0] - b[0]).abs(); let off = d.min(1.0 - d) < h[0] * 0.5 && (a[1] - b[1]).abs() < s[0] && (a[2] - b[2]).abs() < v[0]; grey(!off as u8 as f32) }); keyed(&c, m) }
            "ColorSpill" => {
                let (c, f, ch, how, by, limit, own, by_hand) = get!("Image", "Factor", "Spill Channel", "Limit Method", "Limit Channel", "Limit Strength", "Use Spill Strength", "Spill Strength"); let pick = |v: &Value| match v.text.as_deref() { Some("R") => 0, Some("B") => 2, _ => 1 }; let (s, l) = (pick(&ch), pick(&by)); let average = how.text.as_deref() == Some("Average"); let own = own.b();
                Ok(Some(vec![Self::pix(Ty::Color, [&c, &f, &limit, &by_hand], |[c, f, limit, hand]| { let o = if average { (c[(s + 1) % 3] + c[(s + 2) % 3]) * 0.5 } else { c[l] }; let d = (c[s] - o * limit[0]).max(0.0) * f[0].clamp(0.0, 1.0); std::array::from_fn(|i| if i == 3 { c[3] } else { (c[i] + d * if own { hand[i] * if i == s { -1.0 } else { 1.0 } } else if i == s { -1.0 } else { 0.0 }).max(0.0) }) })]))
            }
            "DiffMatte" => { let (c, k, t, f) = get!("Image 1", "Image 2", "Tolerance", "Falloff"); let m = Self::pix(Ty::Float, [&c, &k, &t, &f], |[c, k, t, f]| grey(ramp((0..3).map(|i| (c[i] - k[i]).abs()).sum::<f32>() / 3.0, t[0], t[0] + f[0]))); keyed(&c, m) }
            "DistanceMatte" => { let (c, k, s, t, f) = get!("Image", "Key Color", "Color Space", "Tolerance", "Falloff"); let ycc = s.text.as_deref() == Some("YCC"); let m = Self::pix(Ty::Float, [&c, &k, &t, &f], |[c, k, t, f]| { let (a, b) = if ycc { (to_ycc(c, 1), to_ycc(k, 1)) } else { ([c[0], c[1], c[2]], [k[0], k[1], k[2]]) }; let d = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt(); grey(ramp(d, t[0], t[0] + f[0])) }); keyed(&c, m) }
            "LumaMatte" => { let (c, lo, hi) = get!("Image", "Minimum", "Maximum"); let m = Self::pix(Ty::Float, [&c, &lo, &hi], |[c, lo, hi]| grey(ramp(luma(c), lo[0], hi[0]))); keyed(&c, m) }
            "BoxMask" | "EllipseMask" => {
                let (op, m, v, p, s, r) = get!("Operation", "Mask", "Value", "Position", "Size", "Rotation"); let round = kind == "EllipseMask"; let d = Self::domain(&[&m, &v]).unwrap_or(self.region()); let (p, s) = (p.first(), s.first()); let (sin, cos) = r.f().sin_cos(); let (w, h) = ((d.w.max(2) - 1) as f32, (d.h.max(2) - 1) as f32); let k = d.h as f32 / d.w as f32; let op = op.text.unwrap_or_else(|| "Add".into());
                Ok(Some(vec![Self::pix_on(Some(d), Ty::Float, [&m, &v], |x, y, [m, v]| {
                    let (a, b) = (x as f32 / w - p[0], (y as f32 / h - p[1]) * k); let (a, b) = (cos * a + sin * b, cos * b - sin * a); let on = if round { (2.0 * a / s[0]).powi(2) + (2.0 * b / s[1]).powi(2) < 1.0 } else { a.abs() < s[0] / 2.0 && b.abs() < s[1] / 2.0 }; let (m, v) = (m[0], v[0]);
                    grey(match &*op { "Subtract" => if on { (m - v).clamp(0.0, 1.0) } else { m }, "Multiply" => if on { m * v } else { 0.0 }, "Not" => if !on { m } else if m > 0.0 { 0.0 } else { v }, _ => if on { m.max(v) } else { m } })
                })]))
            }
            "DoubleEdgeMask" => {
                let (outer, inner, sides, only) = get!("Outer Mask", "Inner Mask", "Image Edges", "Only Inside Outer"); let Some(d) = outer.dom.or(inner.dom).map(|d| d.upright()) else { return Ok(Some(vec![zero(Ty::Float)])) }; let (outer, inner) = (fill(&outer, d), fill(&inner, d)); let (sides, only) = (sides.b(), only.b()); let o: Vec<bool> = outer.px.iter().map(|p| p[0] > 0.0).collect(); let i: Vec<bool> = inner.px.iter().zip(&o).map(|(p, o)| p[0] > 0.0 && (*o || !only)).collect(); let (w, h) = (d.w as i64, d.h as i64);
                let edge = |m: &[bool], on: &dyn Fn(usize) -> bool| -> Vec<bool> { (0..m.len()).map(|k| { if !m[k] || !on(k) { return false; } let (x, y) = (k as i64 % w, k as i64 / w); [(0, -1), (0, 1), (-1, 0), (1, 0), (-1, -1), (1, -1), (-1, 1), (1, 1)].iter().any(|(i, j)| { let (x, y) = (x + i, y + j); if x < 0 || y < 0 || x >= w || y >= h { sides } else { !m[(y * w + x) as usize] } }) }).collect() };
                let (eo, ei) = (nearest(&edge(&o, &|_| true), d.w, d.h), nearest(&edge(&i, &|_| true), d.w, d.h)); let px = (0..d.len()).into_par_iter().map(|k| if i[k] { 1.0 } else if o[k] { let (a, b) = (eo[k].0, ei[k].0); if !b.is_finite() { 0.0 } else if !a.is_finite() { 1.0 } else { let (a, b) = (a.sqrt(), b.sqrt()); if a + b > 0.0 { a / (a + b) } else { 0.0 } } } else { 0.0 }).collect(); Ok(Some(vec![from_floats(d, px)]))
            }
            "Keying" => self.keying(at).map(Some),
            "Mask" => {
                let (src, x, y) = get!("Size Source", "Size X", "Size Y"); let r = self.env.size; let p = self.env.percentage; let s = match src.text.as_deref() { Some("Fixed") => [x.i().max(1) as usize, y.i().max(1) as usize], Some("Fixed/Scene") => [x.i(), y.i()].map(|v| ((v.max(1) as f32 * p) as usize).max(1)), _ => r };
                if !matches!(n.props.get("mask"), Some(PropValue::Ref(_))) { return Ok(Some(vec![Value::image(Ty::Float, Domain::new(s[0], s[1]), vec![grey(0.0); s[0] * s[1]])])); } Ok(Some(vec![Value::image(Ty::Float, Domain::new(s[0], s[1]), (self.env.mask)(n, s)?)]))
            }
            "Cryptomatte" | "CryptomatteV2" => self.crypto(at).map(Some),
            _ => Ok(None),
        }
    }
    fn keying(&mut self, at: At<'a>) -> Result<Vec<Value>> {
        let mut g = |k: &str| self.get(at, k); let (c, key, pre, balance, black, white, r, tol) = (g("Image")?.upright(), g("Key Color")?, g("Preprocess Blur Size")?.i(), g("Key Balance")?, g("Black Level")?, g("White Level")?, g("Edge Search Size")?.i().max(0) as i64, g("Edge Tolerance")?.f());
        let (garbage, core, post, dilate, feather_, fall, spill, mix) = (g("Garbage Matte")?, g("Core Matte")?, g("Postprocess Blur Size")?.i(), g("Postprocess Dilate Size")?.i(), g("Postprocess Feather Size")?.i(), g("Postprocess Feather Falloff")?, g("Despill Strength")?, g("Despill Balance")?);
        // The colour is softened before the comparison, its brightness is not.
        let soft = match c.dom { Some(_) if pre / 2 > 0 => { let y = c.map(Ty::Color, |p| { let v = to_ycc(p, 1); [v[0], v[1], v[2], p[3]] }); let b = box_blur(&y, pre as usize / 2); Self::pix(Ty::Color, [&y, &b], |[y, b]| { let v = from_ycc([y[0], b[1], b[2]], 1); [v[0], v[1], v[2], y[3]] }) } _ => c.clone() };
        let mut m = Self::pix(Ty::Float, [&soft, &key, &balance], |[c, k, b]| { let i = strongest(k); let of = |c: P| { let (d, m) = above(c, i, b[0]); (d, d * (1.0 - m).abs()) }; let ((d, s), (_, k)) = (of(c), of(k)); grey(if d < 0.0 { 1.0 } else if s >= k { 0.0 } else { (1.0 - s / k).min(1.0) }) });
        let mut edges = zero(Ty::Float);
        if let Some(d) = m.dom {
            // Where enough of the neighbourhood differs, the matte is an edge and keeps its values.
            let all = ((2 * r + 1) * (2 * r + 1)) as f32 * 0.9; let e = { let q = Grid::new(&m.px, d); build(d, |x, y| { let v = q.at(x, y)[0]; let mut n = 0; for j in -r..=r { for i in -r..=r { n += ((q.at(x + i, y + j)[0] - v).abs() < tol) as i32; } } grey(((n as f32) < all) as u8 as f32) }) };
            edges = Value::image(Ty::Float, d, e); m = Self::pix(Ty::Float, [&m, &edges, &black, &white, &garbage, &core], |[m, e, b, w, g, c]| { let v = if e[0] > 0.0 { m[0] } else { ((m[0] - b[0]) / (w[0] - b[0]).max(1e-6)).clamp(0.0, 1.0) }; grey(v.min(1.0 - g[0]).max(c[0])) });
            if post / 2 > 0 { m = box_blur(&m, post as usize / 2); } m = steps(&m, dilate); if feather_ != 0 { m = Value { px: Arc::new(feather(&m.px, d, feather_.abs(), fall.text.as_deref().unwrap_or("Smooth"), feather_ < 0)), ..m }; }
        }
        let o = Self::pix(Ty::Color, [&c, &key, &m, &spill, &mix], |[mut c, k, m, s, b]| { let i = strongest(k); let d = above(c, i, b[0]).0; if d > 0.0 { c[i] -= d * s[0]; } c.map(|v| v * m[0]) }); Ok(vec![o, m, edges])
    }
    fn crypto(&mut self, at: At<'a>) -> Result<Vec<Value>> {
        let n = at.node; let c = self.get(at, "Image")?; let mut ranks: Vec<Value> = vec![];
        if n.idname.ends_with("V2") {
            // "ViewLayer.CryptoObject": the passes of that name, numbered.
            let whole = n.props.str("layer_name"); let (layer, base) = whole.rsplit_once('.').unwrap_or(("", whole)); let uid = n.props.get("scene_uid").and_then(|v| v.as_i64()).map_or(self.env.doc.scene.uid, |u| u as u32);
            let from_file; let layers = if n.props.str("source") == "IMAGE" { let Some(xen_core::value::DataRef::Image(i)) = n.props.get("image").and_then(|v| v.as_ref()) else { return Ok(vec![c, zero(Ty::Float), zero(Ty::Color)]) }; from_file = (self.env.image)(i, n)?; &from_file } else { &self.env.layers };
            let file = n.props.str("source") == "IMAGE"; for l in layers.iter().filter(|l| file || l.scene == uid) { for k in 0..100 { let own = format!("{base}{k:02}"); let long = format!("{whole}{k:02}"); let Some(p) = l.passes.iter().find(|p| (l.name == layer || layer.is_empty()) && p.name == own || p.name == long) else { break }; ranks.push(Value { px: p.px.clone(), ..Value::image(Ty::Color, Domain::new(l.size[0], l.size[1]), vec![]) }); } if !ranks.is_empty() { break; } }
        } else { for i in 1..n.inputs.len() { if self.is_linked_at(at, i) { ranks.push(self.input(at, i)?); } } }
        let ids: Vec<f32> = n.props.str("matte_id").split(',').map(str::trim).filter(|s| !s.is_empty()).map(|s| match s.strip_prefix('<').and_then(|s| s.strip_suffix('>')) { Some(v) => v.parse().unwrap_or_else(|_| crypto_id(s)), None => crypto_id(s.trim_matches('"')) }).collect();
        let Some(d) = Self::domain(&[&c]).or_else(|| ranks.first().and_then(|r| r.dom)) else { return Ok(vec![c, zero(Ty::Float), zero(Ty::Color)]) }; let ranks: Vec<Value> = ranks.iter().map(|r| r.on(d)).collect();
        let m: Vec<P> = (0..d.len()).into_par_iter().map(|i| { let mut v = 0.0; for r in &ranks { let p = r.at(i); if ids.contains(&p[0]) { v += p[1]; } if ids.contains(&p[2]) { v += p[3]; } } grey(v) }).collect(); let m = Value::image(Ty::Float, d, m);
        // The strongest item's number, and two pictures of its bits to tell items apart by eye.
        let pick = match ranks.first() { Some(r) => r.map(Ty::Color, |p| { let b = p[0].to_bits(); [p[0], (b << 8) as f32 / u32::MAX as f32, (b << 16) as f32 / u32::MAX as f32, 1.0] }), None => zero(Ty::Color) };
        Ok(vec![Self::pix(Ty::Color, [&c, &m], |[c, m]| c.map(|v| v * m[0])), m, pick])
    }
}
