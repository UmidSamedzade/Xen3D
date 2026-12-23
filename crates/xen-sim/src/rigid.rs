//! Rigid bodies on rapier3d (Apache-2.0), set up so that friction, damping, margins, joint limits, springs and motors mean what they mean in Blender.
//! One world is one thread's work and built with rapier's enhanced determinism: the same input gives the same bits anywhere.
use rapier3d::{math::{Pose, Real, Rotation, Vector}, parry::mass_properties::MassProperties, prelude::*};
use xen_core::{glam::{Mat3, Quat, Vec3}, Result, XenError};

/// Along local Z where a direction matters. Around the body's origin, which is its centre of mass.
#[derive(Clone, Debug)]
pub enum Shape {
    Box(Vec3), Sphere(f32), Capsule { radius: f32, half: f32 }, Cylinder { radius: f32, half: f32 }, Cone { radius: f32, half: f32 },
    Hull(Vec<Vec3>), Mesh { verts: Vec<Vec3>, tris: Vec<[u32; 3]> }, Compound(Vec<(Vec3, Quat, Shape)>),
}
#[derive(Clone, Debug)]
pub struct BodyDef {
    pub pos: Vec3, pub rot: Quat, pub shape: Shape, /// Dynamic, unless `kinematic`.
    pub active: bool, /// Moved by animation.
    pub kinematic: bool, pub enabled: bool,
    pub mass: f32, pub friction: f32, pub restitution: f32, pub linear_damping: f32, pub angular_damping: f32,
    /// Added outside of meshes and cones; other shapes keep their size.
    pub margin: f32,
    /// Linear and angular speed under which it falls asleep; None: never.
    pub deactivate: Option<(f32, f32)>, pub start_asleep: bool,
    /// One bit a collision collection; bodies meet when they share one.
    pub groups: u32,
}
impl Default for BodyDef { fn default() -> Self { Self { pos: Vec3::ZERO, rot: Quat::IDENTITY, shape: Shape::Box(Vec3::ONE), active: true, kinematic: false, enabled: true, mass: 1.0, friction: 0.5, restitution: 0.0, linear_damping: 0.04, angular_damping: 0.1, margin: 0.04, deactivate: Some((0.4, 0.5)), start_asleep: false, groups: 1 } } }

