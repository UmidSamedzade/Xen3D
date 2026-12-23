//! Animation beyond the curves of actions: F-curve modifiers, NLA tracks and strips, their own curves, key details, curves of drivers, and work over many keys or frames at once.
use crate::doc::*;
use pyo3::{exceptions::*, prelude::*, types::*};
use xen_core::*;

/// Which F-curve: number in an action, a driver, or a strip's own (path to the strip, then the number).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum At { Action(usize), Driver(usize), Strip(Vec<usize>, usize) }
/// Places of this file, as `Loc::Anim`. A strip's path is its track, then its number, then numbers inside metas.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place { Track(usize), Strip(Vec<usize>), Curve(At), Key(At, usize), Mod(At, usize), Point(At, usize, usize) }

fn gone() -> PyErr { PyReferenceError::new_err("this data has been removed") }
/// ("track", t) ("strip", t, i ...) ("scurve", t, i ..., n) ("skey", t, i ..., n, k) ("dkey", d, k) ("fmod", "fc" | "drv", n, m) ("fmod", "scurve", t, i ..., n, m) ("fpoint", the same ..., p)
pub fn place(t: &Bound<'_, PyTuple>) -> PyResult<Option<Loc>> {
    let k: String = t.get_item(0)?.extract()?; let nums = |from: usize| -> PyResult<Vec<usize>> { (from..t.len()).map(|i| t.get_item(i)?.extract()).collect() }; let short = || PyValueError::new_err(format!("location '{k}' is too short"));
    let strip = |v: &mut Vec<usize>, n: usize| -> PyResult<Vec<usize>> { if v.len() < n + 2 { return Err(short()); } Ok(v.split_off(v.len() - n)) };
    Ok(Some(Loc::Anim(match k.as_str() {
        "track" => Place::Track(t.get_item(1)?.extract()?), "strip" => Place::Strip(nums(1)?),
        "scurve" => { let mut v = nums(1)?; let n = strip(&mut v, 1)?; Place::Curve(At::Strip(v, n[0])) } "skey" => { let mut v = nums(1)?; let n = strip(&mut v, 2)?; Place::Key(At::Strip(v, n[0]), n[1]) }
        "dkey" => Place::Key(At::Driver(t.get_item(1)?.extract()?), t.get_item(2)?.extract()?),
        "fmod" | "fpoint" => {
            let of: String = t.get_item(1)?.extract()?; let mut v = nums(2)?; let tail = if k == "fmod" { 1 } else { 2 }; if v.len() < tail + 1 { return Err(short()); } let end = v.split_off(v.len() - tail);
            let at = match of.as_str() { "fc" => At::Action(v[0]), "drv" => At::Driver(v[0]), _ => { let n = strip(&mut v, 1)?; At::Strip(v, n[0]) } }; if k == "fmod" { Place::Mod(at, end[0]) } else { Place::Point(at, end[0], end[1]) }
        }
        _ => return Ok(None),
    })))
}

pub fn strip<'a>(a: &'a AnimData, p: &[usize]) -> Option<&'a NlaStrip> { let mut l = &a.nla.get(*p.first()?)?.strips; let (last, up) = p[1..].split_last()?; for i in up { l = &l.get(*i)?.strips; } l.get(*last) }
fn strips<'a>(a: &'a mut AnimData, p: &[usize]) -> Option<&'a mut Vec<NlaStrip>> { let mut l = &mut a.nla.get_mut(*p.first()?)?.strips; for i in &p[1..] { l = &mut l.get_mut(*i)?.strips; } Some(l) }
fn strip_mut<'a>(a: &'a mut AnimData, p: &[usize]) -> Option<&'a mut NlaStrip> { let (last, up) = p.split_last()?; if up.is_empty() { return None; } strips(a, up)?.get_mut(*last) }
/// A driver's curve in the shape of any other.
fn of_driver(d: &Driver) -> FCurve {
    let mut modifiers = d.modifiers.clone(); if !d.polynomial.is_empty() { let mut m = new_modifier("GENERATOR"); m.props.set_raw("coefficients", PropValue::Floats(d.polynomial.iter().map(|x| *x as f64).collect())); m.props.set_raw("poly_order", (d.polynomial.len() - 1) as i64); modifiers.insert(0, m); }
    FCurve { data_path: d.data_path.clone(), array_index: d.array_index, extrapolation: d.extrapolation.clone(), mute: d.mute, keys: d.keys.clone(), modifiers, ..Default::default() }
}
fn new_modifier(kind: &str) -> FModifier { FModifier { kind: kind.into(), mute: false, props: PropBag::new(format!("types/FModifier_{kind}")), points: vec![] } }
/// `cycles` becomes the modifier it stands for, so that it can be changed.
fn spell_out(c: &mut FCurve) { if c.cycles { c.cycles = false; if c.modifiers.first().is_none_or(|m| m.kind != "CYCLES") { c.modifiers.insert(0, new_modifier("CYCLES")); } } }
pub fn curve(d: &Document, id: Option<DataRef>, at: &At) -> Option<FCurve> {
    let mut c = match at { At::Action(i) => action(d, id)?.curves.get(*i)?.clone(), At::Driver(i) => of_driver(anim_ref(d, id)?.drivers.get(*i)?), At::Strip(p, i) => strip(anim_ref(d, id)?, p)?.curves.get(*i)?.clone() }; spell_out(&mut c); Some(c)
}
pub fn with_curve<T>(d: &mut Document, id: Option<DataRef>, at: &At, f: impl FnOnce(&mut FCurve) -> PyResult<T>) -> PyResult<T> {
    match at {
        At::Action(i) => { let c = action_mut(d, id).and_then(|a| a.curves.get_mut(*i)).ok_or_else(gone)?; spell_out(c); f(c) } At::Strip(p, i) => f(anim_mut(d, id).and_then(|a| strip_mut(a, p)).and_then(|s| s.curves.get_mut(*i)).ok_or_else(gone)?),
        At::Driver(i) => { let x = anim_mut(d, id).and_then(|a| a.drivers.get_mut(*i)).ok_or_else(gone)?; let mut c = of_driver(x); let r = f(&mut c)?; x.polynomial.clear(); x.data_path = c.data_path; x.array_index = c.array_index; x.extrapolation = c.extrapolation; x.mute = c.mute; x.keys = c.keys; x.modifiers = c.modifiers; Ok(r) }
    }
}
pub fn at_of(l: &Loc) -> Option<At> { Some(match l { Loc::FCurve(i) => At::Action(*i), Loc::Driver(i) => At::Driver(*i), Loc::Anim(Place::Curve(a)) => a.clone(), _ => return None }) }
fn s(x: &str) -> PropValue { x.into() }
fn pair(a: [f32; 2]) -> PropValue { PropValue::Floats(a.iter().map(|x| *x as f64).collect()) }
/// The two keys that a new driver's curve has.
pub fn plain_line() -> Vec<Keyframe> { [0.0f32, 1.0].map(|v| Keyframe { frame: v, value: v, handle_left: [v - 1.0 / 3.0; 2], handle_right: [v + 1.0 / 3.0; 2], more: KeyMore { select: 7, ..Default::default() }, ..Default::default() }).into() }
const KEY_KINDS: [&str; 6] = ["KEYFRAME", "BREAKDOWN", "MOVING_HOLD", "EXTREME", "JITTER", "GENERATED"];

