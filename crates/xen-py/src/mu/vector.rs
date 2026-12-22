use super::{math::*, *};
use pyo3::{IntoPyObjectExt, basic::CompareOp};

#[pyclass(frozen, sequence, subclass, module = "mathutils")]
pub struct Vector { pub core: Core }

fn pad(v: &[f32], n: usize, last: f32) -> Nums { (0..n).map(|i| v.get(i).copied().unwrap_or(if i == 3 { last } else { 0.0 })).collect() }
fn d3(v: &[f32]) -> V3 { [0, 1, 2].map(|i| v.get(i).copied().unwrap_or(0.0) as f64) }
fn dotn(a: &[f32], b: &[f32]) -> f64 { a.iter().zip(b).map(|(x, y)| (x * y) as f64).sum() }
fn unit_n(v: &[f32]) -> Nums { let l = dotn(v, v).sqrt(); if l > 0.0 { v.iter().map(|x| (*x as f64 / l) as f32).collect() } else { smallvec::smallvec![0.0; v.len()] } }
fn component(c: char) -> Option<usize> { "xyzw".find(c) }
fn swizzle(n: &str) -> Option<Vec<usize>> { if (1..=4).contains(&n.len()) { n.chars().map(component).collect() } else { None } }
fn vector_op(op: &str, a: &Bound<'_, PyAny>, b: &Bound<'_, PyAny>) -> PyErr { PyTypeError::new_err(format!("Vector {op}: not supported between '{}' and '{}' types (wrap tuples: Vector((x, y, z)))", type_name(a), type_name(b))) }
pub fn axis_index(s: &str) -> Option<usize> { ["X", "Y", "Z", "-X", "-Y", "-Z"].iter().position(|x| *x == s) }

