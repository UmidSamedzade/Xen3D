//! JSON straight into Python objects. Python's own `json` brings in `re` and `enum`, which takes longer than all the start-up tables.
use pyo3::{IntoPyObjectExt, exceptions::PyValueError, prelude::*, types::{PyDict, PyList}};
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

struct Any<'p>(Python<'p>);
type Out<'p, E> = Result<Bound<'p, PyAny>, E>;
fn put<'p, T: IntoPyObjectExt<'p>, E: serde::de::Error>(py: Python<'p>, v: T) -> Out<'p, E> { v.into_bound_py_any(py).map_err(E::custom) }
impl<'de, 'p> DeserializeSeed<'de> for Any<'p> { type Value = Bound<'p, PyAny>; fn deserialize<D: Deserializer<'de>>(self, d: D) -> Out<'p, D::Error> { d.deserialize_any(self) } }
impl<'de, 'p> Visitor<'de> for Any<'p> {
    type Value = Bound<'p, PyAny>;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("JSON") }
    fn visit_unit<E: serde::de::Error>(self) -> Out<'p, E> { Ok(self.0.None().into_bound(self.0)) }
    fn visit_bool<E: serde::de::Error>(self, v: bool) -> Out<'p, E> { put(self.0, v) }
    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Out<'p, E> { put(self.0, v) }
    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Out<'p, E> { put(self.0, v) }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Out<'p, E> { put(self.0, v) }
    fn visit_str<E: serde::de::Error>(self, v: &str) -> Out<'p, E> { put(self.0, v) }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Out<'p, A::Error> { let mut v = vec![]; while let Some(x) = a.next_element_seed(Any(self.0))? { v.push(x); } PyList::new(self.0, v).map(|l| l.into_any()).map_err(serde::de::Error::custom) }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Out<'p, A::Error> { let d = PyDict::new(self.0); while let Some(k) = a.next_key::<std::borrow::Cow<str>>()? { let v = a.next_value_seed(Any(self.0))?; d.set_item(&*k, v).map_err(serde::de::Error::custom)?; } Ok(d.into_any()) }
}
/// Like `json.loads`, for bytes of UTF-8.
#[pyfunction]
pub fn json<'p>(py: Python<'p>, text: &[u8]) -> PyResult<Bound<'p, PyAny>> { let mut d = serde_json::Deserializer::from_slice(text); let v = Any(py).deserialize(&mut d).map_err(|e| PyValueError::new_err(e.to_string()))?; d.end().map_err(|e| PyValueError::new_err(e.to_string()))?; Ok(v) }
