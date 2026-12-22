use crate::{doc::Material, pool::Id, Result, XenError};
use glam::{DVec3, Mat3, Mat4, Vec2, Vec3};
use indexmap::IndexMap;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Domain { Point, Edge, Face, Corner }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AttrData { Bool(Vec<bool>), Int(Vec<i32>), Float(Vec<f32>), Float2(Vec<Vec2>), Float3(Vec<Vec3>), Color(Vec<[f32; 4]>), ByteColor(Vec<[u8; 4]>), Quat(Vec<[f32; 4]>), Str(Vec<String>) }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attribute { pub domain: Domain, pub data: AttrData }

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
pub struct ShapeKey { pub name: String, pub value: f32, pub slider_min: f32, pub slider_max: f32, pub mute: bool, pub relative_to: usize, pub vertex_group: String, pub positions: Vec<Vec3> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShapeKeys { pub relative: bool, pub eval_time: f32, pub keys: Vec<ShapeKey>, pub anim: crate::doc::AnimData }

/// Polygon mesh, laid out as Blender's: face i owns corners face_offsets[i]..face_offsets[i + 1].
///
/// Well-known attributes: "material_index" Face Int, "sharp_face" Face Bool (absent: all smooth-capable), "sharp_edge" Edge Bool,
/// "uv_seam" Edge Bool, "crease_edge" Edge Float, "crease_vert" Point Float, "bevel_weight_edge" Edge Float, "bevel_weight_vert" Point Float,
/// "custom_normal" Corner Float3 (object space, unit; zero length: automatic). UV maps are Corner Float2, listed in `uv_maps`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
            for (k, &v) in f.iter().enumerate() {
                if v as usize >= m.positions.len() { return Err(XenError::invalid(format!("face {i} uses vertex {v}, but there are {}", m.positions.len()))); }
                if f[..k].contains(&v) { return Err(XenError::invalid(format!("face {i} uses vertex {v} twice"))); }
            }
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
        let key = |a: u32, b: u32| if a < b { (a, b) } else { (b, a) };
        let mut map: HashMap<(u32, u32), u32> = HashMap::with_capacity(self.corner_vert.len());
        let mut old = Vec::with_capacity(self.edges.len()); let mut edges = Vec::with_capacity(self.corner_vert.len().max(self.edges.len()));
        for (i, e) in self.edges.iter().enumerate() { map.entry(key(e[0], e[1])).or_insert_with(|| { edges.push(*e); old.push(i as u32); edges.len() as u32 - 1 }); }
        self.corner_edge = vec![0; self.corner_vert.len()];
        for f in 0..self.faces_len() {
            let r = self.face(f);
            for c in r.clone() {
                let (a, b) = (self.corner_vert[c], self.corner_vert[if c + 1 == r.end { r.start } else { c + 1 }]);
                self.corner_edge[c] = *map.entry(key(a, b)).or_insert_with(|| { edges.push([a, b]); old.push(u32::MAX); edges.len() as u32 - 1 });
            }
        }
        for a in self.attributes.values_mut().filter(|a| a.domain == Domain::Edge) { a.data = a.data.gather(&old); }
        self.edges = edges;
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
    /// Angle-weighted, as Blender's vertex normals.
    pub fn vertex_normals(&self) -> Vec<Vec3> {
        let fnorm = self.face_normals(); let mut n = vec![Vec3::ZERO; self.verts_len()];
        for f in 0..self.faces_len() { let r = self.face(f); for c in r.clone() { n[self.corner_vert[c] as usize] += fnorm[f] * self.corner_angle(&r, c); } }
        n.iter().zip(&self.positions).map(|(n, p)| n.try_normalize().or(p.try_normalize()).unwrap_or(Vec3::Z)).collect()
    }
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

