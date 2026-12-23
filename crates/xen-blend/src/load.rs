//! Datablocks to xen_core::Document.
use crate::{file::*, map};
use rayon::prelude::*;
use std::{collections::{BTreeMap, HashMap, HashSet}, sync::{Mutex, atomic::{AtomicU64, Ordering}}};
use xen_core::*;

/// Decoding may expand single-value arrays and make images; this bounds the total for damaged or hostile files.
const EXPAND: u64 = 6 << 30;

pub(crate) struct Loader<'a> { pub f: &'a BlendFile, pub surfaces: HashSet<String>, /// The scene and the view layer that are open.
    main: Option<u32>, layer: Option<u32>, refs: HashMap<u32, DataRef>, notes: Mutex<Vec<String>>, spent: AtomicU64 }

pub(crate) fn invalid(m: impl Into<String>) -> XenError { XenError::invalid(format!("damaged .blend file: {}", m.into())) }
pub(crate) fn vec3(a: [f32; 3]) -> Vec3 { Vec3::from_array(a) }

impl<'a> Loader<'a> {
    pub fn note(&self, m: impl Into<String>) { self.notes.lock().unwrap_or_else(|e| e.into_inner()).push(m.into()); }
    /// Accounts for memory that the file's own size does not bound.
    pub fn spend(&self, n: usize, size: usize) -> Result<()> {
        let b = (n as u64).saturating_mul(size as u64);
        if b > EXPAND || self.spent.fetch_add(b, Ordering::Relaxed) + b > EXPAND { return Err(invalid(format!("its contents would need more than {} GB", EXPAND >> 30))); }
        Ok(())
    }
    pub fn data_ref(&self, owner: u32, old: u64) -> Option<DataRef> { self.refs.get(&self.f.find(owner, old)?).copied() }
    pub fn owner_ref(&self, block: u32) -> Option<DataRef> { self.refs.get(&block).copied() }
    /// A pointer property: a typed reference, or the name of something Xen3D has no datablock for.
    fn pointer(&self, owner: u32, old: u64, what: &str) -> Option<PropValue> {
        let b = self.f.find(owner, old)?; if let Some(r) = self.refs.get(&b) { return Some(PropValue::Ref(*r)); }
        let v = self.f.view(b).ok()?; let n = v.id_name();
        if v.kind() == "VFont" { return Some(PropValue::Str(v.str("name"))); }
        self.note(format!("{what} uses {} '{n}', which is not imported", kind_name(&self.f.blocks[b as usize].code))); None
    }
    /// Copies every mapped property that differs from Blender's default.
    pub fn fill(&self, bag: &mut PropBag, v: &View<'a>, what: &str) { let k = bag.schema.clone(); self.fill_as(&k, bag, v, what) }
    pub fn fill_as(&self, key: &str, bag: &mut PropBag, v: &View<'a>, what: &str) {
        for p in map::props(key) {
            if p.name.starts_with("menu:") { continue; }
            match p.read(v, &|old| self.pointer(v.owner, old, &format!("{what}.{}", p.name))) {
                Ok(Some(PropValue::None)) | Ok(None) => {}
                Ok(Some(x)) => if schema::default_of(&bag.schema, &p.name) != Some(&x) { bag.set_raw(&p.name, x); },
                Err(e) => self.note(format!("{what}: {e}; the default is used")),
            }
        }
    }
    pub fn mat4(&self, v: &View, p: &str) -> Mat4 { v.opt_floats::<16>(p).map(|m| Mat4::from_cols_array(&m)).unwrap_or(Mat4::IDENTITY) }

    // --- custom properties
    pub fn custom(&self, v: &View<'a>, field: &str) -> CustomProps {
        let mut o = CustomProps::new(); let Some(g) = v.to(field) else { return o }; let Ok(items) = g.list("data.group") else { self.note("custom properties are damaged"); return o };
        for p in items {
            let name = p.str("name"); let v = match p.int("type") {
                // Dictionaries, lists of them and whole numbers travel as JSON (python/bpy/_rna.py).
                6 | 9 => self.json(&p, 0).map(|j| PropValue::Str(format!("\u{1}json:{j}"))), 5 if matches!(p.int("subtype"), 1 | 10) => self.json(&p, 0).map(|j| PropValue::Str(format!("\u{1}json:{j}"))), _ => self.idprop(&p) };
            let Some(v) = v else { self.note(format!("custom property '{name}' has a type Xen3D cannot hold")); continue };
            if let Some(u) = p.to("ui_data") {
                let mut j = serde_json::Map::new(); let whole = u.kind() == "IDPropertyUIDataInt"; if whole || u.kind() == "IDPropertyUIDataFloat" { for k in ["min", "max", "soft_min", "soft_max", "step", "precision", "default_value"] { if let Some(x) = u.num(k, 0) { j.insert(if k == "default_value" { "default" } else { k }.into(), if whole { (x as i64).into() } else { x.into() }); } } }
                let t = u.str("base.description"); if !t.is_empty() { j.insert("description".into(), t.into()); } if !j.is_empty() { o.insert(format!("_xen:ui:{name}"), serde_json::Value::from(j).to_string().into()); }
            }
            o.insert(name, v);
        }
        // Before 5.0 add-on settings shared this place.
        if self.f.version < 500 { o.retain(|k, _| k != "cycles" && !k.starts_with("cycles_")); }
        o
    }
    fn json(&self, p: &View<'a>, depth: u32) -> Option<serde_json::Value> {
        use serde_json::Value as J; if depth > 32 { return None; }
        Some(match p.int("type") {
            6 => J::Object(p.list("data.group").ok()?.iter().filter_map(|q| Some((q.str("name"), self.json(q, depth + 1)?))).collect()), 9 => J::Array(p.array("data.pointer", usize::try_from(p.int("len")).ok()?).ok()?.iter().map(|q| self.json(q, depth + 1)).collect::<Option<_>>()?),
            t => { let sub = p.int("subtype"); match self.idprop(p)? { PropValue::Int(i) => i.into(), PropValue::Float(f) => f.into(), PropValue::Bool(b) => b.into(), PropValue::Str(s) => s.into(), PropValue::Floats(v) => J::Array(v.into_iter().map(|x| if t == 5 && sub == 1 { (x as i64).into() } else if t == 5 && sub == 10 { (x != 0.0).into() } else { x.into() }).collect()), PropValue::Ref(_) => J::String(p.to("data.pointer")?.id_name()), _ => J::Null } }
        })
    }
    /// Groups flatten to "group.name".
    pub fn group(&self, g: &View<'a>, prefix: &str, depth: u32, o: &mut CustomProps) {
        if depth > 32 { self.note(format!("custom property '{prefix}' is nested too deeply")); return; }
        let Ok(items) = g.list("data.group") else { self.note(format!("custom properties under '{prefix}' are damaged")); return };
        for p in items {
            let name = format!("{prefix}{}", p.str("name"));
            if p.int("type") == 6 { self.group(&p, &format!("{name}."), depth + 1, o); continue; }
            match self.idprop(&p) { Some(x) => { o.insert(name, x); } None => self.note(format!("custom property '{name}' has a type Xen3D cannot hold")) }
        }
    }
    pub fn idprop(&self, p: &View<'a>) -> Option<PropValue> {
        let raw = p.slot("data.val")?.d; let val: [u8; 4] = raw[..4].try_into().ok()?; let n = usize::try_from(p.int("len")).ok()?;
        Some(match p.int("type") {
            0 => PropValue::Str(cstr(p.raw("data.pointer").unwrap_or(&[]))),
            1 => PropValue::Int(i32::from_le_bytes(val) as i64), 2 => PropValue::Float(f32::from_le_bytes(val) as f64), 10 => PropValue::Bool(val[0] != 0),
            8 => { let hi = p.slot("data.val2")?.d; PropValue::Float(f64::from_le_bytes([val[0], val[1], val[2], val[3], hi[0], hi[1], hi[2], hi[3]])) }
            5 => { let d = p.raw("data.pointer").unwrap_or(&[]); match p.int("subtype") {
                1 => PropValue::Floats(cast::<i32>(d, n, "array property").ok()?.into_iter().map(|x| x as f64).collect()), 2 => PropValue::Floats(cast::<f32>(d, n, "array property").ok()?.into_iter().map(|x| x as f64).collect()),
                8 => PropValue::Floats(cast::<f64>(d, n, "array property").ok()?), 10 => PropValue::Floats(cast::<u8>(d, n, "array property").ok()?.into_iter().map(|x| (x != 0) as u8 as f64).collect()), _ => return None } }
            // Something Xen3D has no datablock for is kept by name.
            7 => self.pointer(p.owner, p.ptr("data.pointer"), &format!("custom property '{}'", p.str("name"))).or_else(|| p.to("data.pointer").map(|v| PropValue::Str(v.id_name()))).unwrap_or(PropValue::None),
            _ => return None,
        })
    }

    pub fn materials(&self, v: &View, field: &str, n: usize) -> Result<Vec<Option<Id<Material>>>> {
        Ok(v.ptrs(field, n)?.into_iter().map(|p| match self.data_ref(v.owner, p) { Some(DataRef::Material(m)) => Some(m), _ => None }).collect())
    }
    pub fn object_ref(&self, v: &View, field: &str) -> Option<Id<Object>> { match self.data_ref(v.owner, v.ptr(field)) { Some(DataRef::Object(o)) => Some(o), _ => None } }

    // --- objects
    fn trs(&self, v: &View, f: [&str; 6]) -> Trs {
        let [loc, rot, quat, axis, angle, scale] = f; let q = v.opt_floats::<4>(quat).unwrap_or([1.0, 0.0, 0.0, 0.0]); let a: [f32; 3] = v.opt_floats(axis).unwrap_or([0.0, 1.0, 0.0]);
        Trs { location: vec3(v.floats(loc)), mode: rotation_mode(v.int("rotmode")), euler: vec3(v.floats(rot)), quat: Quat::from_xyzw(q[1], q[2], q[3], q[0]), axis_angle: [v.f32(angle), a[0], a[1], a[2]], scale: vec3(v.opt_floats(scale).unwrap_or([1.0; 3])) }
    }
    fn object(&self, v: &View<'a>) -> Result<Object> {
        let name = v.id_name(); let mut o = Object::new(&name, ObjectData::Empty);
        if v.ptr("data") != 0 {
            o.data = match self.data_ref(v.owner, v.ptr("data")) {
                Some(DataRef::Mesh(i)) => ObjectData::Mesh(i), Some(DataRef::Curve(i)) => ObjectData::Curve(i), Some(DataRef::Light(i)) => ObjectData::Light(i), Some(DataRef::Camera(i)) => ObjectData::Camera(i), Some(DataRef::Armature(i)) => ObjectData::Armature(i), Some(DataRef::Block(i)) => ObjectData::Block(i),
                _ if v.int("type") == 0 => ObjectData::Empty,
                _ => { let k = self.f.find(v.owner, v.ptr("data")).map(|b| kind_name(&self.f.blocks[b as usize].code)).unwrap_or("missing"); self.note(format!("object '{name}' holds {k} data, which is not imported: it is an empty here")); ObjectData::Empty }
            };
        }
        o.parent = self.object_ref(v, "parent"); o.parent_inverse = self.mat4(v, "parentinv");
        if o.parent.is_none() && v.ptr("parent") != 0 { self.note(format!("the parent of object '{name}' is not in this file")); }
        let mut skin = false;
        if o.parent.is_some() { match v.int("partype") & 15 {
            0 => {} 7 => o.parent_bone = Some(v.str("parsubstr")).filter(|s| !s.is_empty()), 4 => skin = true,
            _ => self.note(format!("object '{name}' is parented to vertices: it follows the parent object instead")),
        } }
        o.trs = self.trs(v, ["loc", "rot", "quat", "rotAxis", "rotAngle", "size"]);
        o.delta = self.trs(v, ["dloc", "drot", "dquat", "drotAxis", "drotAngle", "dscale"]);
        self.fill(&mut o.props, v, &format!("object '{name}'"));
        if skin && matches!(o.data, ObjectData::Mesh(_)) {
            let mut m = Modifier::new("Armature (parent)", "ARMATURE")?; if let Some(p) = o.parent { m.props.set_raw("object", DataRef::Object(p)); }
            self.note(format!("object '{name}' is deformed through its armature parent: added as the modifier 'Armature (parent)'")); o.modifiers.push(m);
        }
        for m in v.list("modifiers")? { if let Some(m) = self.modifier(&m, &name)? { o.modifiers.push(m); } }
        o.constraints = self.constraints(v, "constraints", &format!("object '{name}'"))?;
        if let Some(p) = v.to("pose") {
            for c in p.list("chanbase")? {
                let what = format!("bone '{}' of '{name}'", c.str("name"));
                let mut b = PoseBone { trs: self.trs(&c, ["loc", "eul", "quat", "rotAxis", "rotAngle", "size"]), props: PropBag::new("types/PoseBone"), ..Default::default() };
                self.fill(&mut b.props, &c, &what); if let Some(t) = c.to("custom_tx") { b.props.set_raw("custom_shape_transform", t.str("name")); }
                b.constraints = self.constraints(&c, "constraints", &what)?.into(); b.custom = self.custom(&c, "prop"); o.pose.insert(c.str("name"), b);
            }
        }
        let slots = usize::try_from(v.int("totcol")).unwrap_or(0);
        if let (Some(bits), Ok(m)) = (v.raw("matbits"), self.materials(v, "mat", slots)) { for (i, m) in m.into_iter().enumerate() { if bits.get(i).is_some_and(|b| *b != 0) { o.material_overrides.insert(i as u32, m); } } }
        o.custom = self.custom(v, "id.properties"); self.cycles_extra(v, &mut o.props); o.anim = self.anim(v, "", &format!("object '{name}'"))?;
        self.object_groups(v, &mut o, &format!("object '{name}'"))?;
        if v.ptr("shader_fx.first") != 0 { self.note(format!("object '{name}' has grease pencil effects: not imported")); }
        Ok(o)
    }
    /// Add-on settings kept as raw named values, e.g. "cycles.is_caustics_caster".
    fn cycles_extra(&self, v: &View<'a>, bag: &mut PropBag) {
        for f in ["id.system_properties", "id.properties"] { if let Some(g) = v.to(f) { for p in g.list("data.group").unwrap_or_default() { if p.str("name") == "cycles" { let mut o = CustomProps::new(); self.group(&p, "cycles.", 0, &mut o); for (k, x) in o { bag.set_raw(&k, x); } } } } }
    }
    fn modifier(&self, v: &View<'a>, object: &str) -> Result<Option<Modifier>> {
        let name = v.str("modifier.name"); let kind = map::name_of("parts/Modifier", "type", v.int("modifier.type")); let what = format!("modifier '{name}' of '{object}'");
        if kind.is_empty() || schema::type_def(&format!("modifiers/{kind}")).is_none() { self.note(format!("{what} has type {} ({}), which is not imported", v.int("modifier.type"), v.kind())); return Ok(None); }
        let mut m = Modifier::new(&name, kind)?; self.fill(&mut m.props, v, &what);
        m.show_viewport = m.props.bool("show_viewport"); m.show_render = m.props.bool("show_render");
        match kind {
            "NODES" => {
                if let Some(DataRef::NodeGroup(g)) = self.data_ref(v.owner, v.ptr("node_group")) { m.node_group = Some(g); }
                if let Some(g) = v.to("settings.properties") { self.nodes_inputs(&g, v.to("node_group"), &mut m.props); }
                if v.int("bakes_num") > 0 && v.array("bakes", v.int("bakes_num") as usize)?.iter().any(|b| b.ptr("packed") != 0) { self.note(format!("{what}: packed bakes are not imported")); }
            }
            "HOOK" => {
                m.props.set_raw("matrix_inverse", row_major(&self.mat4(v, "parentinv"))); let n = usize::try_from(v.int("totindex")).unwrap_or(0);
                if let Some(d) = v.raw("indexar") { m.props.set_raw("vertex_indices", PropValue::Floats(cast::<i32>(d, n, "hook vertices")?.into_iter().map(|x| x as f64).collect())); }
            }
            "MULTIRES" => self.note(format!("{what}: sculpted multires detail is not imported")),
            "SURFACE_DEFORM" | "MESH_DEFORM" | "LAPLACIANDEFORM" => self.note(format!("{what}: its binding is not imported; it has to be bound again")),
            "CORRECTIVE_SMOOTH" if m.props.str("rest_source") == "BIND" => self.note(format!("{what}: its bound rest shape is not imported; it has to be bound again")),
            "CLOTH" | "FLUID" | "DYNAMIC_PAINT" => { self.modifier_groups(v, &mut m, &what)?; self.note(format!("{what}: its simulation cache is not imported")); }
            "PARTICLE_SYSTEM" => if let Some(p) = v.to("psys") { m.props.set_raw("particle_system", p.str("name")); },
            "EXPLODE" => { let g = v.f.view(v.owner).map(|o| self.group_names(&o)).unwrap_or_default(); self.fill_groups(&mut m.props, v, &what, &g); }
            _ => {}
        }
        for (field, key) in [("curfalloff", "falloff_curve"), ("cmap_curve", "map_curve"), ("curve_profile", "custom_profile"), ("custom_profile", "custom_profile")] {
            let Some(c) = v.to(field) else { continue };
            if c.kind() == "CurveMapping" { m.props.set_raw(key, PropValue::Curves(self.curve_mapping(&c)?)); }
            else if c.kind() == "CurveProfile" { m.props.set_raw(key, PropValue::Curves(profile(&c)?)); }
        }
        Ok(Some(m))
    }
    /// Group inputs of a Geometry Nodes modifier, under Blender's classic names: "Socket_2", "Socket_2_use_attribute", "Socket_2_attribute_name".
    fn nodes_inputs(&self, g: &View<'a>, tree: Option<View<'a>>, bag: &mut PropBag) {
        let mut o = CustomProps::new(); self.group(g, "", 0, &mut o);
        for (k, v) in o {
            let k = k.strip_prefix("inputs.").or(k.strip_prefix("outputs.")).unwrap_or(&k);
            if k.starts_with("panels.") { continue; }
            let (s, what) = [(".value", ""), (".attribute_name", "_attribute_name"), (".type", "_use_attribute")].into_iter().find_map(|(a, b)| k.strip_suffix(a).map(|s| (s, b))).unwrap_or((k, ""));
            let v = match v {
                PropValue::Int(i) if what == "_use_attribute" || s.ends_with("_use_attribute") => PropValue::Bool(i == 1),
                // Menus are stored by number.
                PropValue::Int(i) if what.is_empty() => tree.and_then(|t| self.menu_items(&t, s, 0)?.get(&i).cloned()).map(PropValue::Str).unwrap_or(v), _ => v,
            };
            bag.set_raw(&format!("{s}{what}"), v);
        }
    }
    fn constraints(&self, v: &View<'a>, list: &str, owner: &str) -> Result<Vec<Constraint>> {
        let mut o = vec![];
        for c in v.list(list)? {
            let name = c.str("name"); let kind = map::name_of("parts/Constraint", "type", c.int("type")); let what = format!("constraint '{name}' of {owner}");
            if schema::type_def(&format!("constraints/{kind}")).is_none() { self.note(format!("{what} has the unknown type {}: not imported", c.int("type"))); continue; }
            let mut props = PropBag::new(format!("constraints/{kind}")); self.fill(&mut props, &c, &what);
            if kind == "CHILD_OF" { props.set_raw("inverse_matrix", row_major(&self.mat4(&c, "data>invmat"))); }
            if kind == "ACTION" && let Some(a) = c.to("data>act") && let Some(s) = self.slots(&a)?.get(&c.int("data>action_slot_handle")) { props.set_raw("action_slot", s.as_str()); }
            let targets = if kind == "ARMATURE" { c.list("data>targets")?.iter().map(|t| ConstraintTarget { object: self.object_ref(t, "tar"), bone: t.str("subtarget"), weight: t.f32("weight") }).collect() } else { vec![] };
            o.push(Constraint { name, kind: kind.into(), mute: props.bool("mute"), influence: props.f32("influence"), props, targets });
        }
        Ok(o)
    }

    // --- armatures
    fn armature(&self, v: &View<'a>) -> Result<Armature> {
        let name = v.id_name(); let mut cols: HashMap<u64, Vec<String>> = HashMap::new();
        // One list with the order kept (5.x), or an array of pointers (4.x).
        let mut found = if v.has("collections") { v.list("collections")? } else { vec![] };
        if found.is_empty() { for c in v.ptrs("collection_array", usize::try_from(v.int("collection_array_num")).unwrap_or(0)).unwrap_or_default() { found.push(v.follow(c).ok_or_else(|| invalid(format!("a bone collection of '{name}' is missing")))?); } }
        for c in found { for m in c.list("bones")? { cols.entry(m.ptr("bone")).or_default().push(c.str("name")); } }
        let mut bones = vec![]; let mut stack: Vec<(u64, Option<String>)> = vec![]; let mut seen = HashSet::new();
        let push = |v: &View, list: &str, parent: Option<String>, stack: &mut Vec<(u64, Option<String>)>| { stack.push((v.ptr(&format!("{list}.first")), parent)); };
        push(v, "bonebase", None, &mut stack);
        while let Some((mut at, parent)) = stack.pop() {
            while at != 0 {
                if !seen.insert(at) { return Err(invalid(format!("the bones of armature '{name}' loop"))); }
                let b = v.follow(at).ok_or_else(|| invalid(format!("a bone of armature '{name}' is missing")))?; let n = b.str("name"); let mut props = PropBag::new("types/Bone");
                self.fill(&mut props, &b, &format!("bone '{n}' of '{name}'"));
                for (k, f) in [("bbone_custom_handle_start", "bbone_prev"), ("bbone_custom_handle_end", "bbone_next")] { if let Some(t) = b.to(f) { props.set_raw(k, t.str("name")); } }
                let layers = if cols.is_empty() && b.has("layer") && self.f.version < 400 { (0..32).filter(|i| b.int("layer") >> i & 1 == 1).map(|i| format!("Layer {}", i + 1)).collect() } else { cols.remove(&at).unwrap_or_default() };
                bones.push(Bone { parent: parent.clone(), use_connect: b.int("flag") & 16 != 0, head: vec3(b.floats("arm_head")), tail: vec3(b.floats("arm_tail")), roll: b.f32("arm_roll"), use_deform: props.bool("use_deform"), head_radius: b.f32("rad_head"), tail_radius: b.f32("rad_tail"), envelope_distance: b.f32("dist"),
                    inherit_scale: props.str("inherit_scale").into(), use_inherit_rotation: props.bool("use_inherit_rotation"), use_local_location: props.bool("use_local_location"), collections: layers, props, custom: self.custom(&b, "prop"), name: n.clone() });
                push(&b, "childbase", Some(n), &mut stack); at = b.ptr("next");
            }
        }
        let mut names = HashSet::new(); if let Some(b) = bones.iter().find(|b| !names.insert(b.name.clone())) { return Err(invalid(format!("armature '{name}' has two bones named '{}'", b.name))); }
        let mut props = PropBag::new("types/Armature"); self.fill(&mut props, v, &format!("armature '{name}'"));
        let mut a = Armature { rest_position: props.str("pose_position") == "REST", bones, props, anim: self.anim(v, "", &format!("armature '{name}'"))?, custom: self.custom(v, "id.properties"), name };
        // The tree of collections is kept where a plain list of names does not say it all.
        let sets = if v.has("collections") { v.list("collections")? } else { vec![] }; let n = sets.len(); let roots = usize::try_from(v.int("collection_root_count")).unwrap_or(n).min(n);
        fn branch(l: &[View], i: usize, left: &mut usize) -> Option<serde_json::Value> { *left = left.checked_sub(1)?; let c = l.get(i)?; let f = c.int("flags"); let (a, k) = (usize::try_from(c.int("child_index")).ok()?, usize::try_from(c.int("child_count")).ok()?); if k > 0 && a <= i { return None; } let kids: Vec<_> = (a..a.checked_add(k)?).map(|j| branch(l, j, left)).collect::<Option<_>>()?; Some(serde_json::json!({ "n": c.str("name"), "v": f & 1 != 0, "s": f & 16 != 0, "e": f & 32 != 0, "k": kids })) }
        if sets.iter().any(|c| c.int("child_count") > 0 || c.ptr("bones.first") == 0 || c.int("flags") & 17 != 1) { let mut left = n; match (0..roots).map(|i| branch(&sets, i, &mut left)).collect::<Option<Vec<_>>>() { Some(t) => { a.custom.insert("_xen:collections".into(), serde_json::Value::from(t).to_string().into()); } None => self.note(format!("the bone collections of '{}' do not form a tree: imported as a list", a.name)) } }
        a.sort_bones(); Ok(a)
    }

    // --- small datablocks
    fn material(&self, v: &View<'a>) -> Result<Material> {
        let name = v.id_name(); let what = format!("material '{name}'"); let mut props = PropBag::new("types/Material"); self.fill(&mut props, v, &what); self.cycles_extra(v, &mut props);
        let (tree, anim) = self.owned_tree(v, &what)?; if v.ptr("gp_style") != 0 { self.note(format!("{what}: grease pencil settings are not imported")); }
        Ok(Material { use_nodes: self.use_nodes(v), tree, props, anim, custom: self.custom(v, "id.properties"), name })
    }
    fn use_nodes(&self, v: &View) -> bool { self.f.version >= 500 || v.int("use_nodes") != 0 }
    fn owned_tree(&self, v: &View<'a>, what: &str) -> Result<(NodeTree, AnimData)> {
        let mut anim = self.anim(v, "", what)?; let Some(t) = v.to("nodetree") else { return Ok((NodeTree::default(), anim)) };
        let a = self.anim(&t, "node_tree.", what)?; anim.drivers.extend(a.drivers); if anim.action.is_none() { anim.action = a.action; anim.action_slot = a.action_slot; } else if a.action.is_some() { self.note(format!("{what} and its node tree have separate actions: the node tree's is not imported")); }
        Ok((self.tree(&t, what)?.0, anim))
    }
    fn world(&self, v: &View<'a>) -> Result<World> {
        let name = v.id_name(); let what = format!("world '{name}'"); let mut props = PropBag::new("types/World"); self.fill(&mut props, v, &what); self.cycles_extra(v, &mut props); let (tree, anim) = self.owned_tree(v, &what)?;
        Ok(World { use_nodes: self.use_nodes(v), tree, props, anim, custom: self.custom(v, "id.properties"), name })
    }
    fn light(&self, v: &View<'a>) -> Result<Light> {
        let name = v.id_name(); let what = format!("light '{name}'"); let mut kind = map::name_of("parts/Light", "type", v.int("type"));
        if kind.is_empty() { self.note(format!("{what} has an old type ({}): imported as a point light", v.int("type"))); kind = "POINT"; }
        let mut props = PropBag::new(format!("types/Light_{kind}")); self.fill(&mut props, v, &what); self.cycles_extra(v, &mut props);
        if !v.has("radius") && v.has("soft") { props.set_raw("shadow_soft_size", v.f32("soft")); }
        if !v.has("energy_new") { props.set_raw("energy", v.f32("energy")); }
        let (tree, anim) = self.owned_tree(v, &what)?;
        Ok(Light { kind: kind.into(), props, use_nodes: if self.f.version >= 500 { !tree.nodes.is_empty() } else { v.int("use_nodes") != 0 }, tree, anim, custom: self.custom(v, "id.properties"), name })
    }
    fn camera(&self, v: &View<'a>) -> Result<Camera> {
        let name = v.id_name(); let what = format!("camera '{name}'"); let (mut props, mut dof) = (PropBag::new("types/Camera"), PropBag::new("types/DOF"));
        self.fill(&mut props, v, &what); self.fill(&mut dof, v, &what); self.cycles_extra(v, &mut props);
        if v.ptr("bg_images.first") != 0 { self.note(format!("{what}: background images are not imported")); }
        Ok(Camera { props, dof, anim: self.anim(v, "", &what)?, custom: self.custom(v, "id.properties"), name })
    }
    fn collection(&self, v: &View<'a>, root: bool) -> Result<Collection> {
        let name = if root { "Scene Collection".into() } else { v.id_name() };
        let objects = v.list("gobject")?.iter().filter_map(|c| self.object_ref(c, "ob")).collect();
        let children = v.list("children")?.iter().filter_map(|c| match self.data_ref(c.owner, c.ptr("collection")) { Some(DataRef::Collection(i)) => Some(i), _ => None }).collect();
        Ok(Collection { objects, children, hide_render: map::flag(v, "Collection", "hide_render"), hide_viewport: map::flag(v, "Collection", "hide_viewport"), custom: self.custom(v, "id.properties"), name, instance_offset: vec3(v.floats("dupli_ofs")) })
    }
    fn image(&self, v: &View<'a>) -> Result<Image> {
        let name = v.id_name(); let what = format!("image '{name}'"); let mut props = PropBag::new("types/Image"); self.fill(&mut props, v, &what);
        let source = props.str("source").to_string(); let mut packed = None;
        let list = if v.has("packedfiles") { v.list("packedfiles")? } else { vec![] };
        for (i, p) in list.iter().enumerate() {
            let Some(q) = p.to("packedfile") else { continue }; if i > 0 { self.note(format!("{what}: only the first of {} packed files is imported", list.len())); break; }
            packed = Some(std::sync::Arc::new(cast::<u8>(q.raw("data").unwrap_or(&[]), usize::try_from(q.int("size")).unwrap_or(0), &what)?));
        }
        let mut img = Image { filepath: v.str(if v.has("filepath") { "filepath" } else { "name" }), colorspace: v.str("colorspace_settings.name"), alpha_mode: props.str("alpha_mode").into(), file_channels: 4, pixels: None, width: 0, height: 0, packed, custom: self.custom(v, "id.properties"), source, props, name };
        match img.source.as_str() {
            "GENERATED" => {
                let tiles = if v.has("tiles") { v.list("tiles")? } else { vec![] }; let t = tiles.first().filter(|t| t.has("gen_x")).unwrap_or(v);
                let (w, h) = (t.int("gen_x").clamp(0, 65536) as u32, t.int("gen_y").clamp(0, 65536) as u32); let float = t.int("gen_flag") & 1 != 0; let c = t.floats("gen_color");
                for (k, x) in [("generated_width", PropValue::Int(w as i64)), ("generated_height", PropValue::Int(h as i64)), ("use_generated_float", PropValue::Bool(float)), ("generated_color", PropValue::from(c)), ("generated_type", PropValue::from(match t.int("gen_type") { 1 => "UV_GRID", 2 => "COLOR_GRID", _ => "BLANK" }))] { if schema::default_of("types/Image", k) != Some(&x) { img.props.set_raw(k, x); } }
                if w as u64 * h as u64 > 1 << 28 { self.note(format!("{what} is {w}x{h}, too large to generate: it has no pixels")); (img.width, img.height) = (w, h); }
                else {
                    self.spend(w as usize * h as usize, if float { 16 } else { 4 })?; let g = Image::generated(&img.name, w, h, c, float); (img.width, img.height, img.pixels) = (w, h, g.pixels);
                    if t.int("gen_type") != 0 { self.note(format!("{what}: the test-grid pattern is not drawn; it is one colour")); }
                }
            }
            s => {
                if s != "FILE" && s != "VIEWER" { self.note(format!("{what} is a {s} image: only its settings and path are imported")); }
                if let Some((w, h, c)) = img.packed.as_ref().and_then(|p| crate::size::of(p)) { (img.width, img.height, img.file_channels) = (w, h, c); }
            }
        }
        Ok(img)
    }

    /// What each view layer changes, and the selection of the current one.
    fn view_layers(&self, v: &View<'a>, d: &mut Document) -> Result<()> {
        let layers = v.list("view_layers")?; let now = layers.iter().position(|l| Some(l.block) == self.layer).unwrap_or(0); let mut out = vec![]; let mut plain = layers.len() == 1;
        for l in &layers {
            let mut sets = [vec![], vec![], vec![]]; let mut stack = l.list("layer_collections")?; let mut budget = self.f.blocks.len();
            while let Some(c) = stack.pop() {
                budget = budget.checked_sub(1).ok_or_else(|| invalid("the view layer's collections loop"))?; stack.extend(c.list("layer_collections")?);
                let Some(DataRef::Collection(i)) = self.data_ref(c.owner, c.ptr("collection")) else { continue }; let Some(col) = d.collections.get(i) else { continue };
                for (s, k) in sets.iter_mut().zip(["exclude", "holdout", "indirect_only"]) { if map::flag(&c, "LayerCollection", k) { s.push(col.name.clone()); } }
            }
            let over = match self.data_ref(l.owner, l.ptr("mat_override")) { Some(DataRef::Material(m)) => d.materials.get(m).map(|m| m.name.clone()), _ => None }.unwrap_or_default(); let name = l.str("name"); let used = l.int("flag") & 1 != 0;
            plain &= used && over.is_empty() && sets.iter().all(|s| s.is_empty()) && name == "ViewLayer"; let [exclude, holdout, indirect] = sets; out.push(serde_json::json!({ "name": name, "use": used, "exclude": exclude, "holdout": holdout, "indirect": indirect, "override": over }));
        }
        // The current layer's settings are the scene's, the others wait under their names.
        for (i, l) in layers.iter().enumerate() {
            let what = format!("view layer '{}'", l.str("name")); let mut b = PropBag::new("types/ViewLayer"); self.fill(&mut b, l, &what); for k in ["use", "material_override", "world_override", "name"] { b.values.remove(k); }
            for (f, k, two) in [("aovs", "_xen:aovs", true), ("lightgroups", "_xen:lightgroups", false)] { let r: Vec<Vec<String>> = l.list(f)?.iter().map(|x| { let mut r = vec![x.str("name")]; if two { r.push(if x.int("type") == 0 { "VALUE" } else { "COLOR" }.into()); } r }).collect(); if !r.is_empty() { b.values.insert(k.into(), serde_json::to_string(&r).unwrap_or_default().into()); } }
            let mut c = PropBag::new("types/CyclesRenderLayerSettings"); for f in ["system_properties", "id_properties"] { if !c.values.is_empty() { break; } for g in l.to(f).map_or(Ok(vec![]), |g| g.list("data.group"))?.iter().filter(|g| g.str("name") == "cycles" && g.int("type") == 6) { for p in g.list("data.group")? { let n = p.str("name"); if let Some(x) = self.idprop(&p) { let on = ["use_", "pass_", "denoising_store"].iter().any(|s| n.starts_with(s)); c.values.insert(n, match x.as_i64() { Some(i) if on => PropValue::Bool(i != 0), _ => x }); } } } }
            if l.ptr("world_override") != 0 { self.note(format!("{what}: its world override is not imported")); }
            for (k, b) in [("ViewLayer", b), ("CyclesRenderLayerSettings", c)] { if i == now { d.scene.settings.insert(k.into(), b); } else if !b.values.is_empty() { d.scene.nested.insert(format!("{k}@{}", l.str("name")), b); } }
        }
        if !plain && !out.is_empty() { d.scene.custom.insert("_xen:layers".into(), serde_json::json!({ "active": out[now]["name"], "layers": out }).to_string().into()); }
        let Some(l) = layers.get(now).filter(|_| self.main == Some(v.block)) else { return Ok(()) }; let name = |b: &View<'a>| self.object_ref(b, "object").and_then(|o| d.objects.get(o)).map(|o| o.name.clone()); let bases = l.list("object_bases")?;
        let picked = |bit: i64| -> Vec<String> { bases.iter().filter(|b| b.int("flag") & bit != 0).filter_map(name).collect() }; let (selected, hidden) = (picked(1), picked(256)); let active = l.to("basact").and_then(|b| name(&b));
        let mut fake: Vec<(i64, String)> = vec![]; for (b, r) in &self.refs {
            let kind = match r { DataRef::Object(_) => 0, DataRef::Mesh(_) => 1, DataRef::Material(_) => 2, DataRef::Image(_) => 3, DataRef::Light(_) => 4, DataRef::Camera(_) => 5, DataRef::World(_) => 6, DataRef::Armature(_) => 7, DataRef::Action(_) => 8, DataRef::Curve(_) => 9, DataRef::Collection(_) => 10, DataRef::NodeGroup(_) => 11, DataRef::Block(_) => 13, DataRef::Scene => continue };
            let x = self.f.view(*b)?; if x.int("id.flag") & 512 != 0 { fake.push((kind, x.id_name())); }
        }
        fake.sort(); let texts: serde_json::Map<String, serde_json::Value> = self.f.id_blocks(b"TX").iter().map(|b| { let v = self.f.view(*b)?; let l: Vec<String> = v.list("lines")?.iter().map(|x| x.str("line")).collect(); Ok((v.id_name(), serde_json::json!({ "text": l.join("\n"), "module": v.int("flags") & 16 != 0, "fake": true }))) }).collect::<Result<_>>()?;
        d.scene.custom.insert("_xen:state".into(), serde_json::json!({ "selected": selected, "active": active, "hidden": hidden, "fake": fake, "texts": texts }).to_string().into()); Ok(())
    }

    // --- scene
    fn scene(&self, v: &View<'a>, d: &mut Document) -> Result<()> {
        d.scene.name = v.id_name(); d.scene.frame = v.int("r.cfra") as f32 + v.f32("r.subframe"); d.scene.camera = self.object_ref(v, "camera");
        d.scene.world = match self.data_ref(v.owner, v.ptr("world")) { Some(DataRef::World(w)) => Some(w), _ => None };
        for k in SCENE_SETTINGS.into_iter().filter(|k| !matches!(*k, "ViewLayer" | "CyclesRenderLayerSettings")) { if let Some(b) = d.scene.settings.get_mut(k) { self.fill(b, v, "scene"); } }
        // Which light setup counts depends on the kind of shading; empty means Blender's default.
        let s = "display.shading"; if let Some(b) = d.scene.settings.get_mut("View3DShading") { let f = if matches!(b.str("type"), "MATERIAL" | "RENDERED") { "lookdev_light" } else if b.str("light") == "MATCAP" { "matcap" } else { "studio_light" }; let n = v.str(&format!("{s}.{f}")); if !n.is_empty() { b.set_raw("studio_light", n); } else if f == "matcap" { b.set_raw("studio_light", "basic_bright.exr"); } }
        // Cycles' settings are named values.
        for f in ["id.system_properties", "id.properties"] {
            let Some(g) = v.to(f) else { continue };
            for c in g.list("data.group")?.iter().filter(|p| p.str("name") == "cycles" && p.int("type") == 6) {
                let b = d.scene.settings.get_mut("CyclesRenderSettings").ok_or_else(|| XenError::invalid("the document has no Cycles settings"))?;
                for p in c.list("data.group")? {
                    let (n, Some(mut x)) = (p.str("name"), self.idprop(&p)) else { continue }; let Some(def) = schema::prop("types/CyclesRenderSettings", &n) else { self.note(format!("Cycles setting '{n}' does not exist in Blender 5.2: skipped")); continue };
                    if def.kind == "ENUM" && let Some(i) = x.as_i64() { let s = map::name_of("types/CyclesRenderSettings", &n, i); if s.is_empty() { self.note(format!("Cycles setting '{n}' has the unknown value {i}; the default is used")); continue; } x = s.into(); }
                    match def.coerce(x) { Ok(x) => if def.default != x { b.set_raw(&n, x); }, Err(e) => self.note(format!("Cycles setting '{n}': {e}")) }
                }
            }
        }
        if v.int("view_settings.flag") & 1 != 0 && let Some(c) = v.to("view_settings.curve_mapping") { let c = self.curve_mapping(&c)?; if let Some(b) = d.scene.settings.get_mut("ColorManagedViewSettings") { b.set_raw("curve_mapping", PropValue::Curves(c)); } }
        d.scene.custom = self.custom(v, "id.properties");
        for m in v.list("markers")? { d.scene.markers.push(Marker { name: m.str("name"), frame: m.int("frame") as i32, select: m.int("flag") & 1 != 0, camera: self.object_ref(&m, "camera") }); }
        d.scene.anim = self.anim(v, "", "the scene")?; d.scene.nested = self.groups(v, crate::blocks::SCENE, "the scene", &[]);
        if let Some(DataRef::NodeGroup(g)) = self.data_ref(v.owner, v.ptr("compositing_node_group")) { d.scene.compositor = Some(g); }
        for (f, w) in [("ed>seqbase.first", "video sequences"), ("nodetree", "the compositor nodes of an old file"), ("set", "the background scene")] { if v.ptr(f) != 0 { self.note(format!("{w} of the scene: not imported")); } }
        if let Some(c) = v.to("master_collection") { *d.collections.get_mut(d.scene.root).ok_or_else(|| XenError::invalid("the document has no root collection"))? = self.collection(&c, true)?; }
        self.view_layers(v, d)?;
        let layers = v.list("view_layers")?;
        if let Some(l) = layers.iter().position(|l| Some(l.block) == self.layer).or(Some(0)).and_then(|i| layers.get(i)).filter(|_| self.main == Some(v.block)) {
            let mut stack = l.list("layer_collections")?; let mut budget = self.f.blocks.len();
            while let Some(c) = stack.pop() {
                budget = budget.checked_sub(1).ok_or_else(|| invalid("the view layer's collections loop"))?;
                let inner = c.list("layer_collections")?; if inner.iter().any(|x| x.block == c.block) { return Err(invalid("the view layer's collections loop")); } stack.extend(inner);
                let Some(DataRef::Collection(i)) = self.data_ref(c.owner, c.ptr("collection")) else { continue }; let Some(col) = d.collections.get_mut(i) else { continue };
                if map::flag(&c, "LayerCollection", "exclude") { col.hide_render = true; col.hide_viewport = true; self.note(format!("collection '{}' is excluded from the view layer: hidden here", col.name)); }
            }
        }
        Ok(())
    }
}

pub(crate) fn row_major(m: &Mat4) -> PropValue { PropValue::Floats(m.transpose().to_cols_array().iter().map(|x| *x as f64).collect()) }
fn rotation_mode(r: i64) -> RotationMode { match r { 0 => RotationMode::Quaternion, -1 => RotationMode::AxisAngle, 2 => RotationMode::Xzy, 3 => RotationMode::Yxz, 4 => RotationMode::Yzx, 5 => RotationMode::Zxy, 6 => RotationMode::Zyx, _ => RotationMode::Xyz } }
fn kind_name(code: &[u8; 4]) -> &'static str {
    match &code[..2] { b"TE" => "texture", b"TX" => "text", b"LT" => "lattice", b"MB" => "metaball", b"SK" => "speaker", b"LP" => "light probe", b"VO" => "volume", b"GD" | b"GP" => "grease pencil", b"PT" => "point cloud", b"SO" => "sound", b"VF" => "font", b"LI" => "library", b"PA" => "particle settings",
        b"MC" => "movie clip", b"MS" => "mask", b"CF" => "cache file", b"LS" => "line style", b"NT" => "node group", b"CU" => "surface", b"ID" => "linked", b"OB" => "object", b"GR" => "collection", _ => "unknown" }
}