#[derive(Clone, Copy, Debug, Default)]
pub struct Axis { /// Lower and upper bound; None: free. Angles as Blender counts them: of the first body against the second.
    pub limit: Option<[f32; 2]>, /// Stiffness and damping.
    pub spring: Option<[f32; 2]>, /// Target speed and the greatest force.
    pub motor: Option<[f32; 2]> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointKind { Fixed, Point, Hinge, Slider, Piston, Generic }
#[derive(Clone, Debug)]
pub struct JointDef { pub kind: JointKind, /// None: the world.
    pub a: Option<usize>, pub b: Option<usize>, pub pos: Vec3, pub rot: Quat, /// Along and around X, Y, Z of the joint; Hinge uses only the last, Slider the first, Piston the first and fourth.
    pub axes: [Axis; 6], pub enabled: bool, pub collide: bool, /// Impulse of one substep that breaks it.
    pub breaking: Option<f32> }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos { pub pos: Vec3, pub rot: Quat, pub vel: Vec3, pub spin: Vec3 }
/// What changes from frame to frame: only `Some` is taken over.
#[derive(Clone, Debug, Default)]
pub struct Drive { pub kinematic: Option<bool>, pub enabled: Option<bool>, /// Where animation has it at the end of the frame.
    pub target: Option<(Vec3, Quat)>, pub force: Vec3 }

pub struct Rigid {
    bodies: RigidBodySet, colliders: ColliderSet, joints: ImpulseJointSet, multi: MultibodyJointSet, islands: IslandManager, broad: BroadPhaseBvh, narrow: NarrowPhase, ccd: CCDSolver, soft: SoftBodySet, pipeline: PhysicsPipeline,
    of: Vec<RigidBodyHandle>, active: Vec<bool>, damping: Vec<(f32, f32)>, links: Vec<Option<(ImpulseJointHandle, Option<f32>)>>, springs: Vec<(ImpulseJointHandle, usize, [f32; 2], f32)>, dt: f32,
}

fn v(p: Vec3) -> Vector { Vector::from_array(p.to_array()) }
fn q(r: Quat) -> Rotation { let r = r.normalize(); Rotation::from_xyzw(r.x, r.y, r.z, r.w) }
fn back(p: Vector) -> Vec3 { Vec3::from_array(p.to_array()) }
fn turn(r: Rotation) -> Quat { Quat::from_xyzw(r.x, r.y, r.z, r.w) }
fn pose(p: Vec3, r: Quat) -> Pose { Pose::from_parts(v(p), q(r)) }

/// The shape, its place in the body, and whether its margin lies outside.
fn build(s: &Shape) -> Result<Vec<(Pose, SharedShape, bool)>> {
    // Rapier's round shapes stand along Y.
    let up = |s: SharedShape, skin: bool| vec![(pose(Vec3::ZERO, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), s, skin)]; let here = |s: SharedShape, skin: bool| vec![(Pose::IDENTITY, s, skin)]; let e = 1e-4;
    Ok(match s {
        Shape::Box(h) => { let h = h.max(Vec3::splat(e)); here(SharedShape::cuboid(h.x, h.y, h.z), false) }
        Shape::Sphere(r) => here(SharedShape::ball(r.max(e)), false),
        Shape::Capsule { radius, half } => up(SharedShape::capsule_y(half.max(0.0), radius.max(e)), false),
        Shape::Cylinder { radius, half } => up(SharedShape::cylinder(half.max(e), radius.max(e)), false),
        Shape::Cone { radius, half } => up(SharedShape::cone(half.max(e), radius.max(e)), true),
        Shape::Hull(p) => {
            let pts: Vec<Vector> = p.iter().map(|p| v(*p)).collect();
            match (p.len() > 3).then(|| SharedShape::convex_hull(&pts)).flatten() { Some(h) => here(h, false), None => flat(p)? }
        }
        Shape::Mesh { verts, tris } => {
            if tris.is_empty() { return Err(XenError::invalid("a rigid body with a mesh shape needs faces")); }
            let pts: Vec<Vector> = verts.iter().map(|p| v(*p)).collect();
            let flags = if closed(tris) { TriMeshFlags::FIX_INTERNAL_EDGES } else { TriMeshFlags::FIX_INTERNAL_EDGES_TWO_SIDED };
            here(SharedShape::trimesh_with_flags(pts, tris.clone(), flags).map_err(|e| XenError::invalid(format!("the mesh cannot be a collision shape: {e}")))?, true)
        }
        Shape::Compound(c) => { let mut o = vec![]; for (p, r, s) in c { let at = pose(*p, *r); for (q, s, k) in build(s)? { o.push((at * q, s, k)); } } if o.is_empty() { return Err(XenError::invalid("a compound rigid body needs children that are rigid bodies")); } o }
    })
}
/// A hull without volume: a box as thin as allowed around it.
fn flat(p: &[Vec3]) -> Result<Vec<(Pose, SharedShape, bool)>> {
    let Some(&a) = p.first() else { return Err(XenError::invalid("a rigid body needs vertices")) }; let (lo, hi) = p.iter().fold((a, a), |(l, h), p| (l.min(*p), h.max(*p))); let h = ((hi - lo) / 2.0).max(Vec3::splat(1e-3));
    Ok(vec![(pose((lo + hi) / 2.0, Quat::IDENTITY), SharedShape::cuboid(h.x, h.y, h.z), false)])
}
/// Every edge twice, once each way.
fn closed(t: &[[u32; 3]]) -> bool { let mut e: Vec<(u32, u32)> = t.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).collect(); let mut r: Vec<(u32, u32)> = e.iter().map(|e| (e.1, e.0)).collect(); e.sort_unstable(); r.sort_unstable(); e == r && e.windows(2).all(|w| w[0] != w[1]) }
fn inertia(parts: &[(Pose, SharedShape, bool)], mass: f32) -> MassProperties {
    let boxed = |half: Vector| { let s = half * half * (mass / 3.0); Vector::new(s.y + s.z, s.x + s.z, s.x + s.y) };
    // Surfaces have no inertia of their own: that of the box around them.
    if let [(at, s, _)] = parts && s.as_trimesh().is_none() {
        let m = s.mass_properties(1.0).transform_by(at); if m.inv_mass > 0.0 { let k = mass * m.inv_mass; let mut t = m.reconstruct_inertia_matrix(); t *= k; return MassProperties::with_inertia_matrix(Vector::ZERO, mass, t); }
    }
    let mut b = rapier3d::parry::bounding_volume::Aabb::new_invalid(); for (at, s, _) in parts { use rapier3d::parry::bounding_volume::BoundingVolume; b.merge(&s.compute_aabb(at)); } MassProperties::new(Vector::ZERO, mass, boxed(b.half_extents()))
}

