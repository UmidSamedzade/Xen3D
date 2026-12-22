//! The formulas behind mathutils, on plain arrays: rotation matrices are row major, quaternions are w x y z.
pub type V3 = [f64; 3];
pub type M3 = [[f64; 3]; 3];
pub type Q = [f64; 4];

pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn scale(a: V3, k: f64) -> V3 { a.map(|x| x * k) }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn len(a: V3) -> f64 { dot(a, a).sqrt() }
pub fn unit(a: V3) -> Option<V3> { let l = len(a); (l > 1e-35).then(|| scale(a, 1.0 / l)) }
/// A perpendicular vector that never vanishes for a nonzero input; its length is not one.
pub fn orthogonal(v: V3) -> V3 {
    let a = v.map(f64::abs);
    if a[0] >= a[1] && a[0] >= a[2] { [-v[1] - v[2], v[0], v[0]] } else if a[1] >= a[2] { [v[1], -v[0] - v[2], v[1]] } else { [v[2], v[2], -v[0] - v[1]] }
}
pub const I3: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
pub fn transpose(m: M3) -> M3 { [0, 1, 2].map(|i| [0, 1, 2].map(|j| m[j][i])) }
pub fn mul(a: M3, b: M3) -> M3 { [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())) }
pub fn mul_v(m: M3, v: V3) -> V3 { m.map(|r| dot(r, v)) }
pub fn det(m: M3) -> f64 { dot(m[0], cross(m[1], m[2])) }
/// Unit columns; a zero column stays zero.
pub fn normalize_cols(m: M3) -> M3 { let t = transpose(m).map(|c| unit(c).unwrap_or([0.0; 3])); transpose(t) }

