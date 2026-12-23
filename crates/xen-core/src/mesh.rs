use crate::{doc::Material, pool::Id, Result, XenError};
use glam::{DVec3, Mat3, Mat4, Vec2, Vec3};
use indexmap::IndexMap;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Domain { Point, Edge, Face, Corner }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AttrData { Bool(Vec<bool>), Int(Vec<i32>), Float(Vec<f32>), Float2(Vec<Vec2>), Float3(Vec<Vec3>), Color(Vec<[f32; 4]>), ByteColor(Vec<[u8; 4]>), Quat(Vec<[f32; 4]>), Str(Vec<String>) }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attribute { pub domain: Domain, pub data: AttrData }
impl Default for Attribute { fn default() -> Self { Self { domain: Domain::Point, data: AttrData::Float(vec![]) } } }

macro_rules! each { ($s:expr, $v:ident => $e:expr) => { match $s { AttrData::Bool($v) => $e, AttrData::Int($v) => $e, AttrData::Float($v) => $e, AttrData::Float2($v) => $e, AttrData::Float3($v) => $e, AttrData::Color($v) => $e, AttrData::ByteColor($v) => $e, AttrData::Quat($v) => $e, AttrData::Str($v) => $e } } }
macro_rules! rebuild { ($s:expr, $v:ident => $e:expr) => { match $s { AttrData::Bool($v) => AttrData::Bool($e), AttrData::Int($v) => AttrData::Int($e), AttrData::Float($v) => AttrData::Float($e), AttrData::Float2($v) => AttrData::Float2($e), AttrData::Float3($v) => AttrData::Float3($e), AttrData::Color($v) => AttrData::Color($e), AttrData::ByteColor($v) => AttrData::ByteColor($e), AttrData::Quat($v) => AttrData::Quat($e), AttrData::Str($v) => AttrData::Str($e) } } }

impl AttrData {
    pub fn len(&self) -> usize { each!(self, v => v.len()) }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn resize(&mut self, n: usize) { each!(self, v => v.resize(n, Default::default())) }
    /// Element i of the result is element `from[i]`; u32::MAX gives the default value.
    pub fn gather(&self, from: &[u32]) -> AttrData { rebuild!(self, v => from.iter().map(|&i| v.get(i as usize).cloned().unwrap_or_default()).collect()) }
    /// Element i of the result is the weighted mean of its sources. Bool: any source at half the weight or more; Int and Str: the heaviest source.
    pub fn mix(&self, from: &[SmallVec<[(u32, f32); 4]>]) -> AttrData {
        fn blend<const N: usize>(s: &[(u32, f32)], f: impl Fn(usize) -> [f32; N]) -> [f32; N] {
            let w: f32 = s.iter().map(|x| x.1).sum(); let mut o = [0.0; N];
            for &(i, k) in s { for (a, b) in o.iter_mut().zip(f(i as usize)) { *a += b * k; } }
            if w != 0.0 { o.iter_mut().for_each(|x| *x /= w); } o
        }
        fn top(s: &[(u32, f32)]) -> Option<usize> { s.iter().copied().reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|x| x.0 as usize) }
        match self {
            Self::Bool(v) => Self::Bool(from.iter().map(|s| { let w: f32 = s.iter().map(|x| x.1).sum(); w > 0.0 && s.iter().filter(|x| v[x.0 as usize]).map(|x| x.1).sum::<f32>() >= w * 0.5 }).collect()),
            Self::Int(v) => Self::Int(from.iter().map(|s| top(s).map(|i| v[i]).unwrap_or_default()).collect()),
            Self::Str(v) => Self::Str(from.iter().map(|s| top(s).map(|i| v[i].clone()).unwrap_or_default()).collect()),
            Self::Float(v) => Self::Float(from.iter().map(|s| blend(s, |i| [v[i]])[0]).collect()),
            Self::Float2(v) => Self::Float2(from.iter().map(|s| blend(s, |i| v[i].to_array()).into()).collect()),
            Self::Float3(v) => Self::Float3(from.iter().map(|s| blend(s, |i| v[i].to_array()).into()).collect()),
            Self::Color(v) => Self::Color(from.iter().map(|s| blend(s, |i| v[i])).collect()),
            Self::Quat(v) => Self::Quat(from.iter().map(|s| blend(s, |i| v[i])).collect()),
            Self::ByteColor(v) => Self::ByteColor(from.iter().map(|s| blend(s, |i| v[i].map(|x| x as f32)).map(|x| x.round() as u8)).collect()),
        }
    }
    /// Appends `o`; false if the types differ.
    pub fn append(&mut self, o: &AttrData) -> bool {
        match (self, o) {
            (Self::Bool(a), Self::Bool(b)) => a.extend_from_slice(b), (Self::Int(a), Self::Int(b)) => a.extend_from_slice(b), (Self::Float(a), Self::Float(b)) => a.extend_from_slice(b),
            (Self::Float2(a), Self::Float2(b)) => a.extend_from_slice(b), (Self::Float3(a), Self::Float3(b)) => a.extend_from_slice(b), (Self::Color(a), Self::Color(b)) => a.extend_from_slice(b),
            (Self::ByteColor(a), Self::ByteColor(b)) => a.extend_from_slice(b), (Self::Quat(a), Self::Quat(b)) => a.extend_from_slice(b), (Self::Str(a), Self::Str(b)) => a.extend_from_slice(b),
            _ => return false,
        }
        true
    }
    pub fn empty_like(&self) -> AttrData { rebuild!(self, _v => vec![]) }
}

