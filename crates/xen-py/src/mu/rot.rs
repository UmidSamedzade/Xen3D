use super::{math::*, *};
use pyo3::{IntoPyObjectExt, basic::CompareOp};

/// The rotation matrix of an Euler, Quaternion or Matrix.
pub fn rotation_of(o: &Bound<'_, PyAny>, what: &str) -> PyResult<M3> {
    let py = o.py();
    if let Ok(e) = o.cast::<Euler>() { return Ok(euler_mat(d3(&e.get().core.get(py)?), &e.get().order(py)?)); }
    if let Ok(q) = o.cast::<Quaternion>() { return Ok(q_mat(q_unit(d4(&q.get().core.get(py)?)))); }
    if let Ok(m) = o.cast::<Matrix>() { return Ok(normalize_cols(m.get().m3(py)?)); }
    Err(PyTypeError::new_err(format!("{what}: expected a Euler, Quaternion or Matrix type, found {}", type_name(o))))
}
pub fn d3(v: &[f32]) -> V3 { [v[0] as f64, v[1] as f64, v[2] as f64] }
pub fn d4(v: &[f32]) -> Q { [v[0] as f64, v[1] as f64, v[2] as f64, v[3] as f64] }
fn eq(py: Python<'_>, equal: bool, op: CompareOp) -> PyResult<Py<PyAny>> { match op { CompareOp::Eq => equal.into_py_any(py), CompareOp::Ne => (!equal).into_py_any(py), _ => Ok(py.NotImplemented()) } }
pub fn check_order(o: &str, what: &str) -> PyResult<()> { if order_axes(o).is_none() { Err(PyValueError::new_err(format!("{what}: invalid euler order '{o}'"))) } else { Ok(()) } }

#[pyclass(frozen, sequence, subclass, module = "mathutils")]
pub struct Quaternion { pub core: Core }
impl Quaternion {
    pub fn create(py: Python<'_>, q: Q) -> PyResult<Py<Self>> { Py::new(py, Self { core: Core::new(nums(&q)) }) }
    pub fn q(&self, py: Python<'_>) -> PyResult<Q> { Ok(d4(&self.core.get(py)?)) }
    fn put(&self, py: Python<'_>, q: Q) -> PyResult<()> { self.core.put(py, &nums(&q)) }
}
fn four(o: &Bound<'_, PyAny>, what: &str) -> PyResult<Q> { Ok(d4(&floats_n(o, 4, what)?)) }
fn inverse(q: Q) -> Q { let k = q_dot(q, q); let c = q_conj(q); if k > 0.0 { c.map(|x| x / k) } else { c } }

value_type!(Quaternion, "Quaternion", |_, core| Quaternion { core }, {
    #[new]
    #[pyo3(signature = (seq=None, angle=None, /))]
    fn new(seq: Option<&Bound<'_, PyAny>>, angle: Option<f64>) -> PyResult<Self> {
        let q = match (seq, angle) {
            (None, _) => [1.0, 0.0, 0.0, 0.0],
            (Some(s), Some(a)) => q_axis_angle(vec3(s, "mathutils.Quaternion()")?, a),
            (Some(s), None) => { let v = floats(s)?; match v.len() { 4 => d4(&v), 3 => q_axis_angle(d3(&v), len(d3(&v))), n => return Err(PyValueError::new_err(format!("mathutils.Quaternion(): sequence size is {n}, expected 3 or 4"))) } }
        };
        Ok(Self { core: Core::new(nums(&q)) })
    }
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> { Ok(format!("Quaternion({})", tuple_repr(&self.core.get(py)?))) }
    fn __str__(&self, py: Python<'_>) -> PyResult<String> { let q = self.core.get(py)?; Ok(format!("<Quaternion (w={:.4}, x={:.4}, y={:.4}, z={:.4})>", q[0], q[1], q[2], q[3])) }
    fn __reduce__<'p>(slf: &Bound<'p, Self>) -> PyResult<(Bound<'p, PyAny>, (Bound<'p, PyTuple>,))> { let py = slf.py(); Ok((py.get_type::<Quaternion>().into_any(), (PyTuple::new(py, slf.get().core.get(py)?.iter().map(|x| *x as f64))?,))) }
    fn __richcmp__(&self, py: Python<'_>, o: &Bound<'_, PyAny>, op: CompareOp) -> PyResult<Py<PyAny>> { let e = match o.cast::<Quaternion>() { Ok(w) => same(&self.core.get(py)?, &w.get().core.get(py)?), Err(_) => false }; eq(py, e, op) }
    #[getter] fn w(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.q(py)?[0]) }
    #[getter] fn x(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.q(py)?[1]) }
    #[getter] fn y(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.q(py)?[2]) }
    #[getter] fn z(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.q(py)?[3]) }
    #[setter] fn set_w(&self, py: Python<'_>, v: f64) -> PyResult<()> { let mut q = self.q(py)?; q[0] = v; self.put(py, q) }
    #[setter] fn set_x(&self, py: Python<'_>, v: f64) -> PyResult<()> { let mut q = self.q(py)?; q[1] = v; self.put(py, q) }
    #[setter] fn set_y(&self, py: Python<'_>, v: f64) -> PyResult<()> { let mut q = self.q(py)?; q[2] = v; self.put(py, q) }
    #[setter] fn set_z(&self, py: Python<'_>, v: f64) -> PyResult<()> { let mut q = self.q(py)?; q[3] = v; self.put(py, q) }
    #[getter] fn magnitude(&self, py: Python<'_>) -> PyResult<f64> { Ok(q_len(self.q(py)?)) }
    #[getter] fn angle(&self, py: Python<'_>) -> PyResult<f64> { let a = q_to_axis_angle(self.q(py)?).1; Ok(if a > std::f64::consts::PI { a - std::f64::consts::TAU } else { a }) }
    #[setter] fn set_angle(&self, py: Python<'_>, a: f64) -> PyResult<()> { let q = self.q(py)?; let l = q_len(q); self.put(py, q_axis_angle(q_to_axis_angle(q).0, a).map(|x| x * l)) }
    #[getter] fn axis(&self, py: Python<'_>) -> PyResult<Py<Vector>> { new_vector(py, &q_to_axis_angle(self.q(py)?).0) }
    #[setter] fn set_axis(&self, py: Python<'_>, a: &Bound<'_, PyAny>) -> PyResult<()> { let q = self.q(py)?; let l = q_len(q); self.put(py, q_axis_angle(vec3(a, "quat.axis = other")?, q_to_axis_angle(q).1).map(|x| x * l)) }
    fn identity(&self, py: Python<'_>) -> PyResult<()> { self.put(py, [1.0, 0.0, 0.0, 0.0]) }
    fn negate(&self, py: Python<'_>) -> PyResult<()> { self.put(py, self.q(py)?.map(|x| -x)) }
    fn conjugate(&self, py: Python<'_>) -> PyResult<()> { self.put(py, q_conj(self.q(py)?)) }
    fn conjugated(&self, py: Python<'_>) -> PyResult<Py<Self>> { Self::create(py, q_conj(self.q(py)?)) }
    fn invert(&self, py: Python<'_>) -> PyResult<()> { self.put(py, inverse(self.q(py)?)) }
    fn inverted(&self, py: Python<'_>) -> PyResult<Py<Self>> { Self::create(py, inverse(self.q(py)?)) }
    fn normalize(&self, py: Python<'_>) -> PyResult<()> { self.put(py, q_unit(self.q(py)?)) }
    fn normalized(&self, py: Python<'_>) -> PyResult<Py<Self>> { Self::create(py, q_unit(self.q(py)?)) }
    #[pyo3(signature = (order="XYZ", euler_compat=None))]
    fn to_euler(&self, py: Python<'_>, order: &str, euler_compat: Option<&Bound<'_, Euler>>) -> PyResult<Py<Euler>> {
        check_order(order, "Quaternion.to_euler()")?; let m = q_mat(q_unit(self.q(py)?));
        Euler::create(py, match euler_compat { Some(e) => mat_euler_near(m, order, d3(&e.get().core.get(py)?)), None => mat_euler(m, order) }, order)
    }
    fn to_matrix(&self, py: Python<'_>) -> PyResult<Py<Matrix>> { Matrix::from3(py, q_mat(self.q(py)?)) }
    fn to_axis_angle(&self, py: Python<'_>) -> PyResult<(Py<Vector>, f64)> { let (a, r) = q_to_axis_angle(self.q(py)?); Ok((new_vector(py, &a)?, r)) }
    fn to_exponential_map(&self, py: Python<'_>) -> PyResult<Py<Vector>> { let mut q = q_unit(self.q(py)?); if q[0] < 0.0 { q = q.map(|x| -x); } let (a, r) = q_to_axis_angle(q); new_vector(py, &scale(a, r)) }
    fn to_swing_twist(&self, py: Python<'_>, axis: &str) -> PyResult<(Py<Self>, f64)> {
        let i = "XYZ".find(axis).filter(|_| axis.len() == 1).ok_or_else(|| PyValueError::new_err("Quaternion.to_swing_twist(): the axis argument must be 'X', 'Y' or 'Z'"))?;
        let q = q_unit(self.q(py)?); let mut t = [q[0], 0.0, 0.0, 0.0]; t[i + 1] = q[i + 1]; let t = q_unit(t);
        let a = 2.0 * t[i + 1].atan2(t[0]); let a = if a > std::f64::consts::PI { a - std::f64::consts::TAU } else if a < -std::f64::consts::PI { a + std::f64::consts::TAU } else { a };
        Ok((Self::create(py, q_mul(q, q_conj(t)))?, a))
    }
    fn cross(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { Self::create(py, q_mul(self.q(py)?, four(other, "Quaternion.cross(other), invalid 'other' arg")?)) }
    fn dot(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<f64> { Ok(q_dot(self.q(py)?, four(other, "Quaternion.dot(other), invalid 'other' arg")?)) }
    fn rotation_difference(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let b = four(other, "Quaternion.rotation_difference(other), invalid 'other' arg")?; Self::create(py, q_unit(q_mul(inverse(self.q(py)?), b))) }
    fn slerp(&self, py: Python<'_>, other: &Bound<'_, PyAny>, factor: f64) -> PyResult<Py<Self>> {
        if !(0.0..=1.0).contains(&factor) { return Err(PyValueError::new_err("quat.slerp(): interpolation factor must be between 0.0 and 1.0")); }
        Self::create(py, slerp(self.q(py)?, four(other, "Quaternion.slerp(other), invalid 'other' arg")?, factor))
    }
    fn rotate(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<()> { let q = self.q(py)?; let l = q_len(q); let r = mat_q(mul(rotation_of(other, "Quaternion.rotate(value)")?, q_mat(q_unit(q)))); self.put(py, r.map(|x| x * l)) }
    fn make_compatible(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<()> { let q = self.q(py)?; let o = four(other, "Quaternion.make_compatible(other), invalid 'other' arg")?; if q_dot(q, o) < 0.0 { self.put(py, q.map(|x| -x)) } else { Ok(()) } }
    fn __neg__(&self, py: Python<'_>) -> PyResult<Py<Self>> { Self::create(py, self.q(py)?.map(|x| -x)) }
    fn __add__(&self, py: Python<'_>, o: &Bound<'_, Quaternion>) -> PyResult<Py<Self>> { let (a, b) = (self.q(py)?, o.get().q(py)?); Self::create(py, [0, 1, 2, 3].map(|i| a[i] + b[i])) }
    fn __sub__(&self, py: Python<'_>, o: &Bound<'_, Quaternion>) -> PyResult<Py<Self>> { let (a, b) = (self.q(py)?, o.get().q(py)?); Self::create(py, [0, 1, 2, 3].map(|i| a[i] - b[i])) }
    fn __mul__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> {
        let a = self.q(py)?; if let Ok(b) = o.cast::<Quaternion>() { let b = b.get().q(py)?; return Self::create(py, [0, 1, 2, 3].map(|i| a[i] * b[i])); }
        let k = o.extract::<f64>().map_err(|_| PyTypeError::new_err(format!("Quaternion multiplication: not supported between 'Quaternion' and '{}' types; use @ to combine rotations", type_name(o))))?; Self::create(py, a.map(|x| x * k))
    }
    fn __rmul__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.__mul__(py, o) }
    fn __matmul__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let a = self.q(py)?; if let Ok(b) = o.cast::<Quaternion>() { return Self::create(py, q_mul(a, b.get().q(py)?))?.into_py_any(py); }
        if let Ok(v) = o.cast::<Vector>() { let v = v.get().core.get(py)?; if v.len() != 3 { return Err(PyValueError::new_err("Vector multiplication: only 3D vector rotations (with quats) currently supported")); }
            let r = q_mul(q_mul(a, [0.0, v[0] as f64, v[1] as f64, v[2] as f64]), q_conj(a)); return new_vector(py, &r[1..])?.into_py_any(py); }
        Err(PyTypeError::new_err(format!("Quaternion multiplication: not supported between 'Quaternion' and '{}' types", type_name(o))))
    }
});

#[pyclass(frozen, sequence, subclass, module = "mathutils")]
pub struct Euler { pub core: Core, order: Mutex<u8> }
impl Euler {
    pub fn create(py: Python<'_>, e: V3, order: &str) -> PyResult<Py<Self>> { Self::wrap(py, nums(&e), order, Owner::None) }
    pub fn wrap(py: Python<'_>, e: Nums, order: &str, owner: Owner) -> PyResult<Py<Self>> { Py::new(py, Self { core: Core::owned(e, owner), order: Mutex::new(ORDERS.iter().position(|o| *o == order).unwrap_or(0) as u8) }) }
    fn e(&self, py: Python<'_>) -> PyResult<V3> { Ok(d3(&self.core.get(py)?)) }
}
value_type!(Euler, "Euler", |s: &Euler, core| Euler { core, order: Mutex::new(*lock(&s.order)) }, {
    #[new]
    #[pyo3(signature = (seq=None, order="XYZ", /))]
    fn new(seq: Option<&Bound<'_, PyAny>>, order: &str) -> PyResult<Self> {
        check_order(order, "mathutils.Euler()")?; let v = match seq { Some(s) => floats_n(s, 3, "mathutils.Euler()")?, None => smallvec::smallvec![0.0; 3] };
        Ok(Self { core: Core::new(v), order: Mutex::new(ORDERS.iter().position(|o| *o == order).unwrap_or(0) as u8) })
    }
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> { Ok(format!("Euler({}, '{}')", tuple_repr(&self.core.get(py)?), self.order(py)?)) }
    fn __str__(&self, py: Python<'_>) -> PyResult<String> { let e = self.core.get(py)?; Ok(format!("<Euler (x={:.4}, y={:.4}, z={:.4}), order='{}'>", e[0], e[1], e[2], self.order(py)?)) }
    fn __reduce__<'p>(slf: &Bound<'p, Self>) -> PyResult<(Bound<'p, PyAny>, (Bound<'p, PyTuple>, String))> { let py = slf.py(); Ok((py.get_type::<Euler>().into_any(), (PyTuple::new(py, slf.get().core.get(py)?.iter().map(|x| *x as f64))?, slf.get().order(py)?))) }
    fn __richcmp__(&self, py: Python<'_>, o: &Bound<'_, PyAny>, op: CompareOp) -> PyResult<Py<PyAny>> { let e = match o.cast::<Euler>() { Ok(w) => self.order(py)? == w.get().order(py)? && same(&self.core.get(py)?, &w.get().core.get(py)?), Err(_) => false }; eq(py, e, op) }
    #[getter] pub fn order(&self, _py: Python<'_>) -> PyResult<String> { Ok(ORDERS[*lock(&self.order) as usize].into()) }
    #[setter] fn set_order(&self, o: &str) -> PyResult<()> { check_order(o, "Euler.order")?; self.core.check_mutable()?; *lock(&self.order) = ORDERS.iter().position(|x| *x == o).unwrap_or(0) as u8; Ok(()) }
    #[getter] fn x(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.e(py)?[0]) }
    #[getter] fn y(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.e(py)?[1]) }
    #[getter] fn z(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.e(py)?[2]) }
    #[setter] fn set_x(&self, py: Python<'_>, v: f64) -> PyResult<()> { let mut e = self.core.get(py)?; e[0] = v as f32; self.core.put(py, &e) }
    #[setter] fn set_y(&self, py: Python<'_>, v: f64) -> PyResult<()> { let mut e = self.core.get(py)?; e[1] = v as f32; self.core.put(py, &e) }
    #[setter] fn set_z(&self, py: Python<'_>, v: f64) -> PyResult<()> { let mut e = self.core.get(py)?; e[2] = v as f32; self.core.put(py, &e) }
    fn zero(&self, py: Python<'_>) -> PyResult<()> { self.core.put(py, &[0.0; 3]) }
    fn to_matrix(&self, py: Python<'_>) -> PyResult<Py<Matrix>> { Matrix::from3(py, euler_mat(self.e(py)?, &self.order(py)?)) }
    fn to_quaternion(&self, py: Python<'_>) -> PyResult<Py<Quaternion>> { Quaternion::create(py, euler_q(self.e(py)?, &self.order(py)?)) }
    fn rotate_axis(&self, py: Python<'_>, axis: &str, angle: f64) -> PyResult<()> {
        let i = "XYZ".find(axis).filter(|_| axis.len() == 1).ok_or_else(|| PyValueError::new_err("Euler.rotate_axis(): expected the axis 'X', 'Y' or 'Z'"))?;
        let o = self.order(py)?; let e = self.e(py)?; self.core.put(py, &nums(&mat_euler_near(mul(euler_mat(e, &o), axis_mat(i, angle)), &o, e)))
    }
    fn rotate(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<()> { let o = self.order(py)?; let e = self.e(py)?; self.core.put(py, &nums(&mat_euler_near(mul(rotation_of(other, "Euler.rotate(value)")?, euler_mat(e, &o)), &o, e))) }
    fn make_compatible(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<()> { let o = d3(&floats_n(other, 3, "Euler.make_compatible(other), invalid 'other' arg")?); self.core.put(py, &nums(&compatible(self.e(py)?, o))) }
});

#[pyclass(frozen, sequence, subclass, module = "mathutils")]
pub struct Color { pub core: Core }
impl Color {
    fn c(&self, py: Python<'_>) -> PyResult<V3> { Ok(d3(&self.core.get(py)?)) }
    fn mapped(&self, py: Python<'_>, f: impl Fn(V3) -> V3) -> PyResult<Py<Self>> { self.make(py, nums(&f(self.c(py)?))) }
    fn set_channel(&self, py: Python<'_>, i: usize, v: f64) -> PyResult<()> { let mut c = self.core.get(py)?; c[i] = v as f32; self.core.put(py, &c) }
    fn set_hsv_channel(&self, py: Python<'_>, i: usize, v: f64) -> PyResult<()> { let mut h = rgb_hsv(self.c(py)?); h[i] = v.clamp(0.0, 1.0); self.core.put(py, &nums(&hsv_rgb(h))) }
    fn zip(&self, py: Python<'_>, o: &Bound<'_, PyAny>, f: fn(f32, f32) -> f32) -> PyResult<Py<Self>> {
        let Ok(b) = o.cast::<Color>() else { return Err(PyTypeError::new_err(format!("Color arithmetic: (Color + {}) invalid type for this operation", type_name(o)))) };
        self.make(py, self.core.get(py)?.iter().zip(b.get().core.get(py)?).map(|(a, b)| f(*a, b)).collect())
    }
}
/// Linear Rec.709 to CIE XYZ (D65), and the gamuts Blender names, from their published primaries.
const REC709_XYZ: M3 = [[0.4123907992659595, 0.357584339383878, 0.1804807884018343], [0.21263900587151027, 0.715168678767756, 0.07219231536073371], [0.01933081871559182, 0.11919477979462598, 0.9505321522496607]];
const REC2020_XYZ: M3 = [[0.6369580483012914, 0.14461690358620832, 0.1688809751641721], [0.2627002120112671, 0.6779980715188708, 0.05930171646986196], [0.0, 0.028072693049087428, 1.060985057710791]];
/// ACES white (D60) is adapted to D65 by Bradford.
const ACES_XYZ_D65: M3 = [[0.938279849239345, -0.00445144581227847, 0.0166275235564231], [0.337368890823117, 0.729521566676754, -0.066890457499083], [0.00117395084939056, -0.00371070640198378, 1.09159450636463]];
const ACESCG_XYZ_D65: M3 = [[0.652238098, 0.128237084, 0.169982712], [0.267672197, 0.674339996, 0.0579878], [-0.00538181, 0.0013690, 1.0930707]];
fn invert3(m: M3) -> M3 { let d = det(m); let c = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])]; [0, 1, 2].map(|i| [0, 1, 2].map(|j| c[j][i] / d)) }
value_type!(Color, "Color", |_, core| Color { core }, {
    #[new]
    #[pyo3(signature = (rgb=None, /))]
    fn new(rgb: Option<&Bound<'_, PyAny>>) -> PyResult<Self> { Ok(Self { core: Core::new(match rgb { Some(s) => floats_n(s, 3, "mathutils.Color()")?, None => smallvec::smallvec![0.0; 3] }) }) }
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> { Ok(format!("Color({})", tuple_repr(&self.core.get(py)?))) }
    fn __str__(&self, py: Python<'_>) -> PyResult<String> { let c = self.core.get(py)?; Ok(format!("<Color (r={:.4}, g={:.4}, b={:.4})>", c[0], c[1], c[2])) }
    fn __reduce__<'p>(slf: &Bound<'p, Self>) -> PyResult<(Bound<'p, PyAny>, (Bound<'p, PyTuple>,))> { let py = slf.py(); Ok((py.get_type::<Color>().into_any(), (PyTuple::new(py, slf.get().core.get(py)?.iter().map(|x| *x as f64))?,))) }
    fn __richcmp__(&self, py: Python<'_>, o: &Bound<'_, PyAny>, op: CompareOp) -> PyResult<Py<PyAny>> { let e = match o.cast::<Color>() { Ok(w) => same(&self.core.get(py)?, &w.get().core.get(py)?), Err(_) => false }; eq(py, e, op) }
    #[getter] fn r(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.c(py)?[0]) }
    #[getter] fn g(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.c(py)?[1]) }
    #[getter] fn b(&self, py: Python<'_>) -> PyResult<f64> { Ok(self.c(py)?[2]) }
    #[setter] fn set_r(&self, py: Python<'_>, v: f64) -> PyResult<()> { self.set_channel(py, 0, v) }
    #[setter] fn set_g(&self, py: Python<'_>, v: f64) -> PyResult<()> { self.set_channel(py, 1, v) }
    #[setter] fn set_b(&self, py: Python<'_>, v: f64) -> PyResult<()> { self.set_channel(py, 2, v) }
    #[getter] fn h(&self, py: Python<'_>) -> PyResult<f64> { Ok(rgb_hsv(self.c(py)?)[0]) }
    #[getter] fn s(&self, py: Python<'_>) -> PyResult<f64> { Ok(rgb_hsv(self.c(py)?)[1]) }
    #[getter] fn v(&self, py: Python<'_>) -> PyResult<f64> { Ok(rgb_hsv(self.c(py)?)[2]) }
    #[setter] fn set_h(&self, py: Python<'_>, v: f64) -> PyResult<()> { self.set_hsv_channel(py, 0, v) }
    #[setter] fn set_s(&self, py: Python<'_>, v: f64) -> PyResult<()> { self.set_hsv_channel(py, 1, v) }
    #[setter] fn set_v(&self, py: Python<'_>, v: f64) -> PyResult<()> { self.set_hsv_channel(py, 2, v) }
    #[getter] fn hsv(&self, py: Python<'_>) -> PyResult<(f64, f64, f64)> { let h = rgb_hsv(self.c(py)?); Ok((h[0], h[1], h[2])) }
    #[setter] fn set_hsv(&self, py: Python<'_>, v: &Bound<'_, PyAny>) -> PyResult<()> { let h = vec3(v, "Color.hsv")?.map(|x| x.clamp(0.0, 1.0)); self.core.put(py, &nums(&hsv_rgb(h))) }
    fn from_srgb_to_scene_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| c.map(srgb_to_linear)) }
    fn from_scene_linear_to_srgb(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| c.map(linear_to_srgb)) }
    fn from_scene_linear_to_rec709_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.copy(py) }
    fn from_rec709_linear_to_scene_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.copy(py) }
    fn from_scene_linear_to_xyz_d65(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(REC709_XYZ, c)) }
    fn from_xyz_d65_to_scene_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(invert3(REC709_XYZ), c)) }
    fn from_scene_linear_to_rec2020_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(mul(invert3(REC2020_XYZ), REC709_XYZ), c)) }
    fn from_rec2020_linear_to_scene_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(mul(invert3(REC709_XYZ), REC2020_XYZ), c)) }
    fn from_scene_linear_to_aces(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(mul(invert3(ACES_XYZ_D65), REC709_XYZ), c)) }
    fn from_aces_to_scene_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(mul(invert3(REC709_XYZ), ACES_XYZ_D65), c)) }
    fn from_scene_linear_to_acescg(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(mul(invert3(ACESCG_XYZ_D65), REC709_XYZ), c)) }
    fn from_acescg_to_scene_linear(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| mul_v(mul(invert3(REC709_XYZ), ACESCG_XYZ_D65), c)) }
    fn __neg__(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.mapped(py, |c| c.map(|x| -x)) }
    fn __add__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.zip(py, o, |a, b| a + b) }
    fn __sub__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.zip(py, o, |a, b| a - b) }
    fn __mul__(&self, py: Python<'_>, k: f64) -> PyResult<Py<Self>> { self.mapped(py, |c| scale(c, k)) }
    fn __rmul__(&self, py: Python<'_>, k: f64) -> PyResult<Py<Self>> { self.mapped(py, |c| scale(c, k)) }
    fn __truediv__(&self, py: Python<'_>, k: f64) -> PyResult<Py<Self>> { if k == 0.0 { return Err(PyZeroDivisionError::new_err("Color division: divide by zero error")); } self.mapped(py, |c| scale(c, 1.0 / k)) }
});