pub fn curve_field(f: &FCurve, n: &str) -> Option<PropValue> {
    Some(match n { "data_path" => s(&f.data_path), "array_index" => PropValue::Int(f.array_index as i64), "group" => s(&f.group), "slot" => s(&f.slot), "extrapolation" => s(&f.extrapolation), "auto_smoothing" => s(&f.auto_smoothing), "mute" => f.mute.into(), "cycles" => f.cycles.into(), "count" => PropValue::Int(f.keys.len() as i64), n => return f.ui.get(n).cloned() })
}
pub fn set_curve_field(f: &mut FCurve, n: &str, v: &PropValue) {
    let text = || v.as_str().unwrap_or("").to_string(); let flag = v.as_bool().unwrap_or(false);
    match n { "data_path" => f.data_path = text(), "array_index" => f.array_index = v.as_i64().unwrap_or(0) as u32, "group" => f.group = text(), "slot" => f.slot = text(), "extrapolation" => f.extrapolation = text(), "auto_smoothing" => f.auto_smoothing = text(), "mute" => f.mute = flag, "cycles" => f.cycles = flag, n => { f.ui.insert(n.into(), v.clone()); } }
}
pub fn key_field(k: &Keyframe, n: &str) -> Option<PropValue> {
    let m = &k.more; let on = |b: u8| (m.select & b != 0).into();
    Some(match n { "co" | "co_ui" => pair([k.frame, k.value]), "handle_left" => pair(k.handle_left), "handle_right" => pair(k.handle_right), "interpolation" => s(&k.interpolation), "easing" => s(&k.easing), "handle_left_type" => s(&k.handle_left_type), "handle_right_type" => s(&k.handle_right_type),
        "back" => m.back.into(), "amplitude" => m.amplitude.into(), "period" => m.period.into(), "type" => s(KEY_KINDS[(m.kind as usize).min(5)]), "select_left_handle" => on(1), "select_control_point" => on(2), "select_right_handle" => on(4), _ => return None })
}
pub fn set_key_field(k: &mut Keyframe, n: &str, v: &PropValue) -> bool {
    let two = || { let f = v.as_floats().unwrap_or(&[]); [f.first(), f.get(1)].map(|x| x.copied().unwrap_or(0.0) as f32) }; let text = || v.as_str().unwrap_or("").to_string(); let num = v.as_f64().unwrap_or(0.0) as f32; let m = &mut k.more; let mut on = |b: u8| if v.as_bool() == Some(true) { m.select |= b } else { m.select &= !b };
    match n {
        "co" => [k.frame, k.value] = two(), "co_ui" => { let [x, y] = two(); let (dx, dy) = (x - k.frame, y - k.value); (k.frame, k.value) = (x, y); for h in [&mut k.handle_left, &mut k.handle_right] { h[0] += dx; h[1] += dy; } }
        "handle_left" => k.handle_left = two(), "handle_right" => k.handle_right = two(), "interpolation" => k.interpolation = text(), "easing" => k.easing = text(), "handle_left_type" => k.handle_left_type = text(), "handle_right_type" => k.handle_right_type = text(),
        "back" => m.back = num, "amplitude" => m.amplitude = num, "period" => m.period = num, "type" => m.kind = KEY_KINDS.iter().position(|x| Some(*x) == v.as_str()).unwrap_or(0) as u8, "select_left_handle" => on(1), "select_control_point" => on(2), "select_right_handle" => on(4), _ => return false,
    } true
}

