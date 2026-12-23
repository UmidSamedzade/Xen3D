//! A scene made ready to trace: compiled shaders, placed trees, lights and the background's importance map.
use crate::{motion::{Bend, Track}, bvh::*, camera::Camera, geom::*, light::*, math::*, options::RenderOptions, passes::crypto_id, path::{NO_SET, Origin, Scratch, dim}, rng::Rng, tree::*, volume::{Grid, Medium, Method, Stack}};
use glam::{Affine3A, Mat3, Mat4, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use xen_core::{Document, Domain, EvalInstance, EvalScene, Id, Material, Mesh, Object, PropValue, Result, Strands, Visibility};
use xen_shade::{AttributeRef, CameraInfo, Closures, Hit, Host, ObjectInfo, Program, Texture, flag, has};

/// Kinds of rays an object can be hidden from.
pub mod see { pub const CAMERA: u32 = 1; pub const DIFFUSE: u32 = 2; pub const GLOSSY: u32 = 4; pub const TRANSMIT: u32 = 8; pub const SHADOW: u32 = 16; pub const VOLUME: u32 = 32; pub const ALL: u32 = 63;
    /// The same bits moved up: rays that see only shadow catchers.
    pub const CATCHER_SHIFT: u32 = 16; }
pub fn mask(v: &Visibility) -> u32 { [v.camera, v.diffuse, v.glossy, v.transmission, v.shadow, v.volume].iter().enumerate().map(|(i, b)| (*b as u32) << i).sum() }

pub struct Shader { pub program: Program, pub textures: Vec<Texture>, pub others: Vec<ObjectInfo>, /// Shadow rays may pass.
    pub see_through: bool, /// Constant emission, when it is.
    pub glow: Option<Vec3>, pub pass_index: f32, pub bump_correction: bool, /// Nothing but the skin of a volume: rays go through unchanged.
    pub hollow: bool, /// The shader of what is inside, or NONE.
    pub volume: u32, /// For a volume: how light is sampled in it.
    pub method: Method, /// Cryptomatte's number for the material, and the programs of its AOV outputs by the AOV's place in the options.
    pub name: f32, pub aovs: Vec<(u8, u32)>, /// The program that gives the way of each vertex, or NONE.
    pub moves: u32 }
impl Shader {
    pub fn flat_hair(&self) -> bool { self.program.info.kinds >> xen_shade::kind::HAIR_HUANG & 1 == 1 }
    fn new(doc: &Document, program: Program, m: Option<&Material>) -> Result<Self> {
        let others = program.objects.iter().map(|id| doc.objects.get(*id).map(|o| object_info(o.trs.matrix(), o, 0.0)).unwrap_or_default()).collect();
        let passes = m.is_none_or(|m| m.props.get("use_transparent_shadow").and_then(PropValue::as_bool).unwrap_or(true));
        let method = match m.and_then(|m| m.props.get("cycles.volume_sampling")).and_then(|v| v.as_str()) { Some("DISTANCE") => Method::Distance, Some("EQUIANGULAR") => Method::Equiangular, _ => Method::Both };
        Ok(Self { hollow: program.info.hollow, volume: NONE, method, name: crypto_id(m.map_or("default_surface", |m| &m.name)), aovs: vec![], moves: NONE, textures: xen_shade::textures(doc, &program)?, others, see_through: program.info.hollow || passes && program.info.may & (has::TRANSPARENT | has::PORTAL) != 0, glow: program.info.constant_emission.map(Vec3::from_array), pass_index: m.map_or(0.0, |m| m.props.i32("pass_index") as f32), bump_correction: program.info.bump_correction, program })
    }
    pub fn may(&self, bits: u32) -> bool { self.program.info.may & bits != 0 }
}
fn object_info(m: Mat4, o: &Object, random: f32) -> ObjectInfo { let inv = if m.determinant().abs() > 1e-30 { m.inverse() } else { Mat4::IDENTITY }; ObjectInfo { to_world: m, to_object: inv, color: Vec4::from_array(o.props.floats::<4>("color")), index: o.props.i32("pass_index") as f32, random, pad: Vec2::ZERO } }

pub enum Body { Mesh(Arc<Geom>), Hair(Hair), Balls(crate::round::Balls) }
/// A material slot: the shader and where each of its attributes comes from.
pub struct Slot { pub shader: u32, pub sources: Vec<Source>, /// Of the shader's other programs, which have their own lists of attributes.
    pub more: Vec<(u32, Vec<Source>)>, /// What is inside: a number of `Prepared::media`, or NONE.
    pub medium: u32 }
pub struct Inst { /// Take the corner normals to world space before blending them, as Cycles does for a mesh that is used once. Only set where it matters: under uneven scale.
    pub corners_first: bool,
    pub shape: Body, pub mesh: Arc<Mesh>, pub strands: Option<Arc<Strands>>, pub to_world: Affine3A, pub to_local: Affine3A, /// Takes normals to the world (inverse transpose).
    pub normals: Mat3, /// The matrix mirrors: triangles run the other way round.
    pub flipped: bool, pub visible: u32, pub holdout: bool, pub catcher: bool, pub info: ObjectInfo, pub object: Id<Object>,
    /// Shadow terminator settings of the object.
    pub terminator: f32, pub shading_offset: f32, pub slots: Vec<Slot>, /// Slot of each triangle; empty when there is one slot.
    pub tri_slot: Vec<u16>, /// First number of this object's triangles in `glow_of`; u32::MAX when none glows.
    pub glow_base: u32, /// How it moves while the shutter is open.
    pub track: Option<Track>, pub bend: Option<Bend>, /// Without blur, for the Vector pass: the frames before, at and after.
    pub flow: Option<Arc<xen_core::block::Motion>>, /// Cryptomatte's numbers for the object and its topmost parent.
    pub names: [f32; 2], pub origin: Origin, /// The sets that hold it: of what a lamp lights, and of what throws shadows by it.
    pub lit_in: u64, pub shades_in: u64,
}
/// Where an object is at one time.
#[derive(Clone, Copy)]
pub struct Pose { pub to_world: Affine3A, pub to_local: Affine3A, pub normals: Mat3 }
impl Pose { fn normal(&self, n: Vec3) -> Vec3 { (self.normals * n).normalize_or_zero() } }
impl Inst {
    #[inline] pub fn slot(&self, prim: u32) -> &Slot { &self.slots[if self.tri_slot.is_empty() { 0 } else { self.tri_slot[prim as usize] as usize }] }
    pub fn tree(&self) -> &Bvh { match &self.shape { Body::Mesh(g) => g.tree(), Body::Hair(h) => &h.bvh, Body::Balls(b) => &b.bvh } }
    #[inline] pub fn pose(&self, time: f32) -> Pose { match &self.track { None => Pose { to_world: self.to_world, to_local: self.to_local, normals: self.normals }, Some(t) => { let m = t.matrix(time); let l = m.inverse(); Pose { to_world: m, to_local: l, normals: Mat3::from(l.matrix3).transpose() } } } }
    #[inline] pub fn placed(&self, time: f32) -> Placed<'_> { Placed { bvh: self.bend.as_ref().map_or_else(|| self.tree(), |b| b.tree(time)), to_local: match &self.track { None => self.to_local, Some(t) => t.matrix(time).inverse() }, bend: self.bend.as_ref(), balls: if let Body::Balls(b) = &self.shape { Some(b) } else { None } } }
    /// A triangle in object space.
    #[inline] pub fn tri(&self, i: u32, time: f32) -> [Vec3; 3] { match (&self.bend, &self.shape) { (Some(b), _) => b.tri(i, time), (_, Body::Mesh(g)) => g.tris[i as usize], _ => [Vec3::ZERO; 3] } }
    fn corner(&self, g: &Geom, c: u32, time: f32) -> Vec3 { match &self.bend { Some(b) => b.normal(c, time), None => g.normals[c as usize] } }
    /// Everything a ray meets on the object alone, a ray in world space.
    pub fn meet(&self, r: &Ray, mut f: impl FnMut(RawHit) -> Reply) -> bool { let p = self.placed(r.time); let l = Ray { o: p.to_local.transform_point3(r.o), d: p.to_local.transform_vector3(r.d), ..*r }; match (p.bend, p.balls) { (None, None) => intersect(p.bvh, &l, f), _ => intersect_all(&one(), &|_| Some(Placed { to_local: Affine3A::IDENTITY, ..p }), &l, |_, h| f(h)) } }
    pub fn bounds(&self) -> Aabb { let b = self.bend.as_ref().map_or_else(|| self.tree().bounds, |b| b.bounds); match &self.track { Some(t) => t.sweep(&b), None => b.transform(&self.to_world) } }
    pub fn geom(&self) -> Option<&Geom> { if let Body::Mesh(g) = &self.shape { Some(g) } else { None } }
    pub fn world_tri(&self, t: u32, time: f32) -> [Vec3; 3] { let m = self.pose(time).to_world; self.tri(t, time).map(|p| m.transform_point3(p)) }
}
/// A glowing triangle.
#[derive(Clone, Copy, Debug)]
pub struct Glow { pub inst: u32, pub prim: u32 }
#[derive(Default)]
pub struct Sky { pub shader: Option<u32>, pub map: Option<EnvMap>, pub constant: Option<Vec3>, pub visible: u32, pub group: u8 }

pub struct Prepared {
    pub shaders: Vec<Shader>, pub insts: Vec<Inst>, pub top: Bvh, pub camera: Option<Camera>, pub camera_info: CameraInfo,
    pub lamps: Vec<Lamp>, /// Lamps other than suns with a surface that rays can meet, and suns.
    pub solid_lamps: Vec<u32>, /// Over `solid_lamps`.
    pub lamp_tree: Bvh, pub suns: Vec<u32>,
    pub glows: Vec<Glow>, /// By `Inst::glow_base` + triangle: emitter number or u32::MAX.
    pub glow_of: Vec<u32>, /// Emitters are the lamps that are not suns (`local_lamps`), then the glowing triangles; the distant lights are the suns, then the sky.
    pub lights: LightTree, pub local_lamps: Vec<u32>, pub lamp_emitter: Vec<u32>, pub sky: Sky, pub sky_pick: Option<usize>, pub catchers: bool, pub see_through: bool, pub media: Vec<Medium>, pub world_medium: u32,
}

/// A ray's best hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found { pub t: f32, pub u: f32, pub v: f32, pub inst: u32, pub prim: u32, /// Of the ray.
    pub time: f32 }
