//! Shape keys.
use xen_core::{Mesh, Vec3};

/// Positions with the shape keys at their stored values.
pub fn mix_shape_keys(m: &Mesh) -> Vec<Vec3> { match &m.shape_keys { Some(k) => mix_shape_keys_with(m, &k.keys.iter().map(|k| k.value).collect::<Vec<_>>(), k.eval_time), None => m.positions.clone() } }
/// The same with other values (animation, drivers). `eval_time` serves absolute keys.
pub fn mix_shape_keys_with(m: &Mesh, values: &[f32], eval_time: f32) -> Vec<Vec3> {
    let Some(s) = &m.shape_keys else { return m.positions.clone() }; let Some(first) = s.keys.first() else { return m.positions.clone() }; let n = first.positions.len();
    if !s.relative {
        // Absolute keys sit 10 frames apart, as Blender places new ones; between them positions run linearly.
        let last = s.keys.len() - 1; let t = (eval_time / 10.0).clamp(0.0, last as f32); let i = (t as usize).min(last.saturating_sub(1)); let f = t - i as f32;
        return if last == 0 { first.positions.clone() } else { s.keys[i].positions.iter().zip(&s.keys[i + 1].positions).map(|(a, b)| a.lerp(*b, f)).collect() };
    }
    let mut o = first.positions.clone();
    for (i, k) in s.keys.iter().enumerate().skip(1) {
        let v = values.get(i).copied().unwrap_or(k.value); if k.mute || v == 0.0 || k.positions.len() != n { continue; } let base = &s.keys[k.relative_to.min(s.keys.len() - 1)].positions; if k.relative_to == i || base.len() != n { continue; }
        let group = if k.vertex_group.is_empty() { None } else { m.vertex_groups.iter().position(|g| *g == k.vertex_group).map(|g| g as u16) };
        for j in 0..n { let w = match group { Some(g) => m.weights.get(j).and_then(|w| w.iter().find(|x| x.0 == g)).map(|x| x.1).unwrap_or(0.0), None => 1.0 }; o[j] += (k.positions[j] - base[j]) * (v * w); }
    }
    o
}
