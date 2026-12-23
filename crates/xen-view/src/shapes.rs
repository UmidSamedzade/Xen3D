//! What the window draws in the 3D view beside meshes: bones, empties, lights, cameras, curves, and the parts of a mesh in edit mode.
use crate::host::{Look, Mode, Session};
use std::collections::{HashMap, HashSet};
use xen_core::*;
use xen_gpu::preview::{Marks, Shape};

type C = [u8; 4];
pub const DARK: C = [14, 15, 18, 255];
pub const ORANGE: C = [255, 140, 26, 255];
pub const LIGHT: C = [255, 190, 110, 255];
const CYAN: C = [92, 200, 255, 255];
const PALE: C = [190, 236, 255, 255];
const PLAIN: C = [172, 175, 180, 255];

/// A bone as it is drawn, for clicks.
#[derive(Clone, Debug)]
pub struct BoneShape { pub object: Id<Object>, pub arm: Id<Armature>, pub name: String, pub head: Vec3, pub tail: Vec3, /// Half its thickness in metres; 0: a line.
    pub wide: f32, /// The lines of a custom shape, which then count instead of the bone.
    pub lines: Vec<[Vec3; 2]>, pub front: bool }
#[derive(Default)]
pub struct Shapes { pub marks: Marks, /// Lines that a click on an object may hit.
    pub lines: Vec<(Id<Object>, [Vec3; 2])>, pub bones: Vec<BoneShape>, pub names: Vec<(Vec3, String, bool)> }
/// What to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Show { pub bones: bool, pub bones_front: bool, pub extras: bool, pub relations: bool, pub paths: bool, pub names: bool, pub origins: bool, pub cursor: bool, pub wire: bool, pub normals: bool, pub xray: bool, /// Metres a pixel covers where the person looks, for things of a fixed size.
    pub pixel: f32 }

fn put(m: &mut Marks, front: bool, width: f32, a: Vec3, b: Vec3, c: C) { m.layer(Shape::Lines(width), front, 1.0).extend([(a, c), (b, c)]); }
fn mixed(a: C, b: C, t: f32) -> C { std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as u8) }

