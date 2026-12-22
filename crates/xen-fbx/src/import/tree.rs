//! The file's node hierarchy as Blender's importer sees it: local matrices, bind matrices, bones and armatures.
use super::{FbxImport, global_matrix, prop_int, prop_vec3};
use crate::math;
use std::collections::HashSet;
use xen_core::glam::{DMat4, DVec3};
use xen_core::{Result, RotationMode, XenError};

/// The parts of an FBX node transform; animation replaces `t`, `r` and `s`.
#[derive(Clone, Copy)]
pub(crate) struct Xform {
    pub t: DVec3, pub r: DVec3, pub s: DVec3,
    roff: DVec3, rp: DVec3, pre: DVec3, post: DVec3, soff: DVec3, sp: DVec3,
    order: RotationMode,
}

fn rot(deg: DVec3, order: RotationMode) -> DMat4 {
    let x = DMat4::from_rotation_x(deg.x.to_radians());
    let y = DMat4::from_rotation_y(deg.y.to_radians());
    let z = DMat4::from_rotation_z(deg.z.to_radians());
    match order { RotationMode::Xzy => y * z * x, RotationMode::Yxz => z * x * y, RotationMode::Yzx => x * z * y, RotationMode::Zxy => y * x * z, RotationMode::Zyx => x * y * z, _ => z * y * x }
}

