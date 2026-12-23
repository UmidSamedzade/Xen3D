//! Non-linear animation: tracks of strips laid over each other, the active action on top. The rules of blending are those of Blender's manual;
//! what happens at the ends of strips was measured (tests/cases/anim_nla.py).
use crate::{fcurve::eval_fcurve_at, fmod, path::{self, Slot, Tok}};
use std::collections::HashMap;
use xen_core::{glam::DQuat, *};

/// The channels that tracks or the action move, with what they hold so far.
struct Layers<'a> { doc: &'a Document, block: Option<path::Block<'a>>, index: HashMap<(&'a str, u32), usize>, keys: Vec<(&'a str, u32)>, base: Vec<f64>, now: Vec<f64> }
#[derive(Clone, Copy, PartialEq)]
enum Kind { Plain, Scale, Quat }
fn kind(p: &str) -> Kind { let n = p.rsplit('.').next().unwrap_or(p); if n.ends_with("rotation_quaternion") { Kind::Quat } else if n == "scale" || n == "delta_scale" || n.starts_with("bbone_scale") { Kind::Scale } else { Kind::Plain } }

/// The value a property has when nothing was ever done to it.
pub fn default_value(b: path::Block, t: &[Tok], index: usize) -> f64 {
    let name = t.iter().rev().find_map(|x| if let Tok::Attr(a) = x { Some(a.as_str()) } else { None }).unwrap_or(""); let pick = |v: &PropValue| match v { PropValue::Floats(v) => v.get(index).copied().unwrap_or(0.0), v => v.as_f64().unwrap_or(0.0) };
    match path::slot(b, t) {
        Ok(Slot::V3(_)) => name.ends_with("scale") as u8 as f64, Ok(Slot::Q(_)) => (index == 0) as u8 as f64, Ok(Slot::A4(_)) => (index == 2) as u8 as f64,
        Ok(Slot::Bag(b, k)) => schema::default_of(&b.schema, &k).map(pick).unwrap_or(0.0),
        Ok(Slot::Custom(c, k)) => c.get(&format!("_xen:ui:{k}")).and_then(|v| v.as_str()).and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).and_then(|j| { let d = &j["default"]; d.get(index).unwrap_or(d).as_f64() }).unwrap_or(0.0),
        Ok(Slot::F(_)) if matches!(name, "influence" | "weight" | "slider_max") => 1.0,
        Ok(Slot::Value(v)) => pick(v), _ => 0.0,
    }
}
impl<'a> Layers<'a> {
    fn channel(&mut self, p: &'a str, i: u32) -> usize {
        if let Some(&k) = self.index.get(&(p, i)) { return k; }
        let d = match (self.block, path::parse(p)) { (Some(b), Ok(t)) => default_value(b, &t, i as usize), _ => 0.0 }; self.keys.push((p, i)); self.base.push(d); self.now.push(d); self.index.insert((p, i), self.keys.len() - 1); self.keys.len() - 1
    }
    fn curves(&self, a: Option<Id<Action>>, slot: &'a str) -> impl Iterator<Item = &'a FCurve> + use<'a> { let d = self.doc; a.and_then(|a| d.actions.get(a)).into_iter().flat_map(|a| &a.curves).filter(move |c| counts(c, slot)) }
    /// Every channel any strip has: outside the strips these return to their defaults.
    fn collect(&mut self, s: &'a [NlaStrip]) { for s in s { self.collect(&s.strips); for c in self.curves(s.action, &s.slot).collect::<Vec<_>>() { self.channel(&c.data_path, c.array_index); } } }
    /// Lays `v` over what is there.
    fn blend(&mut self, v: &[(usize, f64)], mode: &str, w: f64) {
        if w <= 0.0 { return; }
        if mode == "COMBINE" {
            let mut done: Vec<&str> = vec![];
            for &(k, x) in v {
                let (p, _) = self.keys[k]; let (l, b) = (self.now[k], self.base[k]);
                match kind(p) {
                    Kind::Plain => self.now[k] = l + (x - b) * w,
                    // Blender gives NaN for part of a negative scale; nothing of it is taken here.
                    Kind::Scale => { let f = if b != 0.0 { x / b } else { x }; self.now[k] = l * if w == 1.0 { f } else { f.max(0.0).powf(w) }; }
                    Kind::Quat => {
                        if done.contains(&p) { continue; } done.push(p); let at = [0u32, 1, 2, 3].map(|i| self.channel(p, i)); let low = at.map(|k| self.now[k]); let mut own = [1.0, 0.0, 0.0, 0.0]; for &(k, x) in v { if let Some(i) = at.iter().position(|a| *a == k) { own[i] = x; } }
                        let q = |a: [f64; 4]| { let q = DQuat::from_xyzw(a[1], a[2], a[3], a[0]); if q.length_squared() > 0.0 { q.normalize() } else { DQuat::IDENTITY } }; let s = q(own); let half = s.w.clamp(-1.0, 1.0).acos(); let axis = s.xyz().normalize_or_zero();
                        let r = q(low) * DQuat::from_axis_angle(if axis == DVec3::ZERO { DVec3::Y } else { axis }, 2.0 * half * w); for (k, x) in at.into_iter().zip([r.w, r.x, r.y, r.z]) { self.now[k] = x; }
                    }
                }
            }
            return;
        }
        for &(k, x) in v { let l = self.now[k]; self.now[k] = match mode { "ADD" => l + x * w, "SUBTRACT" => l - x * w, "MULTIPLY" => l * (1.0 - w) + l * x * w, _ => l * (1.0 - w) + x * w }; }
    }
    fn strip(&mut self, all: &'a [NlaStrip], i: usize, t: f64) {
        let s = &all[i]; if s.mute { return; } let w = influence(s, t); if w <= 0.0 { return; }
        match s.kind.as_str() {
            "META" => { let low = self.now.clone(); self.track(&s.strips, t); self.fade(&low, w); }
            "TRANSITION" => {
                let (Some(a), Some(b)) = (i.checked_sub(1).map(|k| &all[k]), all.get(i + 1)) else { return }; let u = own_curve(s, "strip_time", t).unwrap_or(if s.frame_end > s.frame_start { (t - s.frame_start as f64) / (s.frame_end - s.frame_start) as f64 } else { 0.0 }); let u = if s.props.bool("use_reverse") { 1.0 - u } else { u };
                let low = self.now.clone(); self.neighbour(a, a.frame_end as f64); let first = std::mem::replace(&mut self.now, low.clone()); self.neighbour(b, b.frame_start as f64);
                // Channels met on the way were at their defaults before.
                for (k, x) in self.now.iter_mut().enumerate() { let f = first.get(k).copied().unwrap_or(self.base[k]); *x = f + (*x - f) * u; } self.fade(&low, w);
            }
            "SOUND" => {}
            _ => self.clip(s, t, w),
        }
    }
    fn neighbour(&mut self, s: &'a NlaStrip, t: f64) { match s.kind.as_str() { "META" => self.track(&s.strips, t), "CLIP" => self.clip(s, t, 1.0), _ => {} } }
    fn fade(&mut self, low: &[f64], w: f64) { if w < 1.0 { for (k, x) in self.now.iter_mut().enumerate() { let l = low.get(k).copied().unwrap_or(self.base[k]); *x = l + (*x - l) * w; } } }
    fn clip(&mut self, s: &'a NlaStrip, t: f64, w: f64) {
        let t = strip_time(s, t); let mods = modifiers(s); let list: Vec<&'a FCurve> = self.curves(s.action, &s.slot).collect(); let mut v = Vec::with_capacity(list.len());
        for c in list { let x = if mods.is_empty() { eval_fcurve_at(c, t) } else { fmod::apply(mods, None, t, &|t| eval_fcurve_at(c, t)) }; v.push((self.channel(&c.data_path, c.array_index), x)); }
        self.blend(&v, blend_type(s), w);
    }
    fn track(&mut self, s: &'a [NlaStrip], t: f64) {
        // The last strip that has begun counts: inside it, or held after its end.
        let holds = |s: &NlaStrip, before: bool| { let e = s.props.str("extrapolation"); if before { e == "HOLD" || e.is_empty() } else { e != "NOTHING" } };
        match s.iter().rposition(|s| s.frame_start as f64 <= t) {
            Some(i) => { let e = s[i].frame_end as f64; if t <= e { self.strip(s, i, t); } else if holds(&s[i], false) { self.strip(s, i, e); } }
            None => if let Some(f) = s.first() && holds(f, true) { self.strip(s, 0, f.frame_start as f64); },
        }
    }
}
fn counts(c: &FCurve, slot: &str) -> bool { !c.mute && (!c.keys.is_empty() || !c.modifiers.is_empty()) && (slot.is_empty() || c.slot.is_empty() || c.slot == slot) }
fn blend_type(s: &NlaStrip) -> &str { s.props.str("blend_type") }
/// Modifiers of a whole strip live in a curve of their own that has no property.
fn modifiers(s: &NlaStrip) -> &[FModifier] { s.curves.iter().find(|c| c.data_path == STRIP_MODIFIERS).map(|c| &c.modifiers[..]).unwrap_or(&[]) }
pub const STRIP_MODIFIERS: &str = "_modifiers";
fn own_curve(s: &NlaStrip, name: &str, t: f64) -> Option<f64> { if !s.props.bool(if name == "influence" { "use_animated_influence" } else { "use_animated_time" }) { return None; } s.curves.iter().find(|c| c.data_path == name && !c.mute && !c.keys.is_empty()).map(|c| eval_fcurve_at(c, t)) }
/// How strongly a strip counts at a frame inside it.
pub fn influence(s: &NlaStrip, t: f64) -> f64 {
    if s.props.bool("use_animated_influence") { return own_curve(s, "influence", t).unwrap_or(s.props.f32("influence") as f64).clamp(0.0, 1.0); }
    let (a, b, i, o) = (s.frame_start as f64, s.frame_end as f64, s.props.f32("blend_in") as f64, s.props.f32("blend_out") as f64); if i > 0.0 && t < a + i { (t - a) / i } else if o > 0.0 && t > b - o { (b - t) / o } else { 1.0 }
}
/// The frame of the strip's action that shows at a frame of the scene.
pub fn strip_time(s: &NlaStrip, t: f64) -> f64 {
    let (a, b) = (s.action_start as f64, s.action_end as f64); let len = if b == a { 1.0 } else { b - a };
    if let Some(v) = own_curve(s, "strip_time", t) { return if s.props.bool("use_animated_time_cyclic") { (v - a) % len } else { v }; }
    if s.props.bool("use_animated_time") { return s.props.f32("strip_time") as f64; }
    let (k, r) = (s.props.f32("scale").abs() as f64, s.props.f32("repeat") as f64); let k = if k == 0.0 { 1.0 } else { k }; let back = s.props.bool("use_reverse");
    let u = if t == s.frame_end as f64 && r.fract() == 0.0 { len } else { (t - s.frame_start as f64).max(0.0) % (len * k) / k }; if back { b - u } else { a + u }
}

/// Whether tracks take part at all; without them the action alone counts, at full strength.
pub fn used(a: &AnimData) -> bool { a.use_nla && !a.nla.is_empty() }
/// Path, index and value of everything the tracks and the action set at frame `t`.
pub fn evaluate<'a>(doc: &'a Document, id: Option<DataRef>, a: &'a AnimData, t: f64) -> Vec<(&'a str, u32, f64)> {
    let mut l = Layers { doc, block: path::block(doc, id), index: HashMap::new(), keys: vec![], base: vec![], now: vec![] }; let solo = a.nla.iter().any(|t| t.solo);
    // While a strip is edited in place the tracks above it (1) and the action itself, which is the strip's, do not count.
    let tweak = |t: &NlaTrack| t.ui.get("tweak").and_then(|v| v.as_f64()).unwrap_or(0.0) as i32; let edited = a.nla.iter().any(|t| tweak(t) == 2);
    let on = |t: &NlaTrack| !t.mute && (!solo || t.solo) && tweak(t) != 1; for k in a.nla.iter().filter(|t| on(t)) { l.collect(&k.strips); } for k in a.nla.iter().filter(|t| on(t)) { l.track(&k.strips, t); }
    if !solo && !edited && let Some(act) = a.action.and_then(|x| doc.actions.get(x)) {
        let list: Vec<&FCurve> = act.curves.iter().filter(|c| counts(c, &a.action_slot)).collect(); let (lo, hi) = range(act);
        let out = match a.hold.as_str() { "NOTHING" => t < lo || t > hi, "HOLD_FORWARD" => t < lo, _ => false }; let v: Vec<(usize, f64)> = list.into_iter().map(|c| (l.channel(&c.data_path, c.array_index), eval_fcurve_at(c, t))).collect();
        if !out { l.blend(&v, &a.blend, a.influence as f64); }
    }
    l.keys.iter().zip(&l.now).map(|(k, v)| (k.0, k.1, *v)).collect()
}
/// First and last frame of an action: its own range, or that of its keys.
pub fn range(a: &Action) -> (f64, f64) {
    if let Some([x, y]) = a.frame_range { return (x as f64, y as f64); } let k = || a.curves.iter().flat_map(|c| [c.keys.first(), c.keys.last()].into_iter().flatten().map(|k| k.frame as f64)); let r = k().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), f| (a.min(f), b.max(f))); if r.0 > r.1 { (0.0, 0.0) } else { r }
}
