//! Geometry as nodes hold it: shared parts, curves in columns, and what connects a mesh's elements.
use crate::value::{log, unlog, Bundle, Col, Ty};
use rayon::prelude::*;
use std::sync::{Arc, OnceLock};
use xen_core::{glam::{IVec3, Vec4}, *};
use xen_mesh::edit::Csr;

/// Curve attributes keep the domain "Face" for whole curves.
pub const CURVE: Domain = Domain::Face;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dom { Point, Edge, Face, Corner, Curve, Instance, /// Of drawings, which no geometry here has.
    Layer }
impl Dom {
    pub fn parse(s: &str) -> Result<Dom> { Ok(match s { "POINT" | "Point" => Dom::Point, "EDGE" | "Edge" => Dom::Edge, "FACE" | "Face" => Dom::Face, "CORNER" | "Face Corner" => Dom::Corner, "CURVE" | "SPLINE" | "Spline" => Dom::Curve, "LAYER" | "Layer" => Dom::Layer, "INSTANCE" | "Instance" => Dom::Instance, x => return Err(XenError::unsupported(format!("the {x} domain"))) }) }
    pub fn mesh(self) -> Option<Domain> { Some(match self { Dom::Point => Domain::Point, Dom::Edge => Domain::Edge, Dom::Face => Domain::Face, Dom::Corner => Domain::Corner, _ => return None }) }
    pub fn curve(self) -> Option<Domain> { match self { Dom::Point => Some(Domain::Point), Dom::Curve => Some(CURVE), _ => None } }
}
pub fn dom_of(d: Domain, curves: bool) -> Dom { match d { Domain::Point => Dom::Point, Domain::Edge => Dom::Edge, Domain::Face => if curves { Dom::Curve } else { Dom::Face }, Domain::Corner => Dom::Corner } }
pub type Attrs = IndexMap<String, Attribute>;
/// What a document's splines have and nodes only pass on: which points are chosen, and the other direction of a surface.
pub const FLAGS: &str = ".flags";
pub const ACROSS: &str = ".across";

#[derive(Clone, Debug, Default)]
pub struct Geo { pub name: String, pub mesh: Option<Arc<Mesh>>, pub curves: Option<Arc<Curves>>, /// Vertices only, sizes in "radius".
    pub points: Option<Arc<Mesh>>, /// Named grids.
    pub volumes: Option<Arc<Vec<(String, Arc<crate::grid::Grid>)>>>, pub inst: Option<Arc<Inst>>, pub bundle: Option<Arc<Bundle>> }
/// Curve i owns points offsets[i]..offsets[i + 1]. Everything beside positions is an attribute under Blender's name.
#[derive(Clone, Debug)]
pub struct Curves { pub offsets: Vec<u32>, pub positions: Vec<Vec3>, pub attributes: Attrs, pub materials: Vec<Option<Id<Material>>> }
impl Default for Curves { fn default() -> Self { Self { offsets: vec![0], positions: vec![], attributes: Default::default(), materials: vec![] } } }
#[derive(Clone, Debug)]
pub enum Ref { Object(Id<Object>), Collection(Id<Collection>), Geo(Arc<Geo>) }
#[derive(Clone, Debug, Default)]
pub struct Inst { pub refs: Vec<Ref>, pub of: Vec<u32>, pub mats: Vec<Mat4>, pub attributes: Attrs }

/// An attribute's values as a column. Pairs of numbers count as vectors.
pub fn col_of(d: &AttrData) -> Col { use AttrData as A; match d {
    A::Bool(v) => Col::B(v.clone()), A::Int(v) => Col::I(v.clone()), A::Float(v) => Col::F(v.clone()), A::Float2(v) => Col::V(v.iter().map(|x| x.extend(0.0)).collect()), A::Float3(v) => Col::V(v.clone()), A::Color(v) => Col::C(v.iter().map(|x| Vec4::from_array(*x)).collect()),
    A::ByteColor(v) => Col::C(v.iter().map(|c| Vec4::new(to_linear(c[0]), to_linear(c[1]), to_linear(c[2]), c[3] as f32 / 255.0)).collect()), A::Quat(v) => Col::Q(v.iter().map(|q| Quat::from_xyzw(q[1], q[2], q[3], q[0])).collect()), A::Str(v) => Col::S(v.iter().map(|s| s.as_str().into()).collect()) } }
