//! What flows through sockets: columns of values, fields over elements, geometries, grids, lists, bundles, closures and datablocks.
use crate::{field::*, geo::Geo};
use std::sync::Arc;
use xen_core::{glam::{IVec3, Vec4}, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ty { F, I, B, V, C, Q, M, S, I3 }
/// Values of one type. A column of length 1 stands for the same value everywhere.
#[derive(Clone, Debug, PartialEq)]
pub enum Col { F(Vec<f32>), I(Vec<i32>), B(Vec<bool>), V(Vec<Vec3>), /// Colour with alpha, scene linear.
    C(Vec<Vec4>), Q(Vec<Quat>), M(Vec<Mat4>), S(Vec<Arc<str>>), I3(Vec<IVec3>) }

#[macro_export]
macro_rules! on_col { ($c:expr, $v:ident => $e:expr) => { match $c { Col::F($v) => $e, Col::I($v) => $e, Col::B($v) => $e, Col::V($v) => $e, Col::C($v) => $e, Col::Q($v) => $e, Col::M($v) => $e, Col::S($v) => $e, Col::I3($v) => $e } } }
#[macro_export]
macro_rules! re_col { ($c:expr, $v:ident => $e:expr) => { match $c { Col::F($v) => Col::F($e), Col::I($v) => Col::I($e), Col::B($v) => Col::B($e), Col::V($v) => Col::V($e), Col::C($v) => Col::C($e), Col::Q($v) => Col::Q($e), Col::M($v) => Col::M($e), Col::S($v) => Col::S($e), Col::I3($v) => Col::I3($e) } } }

/// A value type of columns.
pub trait Elem: Clone + Send + Sync + 'static { const TY: Ty; fn get(c: &Col) -> &[Self]; fn put(v: Vec<Self>) -> Col; fn zero() -> Self; }
macro_rules! elem { ($($t:ty, $k:ident, $z:expr;)*) => { $(impl Elem for $t { const TY: Ty = Ty::$k; fn get(c: &Col) -> &[Self] { match c { Col::$k(v) => v, _ => &[] } } fn put(v: Vec<Self>) -> Col { Col::$k(v) } fn zero() -> Self { $z } })* } }
elem! { f32, F, 0.0; i32, I, 0; bool, B, false; Vec3, V, Vec3::ZERO; Vec4, C, Vec4::ZERO; Quat, Q, Quat::IDENTITY; Mat4, M, Mat4::IDENTITY; Arc<str>, S, "".into(); IVec3, I3, IVec3::ZERO; }
#[inline(always)]
pub fn at<T: Clone>(v: &[T], i: usize) -> T { if v.len() == 1 { v[0].clone() } else { v[i].clone() } }

impl Col {
    pub fn len(&self) -> usize { on_col!(self, v => v.len()) }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn ty(&self) -> Ty { match self { Col::F(_) => Ty::F, Col::I(_) => Ty::I, Col::B(_) => Ty::B, Col::V(_) => Ty::V, Col::C(_) => Ty::C, Col::Q(_) => Ty::Q, Col::M(_) => Ty::M, Col::S(_) => Ty::S, Col::I3(_) => Ty::I3 } }
    pub fn zeros(ty: Ty, n: usize) -> Col { match ty { Ty::F => Col::F(vec![0.0; n]), Ty::I => Col::I(vec![0; n]), Ty::B => Col::B(vec![false; n]), Ty::V => Col::V(vec![Vec3::ZERO; n]), Ty::C => Col::C(vec![Vec4::ZERO; n]), Ty::Q => Col::Q(vec![Quat::IDENTITY; n]), Ty::M => Col::M(vec![Mat4::IDENTITY; n]), Ty::S => Col::S(vec!["".into(); n]), Ty::I3 => Col::I3(vec![IVec3::ZERO; n]) } }
    /// What stands for a value that is not there: zero throughout, also for turns and matrices.
    pub fn none(ty: Ty) -> Col { match ty { Ty::Q => Col::Q(vec![Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)]), Ty::M => Col::M(vec![Mat4::ZERO]), ty => Col::zeros(ty, 1) } }
    /// One value an element.
    pub fn full(self, n: usize) -> Col { if self.len() == n { return self; } re_col!(self, v => match v.into_iter().next() { Some(x) => vec![x; n], None => vec![] }) }
    pub fn range(&self, r: std::ops::Range<usize>) -> Col { re_col!(self, v => v[r].to_vec()) }
    pub fn at(&self, i: usize) -> Col { re_col!(self, v => vec![at(v, i)]) }
    pub fn take(&self, ix: &[u32]) -> Col { if self.len() == 1 { return self.clone().full(ix.len()); } re_col!(self, v => gather(v, ix)) }
    /// Element `ix[i]`, or the zero of the type outside the column.
    pub fn take_or_zero(&self, ix: &[i32]) -> Col { let n = self.len(); let z = match self.ty() { Ty::Q => Col::Q(vec![Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)]), Ty::C => Col::C(vec![Vec4::ZERO]), Ty::M => Col::M(vec![Mat4::ZERO]), t => Col::zeros(t, 1) }; fn g<T: Clone>(v: &[T], z: &[T], ix: &[i32], n: usize) -> Vec<T> { ix.iter().map(|&i| if i >= 0 && (i as usize) < n { v[i as usize].clone() } else { z[0].clone() }).collect() }
        match (self, &z) { (Col::F(v), Col::F(z)) => Col::F(g(v, z, ix, n)), (Col::I(v), Col::I(z)) => Col::I(g(v, z, ix, n)), (Col::B(v), Col::B(z)) => Col::B(g(v, z, ix, n)), (Col::V(v), Col::V(z)) => Col::V(g(v, z, ix, n)), (Col::C(v), Col::C(z)) => Col::C(g(v, z, ix, n)), (Col::Q(v), Col::Q(z)) => Col::Q(g(v, z, ix, n)), (Col::M(v), Col::M(z)) => Col::M(g(v, z, ix, n)), (Col::S(v), Col::S(z)) => Col::S(g(v, z, ix, n)), (Col::I3(v), Col::I3(z)) => Col::I3(g(v, z, ix, n)), _ => z.clone() } }
    pub fn append(&mut self, o: &Col) { match (self, o) { (Col::F(a), Col::F(b)) => a.extend_from_slice(b), (Col::I(a), Col::I(b)) => a.extend_from_slice(b), (Col::B(a), Col::B(b)) => a.extend_from_slice(b), (Col::V(a), Col::V(b)) => a.extend_from_slice(b), (Col::C(a), Col::C(b)) => a.extend_from_slice(b), (Col::Q(a), Col::Q(b)) => a.extend_from_slice(b), (Col::M(a), Col::M(b)) => a.extend_from_slice(b), (Col::S(a), Col::S(b)) => a.extend_from_slice(b), (Col::I3(a), Col::I3(b)) => a.extend_from_slice(b), _ => {} } }
    /// Writes `from` (as long as `ix`, or one value) to these elements.
    pub fn scatter(&mut self, ix: &[u32], from: &Col) { match (self, from) { (Col::F(a), Col::F(b)) => put(a, ix, b), (Col::I(a), Col::I(b)) => put(a, ix, b), (Col::B(a), Col::B(b)) => put(a, ix, b), (Col::V(a), Col::V(b)) => put(a, ix, b), (Col::C(a), Col::C(b)) => put(a, ix, b), (Col::Q(a), Col::Q(b)) => put(a, ix, b), (Col::M(a), Col::M(b)) => put(a, ix, b), (Col::S(a), Col::S(b)) => put(a, ix, b), (Col::I3(a), Col::I3(b)) => put(a, ix, b), _ => {} } }
}
fn put<T: Clone>(a: &mut [T], ix: &[u32], b: &[T]) { for (k, &i) in ix.iter().enumerate() { a[i as usize] = at(b, k); } }
pub fn gather<T: Clone + Send + Sync>(v: &[T], ix: &[u32]) -> Vec<T> { use rayon::prelude::*; if ix.len() < 1 << 15 { ix.iter().map(|&i| v[i as usize].clone()).collect() } else { ix.par_iter().with_min_len(4096).map(|&i| v[i as usize].clone()).collect() } }

