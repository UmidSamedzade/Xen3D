//! Adaptive subdivision: how finely a surface has to be cut for its edges to be about a pixel long. Where Cycles dices each patch on
//! its own, the whole mesh gets the level that its nearest, longest edges in the picture need.
use crate::{EvalOptions, world_matrix};
use glam::Vec3;
use xen_core::*;

/// Most faces a mesh is cut into.
const MOST: usize = 6_000_000;
/// The document with the levels of adaptive Subdivision modifiers filled in; None when there are none.
pub fn refine(doc: &Document, opt: &EvalOptions) -> Result<Option<Document>> {
    // It works only as the last modifier, as in Blender.
    let list: Vec<(Id<Object>, usize)> = doc.objects.iter().filter_map(|(id, o)| { let k = o.modifiers.iter().rposition(|m| m.show_render)?; let m = &o.modifiers[k]; (m.kind == "SUBSURF" && m.props.bool("use_adaptive_subdivision")).then_some((id, k)) }).collect(); let mut out = None;
    for (id, o) in doc.objects.iter() { for (k, m) in o.modifiers.iter().enumerate() { if m.kind == "SUBSURF" && m.props.bool("use_adaptive_subdivision") && let Some(o) = out.get_or_insert_with(|| doc.clone()).objects.get_mut(id) { o.modifiers[k].props.set_raw("use_adaptive_subdivision", false); } } }
    let Some(mut out) = out else { return Ok(None) }; if list.is_empty() || !opt.render || !doc.scene.get("RenderSettings").str("engine").contains("CYCLES") { return Ok(Some(out)); }
    let (r, c) = (doc.scene.get("RenderSettings"), doc.scene.get("CyclesRenderSettings")); let percent = r.f32("resolution_percentage") / 100.0; let (w, h) = (r.f32("resolution_x") * percent, r.f32("resolution_y") * percent); let deep = c.i32("max_subdivisions").clamp(0, 12); let (rate, off) = (c.f32("dicing_rate").max(0.1), c.f32("offscreen_dicing_scale").max(1.0));
    let eye = match c.object("dicing_camera").or(doc.scene.camera).and_then(|i| Some((i, doc.objects.get(i)?))) { Some((i, Object { data: ObjectData::Camera(k), .. })) => doc.cameras.get(*k).map(|k| Ok::<_, XenError>((world_matrix(doc, i, opt.frame)?.inverse(), k))).transpose()?, _ => None };
    for (id, k) in list {
        let Some(o) = doc.objects.get(id) else { continue }; let ObjectData::Mesh(m) = o.data else { continue }; let Some(m) = doc.meshes.get(m) else { continue }; let to = world_matrix(doc, id, opt.frame)?; let p: Vec<Vec3> = m.positions.iter().map(|p| to.transform_point3(*p)).collect(); let q = &o.modifiers[k].props; let mut worst = 0.0f32;
        for e in &m.edges {
            let (a, b) = (p[e[0] as usize], p[e[1] as usize]); let len = a.distance(b); if q.str("adaptive_space") == "OBJECT" { worst = worst.max(len / q.f32("adaptive_object_edge_length").max(1e-5)); continue; }
            let Some((view, cam)) = &eye else { worst = worst.max(len * 100.0); continue }; let px = q.f32("adaptive_pixel_size").max(0.01) * rate; let (u, v) = (view.transform_point3(a), view.transform_point3(b));
            let size = if cam.props.str("type") == "ORTHO" { w.max(h) / cam.props.f32("ortho_scale").max(1e-6) } else {
                let f = cam.props.f32("lens") / cam.props.f32("sensor_width").max(1e-3); let z = (-u.z).max(-v.z).max(cam.props.f32("clip_start")); let mid = (u + v) * 0.5; let near = (-u.z).min(-v.z).max(0.25 * z).max(1e-4); let half = (0.5 / f, 0.5 / f * h / w);
                let out = z <= 0.0 || (mid.x.abs() - len) / z > half.0 * w.max(h) / w || (mid.y.abs() - len) / z > half.0.max(half.1); w.max(h) * f / near / if out { off } else { 1.0 }
            };
            worst = worst.max(len * size / px);
        }
        let mut level = worst.max(1.0).log2().ceil().min(deep as f32) as i32; let corners = m.corner_vert.len(); while level > 0 && corners.saturating_mul(1usize << (2 * (level - 1))) > MOST { level -= 1; }
        if let Some(o) = out.objects.get_mut(id) { o.modifiers[k].props.set_raw("render_levels", PropValue::Int(level as i64)); }
    }
    Ok(Some(out))
}
