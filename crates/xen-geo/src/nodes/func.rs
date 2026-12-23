//! Element-wise nodes: numbers, vectors, colours, rotations, matrices, choices by chance.
use crate::{field::*, run::*, value::*};
use std::sync::Arc;
use xen_core::{glam::{EulerRot, IVec3, Mat3, Vec4}, *};
use xen_shade::generated as g;

pub fn pick(list: &[&str], v: &str, what: &str) -> Result<u32> { list.iter().position(|x| *x == v).map(|i| i as u32).ok_or_else(|| XenError::unsupported(format!("{what} '{v}'"))) }
pub const BLENDS: [&str; 19] = ["MIX", "DARKEN", "MULTIPLY", "BURN", "LIGHTEN", "SCREEN", "DODGE", "ADD", "OVERLAY", "SOFT_LIGHT", "LINEAR_LIGHT", "DIFFERENCE", "EXCLUSION", "SUBTRACT", "DIVIDE", "HUE", "SATURATION", "COLOR", "VALUE"];
fn parts(ty: Ty, outs: usize, a: Fld, f: impl Fn(&Col, usize) -> Vec<f32> + Send + Sync + 'static) -> Vec<Fld> { let _ = ty; call(&vec![Ty::F; outs], vec![a], move |c, _| { let n = c[0].len(); let mut o = vec![Vec::with_capacity(n); outs]; for i in 0..n { for (o, v) in o.iter_mut().zip(f(c[0], i)) { o.push(v); } } o.into_iter().map(Col::F).collect() }) }
fn frac(x: f32) -> f32 { x - x.floor() }

/// Turns `axis` of a rotation towards a vector, about any axis or one of its own.
fn align(q: Quat, factor: f32, v: Vec3, axis: usize, pivot: Option<usize>) -> Quat {
    if v.length_squared() == 0.0 { return q; } let unit = |i: usize| Vec3::from_array(std::array::from_fn(|k| (k == i) as u8 as f32)); let old = q * unit(axis); let new = v.normalize();
    let (ax, angle) = match pivot {
        None => { let mut ax = old.cross(new); if ax.length_squared() < 1e-14 { ax = unit(0).cross(old); if ax.length_squared() < 1e-12 { ax = unit(1).cross(old); } } let ax = ax.normalize(); (ax, old.dot(new).clamp(-1.0, 1.0).acos()) }
        Some(p) => { let ax = q * unit(p); let (a, b) = (old - ax * old.dot(ax), new - ax * new.dot(ax)); if p == axis || a.length_squared() < 1e-12 || b.length_squared() < 1e-12 { return q; } let mut t = ax.dot(a.cross(b)).atan2(a.dot(b)); if t > std::f32::consts::PI { t -= std::f32::consts::TAU; } (ax, t) }
    };
    (Quat::from_axis_angle(ax, angle * factor) * q).normalize()
}
fn axes_to(a: Vec3, b: Vec3, pi: usize, si: usize) -> Quat {
    let a = a.normalize_or_zero(); let mut s = b - a * b.dot(a); if a == Vec3::ZERO || pi == si { return Quat::IDENTITY; }
    if s.length_squared() < 1e-12 { s = a.any_orthonormal_vector(); } let s = s.normalize(); let ti = 3 - pi - si; let mut t = a.cross(s); if (pi + 1) % 3 != si { t = -t; }
    let mut c = [Vec3::ZERO; 3]; c[pi] = a; c[si] = s; c[ti] = t; Quat::from_mat3(&Mat3::from_cols(c[0], c[1], c[2])).normalize()
}
/// Singular values largest first; U and V are rotations or carry a mirroring.
fn svd(m: Mat3) -> (Mat3, Vec3, Mat3) {
    // One-sided Jacobi: turns the columns until they are at right angles.
    let mut a = m.as_dmat3(); let mut v = glam::DMat3::IDENTITY;
    for _ in 0..30 { let mut off = 0.0; for (p, q) in [(0, 1), (0, 2), (1, 2)] { let (x, y) = (a.col(p), a.col(q)); let (al, be, ga) = (x.length_squared(), y.length_squared(), x.dot(y)); if ga.abs() <= 1e-15 * (al * be).sqrt() || ga == 0.0 { continue; } off = f64::max(off, ga.abs()); let z = (be - al) / (2.0 * ga); let t = z.signum() / (z.abs() + (1.0 + z * z).sqrt()); let c = 1.0 / (1.0 + t * t).sqrt(); let s = c * t; *a.col_mut(p) = x * c - y * s; *a.col_mut(q) = x * s + y * c; let (x, y) = (v.col(p), v.col(q)); *v.col_mut(p) = x * c - y * s; *v.col_mut(q) = x * s + y * c; } if off == 0.0 { break; } }
    let mut o = [0, 1, 2]; let len = [a.col(0).length(), a.col(1).length(), a.col(2).length()]; o.sort_by(|i, j| len[*j].total_cmp(&len[*i])); let mut u = [glam::DVec3::ZERO; 3]; for k in 0..3 { let l = len[o[k]]; u[k] = if l > 1e-12 { a.col(o[k]) / l } else if k == 2 { u[0].cross(u[1]) } else if k == 1 { u[0].any_orthonormal_vector() } else { glam::DVec3::X }; }
    (glam::DMat3::from_cols(u[0], u[1], u[2]).as_mat3(), Vec3::new(len[o[0]] as f32, len[o[1]] as f32, len[o[2]] as f32), glam::DMat3::from_cols(v.col(o[0]), v.col(o[1]), v.col(o[2])).as_mat3())
}
pub fn hash_text(s: &str) -> u32 { s.bytes().fold(0u32, |h, c| h.wrapping_mul(33).wrapping_add(c as u32)) }

/// One floating-point operation of the Math node.
pub fn math(op: &str, a: Fld, b: Fld, c: Fld) -> Result<Fld> {
    const OPS: [&str; 25] = ["LOGARITHM", "INVERSE_SQRT", "EXPONENT", "SIGN", "COMPARE", "SMOOTH_MIN", "SMOOTH_MAX", "ROUND", "CEIL", "TRUNC", "MODULO", "FLOORED_MODULO", "WRAP", "SNAP", "PINGPONG", "TANGENT", "ARCSINE", "ARCCOSINE", "ARCTANGENT", "ARCTAN2", "SINH", "COSH", "TANH", "RADIANS", "DEGREES"];
    Ok(match op {
        "ADD" => map2(a, b, |x: f32, y: f32| x + y), "SUBTRACT" => map2(a, b, |x: f32, y: f32| x - y), "MULTIPLY" => map2(a, b, |x: f32, y: f32| x * y), "DIVIDE" => map2(a, b, |x: f32, y: f32| if y == 0.0 { 0.0 } else { x / y }), "MULTIPLY_ADD" => map3(a, b, c, |x: f32, y: f32, z: f32| x * y + z),
        "POWER" => map2(a, b, g::n_pow), "MINIMUM" => map2(a, b, f32::min), "MAXIMUM" => map2(a, b, f32::max), "LESS_THAN" => map2(a, b, |x: f32, y: f32| (x < y) as u8 as f32), "GREATER_THAN" => map2(a, b, |x: f32, y: f32| (x > y) as u8 as f32), "SQRT" => map1(a, |x: f32| x.max(0.0).sqrt()), "ABSOLUTE" => map1(a, f32::abs), "FLOOR" => map1(a, f32::floor), "FRACT" => map1(a, frac), "SINE" => map1(a, f32::sin), "COSINE" => map1(a, f32::cos),
        op => { let k = pick(&OPS, op, "math operation")?; if k == 3 { map1(a, |x: f32| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0f32 }) } else { map3(a, b, c, move |x: f32, y: f32, z: f32| g::n_math(x, y, z, k)) } }
    })
}
fn int_math(op: &str, x: i32, y: i32, z: i32) -> i32 {
    fn gcd(a: i64, b: i64) -> i64 { let (mut a, mut b) = (a.abs(), b.abs()); while b != 0 { (a, b) = (b, a % b); } a }
    match op {
        "ADD" => x.wrapping_add(y), "SUBTRACT" => x.wrapping_sub(y), "MULTIPLY" => x.wrapping_mul(y), "DIVIDE" => if y == 0 { 0 } else { x.wrapping_div(y) }, "MULTIPLY_ADD" => x.wrapping_mul(y).wrapping_add(z), "ABSOLUTE" => x.wrapping_abs(), "NEGATE" => x.wrapping_neg(),
        "POWER" => { let v = (x as f64).powi(y); if v.abs() < 2147483648.0 { v as i32 } else { i32::MIN } }, "MINIMUM" => x.min(y), "MAXIMUM" => x.max(y), "SIGN" => x.signum(), "DIVIDE_ROUND" => if y == 0 { 0 } else { let (a, b) = (x as i64, y as i64); let n = a.abs() * 2 + b.abs(); ((n / (2 * b.abs())) * (a.signum() * b.signum())) as i32 },
        "DIVIDE_FLOOR" => if y == 0 { 0 } else { (x as i64).div_euclid(y as i64) as i32 - ((y < 0) && (x as i64).rem_euclid(y as i64) != 0) as i32 }, "DIVIDE_CEIL" => if y == 0 { 0 } else { let (a, b) = (x as i64, y as i64); (a / b + (a % b != 0 && (a < 0) == (b < 0)) as i64) as i32 },
        "FLOORED_MODULO" => if y == 0 { 0 } else { let r = (x as i64) % (y as i64); (if r != 0 && (r < 0) != (y < 0) { r + y as i64 } else { r }) as i32 }, "MODULO" => if y == 0 { 0 } else { x.wrapping_rem(y) }, "GCD" => gcd(x as i64, y as i64) as i32, "LCM" => { let d = gcd(x as i64, y as i64); if d == 0 { 0 } else { ((x as i64 / d) * y as i64).abs() as i32 } } _ => 0,
    }
}
/// Greatest whole-number quotient not above, for the first operand whatever its sign.
const INT_OPS: [&str; 18] = ["ADD", "SUBTRACT", "MULTIPLY", "DIVIDE", "MULTIPLY_ADD", "ABSOLUTE", "NEGATE", "POWER", "MINIMUM", "MAXIMUM", "SIGN", "DIVIDE_ROUND", "DIVIDE_FLOOR", "DIVIDE_CEIL", "FLOORED_MODULO", "MODULO", "GCD", "LCM"];