/// Weights of one vertex: (group index, weight), no duplicates.
pub type VertWeights = SmallVec<[(u16, f32); 4]>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShapeKey { pub name: String, pub value: f32, pub slider_min: f32, pub slider_max: f32, pub mute: bool, pub relative_to: usize, pub vertex_group: String, pub positions: Vec<Vec3> }
impl Default for ShapeKey { fn default() -> Self { Self { name: String::new(), value: 0.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions: vec![] } } }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShapeKeys { pub relative: bool, pub eval_time: f32, pub keys: Vec<ShapeKey>, pub anim: crate::doc::AnimData }

/// Polygon mesh, laid out as Blender's: face i owns corners face_offsets[i]..face_offsets[i + 1].
///
/// Well-known attributes: "material_index" Face Int, "sharp_face" Face Bool (absent: all smooth-capable), "sharp_edge" Edge Bool,
/// "uv_seam" Edge Bool, "crease_edge" Edge Float, "crease_vert" Point Float, "bevel_weight_edge" Edge Float, "bevel_weight_vert" Point Float,
/// "custom_normal" Corner Float3 (object space, unit; zero length: automatic). UV maps are Corner Float2, listed in `uv_maps`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mesh {
    pub name: String,
    pub positions: Vec<Vec3>,
    pub edges: Vec<[u32; 2]>,
    /// Length faces + 1, starting with 0; empty for a mesh without faces.
    pub face_offsets: Vec<u32>,
    pub corner_vert: Vec<u32>,
    /// The edge from this corner's vertex to the next corner's.
    pub corner_edge: Vec<u32>,
    pub attributes: IndexMap<String, Attribute>,
    pub uv_maps: Vec<String>,
    pub active_uv: usize,
    pub active_render_uv: usize,
    pub active_color: Option<String>,
    pub materials: Vec<Option<Id<Material>>>,
    pub vertex_groups: Vec<String>,
    /// Empty, or one entry a vertex.
    pub weights: Vec<VertWeights>,
    pub shape_keys: Option<ShapeKeys>,
    pub custom: std::collections::BTreeMap<String, crate::value::PropValue>,
}

/// Fan-free triangulation: `corners` index Mesh corners, `face` is the source polygon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopTri { pub corners: [u32; 3], pub face: u32 }