/// A ball lies on a mesh itself, not on its margin. And where a manifold has more than four points, rapier picks those to solve by their distance without the
/// margin, which can leave one of a round base's: the others are put back, each time the one furthest from those chosen.
struct Hooks;
impl PhysicsHooks for Hooks {
    fn modify_solver_contacts(&self, c: &mut ContactModificationContext) {
        let (a, b) = (&c.colliders[c.collider1], &c.colliders[c.collider2]); let skin = a.contact_skin() + b.contact_skin(); if skin <= 0.0 { return; } let ball = a.shape().as_ball().is_some() || b.shape().as_ball().is_some(); let (pa, pb) = (*a.position(), *b.position());
        let ModifiableContacts::Rigid(m) = &mut c.contacts else { return }; if ball { for p in m.solver_contacts.iter_mut() { p.dist += skin; } return; }
        let pts = &m.manifold.points; let Some(first) = m.solver_contacts.first().cloned() else { return };
        while m.solver_contacts.len() < pts.len().min(4) {
            let far = |i: usize| { let w = pa * pts[i].local_p1; m.solver_contacts.iter().map(|s| (s.anchor1 - w).length_squared()).fold(f32::MAX, f32::min) }; let (mut k, mut d) = (0, 0.0); for i in 0..pts.len() { let e = far(i); if e > d { (k, d) = (i, e); } } if d < 1e-8 { break; }
            let mut s = first; s.contact_id = [k as _]; s.anchor1 = pa * pts[k].local_p1; s.anchor2 = pb * pts[k].local_p2; s.dist = pts[k].dist - skin; m.solver_contacts.push(s);
        }
    }
}