/// Reads a .blend file. The strings name everything that was skipped or changed.
pub fn load(path: impl AsRef<std::path::Path>) -> Result<(Document, Vec<String>)> {
    let p = path.as_ref(); let f = BlendFile::open(p)?;
    let (mut d, n) = document(&f).map_err(|e| XenError::file(p, e))?; d.filepath = Some(p.to_path_buf()); Ok((d, n))
}
pub fn load_bytes(bytes: Vec<u8>) -> Result<(Document, Vec<String>)> { document(&BlendFile::parse(bytes)?) }

pub fn document(f: &BlendFile) -> Result<(Document, Vec<String>)> {
    if f.version < 280 { return Err(XenError::unsupported(format!(".blend files from Blender {}.{} (before 2.80); save it once in a newer Blender", f.version / 100, f.version % 100))); }
    let mut surfaces = HashSet::new(); for b in f.id_blocks(b"OB") { let v = f.view(b)?; if v.int("type") == 3 && let Some(d) = v.to("data") { surfaces.insert(d.id_name()); } }
    let mut l = Loader { f, surfaces, main: None, layer: f.blocks.iter().position(|b| &b.code == b"GLOB").and_then(|g| f.view(g as u32).ok()).map(|g| g.ptr("cur_view_layer")).and_then(|p| f.find(u32::MAX, p)), refs: HashMap::new(), notes: Mutex::new(vec![]), spent: AtomicU64::new(0) };
    // Handles are handed out first (pools number items in insertion order), so datablocks can refer to each other in any order.
    let (ob, me, ma, im, la, ca, wo, ar, ac, gr) = (f.id_blocks(b"OB"), f.id_blocks(b"ME"), f.id_blocks(b"MA"), f.id_blocks(b"IM"), f.id_blocks(b"LA"), f.id_blocks(b"CA"), f.id_blocks(b"WO"), f.id_blocks(b"AR"), f.id_blocks(b"AC"), f.id_blocks(b"GR"));
    let cu = f.id_blocks(b"CU"); let hair = f.id_blocks(b"CV"); let curves: Vec<u32> = cu.iter().chain(&hair).copied().collect();
    let mut nt = vec![];
    for b in f.id_blocks(b"NT") { let v = f.view(b)?; let k = v.str("idname"); if matches!(k.as_str(), "ShaderNodeTree" | "GeometryNodeTree" | "CompositorNodeTree") { nt.push(b); } else { l.note(format!("node group '{}' is a {k}: not imported", v.id_name())); } }
    let scenes = f.id_blocks(b"SC"); let current = f.blocks.iter().position(|b| &b.code == b"GLOB").and_then(|g| f.view(g as u32).ok()).map(|g| g.ptr("curscene")).and_then(|p| f.find(u32::MAX, p));
    let main = current.filter(|c| scenes.contains(c)).or(scenes.first().copied()); l.main = main; if let Some(s) = main { l.refs.insert(s, DataRef::Scene); }
    macro_rules! hand { ($v:expr, $k:ident, $first:expr) => { for (i, b) in $v.iter().enumerate() { l.refs.insert(*b, DataRef::$k(Id::from_raw((i + $first) as u32, 1))); } } }
    hand!(ob, Object, 0); hand!(me, Mesh, 0); hand!(ma, Material, 0); hand!(im, Image, 0); hand!(la, Light, 0); hand!(ca, Camera, 0); hand!(wo, World, 0); hand!(ar, Armature, 0); hand!(ac, Action, 0); hand!(curves, Curve, 0); hand!(gr, Collection, 1); hand!(nt, NodeGroup, 0);
    let pool: Vec<u32> = [b"LT", b"MB", b"VO", b"PT", b"TE", b"PA"].iter().flat_map(|c| f.id_blocks(c)).collect(); hand!(pool, Block, 0);
    let l = &l; let mut d = Document::new();
    fn all<'a, T: Send>(l: &Loader<'a>, b: &[u32], f: impl Fn(&View<'a>) -> Result<T> + Sync) -> Result<Vec<T>> { b.par_iter().map(|&i| f(&l.f.view(i)?)).collect() }
    macro_rules! put { ($pool:ident, $b:expr, $f:expr) => { for x in all(l, $b, $f)? { d.$pool.insert(x); } } }
    let ((meshes, objects), (hairs, rest)) = rayon::join(|| rayon::join(|| all(l, &me, |v| l.mesh(v)), || all(l, &ob, |v| l.object(v))), || rayon::join(|| all(l, &curves, |v| if v.kind() == "Curves" { l.hair(v) } else { l.curve(v) }), || all(l, &ac, |v| l.action(v))));
    for m in meshes? { d.meshes.insert(std::sync::Arc::new(m)); } for o in objects? { d.objects.insert(o); } for c in hairs? { d.curves.insert(c); } for a in rest? { d.actions.insert(a); }
    put!(materials, &ma, |v| l.material(v)); put!(images, &im, |v| l.image(v)); put!(lights, &la, |v| l.light(v)); put!(cameras, &ca, |v| l.camera(v)); put!(worlds, &wo, |v| l.world(v)); put!(armatures, &ar, |v| l.armature(v)); put!(collections, &gr, |v| l.collection(v, false)); put!(node_groups, &nt, |v| l.node_group(v)); put!(blocks, &pool, |v| l.any_block(v));
    l.prefix_tree_actions(&mut d, &ma, &wo, &la)?;
    if let Some(s) = main {
        l.scene(&f.view(s)?, &mut d)?; let mut uid = d.scene.uid;
        for o in scenes.iter().filter(|o| **o != s) { let root = d.collections.insert(Collection { name: "Scene Collection".into(), ..Default::default() }); uid += 1; let mine = std::mem::replace(&mut d.scene, Scene { root, uid, ..Default::default() }); l.scene(&f.view(*o)?, &mut d)?; let other = std::mem::replace(&mut d.scene, mine); d.other_scenes.push(other); }
    } else { l.note("the file has no scene: its objects are not linked to one"); }
    no_loops("parents of object", d.objects.iter().map(|(i, o)| (i, o.name.clone(), o.parent.into_iter().collect())))?;
    no_loops("children of collection", d.collections.iter().map(|(i, c)| (i, c.name.clone(), c.children.clone())))?;
    no_loops("groups inside node group", d.node_groups.iter().map(|(i, g)| (i, g.name.clone(), g.tree.nodes.values().filter_map(|n| n.group).collect())))?;
    let mut n = l.notes.lock().unwrap_or_else(|e| e.into_inner()).clone(); if f.version < 502 { crate::old::update(&mut d, f.version as i64, &mut n); }
    for b in f.blocks.iter().enumerate().filter(|b| b.1.code[2..] == [0, 0]) {
        let v = || f.view(b.0 as u32).map(|v| v.id_name()).unwrap_or_default();
        match &b.1.code[..2] {
            b"SK" | b"LP" | b"GD" | b"GP" | b"SO" | b"MC" | b"MS" | b"CF" | b"LS" => n.push(format!("{} '{}' is not imported", kind_name(&b.1.code), v())),
            b"ID" => { let x = f.view(b.0 as u32)?; n.push(format!("'{}' is linked from another file ({}): not imported", x.str(if x.kind() == "ID" { "name" } else { "id.name" }), x.to(if x.kind() == "ID" { "lib" } else { "id.lib" }).map(|l| l.str(if l.has("filepath") { "filepath" } else { "name" })).unwrap_or_default())); }
            _ => {}
        }
    }
    if f.blocks.iter().any(|b| b.code.starts_with(b"SR") || b.code.starts_with(b"WS")) { n.push("window layout, workspaces, brushes and tool settings are not imported".into()); }
    let mut seen = HashSet::new(); n.retain(|x| seen.insert(x.clone())); n.sort(); Ok((d, n))
}

fn no_loops<T>(what: &str, items: impl Iterator<Item = (Id<T>, String, Vec<Id<T>>)>) -> Result<()> {
    let g: BTreeMap<Id<T>, (String, Vec<Id<T>>)> = items.map(|(i, n, v)| (i, (n, v))).collect(); let mut done: HashSet<Id<T>> = HashSet::new();
    for &start in g.keys() {
        let mut path: Vec<(Id<T>, usize)> = vec![(start, 0)]; let mut on: HashSet<Id<T>> = HashSet::from([start]);
        if done.contains(&start) { continue; }
        while let Some((i, k)) = path.last_mut() {
            let next = g.get(i).and_then(|x| x.1.get(*k)).copied(); *k += 1;
            match next { None => { done.insert(*i); on.remove(i); path.pop(); } Some(c) if on.contains(&c) => return Err(invalid(format!("the {what} '{}' loop", g[&c].0))), Some(c) if !done.contains(&c) => { on.insert(c); path.push((c, 0)); } _ => {} }
        }
    }
    Ok(())
}
/// A bevel profile's points, as one curve.
pub(crate) fn profile(c: &View) -> Result<CurveMap> {
    let pts = c.array("path", usize::try_from(c.int("path_len")).unwrap_or(0))?; let h = |x: i64| match x { 2 => "VECTOR", 0 => "FREE", 3 => "ALIGNED", _ => "AUTO" };
    Ok(CurveMap { curves: vec![pts.iter().map(|p| CurvePoint { x: p.f32("x"), y: p.f32("y"), handle: h(p.int("h1")).into() }).collect()], use_clip: true, clip_min: [0.0; 2], clip_max: [1.0; 2], extend: "HORIZONTAL".into() })
}
