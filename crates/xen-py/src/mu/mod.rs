//! `mathutils` in Rust: Vector, Matrix, Quaternion, Euler, Color. Values are stored as f32, as Blender does; formulas run in f64.
pub mod math;
pub mod matrix;
pub mod rot;
pub mod vector;

pub use matrix::{Matrix, MatrixAccess};
pub use rot::{Color, Euler, Quaternion};
pub use vector::Vector;

use pyo3::{exceptions::*, ffi, prelude::*, types::*};
use smallvec::SmallVec;
use std::sync::{Mutex, MutexGuard, atomic::{AtomicBool, Ordering}};

pub type Nums = SmallVec<[f32; 4]>;

/// Who holds the real value of a wrapped vector: reads fetch it, writes send it back.
pub enum Owner {
    None,
    Row(Py<Matrix>, usize),
    Col(Py<Matrix>, usize),
    Translation(Py<Matrix>),
    /// Any object with `_mu_get(key)` and `_mu_set(key, values)`.
    Object(Py<PyAny>, Py<PyAny>),
    /// The place of a BMesh vertex, or an element's value in the named layer.
    Elem(Py<crate::elem::BMElem>, Option<std::sync::Arc<str>>),
}

/// What one buffer view points into.
struct Snapshot { data: Vec<f32>, shape: Vec<ffi::Py_ssize_t>, strides: Vec<ffi::Py_ssize_t> }

pub struct Core { data: Mutex<Nums>, pub owner: Owner, frozen: AtomicBool }

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

impl Core {
    pub fn new(v: impl Into<Nums>) -> Self { Self { data: Mutex::new(v.into()), owner: Owner::None, frozen: AtomicBool::new(false) } }
    pub fn owned(v: impl Into<Nums>, owner: Owner) -> Self { Self { data: Mutex::new(v.into()), owner, frozen: AtomicBool::new(false) } }
    pub fn get(&self, py: Python<'_>) -> PyResult<Nums> {
        let fresh: Nums = match &self.owner {
            Owner::None => return Ok(lock(&self.data).clone()),
            Owner::Row(m, i) => { let m = m.get(); let v = m.core.get(py)?; v[i * m.cols()..(i + 1) * m.cols()].into() }
            Owner::Col(m, i) => { let m = m.get(); let v = m.core.get(py)?; v.iter().skip(*i).step_by(m.cols()).copied().collect() }
            Owner::Translation(m) => { let v = m.get().core.get(py)?; SmallVec::from_slice(&[v[3], v[7], v[11]]) }
            Owner::Object(o, k) => floats(&o.bind(py).call_method1("_mu_get", (k,))?)?,
            Owner::Elem(e, n) => e.get().read(py, n.as_deref())?,
        };
        lock(&self.data).clone_from(&fresh);
        Ok(fresh)
    }
    pub fn put(&self, py: Python<'_>, v: &[f32]) -> PyResult<()> {
        self.check_mutable()?;
        *lock(&self.data) = v.into();
        match &self.owner {
            Owner::None => Ok(()),
            Owner::Row(m, i) => { let m = m.get(); let mut d = m.core.get(py)?; let n = m.cols(); d[i * n..(i + 1) * n].copy_from_slice(v); m.core.put(py, &d) }
            Owner::Col(m, i) => { let m = m.get(); let mut d = m.core.get(py)?; let n = m.cols(); for (r, x) in v.iter().enumerate() { d[r * n + i] = *x; } m.core.put(py, &d) }
            Owner::Translation(m) => { let m = m.get(); let mut d = m.core.get(py)?; for (r, x) in v.iter().enumerate() { d[r * 4 + 3] = *x; } m.core.put(py, &d) }
            Owner::Object(o, k) => o.bind(py).call_method1("_mu_set", (k, PyTuple::new(py, v)?)).map(|_| ()),
            Owner::Elem(e, n) => e.get().write(py, n.as_deref(), v),
        }
    }
    pub fn check_mutable(&self) -> PyResult<()> { if self.frozen() { Err(PyTypeError::new_err("value is frozen (immutable); use .copy() to get one that can change")) } else { Ok(()) } }
    pub fn frozen(&self) -> bool { self.frozen.load(Ordering::Relaxed) }
    pub fn freeze(&self) -> PyResult<()> {
        if !matches!(self.owner, Owner::None) { return Err(PyTypeError::new_err("cannot freeze wrapped/owned data")); }
        self.frozen.store(true, Ordering::Relaxed); Ok(())
    }
    pub fn owner_object(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        match &self.owner { Owner::None => None, Owner::Row(m, _) | Owner::Col(m, _) | Owner::Translation(m) => Some(m.clone_ref(py).into_any()), Owner::Object(o, _) => Some(o.clone_ref(py)), Owner::Elem(e, _) => Some(e.clone_ref(py).into_any()) }
    }
    /// Gives a snapshot of the numbers through the buffer protocol, so numpy reads it at once as float32.
    ///
    /// # Safety
    /// `view` must be the pointer Python handed to `__getbuffer__`.
    pub unsafe fn fill_buffer(&self, py: Python<'_>, slf: *mut ffi::PyObject, view: *mut ffi::Py_buffer, flags: std::ffi::c_int, shape: &[usize]) -> PyResult<()> {
        if view.is_null() { return Err(PyBufferError::new_err("no view")); }
        if flags & ffi::PyBUF_WRITABLE != 0 { return Err(PyBufferError::new_err("mathutils values are read-only through the buffer protocol")); }
        let data = self.get(py)?.to_vec();
        let mut strides = vec![4isize; shape.len()];
        for i in (0..shape.len().saturating_sub(1)).rev() { strides[i] = strides[i + 1] * shape[i + 1] as isize; }
        let mut s = Box::new(Snapshot { data, shape: shape.iter().map(|x| *x as isize).collect(), strides });
        // SAFETY: the snapshot outlives the view: it is freed by release_buffer through `internal`.
        unsafe {
            ffi::Py_INCREF(slf);
            (*view).obj = slf; (*view).buf = s.data.as_mut_ptr().cast(); (*view).len = (s.data.len() * 4) as isize; (*view).readonly = 1; (*view).itemsize = 4;
            (*view).format = if flags & ffi::PyBUF_FORMAT != 0 { c"f".as_ptr().cast_mut() } else { std::ptr::null_mut() };
            (*view).ndim = shape.len() as i32;
            (*view).shape = if flags & ffi::PyBUF_ND != 0 { s.shape.as_mut_ptr() } else { std::ptr::null_mut() };
            (*view).strides = if flags & ffi::PyBUF_STRIDES == ffi::PyBUF_STRIDES { s.strides.as_mut_ptr() } else { std::ptr::null_mut() };
            (*view).suboffsets = std::ptr::null_mut(); (*view).internal = Box::into_raw(s).cast();
        }
        Ok(())
    }
    /// # Safety
    /// `view` must come from `fill_buffer`.
    pub unsafe fn release_buffer(view: *mut ffi::Py_buffer) {
        // SAFETY: `internal` is the box made by fill_buffer, freed once.
        unsafe { if !(*view).internal.is_null() { drop(Box::from_raw((*view).internal.cast::<Snapshot>())); (*view).internal = std::ptr::null_mut(); } }
    }
}

