//! Datablocks of the shared pool (lattices, metaballs, volumes, point clouds, textures, particle settings) and the settings groups that hang on
//! objects, modifiers and scenes.
use crate::{curve::count, file::*, load::*, map};
use std::collections::BTreeMap;
use xen_core::{block::*, block::Block, *};

/// Settings groups: the name they have here, the way to them from their owner's struct, and their type.
pub(crate) type Group = (&'static str, &'static str, &'static str);
pub(crate) const OBJECT: &[Group] = &[("rigid_body", "rigidbody_object", "types/RigidBodyObject"), ("rigid_body_constraint", "rigidbody_constraint", "types/RigidBodyConstraint"), ("soft_body", "soft", "types/SoftBodySettings"),
    ("soft_body.effector_weights", "soft>effector_weights", "types/EffectorWeights"), ("soft_body.point_cache", "soft>shared>pointcache", "types/PointCache"), ("field", "pd", "types/FieldSettings"), ("collision", "pd", "types/CollisionSettings")];
pub(crate) const SCENE: &[Group] = &[("rigidbody_world", "rigidbody_world", "types/RigidBodyWorld"), ("rigidbody_world.effector_weights", "rigidbody_world>effector_weights", "types/EffectorWeights"), ("rigidbody_world.point_cache", "rigidbody_world>shared>pointcache", "types/PointCache")];
pub(crate) const PARTICLES: &[Group] = &[("effector_weights", "effector_weights", "types/EffectorWeights"), ("force_field_1", "pd", "types/FieldSettings"), ("force_field_2", "pd2", "types/FieldSettings")];
pub(crate) fn of_modifier(kind: &str) -> &'static [Group] {
    match kind {
        "CLOTH" => &[("settings", "sim_parms", "types/ClothSettings"), ("settings.effector_weights", "sim_parms>effector_weights", "types/EffectorWeights"), ("collision_settings", "coll_parms", "types/ClothCollisionSettings"), ("point_cache", "point_cache", "types/PointCache")],
        "FLUID" => &[("domain_settings", "domain", "types/FluidDomainSettings"), ("domain_settings.effector_weights", "domain>effector_weights", "types/EffectorWeights"), ("flow_settings", "flow", "types/FluidFlowSettings"), ("effector_settings", "effector", "types/FluidEffectorSettings")],
        "DYNAMIC_PAINT" => &[("canvas_settings", "canvas", "types/DynamicPaintCanvasSettings"), ("brush_settings", "brush", "types/DynamicPaintBrushSettings")],
        _ => &[],
    }
}

