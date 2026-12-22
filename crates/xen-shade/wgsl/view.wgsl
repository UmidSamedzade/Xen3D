// Scene-linear Rec.709 to display-encoded sRGB. Mirrors src/color.rs; settings, curves and lattices come from `xen_view_data`.
// 0 gain, 1 inverse gamma, 2 look, 3 view, 4 contrast, 5 saturation, 6 points along the view's lattice, 7 where the look's lattice is; then the look's curve
// (1025), Filmic's (129), the view's lattice and the look's: Filmic's of 33 points, or the one of 37 that brings colours into gamut for AgX's.
fn view_curve(at: u32, n: u32, x: f32) -> f32 { let p = clamp(x, 0.0, 1.0) * f32(n - 1u); let i = min(u32(p), n - 2u); return mix(xen_view_data(at + i), xen_view_data(at + i + 1u), p - f32(i)); }
fn view_lattice(base: u32, n: u32, x: vec3<f32>) -> vec3<f32> {
  let p = clamp(x, vec3<f32>(0.0), vec3<f32>(1.0)) * f32(n - 1u); let i = min(vec3<u32>(p), vec3<u32>(n - 2u)); var f = p - vec3<f32>(i); var step = vec3<u32>(3u, 3u * n, 3u * n * n);
  if (f.y > f.x) { f = f.yxz; step = step.yxz; } if (f.z > f.y) { f = f.xzy; step = step.xzy; } if (f.y > f.x) { f = f.yxz; step = step.yxz; }
  let k = base + (i.x + (i.y + i.z * n) * n) * 3u; let l = k + step.x; let m = l + step.y; return view_corner(k) * (1.0 - f.x) + view_corner(l) * (f.x - f.y) + view_corner(m) * (f.y - f.z) + view_corner(m + step.z) * f.z;
}
fn view_corner(k: u32) -> vec3<f32> { return vec3<f32>(xen_view_data(k), xen_view_data(k + 1u), xen_view_data(k + 2u)); }
fn view_log(c: vec3<f32>) -> vec3<f32> { return (log2(max(c, vec3<f32>(1.17549435e-38))) + 12.47393) / 25.0; }
fn view_picture(x: vec3<f32>) -> vec3<f32> { return view_lattice(1162u, u32(xen_view_data(6u)), x); }
fn view_filmic(base: u32, rgb: vec3<f32>) -> vec3<f32> { return clamp(view_lattice(base, 33u, view_log(rgb)), vec3<f32>(0.0), vec3<f32>(1.0)); }
fn view_srgb(c: vec3<f32>) -> vec3<f32> { let v = max(c, vec3<f32>(0.0)); return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - 0.055, v * 12.92, v < vec3<f32>(0.0031308)); }
fn xen_display(rgb: vec3<f32>) -> vec3<f32> {
  var c = clamp(select(rgb * xen_view_data(0u), vec3<f32>(0.0), rgb != rgb), vec3<f32>(-1e30), vec3<f32>(1e30)); let look = u32(xen_view_data(2u)); var view = u32(xen_view_data(3u));
  if (look == 1u) { c = view_lattice(u32(xen_view_data(7u)), 33u, view_log(c));
    if (xen_view_data(4u) != 0.0) { let x = c; c = vec3<f32>(view_curve(8u, 1025u, x.x), view_curve(8u, 1025u, x.y), view_curve(8u, 1025u, x.z)); } // without a curve nothing stops at white
    if (view == 4u) { view = 0u; } else { c = exp2(c * 16.5 - 12.47393); } }
  else if (look > 1u) {
    let e = mat3x3<f32>(0.5593711, 0.076220735, 0.06552674, 0.3047833, 0.7879718, 0.16454679, 0.13584557, 0.13580747, 0.7699265) * c; let g = view_lattice(u32(xen_view_data(7u)), 37u, view_log(e));
    var x = view_log(mat3x3<f32>(0.9679715, 0.1318101, 0.046878584, 0.11789011, 0.9160784, 0.012432748, -0.08586164, -0.047888484, 0.94068867) * exp2(g * 25.0 - 12.47393));
    if (look == 2u) { let q = (x - 0.4) * xen_view_data(4u) + 0.4; x = mix(vec3<f32>(dot(q, vec3<f32>(0.2126, 0.7152, 0.0722))), q, xen_view_data(5u)); }
    else if (look == 3u) { x = vec3<f32>(view_curve(8u, 1025u, x.x), view_curve(8u, 1025u, x.y), view_curve(8u, 1025u, x.z)); }
    else { x = view_log(vec3<f32>(dot(exp2(x * 25.0 - 12.47393), vec3<f32>(0.25892354, 0.61049853, 0.13057793)))); }
    c = mat3x3<f32>(2.11447339, -0.37050427, -0.1659314, -1.02737847, 1.55292618, -0.25471553, -0.08709492, -0.18242192, 1.42064693) * exp2(x * 25.0 - 12.47393);
  }
  switch (view) {
    case 1u: { c = view_srgb(c); }
    case 2u: {
      let e = mat3x3<f32>(0.5593711, 0.076220735, 0.06552674, 0.3047833, 0.7879718, 0.16454679, 0.13584557, 0.13580747, 0.7699265) * c; let v = max(view_picture(view_log(e)), vec3<f32>(0.0));
      c = select(12.92 * pow(v, vec3<f32>(2.4)), 1.055 * v - 0.055, v > vec3<f32>(0.09047385)); // made for an exponent of 2.4, shown on an sRGB screen
    }
    case 3u: { c = view_filmic(1162u, c); c = vec3<f32>(view_curve(1033u, 129u, c.x), view_curve(1033u, 129u, c.y), view_curve(1033u, 129u, c.z)); }
    case 4u: { c = view_filmic(1162u, c); }
    case 5u: { c = view_srgb(view_picture((log2(max(c, vec3<f32>(1.17549435e-38))) + 9.0) / 19.0)); }
    default: {}
  }
  c = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)); let g = xen_view_data(1u); if (g != 1.0) { c = pow(c, vec3<f32>(g)); } return c;
}