/// Rotations as Blender's XYZ Euler angles: of the two triples, the one with the smaller sum of angles.
pub fn euler_of(q: Quat) -> Vec3 {
    let m = Mat3::from_quat(q.normalize()); let (a, b, c) = (m.x_axis, m.y_axis, m.z_axis); let cy = a.x.hypot(a.y);
    if cy > 1e-6 { let e = Vec3::new(b.z.atan2(c.z), (-a.z).atan2(cy), a.y.atan2(a.x)); let f = Vec3::new((-b.z).atan2(-c.z), (-a.z).atan2(-cy), (-a.y).atan2(-a.x)); if e.abs().element_sum() > f.abs().element_sum() { f } else { e } } else { Vec3::new((-c.y).atan2(b.y), (-a.z).atan2(cy), 0.0) }
}
pub fn quat_of(e: Vec3) -> Quat { Quat::from_euler(EulerRot::ZYX, e.z, e.y, e.x) }
/// The rotation of a matrix, scale and mirroring taken off.
pub fn mat_quat(m: &Mat4) -> Quat { let (_, r, _) = srt(m); r }
/// Scale, rotation, translation; a mirroring matrix gets a negative scale on all axes, as in Blender.
pub fn srt(m: &Mat4) -> (Vec3, Quat, Vec3) {
    let a = Mat3::from_mat4(*m); let mut s = Vec3::new(a.x_axis.length(), a.y_axis.length(), a.z_axis.length()); if a.determinant() < 0.0 { s = -s; }
    let d = |v: Vec3, l: f32, e: Vec3| if l != 0.0 { v / l } else { e }; let r = Mat3::from_cols(d(a.x_axis, s.x, Vec3::X), d(a.y_axis, s.y, Vec3::Y), d(a.z_axis, s.z, Vec3::Z)); (s, Quat::from_mat3(&r).normalize(), m.w_axis.truncate())
}
/// A turn as an axis as long as its angle (up to a whole turn), and back: turns are averaged that way.
pub fn log(q: Quat) -> Vec3 { let v = Vec3::new(q.x, q.y, q.z); let s = v.length(); if s > 1e-9 { v * (2.0 * s.atan2(q.w) / s) } else { Vec3::ZERO } }
pub fn unlog(v: Vec3) -> Quat { Quat::from_scaled_axis(v) }
pub fn luma(c: Vec4) -> f32 { c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722 }
fn each<A, B>(v: &[A], f: impl Fn(&A) -> B) -> Vec<B> { v.iter().map(f).collect() }
/// Implicit conversion. A pair that Blender does not convert gives the wanted type's zero.
pub fn cast(c: &Col, to: Ty) -> Col {
    use Col::*; if c.ty() == to { return c.clone(); } let n = c.len();
    match to {
        Ty::F => F(match c { I(v) => each(v, |x| *x as f32), B(v) => each(v, |x| *x as u8 as f32), V(v) => each(v, |x| (x.x + x.y + x.z) / 3.0), C(v) => each(v, |x| luma(*x)), I3(v) => each(v, |x| (x.x + x.y + x.z) as f32 / 3.0), _ => vec![0.0; n] }),
        Ty::I => I(match c { F(v) => each(v, |x| *x as i32), B(v) => each(v, |x| *x as i32), V(v) => each(v, |x| ((x.x + x.y + x.z) / 3.0) as i32), C(v) => each(v, |x| luma(*x) as i32), I3(v) => each(v, |x| (x.x + x.y + x.z) / 3), _ => vec![0; n] }),
        Ty::B => B(match c { F(v) => each(v, |x| *x > 0.0), I(v) => each(v, |x| *x > 0), V(v) => each(v, |x| *x != Vec3::ZERO), C(v) => each(v, |x| luma(*x) > 0.0), I3(v) => each(v, |x| *x != IVec3::ZERO), _ => vec![false; n] }),
        Ty::V => V(match c { F(v) => each(v, |x| Vec3::splat(*x)), I(v) => each(v, |x| Vec3::splat(*x as f32)), B(v) => each(v, |x| Vec3::splat(*x as u8 as f32)), C(v) => each(v, |x| x.truncate()), Q(v) => each(v, |q| euler_of(*q)), I3(v) => each(v, |x| x.as_vec3()), _ => vec![Vec3::ZERO; n] }),
        Ty::C => C(match c { F(v) => each(v, |x| Vec3::splat(*x).extend(1.0)), I(v) => each(v, |x| Vec3::splat(*x as f32).extend(1.0)), B(v) => each(v, |x| Vec3::splat(*x as u8 as f32).extend(1.0)), V(v) => each(v, |x| x.extend(1.0)), I3(v) => each(v, |x| x.as_vec3().extend(1.0)), _ => vec![Vec4::new(0.0, 0.0, 0.0, 1.0); n] }),
        Ty::Q => Q(match c { V(v) => each(v, |e| quat_of(*e)), M(v) => each(v, mat_quat), _ => vec![Quat::IDENTITY; n] }),
        Ty::M => M(match c { Q(v) => each(v, |q| Mat4::from_quat(*q)), _ => vec![Mat4::IDENTITY; n] }),
        Ty::I3 => I3(match c { V(v) => each(v, |x| x.as_ivec3()), F(v) => each(v, |x| IVec3::splat(*x as i32)), I(v) => each(v, |x| IVec3::splat(*x)), B(v) => each(v, |x| IVec3::splat(*x as i32)), C(v) => each(v, |x| x.truncate().as_ivec3()), _ => vec![IVec3::ZERO; n] }),
        Ty::S => S(vec!["".into(); n]),
    }
}

