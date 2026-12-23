//! What the object operators need inside the document: vertex group tools and copies of modifiers and constraints.
use crate::doc::*;
use crate::mesh::edit;
use pyo3::{exceptions::*, prelude::*};
use rayon::prelude::*;
use std::collections::HashMap;
use xen_core::{DataRef, Mesh, VertWeights, unique_name};

fn get(w: &VertWeights, g: u16) -> Option<f32> { w.iter().find(|x| x.0 == g).map(|x| x.1) }
fn put(w: &mut VertWeights, g: u16, v: Option<f32>) {
    match (w.iter().position(|x| x.0 == g), v) { (Some(p), Some(v)) => w[p].1 = v, (Some(p), None) => { w.remove(p); } (None, Some(v)) => w.push((g, v)), (None, None) => {} }
}

/// `op` over the groups `groups` and the vertices `mask` allows; `args` are the operator's numbers.
/// levels(offset, gain) quantize(steps) invert(assign, remove) normalize() normalize_all(locked...) clean(limit, keep_single)
/// limit(n) smooth(factor, repeat, expand) remove() mirror(weights, flip, all; then the pairs of groups whose names mirror)
#[pyfunction]
#[pyo3(signature = (m, op, groups, args, mask=None))]
fn vgroup_op(m: &Bound<'_, PyAny>, op: &str, groups: Vec<u16>, args: Vec<f64>, mask: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
    let mask: Option<Vec<bool>> = mask.map(crate::mesh::take_bool).transpose()?;
    edit(m, |m| {
        if mask.as_ref().is_some_and(|k| k.len() != m.positions.len()) { return Err(PyValueError::new_err("the mask needs one value a vertex")); }
        if m.weights.len() != m.positions.len() { m.weights.resize(m.positions.len(), Default::default()); }
        let on = |i: usize| mask.as_ref().is_none_or(|k| k[i]);
        let a = |i: usize| args.get(i).copied().unwrap_or(0.0) as f32;
        let each = |m: &mut Mesh, f: &(dyn Fn(Option<f32>) -> Option<f32> + Sync)| m.weights.par_iter_mut().enumerate().for_each(|(i, w)| if on(i) { for &g in &groups { let v = get(w, g); put(w, g, f(v)); } });
        match op {
            "levels" => each(m, &|v| v.map(|v| ((v + a(0)) * a(1)).clamp(0.0, 1.0))),
            "quantize" => { let s = a(0).max(1.0); each(m, &|v| v.map(|v| (v * s + 0.5).floor() / s)) }
            "invert" => each(m, &|v| match v { Some(v) => Some(1.0 - v).filter(|v| *v > 0.0 || args[1] == 0.0), None => (args[0] != 0.0).then_some(1.0) }),
            "clean" => m.weights.par_iter_mut().enumerate().for_each(|(i, w)| if on(i) { let keep = args[1] != 0.0; for &g in &groups { if get(w, g).is_some_and(|v| v <= a(0)) && !(keep && w.len() == 1) { put(w, g, None); } } }),
            "remove" => each(m, &|_| None),
            "normalize" => for &g in &groups {
                let top = m.weights.iter().filter_map(|w| get(w, g)).fold(0.0f32, f32::max);
                if top > 0.0 { for w in &mut m.weights { if let Some(v) = get(w, g) { put(w, g, Some(v / top)); } } }
            },
            "normalize_all" => { let locked: Vec<u16> = args.iter().map(|x| *x as u16).collect(); m.weights.par_iter_mut().for_each(|w| {
                let (mut held, mut free) = (0.0, 0.0); for x in w.iter().filter(|x| groups.contains(&x.0)) { if locked.contains(&x.0) { held += x.1 } else { free += x.1 } }
                if free > 0.0 { let k = (1.0f32 - held).max(0.0) / free; for x in w.iter_mut().filter(|x| groups.contains(&x.0) && !locked.contains(&x.0)) { x.1 = (x.1 * k).min(1.0); } }
            }) }
            "limit" => { let n = (a(0).max(0.0)) as usize; m.weights.par_iter_mut().enumerate().for_each(|(i, w)| if on(i) {
                let mut mine: Vec<(u16, f32)> = w.iter().filter(|x| groups.contains(&x.0)).copied().collect();
                if mine.len() > n { mine.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0))); w.retain(|x| !mine[n..].iter().any(|y| y.0 == x.0)); }
            }) }
            // Each pass mixes a vertex with the mean of its edge neighbours; `expand` draws it toward the higher (or lower) ones.
            "smooth" => {
                let (factor, expand) = (a(0), a(2));
                let mut start = vec![0u32; m.positions.len() + 1]; for e in &m.edges { start[e[0] as usize + 1] += 1; start[e[1] as usize + 1] += 1; }
                for i in 1..start.len() { start[i] += start[i - 1]; }
                let mut near = vec![0u32; m.edges.len() * 2]; let mut at = start.clone();
                for e in &m.edges { for (x, y) in [(e[0], e[1]), (e[1], e[0])] { near[at[x as usize] as usize] = y; at[x as usize] += 1; } }
                for &g in &groups {
                    let mut v: Vec<Option<f32>> = m.weights.iter().map(|w| get(w, g)).collect();
                    for _ in 0..(args[1].max(0.0) as usize).min(10000) {
                        v = (0..v.len()).into_par_iter().map(|i| {
                            let around = &near[start[i] as usize..start[i + 1] as usize];
                            if !on(i) || around.is_empty() { return v[i]; }
                            let w = v[i].unwrap_or(0.0);
                            let (mut sum, mut total) = (0.0, 0.0);
                            for &j in around {
                                let u = v[j as usize].unwrap_or(0.0);
                                let pull = if expand > 0.0 && u < w { expand } else if expand < 0.0 && u > w { -expand } else { 0.0 };
                                sum += (u + (w - u) * pull) * (1.0 - pull); total += 1.0 - pull;
                            }
                            if total <= 0.0 { return v[i]; }
                            let new = w + factor * (sum / total - w);
                            (new > 0.0 || v[i].is_some()).then_some(new.clamp(0.0, 1.0))
                        }).collect();
                    }
                    for (w, v) in m.weights.iter_mut().zip(v) { put(w, g, v); }
                }
            }
            "mirror" => mirror(m, &groups, args[0] != 0.0, args[1] != 0.0, args[2] != 0.0, &args[3..], &on),
            _ => return Err(PyValueError::new_err(format!("unknown vertex group operation '{op}'"))),
        }
        Ok(())
    })
}

