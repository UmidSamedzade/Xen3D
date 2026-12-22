// Sky textures; tables from src/sky.rs. Preetham: "A Practical Analytic Model for Daylight".
fn perez(base: u32, theta: f32, gamma: f32) -> f32 { let c = cos(gamma); return (1.0 + xen_ramp(base) * exp(xen_ramp(base + 1u) / cos(theta))) * (1.0 + xen_ramp(base + 2u) * exp(xen_ramp(base + 3u) * gamma) + xen_ramp(base + 4u) * c * c); }
fn sky_dir(v: vec3<f32>) -> vec2<f32> { var p = 0.0; if (v.x != 0.0 || v.y != 0.0) { p = atan2(v.x, v.y); } return vec2<f32>(acos(clamp(v.z, -1.0, 1.0)), p); }
fn n_sky_preetham(v: vec3<f32>, base: u32) -> vec3<f32> {
  let d = sky_dir(v); let sun = vec2<f32>(xen_ramp(base + 18u), xen_ramp(base + 19u));
  let gamma = acos(clamp(sin(d.x) * sin(sun.x) * cos(sun.y - d.y) + cos(d.x) * cos(sun.x), -1.0, 1.0)); let theta = min(d.x, 0.5 * PI - 0.001);
  let l = xen_ramp(base + 15u) * perez(base, theta, gamma); let x = xen_ramp(base + 16u) * perez(base + 5u, theta, gamma); let y = xen_ramp(base + 17u) * perez(base + 10u, theta, gamma);
  if (y == 0.0) { return v3(0.0); } return max(xyz_to_rec709(vec3<f32>(x / y * l, l, (1.0 - x - y) / y * l)), v3(0.0));
}
fn sky_texel(base: u32, x: u32, y: u32, w: u32) -> vec3<f32> { let i = base + 3u * (y * w + x); return vec3<f32>(xen_ramp(i), xen_ramp(i + 1u), xen_ramp(i + 2u)); }
// 12 numbers, then w x h XYZ texels: across: azimuth from the sun, up: elevation, finer at the horizon.
fn n_sky_nishita(v: vec3<f32>, base: u32, w: u32, h: u32) -> vec3<f32> {
  let d = sky_dir(v); let up = 0.5 * PI - d.x; let elevation = xen_ramp(base); let rotation = xen_ramp(base + 1u); let size = xen_ramp(base + 2u); var c = v3(0.0);
  if (size >= 0.0 && up > xen_ramp(base + 4u)) {
    let s = vec3<f32>(-cos(elevation) * sin(rotation), cos(elevation) * cos(rotation), sin(elevation)); let a = v - s; let b = v + s; let angle = 2.0 * atan2(sqrt(dot(a, a)), sqrt(dot(b, b)));
    if (angle < 0.5 * size) {
      let y = (up - elevation) / size + 0.5; let k = angle / (0.5 * size); let bottom = vec3<f32>(xen_ramp(base + 5u), xen_ramp(base + 6u), xen_ramp(base + 7u)); let top = vec3<f32>(xen_ramp(base + 8u), xen_ramp(base + 9u), xen_ramp(base + 10u));
      c = (bottom * (1.0 - y) + top * y) * xen_ramp(base + 3u) * (1.0 - 0.6 * (1.0 - sqrt(max(1.0 - k * k, 0.0))));
    }
  }
  let u = (d.y - PI + rotation) / TAU; let x = (u - floor(u)) * f32(w) - 0.5; let q = sqrt(abs(up) * 2.0 / PI) * select(1.0, -1.0, up < 0.0) * 0.5 + 0.5; let y = clamp(q * f32(h) - 0.5, 0.0, f32(h) - 1.0);
  let x0 = i32(floor(x)); let y0 = u32(y); let fx = x - f32(x0); let fy = y - f32(y0); let xa = u32((x0 + i32(w)) % i32(w)); let xb = u32((x0 + 1) % i32(w)); let yb = min(y0 + 1u, h - 1u); let t = base + 12u;
  c += (sky_texel(t, xa, y0, w) * (1.0 - fx) + sky_texel(t, xb, y0, w) * fx) * (1.0 - fy) + (sky_texel(t, xa, yb, w) * (1.0 - fx) + sky_texel(t, xb, yb, w) * fx) * fy;
  return max(xyz_to_rec709(c), v3(0.0));
}