impl Rigid {
    pub fn new(defs: &[BodyDef], joints: &[JointDef]) -> Result<Self> {
        let mut w = Self { bodies: RigidBodySet::new(), colliders: ColliderSet::new(), joints: ImpulseJointSet::new(), multi: MultibodyJointSet::new(), islands: IslandManager::new(), broad: BroadPhaseBvh::new(), narrow: NarrowPhase::new(), ccd: CCDSolver::new(), soft: SoftBodySet::new(), pipeline: PhysicsPipeline::new(), of: vec![], active: vec![], damping: vec![], links: vec![], springs: vec![], dt: 0.0 };
        for d in defs {
            if !(d.pos.is_finite() && d.rot.is_finite()) { return Err(XenError::invalid("a rigid body is at no finite place")); }
            let parts = build(&d.shape)?; let kind = Self::kind(d.active, d.kinematic); let mut b = RigidBodyBuilder::new(kind).pose(pose(d.pos, d.rot)).enabled(d.enabled).can_sleep(d.deactivate.is_some()).additional_mass_properties(inertia(&parts, d.mass.max(1e-4)));
            if d.start_asleep && d.active { b = b.sleeping(true); }
            let mut b = b.build(); if let Some((l, a)) = d.deactivate { let s = b.activation_mut(); s.normalized_linear_threshold = l; s.angular_threshold = a; s.time_until_sleep = 2.0; }
            let h = w.bodies.insert(b);
            for (at, s, skin) in parts {
                let mut c = ColliderBuilder::new(s).position(at).density(0.0).friction(d.friction).friction_combine_rule(CoefficientCombineRule::Multiply).restitution(d.restitution).restitution_combine_rule(CoefficientCombineRule::Multiply)
                    .collision_groups(InteractionGroups::new(Group::from_bits_retain(d.groups), Group::from_bits_retain(d.groups), InteractionTestMode::And));
                if skin { c = c.contact_skin(d.margin.max(0.0)).active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS); } w.colliders.insert_with_parent(c, h, &mut w.bodies);
            }
            w.of.push(h); w.active.push(d.active); w.damping.push((d.linear_damping, d.angular_damping));
        }
        // What joints of the world hang on.
        let mut ground = None;
        for j in joints {
            if !j.enabled || j.a == j.b { w.links.push(None); continue; } for x in [j.a, j.b].into_iter().flatten() { if x >= w.of.len() { return Err(XenError::invalid(format!("a rigid body constraint names body {x} of {}", w.of.len()))); } }
            let mut end = |x: Option<usize>, w: &mut Self| match x { Some(i) => (w.of[i], pose(defs[i].pos, defs[i].rot)), None => (*ground.get_or_insert_with(|| w.bodies.insert(RigidBodyBuilder::fixed())), Pose::IDENTITY) };
            let ((a, pa), (b, pb)) = (end(j.a, &mut w), end(j.b, &mut w)); let at = pose(j.pos, j.rot);
            let mut locked = JointAxesMask::empty(); let all = [JointAxesMask::LIN_X, JointAxesMask::LIN_Y, JointAxesMask::LIN_Z, JointAxesMask::ANG_X, JointAxesMask::ANG_Y, JointAxesMask::ANG_Z]; const NAMES: [JointAxis; 6] = [JointAxis::LinX, JointAxis::LinY, JointAxis::LinZ, JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ];
            let free: &[usize] = match j.kind { JointKind::Fixed => &[], JointKind::Point => &[3, 4, 5], JointKind::Hinge => &[5], JointKind::Slider => &[0], JointKind::Piston => &[0, 3], JointKind::Generic => &[0, 1, 2, 3, 4, 5] };
            for (k, m) in all.iter().enumerate() { if !free.contains(&k) || j.axes[k].limit.is_some_and(|[l, u]| l == u && l == 0.0) { locked |= *m; } }
            let mut g = GenericJointBuilder::new(locked).local_frame1(pa.inverse() * at).local_frame2(pb.inverse() * at).contacts_enabled(j.collide).build(); let mut springs = vec![];
            for &k in free {
                if locked.contains(all[k]) { continue; } let ax = &j.axes[k];
                // Upper under lower means free, as in Bullet; angles are counted the other way round here.
                if let Some([l, u]) = ax.limit && l <= u { g.set_limits(NAMES[k], if k < 3 { [l, u] } else { [-u, -l] }); }
                if let Some([s, d]) = ax.spring && s > 0.0 { g.set_motor_model(NAMES[k], MotorModel::ForceBased); g.set_motor(NAMES[k], 0.0, 0.0, s, d); springs.push((k, [s, d])); }
                if let Some([t, f]) = ax.motor { g.set_motor_model(NAMES[k], MotorModel::ForceBased); g.set_motor(NAMES[k], 0.0, -t, 0.0, 1e6 * f.max(1e-6)); g.set_motor_max_force(NAMES[k], f.max(0.0)); }
            }
            let h = w.joints.insert(a, b, g, true); w.links.push(Some((h, j.breaking)));
            let inv = |h: RigidBodyHandle| w.bodies[h].mass_properties().local_mprops.inv_mass * w.bodies[h].is_dynamic() as u8 as f32; let m = 1.0 / (inv(a) + inv(b)).max(1e-9); w.springs.extend(springs.into_iter().map(|(k, s)| (h, k, s, m)));
        }
        Ok(w)
    }
    fn kind(active: bool, kinematic: bool) -> RigidBodyType { if kinematic { RigidBodyType::KinematicPositionBased } else if active { RigidBodyType::Dynamic } else { RigidBodyType::Fixed } }
    /// One frame of `time` seconds in `substeps`; `drive` has one entry a body, or none at all.
    pub fn step(&mut self, time: f32, substeps: u32, iterations: u32, gravity: Vec3, drive: &[Drive]) {
        let n = substeps.max(1); let dt = time / n as f32; if dt.is_nan() || dt <= 0.0 { return; }
        // Enough small steps for stacks to stand: at least about 240 a second.
        let inner = ((1.0 / 200.0f32).recip() * dt).ceil().clamp(1.0, 8.0) as usize;
        // Too few turns leave the corners of a box unevenly held when it lands, so that it slides or tips off a stack.
        let turns = (iterations as usize).div_ceil(3).clamp(2, 20);
        let p = IntegrationParameters { dt, num_solver_iterations: inner, num_internal_pgs_iterations: turns, num_internal_stabilization_iterations: turns, normalized_allowed_linear_error: 0.001, max_ccd_substeps: 1, contact_clustering: false, ..Default::default() };
        if self.dt != dt {
            self.dt = dt; let h = dt / inner as f32;
            // Bullet keeps (1 - damping)^time of the speed, rapier 1 / (1 + time * damping).
            for (b, (l, a)) in self.of.iter().zip(&self.damping) { let f = |d: f32| ((1.0 - d.clamp(0.0, 0.9999)).powf(-h) - 1.0) / h; let b = &mut self.bodies[*b]; b.set_linear_damping(f(*l)); b.set_angular_damping(f(*a)); }
            // The solver takes springs implicitly, which drains stiffness * step / 2 of damping too much where the step resolves them.
            for (j, k, [s, d], m) in &self.springs { let axis = [JointAxis::LinX, JointAxis::LinY, JointAxis::LinZ, JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ][*k]; if *k < 3 && s * h * h < 0.25 * m && let Some(g) = self.joints.get_mut(*j, false) { g.data.set_motor(axis, 0.0, 0.0, *s, d - s * h * 0.5); } }
        }
        let start: Vec<Option<(Vec3, Quat, Vec3, Quat)>> = drive.iter().enumerate().map(|(i, d)| {
            let b = &mut self.bodies[self.of[i]]; if let Some(e) = d.enabled { b.set_enabled(e); }
            if let Some(k) = d.kinematic { let t = Self::kind(self.active[i], k); if b.body_type() != t { b.set_body_type(t, true); } }
            b.reset_forces(false); if d.force != Vec3::ZERO { b.add_force(v(d.force), true); }
            d.target.filter(|_| b.is_kinematic()).map(|(p, r)| (back(b.position().translation), turn(b.position().rotation), p, r))
        }).collect();
        for s in 0..n {
            let t = (s + 1) as f32 / n as f32; for (i, m) in start.iter().enumerate() { if let Some((p, r, p1, r1)) = m { self.bodies[self.of[i]].set_next_kinematic_position(pose(p.lerp(*p1, t), r.slerp(*r1, t))); } }
            self.pipeline.step(v(gravity), &p, &mut self.islands, &mut self.broad, &mut self.narrow, &mut self.bodies, &mut self.colliders, &mut self.joints, &mut self.multi, &mut self.soft, &mut self.ccd, &Hooks, &());
            for l in &mut self.links { if let Some((h, Some(most))) = l { let hit = self.joints.get(*h).is_some_and(|j| { let i: [Real; 6] = j.impulses.into(); (i[0] * i[0] + i[1] * i[1] + i[2] * i[2]).sqrt() * inner as f32 > *most }); if hit { self.joints.remove(*h, true); *l = None; } } }
        }
    }
    pub fn state(&self) -> Vec<Pos> { self.of.iter().map(|h| { let b = &self.bodies[*h]; Pos { pos: back(b.position().translation), rot: turn(b.position().rotation), vel: back(b.linvel()), spin: back(b.angvel()) } }).collect() }
    pub fn set_state(&mut self, s: &[Pos]) { for (h, p) in self.of.iter().zip(s) { let b = &mut self.bodies[*h]; b.set_position(pose(p.pos, p.rot), true); if b.is_dynamic() { b.set_linvel(v(p.vel), true); b.set_angvel(v(p.spin), true); } } }
    pub fn broken(&self) -> usize { self.links.iter().filter(|l| l.is_none()).count() }
    /// Whether nothing moves any more.
    pub fn asleep(&self) -> bool { self.of.iter().all(|h| { let b = &self.bodies[*h]; !b.is_dynamic() || !b.is_enabled() || b.is_sleeping() }) }
}