impl Mesh {
    pub fn verts_len(&self) -> usize { self.positions.len() }
    pub fn edges_len(&self) -> usize { self.edges.len() }
    pub fn faces_len(&self) -> usize { self.face_offsets.len().saturating_sub(1) }
    pub fn corners_len(&self) -> usize { self.corner_vert.len() }
    pub fn domain_len(&self, d: Domain) -> usize { match d { Domain::Point => self.verts_len(), Domain::Edge => self.edges_len(), Domain::Face => self.faces_len(), Domain::Corner => self.corners_len() } }
    pub fn face(&self, f: usize) -> std::ops::Range<usize> { self.face_offsets[f] as usize..self.face_offsets[f + 1] as usize }
    pub fn face_verts(&self, f: usize) -> &[u32] { &self.corner_vert[self.face(f)] }
    pub fn iter_faces(&self) -> impl Iterator<Item = &[u32]> + '_ { (0..self.faces_len()).map(|f| self.face_verts(f)) }

    /// From polygons (and optional loose edges); builds the edges. Errors on out-of-range or repeated vertices and faces under 3 corners.
    pub fn from_polygons(name: &str, positions: Vec<Vec3>, loose: &[[u32; 2]], faces: impl IntoIterator<Item = impl AsRef<[u32]>>) -> Result<Self> {
        let mut m = Mesh { name: name.into(), positions, face_offsets: vec![0], ..Default::default() };
        for (i, f) in faces.into_iter().enumerate() {
            let f = f.as_ref();
            if f.len() < 3 { return Err(XenError::invalid(format!("face {i} has {} vertices; at least 3 are needed", f.len()))); }
            for &v in f {
                if v as usize >= m.positions.len() { return Err(XenError::invalid(format!("face {i} uses vertex {v}, but there are {}", m.positions.len()))); }
            }
            if let Some(k) = repeated(f) { return Err(XenError::invalid(format!("face {i} uses vertex {} twice", f[k]))); }
            m.corner_vert.extend_from_slice(f);
            m.face_offsets.push(m.corner_vert.len() as u32);
        }
        if let Some(e) = loose.iter().find(|e| e[0] == e[1] || e.iter().any(|&v| v as usize >= m.positions.len())) { return Err(XenError::invalid(format!("edge {e:?} is not valid for {} vertices", m.positions.len()))); }
        m.edges = loose.to_vec();
        m.rebuild_edges();
        Ok(m)
    }

    /// Recomputes `edges` and `corner_edge` from the corners. Existing edges keep their order and attributes; new ones follow in corner order.
    pub fn rebuild_edges(&mut self) {
        let (edges, old, corner) = crate::topology::link(self.verts_len(), false, &self.edges, &self.face_offsets, &self.corner_vert, |c| self.corner_edge.get(c).copied().unwrap_or(u32::MAX));
        for a in self.attributes.values_mut().filter(|a| a.domain == Domain::Edge) { a.data = a.data.gather(&old); }
        self.edges = edges; self.corner_edge = corner;
    }

    pub fn attr(&self, name: &str) -> Option<&Attribute> { self.attributes.get(name) }
    pub fn bools(&self, name: &str, d: Domain) -> Option<&[bool]> { match self.attributes.get(name) { Some(Attribute { domain, data: AttrData::Bool(v) }) if *domain == d => Some(v), _ => None } }
    pub fn ints(&self, name: &str, d: Domain) -> Option<&[i32]> { match self.attributes.get(name) { Some(Attribute { domain, data: AttrData::Int(v) }) if *domain == d => Some(v), _ => None } }
    pub fn floats(&self, name: &str, d: Domain) -> Option<&[f32]> { match self.attributes.get(name) { Some(Attribute { domain, data: AttrData::Float(v) }) if *domain == d => Some(v), _ => None } }
    pub fn vec3s(&self, name: &str, d: Domain) -> Option<&[Vec3]> { match self.attributes.get(name) { Some(Attribute { domain, data: AttrData::Float3(v) }) if *domain == d => Some(v), _ => None } }
    pub fn set_attr(&mut self, name: &str, domain: Domain, data: AttrData) -> Result<()> {
        if data.len() != self.domain_len(domain) { return Err(XenError::invalid(format!("attribute '{name}' has {} values; the {domain:?} domain has {}", data.len(), self.domain_len(domain)))); }
        self.attributes.insert(name.into(), Attribute { domain, data });
        Ok(())
    }
    pub fn uv(&self, name: &str) -> Option<&[Vec2]> { match self.attributes.get(name) { Some(Attribute { domain: Domain::Corner, data: AttrData::Float2(v) }) => Some(v), _ => None } }
    pub fn active_uv_map(&self) -> Option<&[Vec2]> { self.uv(self.uv_maps.get(self.active_uv)?) }
    /// Adds or replaces a UV map; an empty `uvs` makes zeros.
    pub fn set_uv(&mut self, name: &str, mut uvs: Vec<Vec2>) -> Result<()> {
        if uvs.is_empty() { uvs = vec![Vec2::ZERO; self.corners_len()]; }
        self.set_attr(name, Domain::Corner, AttrData::Float2(uvs))?;
        if !self.uv_maps.iter().any(|n| n == name) { self.uv_maps.push(name.into()); }
        Ok(())
    }
    pub fn material_index(&self, f: usize) -> usize { self.ints("material_index", Domain::Face).map(|v| v[f].max(0) as usize).unwrap_or(0) }

