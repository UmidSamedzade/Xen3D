use super::{math::*, rot::{check_order, d3}, *};
use pyo3::{IntoPyObjectExt, basic::CompareOp};

/// 2 to 4 rows and columns, stored row by row.
#[pyclass(frozen, sequence, subclass, module = "mathutils")]
pub struct Matrix { pub core: Core, shape: (usize, usize) }

/// `matrix.row` and `matrix.col`.
#[pyclass(frozen, sequence, module = "mathutils")]
pub struct MatrixAccess { m: Py<Matrix>, by_row: bool }

type Dense = Vec<Vec<f64>>;
fn size_arg(n: usize, what: &str) -> PyResult<()> { if (2..=4).contains(&n) { Ok(()) } else { Err(PyValueError::new_err(format!("{what}: can only return a 2x2 3x3 or 4x4 matrix"))) } }
fn embed(m: M3, n: usize) -> Nums { (0..n * n).map(|k| { let (i, j) = (k / n, k % n); if i < 3 && j < 3 { m[i][j] as f32 } else { (i == j) as u8 as f32 } }).collect() }
/// Gauss-Jordan with partial pivoting; also the determinant.
fn invert(a: &Dense) -> (f64, Option<Dense>) {
    let n = a.len(); let mut a = a.clone(); let mut b: Dense = (0..n).map(|i| (0..n).map(|j| (i == j) as u8 as f64).collect()).collect(); let mut det = 1.0;
    for c in 0..n {
        let p = (c..n).max_by(|&x, &y| a[x][c].abs().total_cmp(&a[y][c].abs())).unwrap_or(c);
        if a[p][c] == 0.0 { return (0.0, None); }
        if p != c { a.swap(p, c); b.swap(p, c); det = -det; }
        let k = a[c][c]; det *= k;
        for j in 0..n { a[c][j] /= k; b[c][j] /= k; }
        for r in 0..n { if r != c { let k = a[r][c]; if k != 0.0 { for j in 0..n { a[r][j] -= k * a[c][j]; b[r][j] -= k * b[c][j]; } } } }
    }
    (det, Some(b))
}
fn determinant(a: &Dense) -> f64 { match a.len() { 2 => a[0][0] * a[1][1] - a[0][1] * a[1][0], 3 => dot([a[0][0], a[0][1], a[0][2]], cross([a[1][0], a[1][1], a[1][2]], [a[2][0], a[2][1], a[2][2]])), _ => (0..4).map(|j| { let m = minor(a, 0, j); (if j % 2 == 0 { 1.0 } else { -1.0 }) * a[0][j] * determinant(&m) }).sum() } }
fn minor(a: &Dense, r: usize, c: usize) -> Dense { a.iter().enumerate().filter(|x| x.0 != r).map(|(_, v)| v.iter().enumerate().filter(|x| x.0 != c).map(|x| *x.1).collect()).collect() }
fn adjugate(a: &Dense) -> Dense { let n = a.len(); let s = |i, j| if (i + j) % 2 == 0 { 1.0 } else { -1.0 }; (0..n).map(|i| (0..n).map(|j| s(i, j) * if n == 2 { a[1 - j][1 - i] } else { determinant(&minor(a, j, i)) }).collect()).collect() }
fn flat(d: &Dense) -> Nums { d.iter().flatten().map(|x| *x as f32).collect() }