    /// Shading normals a corner: smooth fans split at sharp edges, sharp faces, borders and non-manifold edges; then "custom_normal" where set.
    pub fn corner_normals(&self) -> Vec<Vec3> {
        let fnorm = self.face_normals(); let faces = self.corner_faces(); let ec = self.edge_corners();
        let sharp_f = self.bools("sharp_face", Domain::Face); let sharp_e = self.bools("sharp_edge", Domain::Edge);
        let is_sharp = |f: u32| sharp_f.is_some_and(|s| s[f as usize]);
        let next = |c: u32| { let r = self.face(faces[c as usize] as usize); if c as usize + 1 == r.end { r.start as u32 } else { c + 1 } };
        let prev = |c: u32| { let r = self.face(faces[c as usize] as usize); if c as usize == r.start { r.end as u32 - 1 } else { c - 1 } };
        // Union corners at the same vertex across every smooth edge.
        let mut parent: Vec<u32> = (0..self.corners_len() as u32).collect();
        fn root(p: &mut [u32], mut i: u32) -> u32 { while p[i as usize] != i { p[i as usize] = p[p[i as usize] as usize]; i = p[i as usize]; } i }
        for (e, (c, n)) in ec.iter().enumerate() {
            if *n != 2 || sharp_e.is_some_and(|s| s[e]) { continue; }
            let [a, b] = *c;
            if is_sharp(faces[a as usize]) || is_sharp(faces[b as usize]) || self.corner_vert[a as usize] == self.corner_vert[b as usize] { continue; }
            for (x, y) in [(a, next(b)), (next(a), b)] { let (x, y) = (root(&mut parent, x), root(&mut parent, y)); if x != y { parent[x.max(y) as usize] = x.min(y); } }
        }
        let _ = prev;
        let mut sum = vec![Vec3::ZERO; self.corners_len()];
        for f in 0..self.faces_len() { let r = self.face(f); for c in r.clone() { let k = root(&mut parent, c as u32); sum[k as usize] += fnorm[f] * self.corner_angle(&r, c); } }
        let custom = self.vec3s("custom_normal", Domain::Corner);
        (0..self.corners_len()).map(|c| {
            if let Some(n) = custom.and_then(|v| v[c].try_normalize()) { return n; }
            let f = faces[c] as usize;
            if is_sharp(f as u32) { return fnorm[f]; }
            let k = root(&mut parent, c as u32); sum[k as usize].try_normalize().unwrap_or(fnorm[f])
        }).collect()
    }

    /// Triangles of every face: quads split along the diagonal that keeps both halves facing with the face (the shorter one when both do), larger polygons by ear clipping.
    pub fn loop_tris(&self) -> Vec<LoopTri> {
        let per: Vec<SmallVec<[LoopTri; 2]>> = (0..self.faces_len()).into_par_iter().with_min_len(1024).map(|f| {
            let r = self.face(f); let s = r.start as u32; let face = f as u32; let t = |a: u32, b: u32, c: u32| LoopTri { corners: [s + a, s + b, s + c], face };
            let p = |i: usize| self.positions[self.corner_vert[r.start + i] as usize];
            match r.len() {
                0..=2 => SmallVec::new(),
                3 => SmallVec::from_slice(&[t(0, 1, 2)]),
                4 => {
                    let n = newell((0..4).map(p)).as_vec3(); let ok = |a, b, c| (p(b) - p(a)).cross(p(c) - p(a)).dot(n) > 0.0;
                    let (d02, d13) = (ok(0, 1, 2) && ok(0, 2, 3), ok(0, 1, 3) && ok(1, 2, 3));
                    if d13 && (!d02 || p(1).distance_squared(p(3)) < p(0).distance_squared(p(2)) * 0.99999) { SmallVec::from_slice(&[t(0, 1, 3), t(1, 2, 3)]) } else { SmallVec::from_slice(&[t(0, 1, 2), t(0, 2, 3)]) }
                }
                _ => ear_clip(&(0..r.len()).map(p).collect::<Vec<_>>()).into_iter().map(|[a, b, c]| t(a, b, c)).collect(),
            }
        }).collect();
        per.into_iter().flatten().collect()
    }