/// Colours for the bone palettes THEME01 to THEME20: hue, saturation, value.
fn palette(n: usize) -> C {
    const P: [(f32, f32, f32); 20] = [(0.0, 0.85, 0.80), (0.07, 0.90, 0.92), (0.33, 0.75, 0.65), (0.60, 0.85, 0.75), (0.94, 0.65, 0.85), (0.80, 0.60, 0.70), (0.48, 0.70, 0.70), (0.56, 0.35, 0.72), (0.14, 0.85, 0.92), (0.08, 0.20, 0.45), (0.76, 0.65, 0.60), (0.27, 0.60, 0.70), (0.55, 0.15, 0.80), (0.05, 0.55, 0.55), (0.40, 0.45, 0.35), (0.0, 0.0, 0.50), (0.90, 0.45, 0.95), (0.20, 0.70, 0.80), (0.66, 0.50, 0.95), (0.0, 0.0, 0.88)];
    let (h, s, v) = P[n.min(19)]; let k = |o: f32| { let x = (((h * 6.0 + o) % 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0); ((1.0 - s + s * x) * v * 255.0) as u8 }; [k(0.0), k(4.0), k(2.0), 255]
}
/// Normal, selected and active colour of a bone, if it has its own.
fn colors(p: &PropBag) -> Option<[C; 3]> {
    let c = p.get("color_palette").and_then(|v| v.as_str())?; let own = |k: &str| p.get(k).and_then(|v| v.as_floats()).map(|f| [0, 1, 2, 3].map(|i| if i == 3 { 255 } else { (f.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0) as u8 })).unwrap_or(DARK);
    if c == "CUSTOM" { return Some([own("color_normal"), own("color_select"), own("color_active")]); } let n: usize = c.strip_prefix("THEME")?.parse().ok()?; let b = palette(n.max(1) - 1); Some([b, mixed(b, [255; 4], 0.45), mixed(b, [255; 4], 0.75)])
}
/// The bone collections that show, or None when nothing was said about them. A collection: name, own flags, children.
pub fn collections(a: &Armature) -> Vec<(String, bool, bool, usize)> {
    fn walk(v: &serde_json::Value, up: bool, depth: usize, out: &mut Vec<(String, bool, bool, usize)>) {
        for c in v.as_array().into_iter().flatten() { let (n, on, solo) = match c.as_str() { Some(s) => (s.to_string(), true, false), None => (c["n"].as_str().unwrap_or("").to_string(), c["v"] != false, c["s"] == true) }; out.push((n, on && up, solo, depth)); walk(&c["k"], up && on, depth + 1, out); }
    }
    let mut out = vec![]; match a.custom.get("_xen:collections").and_then(|v| v.as_str()).and_then(|s| serde_json::from_str(s).ok()) {
        Some(v) => walk(&v, true, 0, &mut out),
        None => { let mut n: Vec<&String> = a.bones.iter().flat_map(|b| &b.collections).collect(); n.sort(); n.dedup(); out.extend(n.into_iter().map(|n| (n.clone(), true, false, 0))); }
    } out
}
/// Whether a bone shows: neither hidden itself nor by its collections.
pub fn visible_bones(o: &Object, a: &Armature) -> HashSet<String> {
    let c = collections(a); let solo = c.iter().any(|c| c.2); let on: HashSet<&str> = c.iter().filter(|c| if solo { c.2 } else { c.1 }).map(|c| c.0.as_str()).collect();
    a.bones.iter().filter(|b| !b.props.bool("hide") && !o.pose.get(&b.name).is_some_and(|p| p.props.bool("hide")) && (b.collections.is_empty() && !solo || b.collections.iter().any(|c| on.contains(c.as_str())))).map(|b| b.name.clone()).collect()
}

const OCTA: [[f32; 3]; 6] = [[0.0, 0.0, 0.0], [0.1, 0.1, 0.1], [0.1, 0.1, -0.1], [-0.1, 0.1, -0.1], [-0.1, 0.1, 0.1], [0.0, 1.0, 0.0]];
const OCTA_FACES: [[usize; 3]; 8] = [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1], [5, 2, 1], [5, 3, 2], [5, 4, 3], [5, 1, 4]];
const OCTA_EDGES: [[usize; 2]; 12] = [[0, 1], [0, 2], [0, 3], [0, 4], [1, 2], [2, 3], [3, 4], [4, 1], [5, 1], [5, 2], [5, 3], [5, 4]];
/// A ball of 32 triangles.
fn ball(m: &mut Marks, front: bool, at: Vec3, r: f32, c: C) {
    let l = m.layer(Shape::Lit, front, 0.0); for s in 0..8 { let k = |i: usize| if s >> i & 1 == 0 { 1.0 } else { -1.0 }; let (x, y, z) = (Vec3::X * k(0), Vec3::Y * k(1), Vec3::Z * k(2)); let (a, b, d) = ((x + y).normalize(), (y + z).normalize(), (z + x).normalize()); for t in [[x, a, d], [y, b, a], [z, d, b], [a, b, d]] { l.extend(t.map(|p| (at + p * r, c))); } }
}
fn ring(at: Vec3, x: Vec3, y: Vec3, n: usize) -> impl Iterator<Item = [Vec3; 2]> { let p = move |i: usize| { let a = i as f32 / n as f32 * std::f32::consts::TAU; at + x * a.cos() + y * a.sin() }; (0..n).map(move |i| [p(i), p(i + 1)]) }

