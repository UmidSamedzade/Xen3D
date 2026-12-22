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
