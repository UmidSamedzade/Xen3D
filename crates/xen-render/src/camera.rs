//! Camera rays: perspective, orthographic and panoramic, with shift, clipping and depth of field. Follows Cycles (Apache-2.0).
use crate::{bvh::Ray, math::*, options::*};
use glam::{Affine3A, Mat4, Vec2, Vec3, Vec4};
use std::f32::consts::{FRAC_PI_2, PI};
use xen_core::{EvalCamera, Result, XenError};

pub enum Kind { Perspective, Orthographic, Panorama(Pano) }
pub enum Pano { Equirect([f32; 4]), Cubemap, Mirrorball, Equidistant { fov: f32 }, Equisolid { lens: f32, fov: f32, w: f32, h: f32 }, Polynomial { k: [f32; 5], fov: f32, w: f32, h: f32 }, Cylinder([f32; 4]) }
pub struct Camera {
    pub kind: Kind, pub to_world: Affine3A, pub to_camera: Affine3A,
    /// Image plane at distance 1 (orthographic: metres): centre and half size.
    pub center: Vec2, pub half: Vec2,
    pub near: f32, pub length: f32, pub focus: f32, pub aperture: f32, pub blades: f32, pub rotation: f32, pub squeeze: f32,
    pub size: Vec2, /// Pixel filter: offset by uniform number.
    pub table: Vec<f32>, /// Mean change of the ray direction a pixel (orthographic: of its origin).
    pub pixel: f32,
    /// World matrices one frame before and after, for the Vector pass.
    pub flow: Option<[Mat4; 2]>, track: Option<crate::motion::Track>, /// First and last moment of the shutter, in frames from the scene's, and how much of the time a line of pixels is exposed when they are read one after the other.
    pub shutter: Option<[f32; 2]>, pub rolling: Option<f32>,
}
/// A camera's matrix; its scale does not count.
fn rigid(m: &Affine3A) -> Affine3A { let n = |v: glam::Vec3A| v.normalize_or_zero(); Affine3A::from_cols(n(m.matrix3.x_axis), n(m.matrix3.y_axis), n(m.matrix3.z_axis), m.translation) }

