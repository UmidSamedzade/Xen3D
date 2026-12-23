//! Nodes that move pixels, and those that tell or set where a picture lies.
use crate::{blur::{build, Bokeh, Grid}, eval::*, image::*};
use rayon::prelude::*;
use xen_core::{glam::{Affine2, Mat2, Mat3, Vec2, Vec3}, Result};

/// Projection of the unit square onto four corners (Heckbert 1989): lower left, lower right, upper right, upper left.
fn square_to(p: [Vec2; 4]) -> Mat3 {
    let s = p[0] - p[1] + p[2] - p[3]; let (a, b) = (p[1] - p[2], p[3] - p[2]); let det = a.perp_dot(b); let (g, h) = if det != 0.0 { (s.perp_dot(b) / det, a.perp_dot(s) / det) } else { (0.0, 0.0) };
    Mat3::from_cols(Vec3::new(p[1].x - p[0].x + g * p[1].x, p[1].y - p[0].y + g * p[1].y, g), Vec3::new(p[3].x - p[0].x + h * p[3].x, p[3].y - p[0].y + h * p[3].y, h), Vec3::new(p[0].x, p[0].y, 1.0))
}
fn xy(p: P) -> Vec2 { Vec2::new(p[0], p[1]) }
/// Reads `c` for every pixel of `d` at the place `f` gives; how the places spread sets how much is averaged.
fn place(c: &Value, d: Domain, f: impl Fn(usize, usize) -> Option<Vec2> + Sync) -> Vec<P> {
    let s = c.sampler(); let wide = s.interp == Interp::Anisotropic; build(d, |x, y| { let (x, y) = (x as usize, y as usize); let Some(p) = f(x, y) else { return [0.0; 4] };
        // Differences within blocks of two by two pixels.
        let step = |dx: usize, dy: usize| { let (a, b) = ((x & !dx, y & !dy), ((x | dx).min(d.w - 1), (y | dy).min(d.h - 1))); match (f(a.0, a.1), f(b.0, b.1)) { (Some(a), Some(b)) => b - a, _ => Vec2::ZERO } }; s.at(p, if wide { [step(1, 0), step(0, 1)] } else { [Vec2::ZERO; 2] }) })
}