/// Each vertex off the mirror plane takes its partner's weights (of `groups`, or all), then the two of a mirrored pair of names change places.
fn mirror(m: &mut Mesh, groups: &[u16], weights: bool, flip: bool, all: bool, pairs: &[f64], on: &(dyn Fn(usize) -> bool + Sync)) {
    const NEAR: f32 = 1e-4;
    let cell = |p: [f32; 3]| p.map(|x| (x / (NEAR * 4.0)).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new(); for (i, p) in m.positions.iter().enumerate() { grid.entry(cell(p.to_array())).or_default().push(i as u32); }
    let partner: Vec<Option<usize>> = m.positions.par_iter().map(|p| {
        if p.x.abs() <= NEAR { return None; }
        let q = [-p.x, p.y, p.z]; let c = cell(q); let mut best: Option<(f32, u32)> = None;
        for dx in -1..2 { for dy in -1..2 { for dz in -1..2 { for &j in grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]).map(|v| &v[..]).unwrap_or(&[]) {
            let d = m.positions[j as usize].distance(q.into()); if d <= NEAR && best.is_none_or(|b| (d, j) < b) { best = Some((d, j)); }
        } } } }
        best.map(|b| b.1 as usize)
    }).collect();
    let mut swap: HashMap<u16, u16> = pairs.as_chunks::<2>().0.iter().map(|p| (p[0] as u16, p[1] as u16)).collect();
    if !all { swap.retain(|a, b| groups.contains(a) || groups.contains(b)); }
    let old = m.weights.clone();
    m.weights.par_iter_mut().enumerate().for_each(|(i, w)| {
        let Some(j) = partner[i].filter(|_| on(i)) else { return };
        if weights { if all { w.clone_from(&old[j]); } else { for &g in groups { put(w, g, get(&old[j], g)); } } }
        if flip { for x in w.iter_mut() { if let Some(&t) = swap.get(&x.0) { x.0 = t; } } }
    });
}

/// A copy of group `i` under a new name, at the end.
#[pyfunction] fn vgroup_copy(m: &Bound<'_, PyAny>, i: usize) -> PyResult<usize> {
    edit(m, |m| { let old = m.vertex_groups.get(i).ok_or_else(|| PyIndexError::new_err("no such vertex group"))?;
        let stem = old.rsplit_once('.').filter(|x| !x.1.is_empty() && x.1.bytes().all(|b| b.is_ascii_digit())).map_or(old.as_str(), |x| x.0);
        let base = if stem.ends_with("_copy") { stem.to_string() } else { format!("{old}_copy") }; let n = unique_name(&base, |s| m.vertex_groups.iter().any(|g| g == s)); m.vertex_groups.push(n);
        let new = (m.vertex_groups.len() - 1) as u16; for w in &mut m.weights { if let Some(v) = get(w, i as u16) { w.push((new, v)); } } Ok(new as usize) })
}
/// Puts the groups into the given order (a permutation of their indices).
#[pyfunction] fn vgroup_order(m: &Bound<'_, PyAny>, order: Vec<usize>) -> PyResult<()> {
    edit(m, |m| { let mut seen = vec![false; m.vertex_groups.len()]; for &i in &order { if i >= seen.len() || std::mem::replace(&mut seen[i], true) { return Err(PyValueError::new_err("not a permutation of the groups")); } } if order.len() != seen.len() { return Err(PyValueError::new_err("not a permutation of the groups")); }
        let mut to = vec![0u16; order.len()]; for (new, &old) in order.iter().enumerate() { to[old] = new as u16; }
        m.vertex_groups = order.iter().map(|&i| m.vertex_groups[i].clone()).collect(); for w in &mut m.weights { for x in w.iter_mut() { x.0 = to[x.0 as usize]; } } Ok(()) })
}

