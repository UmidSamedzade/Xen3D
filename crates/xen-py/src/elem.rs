//! Vertices, edges, faces and loops of a BMesh as Python holds them: light references (mesh, slot), one object to a slot for as long as anyone
//! has it, so that `is` and dict keys work. What scripts do in loops over a mesh is here; the rest is added in python/bmesh/types.py.
#![allow(non_snake_case)] // `_c` and `_i` are what Python calls them
use crate::{bm::{BMeshCore, Core, numbers}, mu::{self, Nums, Owner, Vector, lock}};
use pyo3::{exceptions::*, ffi, prelude::*, types::*};
use std::sync::{Arc, Mutex, atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed}};
use xen_core::{AttrData, Vec2, Vec3};

const NAME: [&str; 4] = ["BMVert", "BMEdge", "BMFace", "BMLoop"]; const INDEX: [&str; 4] = crate::bm::HIDDEN; const TAG: [&str; 4] = ["_xen:tv", "_xen:te", "_xen:tf", "_xen:tl"];
const SELECT: [&str; 4] = [".select_vert", ".select_edge", ".select_poly", ".select_loop"]; const HIDE: [&str; 4] = [".hide_vert", ".hide_edge", ".hide_poly", ""];

/// What `bmesh.types.BMesh` is built on. `seen` holds, for each kind and slot, the address of the element object there is, or 0; an element takes its
/// own entry out before it goes, so an address is always good while Python's lock is held.
#[pyclass(frozen, subclass, module = "_xen3d")] pub struct BMeshBase { core: Mutex<Option<Py<BMeshCore>>>, seen: Mutex<[Vec<usize>; 4]> }
#[pyclass(frozen, subclass, module = "bmesh.types")] pub struct BMElem { b: Py<BMeshBase>, d: usize, i: AtomicI64, me: AtomicUsize }
#[pyclass(frozen, extends = BMElem, module = "bmesh.types")] pub struct BMVert;
#[pyclass(frozen, extends = BMElem, module = "bmesh.types")] pub struct BMEdge;
#[pyclass(frozen, extends = BMElem, module = "bmesh.types")] pub struct BMFace;
#[pyclass(frozen, extends = BMElem, module = "bmesh.types")] pub struct BMLoop;

impl Drop for BMElem { fn drop(&mut self) { self.forget(); } }

fn elem<'p>(b: &Bound<'p, BMeshBase>, d: usize, i: u32) -> PyResult<Bound<'p, PyAny>> {
    let py = b.py(); let at = i as usize;
    if let Some(&p) = lock(&b.get().seen)[d].get(at) && p != 0 {
        let p = p as *mut ffi::PyObject;
        // SAFETY: the entry is taken out when its object goes (see `BMeshBase`); one just going has no references left and is not handed out.
        unsafe { if ffi::Py_REFCNT(p) > 0 { return Ok(Bound::from_borrowed_ptr(py, p)); } }
    }
    let e = PyClassInitializer::from(BMElem { b: b.clone().unbind(), d, i: AtomicI64::new(i as i64), me: AtomicUsize::new(0) });
    let o = match d { 0 => Bound::new(py, e.add_subclass(BMVert))?.into_any(), 1 => Bound::new(py, e.add_subclass(BMEdge))?.into_any(), 2 => Bound::new(py, e.add_subclass(BMFace))?.into_any(), _ => Bound::new(py, e.add_subclass(BMLoop))?.into_any() };
    let p = o.as_ptr() as usize; o.cast::<BMElem>()?.get().me.store(p, Relaxed); let mut s = lock(&b.get().seen); let v = &mut s[d]; if v.len() <= at { let n = (at + 1).max(v.len() * 2).max(64); v.resize(n, 0); } v[at] = p; drop(s); Ok(o)
}
fn many<'p>(b: &Bound<'p, BMeshBase>, d: usize, l: &[u32]) -> PyResult<Bound<'p, PyAny>> { let v = l.iter().map(|&i| elem(b, d, i)).collect::<PyResult<smallvec::SmallVec<[_; 8]>>>()?; Ok(Bound::new(b.py(), BMElemSeq { t: PyTuple::new(b.py(), v)?.unbind() })?.into_any()) }