impl<'a> Ev<'a> {
    pub fn warp(&mut self, at: At<'a>) -> Result<Option<Vec<Value>>> {
        let n = at.node; let kind = n.idname.strip_prefix("CompositorNode").unwrap_or(&n.idname);
        macro_rules! get { ($($k:literal),*) => { ($(self.get(at, $k)?),*) } }
        let single = |v: Value| Ok(Some(vec![v])); let vec2 = |a: f32, b: f32| [a, b, 0.0, 1.0];
        match kind {
            "Translate" => { let (c, x, y) = get!("Image", "X", "Y"); let (i, e) = self.options(at)?; single(c.moved(translation(x.f(), y.f())).with_options(i, e)) }
            "Rotate" => { let (c, a) = get!("Image", "Angle"); let (i, e) = self.options(at)?; single(turned(c, Mat2::from_angle(a.f())).with_options(i, e)) }
            "Transform" => { let (c, x, y, a, s) = get!("Image", "X", "Y", "Angle", "Scale"); let (i, e) = self.options(at)?; single(c.moved(Affine2::from_scale_angle_translation(Vec2::splat(s.f()), a.f(), Vec2::new(x.f(), y.f()))).with_options(i, e)) }
            "Scale" => {
                let (c, t, x, y, fit) = get!("Image", "Type", "X", "Y", "Frame Type"); let (i, e) = self.options(at)?; let Some(d) = c.dom else { return single(c) }; let t = t.text.unwrap_or_else(|| "Relative".into()); let (w, h) = { let d = d.upright(); (d.w as f32, d.h as f32) };
                if matches!(&*t, "Relative" | "Absolute") && !(x.is_single() && y.is_single()) {
                    let c = c.upright().with_options(i, e); let d = d.upright(); let (x, y) = (x.on(d), y.on(d)); let m = Vec2::new(d.w as f32, d.h as f32) * 0.5; let k = if &*t == "Absolute" { Vec2::new(w, h) } else { Vec2::ONE };
                    let px = place(&c, d, |u, v| { let i = v * d.w + u; let s = Vec2::new(x.at(i)[0], y.at(i)[0]) / k; if s.x == 0.0 || s.y == 0.0 { None } else { Some((Vec2::new(u as f32 + 0.5, v as f32 + 0.5) - m) / s + m) } }); return single(Value::image(Ty::Color, d, px));
                }
                let r = self.env.size.map(|v| v as f32); let s = match &*t {
                    "Relative" => Vec2::new(x.f(), y.f()), "Absolute" => Vec2::new(x.f() / w, y.f() / h), "Scene Size" => Vec2::splat(self.env.percentage), _ => { let s = Vec2::new(r[0] / w, r[1] / h); match fit.text.as_deref() { Some("Fit") => Vec2::splat(s.min_element()), Some("Crop") => Vec2::splat(s.max_element()), _ => s } }
                }; single(turned(c, Mat2::from_diagonal(s)).with_options(i, e))
            }
            "Flip" => { let (c, x, y) = get!("Image", "Flip X", "Flip Y"); let c = c.upright(); let (x, y) = (x.b(), y.b()); let Some(d) = c.dom else { return single(c) }; let g = Grid::new(&c.px, d); let px = build(d, |a, b| g.at(if x { g.w - 1 - a } else { a }, if y { g.h - 1 - b } else { b })); single(Value { px: px.into(), ..c }) }
            "Crop" => {
                let (c, x, y, w, h, alpha) = get!("Image", "X", "Y", "Width", "Height", "Alpha Crop"); let c = c.upright(); let Some(d) = c.dom else { return single(c) }; let (x0, y0) = (x.i().clamp(0, d.w as i32) as usize, y.i().clamp(0, d.h as i32) as usize); let (x1, y1) = ((x0 as i64 + w.i().max(0) as i64).min(d.w as i64) as usize, (y0 as i64 + h.i().max(0) as i64).min(d.h as i64) as usize); let g = Grid::new(&c.px, d);
                if alpha.b() { let px = build(d, |x, y| if (x0..x1).contains(&(x as usize)) && (y0..y1).contains(&(y as usize)) { g.at(x, y) } else { [0.0; 4] }); return single(Value { px: px.into(), ..c }); }
                if x1 <= x0 || y1 <= y0 { return single(zero(Ty::Color)); } let e = Domain { w: x1 - x0, h: y1 - y0, ..d }; let px = build(e, |x, y| g.at(x + x0 as i64, y + y0 as i64)); single(Value { px: px.into(), dom: Some(e), ..c })
            }
            "CornerPin" => {
                let (c, ul, ur, ll, lr) = get!("Image", "Upper Left", "Upper Right", "Lower Left", "Lower Right"); let (i, e) = self.options(at)?; let Some(d) = c.dom.map(|d| d.upright()) else { return Ok(Some(vec![c, Value::float(1.0)])) }; let c = c.upright().with_options(i, e); let q = [&ll, &lr, &ur, &ul].map(|v| xy(v.first())); let m = square_to(q);
                if m.determinant().abs() < 1e-12 || !m.is_finite() { return Ok(Some(vec![c.with_options(Interp::Bilinear, [Ext::Clip; 2]), Value::float(1.0)])); } let m = m.inverse(); let s = Vec2::new(d.w as f32, d.h as f32); let uv = |x: usize, y: usize| { let p = m * Vec3::new((x as f32 + 0.5) / s.x, (y as f32 + 0.5) / s.y, 1.0); if p.z == 0.0 { None } else { Some(p.truncate() / p.z) } }; let px = place(&c, d, |x, y| uv(x, y).map(|p| p * s));
                let clip = e.map(|e| e == Ext::Clip); let on = build(d, |x, y| { let v = uv(x as usize, y as usize).is_some_and(|p| (!clip[0] || (0.0..=1.0).contains(&p.x)) && (!clip[1] || (0.0..=1.0).contains(&p.y))) as u8 as f32; [v, v, v, 1.0] }); let on = Value::image(Ty::Float, d, on); let on = if clip[0] || clip[1] { crate::smaa::smooth(&on) } else { on };
                let c = Value::image(Ty::Color, d, px); Ok(Some(vec![if clip[0] || clip[1] { Self::pix(Ty::Color, [&c, &on], |[c, m]| c.map(|v| v * m[0])) } else { c }, on]))
            }
            "Displace" => { let (c, v) = get!("Image", "Displacement"); let (i, e) = self.options(at)?; let c = c.upright().with_options(i, e); let Some(d) = c.dom else { return single(c) }; let v = v.on(d); let px = place(&c, d, |x, y| Some(Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - xy(v.at(y * d.w + x)))); single(Value::image(Ty::Color, d, px)) }
            "MapUV" => { let (c, uv) = get!("Image", "UV"); let (i, e) = self.options(at)?; let c = c.upright().with_options(i, e); let Some(s) = c.dom else { return single(c) }; let uv = uv.upright(); let s = Vec2::new(s.w as f32, s.h as f32); let Some(d) = uv.dom else { let p = uv.first(); let v = c.sampler().at(xy(p) * s, [Vec2::ZERO; 2]); return single(Value::one(Ty::Color, v.map(|v| v * p[2]))) };
                let mut px = place(&c, d, |x, y| Some(xy(uv.at(y * d.w + x)) * s)); px.par_iter_mut().zip(uv.px.par_iter()).for_each(|(o, u)| *o = o.map(|v| v * u[2])); single(Value::image(Ty::Color, d, px)) }
            "Lensdist" => self.lens(at).map(|v| Some(vec![v])),
            "DBlur" => {
                let (c, k, m, r, s, a, t) = get!("Image", "Samples", "Center", "Rotation", "Scale", "Translation Amount", "Translation Direction"); let c = c.upright(); let Some(d) = c.dom else { return single(c) }; let n = 1 << k.i().clamp(0, 10); let z = Vec2::new(d.w as f32, d.h as f32); let m = xy(m.first()) * z; let go = Vec2::from_angle(-t.f()) * -a.f() * z.length();
                let w: Vec<(Mat2, f32, Vec2)> = (0..=n).map(|i| { let t = i as f32 / n as f32; (Mat2::from_angle(-r.f() * t), 1.0 / (1.0 + (s.f() - 1.0) * t), go * t) }).collect(); let q = c.sampler(); let k = 1.0 / w.len() as f32; let px = build(d, |x, y| { let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - m; let mut o = [0.0; 4]; for (r, s, t) in &w { add(&mut o, q.bilinear(*r * (p * *s - *t) + m), k); } o }); single(Value::image(Ty::Color, d, px))
            }
            "ImageInfo" => { let c = self.get(at, "Image")?; let Some(d) = c.dom else { return Ok(Some(vec![zero(Ty::IntVec), zero(Ty::IntVec), zero(Ty::Vec), zero(Ty::Float), Value::one(Ty::Vec, vec2(1.0, 1.0))])) }; let u = d.upright(); let a = d.m.matrix2; let two = |t, v: Vec2| Value::one(t, vec2(v.x, v.y)); let size = |d: Domain| two(Ty::IntVec, Vec2::new(d.w as f32, d.h as f32)); Ok(Some(vec![size(u), size(d), two(Ty::Vec, d.m.translation), Value::float(a.x_axis.y.atan2(a.x_axis.x)), two(Ty::Vec, Vec2::new(a.x_axis.length(), a.y_axis.length()))])) }
            "ImageCoordinates" => {
                let c = self.get(at, "Image")?; let Some(d) = c.dom else { return Ok(Some(vec![zero(Ty::Vec), zero(Ty::Vec), zero(Ty::IntVec)])) }; let (w, h) = (d.w as f32, d.h as f32); let big = w.max(h) * 0.5; let make = |t: Ty, f: &(dyn Fn(f32, f32) -> P + Sync)| Value::image(t, d, build(d, |x, y| f(x as f32, y as f32)));
                Ok(Some(vec![make(Ty::Vec, &|x, y| vec2((x + 0.5 - w * 0.5) / big, (y + 0.5 - h * 0.5) / big)), make(Ty::Vec, &|x, y| vec2((x + 0.5) / w, (y + 0.5) / h)), make(Ty::IntVec, &|x, y| vec2(x, y))]))
            }
            "BlankImage" => { let (c, s) = get!("Color", "Size"); let s = s.first(); let d = Domain::new(s[0].clamp(1.0, 65536.0) as usize, s[1].clamp(1.0, 65536.0) as usize); single(Value::image(Ty::Color, d, vec![c.first(); d.len()])) }
            "StringToImage" => { let (t, s, wrap, w) = get!("String", "Size", "Wrap", "Width"); let t = t.text.unwrap_or_else(|| "".into()); let (d, px) = (self.env.text)(n, &t, s.f(), wrap.b().then_some(w.i()))?; if d.is_empty() { return single(zero(Ty::Float)); } single(Value::image(Ty::Float, d, px)) }
            "RelativeToPixel" => {
                let c = self.get(at, "Image")?; let d = Self::domain(&[&c]).unwrap_or(self.region()); let (w, h) = (d.w as f32, d.h as f32); let float = n.props.str("data_type") == "FLOAT"; let v = self.input(at, if float { 1 } else { 0 })?; let one = |k: f32| Vec2::splat(k);
                let k = match n.props.str("reference_dimension") { "X" => one(w), "Y" => one(h), "Greater" | "GREATER" => one(w.max(h)), "Smaller" | "SMALLER" => one(w.min(h)), "Diagonal" | "DIAGONAL" => one(w.hypot(h)), _ => if float { one(w) } else { Vec2::new(w, h) } };
                Ok(Some(if float { vec![v.map(Ty::Float, |p| { let v = p[0] * k.x; [v, v, v, 1.0] }), zero(Ty::Vec)] } else { vec![zero(Ty::Float), v.map(Ty::Vec, |p| vec2(p[0] * k.x, p[1] * k.y))] }))
            }
            "SequencerStripInfo" => match &self.env.strip { Some(s) => Ok(Some(vec![Value::float(s[0]).to(Ty::Int), Value::float(s[1]).to(Ty::Int), Value::one(Ty::Vec, vec2(s[2], s[3])), Value::float(s[4]), Value::one(Ty::Vec, vec2(s[5], s[6]))])), None => Err(missing("the Sequencer Strip Info node, which only works in a strip's modifier,")) },
            _ => Ok(None),
        }
    }
    fn lens(&mut self, at: At<'a>) -> Result<Value> {
        let mut g = |k: &str| self.get(at, k); let (c, t, k, p, jitter, fit) = (g("Image")?.upright(), g("Type")?, g("Distortion")?.f(), g("Dispersion")?.f(), g("Jitter")?.b(), g("Fit")?.b()); let Some(d) = c.dom else { return Ok(c) }; let q = c.sampler(); let (w, h) = (d.w as f32, d.h as f32);
        if t.text.as_deref() == Some("Horizontal") { let e = p.clamp(0.0, 1.0) * 5.0; if e == 0.0 { return Ok(c); } return Ok(Value::image(Ty::Color, d, build(d, |x, y| { let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5); let (a, m, b) = (q.bilinear(p + Vec2::X * e), q.bilinear(p), q.bilinear(p - Vec2::X * e)); [a[0], m[1], b[2], (a[3] + m[3] + b[3]) / 3.0] }))); }
        // Red, green and blue bend differently; between them the light is gathered in steps of a pixel.
        let k = k.clamp(-0.999, 1.0); let e = p.clamp(0.0, 1.0) / 4.0; let ks = [(k + e).min(1.0), k, (k - e).max(-0.999)]; let most = ks[0]; let scale = if fit && k > 0.0 { 1.0 / (1.0 + 2.0 * most) } else { 1.0 / (1.0 + most) }; if ks == [0.0; 3] { return Ok(c); }
        let bent = move |k: f32, u: Vec2| { let r = 1.0 - 4.0 * k * u.length_squared(); if r < 0.0 { return None; } let v = u / (1.0 + r.sqrt()); Some(Vec2::new((v.x + 0.5) * w, (v.y + 0.5) * h)) };
        Ok(Value::image(Ty::Color, d, build(d, |x, y| {
            let u = Vec2::new((x as f32 + 0.5) / w - 0.5, (y as f32 + 0.5) / h - 0.5) * 2.0 * scale; let [Some(a), Some(m), Some(b)] = ks.map(|k| bent(k, u)) else { return [0.0; 4] }; if e == 0.0 { return q.bilinear(m); }
            let mut o = [0.0; 4]; let mut sum = [0.0f32; 4]; for (i, l) in [a.distance(m), m.distance(b)].into_iter().enumerate() { let n = l as i32 + 1; for s in 0..n { let f = if jitter { hash(x as u32, y as u32, (s as u32) << 1 | i as u32) } else { 0.5 }; let t = (s as f32 + f) / n as f32; let Some(p) = bent(ks[i] * (1.0 - t) + ks[i + 1] * t, u) else { continue }; let c = q.bilinear(p); for (j, w) in [(i, 1.0 - t), (i + 1, t)] { o[j] += c[j] * w; sum[j] += w; } o[3] += c[3]; sum[3] += 1.0; } }
            std::array::from_fn(|i| if sum[i] > 0.0 { o[i] / sum[i] } else { 0.0 })
        })))
    }
    /// Motion blur of a finished picture after McGuire et al. 2012 and Jimenez 2014: pixels gather along the strongest motion nearby, weighted by what covers what.
    pub fn vector_blur(&mut self, at: At<'a>) -> Result<Value> {
        let mut g = |k: &str| self.get(at, k); let (c, v, z, n, s) = (g("Image")?.upright(), g("Speed")?, g("Depth")?, g("Samples")?.i().clamp(1, 1024), g("Shutter")?.f().max(0.0) * 0.5); let Some(d) = c.dom else { return Ok(c) }; if s == 0.0 { return Ok(c); } let (v, z) = (v.on(d), z.on(d)); const T: usize = 32; let (tw, th) = (d.w.div_ceil(T), d.h.div_ceil(T));
        let both = |p: P| [Vec2::new(p[0], p[1]) * s, Vec2::new(-p[2], -p[3]) * s]; let far = |a: [Vec2; 2], b: [Vec2; 2]| [0, 1].map(|i| if b[i].length_squared() > a[i].length_squared() { b[i] } else { a[i] });
        let tiles: Vec<[Vec2; 2]> = (0..tw * th).into_par_iter().map(|t| { let (x, y) = (t % tw * T, t / tw * T); let mut m = [Vec2::ZERO; 2]; for y in y..(y + T).min(d.h) { for x in x..(x + T).min(d.w) { m = far(m, both(v.at(y * d.w + x))); } } m }).collect();
        // A tile hears of the motion of every tile that can reach it.
        let wide: Vec<[Vec2; 2]> = (0..tw * th).into_par_iter().map(|t| { let (x, y) = ((t % tw) as i64, (t / tw) as i64); let mut m = tiles[t]; for (i, o) in tiles.iter().enumerate() { let (a, b) = ((i % tw) as i64, (i / tw) as i64); let gap = ((a - x).abs().max((b - y).abs()) - 1).max(0) as f32 * T as f32; if o.iter().any(|v| v.length() > gap) { m = far(m, *o); } } m }).collect();
        let grid = |p: Vec2| (p.y.floor().clamp(0.0, d.h as f32 - 1.0) as usize) * d.w + p.x.floor().clamp(0.0, d.w as f32 - 1.0) as usize; let one = |x: f32| x.clamp(0.0, 1.0); let grid_px = Grid::new(&c.px, d); let soft = |p: Vec2| { let p = p - 0.5; let f = p.floor(); let (a, b) = (p.x - f.x, p.y - f.y); let (x, y) = (f.x as i64, f.y as i64); let mut o = [0.0; 4]; add(&mut o, grid_px.at(x, y), (1.0 - a) * (1.0 - b)); add(&mut o, grid_px.at(x + 1, y), a * (1.0 - b)); add(&mut o, grid_px.at(x, y + 1), (1.0 - a) * b); add(&mut o, grid_px.at(x + 1, y + 1), a * b); o };
        Ok(Value { px: build(d, |x, y| {
            let i = y as usize * d.w + x as usize; let m = wide[y as usize / T * tw + x as usize / T]; let c0 = c.px[i]; if m[0].length_squared() < 0.25 && m[1].length_squared() < 0.25 { return c0; } let own = both(v.at(i)); let (z0, p) = (z.at(i)[0], Vec2::new(x as f32 + 0.5, y as f32 + 0.5)); let (mut o, mut sum, mut all) = ([0.0; 4], 0.0, 0.0);
            for k in 0..2 { let l = m[k].length(); if l < 1e-6 { continue; } let vc = own[k].length(); for i in 0..n { let t = (i as f32 + 0.5) / n as f32; let at = p - m[k] * t; let j = grid(at); let (vs, zs) = (both(v.at(j))[k].length(), z.at(j)[0]); let front = one(0.5 + (z0 - zs)); let w = front * one(vs - l * t + 1.0) + (1.0 - front) * one(vc - l * t + 1.0); add(&mut o, soft(at), w); sum += w; all += 1.0; } }
            if all == 0.0 { return c0; } std::array::from_fn(|i| o[i] / all + c0[i] * (1.0 - sum / all))
        }).into(), ..c })
    }
    /// Every pixel is spread over the aperture at the size its depth gives.
    pub fn defocus(&mut self, at: At<'a>) -> Result<Value> {
        let n = at.node; let (c, z) = (self.get(at, "Image")?.upright(), self.get(at, "Z")?); let Some(d) = c.dom else { return Ok(c) }; let z = z.on(d); let most = n.props.f32("blur_max").max(0.0); let blades = match n.props.str("bokeh") { "SQUARE" => 4, "TRIANGLE" => 3, "PENTAGON" => 5, "HEXAGON" => 6, "HEPTAGON" => 7, _ => 8 }; let round = if n.props.str("bokeh") == "CIRCLE" { 1.0 } else { 0.0 };
        let r: Vec<f32> = if n.props.bool("use_zbuffer") {
            let Some([f, sensor, focus]) = self.env.camera else { return Err(missing("Defocus by depth without a scene camera")) }; let focus = focus.max(f + 1e-4); let lens = f / n.props.f32("f_stop").max(1e-3); let k = 0.5 * lens * f / (focus - f) / sensor * d.w as f32; z.px.par_iter().map(|p| (k * (p[0] - focus).abs() / p[0].max(1e-6)).min(most)).collect()
        } else { let k = n.props.f32("z_scale"); z.px.par_iter().map(|p| (p[0] * k).clamp(0.0, most)).collect() }; let r = if r.len() == 1 { vec![r[0]; d.len()] } else { r };
        let shape = Bokeh { blades, angle: n.props.f32("angle"), round, inner: 0.0, shift: 0.0 }; let g = Grid::new(&c.px, d); let big = r.par_iter().cloned().reduce(|| 0.0, f32::max); let m = big as i64; let (w, h) = (d.w as i64, d.h as i64);
        // The aperture at sizes a quarter pixel apart.
        let n_size = (big * 4.0).ceil() as usize + 1; let side = (2 * m + 1) as usize; let tables: Vec<Vec<f32>> = (0..n_size).into_par_iter().map(|k| { let r = k as f32 / 4.0; (0..side * side).map(|i| { let (x, y) = ((i % side) as i64 - m, (i / side) as i64 - m); if x.abs().max(y.abs()) as f32 > r { 0.0 } else { shape.at(-2.0 * x as f32, -2.0 * y as f32, 2.0 * (r + 0.5) + 0.15)[0] } }).collect() }).collect();
        Ok(Value { px: build(d, |x, y| { let own = r[(y * w + x) as usize]; if own < 1.0 { return g.at(x, y); } let e = own as i64; let mut o = g.at(x, y); let mut s = 1.0; for j in -e..=e { let v = (y + j).clamp(0, h - 1); for i in -e..=e { if i == 0 && j == 0 { continue; } let q = (v * w + (x + i).clamp(0, w - 1)) as usize; let k = own.min(r[q]); if (i.abs().max(j.abs())) as f32 > k { continue; } let a = tables[(k * 4.0).round() as usize][((j + m) as usize) * side + (i + m) as usize]; if a > 0.0 { add(&mut o, c.px[q], a); s += a; } } } o.map(|v| v / s) }).into(), ..c })
    }
}
/// Turned or scaled about its own centre, which stays where it is.
fn turned(mut c: Value, a: Mat2) -> Value { if let Some(d) = &mut c.dom { d.m = Affine2::from_mat2(a) * d.m; } c }
/// A number 0..1 out of three (PCG, Jarzynski & Olano 2020).
fn hash(x: u32, y: u32, z: u32) -> f32 { let mut v = [x, y, z].map(|v| v.wrapping_mul(1664525).wrapping_add(1013904223)); for _ in 0..2 { v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2])); v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0])); v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1])); v = v.map(|v| v ^ (v >> 16)); } v[0] as f32 / 4294967296.0 }