/// Puts the shape keys into the given order (a permutation of their indices); relative keys follow theirs. The first key's points become the mesh's.
#[pyfunction] fn key_order(m: &Bound<'_, PyAny>, order: Vec<usize>) -> PyResult<()> {
    edit(m, |m| {
        let k = m.shape_keys.as_mut().ok_or_else(|| PyRuntimeError::new_err("the mesh has no shape keys"))?;
        let mut to = vec![usize::MAX; k.keys.len()]; for (new, &old) in order.iter().enumerate() { if to.get(old) != Some(&usize::MAX) { return Err(PyValueError::new_err("not a permutation of the shape keys")); } to[old] = new; }
        if order.len() != to.len() { return Err(PyValueError::new_err("not a permutation of the shape keys")); }
        k.keys = order.iter().map(|&i| k.keys[i].clone()).collect(); for x in &mut k.keys { x.relative_to = to.get(x.relative_to).copied().unwrap_or(0); }
        if let Some(first) = k.keys.first() { m.positions.clone_from(&first.positions); }
        Ok(())
    })
}

/// Takes the per-element layers of `from` (the same mesh after a data transfer), keeping points and shape keys.
#[pyfunction] fn mesh_take_layers(m: &Bound<'_, PyAny>, from: &Bound<'_, PyAny>) -> PyResult<()> {
    let f = crate::mesh::get(from)?;
    edit(m, |m| { if m.positions.len() != f.positions.len() || m.corners_len() != f.corners_len() || m.edges.len() != f.edges.len() { return Err(PyValueError::new_err("the layers are of a mesh with other elements")); }
        m.attributes = f.attributes.clone(); m.vertex_groups = f.vertex_groups.clone(); m.weights = f.weights.clone(); m.uv_maps = f.uv_maps.clone(); Ok(()) })
}

fn oid(s: &Bound<'_, Struct>) -> PyResult<xen_core::Id<xen_core::Object>> { match s.get().id { Some(DataRef::Object(i)) => Ok(i), _ => Err(PyTypeError::new_err("expected an object")) } }
/// Copies one modifier of `src` to the end of `dst`'s stack (they may be the same object); returns the copy's name.
#[pyfunction] fn modifier_clone(src: &Bound<'_, Struct>, name: &str, dst: &Bound<'_, Struct>) -> PyResult<String> {
    let (a, b) = (oid(src)?, oid(dst)?); let mut st = src.get().doc.get().write(); src.get().check(&st)?; dst.get().check(&st)?;
    let mut x = st.doc.objects.get(a).and_then(|o| o.modifiers.iter().find(|m| m.name == name)).ok_or_else(|| PyKeyError::new_err(format!("no modifier '{name}'")))?.clone();
    let o = st.doc.objects.get_mut(b).ok_or_else(|| PyReferenceError::new_err("this data has been removed"))?;
    x.name = unique_name(name, |s| o.modifiers.iter().any(|m| m.name == s)); let n = x.name.clone(); o.modifiers.push(x); Ok(n)
}
/// The same for a constraint.
#[pyfunction] fn constraint_clone(src: &Bound<'_, Struct>, name: &str, dst: &Bound<'_, Struct>) -> PyResult<String> {
    let (a, b) = (oid(src)?, oid(dst)?); let mut st = src.get().doc.get().write(); src.get().check(&st)?; dst.get().check(&st)?;
    let mut x = st.doc.objects.get(a).and_then(|o| o.constraints.iter().find(|m| m.name == name)).ok_or_else(|| PyKeyError::new_err(format!("no constraint '{name}'")))?.clone();
    let o = st.doc.objects.get_mut(b).ok_or_else(|| PyReferenceError::new_err("this data has been removed"))?;
    x.name = unique_name(name, |s| o.constraints.iter().any(|m| m.name == s)); let n = x.name.clone(); o.constraints.push(x); Ok(n)
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    for f in [wrap_pyfunction!(vgroup_op, m)?, wrap_pyfunction!(vgroup_copy, m)?, wrap_pyfunction!(vgroup_order, m)?, wrap_pyfunction!(modifier_clone, m)?, wrap_pyfunction!(key_order, m)?, wrap_pyfunction!(mesh_take_layers, m)?, wrap_pyfunction!(constraint_clone, m)?] { m.add_function(f)?; }
    Ok(())
}