fn bones(look: &Look, s: &Session, id: Id<Object>, o: &Object, arm: Id<Armature>, show: &Show, out: &mut Shapes) {
    let Some(a) = look.doc.armatures.get(arm) else { return }; let w = look.world(id); let active = s.active == Some(id); let mode = if active { s.mode } else { Mode::Object }; let on = visible_bones(o, a); let front = o.props.bool("show_in_front") || show.bones_front || show.xray;
    let kind = a.props.str("display_type").to_string(); let chosen_object = s.selected.contains(&id); let pose = look.pose.get(&id); let (own_colors, own_shapes) = (a.props.get("show_bone_colors").is_none_or(|v| v.as_bool() != Some(false)), a.props.get("show_bone_custom_shapes").is_none_or(|v| v.as_bool() != Some(false)));
    let matrix = |b: &Bone| -> Mat4 { let rest = || xen_anim::bone_rest_matrix(b); w * match pose { Some(p) if mode != Mode::Edit => p.get(&b.name).copied().unwrap_or_else(rest), _ => rest() } }; let now = s.active_bone.get(&arm);
    for b in &a.bones {
        if !on.contains(&b.name) { continue; }
        let m = matrix(b); let len = b.head.distance(b.tail).max(1e-6); let (head, tail) = (m.w_axis.truncate(), m.transform_point3(Vec3::Y * len)); let flags = s.bone(arm, &b.name); let sel = flags & 1 != 0; let act = now == Some(&b.name) && active; let pb = o.pose.get(&b.name);
        let tint = own_colors.then(|| pb.and_then(|p| colors(&p.props)).or_else(|| colors(&b.props))).flatten();
        let edge = match mode { Mode::Pose => match (&tint, sel, act) { (Some(t), true, true) => t[2], (Some(t), true, false) => t[1], (Some(t), false, _) => t[0], (None, true, true) => PALE, (None, true, false) => CYAN, _ => DARK }, Mode::Edit => if sel { if act { LIGHT } else { ORANGE } } else { DARK }, _ => if chosen_object { if active { LIGHT } else { ORANGE } } else { tint.map_or(DARK, |t| t[0]) } };
        let fill = match mode { Mode::Pose => if sel { mixed(tint.map_or(PLAIN, |t| t[0]), edge, 0.35) } else { tint.map_or(PLAIN, |t| mixed(PLAIN, t[0], 0.6)) }, Mode::Edit => if sel { mixed(PLAIN, ORANGE, 0.45) } else { PLAIN }, _ => tint.map_or(PLAIN, |t| mixed(PLAIN, t[0], 0.6)) }; let thick = if sel && mode != Mode::Object { 2.0 } else { 1.3 };
        let mut shape = BoneShape { object: id, arm, name: b.name.clone(), head, tail, wide: 0.0, lines: vec![], front }; let marks = &mut out.marks;
        // Lines from a bone to the one it hangs from without touching it.
        if show.relations && !b.use_connect && let Some(p) = b.parent.as_ref().filter(|p| on.contains(*p)).and_then(|p| a.bone(p)) {
            let end = matrix(p).transform_point3(Vec3::Y * p.head.distance(p.tail)); let n = ((head - end).length() / (show.pixel * 7.0)).clamp(1.0, 60.0) as usize; for k in 0..n { let t = |x: f32| end.lerp(head, (k as f32 + x) / n as f32); put(marks, front, 1.0, t(0.0), t(0.5), [90, 92, 98, 200]); }
        }
        let custom = pb.filter(|_| own_shapes && mode != Mode::Edit).and_then(|p| Some((p, p.props.object("custom_shape")?))).and_then(|(p, c)| match look.doc.objects.get(c)?.data { ObjectData::Mesh(k) => Some((p, look.doc.mesh(k)?.clone())), _ => None });
        if let Some((p, mesh)) = custom {
            let at = p.props.str("custom_shape_transform"); let base = if at.is_empty() { m } else { a.bone(at).map_or(m, &matrix) }; let size = if p.props.get("use_custom_shape_bone_size").is_none_or(|v| v.as_bool() != Some(false)) { len } else { 1.0 };
            let (t, r, k) = (Vec3::from(p.props.floats::<3>("custom_shape_translation")), Vec3::from(p.props.floats::<3>("custom_shape_rotation_euler")), Vec3::from(p.props.floats::<3>("custom_shape_scale_xyz")));
            let x = base * Mat4::from_translation(t) * Mat4::from_quat(RotationMode::Xyz.euler_quat(r)) * Mat4::from_scale(k * size); let q: Vec<Vec3> = mesh.positions.iter().map(|v| x.transform_point3(*v)).collect();
            let width = p.props.f32("custom_shape_wire_width").clamp(1.0, 8.0) * if sel { 1.6 } else { 1.2 }; let wire = mesh.faces_len() == 0 || b.props.bool("show_wire"); let c = if mode == Mode::Pose || chosen_object { if edge == DARK { [60, 63, 70, 255] } else { edge } } else { tint.map_or([60, 63, 70, 255], |t| t[0]) };
            if !wire { let l = marks.layer(Shape::Lit, front, 0.0); for t in mesh.loop_tris() { l.extend(t.corners.map(|c| (q[mesh.corner_vert[c as usize] as usize], fill))); } }
            for e in &mesh.edges { let s = [q[e[0] as usize], q[e[1] as usize]]; if wire || sel { put(marks, front, width, s[0], s[1], c); } shape.lines.push(s); }
        } else { match kind.as_str() {
            "STICK" => { shape.wide = 0.0; let c = if edge == DARK { fill } else { edge }; put(marks, front, 6.0, head, tail, DARK); put(marks, front, 3.6, head, tail, c); for p in [head, tail] { marks.layer(Shape::Discs(9.0), front, 2.0).push((p, DARK)); marks.layer(Shape::Discs(6.5), front, 2.5).push((p, c)); } }
            "WIRE" => { put(marks, front, thick, head, tail, if edge == DARK { fill } else { edge }); }
            "BBONE" => {
                let bend = pose.and_then(|p| p.bends.get(&b.name)).filter(|_| mode != Mode::Edit); let (x, z) = (b.props.f32("bbone_x"), b.props.f32("bbone_z")); shape.wide = x.max(z);
                let ends: Vec<Mat4> = match bend { Some(k) => k.pose.iter().map(|q| m * q.as_mat4()).collect(), None => vec![m, m * Mat4::from_translation(Vec3::Y * len)] };
                let ringed: Vec<[Vec3; 4]> = ends.iter().map(|e| [(x, z), (x, -z), (-x, -z), (-x, z)].map(|(x, z)| e.transform_point3(Vec3::new(x, 0.0, z)))).collect(); let l = marks.layer(Shape::Lit, front, 0.0); let mut quad = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| l.extend([a, b, c, a, c, d].map(|p| (p, fill)));
                for r in ringed.windows(2) { for i in 0..4 { let j = (i + 1) % 4; quad(r[0][i], r[0][j], r[1][j], r[1][i]); } } if let (Some(a), Some(z)) = (ringed.first(), ringed.last()) { quad(a[0], a[1], a[2], a[3]); quad(z[0], z[1], z[2], z[3]); for r in [a, z] { for i in 0..4 { put(marks, front, thick, r[i], r[(i + 1) % 4], edge); } } }
                for r in ringed.windows(2) { for i in 0..4 { put(marks, front, thick, r[0][i], r[1][i], edge); } }
            }
            "ENVELOPE" => {
                let k = m.to_scale_rotation_translation().0.x; let (r0, r1) = (b.head_radius * k, b.tail_radius * k); shape.wide = r0.max(r1); ball(marks, front, head, r0, fill); ball(marks, front, tail, r1, fill); let (x, z) = (m.x_axis.truncate().normalize_or(Vec3::X), m.z_axis.truncate().normalize_or(Vec3::Z));
                let p = |i: usize, at: Vec3, r: f32| { let a = i as f32 * 0.7853982; at + (x * a.cos() + z * a.sin()) * r }; let l = marks.layer(Shape::Lit, front, 0.0); for i in 0..8 { l.extend([p(i, head, r0), p(i + 1, head, r0), p(i + 1, tail, r1), p(i, head, r0), p(i + 1, tail, r1), p(i, tail, r1)].map(|q| (q, fill))); }
                for (at, r) in [(head, r0), (tail, r1)] { for q in ring(at, x * r, z * r, 16) { put(marks, front, thick, q[0], q[1], edge); } } for i in [0, 4] { put(marks, front, thick, p(i, head, r0), p(i, tail, r1), edge); }
            }
            _ => {
                shape.wide = len * 0.1; let q = OCTA.map(|v| m.transform_point3(Vec3::from(v) * len)); let l = marks.layer(Shape::Lit, front, 0.0); for f in OCTA_FACES { l.extend(f.map(|i| (q[i], fill))); } for e in OCTA_EDGES { put(marks, front, thick, q[e[0]], q[e[1]], edge); }
                let r = len * 0.05 * m.y_axis.truncate().length(); let end = |bit: u8| if mode == Mode::Edit && flags & bit != 0 { ORANGE } else { fill }; if !b.use_connect || b.parent.as_ref().is_none_or(|p| !on.contains(p)) { ball(marks, front, head, r, end(2)); } ball(marks, front, tail, r, end(4));
            }
        } }
        if mode == Mode::Edit && matches!(kind.as_str(), "STICK" | "WIRE") { for (p, bit) in [(head, 2), (tail, 4)] { if flags & bit != 0 { out.marks.layer(Shape::Discs(8.0), front, 3.0).push((p, ORANGE)); } } }
        if a.props.bool("show_axes") { for (i, c) in [[230, 70, 80, 255], [130, 200, 60, 255], [70, 140, 240, 255]].into_iter().enumerate() { put(&mut out.marks, true, 1.4, tail, tail + m.transform_vector3(Vec3::AXES[i]).normalize_or_zero() * len * 0.2, c); } }
        if a.props.bool("show_names") { out.names.push((head.lerp(tail, 0.5), b.name.clone(), sel)); }
        out.bones.push(shape);
    }
}

