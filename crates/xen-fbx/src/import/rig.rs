//! Armatures, bones, the rest and current pose, skin weights and bone parenting.
use super::object::{custom_props, place, set_trs};
use super::tree::{Kind, Tree};
use super::{FbxImport, Made};
use crate::math;
use std::collections::HashMap;
use xen_core::glam::{DMat3, DMat4, DVec3};
use xen_core::{Armature, Bone, Document, Id, Modifier, ObjectData, PoseBone, PropBag, PropValue, DataRef, Result, RotationMode};

pub(crate) fn new_armature(doc: &mut Document, name: &str) -> Id<Armature> {
    let name = xen_core::unique_name(name, |s| doc.armatures.iter().any(|a| a.1.name == s));
    doc.armatures.insert(Armature { name, bones: vec![], rest_position: false, props: PropBag::new("types/Armature"), anim: Default::default(), custom: Default::default() })
}

/// The rotation from Blender's bone axes (Y along the bone, X secondary) to the chosen node axes.
fn axis_correction(primary: DVec3, secondary: DVec3) -> DMat4 {
    DMat4::from_mat3(DMat3::from_cols(secondary, primary, secondary.cross(primary)))
}

fn correction(tree: &Tree, i: usize, opt: &FbxImport, manual: DMat4) -> DMat4 {
    if !opt.automatic_bone_orientation { return manual; }
    let n = &tree.nodes[i];
    let local = |c: usize| math::inverse(&n.bind) * tree.nodes[c].bind;
    let children: Vec<usize> = n.children.iter().copied().filter(|&c| tree.nodes[c].kind == Kind::Bone).collect();
    // A bone without bone children keeps its parent's orientation.
    if children.is_empty() {
        let p = &tree.nodes[n.parent];
        return if p.kind == Kind::Bone { p.correction } else { manual };
    }
    // Every child counts the same, however far away it is.
    let dir: DVec3 = children.iter().map(|&c| local(c).w_axis.truncate().normalize_or_zero()).sum();
    let a = dir.abs();
    let k = if a.x >= a.y && a.x >= a.z { 0 } else if a.y >= a.z { 1 } else { 2 };
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    let up = axes[k] * if dir[k] < 0.0 { -1.0 } else { 1.0 };
    let forward = axes[if k == 0 { 1 } else { 0 }];
    axis_correction(up, forward)
}

struct Built { node: usize, head: DVec3, tail: DVec3, roll: f64, connect: bool, parent: Option<usize> }

#[allow(clippy::too_many_arguments)]
fn build_bones(tree: &mut Tree, i: usize, parent: Option<usize>, parent_matrix: DMat4, parent_size: f64, arm: usize, opt: &FbxImport, manual: DMat4, out: &mut Vec<Built>, depth: usize) {
    let c = correction(tree, i, opt, manual);
    let parent_node = tree.nodes[i].parent;
    let base = if parent.is_none() { tree.nodes[arm].bind } else { tree.nodes[parent_node].bind };
    let bind_local = math::inverse(&base) * tree.nodes[i].bind;
    let children: Vec<usize> = tree.nodes[i].children.iter().copied().filter(|&k| tree.nodes[k].kind == Kind::Bone).collect();
    let mut size = if children.is_empty() {
        parent_size
    } else {
        children.iter().map(|&k| (math::inverse(&tree.nodes[i].bind) * tree.nodes[k].bind).w_axis.truncate().length()).sum::<f64>() / children.len() as f64
    };
    // Blender's edit bones cannot collapse: children sitting on the head give the shortest bone.
    if !size.is_finite() { size = 1.0; }
    size = size.max(0.01);
    let matrix = parent_matrix * math::normalized(&bind_local);
    let edit = math::normalized(&(matrix * c));
    let head = edit.w_axis.truncate();
    let dir = edit.y_axis.truncate();
    let tail = head + dir * size;
    let me = out.len();
    out.push(Built { node: i, head, tail, roll: math::bone_roll(&DMat3::from_mat4(edit)), connect: false, parent });
    tree.nodes[i].correction = c;
    tree.nodes[i].length = size;
    if depth > 500 { return; }
    // Forced connection turns every parent to end at the middle of its children.
    let first = out.len();
    for &k in &children {
        if tree.nodes[k].ignore { continue; }
        build_bones(tree, k, Some(me), matrix, size, arm, opt, manual, out, depth + 1);
    }
    let hang = |out: &[Built], tree: &mut Tree| {
        // Turning a bone's tail also turns what hangs from it.
        let finished = math::bone_matrix(out[me].head, out[me].tail, out[me].roll);
        let turn = math::inverse(&math::normalized(&matrix)) * finished;
        tree.nodes[i].hang = DMat4::from_mat3(DMat3::from_mat4(turn));
    };
    let direct: Vec<usize> = (first..out.len()).filter(|&c| out[c].parent == Some(me)).collect();
    if opt.force_connect_children && !direct.is_empty() {
        let middle = direct.iter().map(|&c| out[c].head).sum::<DVec3>() / direct.len() as f64;
        let l = (middle - out[me].head).length();
        if l > 1e-4 { out[me].tail = middle; tree.nodes[i].length = l; }
    }
    hang(out, tree);
    // Only a bone with a single child bone gets that child connected to it.
    if let [child] = direct[..] {
        if children.len() != 1 { return; }
        let tail = out[me].tail;
        if opt.force_connect_children || (out[child].head.as_vec3() - tail.as_vec3()).length() < 1e-6 * tail.length().max(1.0) as f32 {
            out[child].connect = true;
            out[child].head = tail;
        }
    }
}