impl<'a> Loader<'a> {
    /// As `fill`, with vertex groups that are kept by number turned into names.
    pub fn fill_groups(&self, bag: &mut PropBag, v: &View<'a>, what: &str, groups: &[String]) {
        self.fill(bag, v, what);
        for p in map::props(&bag.schema.clone()).iter().filter(|p| p.is_group()) {
            let name = bag.values.remove(&p.name).and_then(|x| groups.get(usize::try_from(x.as_i64()? - 1).ok()?).cloned()); if let Some(n) = name { bag.set_raw(&p.name, n); }
        }
    }
    pub fn groups(&self, v: &View<'a>, list: &[Group], what: &str, names: &[String]) -> BTreeMap<String, PropBag> {
        list.iter().filter_map(|(key, path, schema)| { let g = v.to(path)?; let mut b = PropBag::new(*schema); self.fill_groups(&mut b, &g, &format!("{what}, {key}"), names); if let Some(c) = g.to("coba") { b.set_raw("color_ramp", PropValue::Ramp(crate::nodes::color_band(&c))); } Some((key.to_string(), b)) }).collect()
    }
    /// The vertex group names an object's settings mean by number.
    pub fn group_names(&self, v: &View<'a>) -> Vec<String> {
        let own = v.list("defbase").unwrap_or_default(); let l = if own.is_empty() { v.to("data").filter(|d| d.has("vertex_group_names")).and_then(|d| d.list("vertex_group_names").ok()).unwrap_or_default() } else { own }; l.iter().map(|g| g.str("name")).collect()
    }
    pub fn object_groups(&self, v: &View<'a>, o: &mut Object, what: &str) -> Result<()> {
        let names = self.group_names(v); o.nested = self.groups(v, OBJECT, what, &names);
        if let Some(b) = o.nested.get_mut("soft_body") { self.fill_as("types/SoftBodySettings#Object", b, v, what); }
        // One struct serves the force field and the collision settings; it exists once either was used.
        if v.int("pd>forcefield") == 0 { o.nested.remove("field"); } if v.int("pd>deflect") == 0 && !o.modifiers.iter().any(|m| m.kind == "COLLISION") { o.nested.remove("collision"); }
        if let Some(l) = v.to("light_linking") {
            let mut b = PropBag::new("types/ObjectLightLinking");
            for k in ["receiver_collection", "blocker_collection"] { if let Some(r) = self.data_ref(v.owner, l.ptr(k)) { b.set_raw(k, r); } }
            if !b.values.is_empty() { o.nested.insert("light_linking".into(), b); }
        }
        for p in v.list("particlesystem")? {
            let mut props = PropBag::new("types/ParticleSystem"); let name = p.str("name"); self.fill_groups(&mut props, &p, &format!("particle system '{name}' of {what}"), &names); let settings = match props.values.remove("settings") { Some(PropValue::Ref(DataRef::Block(b))) => Some(b), _ => None };
            if p.int("flag") & 1 << 9 != 0 || p.int("totcached") > 0 { self.note(format!("particle system '{name}' of {what}: hair combed by hand and baked particles are not imported")); }
            o.particles.push(ParticleSystem { name, settings, props });
        }
        Ok(())
    }
    pub fn modifier_groups(&self, v: &View<'a>, m: &mut Modifier, what: &str) -> Result<()> {
        let names = v.f.view(v.owner).map(|o| self.group_names(&o)).unwrap_or_default(); m.nested = self.groups(v, of_modifier(&m.kind), what, &names);
        if m.kind == "DYNAMIC_PAINT" && let Some(c) = v.to("canvas") {
            for (i, s) in c.list("surfaces")?.iter().enumerate() { let k = format!("canvas_settings.canvas_surfaces.{i}"); let mut b = PropBag::new("types/DynamicPaintSurface"); self.fill_groups(&mut b, s, what, &names); b.set_raw("name", s.str("name")); m.nested.insert(k, b); }
        }
        Ok(())
    }

