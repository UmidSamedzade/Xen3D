//! The rigid body world of a scene: bodies and constraints from the objects' settings, their places back into `Document::sims`.
use crate::{fields::{fields, shapes}, sim::{folder, gravity, with, Range}, world::{wrap, Frame}, EvalOptions};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use xen_anim::Evaluator;
use xen_core::{sim::{group, Places}, *};
use xen_sim::{cache::Snap, cloth, force, rigid::*};

pub(crate) struct Bodies { world: Option<Rigid>, ids: Vec<Id<Object>>, active: Vec<bool>, at: i32, range: Range, pub baked: bool, inputs: Vec<u64>, places: Places }

pub(crate) fn visit(doc: &Document, f: i32, now: &[u64]) -> Result<()> {
    let Some(w) = doc.scene.nested.get("rigidbody_world") else { if with(doc, |s| s.bodies.take()).is_some() { doc.sims.set_places(Places::default()); } return Ok(()) }; let c = group(&doc.scene.nested, "", "rigidbody_world.point_cache"); let range = Range::of(&c);
    let mut b = match with(doc, |s| s.bodies.take()) { Some(b) => b, None => { let mut b = Bodies { world: None, ids: vec![], active: vec![], at: i32::MIN, range, baked: false, inputs: vec![], places: Places::default() }; if c.bool("is_baked") && doc.filepath.is_some() { b.load(doc)?; } b } };
    b.range = range; let r = if b.baked { Ok(()) } else { b.go(doc, w, f, now) }; if r.is_err() { b.at = i32::MIN; } with(doc, |s| s.bodies = Some(b)); r
}
/// The mesh a body takes its shape from, in its own space.
fn shape_mesh(f: &mut Frame, id: Id<Object>, source: &str) -> Result<Arc<Mesh>> {
    const BEND: [&str; 17] = ["ARMATURE", "CAST", "CORRECTIVE_SMOOTH", "CURVE", "DISPLACE", "HOOK", "LAPLACIANDEFORM", "LAPLACIANSMOOTH", "LATTICE", "MESH_DEFORM", "SHRINKWRAP", "SIMPLE_DEFORM", "SMOOTH", "SURFACE_DEFORM", "WARP", "WAVE", "VOLUME_DISPLACE"];
    let bends = |m: &Modifier| source == "DEFORM" && BEND.contains(&m.kind.as_str()); if source != "FINAL" && !f.object(id)?.modifiers.iter().all(bends) { let mut own = f.clone(); if let Some(o) = Arc::make_mut(&mut own.doc).objects.get_mut(id) { o.modifiers.retain(bends); } return Ok(own.meshes(&[id])?.remove(&id).map(|m| m.mesh).unwrap_or_default()); }
    Ok(f.meshes(&[id])?.remove(&id).map(|m| m.mesh).unwrap_or_default())
}
/// Round shapes and boxes lie about the origin and take their size from the bounds, as in Blender.
fn shape_of(f: &mut Frame, id: Id<Object>, r: &PropBag, scale: Vec3, all: &HashSet<Id<Object>>) -> Result<Shape> {
    let kind = r.str("collision_shape");
    if kind == "COMPOUND" {
        let kids: Vec<Id<Object>> = f.doc.objects.iter().filter(|(k, o)| o.parent == Some(id) && all.contains(k)).map(|x| x.0).collect(); let mut parts = vec![]; let (p0, q0, _) = split(&f.matrix(id));
        for k in kids { let (p, q, s) = split(&f.matrix(k)); let Some(b) = f.object(k)?.nested.get("rigid_body").cloned() else { continue }; let x = shape_of(f, k, &b, s, all)?; parts.push((q0.inverse() * (p - p0), q0.inverse() * q, x)); } return Ok(Shape::Compound(parts));
    }
    if !f.has_mesh(id) { let h = f.object(id)?.props.f32("empty_display_size").max(0.01); return Ok(if kind == "SPHERE" { Shape::Sphere(h) } else { Shape::Box(scale.abs() * h) }); }
    let mesh = shape_mesh(f, id, r.str("mesh_source"))?; let (lo, hi) = mesh.bounds().ok_or_else(|| XenError::invalid("has no vertices to take a shape from"))?; let h = (hi - lo) * 0.5 * scale.abs(); let points = || mesh.positions.iter().map(|p| *p * scale).collect::<Vec<_>>();
    Ok(match kind {
        "BOX" => Shape::Box(h), "SPHERE" => Shape::Sphere(h.max_element()), "CYLINDER" => Shape::Cylinder { radius: h.x.max(h.y), half: h.z }, "CONE" => Shape::Cone { radius: h.x.max(h.y), half: h.z }, "CAPSULE" => { let r = h.x.max(h.y); Shape::Capsule { radius: r, half: (h.z - r).max(0.0) } }
        "MESH" => { let mut tris = cloth::triangles(&mesh); if scale.x * scale.y * scale.z < 0.0 { for t in &mut tris { t.swap(0, 1); } } Shape::Mesh { verts: points(), tris } } "CONVEX_HULL" => Shape::Hull(points()), k => return Err(XenError::unsupported(format!("the collision shape {k}"))),
    })
}
fn body(r: &PropBag, pos: Vec3, rot: Quat, shape: Shape) -> BodyDef {
    let groups = match r.get("collision_collections") { Some(PropValue::Floats(v)) => v.iter().take(20).enumerate().fold(0, |a, (i, x)| a | ((*x != 0.0) as u32) << i), _ => 1 }; let active = r.str("type") == "ACTIVE"; let sleeps = r.bool("use_deactivation");
    BodyDef { pos, rot, shape, active, kinematic: r.bool("kinematic"), enabled: r.bool("enabled") || !active, mass: r.f32("mass"), friction: r.f32("friction"), restitution: r.f32("restitution"), linear_damping: r.f32("linear_damping"), angular_damping: r.f32("angular_damping"), margin: if r.bool("use_margin") { r.f32("collision_margin") } else { 0.04 },
        deactivate: sleeps.then(|| (r.f32("deactivate_linear_velocity"), r.f32("deactivate_angular_velocity"))), start_asleep: sleeps && r.bool("use_start_deactivated"), groups }
}
/// The members of the simulation: in the scene and, where the world names a collection, in that.
fn members(f: &Frame, w: &PropBag, list: &str, key: &str) -> Vec<Id<Object>> {
    let only: Option<HashSet<Id<Object>>> = match w.get(list).and_then(|v| v.as_ref()) { Some(DataRef::Collection(c)) => Some(f.members(c).into_iter().collect()), _ => None }; let here: HashSet<Id<Object>> = f.doc.scene_objects().into_iter().map(|o| o.0).collect();
    f.doc.objects.iter().filter(|(i, o)| o.nested.contains_key(key) && match &only { Some(c) => c.contains(i), None => here.contains(i) }).map(|x| x.0).collect()
}
fn joint(c: &PropBag, a: Option<usize>, b: Option<usize>, pos: Vec3, rot: Quat) -> JointDef {
    let kind = c.str("type"); let mut axes: [Axis; 6] = Default::default(); const N: [&str; 6] = ["lin_x", "lin_y", "lin_z", "ang_x", "ang_y", "ang_z"];
    for (k, n) in N.iter().enumerate() {
        let on = match kind { "GENERIC" | "GENERIC_SPRING" => true, "HINGE" => k == 5, "SLIDER" => k == 0, "PISTON" => k == 0 || k == 3, _ => false }; if on && c.bool(&format!("use_limit_{n}")) { axes[k].limit = Some([c.f32(&format!("limit_{n}_lower")), c.f32(&format!("limit_{n}_upper"))]); }
        // Blender's first kind of spring has no damping.
        let s = n.strip_prefix("lin_").unwrap_or(n); if kind == "GENERIC_SPRING" && c.bool(&format!("use_spring_{s}")) { axes[k].spring = Some([c.f32(&format!("spring_stiffness_{s}")), if c.str("spring_type") == "SPRING1" { 0.0 } else { c.f32(&format!("spring_damping_{s}")) }]); }
        if kind == "MOTOR" && (k == 0 || k == 3) { let m = &n[..3]; if c.bool(&format!("use_motor_{m}")) { axes[k].motor = Some([c.f32(&format!("motor_{m}_target_velocity")), c.f32(&format!("motor_{m}_max_impulse"))]); } }
    }
    JointDef { kind: match kind { "FIXED" => JointKind::Fixed, "POINT" => JointKind::Point, "HINGE" => JointKind::Hinge, "SLIDER" => JointKind::Slider, "PISTON" => JointKind::Piston, _ => JointKind::Generic }, a, b, pos, rot, axes, enabled: c.bool("enabled"), collide: !c.bool("disable_collisions"), breaking: c.bool("use_breaking").then(|| c.f32("breaking_threshold")) }
}