    pub fn face_normal(&self, f: usize) -> Vec3 { newell(self.face_verts(f).iter().map(|&v| self.positions[v as usize])).normalize_or_zero().as_vec3() }
    pub fn face_normals(&self) -> Vec<Vec3> { (0..self.faces_len()).into_par_iter().with_min_len(1024).map(|f| self.face_normal(f)).collect() }
    pub fn face_area(&self, f: usize) -> f64 { newell(self.face_verts(f).iter().map(|&v| self.positions[v as usize])).length() * 0.5 }
    pub fn face_center(&self, f: usize) -> Vec3 { let v = self.face_verts(f); v.iter().map(|&i| self.positions[i as usize]).sum::<Vec3>() / v.len() as f32 }
    /// Angle-weighted, as Blender's, except where the faces cancel out: there, and for loose vertices, the direction from the origin, or +Z.
    pub fn vertex_normals(&self) -> Vec<Vec3> { crate::shading::vertex_normals(self) }
    pub fn corner_angle(&self, r: &std::ops::Range<usize>, c: usize) -> f32 {
        let p = |c: usize| self.positions[self.corner_vert[c] as usize];
        let (a, b) = (if c == r.start { r.end - 1 } else { c - 1 }, if c + 1 == r.end { r.start } else { c + 1 });
        let (u, v) = ((p(a) - p(c)).normalize_or_zero(), (p(b) - p(c)).normalize_or_zero());
        u.cross(v).length().atan2(u.dot(v))
    }
    /// Faces using each edge: (first corner, second corner), and the count. u32::MAX: none.
    pub fn edge_corners(&self) -> Vec<([u32; 2], u32)> {
        let mut o = vec![([u32::MAX; 2], 0u32); self.edges_len()];
        for (c, &e) in self.corner_edge.iter().enumerate() { let x = &mut o[e as usize]; if x.1 < 2 { x.0[x.1 as usize] = c as u32; } x.1 += 1; }
        o
    }
    pub fn corner_faces(&self) -> Vec<u32> { let mut o = Vec::with_capacity(self.corners_len()); for f in 0..self.faces_len() { o.resize(self.face_offsets[f + 1] as usize, f as u32); } o }

    /// Shading normals a corner, as Blender's: smooth fans split at sharp edges, sharp faces, borders, non-manifold and badly wound edges (without any
    /// sharp edge or face, plain vertex normals); then "custom_normal" where set. Where a fan cancels out, the face's own normal instead of Blender's zero.
    pub fn corner_normals(&self) -> Vec<Vec3> {
        let mut n = crate::shading::automatic(self); if let Some(c) = self.vec3s("custom_normal", Domain::Corner) { n.par_iter_mut().zip(c).with_min_len(4096).for_each(|(n, c)| if let Some(c) = c.try_normalize() { *n = c; }); } n
    }

    /// Triangles of every face as Blender draws them: quads split from corner 0 to 2 unless that folds them, larger polygons by ear clipping in
    /// about n log n.
    pub fn loop_tris(&self) -> Vec<LoopTri> { crate::tessellate::loop_tris(self) }