pub(crate) fn build(doc: &mut Document, scene: &ufbx::Scene, tree: &mut Tree, opt: &FbxImport, made: &mut Made) -> Result<()> {
    let primary = math::axis(&opt.primary_bone_axis).unwrap_or(DVec3::Y);
    let secondary = math::axis(&opt.secondary_bone_axis).unwrap_or(DVec3::X);
    let manual = axis_correction(primary, secondary);
    let order = tree.order();
    let armatures: Vec<usize> = order.iter().copied().filter(|&i| tree.nodes[i].is_armature).collect();
    for &a in &armatures {
        let Some(&obj) = made.node_object.get(&a) else { continue };
        let Some(ObjectData::Armature(data)) = doc.objects.get(obj).map(|o| o.data) else { continue };
        let tops: Vec<usize> = tree.nodes[a].children.iter().copied().filter(|&k| tree.nodes[k].kind == Kind::Bone && !tree.nodes[k].ignore).collect();
        let mut built = vec![];
        for t in tops { build_bones(tree, t, None, DMat4::IDENTITY, 1.0, a, opt, manual, &mut built, 0); }
        let mut names: Vec<String> = Vec::with_capacity(built.len());
        let mut taken = std::collections::HashSet::new();
        for b in &built {
            let base = if tree.nodes[b.node].name.is_empty() { "Bone" } else { &tree.nodes[b.node].name };
            let name = xen_core::unique_name(base, |s| taken.contains(s));
            taken.insert(name.clone());
            names.push(name);
        }
        let mut bones = Vec::with_capacity(built.len());
        let mut pose = vec![];
        for (k, b) in built.iter().enumerate() {
            let n = &tree.nodes[b.node];
            let custom = match (n.src, opt.use_custom_props) { (Some(s), true) => custom_props(&scene.nodes[s].element.props, opt), _ => Default::default() };
            bones.push(Bone {
                name: names[k].clone(), parent: b.parent.map(|p| names[p].clone()), use_connect: b.connect, head: b.head.as_vec3(), tail: b.tail.as_vec3(), roll: b.roll as f32,
                use_deform: true, head_radius: 0.1, tail_radius: 0.05, envelope_distance: 0.25, inherit_scale: "FULL".into(), use_inherit_rotation: true, use_local_location: true,
                collections: vec![], props: PropBag::new("types/Bone"), custom: Default::default(),
            });
            made.node_bone.insert(b.node, (obj, names[k].clone()));
            // What differs between the bind pose and the current transforms becomes the pose.
            let base = if b.parent.is_none() { tree.nodes[a].bind } else { tree.nodes[n.parent].bind };
            let rest = math::inverse(&base) * n.bind * n.correction;
            let mut pb = PoseBone { custom, ..Default::default() };
            pb.trs.mode = RotationMode::Quaternion;
            set_trs(&mut pb.trs, &(math::inverse(&rest) * n.local * n.correction));
            pose.push((names[k].clone(), pb));
        }
        if let Some(x) = doc.armatures.get_mut(data) { x.bones = bones; }
        if let Some(o) = doc.objects.get_mut(obj) { o.pose.extend(pose); }
    }
    skin(doc, scene, tree, made)?;
    place(doc, tree, made);
    Ok(())
}