/// The lines that stand for a camera, a light, an empty or a curve, in its own space.
fn stand_in(look: &Look, o: &Object, id: Id<Object>, pixel: f32) -> Vec<[Vec3; 2]> {
    let mut v = vec![]; let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    match o.data {
        ObjectData::Empty => {
            let s = o.props.get("empty_display_size").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32; let arrow = |a: Vec3, side: Vec3| vec![[Vec3::ZERO, a * s], [a * s, (a * 0.85 + side * 0.06) * s], [a * s, (a * 0.85 - side * 0.06) * s]];
            match o.props.str("empty_display_type") {
                "ARROWS" => { v.extend(arrow(x, y)); v.extend(arrow(y, x)); v.extend(arrow(z, x)); } "SINGLE_ARROW" => { v.extend(arrow(z, x)); v.extend(arrow(z, y)); }
                "CIRCLE" => v.extend(ring(Vec3::ZERO, x * s, z * s, 32)), "SPHERE" => for (a, b) in [(x, y), (y, z), (z, x)] { v.extend(ring(Vec3::ZERO, a * s, b * s, 32)); },
                "CUBE" => for i in 0..8usize { for k in 0..3 { if i >> k & 1 == 0 { let p = |i: usize| Vec3::new((i & 1) as f32 * 2.0 - 1.0, (i & 2) as f32 - 1.0, (i & 4) as f32 / 2.0 - 1.0) * s; v.push([p(i), p(i | 1 << k)]); } } },
                "CONE" => { v.extend(ring(Vec3::ZERO, x * s, z * s, 32)); for d in [x, -x, z, -z] { v.push([d * s, y * 2.0 * s]); } } _ => v.extend([x, y, z].map(|a| [-a * s, a * s])),
            }
        }
        ObjectData::Camera(c) => if let Some(c) = look.doc.cameras.get(c) {
            let r = look.doc.scene.get("RenderSettings"); let aspect = (r.i32("resolution_y").max(1) as f32 / r.i32("resolution_x").max(1) as f32).clamp(0.05, 20.0); let ortho = c.props.str("type") == "ORTHO"; let s = c.props.get("display_size").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32; let full = if ortho { c.props.f32("ortho_scale") } else { c.props.f32("sensor_width") / c.props.f32("lens").max(1e-3) }; let d = if ortho { s } else { s * 0.5 / full.max(0.05) * 1.0 };
            let (w, h) = if ortho { (full, full) } else { (full * d, full * d) }; let (w, h) = (w * 0.5 / aspect.max(1.0), h * 0.5 * aspect.min(1.0)); let far = Vec3::new(0.0, 0.0, -d); let q = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(a, b)| Vec3::new(a, b, 0.0) + far); for i in 0..4 { v.push([q[i], q[(i + 1) % 4]]); v.push([if ortho { q[i] - far } else { Vec3::ZERO }, q[i]]); }
            let t = [Vec3::new(-w * 0.7, h * 1.1, -d), Vec3::new(w * 0.7, h * 1.1, -d), Vec3::new(0.0, h * 1.8, -d)]; for i in 0..3 { v.push([t[i], t[(i + 1) % 3]]); }
        },
        ObjectData::Light(l) => if let Some(l) = look.doc.lights.get(l) {
            let k = look.world(id).to_scale_rotation_translation().0.abs().max_element().max(1e-6); let s = pixel * 11.0 / k; let f = |n: &str| l.props.f32(n);
            for (a, b) in [(x, y), (y, z), (z, x)] { v.extend(ring(Vec3::ZERO, a * s, b * s, 20)); }
            match l.kind.as_str() {
                "SUN" => { v.push([Vec3::ZERO, -z * s * 9.0]); for i in 0..8 { let a = i as f32 * 0.7853982; let d = x * a.cos() + y * a.sin(); v.push([d * s * 1.5, d * s * 2.3]); } }
                "SPOT" => { let h = (f("spot_size") * 0.5).min(1.55); let d = pixel * 90.0 / k; let r = d * h.tan().min(20.0); v.extend(ring(-z * d, x * r, y * r, 32)); for q in [x, -x, y, -y] { v.push([Vec3::ZERO, -z * d + q * r]); } }
                "AREA" => { let (sx, sy) = (f("size") * 0.5, if matches!(l.props.str("shape"), "RECTANGLE" | "ELLIPSE") { f("size_y") } else { f("size") } * 0.5); if matches!(l.props.str("shape"), "DISK" | "ELLIPSE") { v.extend(ring(Vec3::ZERO, x * sx, y * sy, 32)); } else { let q = [(-sx, -sy), (sx, -sy), (sx, sy), (-sx, sy)].map(|(a, b)| Vec3::new(a, b, 0.0)); for i in 0..4 { v.push([q[i], q[(i + 1) % 4]]); } } v.push([Vec3::ZERO, -z * s * 6.0]); }
                _ => { let r = f("shadow_soft_size"); if r > s { v.extend(ring(Vec3::ZERO, x * r, y * r, 32)); v.extend(ring(Vec3::ZERO, y * r, z * r, 32)); } }
            }
        },
        ObjectData::Curve(c) => if let Some(c) = look.doc.curves.get(c).filter(|c| c.kind == "CURVE") {
            for s in &c.splines {
                let n = s.points.len(); if n == 0 { continue; } let segs = if s.cyclic { n } else { n - 1 };
                for i in 0..segs { let (a, b) = (&s.points[i], &s.points[(i + 1) % n]); if s.kind == "BEZIER" { let at = |t: f32| { let u = 1.0 - t; a.co * u * u * u + a.handle_right * 3.0 * u * u * t + b.handle_left * 3.0 * u * t * t + b.co * t * t * t }; for k in 0..12 { v.push([at(k as f32 / 12.0), at((k + 1) as f32 / 12.0)]); } } else { v.push([a.co, b.co]); } }
            }
        },
        ObjectData::Block(b) => if let Some(b) = look.doc.blocks.get(b) && let block::BlockData::Lattice(l) = &b.data {
            let [u, w, t] = l.dims.map(|d| d as usize); let p = |i: usize, j: usize, k: usize| l.points.get(i + u * (j + w * k)).copied().unwrap_or(Vec3::ZERO);
            for k in 0..t { for j in 0..w { for i in 0..u { if i + 1 < u { v.push([p(i, j, k), p(i + 1, j, k)]); } if j + 1 < w { v.push([p(i, j, k), p(i, j + 1, k)]); } if k + 1 < t { v.push([p(i, j, k), p(i, j, k + 1)]); } } } }
        },
        _ => {}
    } v
}

