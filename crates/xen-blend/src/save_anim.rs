//! Actions, F-curves, drivers and NLA for save.rs.
use crate::{arena::*, map, save::{SlotOut, Writer, code}};
use std::collections::{HashMap, HashSet};
use xen_core::{block::*, *};

const TREE: &str = "node_tree.";
fn has_tree(r: Option<DataRef>) -> bool { matches!(r, Some(DataRef::Material(_) | DataRef::World(_) | DataRef::Light(_))) }

impl<'a> Writer<'a> {
    /// Which slots each action gets: those its curves name, those its users name, and one more for what they animate inside a node tree.
    pub fn find_slots(&self) -> HashMap<Id<Action>, Vec<SlotOut>> {
        let d = self.d; let mut o: HashMap<Id<Action>, Vec<SlotOut>> = HashMap::new(); let mut users: Vec<(Id<Action>, &str, &'static str, &str, bool)> = vec![];
        let mut see = |a: &'a AnimData, c: &'static str, name: &'a str, tree: bool| {
            if let Some(i) = a.action { users.push((i, &a.action_slot, c, name, tree)); } let mut s: Vec<&NlaStrip> = a.nla.iter().flat_map(|t| &t.strips).collect(); while let Some(x) = s.pop() { if let Some(i) = x.action { users.push((i, &x.slot, c, name, tree)); } s.extend(&x.strips); }
        };
        for (i, x) in d.objects.iter() { see(&x.anim, code(d, DataRef::Object(i)), &x.name, false); } for (_, x) in d.materials.iter() { see(&x.anim, "MA", &x.name, true); } for (_, x) in d.worlds.iter() { see(&x.anim, "WO", &x.name, true); } for (_, x) in d.lights.iter() { see(&x.anim, "LA", &x.name, true); } for (_, x) in d.cameras.iter() { see(&x.anim, "CA", &x.name, false); }
        for (_, x) in d.armatures.iter() { see(&x.anim, "AR", &x.name, false); } for (i, x) in d.curves.iter() { see(&x.anim, code(d, DataRef::Curve(i)), &x.name, false); } for (i, x) in d.blocks.iter() { see(&x.anim, code(d, DataRef::Block(i)), &x.name, false); if let BlockData::Lattice(l) = &x.data && let Some(k) = &l.shape_keys { see(&k.anim, "KE", "Key", false); } }
        for (_, x) in d.node_groups.iter() { see(&x.anim, "NT", &x.name, false); } for (_, x) in d.meshes.iter() { if let Some(k) = &x.shape_keys { see(&k.anim, "KE", "Key", false); } } for s in std::iter::once(&d.scene).chain(&d.other_scenes) { see(&s.anim, "SC", &s.name, false); }
        for (i, a) in d.actions.iter() {
            let l = o.entry(i).or_default(); let mut from: Vec<&str> = vec![]; for c in &a.curves { if !from.contains(&c.slot.as_str()) { from.push(&c.slot); } } let mine: Vec<_> = users.iter().filter(|u| u.0 == i).collect(); for u in &mine { if !u.1.is_empty() && !from.contains(&u.1) { from.push(u.1); } } for s in a.custom.get("_xen:slots").and_then(|v| v.as_str()).unwrap_or("").split('\n') { if !s.is_empty() && !from.contains(&s) { from.push(s); } }
            let mut names: HashSet<String> = HashSet::new(); let mut add = |from: &str, name: String, tree: bool| { let name = unique_name(&name, |n| names.contains(n)); names.insert(name.clone()); l.push(SlotOut { from: from.into(), name, tree }); };
            for f in from {
                let user = mine.iter().find(|u| u.1 == f || u.1.is_empty() && f.is_empty()); let tree = a.curves.iter().filter(|c| c.slot == f).any(|c| c.data_path.starts_with(TREE)) && user.is_none_or(|u| u.4);
                add(f, if f.is_empty() { user.map_or("XXSlot".into(), |u| format!("{}{}", u.2, u.3)) } else { f.into() }, false); if tree { add(f, "NTShader Nodetree".into(), true); }
            }
        }
        o
    }
    /// The number of a slot in its action.
    pub fn slot(&self, a: Id<Action>, name: &str, tree: bool) -> Option<i64> { self.slots.get(&a)?.iter().position(|s| s.from == name && s.tree == tree).map(|i| i as i64 + 1) }

