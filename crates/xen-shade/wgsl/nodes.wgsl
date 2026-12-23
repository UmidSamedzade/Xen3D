// Value nodes. After Cycles src/kernel/svm/*.h, Apache-2.0, (c) Blender Foundation.
fn n_add(a: f32, b: f32) -> f32 { return a + b; }
fn n_sub(a: f32, b: f32) -> f32 { return a - b; }
fn n_mul(a: f32, b: f32) -> f32 { return a * b; }
fn n_div(a: f32, b: f32) -> f32 { return safe_div(a, b); }
fn n_madd(a: f32, b: f32, c: f32) -> f32 { return a * b + c; }
fn n_min(a: f32, b: f32) -> f32 { return min(a, b); }
fn n_max(a: f32, b: f32) -> f32 { return max(a, b); }
fn n_pow(a: f32, b: f32) -> f32 { return safe_pow(a, b); }
fn n_less(a: f32, b: f32) -> f32 { return select(0.0, 1.0, a < b); }
fn n_greater(a: f32, b: f32) -> f32 { return select(0.0, 1.0, a > b); }
fn n_abs(a: f32) -> f32 { return abs(a); }
fn n_sqrt(a: f32) -> f32 { return safe_sqrt(a); }
fn n_floor(a: f32) -> f32 { return floor(a); }
fn n_fract(a: f32) -> f32 { return a - floor(a); }
fn n_sine(a: f32) -> f32 { return sin(a); }
fn n_cosine(a: f32) -> f32 { return cos(a); }
fn n_saturate(a: f32) -> f32 { return saturate(a); }
fn smooth_min(a: f32, b: f32, k: f32) -> f32 { if (k != 0.0) { let h = max(k - abs(a - b), 0.0) / k; return min(a, b) - h * h * h * k * (1.0 / 6.0); } return min(a, b); }
// The rarer operations; numbered as MATH_OPS in compile.rs.
fn n_math(a: f32, b: f32, c: f32, op: u32) -> f32 {
  switch (op) {
    case 0u: { return safe_log(a, b); }
    case 1u: { if (a > 0.0) { return 1.0 / sqrt(a); } return 0.0; }
    case 2u: { return exp(a); }
    case 3u: { return sign(a); }
    case 4u: { return select(0.0, 1.0, a == b || abs(a - b) <= max(c, 1.1920929e-7)); }
    case 5u: { return smooth_min(a, b, c); }
    case 6u: { return -smooth_min(-a, -b, c); }
    case 7u: { return floor(a + 0.5); }
    case 8u: { return ceil(a); }
    case 9u: { return trunc(a); }
    case 10u: { if (b != 0.0) { return a % b; } return 0.0; }
    case 11u: { if (b != 0.0) { return a - floor(a / b) * b; } return 0.0; }
    case 12u: { return wrap1(a, b, c); }
    case 13u: { return floor(safe_div(a, b)) * b; }
    case 14u: { if (b != 0.0) { let x = (a - b) / (b * 2.0); return abs((x - floor(x)) * b * 2.0 - b); } return 0.0; }
    case 15u: { return tan(a); }
    case 16u: { return asin(clamp(a, -1.0, 1.0)); }
    case 17u: { return acos(clamp(a, -1.0, 1.0)); }
    case 18u: { return atan(a); }
    case 19u: { if (a == 0.0 && b == 0.0) { return 0.0; } return atan2(a, b); }
    case 20u: { return sinh(a); }
    case 21u: { return cosh(a); }
    case 22u: { return tanh(a); }
    case 23u: { return a * (PI / 180.0); }
    case 24u: { return a * (180.0 / PI); }
    default: { return 0.0; }
  }
}
fn n_vadd(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return a + b; }
fn n_vsub(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return a - b; }
fn n_vmul(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return a * b; }
fn n_vmadd(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> vec3<f32> { return a * b + c; }
fn n_vscale(a: vec3<f32>, k: f32) -> vec3<f32> { return a * k; }
fn n_vnormalize(a: vec3<f32>) -> vec3<f32> { return safe_normalize(a); }
fn n_vdot(a: vec3<f32>, b: vec3<f32>) -> f32 { return dot(a, b); }
fn n_vlength(a: vec3<f32>) -> f32 { return sqrt(dot(a, a)); }
fn n_vdistance(a: vec3<f32>, b: vec3<f32>) -> f32 { let d = a - b; return sqrt(dot(d, d)); }
fn n_vabs(a: vec3<f32>) -> vec3<f32> { return abs(a); }
// Numbered as VECTOR_OPS in compile.rs.
fn n_vmath(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, k: f32, op: u32) -> vec3<f32> {
  switch (op) {
    case 0u: { return safe_div3(a, b); }
    case 1u: { return cross(a, b); }
    case 2u: { let l = dot(b, b); if (l != 0.0) { return b * (dot(a, b) / l); } return v3(0.0); }
    case 3u: { let n = safe_normalize(b); return a - n * (2.0 * dot(a, n)); }
    case 4u: { let n = safe_normalize(b); let d = dot(n, a); let q = 1.0 - k * k * (1.0 - d * d); if (q < 0.0) { return v3(0.0); } return k * a - (k * d + sqrt(q)) * n; }
    case 5u: { if (dot(c, b) < 0.0) { return a; } return -a; }
    case 6u: { return floor(safe_div3(a, b)) * b; }
    case 7u: { return floor(a + v3(0.5)); }
    case 8u: { return floor(a); }
    case 9u: { return ceil(a); }
    case 10u: { return vec3<f32>(n_math(a.x, b.x, 0.0, 10u), n_math(a.y, b.y, 0.0, 10u), n_math(a.z, b.z, 0.0, 10u)); }
    case 11u: { return vec3<f32>(wrap1(a.x, b.x, c.x), wrap1(a.y, b.y, c.y), wrap1(a.z, b.z, c.z)); }
    case 12u: { return a - floor(a); }
    case 13u: { return vec3<f32>(safe_pow(a.x, b.x), safe_pow(a.y, b.y), safe_pow(a.z, b.z)); }
    case 14u: { return sign(a); }
    case 15u: { return min(a, b); }
    case 16u: { return max(a, b); }
    case 17u: { return sin(a); }
    case 18u: { return cos(a); }
    case 19u: { return tan(a); }
    default: { return v3(0.0); }
  }
}
fn n_vec(x: f32, y: f32, z: f32) -> vec3<f32> { return vec3<f32>(x, y, z); }
fn n_splat(x: f32) -> vec3<f32> { return v3(x); }
fn n_average(c: vec3<f32>) -> f32 { return avg3(c); }
fn n_luminance(c: vec3<f32>) -> f32 { return lum(c); }
fn n_mix(t: f32, a: f32, b: f32) -> f32 { return a * (1.0 - t) + b * t; }
fn n_vmix(t: f32, a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return a * (1.0 - t) + b * t; }
fn n_vmix3(t: vec3<f32>, a: vec3<f32>, b: vec3<f32>) -> vec3<f32> { return a * (v3(1.0) - t) + b * t; }
fn n_vsaturate(c: vec3<f32>) -> vec3<f32> { return saturate(c); }
fn overlay1(t: f32, a: f32, b: f32) -> f32 { if (a < 0.5) { return a * (1.0 - t + 2.0 * t * b); } return 1.0 - (1.0 - t + 2.0 * t * (1.0 - b)) * (1.0 - a); }
fn divide1(t: f32, a: f32, b: f32) -> f32 { if (b != 0.0) { return (1.0 - t) * a + t * a / b; } return a; }
fn dodge1(t: f32, a: f32, b: f32) -> f32 { if (a == 0.0) { return a; } let k = 1.0 - t * b; if (k <= 0.0) { return 1.0; } return min(a / k, 1.0); }
fn burn1(t: f32, a: f32, b: f32) -> f32 { let k = 1.0 - t + t * b; if (k <= 0.0) { return 0.0; } return saturate(1.0 - (1.0 - a) / k); }
// Blend modes, numbered as BLENDS in compile.rs.
fn n_blend(t: f32, a: vec3<f32>, b: vec3<f32>, mode: u32) -> vec3<f32> {
  switch (mode) {
    case 0u: { return lerp3(a, b, t); }
    case 1u: { return lerp3(a, min(a, b), t); }
    case 2u: { return lerp3(a, a * b, t); }
    case 3u: { return vec3<f32>(burn1(t, a.x, b.x), burn1(t, a.y, b.y), burn1(t, a.z, b.z)); }
    case 4u: { return lerp3(a, max(a, b), t); }
    case 5u: { return v3(1.0) - (v3(1.0 - t) + t * (v3(1.0) - b)) * (v3(1.0) - a); }
    case 6u: { return vec3<f32>(dodge1(t, a.x, b.x), dodge1(t, a.y, b.y), dodge1(t, a.z, b.z)); }
    case 7u: { return lerp3(a, a + b, t); }
    case 8u: { return vec3<f32>(overlay1(t, a.x, b.x), overlay1(t, a.y, b.y), overlay1(t, a.z, b.z)); }
    case 9u: { let s = v3(1.0) - (v3(1.0) - b) * (v3(1.0) - a); return (1.0 - t) * a + t * ((v3(1.0) - a) * b * a + a * s); }
    case 10u: { return a + t * (2.0 * b - v3(1.0)); }
    case 11u: { return lerp3(a, abs(a - b), t); }
    case 12u: { return max(lerp3(a, a + b - 2.0 * a * b, t), v3(0.0)); }
    case 13u: { return lerp3(a, a - b, t); }
    case 14u: { return vec3<f32>(divide1(t, a.x, b.x), divide1(t, a.y, b.y), divide1(t, a.z, b.z)); }
    case 15u: { let h = rgb_to_hsv(b); if (h.y == 0.0) { return a; } let g = rgb_to_hsv(a); return lerp3(a, hsv_to_rgb(vec3<f32>(h.x, g.y, g.z)), t); }
    case 16u: { let g = rgb_to_hsv(a); if (g.y == 0.0) { return a; } return hsv_to_rgb(vec3<f32>(g.x, (1.0 - t) * g.y + t * rgb_to_hsv(b).y, g.z)); }
    case 17u: { let h = rgb_to_hsv(b); if (h.y == 0.0) { return a; } let g = rgb_to_hsv(a); return lerp3(a, hsv_to_rgb(vec3<f32>(h.x, h.y, g.z)), t); }
    case 18u: { let g = rgb_to_hsv(a); return hsv_to_rgb(vec3<f32>(g.x, g.y, (1.0 - t) * g.z + t * rgb_to_hsv(b).z)); }
    default: { return a; }
  }
}
fn clamp_either(x: f32, a: f32, b: f32) -> f32 { return clamp(x, min(a, b), max(a, b)); }
fn n_clamp(x: f32, a: f32, b: f32, range: bool) -> f32 { if (range) { return clamp_either(x, a, b); } return min(max(x, a), b); }
// mode: 0 linear, 1 stepped, 2 smoothstep, 3 smootherstep.
fn n_map_range(x: f32, a: f32, b: f32, lo: f32, hi: f32, steps: f32, mode: u32, clamp_it: bool) -> f32 {
  if (a == b) { return 0.0; }
  var f: f32;
  if (mode == 0u) { f = (x - a) / (b - a); }
  else if (mode == 1u) { f = (x - a) / (b - a); if (steps > 0.0) { f = floor(f * (steps + 1.0)) / steps; } else { f = 0.0; } }
  else {
    let l = min(a, b); let t = saturate((x - l) / (max(a, b) - l));
    if (mode == 2u) { f = (3.0 - 2.0 * t) * (t * t); } else { f = t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }
    if (a > b) { f = 1.0 - f; }
  }
  let r = lo + f * (hi - lo); if (clamp_it && mode < 2u) { return clamp_either(r, lo, hi); } return r;
}
fn n_vmap_range(x: vec3<f32>, a: vec3<f32>, b: vec3<f32>, lo: vec3<f32>, hi: vec3<f32>, steps: vec3<f32>, mode: u32, clamp_it: bool) -> vec3<f32> {
  var f = safe_div3(x - a, b - a);
  if (mode == 1u) { f = vec3<f32>(select(0.0, safe_div(floor(f.x * (steps.x + 1.0)), steps.x), steps.x > 0.0), select(0.0, safe_div(floor(f.y * (steps.y + 1.0)), steps.y), steps.y > 0.0), select(0.0, safe_div(floor(f.z * (steps.z + 1.0)), steps.z), steps.z > 0.0)); }
  else if (mode == 2u) { f = saturate(f); f = (v3(3.0) - 2.0 * f) * (f * f); }
  else if (mode == 3u) { f = saturate(f); f = f * f * f * (f * (f * 6.0 - v3(15.0)) + v3(10.0)); }
  let r = lo + f * (hi - lo); if (clamp_it && mode < 2u) { return clamp(r, min(lo, hi), max(lo, hi)); } return r;
}
fn n_bright_contrast(c: vec3<f32>, bright: f32, contrast: f32) -> vec3<f32> { return max((1.0 + contrast) * c + v3(bright - contrast * 0.5), v3(0.0)); }
fn gamma1(x: f32, g: f32) -> f32 { if (x > 0.0) { return pow(x, g); } return x; }
fn n_gamma(c: vec3<f32>, g: f32) -> vec3<f32> { if (g == 0.0) { return v3(1.0); } return vec3<f32>(gamma1(c.x, g), gamma1(c.y, g), gamma1(c.z, g)); }
fn n_invert(f: f32, c: vec3<f32>) -> vec3<f32> { return f * (v3(1.0) - c) + (1.0 - f) * c; }
fn n_hue_sat(c0: vec3<f32>, hue: f32, sat: f32, val: f32, f: f32) -> vec3<f32> {
  var c = rgb_to_hsv(c0); let h = c.x + hue + 0.5; c = hsv_to_rgb(vec3<f32>(h - floor(h), saturate(c.y * sat), c.z * val));
  return max(f * c + (1.0 - f) * c0, v3(0.0));
}
fn n_to_rgb(c: vec3<f32>, mode: u32) -> vec3<f32> { if (mode == 1u) { return hsv_to_rgb(c); } if (mode == 2u) { return hsl_to_rgb(c); } return c; }
fn n_from_rgb(c: vec3<f32>, mode: u32) -> vec3<f32> { if (mode == 1u) { return rgb_to_hsv(c); } if (mode == 2u) { return rgb_to_hsl(c); } return c; }
// Blender's scene colours differ from the fit's Rec.709 in the fourth digit.
fn scene_rgb(c: vec3<f32>) -> vec3<f32> { return max(vec3<f32>(dot(vec3<f32>(1.00015915, -2.38660382e-08, -1.68531355e-08), c), dot(vec3<f32>(-2.58746005e-09, 0.999976919, 1.44238391e-08), c), dot(vec3<f32>(9.66269464e-09, -1.19194339e-11, 0.99976005), c)), v3(0.0)); }
fn n_blackbody(t: f32) -> vec3<f32> { return scene_rgb(blackbody_fit(t)); }
// Cycles leaves out the trip through the scene's colour space, and negative light, when it folds a constant temperature.
fn n_blackbody_plain(t: f32) -> vec3<f32> { return max(blackbody_fit(t), v3(0.0)); }
fn blackbody_fit(t: f32) -> vec3<f32> {
  if (t >= 12000.0) { return (vec3<f32>(0.8262954810464208, 0.9945080501520986, 1.566307710274283)); }
  if (t < 800.0) { return (vec3<f32>(5.413294490189271, -0.20319390035873933, -0.0822535242887164)); }
  var r: vec3<f32>; var g: vec3<f32>; var b: vec4<f32>;
  if (t >= 6365.0) { r = vec3<f32>(3787.1745, 9.35907826e-6, 0.399075871); g = vec3<f32>(-500.799571, -4.59832026e-6, 1.09098763); b = vec4<f32>(6.72650283e-13, -2.73078809e-8, 4.24098264e-4, -0.752335691); }
  else if (t >= 3315.0) { r = vec3<f32>(4595.09185, 2.87495649e-5, 0.15034502); g = vec3<f32>(-1175.54822, -2.16378048e-5, 1.30408023); b = vec4<f32>(-1.61997957e-13, -1.64216008e-8, 3.86216271e-4, -0.738077418); }
  else if (t >= 1902.0) { r = vec3<f32>(4670.28036, 2.91258199e-5, 0.126703442); g = vec3<f32>(-1425.29332, -4.01150431e-5, 1.43972784); b = vec4<f32>(-1.97075738e-11, 1.75359352e-7, -2.50542825e-4, -0.0222783266); }
  else if (t >= 1449.0) { r = vec3<f32>(4094.61742, -1.27446582e-4, 0.725731635); g = vec3<f32>(-1265.71316, 4.87340896e-6, 1.27054498); b = vec4<f32>(-3.61460868e-11, 2.84822009e-7, -4.93211319e-4, 0.15672344); }
  else if (t >= 1167.0) { r = vec3<f32>(3341.43193, -4.86551192e-4, 1.76486769); g = vec3<f32>(-1023.63977, 1.2022347e-4, 0.936662319); b = vec4<f32>(-1.40949732e-11, 1.89878968e-7, -3.56632824e-4, 0.0910767778); }
  else if (t >= 965.0) { r = vec3<f32>(2488.45471, -1.11330907e-3, 3.22621544); g = vec3<f32>(-755.994277, 3.16730098e-4, 0.478306139); b = vec4<f32>(2.40430366e-11, 5.55021075e-8, -1.98503712e-4, 0.0289312858); }
  else { r = vec3<f32>(1619.19106, -2.05010916e-3, 5.02995757); g = vec3<f32>(-488.999748, 6.04330754e-4, -0.0755807526); b = vec4<f32>(5.96945309e-11, -4.85742887e-8, -9.70622247e-5, -4.07936148e-3); }
  return (vec3<f32>(r.x / t + r.y * t + r.z, g.x / t + g.y * t + g.z, ((b.x * t + b.y) * t + b.z) * t + b.w));
}
fn xyz_to_rec709(c: vec3<f32>) -> vec3<f32> { return vec3<f32>(dot(vec3<f32>(3.2409699419, -1.5373831776, -0.4986107603), c), dot(vec3<f32>(-0.9692436363, 1.8759675015, 0.0415550574), c), dot(vec3<f32>(0.0556300797, -0.2039769589, 1.0569715142), c)); }
fn n_wavelength(nm: f32) -> vec3<f32> {
  let f = (nm - 380.0) * (1.0 / 5.0); let i = i32(f); if (i < 0 || i >= 80 || !(f > -1.0)) { return v3(0.0); }
  let k = T_CIE + u32(i) * 3u; let t = f - f32(i);
  let a = vec3<f32>(xen_data(k), xen_data(k + 1u), xen_data(k + 2u)); let b = vec3<f32>(xen_data(k + 3u), xen_data(k + 4u), xen_data(k + 5u));
  return max(xyz_to_rec709(lerp3(a, b, t)) * (1.0 / 2.52), v3(0.0));
}
// Tables of `size` entries of 1 or 4 numbers starting at `base` in the program's data.
fn ramp1(base: u32, size: u32, stride: u32, x: f32, interpolate: bool, extrapolate: bool) -> f32 {
  let last = size - 1u;
  if (extrapolate && x < 0.0) { let a = xen_ramp(base); return a + (a - xen_ramp(base + stride)) * -x * f32(last); }
  if (extrapolate && x > 1.0) { let a = xen_ramp(base + last * stride); return a + (a - xen_ramp(base + (last - 1u) * stride)) * (x - 1.0) * f32(last); }
  let f = saturate(x) * f32(last); let i = min(u32(f), last); let t = f - f32(i); let a = xen_ramp(base + i * stride);
  if (interpolate && t > 0.0) { return (1.0 - t) * a + t * xen_ramp(base + (i + 1u) * stride); }
  return a;
}
fn n_color_ramp(x: f32, base: u32, size: u32, interpolate: bool) -> vec4<f32> {
  return vec4<f32>(ramp1(base, size, 4u, x, interpolate, false), ramp1(base + 1u, size, 4u, x, interpolate, false), ramp1(base + 2u, size, 4u, x, interpolate, false), ramp1(base + 3u, size, 4u, x, interpolate, false));
}
fn n_curves(f: f32, c: vec3<f32>, lo: f32, hi: f32, base: u32, size: u32, extrapolate: bool) -> vec3<f32> {
  let p = (c - v3(lo)) / (hi - lo);
  return (1.0 - f) * c + f * vec3<f32>(ramp1(base, size, 4u, p.x, true, extrapolate), ramp1(base + 1u, size, 4u, p.y, true, extrapolate), ramp1(base + 2u, size, 4u, p.z, true, extrapolate));
}
// Light distribution of a lamp (Cycles kernel/util/ies.h, Apache-2.0): turns, angles, then the light of every turn.
fn ies_down(at: u32, i: u32, n: u32, t: f32, low: bool) -> f32 {
  let b = xen_ramp(at + i); let c = xen_ramp(at + i + 1u); var a = b; var d = c;
  if (i > 0u) { a = xen_ramp(at + i - 1u); } else if (low) { a = c; }
  if (i + 2u < n) { d = xen_ramp(at + i + 2u); }
  return ies_cubic(a, b, c, d, t);
}
fn ies_cubic(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 { return 0.5 * (((d + 3.0 * (b - c) - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d)) * t + (c - a)) * t + b; }
fn n_ies(p: vec3<f32>, strength: f32, base: u32) -> f32 {
  let l = length(p); if (!(l > 0.0)) { return 0.0; } let v = acos(clamp(-p.z / l, -1.0, 1.0)); let h = atan2(p.x, p.y) + 3.1415927;
  let nh = u32(xen_ramp(base)); let nv = u32(xen_ramp(base + 1u)); let ha = base + 2u; let va = ha + nh; let low = xen_ramp(va);
  if (v < low || v >= xen_ramp(va + nv - 1u) || h < xen_ramp(ha) || h >= xen_ramp(ha + nh - 1u)) { return 0.0; }
  var i = 0u; var top = nh - 1u; for (var k = 0u; k < 32u; k++) { if (top - i <= 1u) { break; } let m = (i + top) / 2u; if (xen_ramp(ha + m) < h) { i = m; } else { top = m; } }
  var j = 0u; top = nv - 1u; for (var k = 0u; k < 32u; k++) { if (top - j <= 1u) { break; } let m = (j + top) / 2u; if (xen_ramp(va + m) < v) { j = m; } else { top = m; } }
  let s = (h - xen_ramp(ha + i)) / (xen_ramp(ha + i + 1u) - xen_ramp(ha + i)); let t = (v - xen_ramp(va + j)) / (xen_ramp(va + j + 1u) - xen_ramp(va + j)); let at = va + nv; let w = low < 1e-7;
  let b = ies_down(at + i * nv, j, nv, t, w); let c = ies_down(at + (i + 1u) * nv, j, nv, t, w); var a = b; var d = b;
  if (i > 0u) { a = ies_down(at + (i - 1u) * nv, j, nv, t, w); } if (i + 2u < nh) { d = ies_down(at + (i + 2u) * nv, j, nv, t, w); }
  return strength * max(ies_cubic(a, b, c, d, s), 0.0);
}
fn n_float_curve(f: f32, x: f32, lo: f32, hi: f32, base: u32, size: u32, extrapolate: bool) -> f32 { return (1.0 - f) * x + f * ramp1(base, size, 1u, (x - lo) / (hi - lo), true, extrapolate); }

// kind: 0 point, 1 texture, 2 vector, 3 normal.
fn n_mapping(v: vec3<f32>, loc: vec3<f32>, euler: vec3<f32>, scale: vec3<f32>, kind: u32) -> vec3<f32> {
  if (kind != 1u && euler.x == 0.0 && euler.y == 0.0 && euler.z == 0.0 && kind != 3u) { if (kind == 0u) { return v * scale + loc; } return v * scale; }
  let m = euler_matrix(euler);
  switch (kind) { case 0u: { return m * (v * scale) + loc; } case 1u: { return safe_div3(transpose(m) * (v - loc), scale); } case 2u: { return m * (v * scale); } default: { return safe_normalize(m * safe_div3(v, scale)); } }
}
fn n_rotate_euler(v: vec3<f32>, center: vec3<f32>, euler: vec3<f32>, inv: bool) -> vec3<f32> { let m = euler_matrix(euler); if (inv) { return transpose(m) * (v - center) + center; } return m * (v - center) + center; }
fn n_rotate_axis(v: vec3<f32>, center: vec3<f32>, axis: vec3<f32>, angle: f32, inv: bool) -> vec3<f32> {
  let l = sqrt(dot(axis, axis)); if (l == 0.0) { return v; } return rotate_axis(v - center, axis / l, select(angle, -angle, inv)) + center;
}
// Matrices come as their first three rows.
fn n_transform_point(p: vec3<f32>, r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>) -> vec3<f32> { let q = vec4<f32>(p, 1.0); return vec3<f32>(dot(r0, q), dot(r1, q), dot(r2, q)); }
fn n_transform_dir(p: vec3<f32>, r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>) -> vec3<f32> { return vec3<f32>(dot(r0.xyz, p), dot(r1.xyz, p), dot(r2.xyz, p)); }
// Give the rows of the inverse of the transform wanted.
fn n_transform_normal(n: vec3<f32>, r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>) -> vec3<f32> { return unit(r0.xyz * n.x + r1.xyz * n.y + r2.xyz * n.z); }
fn n_window(p: vec3<f32>, r0: vec4<f32>, r1: vec4<f32>, r3: vec4<f32>) -> vec3<f32> { let q = vec4<f32>(p, 1.0); let w = dot(r3, q); return vec3<f32>(safe_div(dot(r0, q), w), safe_div(dot(r1, q), w), 0.0); }
fn n_reflection(incoming: vec3<f32>, n: vec3<f32>) -> vec3<f32> { return n * (2.0 * dot(incoming, n)) - incoming; }
fn n_flag(flags: f32, bit: u32) -> f32 { return select(0.0, 1.0, (u32(flags) & bit) != 0u); }
fn n_negate_back(n: vec3<f32>, flags: f32) -> vec3<f32> { return select(n, -n, (u32(flags) & 256u) != 0u); }

fn fresnel_cos(c0: f32, eta: f32) -> f32 {
  let c = abs(c0); var g = eta * eta - 1.0 + c * c; if (g <= 0.0) { return 1.0; }
  g = sqrt(g); let a = (g - c) / (g + c); let b = (c * (g + c) - 1.0) / (c * (g - c) + 1.0); return 0.5 * a * a * (1.0 + b * b);
}
fn n_fresnel(ior: f32, n: vec3<f32>, incoming: vec3<f32>, flags: f32) -> f32 { let e = max(ior, 1e-5); return fresnel_cos(dot(incoming, n), select(e, 1.0 / e, (u32(flags) & 256u) != 0u)); }
fn n_layer_fresnel(blend: f32, n: vec3<f32>, incoming: vec3<f32>, flags: f32) -> f32 { let e = max(1.0 - blend, 1e-5); return fresnel_cos(dot(incoming, n), select(1.0 / e, e, (u32(flags) & 256u) != 0u)); }
fn n_layer_facing(blend: f32, n: vec3<f32>, incoming: vec3<f32>) -> f32 {
  var f = abs(dot(incoming, n)); if (blend != 0.5) { let b = clamp(blend, 0.0, 1.0 - 1e-5); f = safe_pow(f, select(0.5 / (1.0 - b), 2.0 * b, b < 0.5)); } return 1.0 - f;
}
fn n_radial_tangent(g: vec3<f32>, axis: u32) -> vec3<f32> {
  if (axis == 0u) { return vec3<f32>(0.0, 0.5 - g.z, g.y - 0.5); } if (axis == 1u) { return vec3<f32>(0.5 - g.z, 0.0, g.x - 0.5); } return vec3<f32>(0.5 - g.y, g.x - 0.5, 0.0);
}
fn n_orthogonal_tangent(n: vec3<f32>, t: vec3<f32>) -> vec3<f32> { return cross(n, unit(cross(t, n))); }
// Object-space result of a tangent-space map; w is 0 when the plain normal must be used.
fn n_normal_map_tangent(c0: vec3<f32>, strength: f32, tangent: vec4<f32>, object_normal: vec3<f32>, invert_green: bool) -> vec4<f32> {
  if (tangent.w == 0.0) { return vec4<f32>(0.0); } let smooth_normal = safe_normalize(object_normal);
  var c = 2.0 * (c0 - v3(0.5)); if (invert_green) { c.y = -c.y; }
  c = vec3<f32>(c.x * strength, c.y * strength, mix(1.0, c.z, saturate(strength)));
  return vec4<f32>(safe_normalize(tangent.xyz * c.x + tangent.w * cross(smooth_normal, tangent.xyz) * c.y + smooth_normal * c.z), 1.0);
}
fn n_or_normal(v: vec3<f32>, ok: f32, n: vec3<f32>) -> vec3<f32> { if (ok == 0.0 || is_zero3(v) || !(dot(v, v) < 1e30)) { return n; } return v; }
fn n_normal_map_vector(c: vec3<f32>, blender: bool) -> vec3<f32> { let v = 2.0 * (c - v3(0.5)); if (blender) { return vec3<f32>(v.x, -v.y, -v.z); } return v; }
fn n_normal_strength(v: vec3<f32>, n: vec3<f32>, strength: f32) -> vec3<f32> { if (strength == 1.0) { return v; } return safe_normalize(n + (v - n) * max(strength, 0.0)); }
fn n_bump(n: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, h: f32, hx: f32, hy: f32, strength0: f32, distance: f32, filter_width: f32, inv: bool) -> vec3<f32> {
  let rx = cross(dy, n); let ry = cross(n, dx); let det = dot(dx, rx); let g = (hx - h) * rx + (hy - h) * ry;
  let d = select(distance, -distance, inv); let s = max(strength0, 0.0);
  let r = safe_normalize(filter_width * abs(det) * n - d * sign1(det) * g); if (is_zero3(r)) { return n; }
  return unit(s * r + (1.0 - s) * n);
}
fn n_light_falloff(strength0: f32, smoothing: f32, t: f32, kind: u32) -> f32 {
  if (t >= 3.4e38) { return strength0; }
  var s = strength0; if (kind == 1u) { s *= t; } else if (kind == 2u) { s *= t * t; }
  if (smoothing > 0.0) { s *= t * t / (smoothing + t * t); } return s;
}
// An attribute, or the fallback when the host has none.
fn n_or_vector(a: vec4<f32>, fallback: vec3<f32>) -> vec3<f32> { if (a.w == 0.0) { return fallback; } return a.xyz; }
// Steps along dpdu and dpdv that add up to d.
fn xen_shift_uv(du: vec3<f32>, dv: vec3<f32>, d: vec3<f32>) -> vec2<f32> {
  let a = dot(du, du); let b = dot(du, dv); let c = dot(dv, dv); let k = a * c - b * b; if (k == 0.0) { return vec2<f32>(0.0); } let x = dot(d, du); let y = dot(d, dv); return vec2<f32>(c * x - b * y, a * y - b * x) / k;
}