pub fn field(d: &Document, id: Option<DataRef>, p: &Place, n: &str) -> Option<PropValue> {
    match p {
        Place::Track(i) => { let t = anim_ref(d, id)?.nla.get(*i)?; Some(match n { "name" => s(&t.name), "mute" => t.mute.into(), "is_solo" => t.solo.into(), "count" => PropValue::Int(t.strips.len() as i64), n => return t.ui.get(n).cloned() }) }
        Place::Strip(p) => {
            let x = strip(anim_ref(d, id)?, p)?;
            Some(match n { "name" => s(&x.name), "type" => s(&x.kind), "action" => x.action.filter(|a| d.actions.contains(*a)).map(|a| PropValue::Ref(DataRef::Action(a))).unwrap_or_default(), "slot" => s(&x.slot), "frame_start" => x.frame_start.into(), "frame_end" => x.frame_end.into(), "action_frame_start" => x.action_start.into(), "action_frame_end" => x.action_end.into(), "mute" => x.mute.into(), "count" => PropValue::Int(x.strips.len() as i64), "curves" => PropValue::Int(x.curves.len() as i64), _ => return x.props.get(n).cloned() })
        }
        Place::Curve(a) => curve_field(&curve(d, id, a)?, n), Place::Key(a, k) => key_field(curve(d, id, a)?.keys.get(*k)?, n),
        Place::Mod(a, i) => { let c = curve(d, id, a)?; let m = c.modifiers.get(*i)?; Some(match n { "type" => s(&m.kind), "mute" => m.mute.into(), "is_valid" => (xen_anim::fmod::is_valid(&m.kind, *i) && xen_anim::fmod::unsupported(std::slice::from_ref(m)).is_none()).into(), "points" => PropValue::Floats(m.points.iter().flatten().map(|x| *x as f64).collect()), _ => return m.props.get(n).cloned() }) }
        Place::Point(a, i, k) => { let c = curve(d, id, a)?; let p = c.modifiers.get(*i)?.points.get(*k)?; Some(p[match n { "frame" => 0, "min" => 1, "max" => 2, _ => return None }].into()) }
    }
}
/// Ok(false): there is no such thing to set.
pub fn set_field(d: &mut Document, id: Option<DataRef>, p: &Place, n: &str, v: &PropValue) -> Result<bool, String> {
    let gone = || "this data has been removed".to_string(); let text = || v.as_str().unwrap_or("").to_string(); let (flag, num) = (v.as_bool().unwrap_or(false), v.as_f64().unwrap_or(0.0) as f32); let py = |e: PyErr| e.to_string();
    match p {
        Place::Track(i) => { let t = anim_mut(d, id).and_then(|a| a.nla.get_mut(*i)).ok_or_else(gone)?; match n { "name" => t.name = text(), "mute" => t.mute = flag, "is_solo" => t.solo = flag, n => { t.ui.insert(n.into(), v.clone()); } } }
        Place::Strip(p) => {
            let x = anim_mut(d, id).and_then(|a| strip_mut(a, p)).ok_or_else(gone)?;
            match n { "name" => x.name = text(), "type" => x.kind = text(), "action" => x.action = match v.as_ref() { Some(DataRef::Action(a)) => Some(a), _ => None }, "slot" => x.slot = text(), "frame_start" => x.frame_start = num, "frame_end" => x.frame_end = num, "action_frame_start" => x.action_start = num, "action_frame_end" => x.action_end = num, "mute" => x.mute = flag, _ => x.props.set_raw(n, v.clone()) }
        }
        Place::Curve(a) => with_curve(d, id, a, |c| { set_curve_field(c, n, v); Ok(()) }).map_err(py)?, Place::Key(a, k) => return with_curve(d, id, a, |c| Ok(set_key_field(c.keys.get_mut(*k).ok_or_else(self::gone)?, n, v))).map_err(py),
        Place::Mod(a, i) => with_curve(d, id, a, |c| { let m = c.modifiers.get_mut(*i).ok_or_else(self::gone)?; match n { "mute" => m.mute = flag, "points" => { m.points = v.as_floats().unwrap_or(&[]).as_chunks::<3>().0.iter().map(|p| p.map(|x| x as f32)).collect(); m.points.sort_by(|a, b| a[0].total_cmp(&b[0])); } _ => m.props.set_raw(n, v.clone()) } xen_anim::recalc_handles(c); Ok(()) }).map_err(py)?,
        Place::Point(a, i, k) => { let j = match n { "frame" => 0, "min" => 1, "max" => 2, _ => return Ok(false) }; with_curve(d, id, a, |c| { c.modifiers.get_mut(*i).and_then(|m| m.points.get_mut(*k)).ok_or_else(self::gone)?[j] = num; Ok(()) }).map_err(py)? }
    } Ok(true)
}