/// Kilograms a cubic metre of the materials `rigidbody.mass_calculate` offers; measured by running it on a unit cube.
pub fn density(material: &str) -> Option<f32> {
    Some(match material {
        "Air" => 1.0, "Acrylic" => 1400.0, "Asphalt (Crushed)" => 721.0, "Bark" => 240.0, "Beans (Cocoa)" => 593.0, "Beans (Soy)" => 721.0, "Brick (Pressed)" => 2400.0, "Brick (Common)" => 2000.0, "Brick (Soft)" => 1600.0, "Brass" => 8216.0,
        "Bronze" => 8860.0, "Carbon (Solid)" => 2146.0, "Cardboard" => 689.0, "Cast Iron" => 7150.0, "Chalk (Solid)" => 2499.0, "Concrete" => 2320.0, "Charcoal" => 208.0, "Cork" => 240.0, "Copper" => 8933.0, "Garbage" => 481.0,
        "Glass (Broken)" => 1940.0, "Glass (Solid)" => 2190.0, "Gold" => 19282.0, "Granite (Broken)" => 1650.0, "Granite (Solid)" => 2691.0, "Gravel" => 2780.0, "Ice (Crushed)" => 593.0, "Ice (Solid)" => 919.0, "Iron" => 7874.0, "Lead" => 11342.0,
        "Limestone (Broken)" => 1554.0, "Limestone (Solid)" => 2611.0, "Marble (Broken)" => 1570.0, "Marble (Solid)" => 2563.0, "Paper" => 1201.0, "Peanuts (Shelled)" => 641.0, "Peanuts (Not Shelled)" => 272.0, "Plaster" => 849.0, "Plastic" => 1200.0, "Polystyrene" => 1050.0,
        "Rubber" => 1522.0, "Silver" => 10501.0, "Steel" => 7860.0, "Stone" => 2515.0, "Stone (Crushed)" => 1602.0, "Timber" => 610.0, _ => return None,
    })
}
/// Rows of an inertia-free frame, for callers that hold matrices with scale: rotation without it, and the scale.
pub fn split(m: &xen_core::glam::Mat4) -> (Vec3, Quat, Vec3) { let (s, r, t) = m.to_scale_rotation_translation(); if r.is_finite() { (t, r, s) } else { (t, Quat::from_mat3(&Mat3::IDENTITY), s) } }
