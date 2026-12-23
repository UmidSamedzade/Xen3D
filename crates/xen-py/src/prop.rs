//! RNA property descriptors: `Prop` turns stored values into Python ones (Vector, Color, bpy_prop_array ...) and checks and clamps what is assigned.
use crate::{doc::*, mu::{self, Core, Nums, Owner}};
use pyo3::{IntoPyObjectExt, exceptions::*, prelude::*, sync::PyOnceLock, types::*};
use xen_core::PropValue;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Bool, Int, Float, Text, Enum, Flags }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shape { Plain, Vector, Color, Euler, Quaternion, Matrix, Array }

/// Python hooks: `handle -> wrapper` for pointers, and the notice for properties that nothing reads.
static WRAP: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
static NOTICE: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
#[pyfunction]
pub fn set_hooks(py: Python<'_>, wrap: Py<PyAny>, notice: Py<PyAny>) { let _ = WRAP.set(py, wrap); let _ = NOTICE.set(py, notice); }

#[pyclass(frozen, module = "_xen3d")]
pub struct Prop { #[pyo3(get)] name: Py<PyString>, key: String, #[pyo3(get)] owner: String, kind: Kind, shape: Shape, len: usize, dims: (usize, usize), lo: f64, hi: f64, items: Vec<String>, #[pyo3(get)] readonly: bool, default: PropValue, implemented: bool }

fn finite(v: f64) -> f64 { (v as f32) as f64 }
impl Prop {
    fn fail(&self, py: Python<'_>, value: &Bound<'_, PyAny>, want: &str) -> PyErr { let _ = py; PyTypeError::new_err(format!("bpy_struct: item.attr = val: {}.{} expected {want}, not {}", self.owner, self.key, mu::type_name(value))) }
    fn wants(&self) -> String { match self.kind { Kind::Bool => "True/False or 0/1".into(), Kind::Int => "an int type".into(), Kind::Float => "a float type".into(), Kind::Text => "a string type".into(), Kind::Enum => format!("a string enum in ({})", self.items.iter().map(|i| format!("'{i}'")).collect::<Vec<_>>().join(", ")), Kind::Flags => "a set of strings".into() } }
    /// Checks type, range and enum membership; numbers clamp to the property's hard limits, as in Blender.
    fn accept(&self, v: &Bound<'_, PyAny>) -> PyResult<PropValue> {
        let py = v.py(); let bad = || self.fail(py, v, &self.wants());
        if self.len > 0 {
            if let Ok(t) = v.cast::<PyString>() && t.len()? != self.len { return Err(PyValueError::new_err(format!("bpy_struct: item.attr = val: {}.{}: sequences of dimension 0 should contain {} items, not {}", self.owner, self.key, self.len, t.len()?))); }
            if v.is_instance_of::<PyString>() { return Err(self.fail(py, v, &format!("a sequence of {} numbers", self.len))); }
            let mut f: Vec<f64> = vec![]; let mut nested = false;
            if let Ok(m) = v.cast::<mu::Matrix>() { f.extend(m.get().core.get(py)?.iter().map(|x| *x as f64)); }
            else { for x in v.try_iter().map_err(|_| self.fail(py, v, &format!("a sequence of {} numbers", self.len)))? { let x = x?; if self.dims.1 > 0 && x.extract::<f64>().is_err() { nested = true; f.extend(x.try_iter()?.map(|y| y?.extract::<f64>()).collect::<PyResult<Vec<_>>>()?); } else { f.push(x.extract::<f64>().map_err(|_| self.fail(py, &x, "numbers"))?); } } }
            // Plain nested sequences fill a square matrix column by column, as in Blender; a Matrix keeps its rows.
            if nested && matches!(self.shape, Shape::Matrix) && self.dims.0 == self.dims.1 && f.len() == self.len { let n = self.dims.0; f = (0..n * n).map(|i| f[i % n * n + i / n]).collect(); }
            if f.len() != self.len { return Err(PyValueError::new_err(format!("bpy_struct: item.attr = val: {}.{}: sequences of dimension 0 should contain {} items, not {}", self.owner, self.key, self.len, f.len()))); }
            for x in &mut f { *x = match self.kind { Kind::Float => finite(*x).clamp(self.lo, self.hi), Kind::Int => x.trunc().clamp(self.lo, self.hi), _ => (*x != 0.0) as u8 as f64 }; }
            return Ok(PropValue::Floats(f));
        }
        Ok(match self.kind {
            Kind::Bool => { if let Ok(b) = v.extract::<bool>() { PropValue::Bool(b) } else { let i: i64 = v.extract().map_err(|_| bad())?; if i != 0 && i != 1 { return Err(bad()); } PropValue::Bool(i == 1) } }
            Kind::Int => { if v.is_instance_of::<PyFloat>() { return Err(bad()); } let i: i64 = v.extract().map_err(|_| bad())?; PropValue::Int((i as f64).clamp(self.lo, self.hi) as i64) }
            Kind::Float => PropValue::Float(finite(v.extract::<f64>().map_err(|_| bad())?).clamp(self.lo, self.hi)),
            Kind::Text => PropValue::Str(v.extract::<String>().map_err(|_| bad())?),
            Kind::Enum => {
                let s: String = v.extract().map_err(|_| bad())?;
                if !self.items.is_empty() && !self.items.contains(&s) { return Err(PyTypeError::new_err(format!("bpy_struct: item.attr = val: enum \"{s}\" not found in ({}) for {}.{}", self.items.iter().map(|i| format!("'{i}'")).collect::<Vec<_>>().join(", "), self.owner, self.key))); }
                PropValue::Str(s)
            }
            Kind::Flags => {
                if v.is_instance_of::<PyString>() { return Err(bad()); } let mut s: Vec<String> = v.try_iter().map_err(|_| bad())?.map(|x| x?.extract::<String>()).collect::<PyResult<_>>()?; s.sort();
                if let Some(x) = s.iter().find(|x| !self.items.is_empty() && !self.items.contains(x)) { return Err(PyTypeError::new_err(format!("bpy_struct: item.attr = val: enum \"{x}\" not found in ({}) for {}.{}", self.items.join(", "), self.owner, self.key))); }
                PropValue::Strs(s)
            }
        })
    }
    fn present<'p>(&self, slf: &Bound<'p, PyAny>, v: PropValue) -> PyResult<Bound<'p, PyAny>> {
        let py = slf.py();
        if self.len > 0 {
            let f = match &v { PropValue::Floats(f) => f.clone(), v => vec![v.as_f64().unwrap_or(0.0); self.len] };
            let owner = || Owner::Object(slf.clone().unbind(), self.name.clone_ref(py).into_any()); let n: Nums = f.iter().map(|x| *x as f32).collect();
            return Ok(match self.shape {
                Shape::Vector => Bound::new(py, mu::Vector { core: Core::owned(n, owner()) })?.into_any(), Shape::Color => Bound::new(py, mu::Color { core: Core::owned(n, owner()) })?.into_any(), Shape::Quaternion => Bound::new(py, mu::Quaternion { core: Core::owned(n, owner()) })?.into_any(),
                Shape::Euler => { let order = slf.getattr("rotation_mode").ok().and_then(|m| m.extract::<String>().ok()).filter(|m| mu::math::order_axes(m).is_some()).unwrap_or_else(|| "XYZ".into()); mu::Euler::wrap(py, n, &order, owner())?.into_bound(py).into_any() }
                Shape::Matrix => mu::Matrix::wrap(py, n, self.dims, owner())?.into_bound(py).into_any(),
                _ => Bound::new(py, PropArray { owner: slf.clone().unbind(), name: self.name.clone_ref(py), label: format!("{}.{}", self.owner, self.key), kind: self.kind, width: self.dims.1, first: 0, len: if self.dims.1 > 0 { self.dims.0 } else { self.len } })?.into_any(),
            });
        }
        Ok(match (self.kind, v) {
            (Kind::Float, v) => PyFloat::new(py, v.as_f64().unwrap_or(0.0)).into_any(), (Kind::Int, v) => v.as_i64().unwrap_or(0).into_bound_py_any(py)?, (Kind::Bool, v) => PyBool::new(py, v.as_bool().unwrap_or(false)).to_owned().into_any(),
            (Kind::Flags, PropValue::Strs(s)) => PySet::new(py, s)?.into_any(), (Kind::Flags, PropValue::Str(s)) => PySet::new(py, [s])?.into_any(), (Kind::Flags, _) => PySet::empty(py)?.into_any(),
            (Kind::Text | Kind::Enum, PropValue::Str(s)) => PyString::new(py, &s).into_any(), (Kind::Text | Kind::Enum, PropValue::None) => PyString::new(py, "").into_any(), (_, v) => to_py(py, &v)?,
        })
    }
}
#[pymethods]
impl Prop {
    #[new]
    #[pyo3(signature = (name, owner, kind, sub="", dims=vec![], lo=None, hi=None, items=vec![], readonly=false, default=None, implemented=true))]
    #[allow(clippy::too_many_arguments)]
    fn new(name: Py<PyString>, owner: String, kind: &str, sub: &str, dims: Vec<usize>, lo: Option<f64>, hi: Option<f64>, items: Vec<String>, readonly: bool, default: Option<&Bound<'_, PyAny>>, implemented: bool, py: Python<'_>) -> PyResult<Self> {
        let kind = match kind { "BOOLEAN" => Kind::Bool, "INT" => Kind::Int, "FLOAT" => Kind::Float, "STRING" => Kind::Text, "ENUM" => Kind::Enum, "FLAGS" => Kind::Flags, k => return Err(PyValueError::new_err(format!("no such property type: {k}"))) };
        let len = dims.iter().product::<usize>() * !dims.is_empty() as usize; let pair = if dims.len() == 2 { (dims[0], dims[1]) } else if sub == "MATRIX" && len == 16 { (4, 4) } else if sub == "MATRIX" && len == 9 { (3, 3) } else { (len, 0) };
        let shape = if len == 0 { Shape::Plain } else if kind != Kind::Float { Shape::Array } else { match (sub, len) { ("MATRIX", _) => Shape::Matrix, ("COLOR" | "COLOR_GAMMA", 3) => Shape::Color, ("EULER", 3) => Shape::Euler, ("QUATERNION", 4) => Shape::Quaternion, ("TRANSLATION" | "DIRECTION" | "VELOCITY" | "ACCELERATION" | "XYZ" | "XYZ_LENGTH" | "COORDINATES", 2..=4) => Shape::Vector, _ => Shape::Array } };
        let default = match default { Some(d) if !d.is_none() => { let v = if len > 0 { let mut f = vec![]; flatten(d, &mut f)?; f.resize(len, 0.0); PropValue::Floats(f) } else { from_py(d)? }; v } _ => if len > 0 { PropValue::Floats(vec![0.0; len]) } else { PropValue::None } };
        let key = name.bind(py).to_string();
        Ok(Self { name, key, owner, kind, shape, len, dims: pair, lo: lo.unwrap_or(if kind == Kind::Int { -2147483648.0 } else { f64::MIN }), hi: hi.unwrap_or(if kind == Kind::Int { 2147483647.0 } else { f64::MAX }), items, readonly, default, implemented })
    }
    fn __get__<'p>(slf: Bound<'p, Self>, obj: Option<Bound<'p, PyAny>>, _ty: Option<&Bound<'p, PyAny>>) -> PyResult<Bound<'p, PyAny>> {
        let Some(o) = obj.filter(|o| !o.is_none()) else { return Ok(slf.into_any()) };
        let v = o.cast::<Struct>()?.get().read_value(&slf.get().key)?.unwrap_or_else(|| slf.get().default.clone());
        slf.get().present(&o, v)
    }
    fn __set__(&self, py: Python<'_>, obj: &Bound<'_, PyAny>, v: &Bound<'_, PyAny>) -> PyResult<()> {
        if self.readonly { return Err(PyAttributeError::new_err(format!("bpy_struct: attribute \"{}\" from \"{}\" is read-only", self.key, self.owner))); }
        let v = self.accept(v)?; let kept = obj.cast::<Struct>()?.get().write_value(&self.key, v)?;
        if (!kept || !self.implemented) && let Some(n) = NOTICE.get(py) { n.call1(py, (&self.owner, &self.key))?; }
        Ok(())
    }
    /// The checked, clamped value as it would be stored.
    fn check<'p>(&self, v: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> { to_py(v.py(), &self.accept(v)?) }
    fn stored<'p>(&self, py: Python<'p>, obj: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> { to_py(py, &obj.cast::<Struct>()?.get().read_value(&self.key)?.unwrap_or_else(|| self.default.clone())) }
    #[getter] fn default_value<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, PyAny>> { to_py(py, &self.default) }
    #[getter] fn array_length(&self) -> usize { self.len }
}
fn flatten(d: &Bound<'_, PyAny>, out: &mut Vec<f64>) -> PyResult<()> { if let Ok(x) = d.extract::<f64>() { out.push(x); } else if d.is_none() { out.push(0.0); } else { for x in d.try_iter()? { flatten(&x?, out)?; } } Ok(()) }

// Values that mathutils objects read and write through.
pub fn mu_get<'p>(o: &Bound<'p, Struct>, key: &str) -> PyResult<Bound<'p, PyAny>> { match o.get().read_value(key)? { Some(v) => to_py(o.py(), &v), None => o.get_type().getattr(key)?.getattr("default_value") } }