fn read<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&Document, Option<DataRef>, &Loc) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let st = s.doc.get().read(); s.check(&st)?; f(&st.doc, s.id, &s.location()) }
fn write<T>(s: &Bound<'_, Struct>, f: impl FnOnce(&mut Document, Option<DataRef>, &Loc) -> PyResult<T>) -> PyResult<T> { let s = s.get(); let loc = s.location(); let mut st = s.doc.get().write(); s.check(&st)?; f(&mut st.doc, s.id, &loc) }
fn at(l: &Loc) -> PyResult<At> { at_of(l).ok_or_else(|| PyTypeError::new_err("expected an F-Curve")) }

/// The location of a curve, key or modifier as it is now, in the form `Struct` takes.
#[pyfunction] fn place_of<'p>(py: Python<'p>, s: &Bound<'p, Struct>) -> PyResult<Bound<'p, PyTuple>> {
    let l = s.get().location(); let mut v: Vec<Bound<'p, PyAny>> = vec![]; let word = |v: &mut Vec<Bound<'p, PyAny>>, w: &str| v.push(PyString::new(py, w).into_any()); let nums = |v: &mut Vec<Bound<'p, PyAny>>, n: &[usize]| -> PyResult<()> { for i in n { v.push(i.into_pyobject(py)?.into_any()); } Ok(()) };
    let of = |a: &At| match a { At::Action(i) => ("fc", vec![*i]), At::Driver(i) => ("drv", vec![*i]), At::Strip(p, i) => ("scurve", [&p[..], &[*i]].concat()) };
    match &l {
        Loc::FCurve(i) => { word(&mut v, "fc"); nums(&mut v, &[*i])?; } Loc::Driver(i) => { word(&mut v, "drv"); nums(&mut v, &[*i])?; } Loc::Key(i, k) => { word(&mut v, "kp"); nums(&mut v, &[*i, *k])?; }
        Loc::Anim(Place::Track(i)) => { word(&mut v, "track"); nums(&mut v, &[*i])?; } Loc::Anim(Place::Strip(p)) => { word(&mut v, "strip"); nums(&mut v, p)?; } Loc::Anim(Place::Curve(a)) => { let (w, n) = of(a); word(&mut v, w); nums(&mut v, &n)?; }
        Loc::Anim(Place::Key(a, k)) => { let (w, n) = of(a); word(&mut v, match w { "fc" => "kp", "drv" => "dkey", _ => "skey" }); nums(&mut v, &n)?; nums(&mut v, &[*k])?; }
        Loc::Anim(Place::Mod(a, m)) => { let (w, n) = of(a); word(&mut v, "fmod"); word(&mut v, w); nums(&mut v, &n)?; nums(&mut v, &[*m])?; } Loc::Anim(Place::Point(a, m, k)) => { let (w, n) = of(a); word(&mut v, "fpoint"); word(&mut v, w); nums(&mut v, &n)?; nums(&mut v, &[*m, *k])?; }
        _ => return Err(PyTypeError::new_err("expected a part of an animation")),
    }
    PyTuple::new(py, v)
}
/// Number of the curve of an action for a property.
#[pyfunction] fn curve_find(a: &Bound<'_, Struct>, path: &str, index: u32, slot: &str) -> PyResult<Option<usize>> { read(a, |d, id, _| Ok(action(d, id).ok_or_else(gone)?.curves.iter().position(|c| c.array_index == index && c.data_path == path && c.slot == slot))) }
/// Sets many keys on many curves of an action: (path, index, group, values), all at the same `frames`. What baking uses.
#[pyfunction] fn keys_bake(a: &Bound<'_, Struct>, slot: &str, frames: Vec<f32>, curves: Vec<(String, u32, String, Vec<f32>)>, interpolation: &str) -> PyResult<()> {
    if let Some(c) = curves.iter().find(|c| c.3.len() != frames.len()) { return Err(PyValueError::new_err(format!("{}: {} values for {} frames", c.0, c.3.len(), frames.len()))); }
    write(a, |d, id, _| {
        let l = &mut action_mut(d, id).ok_or_else(gone)?.curves; let mut at: std::collections::HashMap<(String, u32), usize> = l.iter().enumerate().filter(|c| c.1.slot == slot).map(|(i, c)| ((c.data_path.clone(), c.array_index), i)).collect();
        for (path, index, group, v) in curves {
            let i = *at.entry((path.clone(), index)).or_insert_with(|| { l.push(FCurve { data_path: path, array_index: index, group, slot: slot.into(), ..Default::default() }); l.len() - 1 }); let c = &mut l[i];
            let new = frames.iter().zip(v).map(|(t, v)| Keyframe { frame: *t, value: v, handle_left: [t - 1.0, v], handle_right: [t + 1.0, v], interpolation: interpolation.into(), ..Default::default() });
            // Keys already there give way to new ones on their frame.
            let mut sorted = frames.clone(); sorted.sort_by(f32::total_cmp); c.keys.retain(|k| { let i = sorted.partition_point(|t| *t < k.frame - 0.01); sorted.get(i).is_none_or(|t| (t - k.frame).abs() > 0.01) }); c.keys.extend(new); c.keys.sort_by(|a, b| a.frame.total_cmp(&b.frame)); xen_anim::recalc_handles(c);
        }
        Ok(())
    })
}
type Mark = (String, i32, bool, Option<i64>);
/// The scene's timeline markers; given ones replace them.
#[pyfunction]
#[pyo3(signature = (s, set=None))]
fn markers(s: &Bound<'_, Struct>, set: Option<Vec<Mark>>) -> PyResult<Vec<Mark>> {
    if let Some(v) = set { let mut l = vec![]; for (name, frame, select, c) in v { l.push(Marker { name, frame, select, camera: match c.map(data_ref).transpose()? { None => None, Some(DataRef::Object(i)) => Some(i), _ => return Err(PyTypeError::new_err("a marker's camera must be an object")) } }); } return write(s, |d, _, _| { d.scene.markers = l; Ok(vec![]) }); }
    read(s, |d, _, _| Ok(d.scene.markers.iter().map(|m| (m.name.clone(), m.frame, m.select, m.camera.filter(|c| d.objects.contains(*c)).map(|c| handle(DataRef::Object(c))))).collect()))
}
/// Makes the camera that the markers choose for the current frame the scene's.
#[pyfunction] fn marker_camera(s: &Bound<'_, Struct>) -> PyResult<()> { if read(s, |d, _, _| Ok(d.scene.markers.iter().all(|m| m.camera.is_none())))? { return Ok(()); } write(s, |d, _, _| { if let Some(c) = d.scene.marker_camera(d.scene.frame).filter(|c| d.objects.contains(*c)) { d.scene.camera = Some(c); } Ok(()) }) }