/// Vertices, edges and faces of a mesh in edit mode. `kinds`: which of them a click chooses.
fn cage(m: &Mesh, w: &Mat4, kinds: [bool; 3], show: &Show, out: &mut Marks) {
    let on = |k: usize, d| m.bools([".select_vert", ".select_edge", ".select_poly"][k], d); let hid = |n: &str, d| m.bools(n, d); let (sv, se, sf) = (on(0, Domain::Point), on(1, Domain::Edge), on(2, Domain::Face)); let (hv, he, hf) = (hid(".hide_vert", Domain::Point), hid(".hide_edge", Domain::Edge), hid(".hide_poly", Domain::Face));
    let is = |b: Option<&[bool]>, i: usize| b.is_some_and(|b| b[i]); let p: Vec<Vec3> = m.positions.iter().map(|p| w.transform_point3(*p)).collect(); let front = show.xray; let (seam, sharp) = (m.bools("uv_seam", Domain::Edge), m.bools("sharp_edge", Domain::Edge));
    if let Some(s) = sf && s.iter().any(|x| *x) { let l = out.layer(Shape::Faces, front, 0.6); for t in m.loop_tris() { if s[t.face as usize] && !is(hf, t.face as usize) { l.extend(t.corners.map(|c| (p[m.corner_vert[c as usize] as usize], [255, 150, 40, if kinds[2] { 90 } else { 55 }]))); } } }
    let plain = [12, 13, 16, 255]; let (mut thin, mut wide) = (vec![], vec![]);
    for (i, e) in m.edges.iter().enumerate() {
        if is(he, i) { continue; } let (a, b) = (e[0] as usize, e[1] as usize); let (pa, pb) = (p[a], p[b]);
        if is(se, i) { wide.extend([(pa, ORANGE), (pb, ORANGE)]); continue; }
        let base = if is(seam, i) { [235, 60, 40, 255] } else if is(sharp, i) { [40, 200, 230, 255] } else { plain };
        if kinds[0] && (is(sv, a) || is(sv, b)) { let mid = pa.lerp(pb, 0.5); let c = |s: bool| if s { ORANGE } else { base }; thin.extend([(pa, c(is(sv, a))), (mid, c(is(sv, a))), (mid, c(is(sv, b))), (pb, c(is(sv, b)))]); } else { thin.extend([(pa, base), (pb, base)]); }
    }
    out.layer(Shape::Lines(1.2), front, 2.5).extend(thin); out.layer(Shape::Lines(2.2), front, 3.0).extend(wide);
    if kinds[0] { let mut far = vec![]; let mut near = vec![]; for (i, q) in p.iter().enumerate() { if !is(hv, i) { if is(sv, i) { near.push((*q, ORANGE)); } else { far.push((*q, [8, 8, 10, 255])); } } } out.layer(Shape::Squares(4.5), front, 4.0).extend(far); out.layer(Shape::Squares(6.0), front, 5.0).extend(near); }
    if kinds[2] { let l: Vec<_> = (0..m.faces_len()).filter(|f| !is(hf, *f)).map(|f| (w.transform_point3(m.face_center(f)), if is(sf, f) { ORANGE } else { [10, 10, 12, 255] })).collect(); out.layer(Shape::Squares(4.0), front, 4.0).extend(l); }
    if show.normals { let k = show.pixel * 22.0; let n = Mat3::from_mat4(w.inverse().transpose()); let l = out.layer(Shape::Lines(1.0), front, 2.0); for f in 0..m.faces_len() { let c = w.transform_point3(m.face_center(f)); l.extend([(c, [70, 210, 220, 255]), (c + (n * m.face_normal(f)).normalize_or_zero() * k, [70, 210, 220, 255])]); } }
}