#[pymethods]
impl BMeshBase {
    #[new] #[pyo3(signature = (*_a, **_k))] fn new(_a: &Bound<'_, PyTuple>, _k: Option<&Bound<'_, PyDict>>) -> Self { Self { core: Mutex::new(None), seen: Mutex::new([const { vec![] }; 4]) } }
    #[getter] fn _c(&self, py: Python<'_>) -> Option<Py<BMeshCore>> { lock(&self.core).as_ref().map(|c| c.clone_ref(py)) }
    #[setter] fn set__c(&self, c: Option<Py<BMeshCore>>) { let old = std::mem::replace(&mut *lock(&self.core), c); drop(old); }
    fn _e<'p>(slf: &Bound<'p, Self>, d: usize, i: u32) -> PyResult<Bound<'p, PyAny>> { elem(slf, d, i) }
    /// Every live element of a kind, in order.
    fn _all<'p>(slf: &Bound<'p, Self>, d: usize) -> PyResult<Bound<'p, PyList>> { let c = slf.get()._c(slf.py()).ok_or_else(|| PyReferenceError::new_err("BMesh data of type BMesh has been removed"))?; let l = lock(&c.get().c).live(d); PyList::new(slf.py(), l.into_iter().map(|i| elem(slf, d, i)).collect::<PyResult<Vec<_>>>()?) }
    /// Elements follow the tables of where each slot went; those of removed slots, and all loops, die.
    fn _follow(slf: &Bound<'_, Self>, maps: &Bound<'_, PyAny>) -> PyResult<()> {
        let py = slf.py(); for d in 0..4 {
            let to = if d < 3 { { let t = maps.get_item(d)?; if t.is_instance_of::<crate::bm::Slots>() { numbers(&t)? } else { t.extract()? } } } else { vec![] }; let old = std::mem::take(&mut lock(&slf.get().seen)[d]); let mut new = vec![0usize; if d < 3 { to.iter().filter(|t| **t != u32::MAX).max().map_or(0, |t| *t as usize + 1) } else { 0 }];
            for (i, p) in old.into_iter().enumerate() { if p == 0 { continue; }
                // SAFETY: as in `elem`; nothing here can run Python code, so no element goes meanwhile.
                let o = unsafe { Bound::from_borrowed_ptr(py, p as *mut ffi::PyObject) }; let e = o.cast::<BMElem>()?.get(); match to.get(i) { Some(&t) if t != u32::MAX => { e.i.store(t as i64, Relaxed); new[t as usize] = p; } _ => e.i.store(-1, Relaxed) } }
            lock(&slf.get().seen)[d] = new;
        } Ok(())
    }
}

