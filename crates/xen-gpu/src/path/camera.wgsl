// Camera rays, as xen-render's camera.rs (after Cycles, Apache-2.0).
struct Ray { o: vec3<f32>, tmin: f32, d: vec3<f32>, tmax: f32 }
fn cam_offset(u: f32) -> f32 { let x = u * 1024.0; let i = min(u32(x), 1023u); return mix(tab[i], tab[i + 1u], x - f32(i)); }
fn cam_lens(r: vec2<f32>) -> vec2<f32> {
  var b: vec2<f32>;
  if (P.cam_blades == 0.0) { b = r_disk(r); } else {
    let c = floor(r.x * P.cam_blades); var u = sqrt(r.x * P.cam_blades - c); let v = r.y * u; u = 1.0 - u; let a = R_PI / P.cam_blades;
    let p = vec2<f32>((u + v) * cos(a), (u - v) * sin(a)); let t = P.cam_rotation + c * 2.0 * a; b = vec2<f32>(cos(t) * p.x - sin(t) * p.y, sin(t) * p.x + cos(t) * p.y);
  }
  b.x *= P.cam_squeeze; return b * P.cam_aperture;
}
fn cam_fish(th: f32, u: f32, v: f32, r: f32) -> vec3<f32> { var phi = 0.0; if (r != 0.0) { phi = acos(clamp(u / r, -1.0, 1.0)); } if (v < 0.0) { phi = -phi; } return vec3<f32>(cos(th), -cos(phi) * sin(th), sin(phi) * sin(th)); }
// w = 0: outside the picture's circle.
fn cam_pano_dir(u: f32, v: f32) -> vec4<f32> {
  let a = P.cam_pano[0]; let b = P.cam_pano[1];
  switch (P.cam_kind) {
    case 2u: { let phi = a.x * u + a.y; let th = a.z * v + a.w; return vec4<f32>(sin(th) * cos(phi), sin(th) * sin(phi), cos(th), 1.0); }
    case 3u: { return vec4<f32>(1.0, tan((0.5 - u) * R_PI * 0.5), tan((v - 0.5) * R_PI * 0.5), 1.0); }
    case 4u: { let x = 2.0 * u - 1.0; let z = 2.0 * v - 1.0; if (x * x + z * z > 1.0) { return vec4<f32>(0.0); } let d = vec3<f32>(x, -r_sqrt(1.0 - x * x - z * z), z); let i = vec3<f32>(0.0, -1.0, 0.0); return vec4<f32>(2.0 * dot(d, i) * d - i, 1.0); }
    case 5u: { let x = 2.0 * u - 1.0; let y = 2.0 * v - 1.0; let r = length(vec2<f32>(x, y)); if (r > 1.0) { return vec4<f32>(0.0); } return vec4<f32>(cam_fish(r * a.x * 0.5, x, y, r), 1.0); }
    case 6u: { let x = (u - 0.5) * a.z; let y = (v - 0.5) * a.w; let r = length(vec2<f32>(x, y)); if (r > 2.0 * a.x * sin(a.y * 0.25)) { return vec4<f32>(0.0); } return vec4<f32>(cam_fish(2.0 * asin(clamp(r / (2.0 * a.x), -1.0, 1.0)), x, y, r), 1.0); }
    case 7u: { let x = (u - 0.5) * a.z; let y = (v - 0.5) * a.w; let r = length(vec2<f32>(x, y)); let th = -(a.x + r * (b.x + r * (b.y + r * (b.z + r * b.w)))); if (abs(th) > 0.5 * a.y) { return vec4<f32>(0.0); } return vec4<f32>(cam_fish(th, x, y, r), 1.0); }
    default: { let th = mix(a.x, a.y, u); return vec4<f32>(cos(th), sin(th), mix(a.z, a.w, v), 1.0); }
  }
}
fn cam_point(p: vec3<f32>) -> vec3<f32> { return (P.cam_world * vec4<f32>(p, 1.0)).xyz; }
fn cam_vector(p: vec3<f32>) -> vec3<f32> { return normalize((P.cam_world * vec4<f32>(p, 0.0)).xyz); }
// tmax < 0: no ray.
fn camera_ray(x: u32, y: u32, filter_: vec2<f32>, lens: vec2<f32>) -> Ray {
  let r = vec2<f32>(f32(x) + 0.5 + cam_offset(filter_.x), f32(y) + 0.5 + cam_offset(filter_.y)) / vec2<f32>(P.size); let s = P.cam_center + (r * 2.0 - 1.0) * P.cam_half;
  let m = vec3<f32>(1.0, 1.0, -1.0);
  if (P.cam_kind == 0u) {
    let p = vec3<f32>(s, 1.0); var o = vec3<f32>(0.0); var d = p; if (P.cam_aperture > 0.0) { o = vec3<f32>(cam_lens(lens), 0.0); d = p * P.cam_focus - o; }
    let zi = length(p); let w = cam_vector(d * m); return Ray(cam_point(o * m) + w * (P.cam_near * zi), 0.0, w, P.cam_length * zi);
  }
  if (P.cam_kind == 1u) {
    var d = vec3<f32>(0.0, 0.0, 1.0); var o = vec3<f32>(s, 0.0);
    if (P.cam_aperture > 0.0) { let l = vec3<f32>(cam_lens(lens), 0.0); d = normalize(vec3<f32>(0.0, 0.0, P.cam_focus) - l); o += l + d * (P.cam_near / d.z); } else { o.z = P.cam_near; }
    return Ray(cam_point(o * m), 0.0, cam_vector(d * m), P.cam_length);
  }
  let uv = r + P.cam_center * 0.5; let q = cam_pano_dir(uv.x, uv.y); if (q.w == 0.0) { return Ray(vec3<f32>(0.0), 0.0, vec3<f32>(0.0, 0.0, 1.0), -1.0); }
  var d = normalize(q.xyz); var o = vec3<f32>(0.0);
  if (P.cam_aperture > 0.0) { let l = cam_lens(lens); let u = r_norm_or(vec3<f32>(1.0, 0.0, 0.0) - d.x * d, vec3<f32>(0.0, 1.0, 0.0)); let v = normalize(cross(d, u)); o = u * l.x + v * l.y; d = normalize(d * P.cam_focus - o); }
  if (P.cam_kind == 4u) { o = vec3<f32>(o.x, o.z, o.y); d = vec3<f32>(d.x, d.z, d.y); } else { o = vec3<f32>(-o.y, o.z, -o.x); d = vec3<f32>(-d.y, d.z, -d.x); }
  let w = cam_vector(d); return Ray(cam_point(o) + w * P.cam_near, 0.0, w, P.cam_length);
}
fn camera_depth(p: vec3<f32>) -> f32 { if (P.cam_kind > 1u) { return distance(p, P.cam_world[3].xyz); } return -(P.cam_local * vec4<f32>(p, 1.0)).z; }