/// Inverse of the filter's cumulative weight: uniform numbers in, pixel offsets out.
fn filter_table(f: Filter, width: f32) -> Vec<f32> {
    // Blender's width counts from the centre to where the filter fades out; the Gaussian reaches further still.
    let w = match f { Filter::Box => 1.0, Filter::Gaussian => 3.0 * width.max(1e-3), Filter::BlackmanHarris => 2.0 * width.max(1e-3) };
    let g = |v: f32| match f { Filter::Box => 1.0, Filter::Gaussian => { let v = v * 6.0 / w; (-2.0 * v * v).exp() } Filter::BlackmanHarris => { let v = std::f32::consts::TAU * (v / w + 0.5); 0.35875 - 0.48829 * v.cos() + 0.14128 * (2.0 * v).cos() - 0.01168 * (3.0 * v).cos() } };
    const N: usize = 4096; const M: usize = 1024; let mut cdf = vec![0.0f64; N + 1];
    for i in 0..N { cdf[i + 1] = cdf[i] + g(((i as f32 + 0.5) / N as f32 - 0.5) * w) as f64; }
    let total = cdf[N]; let mut j = 0;
    (0..=M).map(|i| { let t = total * i as f64 / M as f64; while j + 1 < N && cdf[j + 1] < t { j += 1; } let k = ((t - cdf[j]) / (cdf[j + 1] - cdf[j]).max(1e-300)).clamp(0.0, 1.0); ((j as f64 + k) / N as f64 - 0.5) as f32 * w }).collect()
}
impl Camera {
    pub fn new(c: &EvalCamera, o: &RenderOptions) -> Result<Self> {
        let p = &c.camera.props; let (w, h) = (o.width as f32, o.height as f32); let (rx, ry) = (w * o.pixel_aspect[0], h * o.pixel_aspect[1]);
        let fit = p.str("sensor_fit"); let across = match fit { "HORIZONTAL" => true, "VERTICAL" => false, _ => rx >= ry };
        let sensor = if fit == "VERTICAL" { p.f32("sensor_height") } else { p.f32("sensor_width") };
        // Half size of the picture in units of the side that fits the sensor.
        let shape = if across { Vec2::new(1.0, ry / rx) } else { Vec2::new(rx / ry, 1.0) }; let shift = Vec2::new(p.f32("shift_x"), p.f32("shift_y")) * 2.0;
        let lens = p.f32("lens").max(1e-3); let (kind, k) = match p.str("type") {
            "ORTHO" => (Kind::Orthographic, p.f32("ortho_scale") * 0.5),
            "PANO" => {
                let (sw, sh) = (sensor * shape.x, sensor * shape.y);
                (Kind::Panorama(match p.str("panorama_type") {
                    "EQUIRECTANGULAR" => { let (a, b, c, d) = (p.f32("longitude_min"), p.f32("longitude_max"), p.f32("latitude_min"), p.f32("latitude_max")); Pano::Equirect([a - b, -a, c - d, -c + FRAC_PI_2]) }
                    "EQUIANGULAR_CUBEMAP_FACE" => Pano::Cubemap, "MIRRORBALL" => Pano::Mirrorball, "FISHEYE_EQUIDISTANT" => Pano::Equidistant { fov: p.f32("fisheye_fov") },
                    "FISHEYE_EQUISOLID" => Pano::Equisolid { lens: p.f32("fisheye_lens"), fov: p.f32("fisheye_fov"), w: sw, h: sh },
                    "FISHEYE_LENS_POLYNOMIAL" => Pano::Polynomial { k: [0, 1, 2, 3, 4].map(|i| p.f32(&format!("fisheye_polynomial_k{i}"))), fov: p.f32("fisheye_fov"), w: sw, h: sh },
                    "CENTRAL_CYLINDRICAL" => { let r = p.f32("central_cylindrical_radius").max(1e-6); Pano::Cylinder([-p.f32("central_cylindrical_range_u_min"), -p.f32("central_cylindrical_range_u_max"), p.f32("central_cylindrical_range_v_min") / r, p.f32("central_cylindrical_range_v_max") / r]) }
                    k => return Err(XenError::unsupported(format!("panorama type '{k}'"))),
                }), 1.0)
            }
            "PERSP" => (Kind::Perspective, sensor / (2.0 * lens)), k => return Err(XenError::unsupported(format!("camera type '{k}'"))),
        };
        let to_world = rigid(&Affine3A::from_mat4(c.matrix));
        if to_world.matrix3.determinant().abs() < 1e-6 { return Err(XenError::invalid("the camera's matrix is flat: give it a scale that is not zero")); }
        let dof = &c.camera.dof; let on = c.focus.is_some(); let f = dof.f32("aperture_fstop").max(1e-5); let blades = dof.i32("aperture_blades");
        let mut s = Self {
            aperture: if !on { 0.0 } else if matches!(kind, Kind::Orthographic) { 1.0 / (2.0 * f) } else { lens * 1e-3 / (2.0 * f) }, kind, to_camera: to_world.inverse(), to_world, center: shift * k, half: shape * k,
            near: p.f32("clip_start"), length: (p.f32("clip_end") - p.f32("clip_start")).max(0.0), focus: c.focus.unwrap_or(1.0).max(1e-5), blades: if blades >= 3 { blades as f32 } else { 0.0 }, rotation: dof.f32("aperture_rotation"), squeeze: 1.0 / dof.f32("aperture_ratio").max(1e-5),
            size: Vec2::new(w, h), table: filter_table(o.filter, o.filter_width), pixel: 0.0,
            flow: c.motion.as_ref().filter(|m| o.shutter.is_none() && m.matrices.len() == 3).map(|m| [m.matrices[0], m.matrices[2]]),
            track: c.motion.as_ref().filter(|_| o.shutter.is_some()).and_then(|m| crate::motion::Track::new(&m.times, &m.matrices.iter().map(|m| rigid(&Affine3A::from_mat4(*m)).into()).collect::<Vec<_>>())), shutter: o.shutter, rolling: o.rolling_shutter,
        };
        s.pixel = match s.kind {
            Kind::Orthographic => (s.half.x / w + s.half.y / h).abs(),
            Kind::Perspective => { let d = Vec3::new(s.center.x, s.center.y, 1.0); let u = d.normalize(); 0.5 * (((d + Vec3::X * (2.0 * s.half.x / w)).normalize() - u).length() + ((d + Vec3::Y * (2.0 * s.half.y / h)).normalize() - u).length()) }
            Kind::Panorama(_) => PI / w.max(h),
        };
        Ok(s)
    }
    fn offset(&self, u: f32) -> f32 { let x = u * (self.table.len() - 1) as f32; let i = (x as usize).min(self.table.len() - 2); mix(self.table[i], self.table[i + 1], x - i as f32) }
    fn lens(&self, r: Vec2) -> Vec2 {
        let mut b = if self.blades == 0.0 { disk(r) } else {
            let c = (r.x * self.blades).floor(); let u = (r.x * self.blades - c).sqrt(); let v = r.y * u; let u = 1.0 - u; let a = PI / self.blades;
            let p = Vec2::new((u + v) * a.cos(), (u - v) * a.sin()); Vec2::from_angle(self.rotation + c * 2.0 * a).rotate(p)
        };
        b.x *= self.squeeze; b * self.aperture
    }
    /// Pixel that a point falls on, with the camera at `m` (None: where it is).
    pub fn project(&self, m: Option<&Mat4>, p: Vec3) -> Vec2 {
        let q = match m { None => self.to_camera, Some(m) => rigid(&Affine3A::from_mat4(*m)).inverse() }.transform_point3(p); let q = Vec3::new(q.x, q.y, -q.z);
        let s = match &self.kind { Kind::Perspective => if q.z == 0.0 { return Vec2::ZERO } else { q.truncate() / q.z }, Kind::Orthographic => q.truncate(), Kind::Panorama(p) => { let d = q.normalize_or_zero(); return match p { Pano::Equirect(r) => { let v = Vec3::new(d.z, -d.x, d.y); Vec2::new((v.y.atan2(v.x) - r[1]) / r[0], (v.z.clamp(-1.0, 1.0).acos() - r[3]) / r[2]) * self.size } _ => Vec2::ZERO }; } };
        ((s - self.center) / self.half * 0.5 + 0.5) * self.size
    }
    /// World to camera one frame before, now and one frame after, as `project` uses them.
    pub fn views(&self) -> [Affine3A; 3] { let at = |k: usize| self.flow.as_ref().map_or(self.to_camera, |m| rigid(&Affine3A::from_mat4(m[k])).inverse()); [at(0), self.to_camera, at(1)] }
    pub fn way(&self) -> Option<&crate::motion::Track> { self.track.as_ref() }
    pub fn moves(&self) -> bool { self.track.is_some() }
    /// The moment a pixel of row `y` is taken at, for a uniform number.
    pub fn time(&self, y: u32, u: f32) -> f32 {
        let Some([a, b]) = self.shutter else { return 0.0 }; let mut t = u;
        if let Some(d) = self.rolling { let row = 1.0 - y as f32 / self.size.y; t = if d != 0.0 { (t - 0.5) * d + (row - 0.5) * (1.0 - d) + 0.5 } else { row }; } a + (b - a) * t
    }
    /// The ray of a pixel through a point of the filter and of the lens. None outside a fisheye's circle.
    pub fn ray(&self, x: u32, y: u32, filter: Vec2, lens: Vec2, time: f32) -> Option<Ray> {
        let to_world = self.track.as_ref().map_or(self.to_world, |t| t.matrix(time));
        let r = Vec2::new(x as f32 + 0.5 + self.offset(filter.x), y as f32 + 0.5 + self.offset(filter.y)) / self.size;
        // Camera space here looks along +Z; Blender's looks along -Z.
        let world = |o: Vec3, d: Vec3| (to_world.transform_point3(o * Vec3::new(1.0, 1.0, -1.0)), to_world.transform_vector3(d * Vec3::new(1.0, 1.0, -1.0)).normalize());
        let s = self.center + (r * 2.0 - 1.0) * self.half;
        match &self.kind {
            Kind::Perspective => {
                let p = Vec3::new(s.x, s.y, 1.0); let (mut o, mut d) = (Vec3::ZERO, p); if self.aperture > 0.0 { let l = self.lens(lens); o = Vec3::new(l.x, l.y, 0.0); d = p * self.focus - o; }
                let zi = p.length(); let (o, d) = world(o, d); Some(Ray { o: o + d * (self.near * zi), d, tmin: 0.0, tmax: self.length * zi, time })
            }
            Kind::Orthographic => {
                let mut d = Vec3::Z; let mut o = Vec3::new(s.x, s.y, 0.0);
                if self.aperture > 0.0 { let l = self.lens(lens); let l = Vec3::new(l.x, l.y, 0.0); d = (Vec3::Z * self.focus - l).normalize(); o += l + d * (self.near / d.z); } else { o.z = self.near; }
                let (o, d) = world(o, d); Some(Ray { o, d, tmin: 0.0, tmax: self.length, time })
            }
            Kind::Panorama(p) => {
                let uv = r + self.center * 0.5; let mut d = p.dir(uv.x, uv.y)?.normalize(); let mut o = Vec3::ZERO;
                if self.aperture > 0.0 { let l = self.lens(lens); let u = (Vec3::X - d.x * d).try_normalize().unwrap_or(Vec3::Y); let v = d.cross(u).normalize(); o = u * l.x + v * l.y; d = (d * self.focus - o).normalize(); }
                // Panoramas look along +X with Z up; the mirror ball is seen along +Y.
                let t = |v: Vec3| if matches!(p, Pano::Mirrorball) { Vec3::new(v.x, v.z, v.y) } else { Vec3::new(-v.y, v.z, -v.x) };
                let (o, d) = (to_world.transform_point3(t(o)), to_world.transform_vector3(t(d)).normalize()); Some(Ray { o: o + d * self.near, d, tmin: 0.0, tmax: self.length, time })
            }
        }
    }
    pub fn position(&self) -> Vec3 { self.to_world.translation.into() }
    /// Blender's Z pass: along the view axis, or the distance for panoramas.
    pub fn depth(&self, p: Vec3) -> f32 { if matches!(self.kind, Kind::Panorama(_)) { p.distance(self.position()) } else { -self.to_camera.transform_point3(p).z } }
    pub fn info(&self) -> xen_shade::CameraInfo {
        let (c, h) = (self.center, self.half); let bias = Mat4::from_cols(Vec4::new(0.5 / h.x, 0.0, 0.0, 0.0), Vec4::new(0.0, 0.5 / h.y, 0.0, 0.0), Vec4::Z, Vec4::new(0.0, 0.0, 0.0, 1.0));
        let off = 0.5 - c * 0.5 / h;
        let to_window = match self.kind {
            Kind::Orthographic => Mat4::from_translation(Vec3::new(off.x, off.y, 0.0)) * bias,
            // x / -z spans the picture; w = -z.
            _ => Mat4::from_cols(Vec4::new(0.5 / h.x, 0.0, 0.0, 0.0), Vec4::new(0.0, 0.5 / h.y, 0.0, 0.0), Vec4::new(-off.x, -off.y, 1.0, -1.0), Vec4::ZERO),
        };
        let (to_camera, to_world) = (Mat4::from(self.to_camera), Mat4::from(self.to_world)); xen_shade::CameraInfo { to_camera, to_world, to_window: to_window * to_camera }
    }
}
impl Pano {
    fn dir(&self, u: f32, v: f32) -> Option<Vec3> {
        let fish = |th: f32, u: f32, v: f32, r: f32| { let phi = if r == 0.0 { 0.0 } else { (u / r).clamp(-1.0, 1.0).acos() }; let phi = if v < 0.0 { -phi } else { phi }; Vec3::new(th.cos(), -phi.cos() * th.sin(), phi.sin() * th.sin()) };
        match *self {
            Self::Equirect(r) => { let (phi, th) = (r[0] * u + r[1], r[2] * v + r[3]); Some(Vec3::new(th.sin() * phi.cos(), th.sin() * phi.sin(), th.cos())) }
            Self::Cubemap => Some(Vec3::new(1.0, ((0.5 - u) * FRAC_PI_2).tan(), ((v - 0.5) * FRAC_PI_2).tan())),
            Self::Mirrorball => { let (x, z) = (2.0 * u - 1.0, 2.0 * v - 1.0); if x * x + z * z > 1.0 { return None; } let d = Vec3::new(x, -safe_sqrt(1.0 - x * x - z * z), z); let i = -Vec3::Y; Some(2.0 * d.dot(i) * d - i) }
            Self::Equidistant { fov } => { let (u, v) = (2.0 * u - 1.0, 2.0 * v - 1.0); let r = u.hypot(v); (r <= 1.0).then(|| fish(r * fov * 0.5, u, v, r)) }
            Self::Equisolid { lens, fov, w, h } => { let (u, v) = ((u - 0.5) * w, (v - 0.5) * h); let r = u.hypot(v); (r <= 2.0 * lens * (fov * 0.25).sin()).then(|| fish(2.0 * (r / (2.0 * lens)).asin(), u, v, r)) }
            Self::Polynomial { k, fov, w, h } => { let (u, v) = ((u - 0.5) * w, (v - 0.5) * h); let r = u.hypot(v); let th = -(k[0] + r * (k[1] + r * (k[2] + r * (k[3] + r * k[4])))); (th.abs() <= 0.5 * fov).then(|| fish(th, u, v, r)) }
            Self::Cylinder(r) => { let (th, z) = (mix(r[0], r[1], u), mix(r[2], r[3], v)); Some(Vec3::new(th.cos(), th.sin(), z)) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cam(f: impl Fn(&mut xen_core::Camera)) -> Camera {
        let mut d = xen_core::Document::new(); let c = d.new_camera("c"); let o = d.add_object("c", xen_core::ObjectData::Camera(c)); let mut camera = d.cameras.get(c).unwrap().clone(); f(&mut camera);
        Camera::new(&EvalCamera { motion: None, object: o, camera, matrix: Mat4::IDENTITY, focus: None }, &RenderOptions { width: 200, height: 100, filter: Filter::Box, ..Default::default() }).unwrap()
    }
    #[test]
    fn field_of_view_shift_and_window() {
        let c = cam(|_| {}); let r = c.ray(199, 50, Vec2::new(1.0, 0.0), Vec2::ZERO, 0.0).unwrap();
        // 36 mm sensor, 50 mm lens: the right edge is at x/z = 0.36.
        assert!((r.d.x / -r.d.z - 0.36).abs() < 1e-5 && r.d.y.abs() < 1e-5, "{r:?}"); assert!((r.o.z + 0.1).abs() < 1e-6);
        let c = cam(|c| { c.props.set("shift_x", 0.25).unwrap(); c.props.set("shift_y", 0.1).unwrap(); }); let r = c.ray(99, 50, Vec2::new(1.0, 0.0), Vec2::ZERO, 0.0).unwrap(); assert!((r.d.x / -r.d.z - 0.18).abs() < 1e-5 && (r.d.y / -r.d.z - 0.072).abs() < 1e-5);
        for k in ["PERSP", "ORTHO"] { let c = cam(|c| { c.props.set("type", k).unwrap(); c.props.set("shift_x", 0.1).unwrap(); }); let r = c.ray(30, 80, Vec2::splat(0.5), Vec2::ZERO, 0.0).unwrap(); let q = c.info().to_window * (r.o + r.d * 3.0).extend(1.0); assert!((q.x / q.w - 30.5 / 200.0).abs() < 1e-4 && (q.y / q.w - 80.5 / 100.0).abs() < 1e-4, "{k} {q}"); }
    }
    #[test]
    fn filter_has_the_right_spread() {
        // Blackman-Harris of width 1.5: symmetric, inside +-1.5, with the standard deviation that quadrature gives.
        let t = filter_table(Filter::BlackmanHarris, 1.5); let n = t.len() as f32; let mean = t.iter().sum::<f32>() / n; let sd = (t.iter().map(|x| x * x).sum::<f32>() / n).sqrt();
        let (mut a, mut b) = (0.0f64, 0.0); for i in 0..10000 { let x = (i as f64 + 0.5) / 10000.0; let v = std::f64::consts::TAU * x; let g = 0.35875 - 0.48829 * v.cos() + 0.14128 * (2.0 * v).cos() - 0.01168 * (3.0 * v).cos(); a += g; b += g * ((x - 0.5) * 3.0).powi(2); }
        assert!(mean.abs() < 1e-4 && (sd as f64 - (b / a).sqrt()).abs() < 4e-3, "{mean} {sd}"); assert!(t[0] >= -1.5 && t[t.len() - 1] <= 1.5001);
    }
}