fn to_linear(c: u8) -> f32 { let c = c as f32 / 255.0; if c < 0.04045 { c * (1.0 / 12.92) } else { ((c + 0.055) * (1.0 / 1.055)).powf(2.4) } }
fn to_srgb(c: f32) -> u8 { let c = if c < 0.0031308 { if c < 0.0 { 0.0 } else { c * 12.92 } } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }; (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8 }
/// The column stored as this data type ("" : the column's own). Matrices do not fit one attribute: see `put_attr`.
pub fn data_of(c: Col, kind: &str) -> AttrData { match (c, kind) {
    (Col::V(v), "FLOAT2") => AttrData::Float2(v.iter().map(|x| x.truncate()).collect()), (Col::C(v), "BYTE_COLOR") => AttrData::ByteColor(v.iter().map(|c| [to_srgb(c.x), to_srgb(c.y), to_srgb(c.z), (c.w.clamp(0.0, 1.0) * 255.0 + 0.5) as u8]).collect()),
    (Col::I(v), "INT8") => AttrData::Int(v.iter().map(|x| (*x).clamp(-128, 127)).collect()), (Col::F(v), _) => AttrData::Float(v), (Col::I(v), _) => AttrData::Int(v), (Col::B(v), _) => AttrData::Bool(v), (Col::V(v), _) => AttrData::Float3(v), (Col::C(v), _) => AttrData::Color(v.iter().map(|c| c.to_array()).collect()),
    (Col::Q(v), _) => AttrData::Quat(v.iter().map(|q| [q.w, q.x, q.y, q.z]).collect()), (Col::S(v), _) => AttrData::Str(v.iter().map(|s| s.to_string()).collect()), (Col::I3(v), _) => AttrData::Float2(v.iter().map(|x| Vec2::new(x.x as f32, x.y as f32)).collect()), (Col::M(_), _) => AttrData::Float(vec![]) } }

/// Names of the four colour attributes a matrix attribute is kept in, one a column: they travel through every operation like any other.
pub fn matrix_part(name: &str, i: usize) -> String { format!("{name}\0m{i}") }
pub fn is_matrix_part(name: &str) -> Option<&str> { let b = name.as_bytes(); let n = b.len(); (n > 3 && b[n - 3] == 0 && b[n - 2] == b'm').then(|| &name[..n - 3]) }
pub fn is_anonymous(name: &str) -> bool { name.starts_with('\0') }
pub fn put_attr(a: &mut Attrs, name: &str, domain: Domain, c: Col, kind: &str) {
    drop_attr(a, name);
    if let Col::M(m) = &c { for i in 0..4 { a.insert(matrix_part(name, i), Attribute { domain, data: AttrData::Color(m.iter().map(|m| m.col(i).to_array()).collect()) }); } } else { a.insert(name.into(), Attribute { domain, data: data_of(c, kind) }); }
}
pub fn drop_attr(a: &mut Attrs, name: &str) -> bool { let mut hit = a.shift_remove(name).is_some(); if a.contains_key(&matrix_part(name, 0)) { for i in 0..4 { a.shift_remove(&matrix_part(name, i)); } hit = true; } hit }
pub fn get_attr(a: &Attrs, name: &str) -> Option<(Domain, Col)> {
    if let Some(x) = a.get(name) { return Some((x.domain, col_of(&x.data))); }
    let part = |i: usize| match a.get(&matrix_part(name, i)) { Some(Attribute { data: AttrData::Color(v), domain }) => Some((*domain, v)), _ => None }; let (d, x) = part(0)?; let (y, z, w) = (part(1)?.1, part(2)?.1, part(3)?.1);
    Some((d, Col::M((0..x.len()).map(|i| Mat4::from_cols_array_2d(&[x[i], y[i], z[i], w[i]])).collect())))
}