pub fn q_len(q: Q) -> f64 { q.iter().map(|x| x * x).sum::<f64>().sqrt() }
/// Identity for a zero quaternion.
pub fn q_unit(q: Q) -> Q { let l = q_len(q); if l > 0.0 { q.map(|x| x / l) } else { [1.0, 0.0, 0.0, 0.0] } }
pub fn q_mul(a: Q, b: Q) -> Q {
    [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2], a[0] * b[2] + a[2] * b[0] + a[3] * b[1] - a[1] * b[3], a[0] * b[3] + a[3] * b[0] + a[1] * b[2] - a[2] * b[1]]
}
pub fn q_conj(q: Q) -> Q { [q[0], -q[1], -q[2], -q[3]] }
pub fn q_dot(a: Q, b: Q) -> f64 { (0..4).map(|i| a[i] * b[i]).sum() }
/// As the formula stands: a quaternion that is not unit length gives a matrix that is not a rotation, as Blender's `to_matrix`.
pub fn q_mat(q: Q) -> M3 {
    let [w, x, y, z] = q;
    [[1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)], [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)], [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)]]
}
pub fn q_axis_angle(axis: V3, angle: f64) -> Q { match unit(axis) { Some(a) => { let (s, c) = (angle * 0.5).sin_cos(); [c, a[0] * s, a[1] * s, a[2] * s] } None => [1.0, 0.0, 0.0, 0.0] } }
/// Rotation part of a matrix (columns normalised, a mirror removed by negating it), with w >= 0.
pub fn mat_q(m: M3) -> Q {
    let mut m = normalize_cols(m); if det(m) < 0.0 { m = m.map(|r| r.map(|x| -x)); }
    let t = m[0][0] + m[1][1] + m[2][2];
    let q = if t > 0.0 { let s = (t + 1.0).sqrt() * 2.0; [0.25 * s, (m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s] }
    else if m[0][0] >= m[1][1] && m[0][0] >= m[2][2] { let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).max(0.0).sqrt() * 2.0; if s == 0.0 { return [1.0, 0.0, 0.0, 0.0]; } [(m[2][1] - m[1][2]) / s, 0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s] }
    else if m[1][1] >= m[2][2] { let s = (1.0 - m[0][0] + m[1][1] - m[2][2]).sqrt() * 2.0; [(m[0][2] - m[2][0]) / s, (m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s] }
    else { let s = (1.0 - m[0][0] - m[1][1] + m[2][2]).sqrt() * 2.0; [(m[1][0] - m[0][1]) / s, (m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s] };
    let q = q_unit(q);
    if q[0] < 0.0 { q.map(|x| -x) } else { q }
}
pub fn q_to_axis_angle(q: Q) -> (V3, f64) {
    let q = q_unit(q); let s = (q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if s < 1e-12 { return ([0.0, 1.0, 0.0], 0.0); }
    ([q[1] / s, q[2] / s, q[3] / s], 2.0 * s.atan2(q[0]))
}
pub fn slerp(a: Q, b: Q, t: f64) -> Q {
    let mut c = q_dot(a, b); let b = if c < 0.0 { c = -c; b.map(|x| -x) } else { b };
    let (u, v) = if c < 0.9999 { let o = c.clamp(-1.0, 1.0).acos(); let s = o.sin(); (((1.0 - t) * o).sin() / s, (t * o).sin() / s) } else { (1.0 - t, t) };
    [0, 1, 2, 3].map(|i| u * a[i] + v * b[i])
}
/// Shortest rotation taking direction a to b.
pub fn q_between(a: V3, b: V3) -> Q {
    let (Some(a), Some(b)) = (unit(a), unit(b)) else { return [1.0, 0.0, 0.0, 0.0] };
    let c = cross(a, b);
    match unit(c).filter(|_| len(c) > 1e-7) { Some(ax) => q_axis_angle(ax, len(c).atan2(dot(a, b))), None if dot(a, b) > 0.0 => [1.0, 0.0, 0.0, 0.0], None => { let o = unit(orthogonal(a)).unwrap_or([1.0, 0.0, 0.0]); [0.0, o[0], o[1], o[2]] } }
}

/// Axis numbers in the order they are applied, and whether that is an odd permutation.
pub fn order_axes(o: &str) -> Option<([usize; 3], bool)> {
    Some(match o { "XYZ" => ([0, 1, 2], false), "XZY" => ([0, 2, 1], true), "YXZ" => ([1, 0, 2], true), "YZX" => ([1, 2, 0], false), "ZXY" => ([2, 0, 1], false), "ZYX" => ([2, 1, 0], true), _ => return None })
}
pub const ORDERS: [&str; 6] = ["XYZ", "XZY", "YXZ", "YZX", "ZXY", "ZYX"];
pub fn axis_mat(axis: usize, a: f64) -> M3 {
    let (s, c) = a.sin_cos(); let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut m = I3; m[i][i] = c; m[j][j] = c; m[i][j] = -s; m[j][i] = s; m
}
pub fn euler_mat(e: V3, order: &str) -> M3 { let ([a, b, c], _) = order_axes(order).unwrap_or(([0, 1, 2], false)); mul(axis_mat(c, e[c]), mul(axis_mat(b, e[b]), axis_mat(a, e[a]))) }
pub fn euler_q(e: V3, order: &str) -> Q {
    let ([a, b, c], _) = order_axes(order).unwrap_or(([0, 1, 2], false));
    let q = |i: usize| { let (s, k) = (e[i] * 0.5).sin_cos(); let mut q = [k, 0.0, 0.0, 0.0]; q[i + 1] = s; q };
    q_mul(q(c), q_mul(q(b), q(a)))
}
/// Both Euler solutions of a rotation matrix (Shoemake, "Euler Angle Conversion", Graphics Gems IV).
fn euler_pair(m: M3, order: &str) -> [V3; 2] {
    let ([i, j, k], odd) = order_axes(order).unwrap_or(([0, 1, 2], false)); let m = normalize_cols(m); let s = if odd { -1.0 } else { 1.0 };
    let cy = m[i][i].hypot(m[j][i]); let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
    if cy <= 16.0 * f32::EPSILON as f64 { a[i] = (-s * m[j][k]).atan2(m[j][j]); a[j] = (-s * m[k][i]).atan2(cy); return [a, a]; }
    for (e, g) in [(&mut a, 1.0), (&mut b, -1.0)] { e[i] = (g * s * m[k][j]).atan2(g * m[k][k]); e[j] = (-s * m[k][i]).atan2(g * cy); e[k] = (g * s * m[j][i]).atan2(g * m[i][i]); }
    [a, b]
}
/// The solution with the smaller angles.
pub fn mat_euler(m: M3, order: &str) -> V3 { let [a, b] = euler_pair(m, order); let s = |v: V3| v.iter().map(|x| x.abs()).sum::<f64>(); if s(a) > s(b) { b } else { a } }
/// The solution nearest to `old`, whole turns included.
pub fn mat_euler_near(m: M3, order: &str, old: V3) -> V3 {
    let near = euler_pair(m, order).map(|e| compatible(e, old)); let d = |v: V3| (0..3).map(|i| (v[i] - old[i]).abs()).sum::<f64>();
    if d(near[0]) > d(near[1]) { near[1] } else { near[0] }
}
/// Adds whole turns so each angle is within half a turn of `old`.
pub fn compatible(e: V3, old: V3) -> V3 { let t = std::f64::consts::TAU; [0, 1, 2].map(|i| e[i] - t * ((e[i] - old[i]) / t).round()) }

/// Rotation that points local axis `track` (0..5: X Y Z -X -Y -Z) along `v` and turns local axis `up` as far towards world Z as it goes.
pub fn track_quat(v: V3, track: usize, up: usize) -> Q {
    let Some(d) = unit(v) else { return [1.0, 0.0, 0.0, 0.0] };
    let axis = track % 3; let sign = if track > 2 { -1.0 } else { 1.0 };
    let mut local = [0.0; 3]; local[axis] = sign;
    if axis == up { if d[axis] * sign < -1.0 + 1e-7 { let mut q = [0.0; 4]; q[(axis + 1) % 3 + 1] = 1.0; return q; } return q_between(local, d); }
    let mut up_w = sub([0.0, 0.0, 1.0], scale(d, d[2]));
    if len(up_w) < 1e-7 {
        // Straight up or down the projection vanishes; these are the directions Blender settles on (measured).
        let top = d[2] > 0.0; let plus = (sign > 0.0) != top;
        up_w = match (axis, up) { (0, _) => [if plus { 1.0 } else { -1.0 }, 0.0, 0.0], (1, _) => [0.0, if plus { 1.0 } else { -1.0 }, 0.0], (_, 0) => if plus { [0.0, 1.0, 0.0] } else { [-1.0, 0.0, 0.0] }, _ => [0.0, if plus || sign < 0.0 { 1.0 } else { -1.0 }, 0.0] };
    }
    let up_w = unit(up_w).unwrap_or([0.0, 0.0, 1.0]); let t = scale(d, sign);
    let mut cols = [[0.0; 3]; 3]; cols[axis] = t; cols[up] = up_w; let r = 3 - axis - up;
    cols[r] = if (axis + 1) % 3 == up { cross(t, up_w) } else { cross(up_w, t) };
    mat_q(transpose(cols))
}

pub fn srgb_to_linear(c: f64) -> f64 { if c < 0.04045 { if c < 0.0 { 0.0 } else { c / 12.92 } } else { ((c + 0.055) / 1.055).powf(2.4) } }
pub fn linear_to_srgb(c: f64) -> f64 { if c < 0.0031308 { if c < 0.0 { 0.0 } else { c * 12.92 } } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }
pub fn rgb_hsv([r, g, b]: V3) -> V3 {
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b)); let d = mx - mn; if d <= 0.0 { return [0.0, 0.0, mx]; }
    let h = (if mx == r { (g - b) / d } else if mx == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d }) / 6.0;
    [h.rem_euclid(1.0), if mx > 0.0 { d / mx } else { 0.0 }, mx]
}
pub fn hsv_rgb([h, s, v]: V3) -> V3 { [0.0, 4.0, 2.0].map(|o: f64| { let k = ((h * 6.0 + o).rem_euclid(6.0) - 3.0).abs() - 1.0; v * (1.0 - s + s * k.clamp(0.0, 1.0)) }) }