pub const NONE: u32 = u32::MAX;

fn sources(p: &Program, i: &EvalInstance, original: Option<&Mesh>, doc: &Document, hair: bool, memo: &mut HashMap<(usize, u8), Arc<Vec<Vec4>>>) -> Result<Vec<Source>> {
    let m = &i.mesh; let none = || Source::Const(Vec4::ZERO); let key = Arc::as_ptr(m) as usize;
    let uv_name = |n: &str| -> Option<String> { if n.is_empty() { m.uv_maps.get(m.active_render_uv).or(m.uv_maps.first()).cloned() } else { Some(n.to_string()) } };
    let mesh_attr = |n: &str| match m.attributes.get_full(n) { Some((k, _, a)) => match (&a.data, a.domain) { (xen_core::AttrData::Float2(_), Domain::Corner) => Source::Uv(k), _ => Source::Mesh(k, a.domain) }, None => Source::Const(Vec4::W) };
    p.attributes.iter().map(|a| Ok(match a {
        AttributeRef::Uv(_) if hair => Source::RootUv, AttributeRef::Hair => if hair { Source::Hair } else { none() }, AttributeRef::Generated if hair => Source::Hair,
        AttributeRef::Generated => generated(m, original), AttributeRef::Uv(n) => uv_name(n).map_or_else(none, |n| if m.uv(&n).is_some() { mesh_attr(&n) } else { none() }),
        AttributeRef::UvTangent(n) => { let Some(n) = uv_name(n).filter(|n| m.uv(n).is_some()) else { return Ok(none()) }; Source::Corner(Arc::new(xen_mesh::tangent::mikktspace(m, &n)?.into_iter().map(Vec4::from_array).collect())) }
        AttributeRef::Color(n) => { let n = if n.is_empty() { m.active_color.clone().unwrap_or_default() } else { n.clone() }; if m.attributes.contains_key(&n) { mesh_attr(&n) } else { none() } }
        AttributeRef::Geometry(n) if n == xen_shade::OBJECT_NORMAL || n == xen_shade::UNDISPLACED_NORMAL => { if hair { return Ok(none()); } corner_normals(m) }
        AttributeRef::Geometry(n) if n == xen_shade::POINT => Source::Ball, AttributeRef::Geometry(n) if n == xen_shade::POINT_RANDOM => Source::BallRandom,
        AttributeRef::Geometry(n) => if n == "position" || n == xen_shade::UNDISPLACED { Source::Generated(Arc::new(m.positions.clone()), Vec3::ZERO, Vec3::ONE) } else { mesh_attr(n) },
        AttributeRef::Object(n) => object_value(n, i, doc).map_or_else(|| mesh_attr(n), Source::Const), AttributeRef::Grid(_) => none(),
        AttributeRef::Instancer(n) => Source::Const(i.more.instancer.as_ref().and_then(|m| m.get(n)).map_or(Vec4::W, |v| Vec4::from_array(*v))), AttributeRef::ViewLayer(_) => none(),
        AttributeRef::Pointiness => if hair { Source::Const(Vec4::new(0.0, 0.0, 0.0, 1.0)) } else { Source::Point(memo.entry((key, 0)).or_insert_with(|| Arc::new(pointiness(m))).clone()) },
        AttributeRef::RandomPerIsland => if hair { none() } else { Source::Point(memo.entry((key, 1)).or_insert_with(|| Arc::new(islands(m))).clone()) },
    })).collect()
}