impl Curves {
    pub fn len(&self) -> usize { self.offsets.len().saturating_sub(1) }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn span(&self, c: usize) -> std::ops::Range<usize> { self.offsets[c] as usize..self.offsets[c + 1] as usize }
    pub fn count(&self, d: Domain) -> usize { if d == Domain::Point { self.positions.len() } else { self.len() } }
    pub fn owner(&self) -> Vec<u32> { let mut o = Vec::with_capacity(self.positions.len()); for c in 0..self.len() { o.resize(self.offsets[c + 1] as usize, c as u32); } o }
    fn read<T: Clone>(&self, name: &str, d: Domain, z: T, f: impl Fn(&AttrData) -> Option<Vec<T>>) -> Vec<T> { self.attributes.get(name).filter(|a| a.domain == d).and_then(|a| f(&a.data)).unwrap_or_else(|| vec![z; self.count(d)]) }
    pub fn ints(&self, name: &str, d: Domain, z: i32) -> Vec<i32> { self.read(name, d, z, |a| if let AttrData::Int(v) = a { Some(v.clone()) } else { None }) }
    pub fn floats(&self, name: &str, d: Domain, z: f32) -> Vec<f32> { self.read(name, d, z, |a| if let AttrData::Float(v) = a { Some(v.clone()) } else { None }) }
    pub fn bools(&self, name: &str, d: Domain) -> Vec<bool> { self.read(name, d, false, |a| if let AttrData::Bool(v) = a { Some(v.clone()) } else { None }) }
    pub fn vecs(&self, name: &str, d: Domain) -> Vec<Vec3> { self.read(name, d, Vec3::ZERO, |a| if let AttrData::Float3(v) = a { Some(v.clone()) } else { None }) }
    pub fn types(&self) -> Vec<i32> { self.ints("curve_type", CURVE, 0) }
    pub fn cyclic(&self) -> Vec<bool> { self.bools("cyclic", CURVE) }
    pub fn resolution(&self) -> Vec<i32> { self.ints("resolution", CURVE, 12) }
    pub fn radius(&self) -> Vec<f32> { self.floats("radius", Domain::Point, 0.01) }
    pub fn set(&mut self, name: &str, d: Domain, c: Col) { put_attr(&mut self.attributes, name, d, c, ""); }
    /// Curves over given points, all of one type.
    pub fn new(offsets: Vec<u32>, positions: Vec<Vec3>, ty: i32, cyclic: bool) -> Curves { let n = offsets.len() - 1; let mut c = Curves { offsets, positions, ..Default::default() }; c.set("curve_type", CURVE, Col::I(vec![ty; n])); c.set("cyclic", CURVE, Col::B(vec![cyclic; n])); c }
    /// These points and curves; `offsets` of the result.
    pub fn take(&self, points: &[u32], curves: &[u32], offsets: Vec<u32>) -> Curves { Curves { offsets, positions: crate::value::gather(&self.positions, points), attributes: self.attributes.iter().map(|(k, a)| (k.clone(), Attribute { domain: a.domain, data: a.data.gather(if a.domain == Domain::Point { points } else { curves }) })).collect(), materials: self.materials.clone() } }
    pub fn take_curves(&self, curves: &[u32]) -> Curves { let mut p = vec![]; let mut o = vec![0]; for &c in curves { p.extend(self.offsets[c as usize]..self.offsets[c as usize + 1]); o.push(p.len() as u32); } self.take(&p, curves, o) }