/// Everything but the meshes themselves. `paths`: motion paths that were worked out, in the world.
#[allow(clippy::too_many_arguments)]
pub fn build(look: &Look, s: &Session, scene: &EvalScene, shown: &HashSet<Id<Object>>, wired: &HashSet<Id<Object>>, kinds: [bool; 3], show: &Show, paths: &[Vec<Vec3>]) -> Shapes {
    let mut out = Shapes::default(); let doc = &look.doc; let chosen: HashSet<Id<Object>> = s.selected.iter().copied().collect(); let tone = |id: Id<Object>| if chosen.contains(&id) { if s.active == Some(id) { LIGHT } else { ORANGE } } else { [20, 21, 25, 255] };
    let meshes: HashMap<Id<Object>, &EvalInstance> = scene.instances.iter().map(|i| (i.object, i)).collect();
    for (id, o) in doc.objects.iter() {
        if !shown.contains(&id) { continue; } let w = look.world(id);
        if let ObjectData::Armature(a) = o.data { if show.bones || s.active == Some(id) && s.mode != Mode::Object { bones(look, s, id, o, a, show, &mut out); } continue; }
        if show.extras || matches!(o.data, ObjectData::Curve(_)) {
            let mut l = stand_in(look, o, id, show.pixel); if matches!(o.data, ObjectData::Curve(_)) && !s.edited.contains(&id) && meshes.get(&id).is_some_and(|i| i.mesh.faces_len() > 0) { l.clear(); }
            let c = tone(id); let k = if o.props.bool("show_in_front") || show.xray { out.marks.layer(Shape::Lines(1.6), true, 0.5) } else { out.marks.layer(Shape::Lines(1.6), false, 0.5) }; for q in l { let q = q.map(|p| w.transform_point3(p)); k.extend(q.map(|p| (p, c))); out.lines.push((id, q)); }
        }
        if wired.contains(&id) && let Some(i) = meshes.get(&id) {
            let c = tone(id); if o.props.str("display_type") == "BOUNDS" { if let Some((a, b)) = i.mesh.bounds() { let p = |k: usize| w.transform_point3(Vec3::new(if k & 1 == 0 { a.x } else { b.x }, if k & 2 == 0 { a.y } else { b.y }, if k & 4 == 0 { a.z } else { b.z })); for k in 0..8usize { for d in 0..3 { if k >> d & 1 == 0 { put(&mut out.marks, false, 1.4, p(k), p(k | 1 << d), c); out.lines.push((id, [p(k), p(k | 1 << d)])); } } } } }
            else { let q: Vec<Vec3> = i.mesh.positions.iter().map(|p| w.transform_point3(*p)).collect(); for e in &i.mesh.edges { let l = [q[e[0] as usize], q[e[1] as usize]]; put(&mut out.marks, false, 1.4, l[0], l[1], c); out.lines.push((id, l)); } }
        }
        if show.relations && let Some(p) = o.parent.filter(|p| shown.contains(p)) { let (a, b) = (look.world(p).w_axis.truncate(), w.w_axis.truncate()); let n = ((a - b).length() / (show.pixel * 8.0)).clamp(1.0, 40.0) as usize; for k in 0..n { let t = |x: f32| a.lerp(b, (k as f32 + x) / n as f32); put(&mut out.marks, false, 1.0, t(0.0), t(0.5), [80, 82, 88, 190]); } }
        if show.names { out.names.push((w.w_axis.truncate(), o.name.clone(), chosen.contains(&id))); }
        if show.origins && s.mode == Mode::Object && chosen.contains(&id) { out.marks.layer(Shape::Discs(8.0), true, 0.0).push((w.w_axis.truncate(), DARK)); out.marks.layer(Shape::Discs(5.5), true, 1.0).push((w.w_axis.truncate(), tone(id))); }
        if s.mode == Mode::Edit && s.edited.contains(&id) && let ObjectData::Mesh(k) = o.data && let Some(m) = doc.mesh(k) { cage(m, &w, kinds, show, &mut out.marks); }
        if s.mode == Mode::Edit && s.active == Some(id) && let ObjectData::Curve(c) = o.data && let Some(c) = doc.curves.get(c) { for sp in &c.splines { for p in sp.points.iter().filter(|p| p.flags & 8 == 0) {
            let q = |v: Vec3| w.transform_point3(v); let col = |bit: u8| if p.flags & bit != 0 { ORANGE } else { DARK }; if sp.kind == "BEZIER" { for (h, bit) in [(p.handle_left, 1u8), (p.handle_right, 4)] { put(&mut out.marks, true, 1.3, q(p.co), q(h), [190, 90, 120, 255]); out.marks.layer(Shape::Discs(6.0), true, 1.0).push((q(h), col(bit))); } } out.marks.layer(Shape::Squares(6.5), true, 2.0).push((q(p.co), col(2)));
        } } }
    }
    if show.paths { for p in paths { let l = out.marks.layer(Shape::Lines(1.6), true, 0.0); for q in p.windows(2) { l.extend([(q[0], [90, 170, 255, 220]), (q[1], [90, 170, 255, 220])]); } out.marks.layer(Shape::Discs(4.0), true, 0.5).extend(p.iter().map(|q| (*q, [235, 240, 250, 255]))); } }
    if show.cursor { let at = cursor(doc); let r = show.pixel * 9.0; let c = |i: usize| if i % 2 == 0 { [240, 70, 70, 255] } else { [250, 250, 250, 255] }; let mut k = vec![]; for (a, b) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] { k.extend(ring(at, a * r, b * r, 16).enumerate().flat_map(|(i, q)| q.map(|p| (p, c(i))))); } for a in Vec3::AXES { for s in [-1.0, 1.0] { k.extend([(at + a * r * 0.6 * s, DARK), (at + a * r * 1.9 * s, DARK)]); } } out.marks.layer(Shape::Lines(1.2), true, 0.0).extend(k); }
    out.marks.layers.retain(|l| !l.points.is_empty()); out
}
pub fn cursor(d: &Document) -> Vec3 { d.scene.custom.get("_xen:cursor").and_then(|v| v.as_str()).and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).and_then(|v| { let a = v["location"].as_array()?; Some(Vec3::new(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32)) }).unwrap_or(Vec3::ZERO) }