/// The numbers of any mathutils value, tuple, list, array or other iterable.
pub fn floats(o: &Bound<'_, PyAny>) -> PyResult<Nums> {
    let py = o.py();
    if let Ok(v) = o.cast::<Vector>() { return v.get().core.get(py); }
    if let Ok(v) = o.cast::<PyTuple>() { return v.iter().enumerate().map(|(i, x)| number(&x, i)).collect(); }
    if let Ok(v) = o.cast::<PyList>() { return v.iter().enumerate().map(|(i, x)| number(&x, i)).collect(); }
    if let Ok(v) = o.cast::<Euler>() { return v.get().core.get(py); }
    if let Ok(v) = o.cast::<Quaternion>() { return v.get().core.get(py); }
    if let Ok(v) = o.cast::<Color>() { return v.get().core.get(py); }
    if o.is_instance_of::<PyString>() { return Err(PyTypeError::new_err("sequence index 0 expected a number, found 'str' type")); }
    o.try_iter().map_err(|_| PyTypeError::new_err(format!("expected a sequence of numbers, not {}", type_name(o))))?.enumerate().map(|(i, x)| number(&x?, i)).collect()
}
fn number(x: &Bound<'_, PyAny>, i: usize) -> PyResult<f32> { x.extract::<f64>().map(|v| v as f32).map_err(|_| PyTypeError::new_err(format!("sequence index {i} expected a number, found '{}' type", type_name(x)))) }
pub fn type_name(o: &Bound<'_, PyAny>) -> String { o.get_type().name().map(|s| s.to_string()).unwrap_or_else(|_| "?".into()) }
/// Exactly `n` numbers.
pub fn floats_n(o: &Bound<'_, PyAny>, n: usize, what: &str) -> PyResult<Nums> {
    let v = floats(o).map_err(|e| PyTypeError::new_err(format!("{what}: {}", e.value(o.py()))))?;
    if v.len() != n { return Err(PyValueError::new_err(format!("{what}: sequence size is {}, expected {n}", v.len()))); }
    Ok(v)
}
pub fn vec3(o: &Bound<'_, PyAny>, what: &str) -> PyResult<[f64; 3]> {
    let v = floats(o).map_err(|e| PyTypeError::new_err(format!("{what}: {}", e.value(o.py()))))?;
    if v.len() < 3 { return Err(PyValueError::new_err(format!("{what}: sequence size is {}, expected 3", v.len()))); }
    Ok([v[0] as f64, v[1] as f64, v[2] as f64])
}
pub fn nums(v: &[f64]) -> Nums { v.iter().map(|x| *x as f32).collect() }
pub fn new_vector(py: Python<'_>, v: &[f64]) -> PyResult<Py<Vector>> { Py::new(py, Vector { core: Core::new(nums(v)) }) }
/// Python index (negative from the end) to a position.
pub fn index(i: isize, n: usize, what: &str) -> PyResult<usize> { let k = if i < 0 { i + n as isize } else { i }; if k < 0 || k >= n as isize { Err(PyIndexError::new_err(format!("{what}[index]: out of range"))) } else { Ok(k as usize) } }
pub fn finite_repr(v: f32) -> String { let v = v as f64; if v.is_finite() { let s = format!("{v:?}"); if let Some((m, e)) = s.split_once('e') { let (sign, digits) = if let Some(d) = e.strip_prefix('-') { ("-", d) } else { ("+", e) }; format!("{}e{sign}{digits:0>2}", m.strip_suffix(".0").unwrap_or(m)) } else { s } } else if v.is_nan() { "nan".into() } else if v > 0.0 { "inf".into() } else { "-inf".into() } }
pub fn tuple_repr(v: &[f32]) -> String { format!("({})", v.iter().map(|x| finite_repr(*x)).collect::<Vec<_>>().join(", ")) }

/// Equal within one unit in the last place, as Blender compares.
pub fn same(a: &[f32], b: &[f32]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y || (x.is_sign_negative() == y.is_sign_negative() && (x.to_bits() as i64 - y.to_bits() as i64).abs() <= 1)) }

/// Methods every value type shares: sequence protocol, copies, freezing. No buffer protocol: numpy then reads lists of vectors as float64,
/// as it does with the numpy inside Blender (current numpy would pick float32 and scripts would lose precision).
macro_rules! value_type {
    ($t:ident, $name:literal, $make:expr, { $($extra:tt)* }) => {
        #[pymethods]
        impl $t {
            fn __len__(&self, py: Python<'_>) -> PyResult<usize> { Ok(self.core.get(py)?.len()) }
            fn __getitem__<'p>(&self, py: Python<'p>, i: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> {
                let v = self.core.get(py)?;
                if let Ok(s) = i.cast::<PySlice>() { let r = s.indices(v.len() as isize)?; return Ok(PyTuple::new(py, (0..r.slicelength).map(|k| v[(r.start + k as isize * r.step) as usize] as f64))?.into_any()); }
                Ok(PyFloat::new(py, v[$crate::mu::index(i.extract()?, v.len(), $name)?] as f64).into_any())
            }
            fn __setitem__(&self, py: Python<'_>, i: &Bound<'_, PyAny>, x: &Bound<'_, PyAny>) -> PyResult<()> {
                let mut v = self.core.get(py)?;
                if let Ok(s) = i.cast::<PySlice>() {
                    let r = s.indices(v.len() as isize)?; let x = $crate::mu::floats(x)?;
                    if x.len() != r.slicelength { return Err(PyValueError::new_err(format!(concat!($name, "[begin:end] = []: size mismatch in slice assignment, {} values for {}"), x.len(), r.slicelength))); }
                    for (k, x) in x.iter().enumerate() { v[(r.start + k as isize * r.step) as usize] = *x; }
                } else { let k = $crate::mu::index(i.extract()?, v.len(), $name)?; v[k] = x.extract::<f64>().map_err(|_| PyTypeError::new_err(concat!($name, "[index] = x: assigned value not a number")))? as f32; }
                self.core.put(py, &v)
            }
            fn __iter__<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, PyAny>> { Ok(PyTuple::new(py, self.core.get(py)?.iter().map(|x| *x as f64))?.try_iter()?.into_any()) }
            fn copy(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.make(py, self.core.get(py)?) }
            fn __copy__(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.copy(py) }
            fn __deepcopy__(&self, py: Python<'_>, _memo: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.copy(py) }
            fn freeze<'p>(slf: Bound<'p, Self>) -> PyResult<Bound<'p, Self>> { slf.get().core.freeze()?; Ok(slf) }
            #[getter] fn is_frozen(&self) -> bool { self.core.frozen() }
            /// False even for owned values, as Blender reports for everything backed by a callback.
            #[getter] fn is_wrapped(&self) -> bool { false }
            #[getter] fn is_valid(&self, py: Python<'_>) -> bool { self.core.get(py).is_ok() }
            #[getter] fn owner(&self, py: Python<'_>) -> Option<Py<PyAny>> { self.core.owner_object(py) }
            fn __hash__(&self, py: Python<'_>) -> PyResult<isize> { if !self.core.frozen() { return Err(PyTypeError::new_err(concat!($name, " is not frozen (mutable), call freeze first"))); } PyTuple::new(py, self.core.get(py)?.iter().map(|x| *x as f64))?.hash() }
            $($extra)*
        }
        impl $t { pub fn make(&self, py: Python<'_>, v: $crate::mu::Nums) -> PyResult<Py<Self>> { let f: fn(&Self, $crate::mu::Core) -> Self = $make; Py::new(py, f(self, $crate::mu::Core::new(v))) } }
    };
}
pub(crate) use value_type;

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { m.add_class::<Vector>()?; m.add_class::<Matrix>()?; m.add_class::<MatrixAccess>()?; m.add_class::<Quaternion>()?; m.add_class::<Euler>()?; m.add_class::<Color>() }
