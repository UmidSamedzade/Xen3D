// Scene-linear Rec.709 to display-encoded sRGB. Mirrors src/color.rs; settings, curves and lattices come from `xen_view_data`.
// 0 gain, 1 inverse gamma, 2 look, 3 view, 4 contrast, 5 saturation; then the look's curve (1025), Filmic's (129), its fade to grey (33), and AgX's lattice.
fn view_curve(at: u32, n: u32, x: f32) -> f32 { let p = clamp(x, 0.0, 1.0) * f32(n - 1u); let i = min(u32(p), n - 2u); return mix(xen_view_data(at + i), xen_view_data(at + i + 1u), p - f32(i)); }
fn view_lattice(x: vec3<f32>) -> vec3<f32> {
  let p = clamp(x, vec3<f32>(0.0), vec3<f32>(1.0)) * 24.0; let i = min(vec3<u32>(p), vec3<u32>(23u)); let f = p - vec3<f32>(i); let step = vec3<u32>(1u, 25u, 625u);
  var a = 0u; if (f.y > f.x) { a = 1u; } if (f.z > f[a]) { a = 2u; } var c = 2u; if (f.y <= f.x) { c = 1u; } else { c = 0u; } if (a == 2u) { c = select(0u, 1u, f.y <= f.x); } else if (f.z <= f[c]) { c = 2u; } let b = 3u - a - c;
  var k = (i.x + i.y * 25u + i.z * 625u) * 3u + 1193u; var o = view_corner(k) * (1.0 - f[a]); k += step[a] * 3u; o += view_corner(k) * (f[a] - f[b]); k += step[b] * 3u; o += view_corner(k) * (f[b] - f[c]); k += step[c] * 3u; return o + view_corner(k) * f[c];
}
fn view_corner(k: u32) -> vec3<f32> { return vec3<f32>(xen_view_data(k), xen_view_data(k + 1u), xen_view_data(k + 2u)); }
fn view_log(c: vec3<f32>) -> vec3<f32> { return (log2(max(c, vec3<f32>(1e-10))) + 12.47393) / 25.0; }
fn view_filmic(rgb: vec3<f32>) -> vec3<f32> {
  let c = clamp(rgb, vec3<f32>(1.757788e-4), vec3<f32>(5898.245)); let peak = max(c.x, max(c.y, c.z)); let x = (log2(peak) + 12.47393) / 25.0; var w = 0.0; if (x >= 0.6) { w = exp2(min(view_curve(1160u, 33u, (x - 0.6) * 2.5), 0.0)); }
  return (log2(c + (vec3<f32>(peak) - c) * w) + 12.47393) / 16.5;
}
fn view_formation(c: vec3<f32>) -> vec3<f32> {
  let x = clamp((log2(max(c, vec3<f32>(1e-10)) / 0.18) + 10.0) / 16.5, vec3<f32>(0.0), vec3<f32>(1.0)) - 0.6060606; let up = x > vec3<f32>(0.0); let scale = select(vec3<f32>(-0.56567566), vec3<f32>(0.71519829), up);
  let t = max(x * 2.4 / scale, vec3<f32>(0.0)); return scale * t / pow(1.0 + t * sqrt(t), vec3<f32>(0.6666667)) + 0.48943709;
}
fn view_srgb(c: vec3<f32>) -> vec3<f32> { let v = max(c, vec3<f32>(0.0)); return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055, v * 12.92, v < vec3<f32>(0.0031308)); }
fn xen_display(rgb: vec3<f32>) -> vec3<f32> {
  var c = select(rgb * xen_view_data(0u), vec3<f32>(0.0), rgb != rgb); let look = u32(xen_view_data(2u)); let view = u32(xen_view_data(3u));
  if (look == 1u) { let x = view_filmic(c); c = exp2(vec3<f32>(view_curve(6u, 1025u, x.x), view_curve(6u, 1025u, x.y), view_curve(6u, 1025u, x.z)) * 16.5 - 12.47393); }
  else if (look > 1u) {
    let inset = mat3x3<f32>(0.54481475, 0.14041695, 0.08881042, 0.3737874, 0.75413755, 0.17887176, 0.08139786, 0.1054455, 0.73231782); var x = view_log(inset * c);
    if (look == 2u) { let q = (x - 0.4) * xen_view_data(4u) + 0.4; x = mix(vec3<f32>(dot(q, vec3<f32>(0.2126, 0.7152, 0.0722))), q, xen_view_data(5u)); }
    else if (look == 3u) { x = vec3<f32>(view_curve(6u, 1025u, x.x), view_curve(6u, 1025u, x.y), view_curve(6u, 1025u, x.z)); }
    else { x = view_log(vec3<f32>(dot(exp2(x * 25.0 - 12.47393), vec3<f32>(0.25892354, 0.61049853, 0.13057793)))); }
    c = mat3x3<f32>(2.11447339, -0.37050427, -0.1659314, -1.02737847, 1.55292618, -0.25471553, -0.08709492, -0.18242192, 1.42064693) * exp2(x * 25.0 - 12.47393);
    c = mat3x3<f32>(1.9072483, -0.16249792, -0.12759303, -0.6929665, 1.3766553, -0.23523852, -0.21428177, -0.21415741, 1.3628316) * max(mat3x3<f32>(0.5593711, 0.07622073, 0.06552674, 0.3047833, 0.7879718, 0.16454678, 0.13584557, 0.13580747, 0.7699265) * c, vec3<f32>(1e-10));
  }
  switch (view) {
    case 1u: { c = view_srgb(c); }
    case 2u: { c = view_lattice(view_formation(mat3x3<f32>(0.53449731, 0.12964715, 0.07506851, 0.39918407, 0.75287765, 0.18142353, 0.06631861, 0.1174752, 0.74350796) * c)); }
    case 3u: { c = view_filmic(c); c = vec3<f32>(view_curve(1031u, 129u, c.x), view_curve(1031u, 129u, c.y), view_curve(1031u, 129u, c.z)); }
    case 4u: { c = view_filmic(c); }
    case 5u: {
      // Khronos PBR Neutral (Apache-2.0).
      let x = min(c.x, min(c.y, c.z)); c -= select(0.04, x - 6.25 * x * x, x < 0.08); let peak = max(c.x, max(c.y, c.z));
      if (peak >= 0.76) { let new_peak = 1.0 - 0.0576 / (peak - 0.52); c = mix(c * (new_peak / peak), vec3<f32>(new_peak), 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0)); } c = view_srgb(c);
    }
    default: {}
  }
  c = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)); let g = xen_view_data(1u); if (g != 1.0) { c = pow(c, vec3<f32>(g)); } return c;
}