    fn block(&self, v: &View<'a>, kind: &str, schema: &str) -> Result<(Block, String)> {
        let name = v.id_name(); let what = format!("{} '{name}'", match kind { "MetaBall" => "metaball", "PointCloud" => "point cloud", "ParticleSettings" => "particle settings", "Texture" => "texture", "Volume" => "volume", _ => "lattice" });
        let mut b = Block { props: PropBag::new(schema), data: BlockData::None, anim: self.anim(v, "", &what)?, custom: self.custom(v, "id.properties"), ..Block::new(&name, kind) }; self.fill(&mut b.props, v, &what);
        if v.has("totcol") { b.materials = self.materials(v, "mat", count(v, "totcol")?)?; } Ok((b, what))
    }
    /// A settings group inside a block, as "prefix.property".
    fn inner(&self, b: &mut PropBag, prefix: &str, schema: &str, v: &View<'a>, what: &str) { let mut t = PropBag::new(schema); self.fill(&mut t, v, what); for (k, x) in t.values { b.set_raw(&format!("{prefix}.{k}"), x); } }
    pub fn any_block(&self, v: &View<'a>) -> Result<Block> {
        Ok(match v.kind() {
            "Lattice" => {
                let (mut b, what) = self.block(v, "Lattice", "types/Lattice")?; let dims = ["pntsu", "pntsv", "pntsw"].map(|k| v.int(k).clamp(1, 64) as u32); let n = dims.iter().product::<u32>() as usize;
                let mut l = Lattice::grid(dims); let at = |f, d, i: usize| v.f32(f) + v.f32(d) * i as f32; let [nu, nv, _] = dims.map(|x| x as usize); l.rest = (0..n).map(|i| Vec3::new(at("fu", "du", i % nu), at("fv", "dv", i / nu % nv), at("fw", "dw", i / nu / nv))).collect(); l.points = v.array("def", n)?.iter().map(|p| vec3(p.floats("vec"))).collect(); if l.points.len() != n { l.points = l.rest.clone(); }
                let names: Vec<String> = v.list("vertex_group_names")?.iter().map(|g| g.str("name")).collect();
                for (i, d) in v.array("dvert", n)?.iter().enumerate() { for w in d.array("dw", count(d, "totweight")?)? { if let Some(g) = usize::try_from(w.int("def_nr")).ok().and_then(|g| names.get(g)) { l.weights.entry(g.clone()).or_insert_with(|| vec![0.0; n])[i] = w.f32("weight"); } } }
                if let Some(k) = v.to("key") { l.shape_keys = Some(self.shape_keys(&k, n, &what)?); } b.data = BlockData::Lattice(l); b
            }
            "MetaBall" => {
                let (mut b, _) = self.block(v, "MetaBall", "types/MetaBall")?;
                b.data = BlockData::Meta(v.list("elems")?.iter().map(|e| { let q: [f32; 4] = e.floats("quat"); let kind = map::props("types/MetaElement").iter().find(|p| p.name == "type").and_then(|p| p.read(e, &|_| None).ok().flatten()).and_then(|x| x.as_str().map(String::from)).unwrap_or("BALL".into()); let f = e.int("flag");
                    MetaElement { kind, co: Vec3::new(e.f32("x"), e.f32("y"), e.f32("z")), rotation: Quat::from_xyzw(q[1], q[2], q[3], q[0]), radius: e.f32("rad"), size: Vec3::new(e.f32("expx"), e.f32("expy"), e.f32("expz")), stiffness: e.f32("s"), negative: f & 2 != 0, hide: f & 8 != 0 } }).collect()); b
            }
            "Volume" => {
                let (mut b, what) = self.block(v, "Volume", "types/Volume")?; for (k, s) in [("render", "types/VolumeRender"), ("display", "types/VolumeDisplay")] { if let Some(r) = v.sub(k) { self.inner(&mut b.props, k, s, &r, &what); } }
                if v.ptr("packedfile") != 0 { self.note(format!("{what}: the grid file packed in the file is not imported, only its path")); } b.data = BlockData::Volume(vec![]); b
            }
            "PointCloud" => {
                let (mut b, what) = self.block(v, "PointCloud", "types/PointCloud")?; let n = count(v, "totpoint")?; let mut m = Mesh { name: b.name.clone(), ..Default::default() };
                for (k, _, data) in self.attributes(v, &["pdata"], &|d| (d == 0).then_some(n), &what)? { match (k.as_str(), data) { ("position", AttrData::Float3(p)) => m.positions = p, (_, data) => { m.attributes.insert(k, Attribute { domain: Domain::Point, data }); } } }
                if m.positions.len() != n { return Err(invalid(format!("{what} has no positions"))); } b.data = BlockData::Points(std::sync::Arc::new(m)); b
            }
            "Tex" => {
                let kind = map::name_of("parts/Texture", "type", v.int("type")); let (mut b, what) = self.block(v, "Texture", &format!("types/Texture_{}", if kind.is_empty() { "NONE" } else { kind }))?;
                if kind.is_empty() { self.note(format!("{what} has an old type ({}): it is empty here", v.int("type"))); }
                if let Some(c) = v.to("coba") { b.props.set_raw("color_ramp", PropValue::Ramp(crate::nodes::color_band(&c))); }
                if kind == "IMAGE" { self.iuser(&mut b.props, v, &what); }
                b.data = BlockData::Tree(NodeTree::default()); if v.ptr("nodetree") != 0 && v.int("use_nodes") != 0 { self.note(format!("{what}: texture nodes are not imported")); } b
            }
            _ => {
                let (mut b, what) = self.block(v, "ParticleSettings", "types/ParticleSettings")?; for (k, bag) in self.groups(v, PARTICLES, &what, &[]) { for (n, x) in bag.values { b.props.set_raw(&format!("{k}.{n}"), x); } }
                for (f, k) in [("clumpcurve", "clump_curve"), ("roughcurve", "roughness_curve"), ("twistcurve", "twist_curve")] { if let Some(c) = v.to(f) { b.props.set_raw(k, PropValue::Curves(self.curve_mapping(&c)?)); } }
                if (0..18).any(|i| v.ptr(&format!("mtex[{i}]")) != 0) { self.note(format!("{what}: its texture slots are not imported")); }
                b.props.set_raw("trail_count", v.int("trail_count").max(1)); if matches!(b.props.str("physics_type"), "FLUID" | "BOIDS") { self.note(format!("{what}: its fluid or boid rules are not imported")); }
                if v.ptr("instance_weights.first") != 0 { self.note(format!("{what}: the use counts of instanced objects are not imported")); } b.data = BlockData::None; b
            }
        })
    }
    fn iuser(&self, b: &mut PropBag, v: &View<'a>, what: &str) { if let Some(u) = v.sub("iuser") { let mut t = PropBag::new(""); self.fill_as("parts/ImageUser", &mut t, &u, what); for (k, x) in t.values { b.set_raw(&format!("image_user.{k}"), x); } } }
}