    /// Transforms positions, shape keys and custom normals. A mirroring matrix does not flip the faces, which then face the other way, and the custom
    /// normals stay on the side of their faces; call `flip_faces`, which turns both back.
    pub fn transform(&mut self, m: &Mat4) {
        self.positions.par_iter_mut().with_min_len(4096).for_each(|p| *p = m.transform_point3(*p));
        if let Some(k) = &mut self.shape_keys { for k in &mut k.keys { for p in &mut k.positions { *p = m.transform_point3(*p); } } }
        let l = Mat3::from_mat4(*m);
        if l.determinant() != 0.0 { let n = l.inverse().transpose() * l.determinant().signum(); if let Some(Attribute { data: AttrData::Float3(v), .. }) = self.attributes.get_mut("custom_normal") { for x in v { *x = (n * *x).normalize_or_zero(); } } }
    }

    /// Reverses the winding of the chosen faces (all when None), keeping corner data with its vertex.
    pub fn flip_faces(&mut self, which: Option<&[bool]>) {
        let on: Vec<std::ops::Range<usize>> = (0..self.faces_len()).filter(|&f| which.is_none_or(|w| w[f])).map(|f| self.face(f)).collect(); let linked = self.corner_edge.len() == self.corner_vert.len();
        for r in &on { self.corner_vert[r.start + 1..r.end].reverse(); if linked { self.corner_edge[r.clone()].reverse(); } }
        self.attributes.values_mut().filter(|a| a.domain == Domain::Corner).for_each(|a| each!(&mut a.data, v => for r in &on { v[r.start + 1..r.end].reverse(); }));
        if let Some(Attribute { data: AttrData::Float3(v), .. }) = self.attributes.get_mut("custom_normal") { for r in &on { for x in &mut v[r.clone()] { *x = -*x; } } }
        if !linked { self.rebuild_edges(); }
    }

    /// Signed; meaningful for closed meshes (positive: faces point out). Warped quads count as split from corner 0 to 2.
    pub fn volume(&self) -> f64 { crate::tessellate::volume(self) }
    pub fn area(&self) -> f64 { (0..self.faces_len()).map(|f| self.face_area(f)).sum() }
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> { let f = *self.positions.first()?; Some(self.positions.iter().fold((f, f), |(a, b), p| (a.min(*p), b.max(*p)))) }

    /// Joins `o` into self: attributes, UV maps and vertex groups merge by name, material slots by id.
    pub fn append(&mut self, o: &Mesh) {
        if self.face_offsets.is_empty() { self.face_offsets.push(0); }
        let (nv, ne, nf, nc) = (self.verts_len(), self.edges_len(), self.faces_len(), self.corners_len());
        let slots: Vec<i32> = o.materials.iter().map(|m| self.materials.iter().position(|x| x == m).unwrap_or_else(|| { self.materials.push(*m); self.materials.len() - 1 }) as i32).collect();
        let had_materials = self.ints("material_index", Domain::Face).is_some() || o.ints("material_index", Domain::Face).is_some() || slots.first().is_some_and(|&s| s != 0);
        let old_index = |m: &Mesh, n: usize| -> Vec<i32> { m.ints("material_index", Domain::Face).map(|v| v.to_vec()).unwrap_or_else(|| vec![0; n]) };
        let merged: Vec<i32> = old_index(self, nf).into_iter().chain(old_index(o, o.faces_len()).into_iter().map(|i| slots.get(i.max(0) as usize).copied().unwrap_or(i))).collect();
        self.positions.extend_from_slice(&o.positions);
        self.edges.extend(o.edges.iter().map(|e| e.map(|v| v + nv as u32)));
        self.corner_vert.extend(o.corner_vert.iter().map(|v| v + nv as u32));
        self.corner_edge.extend(o.corner_edge.iter().map(|e| e + ne as u32));
        self.face_offsets.extend(o.face_offsets.iter().skip(1).map(|c| c + nc as u32));
        let olds = |d| match d { Domain::Point => nv, Domain::Edge => ne, Domain::Face => nf, Domain::Corner => nc };
        for (n, a) in &o.attributes {
            let mine = self.attributes.entry(n.clone()).or_insert_with(|| { let mut data = a.data.empty_like(); data.resize(olds(a.domain)); Attribute { domain: a.domain, data } });
            if mine.domain == a.domain { mine.data.append(&a.data); }
        }
        let lens = [Domain::Point, Domain::Edge, Domain::Face, Domain::Corner].map(|d| (d, self.domain_len(d)));
        for a in self.attributes.values_mut() { let n = lens.iter().find(|x| x.0 == a.domain).map(|x| x.1).unwrap_or(0); a.data.resize(n); }
        if had_materials { self.attributes.insert("material_index".into(), Attribute { domain: Domain::Face, data: AttrData::Int(merged) }); }
        for u in &o.uv_maps { if !self.uv_maps.contains(u) { self.uv_maps.push(u.clone()); } }
        if !o.weights.is_empty() || !self.weights.is_empty() {
            self.weights.resize(nv, Default::default());
            let g: Vec<u16> = o.vertex_groups.iter().map(|n| self.vertex_groups.iter().position(|x| x == n).unwrap_or_else(|| { self.vertex_groups.push(n.clone()); self.vertex_groups.len() - 1 }) as u16).collect();
            self.weights.extend(o.weights.iter().map(|w| w.iter().map(|&(i, x)| (g.get(i as usize).copied().unwrap_or(i), x)).collect::<VertWeights>()));
            self.weights.resize(self.positions.len(), Default::default());
        }
        if let Some(k) = &mut self.shape_keys {
            for (i, key) in k.keys.iter_mut().enumerate() { let other = o.shape_keys.as_ref().and_then(|s| s.keys.iter().find(|x| x.name == key.name).or(if i == 0 { s.keys.first() } else { None })); key.positions.extend_from_slice(other.map(|x| &x.positions[..]).unwrap_or(&o.positions)); }
        }
    }