/// The interpolated normal of each corner, flat where the face is.
pub(crate) fn corner_normals(m: &Mesh) -> Source { let mut v: Vec<Vec4> = m.corner_normals().into_iter().map(|n| n.extend(1.0)).collect(); let g = Geom::of(m); for (t, c) in g.corners.iter().enumerate() { if !g.smooth[t] { let n = g.flat(t).normalize_or(Vec3::Z).extend(1.0); for c in c { v[*c as usize] = n; } } } Source::Corner(Arc::new(v)) }
impl Prepared {
    /// Everything a render needs; call `build_trees` before tracing with it.
    pub fn new(s: &EvalScene, o: &RenderOptions) -> Result<Self> { Self::with(s, o, true, true, &|i| !i.hide_render) }
    /// The world's ray visibility is read from its properties `cycles_visibility.camera`, `.diffuse`, `.glossy` and `.transmission`.
    /// `keep`: only the objects it accepts are placed; instances keep the scene's order. `lit`: with lamps, glowing surfaces and the sky.
    pub fn with(s: &EvalScene, o: &RenderOptions, camera: bool, lit: bool, keep: &dyn Fn(&EvalInstance) -> bool) -> Result<Self> {
        let doc = &s.doc; let mut shaders = vec![]; let mut by_mat: HashMap<Option<Id<Material>>, u32> = HashMap::new(); let mut memo = HashMap::new(); let mut insts = vec![]; let mut media = vec![];
        let mut shader = |id: Option<Id<Material>>, shaders: &mut Vec<Shader>| -> Result<u32> {
            let id = id.filter(|i| doc.materials.get(*i).is_some()); if let Some(k) = by_mat.get(&id) { return Ok(*k); }
            let sh = match id { Some(i) => Shader::new(doc, xen_shade::compile_surface(doc, i)?, doc.materials.get(i))?, None => {
                // No material: Cycles' default surface, diffuse at 0.8.
                let mut d = Document::new(); let i = d.new_material("Default"); let m = d.materials.get_mut(i).expect("just added"); m.use_nodes = false; m.props.set("diffuse_color", PropValue::Floats(vec![0.8, 0.8, 0.8, 1.0]))?; Shader::new(&d, xen_shade::compile_surface(&d, i)?, None)? } };
            shaders.push(sh); let k = shaders.len() - 1; by_mat.insert(id, k as u32);
            if let Some(i) = id { for (n, (name, color)) in o.aovs.iter().enumerate() { if let Some(a) = xen_shade::compile_aov(doc, i, name, *color)? { let a = Shader::new(doc, a, None)?; shaders.push(a); let at = shaders.len() as u32 - 1; shaders[k].aovs.push((n as u8, at)); } } }
            if let Some(i) = id && let Some(d) = xen_shade::compile_displacement(doc, i)? { let d = Shader::new(doc, d, None)?; shaders.push(d); shaders[k].moves = shaders.len() as u32 - 1; }
            if let Some(i) = id && shaders[k].program.info.volume && let Some(v) = xen_shade::compile_volume(doc, i)? { let v = Shader::new(doc, v, doc.materials.get(i))?; shaders.push(v); shaders[k].volume = shaders.len() as u32 - 1; } Ok(k as u32)
        };
        let round = match doc.scene.get("CyclesCurveRenderSettings").str("shape") { "THICK" => true, "THICK_LINEAR" => return Err(xen_core::XenError::unsupported("hair as linear 3D curves (Curves > Shape); use Rounded Ribbons or 3D Curves")), _ => false };
        let mut bends: Vec<(usize, Arc<xen_core::block::Motion>)> = vec![]; let blur = o.shutter.is_some(); let links = Links::new(s)?;
        type Memo = HashMap<(usize, u8), Arc<Vec<Vec4>>>; let more = |sh: &[Shader], k: u32, i: &EvalInstance, original: Option<&Mesh>, hair: bool, memo: &mut Memo| -> Result<Vec<(u32, Vec<Source>)>> { let s = &sh[k as usize]; s.aovs.iter().map(|a| a.1).chain((s.moves != NONE).then_some(s.moves)).map(|j| Ok((j, sources(&sh[j as usize].program, i, original, doc, hair, memo)?))).collect() };
        for i in s.instances.iter().filter(|i| keep(i)) {
            let to_world = Affine3A::from_mat4(i.matrix); if !to_world.is_finite() || to_world.matrix3.determinant().abs() < 1e-30 { continue; }
            let ob = doc.objects.get(i.object); let original = ob.and_then(|o| if let xen_core::ObjectData::Mesh(m) = &o.data { doc.mesh(*m) } else { None }).map(|m| &**m);
            let info = ob.map(|o| object_info(i.matrix, o, i.random)).unwrap_or_default(); let f = |k: &str| ob.map_or(0.0, |o| o.props.f32(k)); let seen = mask(&i.visibility);
            let corners_first = { let q = to_world.matrix3; let l = [q.x_axis, q.y_axis, q.z_axis].map(|v| v.length()); let big = l[0].max(l[1]).max(l[2]); let even = l.iter().all(|x| (x - big).abs() < 1e-5 * big) && [q.x_axis.dot(q.y_axis), q.y_axis.dot(q.z_axis), q.z_axis.dot(q.x_axis)].iter().all(|x| x.abs() < 1e-5 * big * big); !even && s.instances.iter().filter(|o| Arc::ptr_eq(&o.mesh, &i.mesh)).count() == 1 };
            let base = |shape, slots, tri_slot, strands| Inst { corners_first, shape, mesh: i.mesh.clone(), strands, to_local: to_world.inverse(), normals: Mat3::from(to_world.matrix3).inverse().transpose(), flipped: to_world.matrix3.determinant() < 0.0, to_world, visible: seen | if i.visibility.shadow_catcher { seen << see::CATCHER_SHIFT } else { 0 }, holdout: i.visibility.holdout, catcher: i.visibility.shadow_catcher, info, object: i.object,
                terminator: f("shadow_terminator_geometry_offset"), shading_offset: 1.0 / (1.0 - 0.5 * f("shadow_terminator_shading_offset").clamp(0.0, 1.0)), slots, tri_slot, glow_base: NONE, track: blur.then_some(()).and(i.more.motion.as_ref()).and_then(|m| Track::new(&m.times, &m.matrices)), bend: None, flow: i.more.motion.clone().filter(|_| !blur),
                names: ob.map_or([0.0; 2], |o| [crypto_id(&o.name), crypto_id(&top_name(doc, o))]), origin: Origin { hidden: !i.visibility.shadow_catcher, ..links.origin(i.object, &i.more, o, doc) }, lit_in: links.holding(i.object, 0), shades_in: links.holding(i.object, 1) };
            if i.mesh.faces_len() > 0 {
                let g = Geom::of(&i.mesh); let mut slots = vec![];
                for m in if i.materials.is_empty() { &[None][..] } else { &i.materials } { let k = shader(*m, &mut shaders)?; slots.push(Slot { shader: k, sources: sources(&shaders[k as usize].program, i, original, doc, false, &mut memo)?, more: more(&shaders, k, i, original, false, &mut memo)?, medium: NONE }); }
                let n = slots.len(); let tri_slot = if n > 1 { g.face.iter().map(|&f| i.mesh.material_index(f as usize).min(n - 1) as u16).collect() } else { vec![] };
                if !g.tris.is_empty() {
                    let grids = grids(i, "LINEAR"); let mut inst = base(Body::Mesh(g), slots, tri_slot, None);
                    for s in &mut inst.slots { let v = shaders[s.shader as usize].volume; if v != NONE { let space = original.filter(|o| o.positions.len() == i.mesh.positions.len()).unwrap_or(&i.mesh); let mut b = Aabb::EMPTY; for p in &space.positions { b.grow(*p); } s.medium = media.len() as u32; media.push(Medium::new(insts.len() as u32, v, &shaders[v as usize], &grids, &b, inst.to_local, &|a| constant(a, i, doc))); } }
                    if blur && let Some(m) = i.more.motion.as_ref().filter(|m| !m.positions.is_empty()) { bends.push((insts.len(), m.clone())); } insts.push(inst);
                }
            }
            if i.more.volumes.as_ref().is_some_and(|v| !v.is_empty()) && i.mesh.faces_len() == 0 {
                // A box around the grids stands for the object; its material's surface plays no part.
                let m = i.materials.first().copied().flatten(); let k = shader(m, &mut shaders)?; let v = shaders[k as usize].volume; if v == NONE { continue; } let how = m.and_then(|m| doc.materials.get(m)).and_then(|m| m.props.get("cycles.volume_interpolation")).and_then(|v| v.as_str()).unwrap_or("LINEAR").to_string();
                let grids = grids(i, &how); let mut b = Aabb::EMPTY; for g in &grids { let q = g.1.bounds(); b.grow(q.lo); b.grow(q.hi); } if b.is_empty() { continue; }
                let mut skin = Shader::new(doc, Program { name: shaders[k as usize].program.name.clone(), info: xen_shade::Info { hollow: true, volume: true, ..Default::default() }, ..Default::default() }, None)?; skin.volume = v; shaders.push(skin); let k = shaders.len() as u32 - 1;
                let m = cube(&b)?; let mut inst = base(Body::Mesh(Geom::of(&m)), vec![Slot { shader: k, sources: vec![], more: vec![], medium: media.len() as u32 }], vec![], None); inst.mesh = m;
                let mut medium = Medium::new(insts.len() as u32, v, &shaders[v as usize], &grids, &b, inst.to_local, &|a| constant(a, i, doc)); if ob.is_some_and(|o| volume_space(o, doc)) { medium.scale = 1.0 / to_world.transform_vector3(Vec3::splat(1.0 / 3f32.sqrt())).length().max(1e-20); }
                media.push(medium); insts.push(inst);
            }
            if let Some(m) = &i.more.points && !m.positions.is_empty() {
                let r = m.attributes.get("radius").and_then(|a| if let xen_core::AttrData::Float(v) = &a.data { Some(v) } else { None }); let at: Vec<Vec4> = m.positions.iter().enumerate().map(|(k, p)| p.extend(r.and_then(|r| r.get(k)).copied().unwrap_or(0.01))).collect();
                let k = shader(i.materials.first().copied().flatten(), &mut shaders)?; let own = EvalInstance { mesh: m.clone(), ..i.clone() }; let (sources, more) = (sources(&shaders[k as usize].program, &own, None, doc, false, &mut memo)?, more(&shaders, k, &own, None, false, &mut memo)?); let mut q = base(Body::Balls(crate::round::Balls::new(at)), vec![Slot { shader: k, sources, more, medium: NONE }], vec![], None); q.mesh = m.clone(); insts.push(q);
            }
            if let Some(st) = &i.strands { let h = Hair::of(st, round); if !h.segs.is_empty() { let k = shader(st.material, &mut shaders)?; let slots = vec![Slot { shader: k, sources: sources(&shaders[k as usize].program, i, original, doc, true, &mut memo)?, more: more(&shaders, k, i, original, true, &mut memo)?, medium: NONE }]; let mut q = base(Body::Hair(h), slots, vec![], Some(st.clone())); if blur && let Some(m) = &i.more.motion && i.mesh.faces_len() == 0 { q.bend = Bend::new(m, &q.shape, &i.mesh, Some(st)); } insts.push(q); } }
        }
        let mut p = Self { shaders, insts, top: Bvh::boxes(&[]), camera: None, camera_info: CameraInfo::default(), lamps: vec![], solid_lamps: vec![], lamp_tree: Bvh::boxes(&[]), suns: vec![], glows: vec![], glow_of: vec![], lights: LightTree::new(&[], vec![]), local_lamps: vec![], lamp_emitter: vec![], sky: Sky::default(), sky_pick: None, catchers: false, see_through: false, media, world_medium: NONE };
        let ways = p.displace(); for (k, m) in bends { let way = ways.get(&k); let m = match way { None => m, Some(w) => Arc::new(xen_core::block::Motion { positions: m.positions.iter().map(|p| Arc::new(p.iter().zip(w.iter()).map(|(p, d)| *p + *d).collect())).collect(), ..(*m).clone() }) }; let i = &mut p.insts[k]; i.bend = Bend::new(&m, &i.shape, &i.mesh, None); }
        if camera { let c = s.camera.as_ref().ok_or_else(|| xen_core::XenError::invalid("the scene has no camera: add one and make it the scene's camera"))?; let c = Camera::new(c, o)?; p.camera_info = c.info(); p.camera = Some(c); }
        p.catchers = p.insts.iter().any(|i| i.catcher && !i.holdout); p.see_through = p.insts.iter().any(|i| i.slots.iter().any(|s| p.shaders[s.shader as usize].see_through));
        if !lit { p.media.clear(); for s in p.insts.iter_mut().flat_map(|i| &mut i.slots) { s.medium = NONE; } return Ok(p); }
        for l in s.lights.iter().filter(|l| !l.hide_render) {
            let mut lamp = Lamp::new(l, mask(&l.visibility), 0); if max3(lamp.strength) <= 0.0 && lamp.strength.min_element() >= 0.0 { continue; }
            lamp.origin = Origin { hidden: !l.visibility.shadow_catcher, ..links.origin(l.object, &l.more, o, doc) }; if l.light.use_nodes { let sh = Shader::new(doc, xen_shade::compile_light(doc, &l.light)?, None)?; match sh.glow { Some(g) => { if g == Vec3::ZERO { continue; } lamp.strength *= g; } None => { p.shaders.push(sh); lamp.program = Some(p.shaders.len() - 1); } } }
            p.lamps.push(lamp);
        }
        if let Some(w) = doc.scene.world.filter(|w| doc.worlds.get(*w).is_some()) {
            let suns: Vec<f32> = doc.worlds.get(w).map(|w| w.tree.nodes.values().filter(|n| n.idname == "ShaderNodeTexSky" && n.props.bool("sun_disc")).map(|n| n.props.f32("sun_elevation")).collect()).unwrap_or_default();
            p.sky(Shader::new(doc, xen_shade::compile_world(doc, w)?, None)?, &suns); p.sky.group = group_of(doc.worlds.get(w).map(|w| w.props.str("lightgroup")), o);
            if let Some(w) = doc.worlds.get(w) { for (k, bit) in [("camera", see::CAMERA), ("diffuse", see::DIFFUSE), ("glossy", see::GLOSSY), ("transmission", see::TRANSMIT)] { if w.props.get(&format!("cycles_visibility.{k}")).and_then(PropValue::as_bool) == Some(false) { p.sky.visible &= !bit; } } }
        }
        if let Some(w) = doc.scene.world.filter(|w| doc.worlds.get(*w).is_some()) && let Some(v) = xen_shade::compile_world_volume(doc, w)? {
            let mut v = Shader::new(doc, v, None)?; v.method = match doc.worlds.get(w).and_then(|w| w.props.get("cycles.volume_sampling")).and_then(|v| v.as_str()) { Some("DISTANCE") => Method::Distance, Some("MULTIPLE_IMPORTANCE") => Method::Both, _ => Method::Equiangular };
            p.world_medium = p.media.len() as u32; p.media.push(Medium::new(NONE, p.shaders.len() as u32, &v, &[], &Aabb::EMPTY, Affine3A::IDENTITY, &|_| Vec4::ZERO)); p.shaders.push(v);
        }
        for m in &mut p.media { m.group = if m.inst == NONE { p.sky.group } else { p.insts[m.inst as usize].origin.group }; } p.gather(); p.fill_media(); Ok(p)
    }
    /// Builds what the CPU traces rays with; needed before any of the ray functions. Everything else works without.
    pub fn build_trees(&mut self) { 
        // Equal meshes share one tree: build each once.
        let mut seen = std::collections::HashSet::new(); let each: Vec<&Geom> = self.insts.iter().filter_map(|i| match &i.shape { Body::Mesh(g) => Some(&**g), _ => None }).filter(|g| seen.insert(*g as *const Geom)).collect(); each.par_iter().for_each(|g| { g.tree(); });
        self.top = Bvh::boxes(&self.insts.iter().map(Inst::bounds).collect::<Vec<_>>()); }
    /// `suns`: the heights, in radians, at which sky textures show a sun.
    fn sky(&mut self, sh: Shader, suns: &[f32]) {
        self.sky.visible = see::ALL; self.sky.constant = sh.glow; self.shaders.push(sh); let k = self.shaders.len() as u32 - 1; self.sky.shader = Some(k); if self.sky.constant.is_some() { return; }
        // As fine as the biggest image, at least 1024 cells wide.
        let w = self.shaders[k as usize].textures.iter().map(|t| t.width as usize).max().unwrap_or(0).clamp(1024, 4096); let h = w / 2; let cells: Vec<Vec2> = (0..w * h).map(|i| Vec2::new((i % w) as f32 + 0.5, (i / w) as f32 + 0.5)).collect();
        let base = self.glare(k, &cells, w, h); let mean = base.iter().sum::<f32>() / base.len() as f32;
        // A sun's disc is about a cell wide: around such glare, and at the heights where a sky texture has its sun, look closer, or
        // the parts that no cell centre meets would only be found by chance.
        const FINE: usize = 4; const LOOK: usize = 4; let peak = base.iter().copied().fold(0.0, f32::max); let mut near = vec![false; w * h];
        if w == 1024 {
            if peak > mean * 30.0 { for (i, v) in base.iter().enumerate() { if *v > peak * 0.05 { for y in (i / w).saturating_sub(1)..(i / w + 2).min(h) { for x in [w - 1, 0, 1] { near[y * w + (i % w + x) % w] = true; } } } } }
            for e in suns { let y = ((e / std::f32::consts::PI + 0.5) * h as f32) as usize; for y in y.saturating_sub(1)..(y + 2).min(h) { near[y * w..(y + 1) * w].fill(true); } }
        }
        let list: Vec<usize> = (0..w * h).filter(|&i| near[i]).collect(); if list.is_empty() || list.len() > w * h / 50 { self.sky.map = EnvMap::new(w, h, base); return; }
        // Points on the borders too: a disc's rim must not slip through between them.
        const N: usize = FINE * LOOK + 1; let points: Vec<Vec2> = list.iter().flat_map(|&i| (0..N * N).map(move |q| Vec2::new((i % w) as f32 + (q % N) as f32 / (N - 1) as f32, (i / w) as f32 + (q / N) as f32 / (N - 1) as f32))).collect(); let close = self.glare(k, &points, w, h);
        if close.iter().copied().fold(peak, f32::max) <= mean * 30.0 { self.sky.map = EnvMap::new(w, h, base); return; }
        // The brightest spot counts for the whole of a small cell, so no direction is much brighter than its chance allows for.
        let (fw, fh) = (w * FINE, h * FINE); let mut fine: Vec<f32> = vec![0.0; fw * fh]; fine.par_chunks_mut(fw).enumerate().for_each(|(y, r)| for (x, v) in r.iter_mut().enumerate() { *v = base[y / FINE * w + x / FINE]; });
        for (c, i) in close.chunks(N * N).zip(&list) { for y in 0..FINE { for x in 0..FINE { let mut m = 0.0f32; for v in 0..=LOOK { for u in 0..=LOOK { m = m.max(c[(y * LOOK + v) * N + x * LOOK + u]); } } fine[(i / w * FINE + y) * fw + i % w * FINE + x] = m; } } }
        self.sky.map = EnvMap::new(fw, fh, fine);
    }
    /// Mean of the sky's colour at points of a w x h map.
    fn glare(&self, k: u32, at: &[Vec2], w: usize, h: usize) -> Vec<f32> {
        at.par_chunks(1024).map(|at| {
            let host = Shading::new(self, &[]); host.shader.set(k); let mut out = vec![Closures::default(); 64]; let mut v = Vec::with_capacity(at.len());
            for c in at.chunks(64) { let hits: Vec<Hit> = c.iter().map(|p| sky_hit(equirect_to_dir(p.x / w as f32, p.y / h as f32), flag::DIFFUSE, 0.0)).collect(); xen_shade::eval_batch(&self.shaders[k as usize].program, &hits, &host, &mut out[..c.len()]); v.extend(out[..c.len()].iter().map(|c| avg(finite(c.emission)))); } v
        }).flatten_iter().collect()
    }
    /// Fills the light tree.
    fn gather(&mut self) {
        let mut em = vec![]; self.lamp_emitter = vec![NONE; self.lamps.len()]; let mut distant = vec![]; let mut solid = vec![];
        for (i, l) in self.lamps.iter().enumerate() {
            if let Shape::Sun { angle, .. } = &l.shape { self.suns.push(i as u32); distant.push(Distant { irradiance: avg(l.strength).abs(), dir: Some(l.co), angle: *angle }); continue; }
            
            let r = |v: Vec3| Aabb { lo: l.co - v, hi: l.co + v }; let half = std::f32::consts::FRAC_PI_2;
            let (bounds, axis, spread, falloff) = match &l.shape {
                Shape::Point { radius, .. } => (r(Vec3::splat(*radius)), Vec3::Z, std::f32::consts::PI, half), Shape::Spot { radius, dir, spread, .. } => (r(Vec3::splat(*radius)), *dir, 0.0, if *radius > 0.0 { half } else { spread.clamp(-1.0, 1.0).acos() }),
                Shape::Area { u, v, lu, lv, dir, tan_half, .. } => (r((*u * *lu * 0.5).abs() + (*v * *lv * 0.5).abs()), *dir, 0.0, if *tan_half == f32::MAX { half } else { tan_half.atan() }), Shape::Sun { .. } => continue,
            };
            if l.has_size() { self.solid_lamps.push(i as u32); solid.push(bounds); }
            self.lamp_emitter[i] = em.len() as u32; self.local_lamps.push(i as u32); em.push(Emitter { bounds, axis, spread, falloff, power: l.power().abs() / std::f32::consts::PI });
        }
        self.lamp_tree = Bvh::boxes(&solid);
        for k in 0..self.insts.len() {
            let i = &self.insts[k]; let Body::Mesh(g) = &i.shape else { continue }; if !i.slots.iter().any(|s| { let s = &self.shaders[s.shader as usize]; s.may(has::EMISSION) && s.glow != Some(Vec3::ZERO) }) { continue; }
            let glow: Vec<Option<Emitter>> = (0..g.tris.len()).into_par_iter().map_init(|| (Shading::new(self, &[]), Closures::default()), |(host, c), t| {
                let sh = &self.shaders[i.slot(t as u32).shader as usize]; if !sh.may(has::EMISSION) { return None; }
                let e = match sh.glow { Some(g) => avg(g), None => { let mut e = 0.0; for (u, v) in [(1.0 / 3.0, 1.0 / 3.0), (0.1, 0.1), (0.8, 0.1), (0.1, 0.8)] { let hit = self.surface(k as u32, t as u32, u, v, 0.0); host.shader.set(i.slot(t as u32).shader); xen_shade::eval(&sh.program, &hit, host, c); e += avg(finite(c.emission)) * 0.25; } e } };
                // Dim surfaces are found well enough by the rays that bounce into them.
                if e < 0.05 { return None; }
                let w = i.world_tri(t as u32, 0.0); let n = (w[1] - w[0]).cross(w[2] - w[0]); let area = n.length() * 0.5; if area <= 0.0 { return None; } let mut b = Aabb::EMPTY; for p in w { b.grow(p); }
                // Shines to both sides.
                Some(Emitter { bounds: b, axis: n / (2.0 * area), spread: std::f32::consts::PI, falloff: std::f32::consts::FRAC_PI_2, power: e * area })
            }).collect();
            if glow.iter().all(Option::is_none) { continue; }
            self.insts[k].glow_base = self.glow_of.len() as u32;
            for (t, e) in glow.into_iter().enumerate() { self.glow_of.push(if let Some(e) = e { em.push(e); self.glows.push(Glow { inst: k as u32, prim: t as u32 }); em.len() as u32 - 1 } else { NONE }); }
        }
        if let Some(m) = &self.sky.map { self.sky_pick = Some(distant.len()); // Pi times the mean radiance; `total` still holds the sine of the map's rows.
            distant.push(Distant { irradiance: m.total * std::f32::consts::PI * std::f32::consts::FRAC_PI_2, dir: None, angle: 0.0 }); }
        // The whole power of round lamps is four times what `Lamp::power` says.
        let more: f32 = self.lamps.iter().filter(|l| matches!(l.shape, Shape::Point { .. } | Shape::Spot { .. })).map(|l| 3.0 * l.power()).sum(); self.lights = LightTree::new(&em, distant); if let Some(n) = self.lights.nodes.first_mut() { n.e.power += more; }
    }

