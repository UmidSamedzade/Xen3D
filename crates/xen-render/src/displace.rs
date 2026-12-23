//! True displacement: moves the vertices of a mesh by what the material's Displacement output says there (Cycles' displace kernel, Apache-2.0).
use crate::{geom::Geom, math::*, scene::*};
use glam::Vec3;
use rayon::prelude::*;
use std::{collections::HashMap, sync::Arc};
use xen_core::Mesh;
use xen_shade::{Closures, Hit};

impl Prepared {
    /// Moves what is to be moved; the way of each vertex in object space, by instance.
    pub(crate) fn displace(&mut self) -> HashMap<usize, Arc<Vec<Vec3>>> {
        type Done = (Arc<Mesh>, Arc<Geom>, Arc<Vec<Vec3>>); let mut out = HashMap::new(); let mut done: HashMap<(usize, Vec<u32>), Done> = HashMap::new();
        for k in 0..self.insts.len() {
            let i = &self.insts[k]; let Body::Mesh(g) = &i.shape else { continue }; if i.slots.iter().all(|s| self.shaders[s.shader as usize].moves == NONE) { continue; }
            let key = (Arc::as_ptr(&i.mesh) as usize, i.slots.iter().map(|s| s.shader).collect::<Vec<_>>());
            if !done.contains_key(&key) {
                // Each vertex is looked at once, as a corner of the first triangle that has it.
                let mut seen = vec![false; i.mesh.positions.len()]; let mut at: Vec<(u32, u32, u8)> = vec![]; for (t, c) in g.corners.iter().enumerate() { for (j, c) in c.iter().enumerate() { let v = i.mesh.corner_vert[*c as usize]; if !std::mem::replace(&mut seen[v as usize], true) { at.push((v, t as u32, j as u8)); } } }
                at.sort_by_key(|a| (self.shaders[i.slot(a.1).shader as usize].moves, a.0)); let to = i.to_local; let step = 64;
                let moved: Vec<(u32, Vec3)> = at.chunk_by(|a, b| i.slot(a.1).shader == i.slot(b.1).shader).flat_map(|c| c.chunks(step)).collect::<Vec<_>>().into_par_iter().map_init(|| vec![Closures::default(); step], |out, c| {
                    let m = self.shaders[i.slot(c[0].1).shader as usize].moves; if m == NONE { return vec![]; } let hits: Vec<Hit> = c.iter().map(|(_, t, j)| { let mut h = self.surface(k as u32, *t, (*j == 1) as u8 as f32, (*j == 2) as u8 as f32, 0.0); h.incoming = h.normal; h }).collect();
                    let host = Shading::new(self, &[]); host.shader.set(m); xen_shade::eval_batch(&self.shaders[m as usize].program, &hits, &host, &mut out[..hits.len()]); c.iter().zip(out.iter()).map(|(a, o)| (a.0, to.transform_vector3(finite(o.emission)))).collect()
                }).flatten_iter().collect();
                let mut way = vec![Vec3::ZERO; i.mesh.positions.len()]; for (v, d) in moved { way[v as usize] = d; } let mut m = (*i.mesh).clone(); for (p, d) in m.positions.iter_mut().zip(&way) { *p += *d; } m.attributes.shift_remove("custom_normal"); let g = Geom::of(&m); done.insert(key.clone(), (Arc::new(m), g, Arc::new(way)));
            }
            let d = &done[&key]; let normal = |p: &xen_shade::Program| p.attributes.iter().position(|a| matches!(a, xen_shade::AttributeRef::Geometry(n) if n == xen_shade::OBJECT_NORMAL)); let i = &mut self.insts[k]; for s in &mut i.slots { if let Some(a) = normal(&self.shaders[s.shader as usize].program) { s.sources[a] = corner_normals(&d.0); } } i.mesh = d.0.clone(); i.shape = Body::Mesh(d.1.clone()); out.insert(k, d.2.clone());
        }
        out
    }
}