impl Xform {
    fn read(p: &ufbx::Props, prepost: bool) -> Self {
        let z = DVec3::ZERO;
        let order = [RotationMode::Xyz, RotationMode::Xzy, RotationMode::Yzx, RotationMode::Yxz, RotationMode::Zxy, RotationMode::Zyx]
            .get(prop_int(p, "RotationOrder", 0).max(0) as usize).copied().unwrap_or(RotationMode::Xyz);
        Self {
            t: prop_vec3(p, "Lcl Translation", z), r: prop_vec3(p, "Lcl Rotation", z), s: prop_vec3(p, "Lcl Scaling", DVec3::ONE),
            roff: prop_vec3(p, "RotationOffset", z), rp: prop_vec3(p, "RotationPivot", z), soff: prop_vec3(p, "ScalingOffset", z), sp: prop_vec3(p, "ScalingPivot", z),
            pre: if prepost { prop_vec3(p, "PreRotation", z) } else { z }, post: if prepost { prop_vec3(p, "PostRotation", z) } else { z },
            order,
        }
    }
    pub fn identity() -> Self {
        let z = DVec3::ZERO;
        Self { t: z, r: z, s: DVec3::ONE, roff: z, rp: z, pre: z, post: z, soff: z, sp: z, order: RotationMode::Xyz }
    }
    pub fn matrix(&self) -> DMat4 {
        let t = DMat4::from_translation;
        t(self.t) * t(self.roff) * t(self.rp) * rot(self.pre, RotationMode::Xyz) * rot(self.r, self.order) * math::inverse(&rot(self.post, RotationMode::Xyz))
            * t(-self.rp) * t(self.soff) * t(self.sp) * DMat4::from_scale(self.s) * t(-self.sp)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind { Root, Mesh, Light, Camera, Null, Bone }

pub(crate) struct Node {
    /// Index into ufbx's node list; None for an armature made up here.
    pub src: Option<usize>,
    pub name: String,
    pub parent: usize,
    pub children: Vec<usize>,
    pub kind: Kind,
    pub xform: Xform,
    pub local: DMat4,
    /// The offset of the geometry from its node (GeometricTranslation and friends).
    pub geom: Option<DMat4>,
    /// World matrix at bind time, without the scene's unit and axis matrix.
    pub bind: DMat4,
    pub is_armature: bool,
    pub ignore: bool,
    /// Bones: maps Blender's bone axes onto the node's.
    pub correction: DMat4,
    /// Bones: the rotation from the node's axes to the finished bone's (the correction, unless its tail moved).
    pub hang: DMat4,
    /// Bones: length in armature units.
    pub length: f64,
    /// The armature node a skinned mesh is moved under, and its bind matrix there.
    pub skin_armature: Option<usize>,
}

pub(crate) struct Tree {
    pub nodes: Vec<Node>,
    pub global: DMat4,
    /// `bake_space_transform`: the scene matrix goes into mesh data and is taken off the objects again.
    pub bake: bool,
}

/// Cameras look down -Z in Blender and +X in FBX; lights shine down -Z in Blender and -Y in FBX.
pub(crate) fn fix(kind: Kind) -> DMat4 {
    match kind {
        Kind::Camera => DMat4::from_rotation_y(-std::f64::consts::FRAC_PI_2),
        Kind::Light => DMat4::from_rotation_x(-std::f64::consts::FRAC_PI_2),
        _ => DMat4::IDENTITY,
    }
}

pub(crate) fn matrix(m: &ufbx::Matrix) -> DMat4 {
    let c = |x: f64, y: f64, z: f64, w: f64| xen_core::glam::DVec4::new(x, y, z, w);
    let out = DMat4::from_cols(c(m.m00, m.m10, m.m20, 0.0), c(m.m01, m.m11, m.m21, 0.0), c(m.m02, m.m12, m.m22, 0.0), c(m.m03, m.m13, m.m23, 1.0));
    if out.is_finite() { out } else { DMat4::IDENTITY }
}

impl Tree {
    pub fn build(scene: &ufbx::Scene, opt: &FbxImport) -> Result<Self> {
        let count = scene.nodes.len();
        if count == 0 { return Err(XenError::invalid("the FBX file has no nodes")); }
        let mut nodes: Vec<Node> = Vec::with_capacity(count + 4);
        for n in &scene.nodes {
            let kind = if n.is_root { Kind::Root } else {
                match n.attrib_type {
                    ufbx::ElementType::Mesh => Kind::Mesh,
                    ufbx::ElementType::Light => Kind::Light,
                    ufbx::ElementType::Camera => Kind::Camera,
                    // Blender does not count "Root" skeleton nodes as bones: such a node becomes the armature.
                    ufbx::ElementType::Bone if !n.bone.as_ref().is_some_and(|b| b.is_root) => Kind::Bone,
                    _ => Kind::Null,
                }
            };
            let p = &n.element.props;
            let xform = if n.is_root { Xform::identity() } else { Xform::read(p, opt.use_prepost_rot) };
            let z = DVec3::ZERO;
            let (gt, gr, gs) = (prop_vec3(p, "GeometricTranslation", z), prop_vec3(p, "GeometricRotation", z), prop_vec3(p, "GeometricScaling", DVec3::ONE));
            let geom = (gt != z || gr != z || gs != DVec3::ONE).then(|| DMat4::from_translation(gt) * rot(gr, RotationMode::Xyz) * DMat4::from_scale(gs));
            let local = xform.matrix();
            if !local.is_finite() { return Err(XenError::invalid(format!("node '{}' has a transform that is not finite", &*n.element.name))); }
            nodes.push(Node {
                src: Some(n.element.typed_id as usize), name: n.element.name.to_string(), parent: n.parent.as_ref().map(|p| p.element.typed_id as usize).unwrap_or(0),
                children: n.children.iter().map(|c| c.element.typed_id as usize).collect(), kind, xform, local, geom, bind: DMat4::IDENTITY,
                is_armature: false, ignore: false, correction: DMat4::IDENTITY, hang: DMat4::IDENTITY, length: 0.0, skin_armature: None,
            });
        }
        let mut tree = Self { nodes, global: global_matrix(scene, opt), bake: opt.bake_space_transform };
        tree.find_bones(scene);
        tree.bind_matrices(scene);
        tree.find_armatures();
        for i in 0..tree.nodes.len() {
            tree.nodes[i].ignore = opt.ignore_leaf_bones && tree.is_leaf_bone(i);
        }
        Ok(tree)
    }

    /// A bone ending a chain: no children, and the only child of its parent bone.
    pub fn is_leaf_bone(&self, i: usize) -> bool {
        let n = &self.nodes[i];
        let p = &self.nodes[n.parent];
        n.kind == Kind::Bone && n.children.is_empty() && p.kind == Kind::Bone && p.children.len() == 1
    }

    /// Blender only imports models connected to the scene; ufbx would hang the others (MotionBuilder's
    /// producer cameras, for one) from the root.
    pub fn drop_unconnected(&mut self, scene: &ufbx::Scene) {
        let loose: Vec<usize> = self.nodes[0].children.iter().copied().filter(|&c| {
            let Some(src) = self.nodes[c].src else { return false };
            let links = &scene.nodes[src].element.connections_src;
            !links.iter().any(|l| l.src_prop.is_empty() && l.dst_prop.is_empty())
        }).collect();
        self.nodes[0].children.retain(|c| !loose.contains(c));
    }

    /// Nodes in an order where parents come first.
    pub fn order(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            out.push(i);
            stack.extend(self.nodes[i].children.iter().rev());
        }
        out
    }

    /// Nodes that deform a skin are bones too, as are the nodes between two bones.
    fn find_bones(&mut self, scene: &ufbx::Scene) {
        for c in &scene.skin_clusters {
            if let Some(b) = c.bone_node.as_ref().filter(|_| !c.vertices.is_empty()) {
                let i = b.element.typed_id as usize;
                if self.nodes[i].kind == Kind::Null { self.nodes[i].kind = Kind::Bone; }
            }
        }
        let bones: Vec<usize> = (0..self.nodes.len()).filter(|&i| self.nodes[i].kind == Kind::Bone).collect();
        for i in bones {
            let mut chain = vec![];
            let mut p = self.nodes[i].parent;
            while p != 0 && self.nodes[p].kind == Kind::Null { chain.push(p); p = self.nodes[p].parent; }
            if self.nodes[p].kind == Kind::Bone { for c in chain { self.nodes[c].kind = Kind::Bone; } }
        }
    }

    fn bind_matrices(&mut self, scene: &ufbx::Scene) {
        let mut set: Vec<Option<DMat4>> = vec![None; self.nodes.len()];
        for pose in &scene.poses {
            if !pose.is_bind_pose { continue; }
            for bp in pose.bone_poses.iter() { set[bp.bone_node.element.typed_id as usize] = Some(matrix(&bp.bone_to_world)); }
        }
        for c in &scene.skin_clusters {
            if let Some(b) = &c.bone_node { set[b.element.typed_id as usize] = Some(matrix(&c.bind_to_world)); }
        }
        for i in self.order() {
            let n = &self.nodes[i];
            self.nodes[i].bind = set[i].unwrap_or_else(|| if i == 0 { DMat4::IDENTITY } else { self.nodes[n.parent].bind * n.local });
        }
    }

    /// The parent of each topmost bone is an armature: the node itself when it is an empty, else a new one under it.
    fn find_armatures(&mut self) {
        let mut seen = HashSet::new();
        for i in self.order() {
            if !seen.insert(i) || self.nodes[i].kind == Kind::Bone { continue; }
            let bones: Vec<usize> = self.nodes[i].children.iter().copied().filter(|&c| self.nodes[c].kind == Kind::Bone).collect();
            if bones.is_empty() { continue; }
            if self.nodes[i].kind == Kind::Null && i != 0 { self.nodes[i].is_armature = true; continue; }
            let id = self.nodes.len();
            let bind = self.nodes[i].bind;
            self.nodes.push(Node {
                src: None, name: "Armature".into(), parent: i, children: bones.clone(), kind: Kind::Null, xform: Xform::identity(), local: DMat4::IDENTITY,
                geom: None, bind, is_armature: true, ignore: false, correction: DMat4::IDENTITY, hang: DMat4::IDENTITY, length: 0.0, skin_armature: None,
            });
            for &b in &bones { self.nodes[b].parent = id; }
            self.nodes[i].children.retain(|c| !bones.contains(c));
            self.nodes[i].children.push(id);
        }
    }

    /// The armature node a bone belongs to.
    pub fn armature_of(&self, mut i: usize) -> Option<usize> {
        while i != 0 {
            if self.nodes[i].is_armature { return Some(i); }
            i = self.nodes[i].parent;
        }
        None
    }

    /// The object matrix a node gets for the node-local matrix `local`.
    pub fn object_matrix(&self, i: usize, local: DMat4) -> DMat4 {
        let n = &self.nodes[i];
        let p = &self.nodes[n.parent];
        let mut m = local * fix(n.kind);
        if p.kind == Kind::Bone {
            // Blender hangs children of a bone from its tail.
            m = DMat4::from_translation(DVec3::new(0.0, -p.length, 0.0)) * math::inverse(&p.hang) * m;
        } else {
            if let Some(g) = p.geom { m = math::inverse(&g) * m; }
            m = math::inverse(&fix(p.kind)) * m;
            // Baked, every parent that had the scene matrix taken off puts it back for its children.
            let data_parent = !p.is_armature && !matches!(p.kind, Kind::Camera | Kind::Light);
            if n.parent == 0 || (self.bake && data_parent) { m = self.global * m; }
        }
        if let Some(g) = n.geom { m *= g; }
        m * self.unbake(i)
    }

    /// The inverse scene matrix for objects whose data carries it instead; armatures keep theirs.
    pub fn unbake(&self, i: usize) -> DMat4 {
        let n = &self.nodes[i];
        if self.bake && !n.is_armature && !matches!(n.kind, Kind::Camera | Kind::Light) { math::inverse(&self.global) } else { DMat4::IDENTITY }
    }
}