/// `bpy_prop_array`: numbers that write through to their owner.
#[pyclass(frozen, sequence, module = "bpy.types", name = "bpy_prop_array")]
pub struct PropArray { owner: Py<PyAny>, name: Py<PyString>, label: String, kind: Kind, /// Row length of a 2D array, else 0.
    width: usize, first: usize, len: usize }
impl PropArray {
    fn all(&self, py: Python<'_>) -> PyResult<Vec<f64>> { let mut f = vec![]; flatten(&self.owner.bind(py).call_method1("_mu_get", (&self.name,))?, &mut f)?; Ok(f) }
    fn mine(&self, py: Python<'_>) -> PyResult<Vec<f64>> { Ok(self.all(py)?.into_iter().skip(self.first).take(self.len * self.width.max(1)).collect()) }
    fn item<'p>(&self, py: Python<'p>, v: f64) -> PyResult<Bound<'p, PyAny>> { match self.kind { Kind::Bool => (v != 0.0).into_bound_py_any(py), Kind::Int => (v as i64).into_bound_py_any(py), _ => v.into_bound_py_any(py) } }
    fn at<'p>(&self, py: Python<'p>, v: &[f64], i: usize) -> PyResult<Bound<'p, PyAny>> {
        if self.width > 0 { return Ok(Bound::new(py, PropArray { owner: self.owner.clone_ref(py), name: self.name.clone_ref(py), label: self.label.clone(), kind: self.kind, width: 0, first: self.first + i * self.width, len: self.width })?.into_any()); }
        self.item(py, v[i])
    }
    fn write(&self, py: Python<'_>, start: usize, v: &[f64]) -> PyResult<()> { let mut all = self.all(py)?; let s = self.first + start; if s + v.len() > all.len() { return Err(PyIndexError::new_err("bpy_prop_array: out of range")); } all[s..s + v.len()].copy_from_slice(v); self.owner.bind(py).call_method1("_mu_set", (&self.name, PyTuple::new(py, all)?))?; Ok(()) }
}
#[pymethods]
impl PropArray {
    fn __len__(&self) -> usize { self.len }
    fn __getitem__<'p>(&self, py: Python<'p>, i: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> {
        let v = self.mine(py)?;
        if let Ok(s) = i.cast::<PySlice>() { let r = s.indices(self.len as isize)?; return Ok(PyTuple::new(py, (0..r.slicelength).map(|k| self.at(py, &v, (r.start + k as isize * r.step) as usize)).collect::<PyResult<Vec<_>>>()?)?.into_any()); }
        self.at(py, &v, mu::index(i.extract()?, self.len, "bpy_prop_array")?)
    }
    fn __setitem__(&self, py: Python<'_>, i: &Bound<'_, PyAny>, x: &Bound<'_, PyAny>) -> PyResult<()> {
        let mut f = vec![]; flatten(x, &mut f)?; let w = self.width.max(1);
        if let Ok(s) = i.cast::<PySlice>() { let r = s.indices(self.len as isize)?; if r.step != 1 || f.len() != r.slicelength * w { return Err(PyValueError::new_err(format!("bpy_prop_array[slice] = value: {} values for {}", f.len(), r.slicelength * w))); } return self.write(py, r.start as usize * w, &f); }
        if f.len() != w { return Err(PyValueError::new_err("bpy_prop_array[index] = value: wrong number of values")); } self.write(py, mu::index(i.extract()?, self.len, "bpy_prop_array")? * w, &f)
    }
    fn __iter__<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, PyAny>> { let v = self.mine(py)?; Ok(PyTuple::new(py, (0..self.len).map(|i| self.at(py, &v, i)).collect::<PyResult<Vec<_>>>()?)?.try_iter()?.into_any()) }
    fn __eq__(&self, py: Python<'_>, o: &Bound<'_, PyAny>) -> PyResult<bool> { let Ok(b) = o.cast::<PropArray>() else { return Ok(false) }; Ok(self.mine(py)? == b.get().mine(py)?) }
    fn __repr__(&self) -> String { format!("<bpy_{}[{}], {}>", match self.kind { Kind::Bool => "boolean", Kind::Int => "int", _ => "float" }, self.len, self.label) }
    fn foreach_get(&self, py: Python<'_>, out: &Bound<'_, PyAny>) -> PyResult<()> { let v = self.mine(py)?; if out.len()? != v.len() { return Err(PyRuntimeError::new_err(format!("foreach_get(sequence): the sequence has {} items, {} needed", out.len()?, v.len()))); } for (i, x) in v.iter().enumerate() { out.set_item(i, self.item(py, *x)?)?; } Ok(()) }
    fn foreach_set(&self, py: Python<'_>, v: &Bound<'_, PyAny>) -> PyResult<()> { let mut f = vec![]; flatten(v, &mut f)?; if f.len() != self.len * self.width.max(1) { return Err(PyTypeError::new_err(format!("foreach_set(sequence): the sequence has {} items, {} needed", f.len(), self.len))); } self.write(py, 0, &f) }
}
#[pyfunction]
pub fn wrap_handle<'p>(py: Python<'p>, doc: &Bound<'p, Doc>, h: i64) -> PyResult<Bound<'p, PyAny>> { match WRAP.get(py) { Some(w) => w.bind(py).call1((doc, h)), None => Err(PyRuntimeError::new_err("the bpy package has not been set up")) } }
/// A mathutils value that reads and writes through `owner._mu_get(key)` / `owner._mu_set(key, values)`.
#[pyfunction]
pub fn owned<'p>(kind: &str, owner: &Bound<'p, PyAny>, key: &Bound<'p, PyAny>, values: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> {
    let py = owner.py(); let v = mu::floats(values)?; let own = Owner::Object(owner.clone().unbind(), key.clone().unbind());
    Ok(match kind {
        "Vector" => Bound::new(py, mu::Vector { core: Core::owned(v, own) })?.into_any(), "Color" => Bound::new(py, mu::Color { core: Core::owned(v, own) })?.into_any(), "Quaternion" => Bound::new(py, mu::Quaternion { core: Core::owned(v, own) })?.into_any(),
        "Matrix" => { let n = match v.len() { 4 => 2, 9 => 3, 16 => 4, n => return Err(PyValueError::new_err(format!("{n} numbers do not make a square matrix"))) }; mu::Matrix::wrap(py, v, (n, n), own)?.into_bound(py).into_any() }
        "Array" => { let len = v.len(); Bound::new(py, PropArray { owner: owner.clone().unbind(), name: key.cast::<PyString>()?.clone().unbind(), label: key.to_string(), kind: Kind::Float, width: 0, first: 0, len })?.into_any() }
        k => return Err(PyValueError::new_err(format!("no owned value of kind {k}"))),
    })
}