    /// Transforms positions, shape keys and custom normals. A mirroring matrix does not flip the faces; call `flip_faces`.
    pub fn transform(&mut self, m: &Mat4) {
        self.positions.par_iter_mut().with_min_len(4096).for_each(|p| *p = m.transform_point3(*p));
        if let Some(k) = &mut self.shape_keys { for k in &mut k.keys { for p in &mut k.positions { *p = m.transform_point3(*p); } } }
        let l = Mat3::from_mat4(*m);
        if l.determinant() != 0.0 { let n = l.inverse().transpose(); if let Some(Attribute { data: AttrData::Float3(v), .. }) = self.attributes.get_mut("custom_normal") { for x in v { *x = (n * *x).normalize_or_zero(); } } }
    }

    /// Reverses the winding of the chosen faces (all when None), keeping corner data with its vertex.
    pub fn flip_faces(&mut self, which: Option<&[bool]>) {
        let mut from: Vec<u32> = (0..self.corners_len() as u32).collect();
        for f in 0..self.faces_len() { if which.is_none_or(|w| w[f]) { let r = self.face(f); from[r.start + 1..r.end].reverse(); } }
        self.corner_vert = from.iter().map(|&c| self.corner_vert[c as usize]).collect();
        for a in self.attributes.values_mut().filter(|a| a.domain == Domain::Corner) { a.data = a.data.gather(&from); }
        if let Some(Attribute { data: AttrData::Float3(v), .. }) = self.attributes.get_mut("custom_normal") { for f in 0..self.face_offsets.len().saturating_sub(1) { if which.is_none_or(|w| w[f]) { for x in &mut v[self.face_offsets[f] as usize..self.face_offsets[f + 1] as usize] { *x = -*x; } } } }
        self.rebuild_edges();
    }

    /// Signed; meaningful for closed meshes (positive: faces point out).
    pub fn volume(&self) -> f64 {
        let Some(o) = self.positions.first().map(|p| p.as_dvec3()) else { return 0.0 };
        self.loop_tris().iter().map(|t| { let [a, b, c] = t.corners.map(|c| self.positions[self.corner_vert[c as usize] as usize].as_dvec3() - o); a.dot(b.cross(c)) }).sum::<f64>() / 6.0
    }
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
            self.weights.extend(o.weights.iter().map(|w| w.iter().map(|&(i, x)| (g[i as usize], x)).collect::<VertWeights>()));
            self.weights.resize(self.positions.len(), Default::default());
        }
        if let Some(k) = &mut self.shape_keys {
            for (i, key) in k.keys.iter_mut().enumerate() { let other = o.shape_keys.as_ref().and_then(|s| s.keys.iter().find(|x| x.name == key.name).or(if i == 0 { s.keys.first() } else { None })); key.positions.extend_from_slice(other.map(|x| &x.positions[..]).unwrap_or(&o.positions)); }
        }
    }

    /// Checks every index, length and finite value. Run it in tests after each operation.
    pub fn validate(&self) -> Result<()> {
        let bad = |m: String| Err(XenError::invalid(format!("mesh '{}': {m}", self.name)));
        let (nv, ne, nc) = (self.verts_len(), self.edges_len(), self.corners_len());
        if let Some(i) = self.positions.iter().position(|p| !p.is_finite()) { return bad(format!("vertex {i} is not finite")); }
        if self.corner_edge.len() != nc { return bad(format!("{} corner edges for {nc} corners", self.corner_edge.len())); }
        if self.faces_len() > 0 && (self.face_offsets[0] != 0 || *self.face_offsets.last().unwrap_or(&0) as usize != nc) { return bad("face offsets do not span the corners".into()); }
        if self.faces_len() == 0 && nc != 0 { return bad("corners without faces".into()); }
        let mut seen = std::collections::HashSet::with_capacity(ne);
        for (i, e) in self.edges.iter().enumerate() { if e[0] == e[1] || e.iter().any(|&v| v as usize >= nv) { return bad(format!("edge {i} is {e:?}")); } if !seen.insert((e[0].min(e[1]), e[0].max(e[1]))) { return bad(format!("edge {i} {e:?} is a duplicate")); } }
        for f in 0..self.faces_len() {
            if self.face_offsets[f + 1] < self.face_offsets[f] + 3 { return bad(format!("face {f} has under 3 corners")); }
            let r = self.face(f); let v = self.face_verts(f);
            for (k, &a) in v.iter().enumerate() {
                if a as usize >= nv || v[..k].contains(&a) { return bad(format!("face {f} has a bad or repeated vertex {a}")); }
                let b = v[(k + 1) % v.len()]; let e = self.corner_edge[r.start + k] as usize;
                if e >= ne || !(self.edges[e] == [a, b] || self.edges[e] == [b, a]) { return bad(format!("face {f} corner {k} names edge {e}, which is not {a}-{b}")); }
            }
        }
        for (n, a) in &self.attributes { if a.data.len() != self.domain_len(a.domain) { return bad(format!("attribute '{n}' has {} values for {}", a.data.len(), self.domain_len(a.domain))); } }
        if let Some(u) = self.uv_maps.iter().find(|u| self.uv(u).is_none()) { return bad(format!("UV map '{u}' has no data")); }
        if !self.weights.is_empty() && self.weights.len() != nv { return bad(format!("{} weight entries for {nv} vertices", self.weights.len())); }
        if self.weights.iter().flatten().any(|w| w.0 as usize >= self.vertex_groups.len()) { return bad("a weight names a missing vertex group".into()); }
        if let Some(k) = self.shape_keys.iter().flat_map(|k| &k.keys).find(|k| k.positions.len() != nv) { return bad(format!("shape key '{}' has {} points for {nv} vertices", k.name, k.positions.len())); }
        Ok(())
    }
}

