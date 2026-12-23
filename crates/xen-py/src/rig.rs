//! Bridges to xen-anim: rest matrices, pose matrices and the update that refreshes Blender's cached matrices.
use crate::doc::State;
use xen_core::*;

pub fn rest_matrix(b: &Bone) -> Mat4 { xen_anim::bone_rest_matrix(b) }
impl State {
    /// Runs animation, drivers, constraints and IK for the current frame and refreshes the cached matrices. Returns what went wrong, if anything did.
    pub fn update(&mut self) -> Result<Vec<String>> {
        let waits = |c: &Constraint| match c.kind.as_str() { "STRETCH_TO" => c.props.f32("rest_length") == 0.0, "LIMIT_DISTANCE" => c.props.f32("distance") == 0.0, "CHILD_OF" => c.props.bool("set_inverse_pending"), _ => false };
        if self.doc.objects.iter().any(|(_, o)| o.constraints.iter().any(waits) || o.pose.values().any(|p| p.constraints.iter().any(waits))) { xen_anim::resolve_pending(&mut self.doc)?; }
        self.hold(); let frame = self.doc.scene.frame; 
        #[cfg(feature = "sim")]
        let said = xen_eval::sim::visit(&self.doc, frame)?;
        #[cfg(not(feature = "sim"))]
        let said: Vec<String> = vec![];
        let animated = |a: &AnimData| a.action.is_some() || !a.drivers.is_empty() || !a.nla.is_empty(); let d = &self.doc;
        let write_back = animated(&d.scene.anim) || d.node_groups.iter().any(|x| animated(&x.1.anim)) || d.blocks.iter().any(|x| animated(&x.1.anim)) || d.objects.iter().any(|x| animated(&x.1.anim)) || d.materials.iter().any(|x| animated(&x.1.anim)) || d.lights.iter().any(|x| animated(&x.1.anim)) || d.cameras.iter().any(|x| animated(&x.1.anim)) || d.worlds.iter().any(|x| animated(&x.1.anim)) || d.armatures.iter().any(|x| animated(&x.1.anim)) || d.curves.iter().any(|x| animated(&x.1.anim))
            || d.meshes.iter().any(|x| x.1.shape_keys.as_ref().is_some_and(|k| animated(&k.anim)));
        // Constraints onto surfaces evaluate the meshes they need when they need them.
        let surfaces = xen_eval::Surfaces::default(); let mut ev = xen_anim::Evaluator::new(&self.doc, frame).lenient(true).with_geometry(&surfaces);
        let pose = ev.solve_all()?; let mut world = std::collections::HashMap::with_capacity(self.doc.objects.len());
        for (id, _) in self.doc.objects.iter() { world.insert(id, ev.world(id)?.as_mat4()); }
        let mut problems = ev.report.problems.clone(); problems.extend(ev.report.cycles.iter().cloned()); problems.extend(said);
        let new = write_back.then(|| {
            let mut n = ev.document();
            for (id, m) in self.doc.meshes.iter() { if m.shape_keys.is_none() { continue; } if let Some(s) = ev.shapes(id) { let s = s.clone(); if let Some(k) = n.mesh_mut(id).and_then(|m| m.shape_keys.as_mut()) { k.eval_time = s.eval_time; for (k, v) in k.keys.iter_mut().zip(&s.values) { k.value = *v; } } } }
            n
        });
        drop(ev);
        if let Some(n) = new { self.doc = n; }
        self.world = world; self.pose = pose; self.note();
        Ok(problems)
    }
}