/// Modifiers of a curve by kind, after adding one or removing one.
#[pyfunction]
#[pyo3(signature = (c, add=None, remove=None))]
fn fmodifiers(c: &Bound<'_, Struct>, add: Option<&str>, remove: Option<usize>) -> PyResult<Vec<String>> {
    if add.is_none() && remove.is_none() { return read(c, |d, id, l| Ok(curve(d, id, &at(l)?).ok_or_else(gone)?.modifiers.iter().map(|m| m.kind.clone()).collect())); }
    write(c, |d, id, l| with_curve(d, id, &at(l)?, |c| {
        if let Some(k) = add { if schema::type_def(&format!("types/FModifier_{k}")).is_none() { return Err(PyTypeError::new_err(format!("no F-Curve modifier type '{k}'"))); } c.modifiers.push(new_modifier(k)); } if let Some(i) = remove { if i < c.modifiers.len() { c.modifiers.remove(i); } }
        xen_anim::recalc_handles(c); Ok(c.modifiers.iter().map(|m| m.kind.clone()).collect())
    }))
}
/// frame, value, handles (4), interpolation, easing, handle types (2), selection, kind, back, amplitude, period
type Key = ((f32, f32), (f32, f32), (f32, f32), String, String, String, String, u8, u8, (f32, f32, f32));
fn key_out(k: &Keyframe) -> Key { let m = &k.more; ((k.frame, k.value), k.handle_left.into(), k.handle_right.into(), k.interpolation.clone(), k.easing.clone(), k.handle_left_type.clone(), k.handle_right_type.clone(), m.select, m.kind, (m.back, m.amplitude, m.period)) }
fn key_in(k: Key) -> Keyframe { Keyframe { frame: k.0.0, value: k.0.1, handle_left: k.1.into(), handle_right: k.2.into(), interpolation: k.3, easing: k.4, handle_left_type: k.5, handle_right_type: k.6, more: KeyMore { select: k.7, kind: k.8, back: k.9.0, amplitude: k.9.1, period: k.9.2 } } }
/// All keys of a curve at once; given ones replace them, sorted and with their handles laid when `update`.
#[pyfunction]
#[pyo3(signature = (c, set=None, update=true))]
fn curve_keys(c: &Bound<'_, Struct>, set: Option<Vec<Key>>, update: bool) -> PyResult<Vec<Key>> {
    let Some(k) = set else { return read(c, |d, id, l| Ok(curve(d, id, &at(l)?).ok_or_else(gone)?.keys.iter().map(key_out).collect())) };
    write(c, |d, id, l| with_curve(d, id, &at(l)?, |c| { c.keys = k.into_iter().map(key_in).collect(); if update { c.keys.sort_by(|a, b| a.frame.total_cmp(&b.frame)); xen_anim::recalc_handles(c); } Ok(vec![]) }))
}
/// Values of a curve at many frames, on request without its modifiers.
#[pyfunction]
#[pyo3(signature = (c, frames, keys_only=false))]
fn curve_sample(c: &Bound<'_, Struct>, frames: Vec<f64>, keys_only: bool) -> PyResult<Vec<f64>> { read(c, |d, id, l| { let mut c = curve(d, id, &at(l)?).ok_or_else(gone)?.clone(); if keys_only { c.modifiers.clear(); c.cycles = false; } Ok(frames.iter().map(|t| xen_anim::fcurve::eval_fcurve_at(&c, *t)).collect()) }) }
/// Drivers whose expression only Python can work out, with their variables' values at `frame`. `own`: names that the user defined.
#[pyfunction] fn driver_inputs(any: &Bound<'_, Struct>, own: std::collections::HashSet<String>, frame: f32) -> PyResult<Vec<(Option<i64>, usize, Vec<(String, f64)>)>> {
    let s = any.get(); let st = s.doc.get().read(); let surfaces = xen_eval::Surfaces::default(); let mut ev = xen_anim::Evaluator::new(&st.doc, frame).lenient(true).with_geometry(&surfaces);
    Ok(xen_anim::graph::python_drivers(&mut ev, &|n| own.contains(n)).map_err(err)?.into_iter().map(|(r, i, v)| ((r != DataRef::Scene).then(|| crate::doc::handle(r)), i, v)).collect())
}
/// Whether anything in the document has drivers.
#[pyfunction] fn has_drivers(d: &Bound<'_, Doc>) -> bool { xen_anim::graph::has_drivers(&d.get().read().doc) }
/// The values that Python made of them.
#[pyfunction] fn driver_given(any: &Bound<'_, Struct>, values: Vec<(Option<i64>, usize, Option<f64>)>) -> PyResult<()> {
    write(any, |d, _, _| {
        let old: Vec<DataRef> = xen_anim::graph::everything(d).into_iter().filter(|r| anim_ref(d, Some(*r)).is_some_and(|a| a.drivers.iter().any(|x| x.given.is_some()))).collect(); for r in old { if let Some(a) = anim_mut(d, Some(r)) { for x in &mut a.drivers { x.given = None; } } }
        for (h, i, v) in values { let r = h.map(data_ref).transpose()?; if let Some(x) = anim_mut(d, r).and_then(|a| a.drivers.get_mut(i)) { x.given = v; } } Ok(()) })
}
/// Where objects and bones are, and what properties are worth, at many frames, without changing the document: frames are worked out side by side on all cores.
/// `items` are (object, name, what): "world" and "basis" for objects, "pose", "basis" and "local" (the basis that constraints and IK amount to) for the bone `name`,
/// "value" for the property whose path is `name`. Gives 16 floats (f64, row by row; the first alone counts for a value) for each item of each frame, and what went wrong.
#[pyfunction] fn matrices_over<'py>(py: Python<'py>, any: &Bound<'py, Struct>, items: Vec<(i64, String, String)>, frames: Vec<f32>) -> PyResult<(Bound<'py, PyBytes>, Vec<String>)> {
    use rayon::prelude::*;
    let items = items.into_iter().map(|(h, n, w)| match data_ref(h)? { DataRef::Object(i) => Ok((i, n, w)), _ => Err(PyTypeError::new_err("expected objects")) }).collect::<PyResult<Vec<_>>>()?;
    let s = any.get(); let owner = s.doc.get(); let done: Result<Vec<(Vec<f64>, Vec<String>)>> = py.detach(|| { let st = owner.read(); let doc = &st.doc; let plans = Default::default(); frames.par_iter().map(|t| {
        let surfaces = xen_eval::Surfaces::default(); let mut ev = xen_anim::Evaluator::new(doc, *t).lenient(true).with_geometry(&surfaces).sharing(&plans); let mut v = Vec::with_capacity(items.len() * 16);
        for (o, n, w) in &items {
            if w == "value" { v.push(ev.property(Some(DataRef::Object(*o)), n)?); v.extend([0.0; 15]); continue; }
            let m = if n.is_empty() { if w == "basis" { ev.basis(*o)? } else { ev.world(*o)? } } else { let i = ev.bone_index(*o, n)?; match w.as_str() { "basis" => ev.bone_basis(*o, i)?, "local" => ev.bone_local(*o, i)?, _ => ev.bone(*o, i)? } }; v.extend(m.transpose().to_cols_array());
        } Ok((v, ev.report.problems.clone()))
    }).collect() });
    let done = done.map_err(err)?; let mut said: Vec<String> = vec![]; for p in done.iter().flat_map(|x| &x.1) { if !said.contains(p) { said.push(p.clone()); } }
    let n: usize = done.iter().map(|x| x.0.len() * 8).sum(); let b = PyBytes::new_with(py, n, |out| { for (x, o) in done.iter().flat_map(|x| &x.0).zip(out.chunks_exact_mut(8)) { o.copy_from_slice(&x.to_le_bytes()); } Ok(()) })?; Ok((b, said))
}
/// Gives a bone all settings of another but its name, place and parent; `collections` too unless false.
#[pyfunction]
#[pyo3(signature = (a, name, from_, collections=true))]
fn bone_like(a: &Bound<'_, Struct>, name: &str, from_: &str, collections: bool) -> PyResult<()> { write(a, |d, id, _| {
    let Some(DataRef::Armature(i)) = id else { return Err(PyTypeError::new_err("expected an armature")) }; let l = &mut d.armatures.get_mut(i).ok_or_else(gone)?.bones; let s = l.iter().find(|b| b.name == from_).ok_or_else(gone)?.clone(); let b = l.iter_mut().find(|b| b.name == name).ok_or_else(gone)?;
    let keep = std::mem::take(&mut b.collections); *b = Bone { name: std::mem::take(&mut b.name), parent: b.parent.take(), use_connect: b.use_connect, head: b.head, tail: b.tail, roll: b.roll, ..s }; if !collections { b.collections = keep; } Ok(())
}) }
/// Keeps only these bones of an armature.
#[pyfunction] fn bones_keep(a: &Bound<'_, Struct>, names: std::collections::HashSet<String>) -> PyResult<()> { write(a, |d, id, _| {
    let Some(DataRef::Armature(i)) = id else { return Err(PyTypeError::new_err("expected an armature")) }; let l = &mut d.armatures.get_mut(i).ok_or_else(gone)?.bones; l.retain(|b| names.contains(&b.name)); for b in l { if b.parent.as_ref().is_some_and(|p| !names.contains(p)) { b.parent = None; b.use_connect = false; } } Ok(())
}) }
/// Copies a constraint of an object or pose bone to the end of another's stack; its name there.
#[pyfunction] fn constraint_copy(from_: &Bound<'_, Struct>, name: &str, to: &Bound<'_, Struct>) -> PyResult<String> {
    let at = |d: &Document, id: Option<DataRef>, l: &Loc| -> Option<Vec<Constraint>> { let Some(DataRef::Object(i)) = id else { return None }; let o = d.objects.get(i)?; Some(match l { Loc::PoseBone(b) => o.pose.get(b).map(|p| p.constraints.to_vec()).unwrap_or_default(), _ => o.constraints.clone() }) };
    let mut c = read(from_, |d, id, l| at(d, id, l).and_then(|l| l.into_iter().find(|c| c.name == name)).ok_or_else(|| PyRuntimeError::new_err(format!("constraint '{name}' not found"))))?;
    write(to, |d, id, l| { let Some(DataRef::Object(i)) = id else { return Err(PyTypeError::new_err("expected an object or a pose bone")) }; let o = d.objects.get_mut(i).ok_or_else(gone)?; let v = match l { Loc::PoseBone(b) => &mut o.pose.entry(b.clone()).or_insert_with(xen_anim::path::new_pose_bone).constraints, _ => &mut o.constraints };
        c.name = unique_name(&c.name, |s| v.iter().any(|c| c.name == s)); let n = c.name.clone(); v.push(c); Ok(n) })
}
/// Puts an action's curves into another order: numbers of the present ones.
#[pyfunction] fn curves_order(a: &Bound<'_, Struct>, order: Vec<usize>) -> PyResult<()> { write(a, |d, id, _| { let l = &mut action_mut(d, id).ok_or_else(gone)?.curves; let mut s = order.clone(); s.sort_unstable(); if !s.iter().copied().eq(0..l.len()) { return Err(PyValueError::new_err("order must name every curve once")); } let mut o: Vec<Option<FCurve>> = std::mem::take(l).into_iter().map(Some).collect(); *l = order.into_iter().filter_map(|i| o[i].take()).collect(); Ok(()) }) }
/// Keeps, or drops, the curves of one slot.
#[pyfunction] fn curves_keep(a: &Bound<'_, Struct>, slot: &str) -> PyResult<()> { write(a, |d, id, _| { action_mut(d, id).ok_or_else(gone)?.curves.retain(|c| c.slot == slot); Ok(()) }) }
#[pyfunction] fn curves_drop(a: &Bound<'_, Struct>, slot: &str) -> PyResult<()> { write(a, |d, id, _| { action_mut(d, id).ok_or_else(gone)?.curves.retain(|c| c.slot != slot); Ok(()) }) }
/// Moves the curves of a slot into a slot of another action.
#[pyfunction] fn curves_move(from_: &Bound<'_, Struct>, slot: &str, to: &Bound<'_, Struct>, as_: &str) -> PyResult<()> {
    let l = write(from_, |d, id, _| { let l = &mut action_mut(d, id).ok_or_else(gone)?.curves; let (a, b): (Vec<_>, Vec<_>) = std::mem::take(l).into_iter().partition(|c| c.slot == slot); *l = b; Ok(a) })?;
    write(to, |d, id, _| { action_mut(d, id).ok_or_else(gone)?.curves.extend(l.into_iter().map(|c| FCurve { slot: as_.into(), ..c })); Ok(()) })
}
/// A new strip of a kind as JSON, for `nla_json`.
#[pyfunction] fn nla_blank(kind: &str) -> PyResult<String> { let mut props = PropBag::new("types/NlaStrip"); props.set_raw("extrapolation", "HOLD"); props.set_raw("influence", 0.0f32); serde_json::to_string(&NlaStrip { kind: kind.into(), props, ..Default::default() }).map_err(|e| PyValueError::new_err(e.to_string())) }
/// The modifiers of a curve as JSON; given JSON replaces them.
#[pyfunction]
#[pyo3(signature = (c, set=None))]
fn modifiers_json(c: &Bound<'_, Struct>, set: Option<&str>) -> PyResult<String> {
    let bad = |e: serde_json::Error| PyValueError::new_err(e.to_string());
    if let Some(j) = set { let v: Vec<FModifier> = serde_json::from_str(j).map_err(bad)?; return write(c, |d, id, l| with_curve(d, id, &at(l)?, |c| { c.modifiers = v; xen_anim::recalc_handles(c); Ok(String::new()) })); }
    read(c, |d, id, l| serde_json::to_string(&curve(d, id, &at(l)?).ok_or_else(gone)?.modifiers).map_err(bad))
}
/// Which of the keys (point, left and right handle) to keep so that at most `most` between the first and the last go and the curve stays within `error`; with new handles.
#[pyfunction] fn keys_decimate(keys: Vec<[f64; 6]>, most: usize, error: f64) -> Vec<(usize, (f64, f64), (f64, f64))> { xen_anim::decimate::decimate(&keys, most, error).into_iter().map(|k| (k.0, k.1.into(), k.2.into())).collect() }
/// The scene's or a datablock's tracks as JSON; given JSON replaces them. Whole-list edits (moving, splitting, grouping strips) are done on it.
#[pyfunction]
#[pyo3(signature = (o, set=None))]
fn nla_json(o: &Bound<'_, Struct>, set: Option<&str>) -> PyResult<String> {
    let bad = |e: serde_json::Error| PyValueError::new_err(e.to_string());
    if let Some(j) = set { let v: Vec<NlaTrack> = serde_json::from_str(j).map_err(bad)?; return write(o, |d, id, _| { anim_mut(d, id).ok_or_else(|| PyTypeError::new_err("this datablock cannot be animated"))?.nla = v; Ok(String::new()) }); }
    read(o, |d, id, _| serde_json::to_string(&anim_ref(d, id).map(|a| &a.nla[..]).unwrap_or(&[])).map_err(bad))
}
/// The strips, or the names of the tracks, below a path.
#[pyfunction] fn nla_names(o: &Bound<'_, Struct>, path: Vec<usize>) -> PyResult<Vec<String>> { write(o, |d, id, _| { let Some(a) = anim_mut(d, id) else { return Ok(vec![]) }; if path.is_empty() { return Ok(a.nla.iter().map(|t| t.name.clone()).collect()); } Ok(strips(a, &path).ok_or_else(gone)?.iter().map(|s| s.name.clone()).collect()) }) }
#[pyfunction] fn nla_track(o: &Bound<'_, Struct>, name: &str, at: Option<usize>, remove: bool) -> PyResult<usize> { write(o, |d, id, _| { let t = &mut anim_mut(d, id).ok_or_else(|| PyTypeError::new_err("this datablock cannot be animated"))?.nla; if remove { let i = at.filter(|i| *i < t.len()).ok_or_else(gone)?; t.remove(i); return Ok(i); } let i = at.map_or(t.len(), |i| (i + 1).min(t.len())); t.insert(i, NlaTrack { name: name.into(), ..Default::default() }); Ok(i) }) }
/// Adds a clip where it fits and returns its number, or removes one.
#[pyfunction]
#[pyo3(signature = (o, path, name="", start=0.0, action=None, slot="", remove=None))]
fn nla_strip(o: &Bound<'_, Struct>, path: Vec<usize>, name: &str, start: f32, action: Option<i64>, slot: &str, remove: Option<usize>) -> PyResult<usize> {
    write(o, |d, id, _| {
        let (act, span) = match action.map(data_ref).transpose()? { Some(DataRef::Action(i)) => (Some(i), d.actions.get(i).map(xen_anim::nla::range).unwrap_or((0.0, 1.0))), _ => (None, (0.0, 1.0)) };
        let a = anim_mut(d, id).ok_or_else(|| PyTypeError::new_err("this datablock cannot be animated"))?; let l = strips(a, &path).ok_or_else(gone)?;
        if let Some(i) = remove { if i < l.len() { l.remove(i); } return Ok(i); }
        let (a0, a1) = (span.0 as f32, if span.1 > span.0 { span.1 } else { span.0 + 1.0 } as f32); let end = start + a1 - a0; let i = l.partition_point(|s| s.frame_start < start);
        if i.checked_sub(1).is_some_and(|k| l[k].frame_end > start) || l.get(i).is_some_and(|s| s.frame_start < end) { return Err(PyRuntimeError::new_err("Error: Unable to add strip (the track does not have any space to accommodate this new strip)")); }
        let mut props = PropBag::new("types/NlaStrip"); props.set_raw("extrapolation", "HOLD"); props.set_raw("influence", 0.0f32); l.insert(i, NlaStrip { name: name.into(), kind: "CLIP".into(), action: act, slot: slot.into(), frame_start: start, frame_end: end, action_start: a0, action_end: a1, props, ..Default::default() }); Ok(i)
    })
}
/// Curves a strip has of its own, by property; `ensure` adds one, a value of -1 for `remove` none.
#[pyfunction]
#[pyo3(signature = (s, ensure=None))]
fn strip_curves(s: &Bound<'_, Struct>, ensure: Option<&str>) -> PyResult<Vec<String>> { write(s, |d, id, l| { let Loc::Anim(Place::Strip(p)) = l else { return Err(PyTypeError::new_err("expected a strip")) }; let x = anim_mut(d, id).and_then(|a| strip_mut(a, p)).ok_or_else(gone)?; if let Some(n) = ensure { if !x.curves.iter().any(|c| c.data_path == n) { x.curves.push(FCurve { data_path: n.into(), ..Default::default() }); } } Ok(x.curves.iter().map(|c| c.data_path.clone()).collect()) }) }
#[pyfunction] fn strip_now(s: &Bound<'_, Struct>, frame: f64) -> PyResult<(f64, f64)> { read(s, |d, id, l| { let Loc::Anim(Place::Strip(p)) = l else { return Err(PyTypeError::new_err("expected a strip")) }; let x = anim_ref(d, id).and_then(|a| strip(a, p)).ok_or_else(gone)?; let inside = frame >= x.frame_start as f64 && frame <= x.frame_end as f64; Ok((if inside { xen_anim::nla::influence(x, frame) } else { 0.0 }, xen_anim::nla::strip_time(x, frame))) }) }
/// use_nla, action_influence, action_blend_type, action_extrapolation.
#[pyfunction]
#[pyo3(signature = (o, set=None))]
fn anim_settings(o: &Bound<'_, Struct>, set: Option<(bool, f32, String, String)>) -> PyResult<(bool, f32, String, String)> {
    if let Some(v) = set { return write(o, |d, id, _| { let a = anim_mut(d, id).ok_or_else(|| PyTypeError::new_err("this datablock cannot be animated"))?; (a.use_nla, a.influence, a.blend, a.hold) = v; Ok(Default::default()) }); }
    read(o, |d, id, _| { let a = anim_ref(d, id).cloned().unwrap_or_default(); Ok((a.use_nla, a.influence, a.blend, a.hold)) })
}
/// The value an animatable property has when nothing was done to it.
#[pyfunction] fn path_default(o: &Bound<'_, Struct>, path: &str, index: usize) -> PyResult<f64> { read(o, |d, id, _| { let t = xen_anim::path::parse(path).map_err(err)?; Ok(xen_anim::path::block(d, id).map(|b| xen_anim::nla::default_value(b, &t, index)).unwrap_or(0.0)) }) }

/// Bones in the order Blender keeps them in after editing: each followed by its children.
#[pyfunction] fn bones_in_order(a: &Bound<'_, Struct>) -> PyResult<()> { write(a, |d, id, _| {
    let Some(DataRef::Armature(i)) = id else { return Err(PyTypeError::new_err("expected an armature")) }; let b = &mut d.armatures.get_mut(i).ok_or_else(gone)?.bones; let at: std::collections::HashMap<&str, usize> = b.iter().enumerate().map(|(i, b)| (b.name.as_str(), i)).collect();
    let mut kids = vec![vec![]; b.len()]; let mut stack = vec![]; for (i, x) in b.iter().enumerate() { match x.parent.as_deref().and_then(|p| at.get(p)) { Some(&p) => kids[p].push(i), None => stack.push(i) } } stack.reverse();
    let mut place = vec![usize::MAX; b.len()]; let mut n = 0; while let Some(i) = stack.pop() { place[i] = n; n += 1; stack.extend(kids[i].iter().rev()); } if n < b.len() { return Ok(()); }
    let mut old: Vec<(usize, Bone)> = place.into_iter().zip(std::mem::take(b)).collect(); old.sort_by_key(|x| x.0); *b = old.into_iter().map(|x| x.1).collect(); Ok(())
}) }
/// The matrix at the end of a bendy bone's segment, in the bone's space, by rows.
#[pyfunction] fn bone_segment(o: &Bound<'_, Struct>, name: &str, index: usize, rest: bool) -> PyResult<Option<Vec<f64>>> {
    let s = o.get(); let st = s.doc.get().read(); s.check(&st)?; let Some(DataRef::Object(i)) = s.id else { return Err(PyTypeError::new_err("expected an object")) }; let ob = st.doc.objects.get(i).ok_or_else(gone)?; let ObjectData::Armature(a) = ob.data else { return Err(PyTypeError::new_err("expected an armature object")) }; let arm = st.doc.armatures.get(a).ok_or_else(gone)?; let pose = st.pose.get(&i);
    let Some(b) = xen_anim::bbone::bend(arm, Some(ob), name, &|n| pose.and_then(|p| p.bones.get(n)).map(|m| m.as_dmat4())) else { return Ok(None) }; let l = if rest { &b.rest } else { &b.pose };
    l.get(index).map(|m| Some(m.transpose().to_cols_array().to_vec())).ok_or_else(|| PyIndexError::new_err(format!("Invalid index {index} for B-Bone segments of '{name}'")))
}
/// How strongly a bone's envelope holds a point of the armature's space.
#[pyfunction] fn bone_envelope(a: &Bound<'_, Struct>, name: &str, p: [f64; 3]) -> PyResult<f64> { read(a, |d, id, _| { let Some(DataRef::Armature(i)) = id else { return Err(PyTypeError::new_err("expected an armature")) }; Ok(xen_anim::envelope_falloff(d.armatures.get(i).and_then(|a| a.bone(name)).ok_or_else(gone)?, p.into())) }) }

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> { macro_rules! f { ($($n:ident)*) => { $(m.add_function(wrap_pyfunction!($n, m)?)?;)* } } f!(has_drivers driver_inputs driver_given curves_order curves_keep curves_drop curves_move bone_like bones_keep constraint_copy matrices_over nla_blank modifiers_json keys_decimate bones_in_order bone_segment bone_envelope place_of curve_find keys_bake markers marker_camera fmodifiers curve_keys curve_sample nla_json nla_names nla_track nla_strip strip_curves strip_now anim_settings path_default); Ok(()) }