    pub fn from_core(c: &Curve) -> Curves {
        let n = c.points_len(); let mut o = Curves { offsets: Vec::with_capacity(c.splines.len() + 1), positions: Vec::with_capacity(n), attributes: Default::default(), materials: c.materials.clone() }; o.offsets.push(0);
        for s in &c.splines { o.positions.extend(s.points.iter().map(|p| p.co)); o.offsets.push(o.positions.len() as u32); }
        let points = || c.splines.iter().flat_map(|s| s.points.iter()); if points().any(|p| p.flags != 0) { o.set(FLAGS, Domain::Point, Col::I(points().map(|p| p.flags as i32).collect())); }
        if c.splines.iter().any(|s| s.across.is_some()) { o.set(ACROSS, CURVE, Col::C(c.splines.iter().map(|s| s.across.as_ref().map_or(Vec4::ZERO, |a| Vec4::new(a.count as f32, a.order as f32, a.resolution as f32, (a.cyclic as u32 | (a.use_endpoint as u32) << 1 | (a.use_bezier as u32) << 2) as f32))).collect())); }
        let ty = |s: &Spline| match s.kind.as_str() { "BEZIER" => 2, "NURBS" => 3, k if k.contains("CATMULL") => 0, _ => 1 };
        if c.kind == "HAIR" {
            let ty = match c.props.get("curve_type") { Some(PropValue::Floats(k)) if k.len() == c.splines.len() => k.iter().map(|x| *x as i32).collect(), _ => c.splines.iter().map(ty).collect::<Vec<i32>>() }; o.set("curve_type", CURVE, Col::I(ty)); o.set("radius", Domain::Point, Col::F(points().map(|p| p.radius).collect()));
            if c.splines.iter().any(|s| s.cyclic) { o.set("cyclic", CURVE, Col::B(c.splines.iter().map(|s| s.cyclic).collect())); }
            for k in c.attribute_names() { if let Some((d, data)) = c.attribute(k) { let d = if d == CurveDomain::Curve { CURVE } else { Domain::Point }; if data.len() == o.count(d) { o.attributes.insert(k.to_string(), Attribute { domain: d, data }); } } }
            return o;
        }
        o.set("curve_type", CURVE, Col::I(c.splines.iter().map(ty).collect())); o.set("cyclic", CURVE, Col::B(c.splines.iter().map(|s| s.cyclic).collect())); o.set("resolution", CURVE, Col::I(c.splines.iter().map(|s| s.resolution as i32).collect()));
        o.set("radius", Domain::Point, Col::F(points().map(|p| p.radius).collect())); o.set("tilt", Domain::Point, Col::F(points().map(|p| p.tilt).collect()));
        let nm = match c.props.str("twist_mode") { "Z_UP" => 1, _ => 0 }; o.set("normal_mode", CURVE, Col::I(vec![nm; c.splines.len()]));
        if c.splines.iter().any(|s| s.kind == "BEZIER") { let h = |s: &str| match s { "FREE" => 0, "AUTO" => 1, "VECTOR" => 2, _ => 3 }; o.set("handle_left", Domain::Point, Col::V(points().map(|p| p.handle_left).collect())); o.set("handle_right", Domain::Point, Col::V(points().map(|p| p.handle_right).collect())); o.set("handle_type_left", Domain::Point, Col::I(points().map(|p| h(&p.handle_left_type)).collect())); o.set("handle_type_right", Domain::Point, Col::I(points().map(|p| h(&p.handle_right_type)).collect())); }
        if c.splines.iter().any(|s| s.kind == "NURBS") { o.set("nurbs_order", CURVE, Col::I(c.splines.iter().map(|s| s.order as i32).collect())); o.set("knots_mode", CURVE, Col::I(c.splines.iter().map(|s| s.use_endpoint as i32 + 2 * s.use_bezier as i32).collect())); o.set("nurbs_weight", Domain::Point, Col::F(points().map(|p| p.w).collect())); }
        if c.splines.iter().any(|s| s.material_index != 0) { o.set("material_index", CURVE, Col::I(c.splines.iter().map(|s| s.material_index as i32).collect())); } o
    }
    /// As the document keeps curves. Other attributes go along as those of hair do.
    pub fn to_core(&self, name: &str) -> Curve {
        let (ty, cyc, res, rad, tilt) = (self.types(), self.cyclic(), self.resolution(), self.radius(), self.floats("tilt", Domain::Point, 0.0)); let (hl, hr) = (self.vecs("handle_left", Domain::Point), self.vecs("handle_right", Domain::Point)); let (tl, tr) = (self.ints("handle_type_left", Domain::Point, 0), self.ints("handle_type_right", Domain::Point, 0)); let (ord, knots, w, mi) = (self.ints("nurbs_order", CURVE, 4), self.ints("knots_mode", CURVE, 0), self.floats("nurbs_weight", Domain::Point, 1.0), self.ints("material_index", CURVE, 0));
        let h = |t: i32| ["FREE", "AUTO", "VECTOR", "ALIGNED"][t.clamp(0, 3) as usize].to_string();
        let (flags, across) = (self.ints(FLAGS, Domain::Point, 0), match self.attributes.get(ACROSS).map(|a| &a.data) { Some(AttrData::Color(v)) => v.clone(), _ => vec![] });
        let splines = (0..self.len()).map(|c| Spline { across: across.get(c).filter(|a| a[0] >= 1.0 && self.span(c).len().is_multiple_of(a[0] as usize)).map(|a| Across { count: a[0] as u32, order: a[1] as u32, resolution: a[2] as u32, cyclic: a[3] as u32 & 1 != 0, use_endpoint: a[3] as u32 & 2 != 0, use_bezier: a[3] as u32 & 4 != 0 }), kind: ["CATMULL_ROM", "POLY", "BEZIER", "NURBS"][ty[c].clamp(0, 3) as usize].into(), cyclic: cyc[c], order: ord[c].max(2) as u32, use_endpoint: knots[c] & 1 != 0, use_bezier: knots[c] & 2 != 0, resolution: res[c].max(1) as u32, smooth: true, material_index: mi[c].max(0) as u32,
            points: self.span(c).map(|p| SplinePoint { co: self.positions[p], handle_left: hl[p], handle_right: hr[p], handle_left_type: h(tl[p]), handle_right_type: h(tr[p]), w: w[p], radius: rad[p], tilt: tilt[p], flags: flags[p] as u8 }).collect() }).collect();
        let mut o = Curve { name: name.into(), kind: "HAIR".into(), splines, materials: self.materials.clone(), props: PropBag::new("types/Curves"), ..Default::default() };
        o.props.set_raw("curve_type", PropValue::Floats(ty.iter().map(|x| *x as f64).collect())); for (k, a) in &self.attributes { if !k.contains('\0') && k != FLAGS && k != ACROSS { let _ = o.set_attribute(k, if a.domain == CURVE { CurveDomain::Curve } else { CurveDomain::Point }, &a.data); } } o
    }
}
impl Inst {
    pub fn len(&self) -> usize { self.of.len() }
    pub fn is_empty(&self) -> bool { self.of.is_empty() }
    pub fn take(&self, ix: &[u32]) -> Inst { Inst { refs: self.refs.clone(), of: ix.iter().map(|&i| self.of[i as usize]).collect(), mats: ix.iter().map(|&i| self.mats[i as usize]).collect(), attributes: self.attributes.iter().map(|(k, a)| (k.clone(), Attribute { domain: a.domain, data: a.data.gather(ix) })).collect() } }
    pub fn one(r: Ref) -> Inst { Inst { refs: vec![r], of: vec![0], mats: vec![Mat4::IDENTITY], attributes: Default::default() } }
}
impl Geo {
    pub fn of_mesh(m: Mesh) -> Geo { Geo { mesh: Some(Arc::new(m)), ..Default::default() } }
    pub fn of_curves(c: Curves) -> Geo { Geo { curves: Some(Arc::new(c)), ..Default::default() } }
    pub fn of_points(m: Mesh) -> Geo { Geo { points: Some(Arc::new(m)), ..Default::default() } }
    pub fn of_inst(i: Inst) -> Geo { Geo { inst: Some(Arc::new(i)), ..Default::default() } }
    pub fn from_core(g: &Geometry) -> Geo {
        Geo { mesh: g.mesh.clone(), curves: g.curves.as_ref().map(|c| Arc::new(Curves::from_core(c))), points: g.points.clone(), volumes: g.volumes.as_ref().map(|v| Arc::new(v.iter().map(|v| (v.name.clone(), Arc::new(crate::grid::Grid::from_core(v)))).collect())), inst: g.instances.as_ref().map(|i| Arc::new(Inst { of: i.items.iter().map(|x| x.0).collect(), mats: i.items.iter().map(|x| x.1).collect(), attributes: i.attributes.clone(), refs: i.references.iter().map(|r| match r { InstanceRef::Object(o) => Ref::Object(*o), InstanceRef::Collection(c) => Ref::Collection(*c), InstanceRef::Geometry(g) => Ref::Geo(Arc::new(Geo::from_core(g))) }).collect() })), ..Default::default() }
    }
    pub fn to_core(&self) -> Geometry {
        Geometry { mesh: self.mesh.clone(), curves: self.curves.as_ref().map(|c| Arc::new(c.to_core(&self.name))), points: self.points.clone(), volumes: self.volumes.as_ref().map(|v| Arc::new(v.iter().map(|(n, g)| g.to_core(n)).collect())), instances: self.inst.as_ref().map(|i| Arc::new(Instances { items: i.of.iter().copied().zip(i.mats.iter().copied()).collect(), attributes: i.attributes.clone(), references: i.refs.iter().map(|r| match r { Ref::Object(o) => InstanceRef::Object(*o), Ref::Collection(c) => InstanceRef::Collection(*c), Ref::Geo(g) => InstanceRef::Geometry(Box::new(g.to_core())) }).collect() })) }
    }
    pub fn is_empty(&self) -> bool { self.mesh.is_none() && self.curves.is_none() && self.points.is_none() && self.volumes.is_none() && self.inst.is_none() }
    /// Runs `f` on this geometry and on every geometry inside its instances.
    pub fn each_real(self: Arc<Self>, f: &mut dyn FnMut(&mut Geo) -> Result<()>) -> Result<Arc<Geo>> {
        // What is inside first: what `f` puts into instances is done already.
        let mut g = Arc::unwrap_or_clone(self); if let Some(i) = &g.inst && i.refs.iter().any(|r| matches!(r, Ref::Geo(_))) { let mut i = Arc::unwrap_or_clone(g.inst.take().unwrap_or_default()); for r in &mut i.refs { if let Ref::Geo(x) = r { *x = std::mem::take(x).each_real(f)?; } } g.inst = Some(Arc::new(i)); }
        f(&mut g)?; Ok(Arc::new(g))
    }
    /// Takes the attributes off that only nodes know.
    pub fn strip(self: Arc<Self>) -> Arc<Geo> {
        fn has(a: &Attrs) -> bool { a.keys().any(|k| is_anonymous(k)) } fn any(g: &Geo) -> bool { g.mesh.as_ref().is_some_and(|m| has(&m.attributes)) || g.points.as_ref().is_some_and(|m| has(&m.attributes)) || g.curves.as_ref().is_some_and(|c| has(&c.attributes)) || g.inst.as_ref().is_some_and(|i| has(&i.attributes) || i.refs.iter().any(|r| matches!(r, Ref::Geo(g) if any(g)))) }
        if !any(&self) { return self; }
        self.clone().each_real(&mut |g| { let keep = |k: &String, _: &mut Attribute| !is_anonymous(k); if let Some(m) = &mut g.mesh && has(&m.attributes) { Arc::make_mut(m).attributes.retain(keep); } if let Some(m) = &mut g.points && has(&m.attributes) { Arc::make_mut(m).attributes.retain(keep); } if let Some(c) = &mut g.curves && has(&c.attributes) { Arc::make_mut(c).attributes.retain(keep); } if let Some(i) = &mut g.inst && has(&i.attributes) { Arc::make_mut(i).attributes.retain(keep); } Ok(()) }).unwrap_or(self)
    }
}