/// The column type of a socket kind or an attribute's data type; None for geometry, datablocks and the like.
pub fn ty_of(k: &str) -> Option<Ty> { Some(match k { "VALUE" | "FLOAT" => Ty::F, "INT" | "INT8" => Ty::I, "BOOLEAN" => Ty::B, "VECTOR" | "FLOAT_VECTOR" | "FLOAT2" => Ty::V, "RGBA" | "FLOAT_COLOR" | "BYTE_COLOR" => Ty::C, "ROTATION" | "QUATERNION" => Ty::Q, "MATRIX" | "FLOAT4X4" => Ty::M, "STRING" | "MENU" => Ty::S, "INT_VECTOR" | "INT32_2D" | "INT16_2D" => Ty::I3, _ => return None }) }
pub fn constant(v: &PropValue, ty: Ty) -> Col {
    let f = v.as_floats().map(<[f64]>::to_vec).unwrap_or_default(); let g = |i: usize| f.get(i).copied().unwrap_or(0.0) as f32; let one = v.as_f64().unwrap_or(0.0);
    match ty {
        Ty::F => Col::F(vec![one as f32]), Ty::I => Col::I(vec![v.as_i64().unwrap_or(0) as i32]), Ty::B => Col::B(vec![v.as_bool().unwrap_or(false)]), Ty::V => Col::V(vec![if f.is_empty() { Vec3::splat(one as f32) } else { Vec3::new(g(0), g(1), g(2)) }]), Ty::C => Col::C(vec![Vec4::new(g(0), g(1), g(2), if f.len() < 4 { 1.0 } else { g(3) })]),
        // A plain triple is Euler angles; four numbers are w, x, y, z.
        Ty::Q => Col::Q(vec![if f.len() == 4 { Quat::from_xyzw(g(1), g(2), g(3), g(0)).normalize() } else { quat_of(Vec3::new(g(0), g(1), g(2))) }]),
        Ty::M => Col::M(vec![if f.len() == 16 { Mat4::from_cols_array(&std::array::from_fn(|i| g(i))).transpose() } else { Mat4::IDENTITY }]), Ty::S => Col::S(vec![v.as_str().unwrap_or("").into()]), Ty::I3 => Col::I3(vec![IVec3::new(g(0) as i32, g(1) as i32, g(2) as i32)]),
    }
}

/// `items` for what is not a column: geometries, datablocks, bundles.
#[derive(Clone, Debug)]
pub enum List { Col(Col), Items(Vec<Val>) }
impl List { pub fn len(&self) -> usize { match self { List::Col(c) => c.len(), List::Items(v) => v.len() } } pub fn is_empty(&self) -> bool { self.len() == 0 } pub fn at(&self, i: usize) -> Val { match self { List::Col(c) => Val::Fld(konst(c.at(i))), List::Items(v) => v[i].clone() } } }
pub type Bundle = IndexMap<String, Val>;
#[derive(Clone, Debug, Default)]
pub enum Val { #[default] None, Fld(Fld), Geo(Arc<Geo>), Grid(Arc<crate::grid::Grid>), List(Arc<List>), Bundle(Arc<Bundle>), Closure(Arc<crate::run::Closure>), Ref(DataRef), /// A datablock kept by name: fonts, sounds.
    Named(Arc<str>) }
impl From<Fld> for Val { fn from(f: Fld) -> Self { Val::Fld(f) } }
impl From<Geo> for Val { fn from(g: Geo) -> Self { Val::Geo(Arc::new(g)) } }
