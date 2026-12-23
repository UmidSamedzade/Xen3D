//! Grids of values in space, and voxels as elements that fields run over.
use crate::{field::*, value::*};
use std::sync::Arc;
use xen_core::{glam::IVec3, *};

/// A box of voxels: `values[x + dims.x*(y + dims.y*z)]` belongs to the voxel `origin + (x,y,z)`; outside there is the background.
#[derive(Clone, Debug)]
pub struct Grid { pub dims: [usize; 3], pub origin: IVec3, /// Voxel numbers (their centres) to object space.
    pub matrix: Mat4, pub values: Col, /// Which voxels are set; empty: all of them.
    pub active: Vec<bool>, pub background: Col, pub level_set: bool }
/// The voxels a field is asked for: whole numbers, and where they are.
pub struct Voxels { pub at: Vec<IVec3>, pub matrix: Mat4 }
impl Voxels { pub fn len(&self) -> usize { self.at.len() } pub fn is_empty(&self) -> bool { self.at.is_empty() } pub fn positions(&self) -> Vec<Vec3> { self.at.iter().map(|p| self.matrix.transform_point3(p.as_vec3())).collect() } }

impl Grid {
    pub fn empty(ty: Ty, matrix: Mat4) -> Grid { Grid { dims: [0; 3], origin: IVec3::ZERO, matrix, values: Col::zeros(ty, 0), active: vec![], background: Col::zeros(ty, 1), level_set: false } }
    pub fn ty(&self) -> Ty { self.values.ty() }
    pub fn len(&self) -> usize { self.dims.iter().product() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    pub fn cast(&self, t: Ty) -> Grid { Grid { values: if self.is_empty() { Col::zeros(t, 0) } else { cast(&self.values, t) }, background: cast(&self.background, t), level_set: self.level_set && t == Ty::F, ..self.clone() } }
    pub fn on(&self, i: usize) -> bool { self.active.is_empty() || self.active[i] }
    pub fn count(&self) -> usize { if self.active.is_empty() { self.len() } else { self.active.iter().filter(|x| **x).count() } }
    pub fn coord(&self, i: usize) -> IVec3 { let [x, y, _] = self.dims; self.origin + IVec3::new((i % x) as i32, (i / x % y) as i32, (i / x / y) as i32) }
    /// A voxel's place in the box, if it is there.
    #[inline]
    pub fn find(&self, p: IVec3) -> Option<usize> { let q = p - self.origin; let [x, y, z] = self.dims; (q.cmpge(IVec3::ZERO).all() && (q.x as usize) < x && (q.y as usize) < y && (q.z as usize) < z).then(|| q.x as usize + x * (q.y as usize + y * q.z as usize)) }
    /// The voxels that differ from the background count as set.
    pub fn from_core(v: &VolumeGrid) -> Grid {
        let dims = v.dims.map(|d| d as usize); let n: usize = dims.iter().product(); let (values, background, active) = if v.channels == 3 && v.values.len() == 3 * n { let c: Vec<Vec3> = v.values.as_chunks::<3>().0.iter().map(|c| Vec3::from_array(*c)).collect(); let b = Vec3::splat(v.background); let a = c.iter().map(|c| *c != b).collect(); (Col::V(c), Col::V(vec![b]), a) } else { let mut c = (*v.values).clone(); c.resize(n, v.background); let a = c.iter().map(|c| *c != v.background).collect(); (Col::F(c), Col::F(vec![v.background]), a) };
        Grid { dims, origin: IVec3::ZERO, matrix: v.matrix, values, active, background, level_set: v.level_set }
    }
    pub fn to_core(&self, name: &str) -> VolumeGrid {
        let g = self.cropped(); let (channels, values, background) = match (&g.values, &g.background) { (Col::V(v), Col::V(b)) => (3, v.iter().flat_map(|v| v.to_array()).collect(), b[0].x), (v, b) => { let (Col::F(v), Col::F(b)) = (cast(v, Ty::F), cast(b, Ty::F)) else { return VolumeGrid::default() }; (1, v, b[0]) } };
        VolumeGrid { name: name.into(), dims: g.dims.map(|d| d as u32), matrix: g.matrix * Mat4::from_translation(g.origin.as_vec3()), channels, background, level_set: g.level_set, values: Arc::new(values) }
    }
    /// First and last set voxel along each axis.
    pub fn active_box(&self) -> Option<(IVec3, IVec3)> { use rayon::prelude::*; if self.is_empty() { return None; } if self.active.is_empty() { let d = self.dims; return Some((self.origin, self.origin + IVec3::new(d[0] as i32 - 1, d[1] as i32 - 1, d[2] as i32 - 1))); } let (lo, hi) = (0..self.len()).into_par_iter().with_min_len(4096).filter(|i| self.active[*i]).map(|i| { let c = self.coord(i); (c, c) }).reduce(|| (IVec3::MAX, IVec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1))); (lo.x <= hi.x).then_some((lo, hi)) }
    /// The same in the smallest box round the set voxels.
    pub fn cropped(&self) -> Grid { let Some((lo, hi)) = self.active_box() else { return Grid { dims: [0; 3], origin: IVec3::ZERO, values: Col::zeros(self.ty(), 0), active: vec![], ..self.clone() } }; let d = hi - lo + 1; self.boxed(lo, [d.x as usize, d.y as usize, d.z as usize]) }
    /// Another box of the same grid.
    pub fn boxed(&self, origin: IVec3, dims: [usize; 3]) -> Grid { use rayon::prelude::*; if origin == self.origin && dims == self.dims { return self.clone(); } let mut g = Grid { dims, origin, ..self.clone() }; let n = g.len(); let ix: Vec<i32> = (0..n).into_par_iter().with_min_len(4096).map(|i| self.find(g.coord(i)).map_or(-1, |x| x as i32)).collect(); g.values = self.pick(&ix); g.active = ix.par_iter().with_min_len(4096).map(|i| *i >= 0 && self.on(*i as usize)).collect(); g }
    /// Values at places in the box, the background for -1.
    fn pick(&self, ix: &[i32]) -> Col { let mut c = self.values.take_or_zero(ix); if self.background != Col::zeros(self.ty(), 1) { let miss: Vec<u32> = ix.iter().enumerate().filter(|x| *x.1 < 0).map(|x| x.0 as u32).collect(); c.scatter(&miss, &self.background.clone().full(miss.len())); } c }
    /// The set voxels as OpenVDB walks through them: by nodes of 4096, 128 and 8 voxels, x before y before z in each.
    pub fn in_order(&self) -> Vec<u32> {
        use rayon::prelude::*; let Some((lo, hi)) = self.active_box() else { return vec![] }; let (a, b): (IVec3, IVec3) = (lo >> 3, hi >> 3); let mut l: Vec<IVec3> = vec![]; for x in a.x..=b.x { for y in a.y..=b.y { for z in a.z..=b.z { l.push(IVec3::new(x, y, z)); } } } l.par_sort_unstable_by_key(|c| ([c.x >> 9, c.y >> 9, c.z >> 9], [c.x >> 4, c.y >> 4, c.z >> 4], [c.x, c.y, c.z]));
        l.par_iter().flat_map_iter(|c| { let mut o = vec![]; let c = *c << 3; for x in 0..8 { for y in 0..8 { for z in 0..8 { if let Some(i) = self.find(c + IVec3::new(x, y, z)) && self.on(i) { o.push(i as u32); } } } } o }).collect()
    }
    /// A number grid between its voxels, all eight round the place mixed.
    pub fn mixed(&self, p: Vec3) -> f32 { let v = f32::get(&self.values); let b = f32::get(&self.background)[0]; let f = p.floor(); let (t, c) = (p - f, f.as_ivec3()); let g = |x: i32, y: i32, z: i32| self.find(c + IVec3::new(x, y, z)).map_or(b, |i| v[i]); let l = |a: f32, b: f32, t: f32| a + (b - a) * t; let r = |x: i32| l(l(g(x, 0, 0), g(x, 0, 1), t.z), l(g(x, 1, 0), g(x, 1, 1), t.z), t.y); l(r(0), r(1), t.x) }
    /// A box that holds the voxels of both, set where either is; values are the first one's.
    pub fn union(&self, o: &Grid) -> Grid {
        if self.is_empty() { return Grid { matrix: self.matrix, ..o.clone() }; } if o.is_empty() || self.dims == o.dims && self.origin == o.origin && self.active.is_empty() { return self.clone(); }
        let end = |g: &Grid| g.origin + IVec3::new(g.dims[0] as i32, g.dims[1] as i32, g.dims[2] as i32); let (lo, hi) = (self.origin.min(o.origin), end(self).max(end(o))); let d = hi - lo; let mut r = Grid { dims: [d.x as usize, d.y as usize, d.z as usize], origin: lo, active: vec![], ..self.clone() }; let n = r.len(); let ix: Vec<i32> = (0..n).map(|i| self.find(r.coord(i)).map_or(-1, |x| x as i32)).collect();
        r.values = self.values.take_or_zero(&ix); if self.background != Col::zeros(self.ty(), 1) { let miss: Vec<u32> = ix.iter().enumerate().filter(|x| *x.1 < 0).map(|x| x.0 as u32).collect(); r.values.scatter(&miss, &self.background); }
        r.active = (0..n).map(|i| ix[i] >= 0 && self.on(ix[i] as usize) || o.find(r.coord(i)).is_some_and(|j| o.on(j))).collect(); r
    }
    pub fn at_voxels(&self, v: &Voxels) -> Col { let ix: Vec<i32> = v.at.iter().map(|p| self.find(*p).map_or(-1, |x| x as i32)).collect(); let mut c = self.values.take_or_zero(&ix); let miss: Vec<u32> = ix.iter().enumerate().filter(|x| *x.1 < 0).map(|x| x.0 as u32).collect(); if !miss.is_empty() { c.scatter(&miss, &self.background); } c }
    /// The set voxels as elements.
    pub fn voxels(&self) -> (Voxels, Vec<u32>) { let ix: Vec<u32> = (0..self.len() as u32).filter(|i| self.on(*i as usize)).collect(); (Voxels { at: ix.iter().map(|i| self.coord(*i as usize)).collect(), matrix: self.matrix }, ix) }
    /// A field's values on the set voxels of this grid; its background is what the field gives where there is only background.
    pub fn fill(&self, f: &Fld) -> Result<Grid> {
        let (v, ix) = self.voxels(); let p = Part::Voxels(&v); let c = Eval::new(&p, crate::geo::Dom::Point).full(f)?; let far = Voxels { at: vec![IVec3::splat(i32::MAX / 4)], matrix: self.matrix }; let q = Part::Voxels(&far); let background = Eval::new(&q, crate::geo::Dom::Point).full(f)?;
        let values = if ix.len() == self.len() { c } else { let mut o = background.clone().full(self.len()); o.scatter(&ix, &c); o }; Ok(Grid { values, background, level_set: false, ..self.clone() })
    }
}
pub fn arc(g: Grid) -> Val { Val::Grid(Arc::new(g)) }