impl Matrix {
    pub fn rows(&self) -> usize { self.shape.0 }
    pub fn cols(&self) -> usize { self.shape.1 }
    pub fn create(py: Python<'_>, v: Nums, shape: (usize, usize)) -> PyResult<Py<Self>> { Py::new(py, Self { core: Core::new(v), shape }) }
    pub fn wrap(py: Python<'_>, v: Nums, shape: (usize, usize), owner: Owner) -> PyResult<Py<Self>> { Py::new(py, Self { core: Core::owned(v, owner), shape }) }
    pub fn from3(py: Python<'_>, m: M3) -> PyResult<Py<Self>> { Self::create(py, embed(m, 3), (3, 3)) }
    /// The upper left 3x3; errors on smaller matrices.
    pub fn m3(&self, py: Python<'_>) -> PyResult<M3> {
        let (r, c) = self.shape; if r < 3 || c < 3 { return Err(PyValueError::new_err("Matrix: inappropriate matrix size - expected at least a 3x3 matrix")); }
        let v = self.core.get(py)?; Ok([0, 1, 2].map(|i| [0, 1, 2].map(|j| v[i * c + j] as f64)))
    }
    fn dense(&self, py: Python<'_>) -> PyResult<Dense> { Ok(self.core.get(py)?.chunks(self.shape.1).map(|r| r.iter().map(|x| *x as f64).collect()).collect()) }
    fn square(&self, what: &str) -> PyResult<usize> { if self.shape.0 == self.shape.1 { Ok(self.shape.0) } else { Err(PyValueError::new_err(format!("Matrix.{what}: inappropriate matrix size - expects square matrix"))) } }
    fn need4(&self, what: &str) -> PyResult<()> { if self.shape == (4, 4) { Ok(()) } else { Err(PyValueError::new_err(format!("Matrix.{what}: inappropriate matrix size - expects 4x4 matrix"))) } }
    fn like(&self, py: Python<'_>, v: Nums) -> PyResult<Py<Self>> { Self::create(py, v, self.shape) }
    fn inverse(&self, py: Python<'_>) -> PyResult<Option<Nums>> { self.square("invert(ed)")?; let d = self.dense(py)?; Ok(if determinant(&d) == 0.0 { None } else { invert(&d).1.map(|x| flat(&x)) }) }
    fn singular() -> PyErr { PyValueError::new_err("Matrix.invert(ed): matrix does not have an inverse; use inverted_safe() for degenerate matrices") }
    /// Blender's answer for singular matrices: a tiny amount is added to the diagonal until it can be inverted.
    fn inverse_safe(&self, py: Python<'_>) -> PyResult<Nums> {
        if let Some(v) = self.inverse(py)? { return Ok(v); }
        let mut d = self.dense(py)?; for (i, r) in d.iter_mut().enumerate() { r[i] += 1e-8f32 as f64; }
        Ok(invert(&d).1.map(|x| flat(&x)).unwrap_or_else(|| { let n = d.len(); (0..n * n).map(|k| (k / n == k % n) as u8 as f32).collect() }))
    }
    fn combine(&self, py: Python<'_>, o: &Bound<'_, PyAny>, op: &str, f: fn(f32, f32) -> f32) -> PyResult<Nums> {
        let Ok(b) = o.cast::<Matrix>() else { return Err(PyTypeError::new_err(format!("Matrix {op}: (Matrix + {}) invalid type for this operation", type_name(o)))) }; let b = b.get();
        if b.shape != self.shape { return Err(PyValueError::new_err(format!("Matrix {op}: matrices must have the same dimensions for this operation"))); }
        Ok(self.core.get(py)?.iter().zip(b.core.get(py)?).map(|(a, b)| f(*a, b)).collect())
    }
    fn times(&self, py: Python<'_>, b: &Matrix) -> PyResult<Nums> {
        let ((r, k), (k2, c)) = (self.shape, b.shape); if k != k2 { return Err(PyValueError::new_err("matrix1 * matrix2: matrix1 number of columns and the matrix2 number of rows must be the same")); }
        let (x, y) = (self.core.get(py)?, b.core.get(py)?);
        Ok((0..r * c).map(|n| { let (i, j) = (n / c, n % c); (0..k).map(|m| x[i * k + m] as f64 * y[m * c + j] as f64).sum::<f64>() as f32 }).collect())
    }
    fn trs(&self, py: Python<'_>) -> PyResult<(Q, V3)> {
        let m = self.m3(py)?; let s = if det(m) < 0.0 { -1.0 } else { 1.0 }; let t = transpose(m);
        Ok((mat_q(m), [0, 1, 2].map(|i| len(t[i]) * s)))
    }
}
/// `plane` as a named axis pair or a normal.
enum Plane { Named(String), Normal(V3) }
fn plane(o: &Bound<'_, PyAny>) -> PyResult<Plane> { if let Ok(s) = o.extract::<String>() { Ok(Plane::Named(s)) } else { Ok(Plane::Normal(vec3(o, "Matrix(): axis").or_else(|_| floats(o).map(|v| [v[0] as f64, v[1] as f64, 0.0]))?)) } }

#[pymethods]
impl Matrix {
    #[new]
    #[pyo3(signature = (rows=None, /))]
    fn new(rows: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        let Some(o) = rows else { return Ok(Self { core: Core::new(embed(I3, 4)), shape: (4, 4) }) };
        if let Ok(m) = o.cast::<Matrix>() { let m = m.get(); return Ok(Self { core: Core::new(m.core.get(o.py())?), shape: m.shape }); }
        let bad = || PyTypeError::new_err("mathutils.Matrix(): expects no args or a single arg containing 2-4 numeric sequences");
        let mut v: Nums = Default::default(); let (mut r, mut c) = (0, 0);
        for row in o.try_iter().map_err(|_| bad())? { let row = floats(&row?).map_err(|_| bad())?; if r > 0 && row.len() != c { return Err(PyValueError::new_err("mathutils.Matrix(): all rows must have the same length")); } c = row.len(); r += 1; v.extend(row); }
        if !(2..=4).contains(&r) || !(2..=4).contains(&c) { return Err(PyValueError::new_err(format!("mathutils.Matrix(): expected 2 to 4 rows and columns, got {r} x {c}"))); }
        Ok(Self { core: Core::new(v), shape: (r, c) })
    }
    #[staticmethod] #[pyo3(name = "Identity")] fn identity_new(py: Python<'_>, size: usize) -> PyResult<Py<Self>> { size_arg(size, "Matrix.Identity()")?; Self::create(py, embed(I3, size), (size, size)) }
    #[staticmethod] #[pyo3(name = "Translation")] fn translation_new(py: Python<'_>, vector: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let v = vec3(vector, "mathutils.Matrix.Translation(vector), invalid vector arg")?; let mut m = embed(I3, 4); for i in 0..3 { m[i * 4 + 3] = v[i] as f32; } Self::create(py, m, (4, 4)) }
    #[staticmethod] #[pyo3(name = "Diagonal")] fn diagonal(py: Python<'_>, vector: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { let v = floats(vector)?; let n = v.len(); size_arg(n, "Matrix.Diagonal()")?; Self::create(py, (0..n * n).map(|k| if k / n == k % n { v[k / n] } else { 0.0 }).collect(), (n, n)) }
    #[staticmethod] #[pyo3(name = "Rotation", signature = (angle, size, axis=None, /))]
    fn rotation(py: Python<'_>, angle: f64, size: usize, axis: Option<&Bound<'_, PyAny>>) -> PyResult<Py<Self>> {
        size_arg(size, "Matrix.Rotation()")?; let angle = angle as f32 as f64;
        if size == 2 { if axis.is_some() { return Err(PyValueError::new_err("Matrix.Rotation(): cannot create a 2x2 rotation matrix around arbitrary axis")); } return Self::create(py, embed(axis_mat(2, angle), 2), (2, 2)); }
        let Some(a) = axis else { return Err(PyValueError::new_err("Matrix.Rotation(): axis of rotation for 3d and 4d matrices is required")) };
        let m = match plane(a)? { Plane::Named(s) => axis_mat(axis_index_xyz(&s).ok_or_else(|| PyValueError::new_err(format!("Matrix.Rotation(): the axis must be 'X', 'Y', 'Z' or a vector, not '{s}'")))?, angle), Plane::Normal(v) => q_mat(q_axis_angle(v, angle)) };
        Self::create(py, embed(m, size), (size, size))
    }
    #[staticmethod] #[pyo3(name = "Scale", signature = (factor, size, axis=None, /))]
    fn scale_new(py: Python<'_>, factor: f64, size: usize, axis: Option<&Bound<'_, PyAny>>) -> PyResult<Py<Self>> {
        size_arg(size, "Matrix.Scale()")?;
        let m = match axis { None => [0, 1, 2].map(|i| [0, 1, 2].map(|j| if i == j { factor } else { 0.0 })), Some(a) => { let v = floats(a)?; let v = unit([v[0] as f64, v[1] as f64, if size > 2 { v.get(2).copied().unwrap_or(0.0) as f64 } else { 0.0 }]).ok_or_else(|| PyValueError::new_err("Matrix.Scale(): the axis has no length"))?; [0, 1, 2].map(|i| [0, 1, 2].map(|j| (i == j) as u8 as f64 + (factor - 1.0) * v[i] * v[j])) } };
        Self::create(py, embed(m, size), (size, size))
    }
    #[staticmethod] #[pyo3(name = "OrthoProjection")]
    fn ortho(py: Python<'_>, axis: &Bound<'_, PyAny>, size: usize) -> PyResult<Py<Self>> {
        size_arg(size, "Matrix.OrthoProjection()")?;
        let n = match plane(axis)? {
            Plane::Named(s) => match (s.as_str(), size) { ("X", 2) => [0.0, 1.0, 0.0], ("Y", 2) => [1.0, 0.0, 0.0], ("XY", 3 | 4) => [0.0, 0.0, 1.0], ("XZ", 3 | 4) => [0.0, 1.0, 0.0], ("YZ", 3 | 4) => [1.0, 0.0, 0.0], _ => return Err(PyValueError::new_err(format!("Matrix.OrthoProjection(): unknown plane, expected: {}, not '{s}'", if size == 2 { "X, Y" } else { "XY, XZ, YZ" }))) },
            Plane::Normal(v) => unit(v).ok_or_else(|| PyValueError::new_err("Matrix.OrthoProjection(): the axis has no length"))?,
        };
        Self::create(py, embed([0, 1, 2].map(|i| [0, 1, 2].map(|j| (i == j) as u8 as f64 - n[i] * n[j])), size), (size, size))
    }
    #[staticmethod] #[pyo3(name = "Shear")]
    fn shear(py: Python<'_>, plane: &str, size: usize, factor: &Bound<'_, PyAny>) -> PyResult<Py<Self>> {
        size_arg(size, "Matrix.Shear()")?; let mut m = I3; let bad = || PyValueError::new_err(format!("Matrix.Shear(): plane '{plane}' does not suit size {size}; use X or Y for 2, else XY, XZ or YZ"));
        if size == 2 { let k: f64 = factor.extract()?; match plane { "X" => m[0][1] = k, "Y" => m[1][0] = k, _ => return Err(bad()) } }
        else { let f = floats_n(factor, 2, "Matrix.Shear()")?; let (a, b) = (f[0] as f64, f[1] as f64); match plane { "XY" => { m[0][2] = a; m[1][2] = b; } "XZ" => { m[0][1] = a; m[2][1] = b; } "YZ" => { m[1][0] = a; m[2][0] = b; } _ => return Err(bad()) } }
        Self::create(py, embed(m, size), (size, size))
    }
    #[staticmethod] #[pyo3(name = "LocRotScale")]
    fn loc_rot_scale(py: Python<'_>, location: Option<&Bound<'_, PyAny>>, rotation: Option<&Bound<'_, PyAny>>, scale: Option<&Bound<'_, PyAny>>) -> PyResult<Py<Self>> {
        let what = "Matrix.LocRotScale()"; let l = location.map(|v| vec3(v, what)).transpose()?.unwrap_or([0.0; 3]); let s = scale.map(|v| vec3(v, what)).transpose()?.unwrap_or([1.0; 3]);
        let r = match rotation { None => I3, Some(o) => if let Ok(m) = o.cast::<Matrix>() { m.get().m3(py)? } else { rot::rotation_of(o, what)? } };
        let mut m = embed([0, 1, 2].map(|i| [0, 1, 2].map(|j| r[i][j] * s[j])), 4); for i in 0..3 { m[i * 4 + 3] = l[i] as f32; }
        Self::create(py, m, (4, 4))
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> { Ok(format!("Matrix(({}))", self.core.get(py)?.chunks(self.shape.1).map(tuple_repr).collect::<Vec<_>>().join(",\n        "))) }
    fn __str__(&self, py: Python<'_>) -> PyResult<String> {
        let (r, c) = self.shape; let s: Vec<String> = self.core.get(py)?.iter().map(|x| format!("{x:.4}")).collect();
        let w: Vec<usize> = (0..c).map(|j| (0..r).map(|i| s[i * c + j].len()).max().unwrap_or(0)).collect();
        Ok(format!("<Matrix {r}x{c} {}>", s.chunks(c).map(|x| format!("({})", x.iter().zip(&w).map(|(a, w)| format!("{a:>w$}")).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("\n            ")))
    }
    fn __reduce__<'p>(slf: &Bound<'p, Self>) -> PyResult<(Bound<'p, PyAny>, (Vec<Vec<f64>>,))> { Ok((slf.py().get_type::<Matrix>().into_any(), (slf.get().dense(slf.py())?,))) }
    fn __richcmp__(&self, py: Python<'_>, o: &Bound<'_, PyAny>, op: CompareOp) -> PyResult<Py<PyAny>> {
        let e = match o.cast::<Matrix>() { Ok(m) => m.get().shape == self.shape && same(&self.core.get(py)?, &m.get().core.get(py)?), Err(_) => false };
        match op { CompareOp::Eq => e.into_py_any(py), CompareOp::Ne => (!e).into_py_any(py), _ => Ok(py.NotImplemented()) }
    }
    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> { if !self.core.frozen() { return Err(PyTypeError::new_err("Matrix is not frozen (mutable), call freeze first")); } PyTuple::new(py, self.core.get(py)?.iter().map(|x| *x as f64))?.hash() }
    fn __len__(&self) -> usize { self.shape.0 }
    fn __getitem__<'p>(slf: &Bound<'p, Self>, i: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> {
        let n = slf.get().shape.0;
        if let Ok(s) = i.cast::<PySlice>() { let r = s.indices(n as isize)?; let v = (0..r.slicelength).map(|k| Self::row_vector(slf, (r.start + k as isize * r.step) as usize)).collect::<PyResult<Vec<_>>>()?; return Ok(PyTuple::new(slf.py(), v)?.into_any()); }
        Ok(Self::row_vector(slf, index(i.extract()?, n, "matrix")?)?.into_bound(slf.py()).into_any())
    }
    fn __setitem__(&self, py: Python<'_>, i: &Bound<'_, PyAny>, x: &Bound<'_, PyAny>) -> PyResult<()> {
        let (r, c) = self.shape; let mut v = self.core.get(py)?;
        if let Ok(s) = i.cast::<PySlice>() {
            let k = s.indices(r as isize)?; let rows: Vec<Bound<'_, PyAny>> = x.try_iter()?.collect::<PyResult<_>>()?;
            if rows.len() != k.slicelength { return Err(PyValueError::new_err(format!("matrix[begin:end] = []: size mismatch in slice assignment, {} rows for {}", rows.len(), k.slicelength))); }
            for (n, row) in rows.iter().enumerate() { let q = (k.start + n as isize * k.step) as usize; v[q * c..(q + 1) * c].copy_from_slice(&floats_n(row, c, "matrix[begin:end] = value")?); }
        } else { let k = index(i.extract()?, r, "matrix")?; v[k * c..(k + 1) * c].copy_from_slice(&floats_n(x, c, "matrix[i] = value assignment")?); }
        self.core.put(py, &v)
    }
    fn __iter__<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { let v = (0..slf.get().shape.0).map(|i| Self::row_vector(slf, i)).collect::<PyResult<Vec<_>>>()?; Ok(PyTuple::new(slf.py(), v)?.try_iter()?.into_any()) }
    unsafe fn __getbuffer__(slf: Bound<'_, Self>, view: *mut ffi::Py_buffer, flags: std::ffi::c_int) -> PyResult<()> { let s = slf.get().shape; unsafe { slf.get().core.fill_buffer(slf.py(), slf.as_ptr(), view, flags, &[s.0, s.1]) } }
    unsafe fn __releasebuffer__(&self, view: *mut ffi::Py_buffer) { unsafe { Core::release_buffer(view) } }

    #[getter] fn row(slf: Bound<'_, Self>) -> MatrixAccess { MatrixAccess { m: slf.unbind(), by_row: true } }
    #[getter] fn col(slf: Bound<'_, Self>) -> MatrixAccess { MatrixAccess { m: slf.unbind(), by_row: false } }
    #[setter] fn set_row(&self, py: Python<'_>, rows: &Bound<'_, PyAny>) -> PyResult<()> { let mut v = Nums::new(); for r in rows.try_iter()? { v.extend(floats_n(&r?, self.shape.1, "matrix.row")?); } if v.len() != self.shape.0 * self.shape.1 { return Err(PyValueError::new_err("matrix.row: wrong number of rows")); } self.core.put(py, &v) }
    #[setter] fn set_col(&self, py: Python<'_>, cols: &Bound<'_, PyAny>) -> PyResult<()> { let (r, c) = self.shape; let mut v = self.core.get(py)?; let mut n = 0; for (j, x) in cols.try_iter()?.enumerate() { if j >= c { return Err(PyValueError::new_err("matrix.col: wrong number of columns")); } for (i, y) in floats_n(&x?, r, "matrix.col")?.iter().enumerate() { v[i * c + j] = *y; } n += 1; } if n != c { return Err(PyValueError::new_err("matrix.col: wrong number of columns")); } self.core.put(py, &v) }
    #[getter] fn translation(slf: &Bound<'_, Self>) -> PyResult<Py<Vector>> {
        let py = slf.py(); if slf.get().shape.0 < 3 || slf.get().shape.1 != 4 { return Err(PyAttributeError::new_err("Matrix.translation: inappropriate matrix size, must be 3x4 or 4x4")); }
        let v = slf.get().core.get(py)?; Py::new(py, Vector { core: Core::owned(SmallVec::from_slice(&[v[3], v[7], v[11]]), Owner::Translation(slf.clone().unbind())) })
    }
    #[setter] fn set_translation(&self, py: Python<'_>, x: &Bound<'_, PyAny>) -> PyResult<()> { if self.shape.0 < 3 || self.shape.1 != 4 { return Err(PyAttributeError::new_err("Matrix.translation: inappropriate matrix size, must be 3x4 or 4x4")); } let t = floats_n(x, 3, "Matrix.translation")?; let mut v = self.core.get(py)?; for i in 0..3 { v[i * 4 + 3] = t[i]; } self.core.put(py, &v) }
    #[getter] fn median_scale(&self, py: Python<'_>) -> PyResult<f64> { Ok(len(mul_v(self.m3(py)?, [1.0 / 3f64.sqrt(); 3]))) }
    #[getter] fn is_negative(&self, py: Python<'_>) -> PyResult<bool> { Ok(det(self.m3(py)?) < 0.0) }
    #[getter] fn is_identity(&self, py: Python<'_>) -> PyResult<bool> { let c = self.shape.1; Ok(self.shape.0 == c && self.core.get(py)?.iter().enumerate().all(|(k, x)| *x == (k / c == k % c) as u8 as f32)) }
    #[getter] fn is_orthogonal(&self, py: Python<'_>) -> PyResult<bool> { let m = transpose(self.m3(py)?); Ok((0..3).all(|i| (0..3).all(|j| (dot(m[i], m[j]) - (i == j) as u8 as f64).abs() < 1e-4))) }
    #[getter] fn is_orthogonal_axis_vectors(&self, py: Python<'_>) -> PyResult<bool> { let m = transpose(self.m3(py)?); Ok((0..3).all(|i| (0..i).all(|j| dot(m[i], m[j]).abs() < 1e-4))) }
    #[getter] fn is_frozen(&self) -> bool { self.core.frozen() }
    #[getter] fn is_wrapped(&self) -> bool { false }
    #[getter] fn is_valid(&self, py: Python<'_>) -> bool { self.core.get(py).is_ok() }
    #[getter] fn owner(&self, py: Python<'_>) -> Option<Py<PyAny>> { self.core.owner_object(py) }
    fn freeze<'p>(slf: Bound<'p, Self>) -> PyResult<Bound<'p, Self>> { slf.get().core.freeze()?; Ok(slf) }

    fn copy(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.like(py, self.core.get(py)?) }
    fn __copy__(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.copy(py) }
    fn __deepcopy__(&self, py: Python<'_>, _memo: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.copy(py) }
    fn zero(&self, py: Python<'_>) -> PyResult<()> { self.core.put(py, &vec![0.0; self.shape.0 * self.shape.1]) }
    fn identity(&self, py: Python<'_>) -> PyResult<()> { let n = self.square("identity()")?; self.core.put(py, &embed(I3, n)) }
    fn determinant(&self, py: Python<'_>) -> PyResult<f64> { self.square("determinant()")?; Ok(determinant(&self.dense(py)?)) }
    fn transpose(&self, py: Python<'_>) -> PyResult<()> { let n = self.square("transpose()")?; let v = self.core.get(py)?; self.core.put(py, &(0..n * n).map(|k| v[k % n * n + k / n]).collect::<Nums>()) }
    fn transposed(&self, py: Python<'_>) -> PyResult<Py<Self>> { let (r, c) = self.shape; let v = self.core.get(py)?; Self::create(py, (0..r * c).map(|k| v[k % r * c + k / r]).collect(), (c, r)) }
    #[pyo3(signature = (*fallback))]
    fn invert(&self, py: Python<'_>, fallback: &Bound<'_, PyTuple>) -> PyResult<()> {
        match self.inverse(py)? { Some(v) => self.core.put(py, &v), None => match fallback.iter().next() { Some(f) => { let f = f.cast::<Matrix>().map_err(|_| Self::singular())?; self.core.put(py, &f.get().core.get(py)?) } None => Err(Self::singular()) } }
    }
    /// Blender documents a fallback but raises when it is None, which is the same here.
    #[pyo3(signature = (*fallback))]
    fn inverted(&self, py: Python<'_>, fallback: &Bound<'_, PyTuple>) -> PyResult<Py<PyAny>> { match self.inverse(py)? { Some(v) => self.like(py, v)?.into_py_any(py), None => match fallback.iter().next().filter(|f| !f.is_none()) { Some(f) => Ok(f.unbind()), None => Err(Self::singular()) } } }
    fn invert_safe(&self, py: Python<'_>) -> PyResult<()> { let v = self.inverse_safe(py)?; self.core.put(py, &v) }
    fn inverted_safe(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.like(py, self.inverse_safe(py)?) }
    fn adjugate(&self, py: Python<'_>) -> PyResult<()> { self.square("adjugate(d)")?; self.core.put(py, &flat(&adjugate(&self.dense(py)?))) }
    fn adjugated(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.square("adjugate(d)")?; self.like(py, flat(&adjugate(&self.dense(py)?))) }
    fn to_2x2(&self, py: Python<'_>) -> PyResult<Py<Self>> { let c = self.shape.1; let v = self.core.get(py)?; Self::create(py, SmallVec::from_slice(&[v[0], v[1], v[c], v[c + 1]]), (2, 2)) }
    fn to_3x3(&self, py: Python<'_>) -> PyResult<Py<Self>> { Self::from3(py, self.m3(py)?) }
    fn to_4x4(&self, py: Python<'_>) -> PyResult<Py<Self>> { let (r, c) = self.shape; if r != c { return Err(PyValueError::new_err("Matrix.to_4x4(): inappropriate matrix size")); } let v = self.core.get(py)?; Self::create(py, (0..16).map(|k| { let (i, j) = (k / 4, k % 4); if i < r && j < c { v[i * c + j] } else { (i == j) as u8 as f32 } }).collect(), (4, 4)) }
    fn to_translation(&self, py: Python<'_>) -> PyResult<Py<Vector>> { if self.shape.0 < 3 || self.shape.1 < 4 { return Err(PyValueError::new_err("Matrix.to_translation(): inappropriate matrix size")); } let v = self.core.get(py)?; new_vector(py, &[v[3] as f64, v[7] as f64, v[11] as f64]) }
    fn to_scale(&self, py: Python<'_>) -> PyResult<Py<Vector>> { new_vector(py, &self.trs(py)?.1) }
    fn to_quaternion(&self, py: Python<'_>) -> PyResult<Py<Quaternion>> { Quaternion::create(py, mat_q(self.m3(py)?)) }
    #[pyo3(signature = (order="XYZ", euler_compat=None))]
    fn to_euler(&self, py: Python<'_>, order: &str, euler_compat: Option<&Bound<'_, Euler>>) -> PyResult<Py<Euler>> {
        check_order(order, "Matrix.to_euler()")?; let m = self.m3(py)?;
        Euler::create(py, match euler_compat { Some(e) => mat_euler_near(m, order, d3(&e.get().core.get(py)?)), None => mat_euler(m, order) }, order)
    }
    fn decompose(&self, py: Python<'_>) -> PyResult<(Py<Vector>, Py<Quaternion>, Py<Vector>)> { self.need4("decompose()")?; let (q, s) = self.trs(py)?; Ok((self.to_translation(py)?, Quaternion::create(py, q)?, new_vector(py, &s)?)) }
    fn normalize(&self, py: Python<'_>) -> PyResult<()> { let v = self.unit_cols(py)?; self.core.put(py, &v) }
    fn normalized(&self, py: Python<'_>) -> PyResult<Py<Self>> { self.like(py, self.unit_cols(py)?) }
    fn rotate(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<()> { if self.shape != (3, 3) { return Err(PyValueError::new_err("Matrix.rotate(): must have 3x3 dimensions")); } self.core.put(py, &embed(mul(rot::rotation_of(other, "matrix.rotate(value)")?, self.m3(py)?), 3)) }
    /// Rotation by slerp, scale and location linearly.
    fn lerp(&self, py: Python<'_>, other: &Bound<'_, Matrix>, factor: f64) -> PyResult<Py<Self>> {
        let b = other.get(); if self.shape != b.shape || self.shape.0 != self.shape.1 || self.shape.0 < 3 { return Err(PyValueError::new_err("Matrix.lerp(): expects both matrix objects of the same dimensions, 3x3 or 4x4")); }
        let ((qa, sa), (qb, sb)) = (polar(self.m3(py)?), polar(b.m3(py)?)); let r = q_mat(q_unit(slerp(qa, qb, factor))); let s: M3 = [0, 1, 2].map(|i| [0, 1, 2].map(|j| sa[i][j] * (1.0 - factor) + sb[i][j] * factor));
        let mut m = embed(mul(r, s), self.shape.0); if self.shape.0 == 4 { let (x, y) = (self.core.get(py)?, b.core.get(py)?); for i in 0..3 { m[i * 4 + 3] = (x[i * 4 + 3] as f64 * (1.0 - factor) + y[i * 4 + 3] as f64 * factor) as f32; } }
        self.like(py, m)
    }

    fn __add__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.like(py, self.combine(py, o, "addition", |a, b| a + b)?) }
    fn __sub__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.like(py, self.combine(py, o, "subtraction", |a, b| a - b)?) }
    fn __mul__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> {
        if o.cast::<Matrix>().is_ok() { return self.like(py, self.combine(py, o, "multiplication", |a, b| a * b)?); }
        let k = o.extract::<f64>().map_err(|_| PyTypeError::new_err(format!("Matrix multiplication: not supported between 'Matrix' and '{}' types; use @ to transform", type_name(o))))? as f32; self.like(py, self.core.get(py)?.iter().map(|x| x * k).collect())
    }
    fn __rmul__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<Self>> { self.__mul__(py, o) }
    fn __matmul__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        if let Ok(b) = o.cast::<Matrix>() { return Self::create(py, self.times(py, b.get())?, (self.shape.0, b.get().shape.1))?.into_py_any(py); }
        if let Ok(v) = o.cast::<Vector>() {
            let (r, c) = self.shape; let mut w = v.get().core.get(py)?; let short = w.len() == 3 && c == 4; if short { w.push(1.0); }
            if w.len() != c { return Err(PyValueError::new_err("matrix * vector: len(matrix.col) and len(vector) must be the same, except for 4x4 matrix * 3D vector.")); }
            let m = self.core.get(py)?; let n = if short { 3.min(r) } else { r };
            return Py::new(py, Vector { core: Core::new((0..n).map(|i| (0..c).map(|j| m[i * c + j] as f64 * w[j] as f64).sum::<f64>() as f32).collect::<Nums>()) })?.into_py_any(py);
        }
        Err(PyTypeError::new_err(format!("Matrix multiplication: not supported between 'Matrix' and '{}' types (wrap tuples: Vector((x, y, z)))", type_name(o))))
    }
    fn __imatmul__(&self, py: Python<'_>, o: &Bound<'_, Matrix>) -> PyResult<()> { if o.get().shape.0 != o.get().shape.1 { return Err(PyValueError::new_err("matrix @= matrix: expects a square matrix")); } let v = self.times(py, o.get())?; self.core.put(py, &v) }
}
/// Rotation and the symmetric-ish stretch left after it (M = R S), as interpolation needs.
fn polar(m: M3) -> (Q, M3) { let mut r = m; for _ in 0..40 { let d = det(r); if d.abs() < 1e-30 { let q = mat_q(m); return (q, mul(transpose(q_mat(q)), m)); } let c = [cross(r[1], r[2]), cross(r[2], r[0]), cross(r[0], r[1])]; r = [0, 1, 2].map(|i| [0, 1, 2].map(|j| 0.5 * (r[i][j] + c[i][j] / d))); } if det(r) < 0.0 { r = r.map(|x| x.map(|y| -y)); } (mat_q(r), mul(transpose(r), m)) }
fn axis_index_xyz(s: &str) -> Option<usize> { match s { "X" | "x" => Some(0), "Y" | "y" => Some(1), "Z" | "z" => Some(2), _ => None } }
impl Matrix {
    fn row_vector(slf: &Bound<'_, Self>, i: usize) -> PyResult<Py<Vector>> { let py = slf.py(); let c = slf.get().shape.1; let v = slf.get().core.get(py)?; Py::new(py, Vector { core: Core::owned(Nums::from_slice(&v[i * c..(i + 1) * c]), Owner::Row(slf.clone().unbind(), i)) }) }
    fn unit_cols(&self, py: Python<'_>) -> PyResult<Nums> {
        let n = self.square("normalize()")?; if n < 3 { let v = self.core.get(py)?; let l = [0, 1].map(|j| (v[j] as f64).hypot(v[n + j] as f64)); return Ok((0..n * n).map(|k| if l[k % n] > 0.0 { (v[k] as f64 / l[k % n]) as f32 } else { 0.0 }).collect()); }
        let m = normalize_cols(self.m3(py)?); let mut v = self.core.get(py)?; for i in 0..3 { for j in 0..3 { v[i * n + j] = m[i][j] as f32; } } Ok(v)
    }
}

#[pymethods]
impl MatrixAccess {
    fn __len__(&self) -> usize { let s = self.m.get().shape; if self.by_row { s.0 } else { s.1 } }
    fn at(&self, py: Python<'_>, i: usize) -> PyResult<Py<Vector>> {
        if self.by_row { return Matrix::row_vector(self.m.bind(py), i); }
        let c = self.m.get().shape.1; let v = self.m.get().core.get(py)?; Py::new(py, Vector { core: Core::owned(v.iter().skip(i).step_by(c).copied().collect::<Nums>(), Owner::Col(self.m.clone_ref(py), i)) })
    }
    fn __getitem__<'p>(&self, py: Python<'p>, i: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> {
        if let Ok(s) = i.cast::<PySlice>() { let r = s.indices(self.__len__() as isize)?; let v = (0..r.slicelength).map(|k| self.at(py, (r.start + k as isize * r.step) as usize)).collect::<PyResult<Vec<_>>>()?; return Ok(PyTuple::new(py, v)?.into_any()); }
        Ok(self.at(py, index(i.extract()?, self.__len__(), "MatrixAccess")?)?.into_bound(py).into_any())
    }
    fn __setitem__(&self, py: Python<'_>, i: isize, x: &Bound<'_, PyAny>) -> PyResult<()> { let k = index(i, self.__len__(), "MatrixAccess")?; let v = self.at(py, k)?; let n = v.get().core.get(py)?.len(); v.get().core.put(py, &floats_n(x, n, "MatrixAccess[i] = value")?) }
    fn __iter__<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, PyAny>> { let v = (0..self.__len__()).map(|i| self.at(py, i)).collect::<PyResult<Vec<_>>>()?; Ok(PyTuple::new(py, v)?.try_iter()?.into_any()) }
}