impl Bodies {
    fn go(&mut self, doc: &Document, w: &PropBag, f: i32, now: &[u64]) -> Result<()> {
        if f == self.range.start { if self.inputs != now { if !self.places.frames.is_empty() { doc.sims.set_places(Places::default()); } self.world = None; self.places = Places::default(); self.inputs = now.to_vec(); self.at = f; } else if self.places.frames.is_empty() { self.at = f; } return Ok(()); }
        if f != self.at.saturating_add(1) || f > self.range.end || !w.bool("enabled") { return Ok(()); }
        if self.world.is_none() { doc.sims.set_places(Places::default()); self.start(doc, w, f - 1)?; } self.step(doc, w, f)?; self.at = f; doc.sims.set_places(self.places.clone()); Ok(())
    }
    fn start(&mut self, doc: &Document, w: &PropBag, at: i32) -> Result<()> {
        let mut f = Frame::new(doc, &EvalOptions { frame: at as f32, render: false }, true)?; let ids = members(&f, w, "collection", "rigid_body"); let all: HashSet<Id<Object>> = ids.iter().copied().collect(); let (mut defs, mut own, mut scale, mut first) = (vec![], vec![], vec![], vec![]);
        for id in ids {
            let o = f.object(id)?; let Some(r) = o.nested.get("rigid_body").cloned() else { continue }; let name = o.name.clone();
            // Parts of a compound are not bodies of their own.
            if let Some(p) = o.parent && all.contains(&p) && f.doc.objects.get(p).and_then(|p| p.nested.get("rigid_body")).is_some_and(|r| r.str("collision_shape") == "COMPOUND") { continue; }
            let (p, q, s) = split(&f.matrix(id)); let shape = shape_of(&mut f, id, &r, s, &all).map_err(|e| wrap(e, &format!("rigid body '{name}'")))?; let d = body(&r, p, q, shape); first.push((d.active && !d.kinematic && d.enabled).then_some((p, q))); defs.push(d); own.push(id); scale.push(s);
        }
        let index: HashMap<Id<Object>, usize> = own.iter().enumerate().map(|(i, k)| (*k, i)).collect(); let mut joints = vec![];
        for id in members(&f, w, "constraints", "rigid_body_constraint") {
            let Some(c) = f.object(id)?.nested.get("rigid_body_constraint") else { continue }; let (pos, rot, _) = split(&f.matrix(id)); let end = |k: &str| c.object(k).and_then(|o| index.get(&o).copied()); let (a, b) = (end("object1"), end("object2")); if a.is_some() && b.is_some() { joints.push(joint(c, a, b, pos, rot)); }
        }
        self.world = Some(Rigid::new(&defs, &joints)?); self.active = defs.iter().map(|d| d.active).collect(); self.places = Places { start: at, index, scale, frames: vec![first] }; self.ids = own; Ok(())
    }
    fn step(&mut self, doc: &Document, w: &PropBag, at: i32) -> Result<()> {
        let mut ev = Evaluator::new(doc, at as f32).lenient(true); let last = self.places.frames.len() - 1; let mut led = vec![]; let mut drive: Vec<Drive> = vec![Drive::default(); self.ids.len()];
        for (i, id) in self.ids.iter().enumerate() {
            let gone = Drive { enabled: Some(false), ..Default::default() }; if !doc.objects.contains(*id) { drive[i] = gone; continue; } ev.settle(DataRef::Object(*id))?; let Some(r) = ev.object(*id)?.nested.get("rigid_body") else { drive[i] = gone; continue };
            let k = r.bool("kinematic"); drive[i] = Drive { kinematic: Some(k), enabled: self.active[i].then(|| r.bool("enabled")), ..Default::default() }; if k { led.push(i); self.places.frames[last][i] = None; }
        }
        // Animation leads these: where it has them now, not where the simulation left them.
        if !led.is_empty() { doc.sims.set_places(self.places.clone()); let mut now = Evaluator::new(doc, at as f32).lenient(true); for i in led { let (p, q, _) = split(&now.world(self.ids[i])?.as_mat4()); drive[i].target = Some((p, q)); } }
        let r = doc.scene.get("RenderSettings"); let fps = r.f32("fps") / r.f32("fps_base").max(1e-6); let weights = group(&doc.scene.nested, "", "rigidbody_world.effector_weights"); let world = self.world.as_mut().ok_or_else(|| XenError::invalid("the rigid body world was not started"))?;
        let mut seen = Frame::new(doc, &EvalOptions { frame: at as f32, render: false }, true)?; let nobody = Id::from_raw(u32::MAX, 0); let need = shapes(&seen, nobody, &weights); let done = seen.meshes(&need)?; let push = fields(&seen, nobody, &weights, &done)?;
        if !push.is_empty() { let v: Vec<(Vec3, Vec3)> = world.state().iter().map(|s| (s.pos, s.vel)).collect(); let who = force::Who { size: 0.0, charge: 0.0, time: at as f32 / fps }; for (i, d) in drive.iter_mut().enumerate() { if self.active[i] { d.force = force::sum(&push, self.ids[i].index, v[i].0, v[i].1, &who) / fps; } } }
        world.step(w.f32("time_scale") / fps.max(1e-3), w.i32("substeps_per_frame").max(1) as u32, w.i32("solver_iterations").max(1) as u32, gravity(doc, &weights), &drive);
        let active = &self.active; self.places.frames.push(world.state().iter().enumerate().map(|(i, s)| (active[i] && drive[i].kinematic != Some(true) && drive[i].enabled != Some(false)).then_some((s.pos, s.rot))).collect()); Ok(())
    }
    pub fn snap(&self) -> Snap {
        let p = &self.places; let mut f = Vec::with_capacity(p.frames.len() * self.ids.len() * 8); for x in p.frames.iter().flatten() { match x { Some((p, q)) => f.extend([1.0, p.x, p.y, p.z, q.x, q.y, q.z, q.w]), None => f.extend([0.0; 8]) } }
        Snap::default().with("places", f).with_vec3("scale", &p.scale).with_u32("ids", self.ids.iter().flat_map(|i| [i.index, i.generation]).collect()).with_u32("start", vec![p.start as u32])
    }
    fn load(&mut self, doc: &Document) -> Result<()> {
        let p = folder(doc).0.join("rigidbody_world.xensim"); if !p.exists() { return Ok(()); } let s = Snap::read(&p)?; let ids: Vec<Id<Object>> = s.u32s("ids").as_chunks::<2>().0.iter().map(|c| Id::from_raw(c[0], c[1])).collect(); let scale = s.vec3s("scale").to_vec(); if ids.is_empty() || scale.len() != ids.len() { return Ok(()); }
        let frames: Vec<Vec<_>> = s.f32s("places").chunks_exact(ids.len() * 8).map(|f| f.as_chunks::<8>().0.iter().map(|x| (x[0] != 0.0).then(|| (Vec3::new(x[1], x[2], x[3]), Quat::from_xyzw(x[4], x[5], x[6], x[7])))).collect()).collect(); let start = s.u32s("start").first().copied().unwrap_or(1) as i32; self.at = start + frames.len() as i32 - 1;
        self.places = Places { start, index: ids.iter().enumerate().map(|(i, k)| (*k, i)).collect(), scale, frames }; self.ids = ids; self.baked = true; doc.sims.set_places(self.places.clone()); Ok(())
    }
    pub fn info(&self) -> (usize, bool, usize, bool) { let n = self.places.frames.len(); (n.max((self.at > i32::MIN) as usize), self.baked, n * self.ids.len() * 32, false) }
}
