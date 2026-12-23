//! Actions (layered and legacy), F-curves and drivers.
use crate::{file::*, load::*, map};
use std::collections::BTreeMap;
use xen_core::*;

/// Kinds of keys, by the number in the file.
pub(crate) const KEY_KINDS: [u8; 6] = [0, 3, 1, 4, 2, 5];

impl<'a> Loader<'a> {
    /// Slot handle -> identifier, e.g. "OBCube".
    pub fn slots(&self, a: &View<'a>) -> Result<BTreeMap<i64, String>> {
        a.ptrs("slot_array", usize::try_from(a.int("slot_array_num")).unwrap_or(0))?.into_iter().map(|p| { let s = a.follow(p).ok_or_else(|| invalid("an action slot is missing"))?; Ok((s.int("handle"), s.str(if s.has("identifier") { "identifier" } else { "name" }))) }).collect()
    }
    pub fn action(&self, v: &View<'a>) -> Result<Action> {
        let name = v.id_name(); let what = format!("action '{name}'"); let mut curves = vec![]; let slots = self.slots(v)?; let many = |n: i64| usize::try_from(n).unwrap_or(0);
        let named = slots.values().cloned().collect::<Vec<_>>(); let layers = v.ptrs("layer_array", many(v.int("layer_array_num")))?; let data = v.ptrs("strip_keyframe_data_array", many(v.int("strip_keyframe_data_array_num")))?;
        let layered = !layers.is_empty(); if layers.len() > 1 { self.note(format!("{what} has {} layers: their curves are joined, without mixing", layers.len())); }
        for l in layers {
            let l = v.follow(l).ok_or_else(|| invalid(format!("a layer of {what} is missing")))?;
            for s in l.ptrs("strip_array", many(l.int("strip_array_num")))? {
                let s = v.follow(s).ok_or_else(|| invalid(format!("a strip of {what} is missing")))?; if s.f32("frame_offset") != 0.0 { self.note(format!("{what}: a strip's frame offset is not applied")); }
                let k = data.get(many(s.int("data_index"))).and_then(|p| v.follow(*p)).ok_or_else(|| invalid(format!("the keys of {what} are missing")))?;
                for b in k.ptrs("channelbag_array", many(k.int("channelbag_array_num")))? {
                    let b = v.follow(b).ok_or_else(|| invalid(format!("the keys of {what} are missing")))?; let slot = slots.get(&b.int("slot_handle")).cloned().unwrap_or_default();
                    for c in b.ptrs("fcurve_array", many(b.int("fcurve_array_num")))? { curves.push(self.fcurve(&v.follow(c).ok_or_else(|| invalid(format!("a curve of {what} is missing")))?, &slot, &what)?); }
                }
            }
        }
        if curves.is_empty() { for c in v.list("curves")? { curves.push(self.fcurve(&c, "", &what)?); } }
        let range = (v.int("flag") >> 12 & 1 == 1).then(|| [v.f32("frame_start"), v.f32("frame_end")]);
        let mut custom = self.custom(v, "id.properties"); let idle: Vec<String> = named.into_iter().filter(|s| !curves.iter().any(|c| c.slot == *s)).collect();
        // Slots and a layer without curves, and what only editing needs, wait in hidden properties.
        if !idle.is_empty() { custom.insert("_xen:slots".into(), idle.join("\n").into()); } if layered && curves.is_empty() { custom.insert("_xen:layer".into(), 1i64.into()); } if v.int("flag") >> 13 & 1 == 1 { custom.insert("_xen:cyclic".into(), true.into()); }
        let marks: Vec<serde_json::Value> = v.list("markers")?.iter().map(|m| serde_json::json!([m.str("name"), m.int("frame"), m.int("flag") & 1 != 0, null])).collect(); if !marks.is_empty() { custom.insert("_xen:markers".into(), serde_json::Value::from(marks).to_string().into()); }
        Ok(Action { name, curves, frame_range: range, custom })
    }
    fn fcurve(&self, c: &View<'a>, slot: &str, what: &str) -> Result<FCurve> {
        let path = c.str("rna_path"); let mut cycles = false; let what = format!("{what}, curve '{path}'");
        let mut modifiers = vec![];
        for m in c.list("modifiers")? {
            let Some(m) = self.fmodifier(&m, &what)? else { continue };
            // A CYCLES modifier has no differences from the defaults when both sides repeat plainly.
            if m.kind == "CYCLES" && !cycles && modifiers.is_empty() && !m.mute && !m.props.bool("use_restricted_range") && !m.props.bool("use_influence") && ["mode_before", "mode_after"].iter().all(|k| m.props.str(k) == "REPEAT") && m.props.i32("cycles_before") == 0 && m.props.i32("cycles_after") == 0 { cycles = true; } else { modifiers.push(m); }
        }
        let mut ui = CustomProps::new(); for k in ["select", "lock", "hide"] { if map::flag(c, "FCurve", k) { ui.insert(k.into(), true.into()); } } let tint = map::text(c, "FCurve", "color_mode"); if tint != "AUTO_RAINBOW" && !tint.is_empty() { ui.insert("color".into(), PropValue::from(c.floats::<3>("color"))); ui.insert("color_mode".into(), tint.into()); }
        Ok(FCurve { ui, array_index: c.int("array_index").max(0) as u32, group: c.to("grp").map(|g| g.str("name")).unwrap_or_default(), slot: slot.into(), extrapolation: map::text(c, "FCurve", "extrapolation"), mute: map::flag(c, "FCurve", "mute"), keys: self.keys(c, &what)?, cycles, modifiers, data_path: path, auto_smoothing: map::text(c, "FCurve", "auto_smoothing") })
    }
    fn fmodifier(&self, m: &View<'a>, what: &str) -> Result<Option<FModifier>> {
        let t = map::name_of("parts/FModifier", "type", m.int("type")); let schema = format!("types/FModifier_{t}");
        if schema::type_def(&schema).is_none() { self.note(format!("{what}: a curve modifier of type {} is not imported", m.int("type"))); return Ok(None); }
        let mut o = FModifier { kind: t.into(), props: PropBag::new(schema), ..Default::default() }; self.fill(&mut o.props, m, what); o.mute = o.props.bool("mute");
        match t {
            "GENERATOR" => { let c = cast::<f32>(m.raw("data>coefficients").unwrap_or(&[]), usize::try_from(m.int("data>arraysize")).unwrap_or(0), "curve modifier")?; o.props.set_raw("coefficients", PropValue::Floats(c.into_iter().map(|x| x as f64).collect())); }
            "ENVELOPE" => if let Some(e) = m.to("data") { o.points = e.array("data", usize::try_from(e.int("totvert")).unwrap_or(0))?.iter().map(|p| [p.f32("time"), p.f32("min"), p.f32("max")]).collect(); },
            _ => {}
        }
        Ok(Some(o))
    }
    fn keys(&self, c: &View<'a>, what: &str) -> Result<Vec<Keyframe>> {
        let n = usize::try_from(c.int("totvert")).map_err(|_| invalid("negative key count"))?;
        if c.ptr("bezt") == 0 && c.ptr("fpt") != 0 {
            self.note(format!("{what} is baked samples: imported as linear keys"));
            return Ok(c.array("fpt", n)?.iter().map(|p| { let [x, y] = p.floats("vec"); Keyframe { frame: x, value: y, handle_left: [x, y], handle_right: [x, y], interpolation: "LINEAR".into(), easing: "AUTO".into(), handle_left_type: "VECTOR".into(), handle_right_type: "VECTOR".into(), ..Default::default() } }).collect());
        }
        let name = |p, r| -> String { map::name_of("parts/Keyframe", p, r).into() };
        let o = c.array("bezt", n)?.iter().map(|k| {
            let v: [f32; 9] = k.floats("vec"); let i = name("interpolation", k.int("ipo"));
            Keyframe { frame: v[3], value: v[4], handle_left: [v[0], v[1]], handle_right: [v[6], v[7]], interpolation: i, easing: name("easing", k.int("easing")), handle_left_type: name("handle_left_type", k.int("h1")), handle_right_type: name("handle_right_type", k.int("h2")), more: KeyMore { back: k.f32("back"), amplitude: k.f32("amplitude"), period: k.f32("period"), select: picked(k), kind: KEY_KINDS.get(k.int("hide") as usize).copied().unwrap_or(0) } }
        }).collect();
        Ok(o)
    }
    /// Animation of a datablock; `prefix` goes before every path (for data kept inside another datablock).
    pub fn anim(&self, v: &View<'a>, prefix: &str, what: &str) -> Result<AnimData> {
        let Some(a) = v.to("adt") else { return Ok(AnimData::default()) }; let mut o = AnimData::default();
        if let Some(DataRef::Action(i)) = self.data_ref(v.owner, a.ptr("action")) { o.action = Some(i); }
        if let Some(b) = self.f.find(v.owner, a.ptr("action")) { o.action_slot = self.slots(&self.f.view(b)?)?.get(&a.int("slot_handle")).cloned().unwrap_or_else(|| "?".into()); }
        let t = |p: &str| map::text(&a, "AnimData", p); o.use_nla = map::flag(&a, "AnimData", "use_nla"); o.influence = a.f32("act_influence"); (o.blend, o.hold) = (t("action_blend_type"), t("action_extrapolation"));
        for t in a.list("nla_tracks")? { o.nla.push(NlaTrack { name: t.str("name"), mute: track_flag(&t, "mute"), solo: track_flag(&t, "is_solo"), strips: self.strips(&t, 0, what)?, ui: [("active", 1), ("select", 2), ("lock", 16)].into_iter().filter(|b| t.int("flag") & b.1 != 0).map(|b| (b.0.to_string(), true.into())).collect() }); }
        for c in a.list("drivers")? {
            let path = format!("{prefix}{}", c.str("rna_path")); let w = format!("{what}, driver of '{path}'"); let Some(d) = c.to("driver") else { return Err(invalid(format!("{w} is missing"))) };
            let (mut polynomial, mut modifiers) = (vec![], vec![]);
            for m in c.list("modifiers")? {
                if map::name_of("parts/FModifier", "type", m.int("type")) == "GENERATOR" && m.int("data>mode") == 0 && m.int("flag") & 16 == 0 && polynomial.is_empty() && modifiers.is_empty() && m.int("data>flag") & 1 == 0 { polynomial = cast::<f32>(m.raw("data>coefficients").unwrap_or(&[]), usize::try_from(m.int("data>arraysize")).unwrap_or(0), "driver polynomial")?; } else { modifiers.extend(self.fmodifier(&m, &w)?); }
            }
            let mut vars = vec![];
            for x in d.list("variables")? {
                let targets = (0..x.int("num_targets").clamp(0, 8)).filter_map(|i| x.sub(&format!("targets[{i}]"))).map(|t| self.driver_target(&t, &w)).collect();
                vars.push(DriverVar { name: x.str("name"), kind: map::name_of("parts/DriverVariable", "type", x.int("type")).into(), targets });
            }
            let keys = self.keys(&c, &w)?; let mute = map::flag(&c, "FCurve", "mute");
            o.drivers.push(Driver { given: None, use_self: d.int("flag") & 64 != 0, modifiers, data_path: path, array_index: c.int("array_index").max(0) as u32, kind: map::name_of("parts/Driver", "type", d.int("type")).into(), expression: d.str("expression"), vars, keys, polynomial, mute, extrapolation: map::text(&c, "FCurve", "extrapolation") });
        }
        Ok(o)
    }
    fn strips(&self, t: &View<'a>, depth: u32, what: &str) -> Result<Vec<NlaStrip>> {
        if depth > 32 { return Err(invalid(format!("the NLA strips of {what} nest too deeply"))); }
        t.list("strips")?.iter().map(|s| {
            let name = s.str("name"); let w = format!("{what}, NLA strip '{name}'"); let mut props = PropBag::new("types/NlaStrip"); self.fill(&mut props, s, &w);
            for k in ["action", "frame_start", "frame_end", "frame_start_raw", "frame_end_raw", "frame_start_ui", "action_frame_start", "last_slot_identifier"] { props.values.remove(k); }
            let action = match self.data_ref(s.owner, s.ptr("act")) { Some(DataRef::Action(i)) => Some(i), _ => None };
            let slot = match self.f.find(s.owner, s.ptr("act")) { Some(b) => self.slots(&self.f.view(b)?)?.get(&s.int("action_slot_handle")).cloned(), None => None }.unwrap_or_default();
            if s.ptr("modifiers.first") != 0 { self.note(format!("{w}: its curve modifiers are not imported")); }
            Ok(NlaStrip { kind: map::name_of("parts/NlaStrip", "type", s.int("type")).into(), action, slot, frame_start: s.f32("start"), frame_end: s.f32("end"), action_start: s.f32("actstart"), action_end: s.f32("actend"), mute: props.bool("mute"), curves: s.list("fcurves")?.iter().map(|c| self.fcurve(c, "", &w)).collect::<Result<_>>()?, strips: self.strips(s, depth + 1, what)?, props, name })
        }).collect()
    }
    fn driver_target(&self, t: &View<'a>, what: &str) -> DriverTarget {
        let mut path = t.str("rna_path"); let mut id = self.data_ref(t.owner, t.ptr("id"));
        if id.is_none() && t.ptr("id") != 0 {
            // Shape keys live inside their mesh here, and node trees inside their material.
            let k = self.f.find(t.owner, t.ptr("id")).and_then(|b| self.f.view(b).ok());
            match k.map(|k| (k.kind(), k)) {
                Some(("Key", k)) => { id = self.data_ref(k.owner, k.ptr("from")); if id.is_some() && !path.is_empty() { path = format!("shape_keys.{path}"); } }
                Some(("bNodeTree", k)) => { id = self.f.view(k.owner).ok().and_then(|_| self.owner_ref(k.owner)); if id.is_some() && !path.is_empty() { path = format!("node_tree.{path}"); } }
                Some(("Scene", _)) => self.note(format!("{what} reads the scene: the target is imported without a datablock, which means the scene")),
                _ => {}
            }
            if id.is_none() && !matches!(k, Some(k) if k.kind() == "Scene") { self.note(format!("{what} reads a datablock that is not imported")); }
        }
        let n = |p, f| map::name_of("parts/DriverTarget", p, t.int(f)).to_string();
        DriverTarget { id, data_path: path, bone: t.str("pchan_name"), transform_type: n("transform_type", "transChan"), transform_space: n("transform_space", "flag"), rotation_mode: n("rotation_mode", "rotation_mode") }
    }
    /// An action on a node tree animates the material here, so its paths need the "node_tree." prefix.
    pub fn prefix_tree_actions(&self, d: &mut Document, ma: &[u32], wo: &[u32], la: &[u32]) -> Result<()> {
        for b in ma.iter().chain(wo).chain(la) {
            let v = self.f.view(*b)?; if v.ptr("adt>action") != 0 || v.ptr("nodetree>adt>action") == 0 { continue; }
            let Some(owner) = self.owner_ref(*b) else { continue };
            let anim = match owner { DataRef::Material(i) => d.materials.get_mut(i).map(|x| &mut x.anim), DataRef::World(i) => d.worlds.get_mut(i).map(|x| &mut x.anim), DataRef::Light(i) => d.lights.get_mut(i).map(|x| &mut x.anim), _ => None };
            let Some(anim) = anim else { continue }; let Some(mut a) = anim.action.and_then(|i| d.actions.get(i)).cloned() else { continue };
            a.name = unique_name(&a.name, |s| d.actions.iter().any(|x| x.1.name == s)); a.curves.retain(|c| c.slot == anim.action_slot); for c in &mut a.curves { c.data_path = format!("node_tree.{}", c.data_path); }
            self.note(format!("the action of the node tree of '{}' is imported as '{}' on its owner, with paths from 'node_tree.'", v.id_name(), a.name)); anim.action = Some(d.actions.insert(a));
        }
        Ok(())
    }
}
/// Which parts of a key or Bezier point are chosen: 1 left handle, 2 point, 4 right handle.
pub(crate) fn picked(k: &View) -> u8 { ["f1", "f2", "f3"].iter().enumerate().map(|(i, f)| ((k.int(f) & 1) as u8) << i).sum() }
fn track_flag(t: &View, k: &str) -> bool { map::props("types/NlaTrack").iter().find(|p| p.name == k).and_then(|p| p.read(t, &|_| None).ok().flatten()).and_then(|x| x.as_bool()).unwrap_or(false) }
