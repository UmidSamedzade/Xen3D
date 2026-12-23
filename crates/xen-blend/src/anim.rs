//! Actions (layered and legacy), F-curves and drivers.
use crate::{file::*, load::*, map};
use std::collections::BTreeMap;
use xen_core::*;

impl<'a> Loader<'a> {
    /// Slot handle -> identifier, e.g. "OBCube".
    pub fn slots(&self, a: &View<'a>) -> Result<BTreeMap<i64, String>> {
        a.ptrs("slot_array", usize::try_from(a.int("slot_array_num")).unwrap_or(0))?.into_iter().map(|p| { let s = a.follow(p).ok_or_else(|| invalid("an action slot is missing"))?; Ok((s.int("handle"), s.str(if s.has("identifier") { "identifier" } else { "name" }))) }).collect()
    }
    pub fn action(&self, v: &View<'a>) -> Result<Action> {
        let name = v.id_name(); let what = format!("action '{name}'"); let mut curves = vec![]; let slots = self.slots(v)?; let many = |n: i64| usize::try_from(n).unwrap_or(0);
        let layers = v.ptrs("layer_array", many(v.int("layer_array_num")))?; let data = v.ptrs("strip_keyframe_data_array", many(v.int("strip_keyframe_data_array_num")))?;
        if layers.len() > 1 { self.note(format!("{what} has {} layers: their curves are joined, without mixing", layers.len())); }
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
        Ok(Action { name, curves, frame_range: range, custom: self.custom(v, "id.properties") })
    }
    fn fcurve(&self, c: &View<'a>, slot: &str, what: &str) -> Result<FCurve> {
        let path = c.str("rna_path"); let mut cycles = false; let what = format!("{what}, curve '{path}'");
        for m in c.list("modifiers")? {
            let t = map::name_of("parts/FModifier", "type", m.int("type")); if m.int("flag") & 1 != 0 { self.note(format!("{what}: a muted {t} modifier is not imported")); continue; }
            let plain = m.has("data>before_mode") && m.int("data>before_mode") == 1 && m.int("data>after_mode") == 1 && m.int("data>before_cycles") == 0 && m.int("data>after_cycles") == 0 && (m.int("flag") & 8 == 0);
            if t == "CYCLES" && plain { cycles = true; } else { self.note(format!("{what}: its {t} modifier is not imported")); }
        }
        Ok(FCurve { array_index: c.int("array_index").max(0) as u32, group: c.to("grp").map(|g| g.str("name")).unwrap_or_default(), slot: slot.into(), extrapolation: map::text(c, "FCurve", "extrapolation"), mute: map::flag(c, "FCurve", "mute"), keys: self.keys(c, &what)?, cycles, data_path: path, ..Default::default() })
    }
    fn keys(&self, c: &View<'a>, what: &str) -> Result<Vec<Keyframe>> {
        let n = usize::try_from(c.int("totvert")).map_err(|_| invalid("negative key count"))?;
        if c.ptr("bezt") == 0 && c.ptr("fpt") != 0 {
            self.note(format!("{what} is baked samples: imported as linear keys"));
            return Ok(c.array("fpt", n)?.iter().map(|p| { let [x, y] = p.floats("vec"); Keyframe { frame: x, value: y, handle_left: [x, y], handle_right: [x, y], interpolation: "LINEAR".into(), easing: "AUTO".into(), handle_left_type: "VECTOR".into(), handle_right_type: "VECTOR".into(), ..Default::default() } }).collect());
        }
        let name = |p, r| -> String { map::name_of("parts/Keyframe", p, r).into() }; let mut shaped = false;
        let o = c.array("bezt", n)?.iter().map(|k| {
            let v: [f32; 9] = k.floats("vec"); let i = name("interpolation", k.int("ipo")); shaped |= matches!(i.as_str(), "BACK" | "ELASTIC") && (k.f32("back") != 1.70158 || k.f32("amplitude") != 0.0 || k.f32("period") != 0.0);
            Keyframe { frame: v[3], value: v[4], handle_left: [v[0], v[1]], handle_right: [v[6], v[7]], interpolation: i, easing: name("easing", k.int("easing")), handle_left_type: name("handle_left_type", k.int("h1")), handle_right_type: name("handle_right_type", k.int("h2")), ..Default::default() }
        }).collect();
        if shaped { self.note(format!("{what}: changed back/amplitude/period values of its keys are not imported")); }
        Ok(o)
    }
    /// Animation of a datablock; `prefix` goes before every path (for data kept inside another datablock).
    pub fn anim(&self, v: &View<'a>, prefix: &str, what: &str) -> Result<AnimData> {
        let Some(a) = v.to("adt") else { return Ok(AnimData::default()) }; let mut o = AnimData::default();
        if let Some(DataRef::Action(i)) = self.data_ref(v.owner, a.ptr("action")) { o.action = Some(i); }
        if let Some(b) = self.f.find(v.owner, a.ptr("action")) { o.action_slot = self.slots(&self.f.view(b)?)?.get(&a.int("slot_handle")).cloned().unwrap_or_else(|| "?".into()); }
        if a.ptr("nla_tracks.first") != 0 { self.note(format!("{what} has NLA tracks: not imported")); }
        for c in a.list("drivers")? {
            let path = format!("{prefix}{}", c.str("rna_path")); let w = format!("{what}, driver of '{path}'"); let Some(d) = c.to("driver") else { return Err(invalid(format!("{w} is missing"))) };
            let mut polynomial = vec![];
            for m in c.list("modifiers")? {
                if map::name_of("parts/FModifier", "type", m.int("type")) == "GENERATOR" && m.int("data>mode") == 0 && m.int("flag") & 1 == 0 && polynomial.is_empty() { polynomial = cast::<f32>(m.raw("data>coefficients").unwrap_or(&[]), usize::try_from(m.int("data>arraysize")).unwrap_or(0), "driver polynomial")?; if m.int("data>flag") & 1 != 0 { self.note(format!("{w}: its additive polynomial is imported as a plain one")); } }
                else { self.note(format!("{w}: one of its curve modifiers is not imported")); }
            }
            let mut vars = vec![];
            for x in d.list("variables")? {
                let targets = (0..x.int("num_targets").clamp(0, 8)).filter_map(|i| x.sub(&format!("targets[{i}]"))).map(|t| self.driver_target(&t, &w)).collect();
                vars.push(DriverVar { name: x.str("name"), kind: map::name_of("parts/DriverVariable", "type", x.int("type")).into(), targets });
            }
            let keys = self.keys(&c, &w)?; let mute = map::flag(&c, "FCurve", "mute");
            if d.int("flag") & 64 != 0 { self.note(format!("{w} uses 'self', which is not supported")); }
            o.drivers.push(Driver { data_path: path, array_index: c.int("array_index").max(0) as u32, kind: map::name_of("parts/Driver", "type", d.int("type")).into(), expression: d.str("expression"), vars, keys, polynomial, mute, ..Default::default() });
        }
        Ok(o)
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