    /// The nearest thing that rays of the kinds in `visible` can meet; `skip` is the (instance, triangle) the ray starts on.
    #[inline]
    pub fn nearest(&self, r: &Ray, visible: u32, skip: (u32, u32)) -> Option<Found> {
        let mut best = None; intersect_all(&self.top, &|i| self.placed(i, visible, r.time), r, |i, h| { if (i, h.prim) == skip { return Reply::Ignore; } best = Some(Found { t: h.t, u: h.u, v: h.v, inst: i, prim: h.prim, time: r.time }); Reply::Keep }); best
    }
    /// The nearest hit on the instances marked in `which`.
    pub fn nearest_of(&self, r: &Ray, which: &[bool]) -> Option<Found> { let mut best = None; intersect_all(&self.top, &|i| { let q = &self.insts[i as usize]; which[i as usize].then(|| q.placed(r.time)) }, r, |i, h| { best = Some(Found { t: h.t, u: h.u, v: h.v, inst: i, prim: h.prim, time: r.time }); Reply::Keep }); best }
    #[inline] pub(crate) fn placed(&self, i: u32, visible: u32, time: f32) -> Option<Placed<'_>> { let i = &self.insts[i as usize]; (i.visible & visible != 0).then(|| i.placed(time)) }
    /// Whether the lamp whose objects are set `k` lights the instance.
    #[inline] pub fn lit_by(&self, i: u32, k: u8) -> bool { k == NO_SET || self.insts.get(i as usize).is_none_or(|i| i.lit_in >> k & 1 == 1) }
    fn in_way(&self, i: u32, visible: u32, shades: u8, time: f32) -> Option<Placed<'_>> { if shades != NO_SET && self.insts[i as usize].shades_in >> shades & 1 == 0 { return None; } self.placed(i, visible, time) }
    pub fn blocked(&self, r: &Ray, visible: u32, skip: (u32, u32), skip2: (u32, u32), shades: u8) -> bool { intersect_all(&self.top, &|i| self.in_way(i, visible, shades, r.time), r, |i, h| if (i, h.prim) == skip || (i, h.prim) == skip2 { Reply::Ignore } else { Reply::Stop }) }
    /// Share of light that gets through, colour by colour; `limit` see-through surfaces at most.
    pub fn transmittance(&self, r: &Ray, visible: u32, skip: (u32, u32), skip2: (u32, u32), limit: u32, base: &Hit, dp: f32, inside: &Stack, rng: &Rng, w: &mut Scratch) -> Vec3 {
        if !self.see_through && inside.is_empty() { return if self.blocked(r, visible, skip, skip2, w.shades) { Vec3::ZERO } else { Vec3::ONE }; }
        let mut hits: Vec<Found> = vec![]; let mut solid = 0; let shades = w.shades;
        if intersect_all(&self.top, &|i| self.in_way(i, visible, shades, r.time), r, |i, h| {
            if (i, h.prim) == skip || (i, h.prim) == skip2 { return Reply::Ignore; } if !self.shaders[self.insts[i as usize].slot(h.prim).shader as usize].see_through { return Reply::Stop; } if !self.shaders[self.insts[i as usize].slot(h.prim).shader as usize].hollow { if solid >= limit { return Reply::Stop; } solid += 1; }
            hits.push(Found { t: h.t, u: h.u, v: h.v, inst: i, prim: h.prim, time: r.time }); Reply::Ignore
        }) { return Vec3::ZERO; }
        if hits.is_empty() && inside.is_empty() { return Vec3::ONE; } let mut st = *inside; let mut from = r.tmin; let mut leg = *rng; leg.scramble(dim::FADE); let out = &mut w.one;
        hits.sort_by(|a, b| a.t.total_cmp(&b.t).then((a.inst, a.prim).cmp(&(b.inst, b.prim)))); let mut t = Vec3::ONE; let host = Shading::new(self, &[]);
        for (n, h) in hits.iter().enumerate() {
            if !st.is_empty() { t *= self.fade(&st, &Ray { tmin: from, tmax: h.t, ..*r }, base, &leg, &mut w.fog); leg.next_bounce(); if max3(t.abs()) <= 1e-6 { return Vec3::ZERO; } } from = h.t; let slot = self.insts[h.inst as usize].slot(h.prim); if slot.medium != NONE { st.cross(slot.medium, self.leaving(h, r.d)); }
            if self.shaders[slot.shader as usize].hollow { continue; } let mut hit = self.hit(h, r.o, r.d, dp); hit.flags |= flag::SHADOW; hit.ray_depth = base.ray_depth + 1; (hit.diffuse_depth, hit.glossy_depth, hit.transmission_depth, hit.transparent_depth) = (base.diffuse_depth, base.glossy_depth, base.transmission_depth, base.transparent_depth + n as u32);
            let k = self.insts[h.inst as usize].slot(h.prim).shader; host.shader.set(k); let sh = &self.shaders[k as usize]; if sh.flat_hair() { hit = self.turned(&hit); } xen_shade::eval(&sh.program, &hit, &host, out); t *= finite(out.transparent); if out.has(has::PORTAL) || max3(t.abs()) <= 1e-6 { return Vec3::ZERO; }
        }
        if !st.is_empty() { t *= self.fade(&st, &Ray { tmin: from, ..*r }, base, &leg, &mut w.fog); } t
    }
    /// Shading point of a hit; `dp` is the width of a pixel there.
    pub fn hit(&self, f: &Found, o: Vec3, d: Vec3, dp: f32) -> Hit {
        let i = &self.insts[f.inst as usize]; let mut h = match &i.shape {
            Body::Mesh(_) => self.surface(f.inst, f.prim, f.u, f.v, f.time),
            Body::Balls(b) => { let m = i.pose(f.time); let p = o + d * f.t; let n = (p - m.to_world.transform_point3(b.at[f.prim as usize].truncate())).normalize_or(-d); Hit { time: f.time, position: p, normal: n, ng: n, instance: f.inst, prim: f.prim, ..Default::default() } }
            Body::Hair(s) => {
                let m = i.pose(f.time); let seg = i.bend.as_ref().map_or_else(|| s.segs[f.prim as usize], |b| b.segment(f.prim, f.time)); let lp = m.to_local.transform_point3(o) + m.to_local.transform_vector3(d) * f.t; let ld = m.to_local.transform_vector3(d).normalize(); let tan = catmull_d(&seg.0, f.u).truncate(); let t = tan.normalize_or(Vec3::X); let b = t.cross(-ld).normalize_or(ortho(t).0);
                if s.round { let q = lp - catmull(&seg.0, f.u).truncate(); let n = m.normal(if q == Vec3::ZERO { -ld } else { q }); let dpdu = m.to_world.transform_vector3(tan); Hit { time: f.time, position: m.to_world.transform_point3(lp), normal: n, ng: n, u: f.u, dpdu, dpdv: dpdu.cross(n), instance: f.inst, prim: f.prim, flags: flag::CURVE, ..Default::default() } } else {
                let n = m.normal((b * f.v - t.cross(b).normalize_or_zero() * safe_sqrt(1.0 - f.v * f.v)).normalize_or(-ld)); let dpdu = m.to_world.transform_vector3(tan);
                Hit { time: f.time, position: m.to_world.transform_point3(lp), normal: n, ng: -d, u: f.u, v: f.v, dpdu, dpdv: dpdu.cross(-d), instance: f.inst, prim: f.prim, flags: flag::CURVE, ..Default::default() } }
            }
        };
        h.incoming = -d; h.ray_length = f.t; if h.flags & flag::CURVE == 0 && h.ng.dot(d) > 0.0 { h.flags |= flag::BACKFACING; h.ng = -h.ng; h.normal = -h.normal; h.dpdu = -h.dpdu; h.dpdv = -h.dpdv; }
        if dp > 0.0 { let (a, b) = ortho(h.ng); h.dpdx = a * dp; h.dpdy = b * dp; } h
    }
    /// Shaders of flat hair read `ng` as the normal of the strand itself.
    pub fn turned(&self, h: &Hit) -> Hit {
        let i = &self.insts[h.instance as usize]; let Body::Hair(s) = &i.shape else { return *h }; let Some(st) = &i.strands else { return *h }; let (strand, seg) = s.place[h.prim as usize]; let a = (st.offsets[strand as usize] + seg) as usize;
        Hit { ng: i.pose(h.time).normal(s.across[a].lerp(s.across[a + 1], h.u)), ..*h }
    }
    /// The front of a triangle at barycentrics (u, v), seen head on.
    pub fn surface(&self, inst: u32, prim: u32, u: f32, v: f32, time: f32) -> Hit {
        let i = &self.insts[inst as usize]; let Body::Mesh(g) = &i.shape else { return Hit::default() }; let t = prim as usize; let m = i.pose(time); let [a, b, c] = i.tri(prim, time); let n = m.normal((b - a).cross(c - a).normalize_or_zero());
        let smooth = if !g.smooth[t] { n } else if i.corners_first { let [a, b, c] = g.corners[t].map(|c| m.normal(i.corner(g, c, time))); blend(a, b, c, u, v).try_normalize().unwrap_or(n) } else { let [a, b, c] = g.corners[t].map(|c| i.corner(g, c, time)); let s = m.normal(blend(a, b, c, u, v)); if s == Vec3::ZERO { n } else { s } };
        Hit { time, position: m.to_world.transform_point3(blend(a, b, c, u, v)), normal: smooth, ng: n, incoming: n, u, v, dpdu: m.to_world.transform_vector3(b - a), dpdv: m.to_world.transform_vector3(c - a), instance: inst, prim, ..Default::default() }
    }
    /// Render-active UV map at a hit, with 1 in z where there is one.
    pub fn uv(&self, h: &Hit) -> Vec3 { let i = &self.insts[h.instance as usize]; let Some(g) = i.geom() else { return Vec3::ZERO }; let m = &i.mesh; m.uv_maps.get(m.active_render_uv).or(m.uv_maps.first()).and_then(|n| m.uv(n)).map_or(Vec3::ZERO, |d| uv_at(d, &g.corners[h.prim as usize], h.u, h.v).extend(1.0)) }
    /// Start of a ray that leaves the surface: moved off it only when it would meet the same triangle again.
    pub fn leave(&self, h: &Hit, p: Vec3, d: Vec3) -> Vec3 {
        let i = &self.insts[h.instance as usize]; let Body::Mesh(_) = &i.shape else { return p }; let m = i.pose(h.time).to_local;
        if starts_inside(m.transform_point3(p), m.transform_vector3(d), &i.tri(h.prim, h.time)) { p } else { ray_offset(p, if d.dot(h.ng) < 0.0 { -h.ng } else { h.ng }) }
    }
    /// Lifts the start of a shadow ray onto the smooth surface that the triangles stand for (Cycles' terminator fix); false: the ray may meet its own triangle.
    pub fn smooth_offset(&self, h: &Hit, d: Vec3) -> (Vec3, bool) {
        let i = &self.insts[h.instance as usize]; let Body::Mesh(g) = &i.shape else { return (h.position, true) }; let t = h.prim as usize; let cut = i.terminator; if !g.smooth[t] || cut <= 0.0 { return (h.position, true); }
        let nl = h.normal.dot(d); let ng = if nl < 0.0 { -h.ng } else { h.ng }; let (nl, gl) = (nl.abs(), ng.dot(d)); let k = if nl < cut { (2.0 - (gl + nl) / cut).clamp(0.0, 1.0) } else { (1.0 - gl / cut).clamp(0.0, 1.0) }; if k <= 0.0 { return (h.position, true); }
        let m = i.pose(h.time); let p = i.tri(h.prim, h.time); let n = g.corners[t].map(|c| i.corner(g, c, h.time)); let (u, v, w) = (1.0 - h.u - h.v, h.u, h.v); let at = p[0] * u + p[1] * v + p[2] * w; let mut nn = n[0] * u + n[1] * v + n[2] * w; let world = m.normal(nn); if world == Vec3::ZERO { return (h.position, true); }
        // `nn` is moved like a direction, as Cycles does.
        nn = m.to_world.transform_vector3(nn);
        let a = (n[2] - n[0]).dot(p[0] - p[2]); let b = (n[2] - n[1]).dot(p[1] - p[2]); let c = (n[1] - n[0]).dot(p[1] - p[0]); let mut lift = a * u * (u - 1.0) + (a + b + c) * u * v + b * v * (v - 1.0);
        let side = if world.dot(ng) > 0.0 { 1.0 } else { -1.0 }; let near = |j: usize| { let (q, r) = (p[(j + 1) % 3], p[(j + 2) % 3]); let top = ((q - p[j]) * side).dot(n[j]).max(((r - p[j]) * side).dot(n[j])).max(0.0); (((p[j] - at) * side).dot(n[j]) + top).max(0.0) };
        let m = near(0).min(near(1)).min(near(2)); lift = if side > 0.0 { m.max(lift * 0.5) } else { (-m).min(lift * 0.5) }; (h.position + nn * (lift * k), gl > 0.0)
    }
}
/// The light group of this name.
fn group_of(n: Option<&str>, o: &RenderOptions) -> u8 { n.filter(|n| !n.is_empty()).and_then(|n| o.light_groups.iter().position(|g| g == n)).map_or(NO_SET, |k| k as u8) }
/// The name of the object at the top of the family.
pub(crate) fn top_name(doc: &Document, o: &Object) -> String { let mut o = o; for _ in 0..1000 { match o.parent.and_then(|p| doc.objects.get(p)) { Some(p) => o = p, None => break } } o.name.clone() }
/// Which lamps and glowing objects light and are shaded by only some objects: every different selection is a set.
struct Links([Vec<Arc<std::collections::BTreeSet<Id<Object>>>>; 2]);
impl Links {
    fn new(s: &EvalScene) -> Result<Self> {
        let mut sets = [vec![], vec![]];
        for m in s.instances.iter().map(|i| &i.more).chain(s.lights.iter().map(|l| &l.more)) { for (sets, x) in sets.iter_mut().zip([&m.receivers, &m.blockers]) { if let Some(x) = x && !sets.contains(x) { if sets.len() == 64 { return Err(xen_core::XenError::unsupported("light linking with more than 64 different selections of objects")); } sets.push(x.clone()); } } } Ok(Self(sets))
    }
    fn holding(&self, o: Id<Object>, k: usize) -> u64 { self.0[k].iter().enumerate().fold(0, |m, (i, s)| m | (s.contains(&o) as u64) << i) }
    fn origin(&self, id: Id<Object>, m: &xen_core::block::More, o: &RenderOptions, doc: &Document) -> Origin { let set = |k: usize, s: &Option<_>| s.as_ref().and_then(|s| self.0[k].iter().position(|x| x == s)).map_or(NO_SET, |i| i as u8); Origin { group: group_of(doc.objects.get(id).map(|o| o.props.str("lightgroup")), o), lights: set(0, &m.receivers), shades: set(1, &m.blockers), hidden: false } }
}
/// A property of the object: numbers fill all of xyz.
fn object_value(n: &str, i: &EvalInstance, doc: &Document) -> Option<Vec4> {
    let o = doc.objects.get(i.object)?; let v = o.custom.get(n).cloned().or_else(|| o.props.get(n).cloned())?; if let Some(f) = v.as_f64() { return Some(Vec4::new(f as f32, f as f32, f as f32, 1.0)); }
    let Some(f) = v.as_floats() else { return Some(Vec4::W) }; let g = |i: usize, d: f32| f.get(i).map_or(d, |x| *x as f32); Some(Vec4::new(g(0, 0.0), g(1, 0.0), g(2, 0.0), g(3, 1.0)))
}
/// The grids of an instance, by name.
fn grids(i: &EvalInstance, how: &str) -> Vec<(String, Arc<Grid>)> { i.more.volumes.iter().flat_map(|v| v.iter()).filter(|g| !g.level_set).filter_map(|g| Some((g.name.clone(), Arc::new(Grid::new(g, how == "CUBIC")?)))).collect() }
/// An object's attribute inside its volume.
fn constant(a: &AttributeRef, i: &EvalInstance, doc: &Document) -> Vec4 {
    match a { AttributeRef::Object(n) => object_value(n, i, doc).unwrap_or(Vec4::W), AttributeRef::Instancer(_) => Vec4::W, _ => Vec4::ZERO }
}
/// "Space" of a volume object's rendering settings: Object keeps the opacity whatever the object's size.
fn volume_space(o: &Object, doc: &Document) -> bool { let xen_core::ObjectData::Block(b) = &o.data else { return true }; doc.blocks.get(*b).is_none_or(|b| b.props.get("render.space").and_then(|v| v.as_str()) != Some("WORLD")) }
fn cube(b: &Aabb) -> Result<Arc<Mesh>> {
    let p: Vec<Vec3> = (0..8).map(|k| Vec3::new(if k & 1 == 1 { b.hi.x } else { b.lo.x }, if k & 2 == 2 { b.hi.y } else { b.lo.y }, if k & 4 == 4 { b.hi.z } else { b.lo.z })).collect();
    Ok(Arc::new(Mesh::from_polygons("volume", p, &[], [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]])?))
}
/// A tree over a single box that every ray meets.
fn one() -> std::sync::Arc<Bvh> { static T: std::sync::OnceLock<Arc<Bvh>> = std::sync::OnceLock::new(); T.get_or_init(|| Arc::new(Bvh::boxes(&[Aabb { lo: Vec3::splat(-1e18), hi: Vec3::splat(1e18) }]))).clone() }
/// The shading point the background's program runs at.
pub fn sky_hit(d: Vec3, flags: u32, dd: f32) -> Hit { let (a, b) = ortho(-d); Hit { position: d, ray_length: f32::MAX, normal: -d, ng: -d, incoming: -d, dpdu: a, dpdv: b, dpdx: a * dd, dpdy: b * dd, flags, instance: NONE, prim: NONE, ..Default::default() } }