/// A mesh with what is worked out about it on demand.
pub struct MeshV<'a> { pub m: &'a Mesh, cf: OnceLock<Vec<u32>>, vc: OnceLock<Csr>, ve: OnceLock<Csr>, ec: OnceLock<Csr>, fnor: OnceLock<Vec<Vec3>>, vnor: OnceLock<Vec<Vec3>>, cnor: OnceLock<Vec<Vec3>> }
impl<'a> MeshV<'a> {
    pub fn new(m: &'a Mesh) -> Self { Self { m, cf: OnceLock::new(), vc: OnceLock::new(), ve: OnceLock::new(), ec: OnceLock::new(), fnor: OnceLock::new(), vnor: OnceLock::new(), cnor: OnceLock::new() } }
    pub fn corner_face(&self) -> &[u32] { self.cf.get_or_init(|| self.m.corner_faces()) }
    pub fn vert_corners(&self) -> &Csr { self.vc.get_or_init(|| xen_mesh::edit::vert_corners(self.m)) }
    pub fn vert_edges(&self) -> &Csr { self.ve.get_or_init(|| xen_mesh::edit::vert_edges(self.m)) }
    pub fn edge_corners(&self) -> &Csr { self.ec.get_or_init(|| xen_mesh::edit::edge_corners(self.m)) }
    pub fn face_normals(&self) -> &[Vec3] { self.fnor.get_or_init(|| self.m.face_normals()) }
    pub fn vert_normals(&self) -> &[Vec3] { self.vnor.get_or_init(|| self.m.vertex_normals()) }
    pub fn corner_normals(&self) -> &[Vec3] { self.cnor.get_or_init(|| self.m.corner_normals()) }
    pub fn prev(&self, c: usize) -> usize { let f = self.corner_face()[c] as usize; let r = self.m.face(f); if c == r.start { r.end - 1 } else { c - 1 } }
    pub fn len(&self, d: Dom) -> usize { d.mesh().map_or(0, |d| self.m.domain_len(d)) }

    /// Values of one domain as another sees them.
    pub fn adapt(&self, c: &Col, from: Dom, to: Dom) -> Col {
        use Dom::*; if from == to { return c.clone(); } if c.len() == 1 && self.len(from) != 1 { return c.clone(); } let n = self.len(to); let m = self.m;
        if self.len(from) == 0 { return Col::zeros(c.ty(), n); }
        let cf = || self.corner_face(); let ve = self.ve_if(from == Edge && to == Point); let vc = if to == Point && from != Edge { Some(self.vert_corners()) } else { None }; let ec = if to == Edge && from != Point { Some(self.edge_corners()) } else { None };
        type R<'x> = &'x mut dyn FnMut(u32); let row = |r: std::ops::Range<usize>, g: &dyn Fn(usize) -> u32, f: R| for k in r { f(g(k)); };
        match (from, to) {
            (Point, Corner) => c.take(&m.corner_vert), (Face, Corner) => c.take(cf()),
            (Point, Edge) => mix(c, n, true, |i, f| { f(m.edges[i][0]); f(m.edges[i][1]); }), (Point, Face) => mix(c, n, true, |i, f| row(m.face(i), &|k| m.corner_vert[k], f)),
            (Edge, Point) => mix(c, n, false, |i, f| if let Some(x) = ve { row(x.start[i] as usize..x.start[i + 1] as usize, &|k| x.items[k], f) }), (Edge, Face) => mix(c, n, true, |i, f| row(m.face(i), &|k| m.corner_edge[k], f)), (Edge, Corner) => mix(c, n, true, |i, f| { f(m.corner_edge[self.prev(i)]); f(m.corner_edge[i]); }),
            (Face, Point) => mix(c, n, false, |i, f| if let Some(x) = vc { let q = cf(); row(x.start[i] as usize..x.start[i + 1] as usize, &|k| q[x.items[k] as usize], f) }), (Face, Edge) => mix(c, n, false, |i, f| if let Some(x) = ec { let q = cf(); row(x.start[i] as usize..x.start[i + 1] as usize, &|k| q[x.items[k] as usize], f) }),
            (Corner, Point) => mix(c, n, true, |i, f| if let Some(x) = vc { row(x.start[i] as usize..x.start[i + 1] as usize, &|k| x.items[k], f) }), (Corner, Face) => mix(c, n, true, |i, f| row(m.face(i), &|k| k as u32, f)),
            (Corner, Edge) => mix(c, n, true, |i, f| if let Some(x) = ec { for k in x.start[i] as usize..x.start[i + 1] as usize { let a = x.items[k]; let r = m.face(cf()[a as usize] as usize); f(a); f(if a as usize + 1 == r.end { r.start as u32 } else { a + 1 }); } }),
            _ => Col::zeros(c.ty(), n),
        }
    }
    fn ve_if(&self, on: bool) -> Option<&Csr> { if on { Some(self.vert_edges()) } else { None } }
}
/// Averages over what each element meets. Truth values: all of them, or any. Whole numbers are rounded; an element that meets nothing gets zero.
pub fn mix(c: &Col, n: usize, all: bool, row: impl Fn(usize, &mut dyn FnMut(u32)) + Sync) -> Col {
    fn avg<T: Send + Sync, S: Send, U: Send>(n: usize, v: &[T], zero: impl Fn() -> S + Sync, add: impl Fn(&mut S, &T) + Sync, end: impl Fn(S, f32) -> U + Sync, row: &(impl Fn(usize, &mut dyn FnMut(u32)) + Sync)) -> Vec<U> { (0..n).into_par_iter().with_min_len(2048).map(|i| { let mut s = zero(); let mut k = 0u32; row(i, &mut |j| { add(&mut s, &v[j as usize]); k += 1; }); end(s, k as f32) }).collect() }
    let inv = |k: f32| if k > 0.0 { 1.0 / k } else { 0.0 };
    match c {
        Col::F(v) => Col::F(avg(n, v, || 0.0f32, |s, x| *s += x, |s, k| s * inv(k), &row)), Col::V(v) => Col::V(avg(n, v, || Vec3::ZERO, |s, x| *s += *x, |s, k| s * inv(k), &row)), Col::C(v) => Col::C(avg(n, v, || Vec4::ZERO, |s, x| *s += *x, |s, k| s * inv(k), &row)),
        Col::I(v) => Col::I(avg(n, v, || 0f64, |s, x| *s += *x as f64, |s, k| (s as f32 * inv(k)).round() as i32, &row)), Col::I3(v) => Col::I3(avg(n, v, || Vec3::ZERO, |s, x| *s += x.as_vec3(), |s, k| (s * inv(k)).round().as_ivec3(), &row)),
        Col::B(v) => Col::B((0..n).into_par_iter().with_min_len(2048).map(|i| { let (mut a, mut o, mut k) = (true, false, 0); row(i, &mut |j| { a &= v[j as usize]; o |= v[j as usize]; k += 1; }); if all { a && k > 0 } else { o } }).collect()),
        Col::Q(v) => Col::Q(avg(n, v, || Vec3::ZERO, |s, x| *s += log(*x), |s, k| unlog(s * inv(k)), &row)),
        Col::M(v) => Col::M(avg(n, v, || [Vec3::ZERO; 3], |s, x| { let (a, q, t) = crate::value::srt(x); s[0] += a; s[1] += log(if q.w < 0.0 { -q } else { q }); s[2] += t; }, |s, k| if k > 0.0 { Mat4::from_scale_rotation_translation(s[0] * inv(k), unlog(s[1] * inv(k)), s[2] * inv(k)) } else { Mat4::IDENTITY }, &row)), Col::S(_) => Col::zeros(Ty::S, n),
    }
}
impl Curves {
    pub fn adapt(&self, c: &Col, from: Dom, to: Dom) -> Col {
        if from == to || c.len() == 1 && self.count(from.curve().unwrap_or(CURVE)) != 1 { return c.clone(); }
        match (from, to) { (Dom::Curve, Dom::Point) => c.take(&self.owner()), (Dom::Point, Dom::Curve) => mix(c, self.len(), true, |i, f| for k in self.span(i) { f(k as u32); }), _ => Col::zeros(c.ty(), to.curve().map_or(0, |d| self.count(d))) }
    }
}
/// A point's or instance's own number for random values.
pub fn ids(a: &Attrs, d: Domain) -> Option<&[i32]> { match a.get("id") { Some(Attribute { domain, data: AttrData::Int(v) }) if *domain == d => Some(v), _ => None } }
pub fn ivec(v: IVec3) -> Vec3 { v.as_vec3() }