    /// Whether it can be written to a file that others can read: finite vertices and no index beyond what there is. Quick enough for every save.
    pub fn sound(&self) -> std::result::Result<(), String> {
        let (nv, ne, nc) = (self.verts_len() as u32, self.edges_len() as u32, self.corners_len());
        if let Some(i) = self.positions.par_iter().with_min_len(4096).position_first(|p| !p.is_finite()) { return Err(format!("vertex {i} is not finite ({}, {}, {})", self.positions[i].x, self.positions[i].y, self.positions[i].z)); }
        if let Some(i) = self.edges.par_iter().with_min_len(4096).position_first(|e| e.iter().any(|&v| v >= nv)) { return Err(format!("edge {i} names vertex {}, but there are {nv}", self.edges[i][0].max(self.edges[i][1]))); }
        if self.corner_edge.len() != nc || self.faces_len() > 0 && (self.face_offsets[0] != 0 || self.face_offsets.windows(2).any(|w| w[1] < w[0]) || self.face_offsets.last().map(|x| *x as usize) != Some(nc)) { return Err("its faces and their corners do not fit together".into()); }
        if let Some(c) = (0..nc).into_par_iter().with_min_len(4096).position_first(|c| self.corner_vert[c] >= nv || self.corner_edge[c] >= ne) { return Err(format!("face {} names vertex {} and edge {}, but there are {nv} and {ne}", self.face_offsets.partition_point(|o| *o as usize <= c).saturating_sub(1), self.corner_vert[c], self.corner_edge[c])); }
        for k in self.shape_keys.iter().flat_map(|k| &k.keys) { if let Some(i) = k.positions.iter().position(|p| !p.is_finite()) { return Err(format!("vertex {i} of shape key '{}' is not finite", k.name)); } }
        Ok(())
    }
    /// Checks every index, length and finite value. Run it in tests after each operation.
    pub fn validate(&self) -> Result<()> {
        let bad = |m: String| Err(XenError::invalid(format!("mesh '{}': {m}", self.name)));
        let (nv, ne, nc) = (self.verts_len(), self.edges_len(), self.corners_len());
        if let Some(i) = self.positions.par_iter().with_min_len(4096).position_first(|p| !p.is_finite()) { return bad(format!("vertex {i} is not finite")); }
        if self.corner_edge.len() != nc { return bad(format!("{} corner edges for {nc} corners", self.corner_edge.len())); }
        if self.faces_len() > 0 && (self.face_offsets[0] != 0 || *self.face_offsets.last().unwrap_or(&0) as usize != nc) { return bad("face offsets do not span the corners".into()); }
        if self.faces_len() == 0 && nc != 0 { return bad("corners without faces".into()); }
        if let Some(i) = self.edges.par_iter().with_min_len(4096).position_first(|e| e[0] == e[1] || e.iter().any(|&v| v as usize >= nv)) { return bad(format!("edge {i} is {:?}", self.edges[i])); }
        let mut key: Vec<(u64, u32)> = self.edges.par_iter().with_min_len(4096).enumerate().map(|(i, e)| ((e[0].min(e[1]) as u64) << 32 | e[0].max(e[1]) as u64, i as u32)).collect(); key.par_sort_unstable();
        if let Some(i) = key.par_windows(2).with_min_len(4096).filter(|w| w[0].0 == w[1].0).map(|w| w[1].1 as usize).min() { return bad(format!("edge {i} {:?} is a duplicate", self.edges[i])); }
        if let Some(f) = self.face_offsets.par_windows(2).with_min_len(4096).position_first(|w| (w[1] as u64) < w[0] as u64 + 3) { return bad(format!("face {f} has under 3 corners")); }
        let wrong = (0..self.faces_len()).into_par_iter().with_min_len(1024).find_map_first(|f| {
            let v = self.face_verts(f); let s = self.face(f).start; if let Some(k) = v.iter().position(|a| *a as usize >= nv).or_else(|| repeated(v)) { return Some(format!("face {f} has a bad or repeated vertex {}", v[k])); }
            (0..v.len()).find_map(|k| { let (a, b) = (v[k], v[if k + 1 == v.len() { 0 } else { k + 1 }]); let e = self.corner_edge[s + k] as usize; (e >= ne || !(self.edges[e] == [a, b] || self.edges[e] == [b, a])).then(|| format!("face {f} corner {k} names edge {e}, which is not {a}-{b}")) })
        });
        if let Some(w) = wrong { return bad(w); }
        for (n, a) in &self.attributes { if a.data.len() != self.domain_len(a.domain) { return bad(format!("attribute '{n}' has {} values for {}", a.data.len(), self.domain_len(a.domain))); } }
        if let Some(u) = self.uv_maps.iter().find(|u| self.uv(u).is_none()) { return bad(format!("UV map '{u}' has no data")); }
        if !self.weights.is_empty() && self.weights.len() != nv { return bad(format!("{} weight entries for {nv} vertices", self.weights.len())); }
        if self.weights.iter().flatten().any(|w| w.0 as usize >= self.vertex_groups.len()) { return bad("a weight names a missing vertex group".into()); }
        if let Some(k) = self.shape_keys.iter().flat_map(|k| &k.keys).find(|k| k.positions.len() != nv) { return bad(format!("shape key '{}' has {} points for {nv} vertices", k.name, k.positions.len())); }
        Ok(())
    }
}

/// The first place where a face names a vertex again.
fn repeated(v: &[u32]) -> Option<usize> {
    if v.len() <= 32 { return (1..v.len()).find(|&k| v[..k].contains(&v[k])); }
    let mut s: Vec<(u32, usize)> = v.iter().copied().zip(0..).collect(); s.sort_unstable(); s.windows(2).filter(|w| w[0].0 == w[1].0).map(|w| w[1].1).min()
}

/// Twice the area vector of a polygon, in f64 about its first point.
pub fn newell(mut pts: impl Iterator<Item = Vec3>) -> DVec3 {
    let Some(o) = pts.next().map(|p| p.as_dvec3()) else { return DVec3::ZERO };
    let mut prev = DVec3::ZERO; let mut n = DVec3::ZERO;
    for p in pts { let p = p.as_dvec3() - o; n += prev.cross(p); prev = p; }
    n
}

/// Triangulates a simple polygon in 3D by its Newell plane, as Blender draws it. Always returns n - 2 triangles, even for degenerate input.
pub fn ear_clip(pts: &[Vec3]) -> Vec<[u32; 3]> { crate::tessellate::triangulate_face(pts, false) }