impl BMElem {
    fn forget(&self) { let i = self.i.load(Relaxed); if i >= 0 && let Some(x) = lock(&self.b.get().seen)[self.d].get_mut(i as usize) && *x == self.me.load(Relaxed) { *x = 0; } }
    fn dead(&self) -> PyErr { PyReferenceError::new_err(format!("BMesh data of type {} has been removed", NAME[self.d])) }
    /// Runs on the mesh with the slot number; nothing in `f` may call Python.
    fn run<R>(&self, py: Python<'_>, f: impl FnOnce(&mut Core, usize) -> R) -> PyResult<R> {
        let i = self.i.load(Relaxed); let c = self.b.get()._c(py); let (Some(c), true) = (c, i >= 0) else { return Err(self.dead()) };
        let mut g = lock(&c.get().c); if !g.alive(self.d, i as u32) { return Err(self.dead()); } Ok(f(&mut g, i as usize))
    }
    fn near<'p>(slf: &Bound<'p, Self>, what: &str, d: usize) -> PyResult<Bound<'p, PyAny>> { let e = slf.get(); let l = e.run(slf.py(), |c, i| c.near(what, i))?; many(e.b.bind(slf.py()), d, &l) }
    fn one<'p>(slf: &Bound<'p, Self>, what: &str, d: usize) -> PyResult<Bound<'p, PyAny>> { let e = slf.get(); let l = e.run(slf.py(), |c, i| c.near(what, i))?; elem(e.b.bind(slf.py()), d, l[0]) }
    /// What a vector tied to this element reads: its place, or the named layer.
    pub fn read(&self, py: Python<'_>, layer: Option<&str>) -> PyResult<Nums> {
        self.run(py, |c, i| match layer { None => Some(Nums::from_slice(&c.m.positions[i].to_array())), Some(n) => match c.m.attr(n).map(|a| &a.data) { Some(AttrData::Float2(v)) => v.get(i).map(|v| Nums::from_slice(&v.to_array())), Some(AttrData::Float3(v)) => v.get(i).map(|v| Nums::from_slice(&v.to_array())), _ => None } })?.ok_or_else(|| PyReferenceError::new_err("BMesh layer has been removed"))
    }
    pub fn write(&self, py: Python<'_>, layer: Option<&str>, x: &[f32]) -> PyResult<()> {
        let want = |n: usize| if x.len() == n { Ok(()) } else { Err(PyValueError::new_err(format!("expected {n} numbers, got {}", x.len()))) };
        self.run(py, |c, i| { c.rev += 1; match layer { None => { want(3)?; c.m.positions[i] = Vec3::from_slice(x); Ok(()) } Some(n) => match c.m.attributes.get_mut(n).map(|a| &mut a.data) { Some(AttrData::Float2(v)) if i < v.len() => { want(2)?; v[i] = Vec2::from_slice(x); Ok(()) } Some(AttrData::Float3(v)) if i < v.len() => { want(3)?; v[i] = Vec3::from_slice(x); Ok(()) } _ => Err(PyReferenceError::new_err("BMesh layer has been removed")) } } })?
    }
    fn tied<'p>(slf: &Bound<'p, Self>, layer: Option<Arc<str>>) -> PyResult<Bound<'p, Vector>> { let v = slf.get().read(slf.py(), layer.as_deref())?; Bound::new(slf.py(), Vector { core: mu::Core::owned(v, Owner::Elem(slf.clone().unbind(), layer)) }) }
}
fn vector(py: Python<'_>, v: Vec3) -> PyResult<Bound<'_, Vector>> { Bound::new(py, Vector { core: mu::Core::new(Nums::from_slice(&v.to_array())) }) }

#[pymethods]
impl BMElem {
    #[getter] fn _b(&self, py: Python<'_>) -> Py<BMeshBase> { self.b.clone_ref(py) }
    #[getter] fn _i(&self) -> i64 { self.i.load(Relaxed) }
    #[setter] fn set__i(&self, i: i64) { self.forget(); self.i.store(i, Relaxed); if i >= 0 { let mut s = lock(&self.b.get().seen); let v = &mut s[self.d]; if v.len() <= i as usize { v.resize(i as usize + 1, 0); } v[i as usize] = self.me.load(Relaxed); } }
    #[getter] fn _d(&self) -> usize { self.d }
    #[getter] fn _sel(&self) -> &str { SELECT[self.d] }
    #[getter] fn _hide(&self) -> &str { HIDE[self.d] }
    fn _live(&self, py: Python<'_>) -> PyResult<Py<BMeshCore>> { if self._i() < 0 { return Err(self.dead()); } self.b.get()._c(py).ok_or_else(|| self.dead()) }
    fn _flag(&self, py: Python<'_>, name: &str) -> PyResult<bool> { self.run(py, |c, i| c.flag(name, i)) }
    fn _put(&self, py: Python<'_>, name: &str, v: &Bound<'_, PyAny>) -> PyResult<()> { let v = v.is_truthy()?; self.run(py, |c, i| c.put(name, self.d, i, v)) }
    #[getter] fn is_valid(&self, py: Python<'_>) -> bool { self.run(py, |_, _| ()).is_ok() }
    #[getter] fn index(&self, py: Python<'_>) -> PyResult<i32> { self.run(py, |c, i| match c.m.attr(INDEX[self.d]).map(|a| &a.data) { Some(AttrData::Int(v)) => v.get(i).copied().unwrap_or(-1), _ => -1 }) }
    #[setter] fn set_index(&self, py: Python<'_>, v: i32) -> PyResult<()> { self.run(py, |c, i| c.put_int(INDEX[self.d], self.d, i, v, -1)) }
    #[getter] fn select(&self, py: Python<'_>) -> PyResult<bool> { self._flag(py, SELECT[self.d]) }
    #[setter] fn set_select(slf: &Bound<'_, Self>, v: &Bound<'_, PyAny>) -> PyResult<()> { slf.get().select_set(slf.py(), v) }
    /// Edges and faces take what they are made of along.
    fn select_set(&self, py: Python<'_>, v: &Bound<'_, PyAny>) -> PyResult<()> {
        let v = v.is_truthy()?; let d = self.d; self.run(py, |c, i| {
            c.put(SELECT[d], d, i, v); let (edges, verts) = match d { 1 => (vec![], c.m.edges[i].to_vec()), 2 => (c.m.corner_edge[c.m.face(i)].to_vec(), c.m.face_verts(i).to_vec()), _ => return }; c.link();
            for e in edges { if v || !c.ec[e as usize].iter().any(|l| c.flag(SELECT[2], c.cf[*l as usize] as usize)) { c.put(SELECT[1], 1, e as usize, v); } }
            for x in verts { if v || !c.ve[x as usize].iter().any(|e| c.flag(SELECT[1], *e as usize)) { c.put(SELECT[0], 0, x as usize, v); } }
        })
    }
    #[getter] fn hide(&self, py: Python<'_>) -> PyResult<bool> { self._flag(py, HIDE[self.d]) }
    #[setter] fn set_hide(slf: &Bound<'_, Self>, v: &Bound<'_, PyAny>) -> PyResult<()> { slf.get()._put(slf.py(), HIDE[slf.get().d], v) }
    fn hide_set(&self, py: Python<'_>, v: &Bound<'_, PyAny>) -> PyResult<()> { self._put(py, HIDE[self.d], v) }
    #[getter] fn tag(&self, py: Python<'_>) -> PyResult<bool> { self._flag(py, TAG[self.d]) }
    #[setter] fn set_tag(slf: &Bound<'_, Self>, v: &Bound<'_, PyAny>) -> PyResult<()> { slf.get()._put(slf.py(), TAG[slf.get().d], v) }
    fn __getitem__<'p>(slf: &Bound<'p, Self>, layer: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> { layer.call_method1("_get", (slf,)) }
    fn __setitem__(slf: &Bound<'_, Self>, layer: &Bound<'_, PyAny>, v: &Bound<'_, PyAny>) -> PyResult<()> { layer.call_method1("_set", (slf, v)).map(|_| ()) }
    fn __delitem__(slf: &Bound<'_, Self>, layer: &Bound<'_, PyAny>) -> PyResult<()> { layer.call_method1("_del", (slf,)).map(|_| ()) }
    fn __repr__(slf: &Bound<'_, Self>) -> String { let e = slf.get(); let (n, at) = (NAME[e.d], slf.as_ptr() as usize); match e.index(slf.py()) { Ok(i) => format!("<{n}({at:#x}), index={i}>"), Err(_) => format!("<{n} dead at {at:#x}>") } }
}
#[pymethods]
impl BMVert {
    #[getter] fn co<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, Vector>> { BMElem::tied(slf.as_super(), None) }
    #[setter] fn set_co(slf: &Bound<'_, Self>, v: &Bound<'_, PyAny>) -> PyResult<()> { let v = mu::floats(v)?; slf.as_super().get().write(slf.py(), None, &v) }
    #[getter] fn normal<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, Vector>> { let n = slf.as_super().get().run(slf.py(), |c, i| c.vert_normal(i))?; vector(slf.py(), n) }
    /// Kept by the geometry.
    #[setter] fn set_normal(_slf: &Bound<'_, Self>, _v: &Bound<'_, PyAny>) {}
    #[getter] fn link_edges<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "ve", 1) }
    #[getter] fn link_faces<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "vf", 2) }
    #[getter] fn link_loops<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "vl", 3) }
}
#[pymethods]
impl BMEdge {
    #[getter] fn verts<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "ev", 0) }
    #[getter] fn link_faces<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "ef", 2) }
    #[getter] fn link_loops<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "el", 3) }
    /// How many faces use the edge.
    fn _n(slf: &Bound<'_, Self>) -> PyResult<usize> { slf.as_super().get().run(slf.py(), |c, i| { c.link(); c.ec[i].len() }) }
    #[getter] fn is_manifold(slf: &Bound<'_, Self>) -> PyResult<bool> { Ok(Self::_n(slf)? == 2) }
    #[getter] fn is_boundary(slf: &Bound<'_, Self>) -> PyResult<bool> { Ok(Self::_n(slf)? == 1) }
    #[getter] fn is_wire(slf: &Bound<'_, Self>) -> PyResult<bool> { Ok(Self::_n(slf)? == 0) }
    #[getter] fn seam(slf: &Bound<'_, Self>) -> PyResult<bool> { slf.as_super().get()._flag(slf.py(), "uv_seam") }
    #[setter] fn set_seam(slf: &Bound<'_, Self>, v: &Bound<'_, PyAny>) -> PyResult<()> { slf.as_super().get()._put(slf.py(), "uv_seam", v) }
    #[getter] fn smooth(slf: &Bound<'_, Self>) -> PyResult<bool> { Ok(!slf.as_super().get()._flag(slf.py(), "sharp_edge")?) }
    #[setter] fn set_smooth(slf: &Bound<'_, Self>, v: &Bound<'_, PyAny>) -> PyResult<()> { let v = !v.is_truthy()?; slf.as_super().get().run(slf.py(), |c, i| c.put("sharp_edge", 1, i, v)) }
    fn calc_length(slf: &Bound<'_, Self>) -> PyResult<f64> { slf.as_super().get().run(slf.py(), |c, i| { let [a, b] = c.m.edges[i].map(|v| c.m.positions[v as usize]); (a - b).as_dvec3().length() }) }
    fn other_vert<'p>(slf: &Bound<'p, Self>, v: &Bound<'p, PyAny>) -> PyResult<Option<Bound<'p, PyAny>>> {
        let e = slf.as_super().get(); let [a, b] = e.run(slf.py(), |c, i| c.m.edges[i])?; let Ok(o) = v.cast::<BMElem>() else { return Ok(None) }; let o = o.get(); if o.d != 0 || !o.b.is(&e.b) { return Ok(None); } let i = o._i();
        (if i == a as i64 { Some(b) } else if i == b as i64 { Some(a) } else { None }).map(|i| elem(e.b.bind(slf.py()), 0, i)).transpose()
    }
}
#[pymethods]
impl BMFace {
    #[getter] fn verts<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "fv", 0) }
    #[getter] fn edges<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "fe", 1) }
    #[getter] fn loops<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::near(slf.as_super(), "fl", 3) }
    #[getter] fn normal<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, Vector>> { let n = slf.as_super().get().run(slf.py(), |c, i| c.m.face_normal(i))?; vector(slf.py(), n) }
    /// Kept by the geometry.
    #[setter] fn set_normal(_slf: &Bound<'_, Self>, _v: &Bound<'_, PyAny>) {}
    fn calc_center_median<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, Vector>> { let n = slf.as_super().get().run(slf.py(), |c, i| c.m.face_center(i))?; vector(slf.py(), n) }
    fn calc_area(slf: &Bound<'_, Self>) -> PyResult<f64> { slf.as_super().get().run(slf.py(), |c, i| c.m.face_area(i)) }
    #[getter] fn material_index(slf: &Bound<'_, Self>) -> PyResult<i32> { slf.as_super().get().run(slf.py(), |c, i| match c.m.attr("material_index").map(|a| &a.data) { Some(AttrData::Int(v)) => v.get(i).copied().unwrap_or(0), _ => 0 }) }
    #[setter] fn set_material_index(slf: &Bound<'_, Self>, v: i32) -> PyResult<()> { slf.as_super().get().run(slf.py(), |c, i| c.put_int("material_index", 2, i, v, 0)) }
    #[getter] fn smooth(slf: &Bound<'_, Self>) -> PyResult<bool> { Ok(!slf.as_super().get()._flag(slf.py(), "sharp_face")?) }
    #[setter] fn set_smooth(slf: &Bound<'_, Self>, v: &Bound<'_, PyAny>) -> PyResult<()> { let v = !v.is_truthy()?; slf.as_super().get().run(slf.py(), |c, i| c.put("sharp_face", 2, i, v)) }
}
#[pymethods]
impl BMLoop {
    #[getter] fn vert<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::one(slf.as_super(), "lv", 0) }
    #[getter] fn edge<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::one(slf.as_super(), "le", 1) }
    #[getter] fn face<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::one(slf.as_super(), "lf", 2) }
    #[getter] fn link_loop_next<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::one(slf.as_super(), "ln", 3) }
    #[getter] fn link_loop_prev<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::one(slf.as_super(), "lp", 3) }
    #[getter] fn link_loop_radial_next<'p>(slf: &Bound<'p, Self>) -> PyResult<Bound<'p, PyAny>> { BMElem::one(slf.as_super(), "lr", 3) }
}

/// The elements round another one, as they were when asked for.
#[pyclass(frozen, sequence, module = "bmesh.types")] pub struct BMElemSeq { t: Py<PyTuple> }
#[pymethods]
impl BMElemSeq {
    #[new] fn new(items: &Bound<'_, PyAny>) -> PyResult<Self> { Ok(Self { t: PyTuple::new(items.py(), items.try_iter()?.collect::<PyResult<Vec<_>>>()?)?.unbind() }) }
    fn __len__(&self, py: Python<'_>) -> usize { self.t.bind(py).len() }
    fn __getitem__<'p>(&self, py: Python<'p>, k: &Bound<'p, PyAny>) -> PyResult<Bound<'p, PyAny>> {
        let t = self.t.bind(py); if k.is_instance_of::<PySlice>() { return Ok(PyList::new(py, t.as_any().get_item(k)?.cast::<PyTuple>()?.iter())?.into_any()); }
        let i: isize = k.extract()?; let n = t.len() as isize; if i < -n || i >= n { return Err(PyIndexError::new_err(format!("BMElemSeq[index]: index {i} out of range"))); } t.get_item(if i < 0 { i + n } else { i } as usize)
    }
    fn __iter__<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, PyIterator>> { self.t.bind(py).try_iter() }
    fn __contains__(&self, py: Python<'_>, e: &Bound<'_, PyAny>) -> bool { self.t.bind(py).iter().any(|x| x.is(e)) }
    fn index_update(&self, py: Python<'_>) -> PyResult<()> { for (i, e) in self.t.bind(py).iter().enumerate() { e.cast::<BMElem>()?.get().set_index(py, i as i32)?; } Ok(()) }
    fn __repr__(&self, py: Python<'_>) -> String { format!("<BMElemSeq object, {} elements>", self.t.bind(py).len()) }
}

/// A loop's place in a UV map.
#[pyclass(frozen, module = "bmesh.types")] pub struct BMLoopUV { e: Py<BMElem>, n: Arc<str> }
#[pymethods]
impl BMLoopUV {
    #[new] fn new(e: Py<BMElem>, n: &str) -> Self { Self { e, n: n.into() } }
    #[getter] fn uv<'p>(&self, py: Python<'p>) -> PyResult<Bound<'p, Vector>> { BMElem::tied(self.e.bind(py), Some(self.n.clone())) }
    #[setter] fn set_uv(&self, py: Python<'_>, v: &Bound<'_, PyAny>) -> PyResult<()> { let v = mu::floats(v)?; self.e.get().write(py, Some(&self.n), &v) }
    #[getter] fn pin_uv(&self, py: Python<'_>) -> PyResult<bool> { self.e.get()._flag(py, &format!(".pn.{}", self.n)) }
    #[setter] fn set_pin_uv(&self, py: Python<'_>, v: &Bound<'_, PyAny>) -> PyResult<()> { self.e.get()._put(py, &format!(".pn.{}", self.n), v) }
    #[getter] fn select(&self, py: Python<'_>) -> PyResult<bool> { self.e.get().run(py, |c, i| { let f = c.near("lf", i)[0]; c.flag(SELECT[2], f as usize) }) }
    #[setter] fn set_select(&self, _v: &Bound<'_, PyAny>) {}
    #[getter] fn select_edge(&self, py: Python<'_>) -> PyResult<bool> { self.select(py) }
    #[setter] fn set_select_edge(&self, _v: &Bound<'_, PyAny>) {}
}
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { m.add_class::<BMeshBase>()?; m.add_class::<BMElem>()?; m.add_class::<BMVert>()?; m.add_class::<BMEdge>()?; m.add_class::<BMFace>()?; m.add_class::<BMLoop>()?; m.add_class::<BMElemSeq>()?; m.add_class::<BMLoopUV>() }