/// Vertex groups from the skin clusters, armature modifiers, and the meshes moved under their armature.
fn skin(doc: &mut Document, scene: &ufbx::Scene, tree: &mut Tree, made: &Made) -> Result<()> {
    // Blender makes the groups while walking each armature's bones, depth first.
    let mut rank = vec![usize::MAX; tree.nodes.len()];
    for (k, i) in tree.order().into_iter().enumerate() { rank[i] = k; }
    let mut done = HashMap::new();
    for i in tree.order() {
        let Some(src) = tree.nodes[i].src else { continue };
        let node = &scene.nodes[src];
        let (Some(mesh), Some(&obj)) = (&node.mesh, made.node_object.get(&i)) else { continue };
        let mut clusters: Vec<(usize, &ufbx::SkinCluster)> = vec![];
        for d in &mesh.skin_deformers {
            for c in &d.clusters {
                if let Some(b) = &c.bone_node {
                    let bone = b.element.typed_id as usize;
                    if tree.armature_of(bone).is_some() && !c.vertices.is_empty() { clusters.push((bone, c)); }
                }
            }
        }
        if clusters.is_empty() { continue; }
        clusters.sort_by_key(|c| rank[c.0]);
        let mut arms: Vec<usize> = vec![];
        for c in &clusters { let a = tree.armature_of(c.0).unwrap_or(0); if !arms.contains(&a) { arms.push(a); } }
        let first = arms[0];
        // The mesh's own bind matrix: the bind pose's, else what the cluster recorded.
        let c = clusters[0].1;
        let from_cluster = super::tree::matrix(&c.bind_to_world) * super::tree::matrix(&c.geometry_to_bone);
        let has_pose = scene.poses.iter().any(|p| p.is_bind_pose && p.bone_poses.iter().any(|b| b.bone_node.element.typed_id as usize == src));
        if !has_pose && from_cluster.determinant().abs() > 1e-20 {
            tree.nodes[i].bind = from_cluster * tree.nodes[i].geom.map(|g| math::inverse(&g)).unwrap_or(DMat4::IDENTITY);
        }
        tree.nodes[i].skin_armature = Some(first);
        for a in arms {
            let Some(&arm) = made.node_object.get(&a) else { continue };
            let name = doc.objects.get(arm).map(|o| o.name.clone()).unwrap_or_default();
            let mut m = Modifier::new(&name, "ARMATURE")?;
            m.props.set_raw("object", PropValue::Ref(DataRef::Object(arm)));
            if let Some(o) = doc.objects.get_mut(obj) {
                let unique = xen_core::unique_name(&m.name, |s| o.modifiers.iter().any(|x| x.name == s));
                m.name = unique;
                o.modifiers.push(m);
            }
        }
        // Weights live in the mesh datablock: once for a mesh shared between objects.
        if done.insert(mesh.element.typed_id, ()).is_some() { continue; }
        let Some(ObjectData::Mesh(mid)) = doc.objects.get(obj).map(|o| o.data) else { continue };
        let Some(m) = doc.mesh_mut(mid) else { continue };
        if m.weights.is_empty() { m.weights.resize(m.positions.len(), Default::default()); }
        for (bone, c) in clusters {
            // An ignored leaf bone hands its weights to its parent.
            let ignored = tree.nodes[bone].ignore;
            let bone = if ignored { tree.nodes[bone].parent } else { bone };
            let Some(name) = made.node_bone.get(&bone).map(|b| b.1.clone()) else { continue };
            let g = m.vertex_groups.iter().position(|x| *x == name).unwrap_or_else(|| { m.vertex_groups.push(name.clone()); m.vertex_groups.len() - 1 });
            if g > u16::MAX as usize { break; }
            for (&v, &w) in c.vertices.iter().zip(c.weights.iter()) {
                let Some(list) = m.weights.get_mut(v as usize) else { continue };
                let w = (w as f32).clamp(0.0, 1.0);
                match list.iter_mut().find(|x| x.0 == g as u16) { Some(x) => x.1 = if ignored { (x.1 + w).min(1.0) } else { w }, None => list.push((g as u16, w)) }
            }
        }
    }
    Ok(())
}