impl Vector {
    fn other(&self, py: Python<'_>, o: &Bound<'_, PyAny>, what: &str) -> PyResult<(Nums, Nums)> { let v = self.core.get(py)?; let w = floats_n(o, v.len(), what)?; Ok((v, w)) }
    fn zip(&self, py: Python<'_>, slf: &Bound<'_, PyAny>, o: &Bound<'_, PyAny>, op: &str, f: fn(f32, f32) -> f32) -> PyResult<Nums> {
        let Ok(w) = o.cast::<Vector>() else { return Err(PyAttributeError::new_err(format!("Vector {op}: ({} + {}) invalid type for this operation; wrap it: Vector((x, y, z))", type_name(slf), type_name(o)))) };
        let (v, w) = (self.core.get(py)?, w.get().core.get(py)?);
        if v.len() != w.len() { return Err(PyValueError::new_err(format!("Vector {op}: vectors must have the same dimensions for this operation"))); }
        Ok(v.iter().zip(&w).map(|(a, b)| f(*a, *b)).collect())
    }
    /// Vector or scalar on the right.
    fn product(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Option<Nums>> {
        let v = self.core.get(py)?;
        if let Ok(w) = o.cast::<Vector>() { let w = w.get().core.get(py)?; if v.len() != w.len() { return Err(PyValueError::new_err("Vector multiplication: vectors must have the same dimensions for this operation")); } return Ok(Some(v.iter().zip(&w).map(|(a, b)| a * b).collect())); }
        Ok(o.extract::<f64>().ok().map(|k| v.iter().map(|x| x * k as f32).collect()))
    }
}

value_type!(Vector, "Vector", |_, core| Vector { core }, {
    #[new]
    #[pyo3(signature = (seq=None, /))]
    fn new(seq: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        let v = match seq { None => smallvec::smallvec![0.0; 3], Some(s) => floats(s).map_err(|e| PyTypeError::new_err(format!("mathutils.Vector(): {}", e.value(s.py()))))? };
        if v.len() < 2 { return Err(PyValueError::new_err(format!("mathutils.Vector(): sequence size is {}, expected >= 2", v.len()))); }
        Ok(Self { core: Core::new(v) })
    }
    #[staticmethod] #[pyo3(name = "Fill", signature = (size, fill=0.0, /))]
    fn fill(size: usize, fill: f64) -> PyResult<Self> { if size < 2 { return Err(PyRuntimeError::new_err("Vector(): invalid size")); } Ok(Self { core: Core::new(Nums::from_elem(fill as f32, size)) }) }
    #[staticmethod] #[pyo3(name = "Range", signature = (start, stop=None, step=1, /))]
    fn range(start: i64, stop: Option<i64>, step: i64) -> PyResult<Self> {
        let (a, b) = match stop { Some(b) => (start, b), None => (0, start) };
        if step < 1 || a >= b { return Err(PyRuntimeError::new_err("Start value is larger than the stop value")); }
        let v: Nums = (a..b).step_by(step as usize).map(|x| x as f32).collect(); if v.len() < 2 { return Err(PyRuntimeError::new_err("Vector(): invalid size")); }
        Ok(Self { core: Core::new(v) })
    }
    #[staticmethod] #[pyo3(name = "Linspace")]
    fn linspace(start: f64, stop: f64, size: usize) -> PyResult<Self> { if size < 2 { return Err(PyRuntimeError::new_err("Vector.Linspace(): invalid size")); } let s = (stop - start) / (size - 1) as f64; Ok(Self { core: Core::new((0..size).map(|i| (start + s * i as f64) as f32).collect::<Nums>()) }) }
    #[staticmethod] #[pyo3(name = "Repeat")]
    fn repeat(vector: &Bound<'_, PyAny>, size: usize) -> PyResult<Self> { let v = floats(vector)?; if size < 2 || v.is_empty() { return Err(PyRuntimeError::new_err("Vector.Repeat(): invalid size")); } Ok(Self { core: Core::new((0..size).map(|i| v[i % v.len()]).collect::<Nums>()) }) }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> { Ok(format!("Vector({})", tuple_repr(&self.core.get(py)?))) }
    fn __str__(&self, py: Python<'_>) -> PyResult<String> { Ok(format!("<Vector ({})>", self.core.get(py)?.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join(", "))) }
    fn __reduce__<'p>(slf: &Bound<'p, Self>) -> PyResult<(Bound<'p, PyAny>, (Bound<'p, PyTuple>,))> { let py = slf.py(); Ok((py.get_type::<Vector>().into_any(), (PyTuple::new(py, slf.get().core.get(py)?.iter().map(|x| *x as f64))?,))) }
    fn __richcmp__(&self, py: Python<'_>, o: &Bound<'_, PyAny>, op: CompareOp) -> PyResult<Py<PyAny>> {
        let Ok(w) = o.cast::<Vector>() else { return match op { CompareOp::Eq => false.into_py_any(py), CompareOp::Ne => true.into_py_any(py), _ => Ok(py.NotImplemented()) } };
        let (a, b) = (self.core.get(py)?, w.get().core.get(py)?);
        let (la, lb) = (dotn(&a, &a), dotn(&b, &b)); let close = (la - lb).abs() <= 1e-12 * la.max(lb);
        match op { CompareOp::Eq => same(&a, &b), CompareOp::Ne => !same(&a, &b), CompareOp::Lt => la < lb && !close, CompareOp::Le => la < lb || close, CompareOp::Gt => la > lb && !close, CompareOp::Ge => la > lb || close }.into_py_any(py)
    }
    fn __getattr__(&self, py: Python<'_>, name: &str) -> PyResult<Py<PyAny>> {
        let Some(ix) = swizzle(name) else { return Err(PyAttributeError::new_err(format!("'Vector' object has no attribute '{name}'"))) };
        let v = self.core.get(py)?;
        if let Some(i) = ix.iter().find(|i| **i >= v.len()) { return Err(PyAttributeError::new_err(format!("Vector.{}: unavailable on {}d vector", &"xyzw"[*i..i + 1], v.len()))); }
        if ix.len() == 1 { return (v[ix[0]] as f64).into_py_any(py); }
        self.make(py, ix.iter().map(|i| v[*i]).collect())?.into_py_any(py)
    }
    fn __setattr__(&self, py: Python<'_>, name: &str, x: &Bound<'_, PyAny>) -> PyResult<()> {
        let mut v = self.core.get(py)?;
        if let Some(ix) = swizzle(name) {
            if ix.iter().any(|i| *i >= v.len()) { return Err(PyAttributeError::new_err(format!("Vector.{name}: unavailable on {}d vector", v.len()))); }
            let w = if let Ok(k) = x.extract::<f64>() { Nums::from_elem(k as f32, ix.len()) } else { floats_n(x, ix.len(), "Vector swizzle assignment")? };
            for (i, k) in ix.iter().zip(w) { v[*i] = k; }
        } else if name == "length" || name == "magnitude" {
            let k: f64 = x.extract()?; if k < 0.0 { return Err(PyValueError::new_err("cannot set a vectors length to a negative value")); }
            let l = dotn(&v, &v).sqrt(); if l > 0.0 { v.iter_mut().for_each(|a| *a = (*a as f64 * k / l) as f32); }
        } else { return Err(PyAttributeError::new_err(format!("'Vector' object has no attribute '{name}' that can be set"))); }
        self.core.put(py, &v)
    }
    #[getter] fn length(&self, py: Python<'_>) -> PyResult<f64> { let v = self.core.get(py)?; Ok(dotn(&v, &v).sqrt()) }
    #[getter] fn magnitude(&self, py: Python<'_>) -> PyResult<f64> { self.length(py) }
    #[getter] fn length_squared(&self, py: Python<'_>) -> PyResult<f64> { let v = self.core.get(py)?; Ok(dotn(&v, &v)) }

    fn zero(&self, py: Python<'_>) -> PyResult<()> { let n = self.core.get(py)?.len(); self.core.put(py, &vec![0.0; n]) }
    fn negate(&self, py: Python<'_>) -> PyResult<()> { let v: Nums = self.core.get(py)?.iter().map(|x| -x).collect(); self.core.put(py, &v) }
    fn normalize(&self, py: Python<'_>) -> PyResult<()> { let v = unit_n(&self.core.get(py)?); self.core.put(py, &v) }
    fn normalized(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.make(py, unit_n(&self.core.get(py)?)) }
    fn resized(&self, py: Python<'_>, size: usize) -> PyResult<Py<Self>> { if size < 2 { return Err(PyRuntimeError::new_err("Vector.resized(size): expected size > 1")); } let v = self.core.get(py)?; self.make(py, (0..size).map(|i| v.get(i).copied().unwrap_or(0.0)).collect()) }
    fn resize(&self, py: Python<'_>, size: usize) -> PyResult<()> { self.can_resize()?; if size < 2 { return Err(PyRuntimeError::new_err("Vector.resize(size): expected size > 1")); } let v = self.core.get(py)?; self.core.put(py, &(0..size).map(|i| v.get(i).copied().unwrap_or(0.0)).collect::<Nums>()) }
    fn resize_2d(&self, py: Python<'_>) -> PyResult<()> { self.can_resize()?; let v = pad(&self.core.get(py)?, 2, 1.0); self.core.put(py, &v) }
    fn resize_3d(&self, py: Python<'_>) -> PyResult<()> { self.can_resize()?; let v = pad(&self.core.get(py)?, 3, 1.0); self.core.put(py, &v) }
    fn resize_4d(&self, py: Python<'_>) -> PyResult<()> { self.can_resize()?; let v = pad(&self.core.get(py)?, 4, 1.0); self.core.put(py, &v) }
    fn to_2d(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.make(py, pad(&self.core.get(py)?, 2, 1.0)) }
    fn to_3d(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.make(py, pad(&self.core.get(py)?, 3, 1.0)) }
    fn to_4d(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.make(py, pad(&self.core.get(py)?, 4, 1.0)) }
    #[pyo3(signature = (precision=None))]
    fn to_tuple<'p>(&self, py: Python<'p>, precision: Option<usize>) -> PyResult<Bound<'p, PyTuple>> {
        let v = self.core.get(py)?; if precision.is_some_and(|p| p > 21) { return Err(PyValueError::new_err("Vector.to_tuple(ndigits): ndigits must be between 0 and 21")); }
        PyTuple::new(py, v.iter().map(|x| match precision { Some(p) => format!("{:.p$}", *x as f64).parse::<f64>().unwrap_or(*x as f64), None => *x as f64 }))
    }
    #[pyo3(signature = (track="Z", up="Y"))]
    fn to_track_quat(&self, py: Python<'_>, track: &str, up: &str) -> PyResult<Py<Quaternion>> {
        let v = self.core.get(py)?; if v.len() < 3 { return Err(PyTypeError::new_err("Vector.to_track_quat(track, up): only for 3D vectors")); }
        let t = axis_index(track).ok_or_else(|| PyValueError::new_err("only X, -X, Y, -Y, Z or -Z for track axis"))?;
        let u = axis_index(up).filter(|u| *u < 3).ok_or_else(|| PyValueError::new_err("only X, Y or Z for up axis"))?;
        if t == u { return Err(PyValueError::new_err("Can't have the same axis for track and up")); }
        Quaternion::create(py, track_quat(d3(&v), t, u))
    }
    fn orthogonal(&self, py: Python<'_>) -> PyResult<Py<Self>> {
        let v = self.core.get(py)?; match v.len() { 2 => self.make(py, nums(&[-v[1] as f64, v[0] as f64])), 3 => self.make(py, nums(&orthogonal(d3(&v)))), _ => Err(PyTypeError::new_err("Vector.orthogonal(): Vector must be 3D or 2D")) }
    }
    fn reflect(&self, py: Python<'_>, mirror: &Bound<'_, PyAny>) -> PyResult<Py<Self>> {
        let v = self.core.get(py)?; if v.len() > 4 { return Err(PyValueError::new_err("Vector must be 2D or 3D")); }
        let m = unit(d3(&floats(mirror)?)).unwrap_or([0.0; 3]); let a = d3(&v); let r = sub(a, scale(m, 2.0 * dot(a, m))); self.make(py, nums(&r[..v.len().min(3)]))
    }
    fn cross(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let v = self.core.get(py)?; if v.len() > 3 { return Err(PyValueError::new_err("Vector must be 2D or 3D")); }
        let w = floats_n(other, v.len(), "Vector.cross(other), invalid 'other' arg")?;
        if v.len() == 2 { return (v[0] as f64 * w[1] as f64 - v[1] as f64 * w[0] as f64).into_py_any(py); }
        self.make(py, nums(&cross(d3(&v), d3(&w))))?.into_py_any(py)
    }
    fn dot(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<f64> { let (v, w) = self.other(py, other, "Vector.dot(other), invalid 'other' arg")?; Ok(dotn(&v, &w)) }
    #[pyo3(signature = (other, fallback=None, /))]
    fn angle(&self, py: Python<'_>, other: &Bound<'_, PyAny>, fallback: Option<Py<PyAny>>, ) -> PyResult<Py<PyAny>> {
        let (v, w) = self.other(py, other, "Vector.angle(other), invalid 'other' arg")?;
        let (a, b) = (dotn(&v, &v), dotn(&w, &w));
        if a < 1e-60 || b < 1e-60 { return fallback.ok_or_else(|| PyValueError::new_err("Vector.angle(other): zero length vectors have no valid angle; pass a fallback: angle(other, 0.0)")); }
        // Half-angle form: exact near 0 and pi, where acos loses half the digits.
        let (a, b) = (a.sqrt(), b.sqrt()); let (mut p, mut q) = (0.0, 0.0);
        for (x, y) in v.iter().zip(&w) { let (x, y) = (*x as f64 / a, *y as f64 / b); p += (x - y) * (x - y); q += (x + y) * (x + y); }
        (2.0 * p.sqrt().atan2(q.sqrt())).into_py_any(py)
    }
    #[pyo3(signature = (other, fallback=None, /))]
    fn angle_signed(&self, py: Python<'_>, other: &Bound<'_, PyAny>, fallback: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
        let v = self.core.get(py)?; let w = floats_n(other, 2, "Vector.angle_signed(other), invalid 'other' arg")?;
        if v.len() != 2 { return Err(PyValueError::new_err("Vector.angle_signed(other): expected a 2D vector")); }
        if dotn(&v, &v) == 0.0 || dotn(&w, &w) == 0.0 { return fallback.ok_or_else(|| PyValueError::new_err("Vector.angle_signed(other): zero length vectors have no valid angle")); }
        let (a, b, c, d) = (v[0] as f64, v[1] as f64, w[0] as f64, w[1] as f64); (b * c - a * d).atan2(a * c + b * d).into_py_any(py)
    }
    fn rotation_difference(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<Quaternion>> {
        let v = self.core.get(py)?; if v.len() < 3 { return Err(PyValueError::new_err("vec.difference(value): expects both vectors to be size 3 or 4")); }
        Quaternion::create(py, q_between(d3(&v), vec3(other, "Vector.difference(other), invalid 'other' arg")?))
    }
    fn project(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let (v, w) = self.other(py, other, "Vector.project(other), invalid 'other' arg")?; let k = dotn(&w, &w); let k = if k > 0.0 { dotn(&v, &w) / k } else { 0.0 }; self.make(py, w.iter().map(|x| (*x as f64 * k) as f32).collect()) }
    fn lerp(&self, py: Python<'_>, other: &Bound<'_, PyAny>, factor: f64) -> PyResult<Py<Self>> { let (v, w) = self.other(py, other, "Vector.lerp(other), invalid 'other' arg")?; self.make(py, v.iter().zip(&w).map(|(a, b)| ((1.0 - factor) * *a as f64 + factor * *b as f64) as f32).collect()) }
    #[pyo3(signature = (other, factor, fallback=None))]
    fn slerp(&self, py: Python<'_>, other: &Bound<'_, PyAny>, factor: f64, fallback: Option<Py<PyAny>>) -> PyResult<Py<PyAny>> {
        let (v, w) = self.other(py, other, "Vector.slerp(other), invalid 'other' arg")?; if v.len() > 3 { return Err(PyValueError::new_err("Vector must be 2D or 3D")); }
        let (a, b) = (unit_n(&v), unit_n(&w)); let c = dotn(&a, &b);
        if dotn(&v, &v) == 0.0 || dotn(&w, &w) == 0.0 { return fallback.ok_or_else(|| PyValueError::new_err("Vector.slerp(): zero length vectors unsupported")); }
        if c < -1.0 + 1e-7 { return fallback.ok_or_else(|| PyValueError::new_err("Vector.slerp(): opposite vectors unsupported")); }
        let q = if c.abs() < 0.9999 { let o = c.acos(); let s = o.sin(); (((1.0 - factor) * o).sin() / s, (factor * o).sin() / s) } else { (1.0 - factor, factor) };
        self.make(py, a.iter().zip(&b).map(|(x, y)| (q.0 * *x as f64 + q.1 * *y as f64) as f32).collect())?.into_py_any(py)
    }
    fn rotate(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<()> {
        let v = self.core.get(py)?;
        if v.len() == 2 { let a = other.extract::<f64>().map_err(|_| PyTypeError::new_err("Vector.rotate(value): a 2D vector takes an angle"))?; let (s, c) = a.sin_cos(); let (x, y) = (v[0] as f64, v[1] as f64); return self.core.put(py, &nums(&[c * x - s * y, s * x + c * y])); }
        let r = mul_v(rot::rotation_of(other, "Vector.rotate(value)")?, d3(&v)); let mut o = v.clone(); for i in 0..3 { o[i] = r[i] as f32; } self.core.put(py, &o)
    }

    fn __neg__(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.make(py, self.core.get(py)?.iter().map(|x| -x).collect()) }
    fn __add__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let s = slf.get(); s.make(slf.py(), s.zip(slf.py(), slf.as_any(), o, "addition", |a, b| a + b)?) }
    fn __radd__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let s = slf.get(); s.make(slf.py(), s.zip(slf.py(), slf.as_any(), o, "addition", |a, b| a + b)?) }
    fn __sub__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let s = slf.get(); s.make(slf.py(), s.zip(slf.py(), slf.as_any(), o, "subtraction", |a, b| a - b)?) }
    fn __rsub__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let s = slf.get(); s.make(slf.py(), s.zip(slf.py(), slf.as_any(), o, "subtraction", |a, b| b - a)?) }
    fn __iadd__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<()> { let s = slf.get(); let v = s.zip(slf.py(), slf.as_any(), o, "addition", |a, b| a + b)?; s.core.put(slf.py(), &v) }
    fn __isub__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<()> { let s = slf.get(); let v = s.zip(slf.py(), slf.as_any(), o, "subtraction", |a, b| a - b)?; s.core.put(slf.py(), &v) }
    fn __mul__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let s = slf.get(); let v = s.product(slf.py(), o)?.ok_or_else(|| vector_op("multiplication", slf.as_any(), o))?; s.make(slf.py(), v) }
    fn __rmul__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let s = slf.get(); let v = s.product(slf.py(), o)?.ok_or_else(|| vector_op("multiplication", o, slf.as_any()))?; s.make(slf.py(), v) }
    fn __imul__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<()> { let s = slf.get(); let v = s.product(slf.py(), o)?.ok_or_else(|| vector_op("multiplication", slf.as_any(), o))?; s.core.put(slf.py(), &v) }
    fn __truediv__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let v = slf.get().divided(o)?; slf.get().make(slf.py(), v) }
    fn __itruediv__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<()> { let v = slf.get().divided(o)?; slf.get().core.put(slf.py(), &v) }
    fn __matmul__(slf: &Bound<'_, Self>, o: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let py = slf.py(); let v = slf.get().core.get(py)?;
        if let Ok(w) = o.cast::<Vector>() { let w = w.get().core.get(py)?; if v.len() != w.len() { return Err(PyValueError::new_err("Vector multiplication: vectors must have the same dimensions for this operation")); } return dotn(&v, &w).into_py_any(py); }
        if let Ok(m) = o.cast::<Matrix>() {
            let m = m.get(); let d = m.core.get(py)?; let (r, c) = (m.rows(), m.cols());
            let w: Nums = if v.len() == 3 && r == 4 { pad(&v, 4, 1.0) } else { v.clone() };
            if w.len() != r { return Err(PyValueError::new_err("vector * matrix: len(matrix.row) and len(vector) must be the same, except for 4x4 matrix * 3D vector.")); }
            let n = if v.len() == 3 && r == 4 { 3 } else { c };
            return slf.get().make(py, (0..n).map(|j| (0..r).map(|i| w[i] as f64 * d[i * c + j] as f64).sum::<f64>() as f32).collect())?.into_py_any(py);
        }
        Err(vector_op("multiplication", slf.as_any(), o))
    }
});
impl Vector {
    fn can_resize(&self) -> PyResult<()> { if matches!(self.core.owner, Owner::None) { Ok(()) } else { Err(PyTypeError::new_err("Vector.resize(): cannot resize wrapped data - only Python vectors")) } }
    fn divided(&self, o: &Bound<'_, PyAny>) -> PyResult<Nums> {
        let k = o.extract::<f64>().map_err(|_| PyTypeError::new_err("Vector division: Vector must be divided by a float"))?;
        if k == 0.0 { return Err(PyZeroDivisionError::new_err("Vector division: divide by zero error")); }
        Ok(self.core.get(o.py())?.iter().map(|x| (*x as f64 / k) as f32).collect())
    }
}