fn compare(n: &mut N) -> Result<Fld> {
    let (ty, mode, op) = (n.prop("data_type"), n.prop("mode"), n.prop("operation")); let eps = if n.has("Epsilon") { n.fld("Epsilon")? } else { k(0f32) };
    fn num(op: &str) -> Result<fn(f32, f32, f32) -> bool> { Ok(match op { "LESS_THAN" => |a, b, _| a < b, "LESS_EQUAL" => |a, b, _| a <= b, "GREATER_THAN" => |a, b, _| a > b, "GREATER_EQUAL" => |a, b, _| a >= b, "EQUAL" => |a, b, e| (a - b).abs() <= e, "NOT_EQUAL" => |a, b, e| (a - b).abs() > e, x => return Err(XenError::unsupported(format!("comparison '{x}'"))) }) }
    Ok(match ty {
        "FLOAT" => { let (a, b, f) = (n.fld("A")?, n.fld("B")?, num(op)?); map3(a, b, eps, f) }
        "INT" => { let (a, b) = (n.fld("A")?, n.fld("B")?); match op { "LESS_THAN" => map2(a, b, |a: i32, b: i32| a < b), "LESS_EQUAL" => map2(a, b, |a: i32, b: i32| a <= b), "GREATER_THAN" => map2(a, b, |a: i32, b: i32| a > b), "GREATER_EQUAL" => map2(a, b, |a: i32, b: i32| a >= b), "EQUAL" => map2(a, b, |a: i32, b: i32| a == b), _ => map2(a, b, |a: i32, b: i32| a != b) } }
        "VECTOR" => {
            let (a, b, f) = (n.fld("A")?, n.fld("B")?, num(op)?);
            match mode {
                "ELEMENT" => { let any = op == "NOT_EQUAL"; map3(a, b, eps, move |a: Vec3, b: Vec3, e: f32| if any { (0..3).any(|i| f(a[i], b[i], e)) } else { (0..3).all(|i| f(a[i], b[i], e)) }) }
                "LENGTH" => map3(a, b, eps, move |a: Vec3, b: Vec3, e: f32| f(a.length(), b.length(), e)), "AVERAGE" => map3(a, b, eps, move |a: Vec3, b: Vec3, e: f32| f(a.element_sum() / 3.0, b.element_sum() / 3.0, e)),
                "DOT_PRODUCT" => { let c = n.fld("C")?; map4(a, b, c, eps, move |a: Vec3, b: Vec3, c: f32, e: f32| f(a.dot(b), c, e)) }
                "DIRECTION" => { let c = n.fld("Angle")?; map4(a, b, c, eps, move |a: Vec3, b: Vec3, c: f32, e: f32| f(a.normalize_or_zero().dot(b.normalize_or_zero()).clamp(-1.0, 1.0).acos(), c, e)) } x => return Err(XenError::unsupported(format!("comparison of vectors by '{x}'"))),
            }
        }
        "RGBA" => { let (a, b) = (n.fld("A")?, n.fld("B")?); match op { "BRIGHTER" => map2(a, b, |a: Vec4, b: Vec4| luma(a) > luma(b)), "DARKER" => map2(a, b, |a: Vec4, b: Vec4| luma(a) < luma(b)), "EQUAL" => map3(a, b, eps, |a: Vec4, b: Vec4, e: f32| (a - b).truncate().abs().max_element() <= e), _ => map3(a, b, eps, |a: Vec4, b: Vec4, e: f32| (a - b).truncate().abs().max_element() > e) } }
        "STRING" => { let (a, b) = (n.fld("A")?, n.fld("B")?); let eq = op == "EQUAL"; texts(vec![a, b], move |c, i| (at(<Arc<str>>::get(c[0]), i) == at(<Arc<str>>::get(c[1]), i)) == eq) }
        _ => { let same = match (n.val("A")?, n.val("B")?) { (Val::Ref(a), Val::Ref(b)) => a == b, (Val::Named(a), Val::Named(b)) => a == b, (Val::None, Val::None) => true, _ => false }; k(same == (op == "EQUAL")) }
    })
}