/// Twice the area vector of a polygon, in f64 about its first point.
pub fn newell(mut pts: impl Iterator<Item = Vec3>) -> DVec3 {
    let Some(o) = pts.next().map(|p| p.as_dvec3()) else { return DVec3::ZERO };
    let mut prev = DVec3::ZERO; let mut n = DVec3::ZERO;
    for p in pts { let p = p.as_dvec3() - o; n += prev.cross(p); prev = p; }
    n
}

/// Triangulates a simple polygon in 3D by its Newell plane. Always returns n - 2 triangles, even for degenerate input.
pub fn ear_clip(pts: &[Vec3]) -> Vec<[u32; 3]> {
    let n = pts.len(); if n < 3 { return vec![]; }
    let nor = newell(pts.iter().copied()).normalize_or(DVec3::Z); let (u, v) = nor.any_orthonormal_pair();
    let q: Vec<glam::DVec2> = pts.iter().map(|p| { let p = p.as_dvec3() - pts[0].as_dvec3(); glam::DVec2::new(p.dot(u), p.dot(v)) }).collect();
    let orient = |a: usize, b: usize, c: usize| (q[b] - q[a]).perp_dot(q[c] - q[a]);
    let mut idx: Vec<usize> = (0..n).collect(); let mut out = Vec::with_capacity(n - 2);
    while idx.len() > 3 {
        let m = idx.len(); let mut best: Option<(f64, usize)> = None;
        for i in 0..m {
            let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]); let area = orient(a, b, c);
            if area <= 0.0 { continue; }
            let blocked = idx.iter().any(|&p| p != a && p != b && p != c && q[p] != q[a] && q[p] != q[b] && q[p] != q[c] && orient(a, b, p) >= 0.0 && orient(b, c, p) >= 0.0 && orient(c, a, p) >= 0.0);
            if blocked { continue; }
            // Prefer the best-shaped ear: slivers shade badly.
            let l = q[a].distance_squared(q[b]) + q[b].distance_squared(q[c]) + q[c].distance_squared(q[a]); let score = area / l.max(1e-300);
            if best.is_none_or(|x| score > x.0) { best = Some((score, i)); }
        }
        // No valid ear (collinear or self-crossing rest): cut the flattest corner so the count still comes out right.
        let i = best.map(|b| b.1).unwrap_or_else(|| (0..m).min_by(|&i, &j| { let g = |i: usize| orient(idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]).abs(); g(i).total_cmp(&g(j)) }).unwrap_or(0));
        out.push([idx[(i + m - 1) % m] as u32, idx[i] as u32, idx[(i + 1) % m] as u32]);
        idx.remove(i);
    }
    out.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]);
    out
}