/// What the nodes ask the renderer. `rngs[hit.seed]` drives AO and Bevel at a hit; without one they return their neutral answer.
pub struct Shading<'a> { pub scene: &'a Prepared, pub rngs: &'a [ShadeRng], pub shader: std::cell::Cell<u32> }
/// `sharp`: how sharply the path has scattered so far (its smallest density): Bevel is skipped after blurry bounces.
#[derive(Clone, Copy)]
pub struct ShadeRng { pub rng: Rng, pub sharp: f32 }
impl<'a> Shading<'a> {
    pub fn new(scene: &'a Prepared, rngs: &'a [ShadeRng]) -> Self { Self { scene, rngs, shader: std::cell::Cell::new(0) } }
    /// Barycentrics after moving by `offset` pixels in the triangle's plane.
    fn moved(h: &Hit, o: Vec2) -> (f32, f32) {
        if o == Vec2::ZERO { return (h.u, h.v); } let m = h.dpdx * o.x + h.dpdy * o.y; let (a, b) = (h.dpdu, h.dpdv); let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b)); let det = aa * bb - ab * ab; if det <= 0.0 { return (h.u, h.v); }
        let (ma, mb) = (m.dot(a), m.dot(b)); (h.u + (ma * bb - mb * ab) / det, h.v + (mb * aa - ma * ab) / det)
    }
}
impl Host for Shading<'_> {
    fn attribute(&self, h: &Hit, k: u32, offset: Vec2) -> Vec4 {
        if h.instance == NONE { return h.position.extend(1.0); } let i = &self.scene.insts[h.instance as usize]; let slot = i.slot(h.prim); let list = if slot.more.is_empty() || self.shader.get() == slot.shader { &slot.sources } else { slot.more.iter().find(|m| m.0 == self.shader.get()).map_or(&slot.sources, |m| &m.1) }; let Some(src) = list.get(k as usize) else { return Vec4::ZERO };
        if let Source::Const(c) = src { return *c; }
        match &i.shape {
            Body::Mesh(g) => {
                let c = &g.corners[h.prim as usize]; let (u, v) = Self::moved(h, offset); let vert = |j: usize| i.mesh.corner_vert[c[j] as usize] as usize;
                match src {
                    Source::Uv(a) => { let xen_core::AttrData::Float2(d) = &i.mesh.attributes[*a].data else { return Vec4::ZERO }; let q = uv_at(d, c, u, v); Vec4::new(q.x, q.y, 0.0, 1.0) }
                    Source::Mesh(a, d) => { let data = &i.mesh.attributes[*a].data; let f = g.face[h.prim as usize]; if *d == Domain::Face { return value(data, f as usize); } let e = |j: usize| value(data, element(&i.mesh, *d, c[j], f)); blend(e(0), e(1), e(2), u, v) }
                    Source::Point(d) => blend(d[vert(0)], d[vert(1)], d[vert(2)], u, v), Source::Corner(d) => { let mut r = blend(d[c[0] as usize], d[c[1] as usize], d[c[2] as usize], u, v); r.w = d[c[0] as usize].w; r }
                    Source::Generated(p, lo, scale) => ((blend(p[vert(0)], p[vert(1)], p[vert(2)], u, v) - *lo) * *scale).extend(1.0), Source::Hair | Source::RootUv | Source::Ball | Source::BallRandom => Vec4::ZERO, Source::Const(c) => *c,
                }
            }
            Body::Balls(b) => match src { Source::Ball => { let m = i.pose(h.time).to_world; let p = b.at[h.prim as usize]; m.transform_point3(p.truncate()).extend(m.transform_vector3(Vec3::splat(p.w / 3f32.sqrt())).length()) } Source::BallRandom => Vec4::splat(xen_shade::generated::hash2(h.prim, 0) as f32 / u32::MAX as f32), Source::Mesh(a, Domain::Point) => value(&i.mesh.attributes[*a].data, h.prim as usize), Source::Point(d) => d[h.prim as usize], Source::Generated(p, lo, s) => ((p[h.prim as usize] - *lo) * *s).extend(1.0), Source::Const(c) => *c, _ => Vec4::ZERO },
            Body::Hair(s) => {
                let (st, seg) = s.place[h.prim as usize]; let Some(all) = &i.strands else { return Vec4::ZERO }; let (a, b) = (all.offsets[st as usize] as usize, all.offsets[st as usize + 1] as usize);
                match src {
                    Source::RootUv => all.root_uv.get(st as usize).map_or(Vec4::ZERO, |q| Vec4::new(q.x, q.y, 0.0, 1.0)),
                    Source::Hair => { let len: f32 = all.points[a..b].windows(2).map(|w| w[0].distance(w[1])).sum(); let r = catmull(&s.segs[h.prim as usize].0, h.u).w; Vec4::new((seg as f32 + h.u) / (b - a - 1) as f32, len, xen_shade::generated::hash2(st, 0) as f32 / u32::MAX as f32, 2.0 * r) }
                    _ => Vec4::ZERO,
                }
            }
        }
    }
    fn texture(&self, k: u32, uv: Vec2) -> Vec4 { self.scene.shaders[self.shader.get() as usize].textures.get(k as usize).map_or(Vec4::ZERO, |t| t.sample(uv)) }
    fn object(&self, h: &Hit) -> ObjectInfo { if h.instance == NONE && h.prim != NONE { return self.scene.lamps[h.prim as usize].info; } self.scene.insts.get(h.instance as usize).map(|i| match &i.track { None => i.info, Some(_) => { let m = i.pose(h.time); ObjectInfo { to_world: m.to_world.into(), to_object: m.to_local.into(), ..i.info } } }).unwrap_or_default() }
    fn other_object(&self, i: u32) -> ObjectInfo { self.scene.shaders[self.shader.get() as usize].others.get(i as usize).copied().unwrap_or_default() }
    fn camera(&self) -> CameraInfo { self.scene.camera_info }
    fn ao(&self, h: &Hit, n: Vec3, distance: f32, samples: u32, inside: bool, only_local: bool) -> f32 {
        let (Some(r), false) = (self.rngs.get(h.seed as usize), h.instance == NONE || samples == 0) else { return 1.0 }; let n = if inside { -n } else { n }; let mut open = 0;
        for k in 0..samples {
            let (d, _) = cos_hemisphere(n, r.rng.branch2(crate::path::dim::AO, k, samples)); let ray = Ray { o: self.scene.leave(h, h.position, d), d, tmin: 0.0, tmax: if distance > 0.0 { distance } else { f32::INFINITY }, time: h.time }; let me = (h.instance, h.prim);
            let shut = if only_local { self.scene.insts[h.instance as usize].meet(&ray, |q| if q.prim == h.prim { Reply::Ignore } else { Reply::Stop }) } else { self.scene.blocked(&ray, see::SHADOW, me, me, NO_SET) }; open += !shut as u32;
        }
        open as f32 / samples as f32
    }
    fn raycast(&self, h: &Hit, from: Vec3, dir: Vec3, far: f32, only_local: bool, bump: bool) -> Option<(f32, bool, Vec3)> {
        if far <= 0.0 || far.is_nan() || h.instance == NONE || !dir.is_finite() || !from.is_finite() || dir == Vec3::ZERO { return None; } let me = if !bump && from == h.position { (h.instance, h.prim) } else { (NONE, NONE) }; let r = Ray { o: from, d: dir, tmin: if bump { 0.055 * (h.dpdx.length() + h.dpdy.length()) } else { 0.0 }, tmax: far, time: h.time };
        let f = if only_local { let mut best: Option<Found> = None; self.scene.insts[h.instance as usize].meet(&r, |q| { if q.prim != me.1 && best.is_none_or(|b| q.t < b.t) { best = Some(Found { inst: h.instance, prim: q.prim, t: q.t, u: q.u, v: q.v, time: h.time }); } Reply::Ignore }); best } else { self.scene.nearest(&r, u32::MAX, me) }?;
        let s = self.scene.hit(&f, from, dir, 0.0); Some((f.t, f.inst == h.instance, s.normal))
    }
    fn bevel(&self, h: &Hit, radius: f32, samples: u32) -> Vec3 {
        let (Some(r), true) = (self.rngs.get(h.seed as usize), h.instance != NONE && radius > 0.0 && samples > 0) else { return h.normal }; let i = &self.scene.insts[h.instance as usize]; if i.geom().is_none() { return h.normal; } if r.sharp < 8.0 { return h.normal; }
        // Christensen and others: probe a disk along one of three axes and average the normals found (as Cycles).
        let mut sum = Vec3::ZERO; let cubic = |x: f32| if x >= radius { 0.0 } else { (1.0 - x / radius).powi(3) };
        for k in 0..samples {
            let q = r.rng.branch2(crate::path::dim::BEVEL, k, samples); let (axes, pick, a) = probe_axes(h.ng, q.x); let phi = std::f32::consts::TAU * a; let rr = quintic_root(q.y) * radius; let height = safe_sqrt(radius * radius - rr * rr);
            let o = h.position + axes[0] * height + (axes[1] * phi.cos() + axes[2] * phi.sin()) * rr; let l = Ray { o, d: -axes[0], tmin: 0.0, tmax: 2.0 * height, time: h.time };
            let mut hits = vec![]; i.meet(&l, |f| { hits.push(f); Reply::Ignore }); hits.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.prim.cmp(&b.prim)));
            for f in hits { let s = self.scene.surface(h.instance, f.prim, f.u, f.v, h.time); let pdf = [0, 1, 2].map(|j| pick[j] * axes[j].dot(s.ng).abs()); let w = pdf[0] / pdf.iter().map(|x| x * x).sum::<f32>().max(1e-20); let c = cubic(rr); if c > 0.0 { sum += s.normal * (w * cubic(s.position.distance(h.position)) / c); } }
        }
        let n = sum.normalize_or_zero(); if n == Vec3::ZERO { h.normal } else if h.flags & flag::BACKFACING != 0 { -n } else { n }
    }
    fn wireframe(&self, h: &Hit, size: f32, pixels: bool, offset: Vec2) -> bool {
        let Some(i) = self.scene.insts.get(h.instance as usize) else { return false }; if i.geom().is_none() { return false; } let w = i.world_tri(h.prim, h.time); let p = h.position + h.dpdx * offset.x + h.dpdy * offset.y;
        let width = if pixels { size * (h.dpdx.length() + h.dpdy.length()) * 0.25 } else { size * 0.5 };
        (0..3).any(|k| { let (a, e) = (w[k], w[(k + 1) % 3] - w[k]); (p - a).cross(e).length_squared() < e.length_squared() * width * width })
    }
}
/// Probe direction for bevels and Burley scattering: the normal half the time, else one of the tangents. Gives the axes (probe first), their chances and the number left over.
pub fn probe_axes(n: Vec3, u: f32) -> ([Vec3; 3], [f32; 3], f32) { let (t, b) = ortho(n); if u < 0.5 { ([n, t, b], [0.5, 0.25, 0.25], u * 2.0) } else if u < 0.75 { ([t, n, b], [0.25, 0.5, 0.25], (u - 0.5) * 4.0) } else { ([b, t, n], [0.25, 0.25, 0.5], (u - 0.75) * 4.0) } }
fn quintic_root(xi: f32) -> f32 { let mut x = 0.25f32; for _ in 0..10 { let x2 = x * x; let n = 1.0 - x; let f = 10.0 * x2 - 20.0 * x2 * x + 15.0 * x2 * x2 - 4.0 * x2 * x2 * x - xi; let d = 20.0 * x * n * n * n; if f.abs() < 1e-6 || d == 0.0 { break; } x = (x - f / d).clamp(0.0, 1.0); } x }