fn mix(n: &mut N) -> Result<Fld> {
    let ty = n.prop("data_type"); let clamp = n.flag("clamp_factor"); let f = if ty == "VECTOR" && n.prop("factor_mode") == "NON_UNIFORM" { let f = n.fld("Factor_Vector")?; if clamp { map1(f, |f: Vec3| f.clamp(Vec3::ZERO, Vec3::ONE)) } else { f } } else { let f = n.fld("Factor_Float")?; if clamp { map1(f, |f: f32| f.clamp(0.0, 1.0)) } else { f } };
    Ok(match ty {
        "FLOAT" => { let (a, b) = (n.fld("A_Float")?, n.fld("B_Float")?); map3(f, a, b, |f: f32, a: f32, b: f32| (1.0 - f) * a + f * b) }
        "VECTOR" => { let (a, b) = (n.fld("A_Vector")?, n.fld("B_Vector")?); map3(f, a, b, |f: Vec3, a: Vec3, b: Vec3| (Vec3::ONE - f) * a + f * b) }
        "RGBA" => { let (a, b) = (n.fld("A_Color")?, n.fld("B_Color")?); blend(f, a, b, pick(&BLENDS, n.prop("blend_type"), "blend type")?, n.flag("clamp_result")) }
        "ROTATION" => { let (a, b) = (n.fld("A_Rotation")?, n.fld("B_Rotation")?); map3(f, a, b, |f: f32, a: Quat, b: Quat| slerp(a, b, f)) } x => return Err(XenError::unsupported(format!("mixing values of type {x}"))),
    })
}
pub fn slerp(a: Quat, b: Quat, t: f32) -> Quat {
    let mut d = a.dot(b); let b = if d < 0.0 { d = -d; -b } else { b }; let (x, y) = if 1.0 - d > 1e-4 { let w = d.acos(); let s = w.sin(); (((1.0 - t) * w).sin() / s, (t * w).sin() / s) } else { (1.0 - t, t) }; Quat::from_vec4(Vec4::from(a) * x + Vec4::from(b) * y)
}
fn blend(f: Fld, a: Fld, b: Fld, m: u32, clamp: bool) -> Fld {
    map3(f, a, b, move |f: f32, a: Vec4, b: Vec4| { let c = if m == 0 { a.truncate() * (1.0 - f) + b.truncate() * f } else { g::n_blend(f, a.truncate(), b.truncate(), m) }; let w = if m == 0 { a.w * (1.0 - f) + b.w * f } else { a.w }; let c = c.extend(w); if clamp { c.clamp(Vec4::ZERO, Vec4::ONE) } else { c } })
}