    pub fn action(&self, w: &mut Arena<'a>, a: At, i: Id<Action>, x: &'a Action) {
        let what = format!("action '{}'", x.name); let none = vec![]; let slots = self.slots.get(&i).unwrap_or(&none);
        let s: Vec<u64> = slots.iter().enumerate().map(|(i, s)| { let p = w.zero("ActionSlot"); w.str(p, "name", &s.name); let c = s.name.as_bytes(); w.int(p, "idtype", if s.name.starts_with("XX") || c.len() < 2 { 0 } else { i16::from_le_bytes([c[0], c[1]]) as i64 }); w.int(p, "handle", i as i64 + 1); w.to(p) }).collect();
        let p = w.pointers(&s); w.ptr(a, "slot_array", p); w.int(a, "slot_array_num", s.len() as i64); w.int(a, "last_slot_handle", s.len() as i64);
        let mut bags = vec![];
        for (i, s) in slots.iter().enumerate() {
            let own = |c: &&FCurve| c.slot == s.from && (s.tree == c.data_path.starts_with(TREE) || !s.tree && !slots.iter().any(|t| t.tree && t.from == s.from)); let all: Vec<&FCurve> = x.curves.iter().filter(own).collect(); if all.is_empty() { continue; }
            // Curves of a group lie together, those without one last.
            let mut groups: Vec<&str> = vec![]; for c in &all { if !c.group.is_empty() && !groups.contains(&c.group.as_str()) { groups.push(&c.group); } } let bag = w.zero("ActionChannelBag"); w.int(bag, "slot_handle", i as i64 + 1); let (mut curves, mut heads) = (vec![], vec![]);
            for g in groups.iter().copied().chain([""]) {
                let l: Vec<&FCurve> = all.iter().copied().filter(|c| c.group == g).collect(); let head = (!g.is_empty()).then(|| { let h = w.template("bActionGroup"); w.str(h, "name", g); w.int(h, "fcurve_range_start", curves.len() as i64); w.int(h, "fcurve_range_length", l.len() as i64); w.link(h, "channel_bag", bag); heads.push(w.to(h)); h });
                for c in l { let f = self.fcurve(w, c, if s.tree { &c.data_path[TREE.len()..] } else { &c.data_path }, &what); if let Some(h) = head { w.link(f, "grp", h); } curves.push(w.to(f)); }
            }
            let (c, h) = (w.pointers(&curves), w.pointers(&heads)); w.ptr(bag, "fcurve_array", c); w.int(bag, "fcurve_array_num", curves.len() as i64); w.ptr(bag, "group_array", h); w.int(bag, "group_array_num", heads.len() as i64); bags.push(w.to(bag));
        }
        if !bags.is_empty() || x.custom.contains_key("_xen:layer") {
            let data = w.zero("ActionStripKeyframeData"); let b = w.pointers(&bags); w.ptr(data, "channelbag_array", b); w.int(data, "channelbag_array_num", bags.len() as i64);
            let strip = w.template("ActionStrip"); w.int(strip, "data_index", 0i64); let layer = w.template("ActionLayer"); let (s, d) = (w.to(strip), w.to(data)); let s = w.pointers(&[s]); w.ptr(layer, "strip_array", s); w.int(layer, "strip_array_num", 1);
            let l = w.to(layer); let (l, d) = (w.pointers(&[l]), w.pointers(&[d])); w.ptr(a, "layer_array", l); w.int(a, "layer_array_num", 1); w.ptr(a, "strip_keyframe_data_array", d); w.int(a, "strip_keyframe_data_array_num", 1);
        }
        if x.custom.get("_xen:cyclic").is_some_and(|v| v.as_bool() == Some(true)) { w.bits(a, "flag", 0, 1 << 13, 1 << 13); } let marks: Vec<serde_json::Value> = x.custom.get("_xen:markers").and_then(|v| serde_json::from_str(v.as_str()?).ok()).unwrap_or_default(); let l: Vec<At> = marks.iter().map(|m| { let k = w.zero("TimeMarker"); w.str(k, "name", m[0].as_str().unwrap_or("")); w.int(k, "frame", m[1].as_i64().unwrap_or(0)); w.int(k, "flag", (m[2] == true) as i64); k }).collect(); w.list(a, "markers", &l);
        if let Some(r) = x.frame_range { w.bits(a, "flag", 0, 1 << 12, 1 << 12); w.f32s(a, "frame_start", &r[..1]); w.f32s(a, "frame_end", &r[1..]); } self.custom(w, a, "id.properties", &x.custom, &what);
    }
    fn keys(&self, w: &mut Arena<'a>, f: At, keys: &[Keyframe]) {
        if keys.is_empty() { w.ptr(f, "bezt", 0); w.int(f, "totvert", 0i64); return; }
        let t = w.template("BezTriple"); let one = w.blocks.pop().expect("just made").data; let size = LAYOUT.size("BezTriple"); let st = { let z = w.zero("BezTriple"); let s = w.blocks[z.block].st; w.blocks.pop(); s }; let _ = t; let at = |k: &str| LAYOUT.offset("BezTriple", k); let (ipo, h1, h2, easing, f1, hide) = (at("ipo"), at("h1"), at("h2"), at("easing"), at("f1"), at("hide")); let shape = [at("back"), at("amplitude"), at("period")];
        let n = |p, v: &str| map::value_of("parts/Keyframe", p, v).unwrap_or(0) as u8; let mut d = Vec::with_capacity(size * keys.len());
        for k in keys {
            let s = d.len(); d.extend_from_slice(&one[..size]); for (i, x) in [k.handle_left[0], k.handle_left[1], 0.0, k.frame, k.value, 0.0, k.handle_right[0], k.handle_right[1], 0.0].iter().enumerate() { d[s + i * 4..s + i * 4 + 4].copy_from_slice(&x.to_le_bytes()); }
            d[s + ipo] = n("interpolation", &k.interpolation); d[s + easing] = n("easing", &k.easing); d[s + h1] = n("handle_left_type", &k.handle_left_type); d[s + h2] = n("handle_right_type", &k.handle_right_type);
            for i in 0..3 { d[s + f1 + i] = k.more.select >> i & 1; } d[s + hide] = crate::anim::KEY_KINDS.iter().position(|x| *x == k.more.kind).unwrap_or(0) as u8; for (o, x) in shape.iter().zip([k.more.back, k.more.amplitude, k.more.period]) { d[s + o..s + o + 4].copy_from_slice(&x.to_le_bytes()); }
        }
        w.blocks.push(Out { st, count: keys.len(), data: d.into() }); let p = w.address(w.blocks.len() - 1); w.ptr(f, "bezt", p); w.int(f, "totvert", keys.len() as i64);
    }
    fn fcurve(&self, w: &mut Arena<'a>, c: &FCurve, path: &str, what: &str) -> At {
        let f = w.template("FCurve"); w.str(f, "rna_path", path); w.int(f, "array_index", c.array_index as i64); self.keys(w, f, &c.keys); for (k, v) in [("extrapolation", &c.extrapolation), ("auto_smoothing", &c.auto_smoothing)] { if map::value_of("parts/FCurve", k, v).is_some() { map::write_one(w, f, "parts/FCurve", k, v.as_str()); } } map::write_one(w, f, "parts/FCurve", "mute", c.mute); for k in ["select", "lock", "hide"] { map::write_one(w, f, "parts/FCurve", k, c.ui.get(k).and_then(|v| v.as_bool()).unwrap_or(false)); } map::write_one(w, f, "parts/FCurve", "color_mode", "AUTO_RAINBOW"); for k in ["color_mode", "color"] { if let Some(v) = c.ui.get(k) { map::write_one(w, f, "parts/FCurve", k, v.clone()); } }
        let plain = FModifier { kind: "CYCLES".into(), props: { let mut p = PropBag::new("types/FModifier_CYCLES"); p.set_raw("mode_before", "REPEAT"); p.set_raw("mode_after", "REPEAT"); p }, ..Default::default() }; let l: Vec<At> = c.cycles.then_some(&plain).into_iter().chain(&c.modifiers).filter_map(|m| self.fmodifier(w, f, m, what)).collect(); w.list(f, "modifiers", &l); f
    }
    fn fmodifier(&self, w: &mut Arena<'a>, f: At, m: &FModifier, what: &str) -> Option<At> {
        let t = format!("FModifier_{}", m.kind); if !LAYOUT.has(&t) { self.note(format!("{what}: a curve modifier of kind {} is not written", m.kind)); return None; } let x = w.template(&t); w.link(x, "curve", f); let mut b = m.props.clone(); b.set_raw("mute", m.mute); self.bag(w, x, &format!("types/{t}"), &b, &[], &["coefficients"], what);
        if let Some(PropValue::Floats(c)) = m.props.get("coefficients") && m.kind == "GENERATOR" && !c.is_empty() { let d = w.raw(c.iter().flat_map(|x| (*x as f32).to_le_bytes()).collect::<Vec<u8>>()); w.ptr(x, "data>coefficients", d); w.int(x, "data>arraysize", c.len() as i64); if !m.props.values.contains_key("poly_order") { w.int(x, "data>poly_order", c.len() as i64 - 1); } }
        if m.kind == "ENVELOPE" { let b = w.many("FCM_EnvelopeData", m.points.len()); for (i, p) in m.points.iter().enumerate() { let y = w.nth(b, i); w.f32s(y, "time", &p[..1]); w.f32s(y, "min", &p[1..2]); w.f32s(y, "max", &p[2..]); } let p = if m.points.is_empty() { 0 } else { w.to(b) }; w.ptr(x, "data>data", p); w.int(x, "data>totvert", m.points.len() as i64); } Some(x)
    }
    /// `tree`: writes what belongs to the node tree inside the datablock; else what belongs to the datablock itself.
    pub fn anim(&self, w: &mut Arena<'a>, a: At, x: &'a AnimData, r: Option<DataRef>, tree: bool, what: &str) {
        let split = has_tree(r); let mine = |p: &str| !split || tree == p.starts_with(TREE); let cut = |p: &'a str| if tree { &p[TREE.len()..] } else { p };
        let action = x.action.map(|i| (i, self.slot(i, &x.action_slot, tree))).filter(|(_, s)| !tree || s.is_some()); let drivers: Vec<&Driver> = x.drivers.iter().filter(|d| mine(&d.data_path)).collect(); let nla = if tree { &[][..] } else { &x.nla[..] }; if action.is_none() && drivers.is_empty() && nla.is_empty() { return; }
        if split && !tree && !x.nla.is_empty() && x.nla.iter().flat_map(|t| &t.strips).filter_map(|s| s.action).any(|i| self.slots.get(&i).is_some_and(|l| l.iter().any(|s| s.tree))) { self.note(format!("{what}: NLA strips that animate its node tree are not written for the tree")); }
        let ad = w.template("AnimData"); w.link(a, "adt", ad); w.ptr(ad, "action", 0); w.int(ad, "slot_handle", 0i64); w.str(ad, "slot_name", "");
        if let Some((i, s)) = action { w.ptr(ad, "action", self.address(DataRef::Action(i))); if let Some(h) = s { w.int(ad, "slot_handle", h); let n = self.slots[&i][h as usize - 1].name.clone(); w.str(ad, "slot_name", &n); } }
        map::write_one(w, ad, "parts/AnimData", "use_nla", x.use_nla); w.f32s(ad, "act_influence", &[x.influence]); for (k, v) in [("action_blend_type", &x.blend), ("action_extrapolation", &x.hold)] { if map::value_of("parts/AnimData", k, v).is_some() { map::write_one(w, ad, "parts/AnimData", k, v.as_str()); } }
        let t: Vec<At> = nla.iter().enumerate().map(|(i, t)| { let k = w.template("NlaTrack"); w.str(k, "name", &t.name); w.int(k, "index", i as i64); let on = |n: &str| t.ui.get(n).is_some_and(|v| v.as_bool() == Some(true)) as i64; w.bits(k, "flag", 0, 31, on("active") + on("select") * 2 + t.mute as i64 * 4 + t.solo as i64 * 8 + on("lock") * 16); let s = self.strips(w, &t.strips, what); w.list(k, "strips", &s); k }).collect(); w.list(ad, "nla_tracks", &t);
        let l: Vec<At> = drivers.iter().map(|d| self.driver(w, d, cut(&d.data_path), what)).collect(); w.list(ad, "drivers", &l);
    }
    fn strips(&self, w: &mut Arena<'a>, list: &'a [NlaStrip], what: &str) -> Vec<At> {
        list.iter().map(|s| {
            let x = w.template("NlaStrip"); w.str(x, "name", &s.name); let mut b = s.props.clone(); b.set_raw("mute", s.mute); self.bag(w, x, "types/NlaStrip", &b, &[], &["name", "action", "frame_start", "frame_end", "frame_start_raw", "frame_end_raw", "frame_start_ui", "frame_end_ui", "action_frame_start", "action_frame_end", "action_slot", "action_slot_handle", "last_slot_identifier"], &format!("{what}, NLA strip '{}'", s.name));
            w.int(x, "type", map::value_of("parts/NlaStrip", "type", &s.kind).unwrap_or(0)); w.ptr(x, "act", self.opt(s.action, DataRef::Action)); if let Some(h) = s.action.and_then(|a| self.slot(a, &s.slot, false)) { w.int(x, "action_slot_handle", h); w.str(x, "action_slot_name", &s.slot); } else { w.int(x, "action_slot_handle", 0i64); w.str(x, "action_slot_name", ""); }
            for (k, v) in [("start", s.frame_start), ("end", s.frame_end), ("actstart", s.action_start), ("actend", s.action_end)] { w.f32s(x, k, &[v]); } let c: Vec<At> = s.curves.iter().map(|c| self.fcurve(w, c, &c.data_path, what)).collect(); w.list(x, "fcurves", &c); let k = self.strips(w, &s.strips, what); w.list(x, "strips", &k); x
        }).collect()
    }
    fn driver(&self, w: &mut Arena<'a>, d: &Driver, path: &str, what: &str) -> At {
        let f = w.template("DriverCurve"); let what = format!("{what}, driver of '{path}'"); w.str(f, "rna_path", path); w.int(f, "array_index", d.array_index as i64); self.keys(w, f, &d.keys); map::write_one(w, f, "parts/FCurve", "mute", d.mute); if map::value_of("parts/FCurve", "extrapolation", &d.extrapolation).is_some() { map::write_one(w, f, "parts/FCurve", "extrapolation", d.extrapolation.as_str()); }
        let mut m = vec![]; if !d.polynomial.is_empty() { let mut p = PropBag::new("types/FModifier_GENERATOR"); p.set_raw("coefficients", PropValue::Floats(d.polynomial.iter().map(|x| *x as f64).collect())); m.extend(self.fmodifier(w, f, &FModifier { kind: "GENERATOR".into(), props: p, ..Default::default() }, &what)); } m.extend(d.modifiers.iter().filter_map(|x| self.fmodifier(w, f, x, &what))); w.list(f, "modifiers", &m);
        let x = w.template("Driver"); w.link(f, "driver", x); w.bits(x, "flag", 0, 64, d.use_self as i64 * 64); if !w.str(x, "expression", &d.expression) { self.note(format!("{what}: its expression is longer than 255 letters and was cut")); } if map::value_of("parts/Driver", "type", &d.kind).is_some() { map::write_one(w, x, "parts/Driver", "type", d.kind.as_str()); }
        let v: Vec<At> = d.vars.iter().map(|v| {
            let x = w.zero("DriverVar"); w.str(x, "name", &v.name); w.int(x, "type", map::value_of("parts/DriverVariable", "type", &v.kind).unwrap_or(0)); w.int(x, "num_targets", v.targets.len().min(8) as i64);
            for (i, t) in v.targets.iter().take(8).enumerate() {
                let a = w.sub(x, &format!("targets[{i}]")).expect("eight of them"); let mut path = t.data_path.as_str(); let (mut p, mut c) = match t.id { Some(r) => (self.address(r), code(self.d, r)), None if v.kind == "SINGLE_PROP" => (self.address(DataRef::Scene), "SC"), None => (0, "OB") };
                if let Some(r) = t.id { if let Some(s) = path.strip_prefix("shape_keys.") && self.key_address(r) != 0 { (p, c, path) = (self.key_address(r), "KE", s); } else if has_tree(t.id) && let Some(s) = path.strip_prefix(TREE) { (p, c, path) = (self.tree_address(r), "NT", s); } }
                let b = c.as_bytes(); w.ptr(a, "id", p); w.int(a, "idtype", i16::from_le_bytes([b[0], b[1]]) as i64); w.str(a, "rna_path", path); w.str(a, "pchan_name", &t.bone); for (k, v) in [("transform_type", &t.transform_type), ("transform_space", &t.transform_space), ("rotation_mode", &t.rotation_mode)] { if map::value_of("parts/DriverTarget", k, v).is_some() { map::write_one(w, a, "parts/DriverTarget", k, v.as_str()); } }
            }
            x
        }).collect(); w.list(x, "variables", &v); f
    }
}