/// Random values from two whole numbers.
pub fn chance(id: i32, seed: i32) -> f32 { unit(g::hash2(seed as u32, id as u32)) }
fn unit(h: u32) -> f32 { h as f32 / 4294967295.0 }
fn random(n: &mut N) -> Result<Fld> {
    let id = n.fld("ID")?; let seed = n.fld("Seed")?;
    Ok(match n.prop("data_type") {
        "FLOAT" => { let (a, b) = (n.fld("Min")?, n.fld("Max")?); map4(a, b, id, seed, |a: f32, b: f32, i: i32, s: i32| a + (b - a) * chance(i, s)) }
        "INT" => { let (a, b) = (n.fld("Min")?, n.fld("Max")?); map4(a, b, id, seed, |a: i32, b: i32, i: i32, s: i32| { let (a, b) = (a.min(b), a.max(b)); a.wrapping_add((g::hash2(i as u32, s as u32) as u64 % (b as i64 - a as i64 + 1) as u64) as i64 as i32) }) }
        "BOOLEAN" => { let p = n.fld("Probability")?; map3(p, id, seed, |p: f32, i: i32, s: i32| unit(g::hash2(i as u32, s as u32)) < p) }
        "FLOAT_VECTOR" => { let (a, b) = (n.fld("Min")?, n.fld("Max")?); map4(a, b, id, seed, |a: Vec3, b: Vec3, i: i32, s: i32| { let r = Vec3::from_array(std::array::from_fn(|k| unit(g::hash3(s as u32, i as u32, k as u32)))); a + (b - a) * r }) } x => return Err(XenError::unsupported(format!("random values of type {x}"))),
    })
}
fn hash(n: &mut N) -> Result<Fld> {
    let (v, s) = (n.fld("Value")?, n.fld("Seed")?); let end = |h: u32, s: i32| g::hash2(h, s as u32) as i32; let b = |x: f32| x.to_bits();
    Ok(match v.ty {
        Ty::I => map2(v, s, move |v: i32, s: i32| end(g::hash1(v as u32), s)), Ty::F => map2(v, s, move |v: f32, s: i32| end(g::hash1(b(v)), s)), Ty::V => map2(v, s, move |v: Vec3, s: i32| end(g::hash3(b(v.x), b(v.y), b(v.z)), s)), Ty::C => map2(v, s, move |v: Vec4, s: i32| end(g::hash4(b(v.x), b(v.y), b(v.z), b(v.w)), s)), Ty::Q => map2(v, s, move |v: Quat, s: i32| end(g::hash4(b(v.w), b(v.x), b(v.y), b(v.z)), s)),
        Ty::M => map2(v, s, move |m: Mat4, s: i32| { let r = |i: usize| { let c = m.col(i); g::hash4(b(c.x), b(c.y), b(c.z), b(c.w)) }; end(g::hash4(r(0), r(1), r(2), r(3)), s) }), Ty::I3 => map2(v, s, move |v: IVec3, s: i32| end(g::hash3(v.x as u32, v.y as u32, v.z as u32), s)), Ty::S => texts(vec![v, s], move |c, i| end(hash_text(&at(<Arc<str>>::get(c[0]), i)), at(i32::get(c[1]), i))), Ty::B => map2(v, s, move |v: bool, s: i32| end(g::hash1(v as u32), s)),
    })
}
fn separate(mode: u32, c: Vec4) -> Vec3 { if mode == 0 { c.truncate() } else { g::n_from_rgb(c.truncate(), mode) } }

/// Hue is not wrapped here, unlike in shaders: outside of 0 to 1 it is red.
fn hue(h: f32) -> Vec3 { let h = h * 6.0; Vec3::new((h - 3.0).abs() - 1.0, 2.0 - (h - 2.0).abs(), 2.0 - (h - 4.0).abs()).clamp(Vec3::ZERO, Vec3::ONE) }
fn hsv(c: Vec3) -> Vec3 { ((hue(c.x) - 1.0) * c.y + 1.0) * c.z }
fn hsl(c: Vec3) -> Vec3 { (hue(c.x) - 0.5) * ((1.0 - (2.0 * c.z - 1.0).abs()) * c.y) + c.z }

pub fn run(n: &mut N, id: &str) -> Result<bool> {
    let p = |n: &N, k: &str| n.node.props.get(k).cloned().unwrap_or_default(); let axis = |s: &str| match s { "X" => 0usize, "Y" => 1, _ => 2 };
    let out: Fld = match id {
        "ShaderNodeValue" => { let v = value_of(&n.node.outputs[0].default, "VALUE"); return n.out_at(0, v).map(|_| true); }
        "FunctionNodeInputInt" => k(n.node.props.i32("integer")), "FunctionNodeInputBool" => k(n.flag("boolean")), "FunctionNodeInputVector" => { let v = p(n, "vector"); let v = v.as_floats().unwrap_or(&[]).to_vec(); if n.node.props.i32("vector_dimensions") > 3 { return n.unsupported("vectors with four numbers"); } let g = |i: usize| v.get(i).copied().unwrap_or(0.0) as f32; k(Vec3::new(g(0), g(1), if n.node.props.i32("vector_dimensions") == 2 { 0.0 } else { g(2) })) }
        "FunctionNodeInputIntVector" => { let v = p(n, "vector"); konst(constant(&v, Ty::I3)) } "FunctionNodeInputColor" => konst(constant(&p(n, "value"), Ty::C)), "FunctionNodeInputRotation" => konst(constant(&p(n, "rotation_euler"), Ty::Q)),
        "FunctionNodeInputString" => konst(constant(&p(n, "string"), Ty::S)), "FunctionNodeInputMenu" => konst(constant(&p(n, "value"), Ty::S)), "FunctionNodeInputSpecialCharacters" => { n.out("Tab", k::<Arc<str>>("\t".into()))?; n.out("Line Break", k::<Arc<str>>("\n".into()))?; return Ok(true); }
        "ShaderNodeMath" => { let (a, b, c) = (n.fld("Value")?, n.fld("Value_001")?, n.fld("Value_002")?); let r = math(n.prop("operation"), a, b, c)?; if n.flag("use_clamp") { map1(r, |x: f32| x.clamp(0.0, 1.0)) } else { r } }
        "ShaderNodeVectorMath" => {
            let op = n.prop("operation"); let (a, b) = (n.fld("Vector")?, n.fld("Vector_001")?); let scalar: Option<Fld> = match op { "DOT_PRODUCT" => Some(map2(a.clone(), b.clone(), Vec3::dot)), "DISTANCE" => Some(map2(a.clone(), b.clone(), Vec3::distance)), "LENGTH" => Some(map1(a.clone(), Vec3::length)), _ => None };
            if let Some(s) = scalar { n.out("Value", s)?; n.out("Vector", k(Vec3::ZERO))?; return Ok(true); }
            const OPS: [&str; 20] = ["DIVIDE", "CROSS_PRODUCT", "PROJECT", "REFLECT", "REFRACT", "FACEFORWARD", "SNAP", "ROUND", "FLOOR", "CEIL", "MODULO", "WRAP", "FRACTION", "POWER", "SIGN", "MINIMUM", "MAXIMUM", "SINE", "COSINE", "TANGENT"];
            let v = match op {
                "ADD" => map2(a, b, |a: Vec3, b: Vec3| a + b), "SUBTRACT" => map2(a, b, |a: Vec3, b: Vec3| a - b), "MULTIPLY" => map2(a, b, |a: Vec3, b: Vec3| a * b), "MULTIPLY_ADD" => { let c = n.fld("Vector_002")?; map3(a, b, c, |a: Vec3, b: Vec3, c: Vec3| a * b + c) } "SCALE" => { let s = n.fld("Scale")?; map2(a, s, |a: Vec3, s: f32| a * s) } "NORMALIZE" => map1(a, |a: Vec3| a.normalize_or_zero()), "ABSOLUTE" => map1(a, Vec3::abs),
                op => { let o = pick(&OPS, op, "vector math operation")?; let c = if matches!(o, 5 | 11) { n.fld("Vector_002")? } else { k(Vec3::ZERO) }; let s = if o == 4 { n.fld("Scale")? } else { k(0f32) }; map4(a, b, c, s, move |a: Vec3, b: Vec3, c: Vec3, s: f32| g::n_vmath(a, b, c, s, o)) }
            }; n.out("Vector", v)?; n.out("Value", k(0f32))?; return Ok(true);
        }
        "ShaderNodeMix" => { let v = mix(n)?; let k = match n.prop("data_type") { "FLOAT" => "Result_Float", "VECTOR" => "Result_Vector", "RGBA" => "Result_Color", _ => "Result_Rotation" }; n.out(k, v)?; let w = n.want; if n.node.outputs[w].identifier != k { let kind = &n.node.outputs[w].kind; let z = value_of(&geonodes::zero(kind), kind); n.out_at(w, z)?; } return Ok(true); }
        "ShaderNodeMixRGB" => { let (f, a, b) = (n.fld("Fac")?, n.fld("Color1")?, n.fld("Color2")?); blend(map1(f, |f: f32| f.clamp(0.0, 1.0)), a, b, pick(&BLENDS, n.prop("blend_type"), "blend type")?, n.flag("use_clamp")) }
        "ShaderNodeMapRange" => {
            let m = pick(&["LINEAR", "STEPPED", "SMOOTHSTEP", "SMOOTHERSTEP"], n.prop("interpolation_type"), "interpolation")?; let c = n.flag("clamp"); let vector = n.prop("data_type") == "FLOAT_VECTOR"; let keys = if vector { ["Vector", "From_Min_FLOAT3", "From_Max_FLOAT3", "To_Min_FLOAT3", "To_Max_FLOAT3", "Steps_FLOAT3"] } else { ["Value", "From Min", "From Max", "To Min", "To Max", "Steps"] };
            let a = keys.iter().map(|k| n.fld(k)).collect::<Result<Vec<_>>>()?;
            if vector { let r = call(&[Ty::V], a, move |s, len| vec![Col::V((0..width(s, len)).map(|i| { let v: [Vec3; 6] = std::array::from_fn(|j| at(Vec3::get(s[j]), i)); if m == 1 { let div = |a: f32, b: f32| if b == 0.0 { 0.0 } else { a / b }; let f = Vec3::from_array(std::array::from_fn(|k| div((div(v[0][k] - v[1][k], v[2][k] - v[1][k]) * (v[5][k] + 1.0)).floor(), v[5][k]))); g::n_vmap_range(f, Vec3::ZERO, Vec3::ONE, v[3], v[4], v[5], 0, c) } else { g::n_vmap_range(v[0], v[1], v[2], v[3], v[4], v[5], m, c) } }).collect())]).remove(0); n.out("Vector", r)?; n.out("Result", k(0f32))?; }
            else { let r = call(&[Ty::F], a, move |s, len| vec![Col::F((0..width(s, len)).map(|i| { let v: [f32; 6] = std::array::from_fn(|j| at(f32::get(s[j]), i)); g::n_map_range(v[0], v[1], v[2], v[3], v[4], v[5], m, c) }).collect())]).remove(0); n.out("Result", r)?; n.out("Vector", k(Vec3::ZERO))?; } return Ok(true);
        }
        "ShaderNodeClamp" => { let (a, b, c) = (n.fld("Value")?, n.fld("Min")?, n.fld("Max")?); let r = n.prop("clamp_type") == "RANGE"; map3(a, b, c, move |a: f32, b: f32, c: f32| g::n_clamp(a, b, c, r)) }
        "ShaderNodeSeparateXYZ" => { let v = n.fld("Vector")?; for (i, f) in parts(Ty::V, 3, v, |c, i| Vec3::get(c)[i].to_array().to_vec()).into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "ShaderNodeCombineXYZ" => { let (x, y, z) = (n.fld("X")?, n.fld("Y")?, n.fld("Z")?); map3(x, y, z, |x: f32, y: f32, z: f32| Vec3::new(x, y, z)) }
        "ShaderNodeGamma" => { let (c, q) = (n.fld("Color")?, n.fld("Gamma")?); map2(c, q, |c: Vec4, q: f32| g::n_gamma(c.truncate(), q).extend(c.w)) }
        "ShaderNodeBlackbody" => { let t = n.fld("Temperature")?; map1(t, |t: f32| g::n_blackbody(t).extend(1.0)) }
        "ShaderNodeVectorRotate" => {
            let (v, c, inv) = (n.fld("Vector")?, n.fld("Center")?, n.flag("invert")); let kd = pick(&["AXIS_ANGLE", "X_AXIS", "Y_AXIS", "Z_AXIS", "EULER_XYZ"], n.prop("rotation_type"), "rotation type")?;
            if kd == 4 { let r = n.fld("Rotation")?; map3(v, c, r, move |v: Vec3, c: Vec3, r: Vec3| g::n_rotate_euler(v, c, r, inv)) } else { let ax = if kd == 0 { n.fld("Axis")? } else { k(Vec3::from_array(std::array::from_fn(|i| (i as u32 + 1 == kd) as u8 as f32))) }; let a = n.fld("Angle")?; map4(v, c, ax, a, move |v: Vec3, c: Vec3, x: Vec3, a: f32| g::n_rotate_axis(v, c, x, a, inv)) }
        }
        "FunctionNodeCombineColor" => { let m = pick(&["RGB", "HSV", "HSL"], n.prop("mode"), "colour mode")?; let (a, b, c, d) = (n.fld("Red")?, n.fld("Green")?, n.fld("Blue")?, n.fld("Alpha")?); map4(a, b, c, d, move |x: f32, y: f32, z: f32, w: f32| { let v = Vec3::new(x, y, z); (match m { 0 => v, 1 => hsv(v), _ => hsl(v) }).extend(w) }) }
        "FunctionNodeSeparateColor" => { let m = pick(&["RGB", "HSV", "HSL"], n.prop("mode"), "colour mode")?; let c = n.fld("Color")?; for (i, f) in parts(Ty::C, 4, c, move |c, i| { let c = Vec4::get(c)[i]; separate(m, c).extend(c.w).to_array().to_vec() }).into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeFloatToInt" => { let f = n.fld("Float")?; match n.prop("rounding_mode") { "FLOOR" => map1(f, |x: f32| x.floor() as i32), "CEILING" => map1(f, |x: f32| x.ceil() as i32), "TRUNCATE" => map1(f, |x: f32| x as i32), _ => map1(f, |x: f32| x.round() as i32) } }
        "FunctionNodeIntegerMath" => { let op = *INT_OPS.iter().find(|o| **o == n.prop("operation")).ok_or_else(|| XenError::unsupported(format!("integer operation '{}'", n.prop("operation"))))?; let (a, b, c) = (n.fld("Value")?, n.fld("Value_001")?, n.fld("Value_002")?); map3(a, b, c, move |x: i32, y: i32, z: i32| int_math(op, x, y, z)) }
        "FunctionNodeBitMath" => { let (a, b, s) = (n.fld("A")?, n.fld("B")?, n.fld("Shift")?); match n.prop("operation") { "AND" => map2(a, b, |x: i32, y: i32| x & y), "OR" => map2(a, b, |x: i32, y: i32| x | y), "XOR" => map2(a, b, |x: i32, y: i32| x ^ y), "NOT" => map1(a, |x: i32| !x), "SHIFT" => map2(a, s, |x: i32, s: i32| if s.unsigned_abs() > 31 { 0 } else if s >= 0 { ((x as u32) << s) as i32 } else { (x as u32 >> -s) as i32 }), _ => map2(a, s, |x: i32, s: i32| (x as u32).rotate_left(s.rem_euclid(32) as u32) as i32) } }
        "FunctionNodeBooleanMath" => { let a = n.fld("Boolean")?; let b = if n.prop("operation") == "NOT" { a.clone() } else { n.fld("Boolean_001")? }; match n.prop("operation") { "AND" => map2(a, b, |a: bool, b: bool| a && b), "OR" => map2(a, b, |a: bool, b: bool| a || b), "NOT" => map1(a, |a: bool| !a), "NAND" => map2(a, b, |a: bool, b: bool| !(a && b)), "NOR" => map2(a, b, |a: bool, b: bool| !(a || b)), "XNOR" => map2(a, b, |a: bool, b: bool| a == b), "XOR" => map2(a, b, |a: bool, b: bool| a != b), "IMPLY" => map2(a, b, |a: bool, b: bool| !a || b), _ => map2(a, b, |a: bool, b: bool| a && !b) } }
        "FunctionNodeCompare" => compare(n)?, "FunctionNodeRandomValue" => random(n)?, "FunctionNodeHashValue" => hash(n)?,
        "FunctionNodeAlignRotationToVector" | "FunctionNodeAlignEulerToVector" => { let e = id == "FunctionNodeAlignEulerToVector"; let (r, f, v) = (n.fld("Rotation")?, n.fld("Factor")?, n.fld("Vector")?); let (a, p) = (axis(n.prop("axis")), match n.prop("pivot_axis") { "AUTO" => None, x => Some(axis(x)) }); let q = map3(cast_to(r, Ty::Q), f, v, move |q: Quat, f: f32, v: Vec3| align(q, f, v, a, p)); if e { map1(q, euler_of) } else { q } }
        "FunctionNodeAxesToRotation" => { let (a, b) = (n.fld("Primary Axis")?, n.fld("Secondary Axis")?); let (i, j) = (axis(n.prop("primary_axis")), axis(n.prop("secondary_axis"))); map2(a, b, move |a: Vec3, b: Vec3| axes_to(a, b, i, j)) }
        "FunctionNodeAxisAngleToRotation" => { let (a, t) = (n.fld("Axis")?, n.fld("Angle")?); map2(a, t, |a: Vec3, t: f32| if a.length_squared() > 0.0 { Quat::from_axis_angle(a.normalize(), t) } else { Quat::IDENTITY }) }
        "FunctionNodeEulerToRotation" => { let e = n.fld("Euler")?; map1(e, quat_of) } "FunctionNodeRotationToEuler" => { let q = n.fld("Rotation")?; map1(q, euler_of) } "FunctionNodeInvertRotation" => { let q = n.fld("Rotation")?; map1(q, |q: Quat| q.conjugate()) }
        "FunctionNodeQuaternionToRotation" => { let (w, x, y, z) = (n.fld("W")?, n.fld("X")?, n.fld("Y")?, n.fld("Z")?); map4(w, x, y, z, |w: f32, x: f32, y: f32, z: f32| { let q = Quat::from_xyzw(x, y, z, w); if q.length_squared() > 0.0 { q.normalize() } else { Quat::IDENTITY } }) }
        "FunctionNodeRotationToQuaternion" => { let q = n.fld("Rotation")?; for (i, f) in parts(Ty::Q, 4, q, |c, i| { let q = Quat::get(c)[i]; vec![q.w, q.x, q.y, q.z] }).into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeRotationToAxisAngle" => { let q = n.fld("Rotation")?; let r = call(&[Ty::V, Ty::F], vec![q], |c, _| { let (mut a, mut t) = (vec![], vec![]); for q in Quat::get(c[0]) { let q = q.normalize(); let s = q.xyz().length(); let (ax, an) = if s < 1e-6 { (Vec3::Y, 0.0) } else { (q.xyz() / s, 2.0 * s.atan2(q.w)) }; a.push(ax); t.push(an); } vec![Col::V(a), Col::F(t)] }); for (i, f) in r.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeRotateRotation" => { let (a, b) = (n.fld("Rotation")?, n.fld("Rotate By")?); if n.prop("rotation_space") == "LOCAL" { map2(a, b, |a: Quat, b: Quat| a * b) } else { map2(a, b, |a: Quat, b: Quat| b * a) } }
        "FunctionNodeRotateVector" => { let (v, q) = (n.fld("Vector")?, n.fld("Rotation")?); map2(v, q, |v: Vec3, q: Quat| q * v) }
        "FunctionNodeRotateEuler" => { let r = n.fld("Rotation")?; let by = if n.prop("rotation_type") == "AXIS_ANGLE" { let (a, t) = (n.fld("Axis")?, n.fld("Angle")?); map2(a, t, |a: Vec3, t: f32| if a.length_squared() > 0.0 { Quat::from_axis_angle(a.normalize(), t) } else { Quat::IDENTITY }) } else { cast_to(n.fld("Rotate By")?, Ty::Q) }; let r = cast_to(r, Ty::Q); map1(if n.prop("space") == "LOCAL" { map2(r, by, |a: Quat, b: Quat| a * b) } else { map2(r, by, |a: Quat, b: Quat| b * a) }, euler_of) }
        "FunctionNodeCombineMatrix" => { let a = (0..16).map(|i| n.fld_at(i)).collect::<Result<Vec<_>>>()?; call(&[Ty::M], a, |s, len| vec![Col::M((0..width(s, len)).map(|i| Mat4::from_cols_array(&std::array::from_fn(|j| at(f32::get(s[j]), i)))).collect())]).remove(0) }
        "FunctionNodeSeparateMatrix" => { let m = n.fld("Matrix")?; for (i, f) in parts(Ty::M, 16, m, |c, i| Mat4::get(c)[i].to_cols_array().to_vec()).into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeCombineTransform" => { let (t, r, s) = (n.fld("Translation")?, n.fld("Rotation")?, n.fld("Scale")?); map3(t, r, s, |t: Vec3, r: Quat, s: Vec3| Mat4::from_scale_rotation_translation(s, r, t)) }
        "FunctionNodeSeparateTransform" => { let m = n.fld("Transform")?; let r = call(&[Ty::V, Ty::Q, Ty::V], vec![m], |c, _| { let (mut a, mut b, mut d) = (vec![], vec![], vec![]); for m in Mat4::get(c[0]) { let (s, r, t) = srt(m); a.push(t); b.push(r); d.push(s); } vec![Col::V(a), Col::Q(b), Col::V(d)] }); for (i, f) in r.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeInvertMatrix" => { let m = n.fld("Matrix")?; let r = call(&[Ty::M, Ty::B], vec![m], |c, _| { let (mut a, mut b) = (vec![], vec![]); for m in Mat4::get(c[0]) { let i = m.as_dmat4().inverse(); let ok = m.determinant() != 0.0 && i.is_finite(); a.push(if ok { i.as_mat4() } else { Mat4::IDENTITY }); b.push(ok); } vec![Col::M(a), Col::B(b)] }); for (i, f) in r.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeMatrixDeterminant" => { let m = n.fld("Matrix")?; map1(m, |m: Mat4| m.determinant()) } "FunctionNodeTransposeMatrix" => { let m = n.fld("Matrix")?; map1(m, |m: Mat4| m.transpose()) } "FunctionNodeMatrixMultiply" => { let (a, b) = (n.fld("Matrix")?, n.fld("Matrix_001")?); map2(a, b, |a: Mat4, b: Mat4| a * b) }
        "FunctionNodeMatrixSVD" => { let m = n.fld("Matrix")?; let r = call(&[Ty::M, Ty::V, Ty::M], vec![m], |c, _| { let (mut a, mut b, mut d) = (vec![], vec![], vec![]); for m in Mat4::get(c[0]) { let (u, s, v) = svd(Mat3::from_mat4(*m)); a.push(Mat4::from_mat3(u)); b.push(s); d.push(Mat4::from_mat3(v)); } vec![Col::M(a), Col::V(b), Col::M(d)] }); for (i, f) in r.into_iter().enumerate() { n.out_at(i, f)?; } return Ok(true); }
        "FunctionNodeTransformPoint" => { let (v, m) = (n.fld("Vector")?, n.fld("Transform")?); map2(v, m, |v: Vec3, m: Mat4| m.transform_point3(v)) } "FunctionNodeTransformDirection" => { let (v, m) = (n.fld("Direction")?, n.fld("Transform")?); map2(v, m, |v: Vec3, m: Mat4| m.transform_vector3(v)) } "FunctionNodeProjectPoint" => { let (v, m) = (n.fld("Vector")?, n.fld("Transform")?); map2(v, m, |v: Vec3, m: Mat4| { let p = m * v.extend(1.0); p.truncate() / p.w }) }
        _ => return Ok(false),
    };
    let _ = EulerRot::XYZ; n.out_at(0, out)?; Ok(true)
}
