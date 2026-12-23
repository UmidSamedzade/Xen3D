//! Curves, text and hair.
use crate::{file::*, load::*, map};
use xen_core::*;

impl<'a> Loader<'a> {
    pub fn curve(&self, v: &View<'a>) -> Result<Curve> {
        // Whether it is a surface only the objects that use it say, or points in two directions.
        let surface = self.surfaces.contains(&v.id_name()) || v.list("nurb")?.iter().any(|n| n.int("pntsv") > 1);
        let name = v.id_name(); let what = format!("curve '{name}'"); let font = v.ptr("vfont") != 0; let schema = if font { "types/TextCurve" } else { "types/Curve" }; let mut props = PropBag::new(schema); self.fill(&mut props, v, &what);
        let fill = map::name_of(if props.str("dimensions") == "3D" { "parts/Fill3D" } else { "parts/Fill2D" }, "fill_mode", v.int("flag")); if schema::default_of(schema, "fill_mode").and_then(|d| d.as_str()) != Some(fill) { props.set_raw("fill_mode", fill); }
        for (f, k) in [("vfont", "font"), ("vfontb", "font_bold"), ("vfonti", "font_italic"), ("vfontbi", "font_bold_italic")] { if let Some(t) = v.to(f).filter(|_| font) { props.set_raw(k, t.str(if t.has("filepath") { "filepath" } else { "name" })); if t.ptr("packedfile") != 0 { self.note(format!("{what}: the font packed in the file is not imported, only its path")); } } }
        if font { if let Some(s) = v.array("strinfo", usize::try_from(v.int("len_wchar")).unwrap_or(0)).ok().filter(|s| s.iter().any(|c| c.int("flag") & 63 != 0 || c.f32("kern") != 0.0 || c.int("mat_nr") != 0)) { self.note(format!("{what}: body_format (style, material and kerning of single letters, {} letters) is not imported", s.len())); }
            let boxes = v.array("tb", usize::try_from(v.int("totbox")).unwrap_or(0))?; props.set_raw("text_boxes", PropValue::Floats(boxes.iter().flat_map(|b| ["x", "y", "w", "h"].map(|k| b.f32(k) as f64)).collect())); }
        if v.ptr("key") != 0 { self.note(format!("{what}: shape keys of curves are not imported")); }
        if let Some(p) = v.to("bevel_profile").filter(|_| props.str("bevel_mode") == "PROFILE") { props.set_raw("bevel_profile", PropValue::Curves(profile(&p)?)); }
        let mut splines = vec![];
        for n in v.list("nurb")? {
            let kind = map::name_of("parts/Spline", "type", n.int("type") & 7); if kind.is_empty() { self.note(format!("{what}: a spline of type {} is not imported", n.int("type"))); continue; }
            let count = usize::try_from(n.int("pntsu") * if surface { n.int("pntsv").max(1) } else { 1 }).map_err(|_| invalid(format!("{what} has a negative point count")))?;
            let points = if kind == "BEZIER" { n.array("bezt", count)?.iter().map(|b| { let c: [f32; 9] = b.floats("vec"); let h = |r| map::name_of("parts/BezierSplinePoint", "handle_left_type", r).to_string();
                SplinePoint { co: Vec3::new(c[3], c[4], c[5]), handle_left: Vec3::new(c[0], c[1], c[2]), handle_right: Vec3::new(c[6], c[7], c[8]), handle_left_type: h(b.int("h1")), handle_right_type: h(b.int("h2")), w: 1.0, radius: b.f32("radius"), tilt: b.f32("alfa"), flags: crate::anim::picked(b) | ((b.int("hide") != 0) as u8) << 3 } }).collect()
            } else { n.array("bp", count)?.iter().map(|b| { let c: [f32; 4] = b.floats("vec"); SplinePoint { flags: ((b.int("f1") & 1) as u8) << 1 | ((b.int("hide") != 0) as u8) << 3, ..point(Vec3::new(c[0], c[1], c[2]), c[3], b.f32("radius"), b.f32("alfa")) } }).collect() };
            let f = |k| map::flag(&n, "Spline", k); if n.int("tilt_interp") != 0 || n.int("radius_interp") != 0 { self.note(format!("{what}: tilt and radius interpolation of a spline is imported as linear")); }
            splines.push(Spline { kind: kind.into(), points, cyclic: f("use_cyclic_u"), order: n.int("orderu").max(0) as u32, use_endpoint: f("use_endpoint_u"), use_bezier: f("use_bezier_u"), resolution: n.int("resolu").max(0) as u32, smooth: f("use_smooth"), material_index: n.int("mat_nr").max(0) as u32, across: (surface).then(|| { let k = |k| n.int(k).max(0) as u32; Across { count: k("pntsv").max(1), cyclic: f("use_cyclic_v"), order: k("orderv"), use_endpoint: f("use_endpoint_v"), use_bezier: f("use_bezier_v"), resolution: k("resolv") } }) });
        }
        Ok(Curve { kind: if font { "FONT" } else if surface { "SURFACE" } else { "CURVE" }.into(), splines, materials: self.materials(v, "mat", usize::try_from(v.int("totcol")).unwrap_or(0))?, bevel_object: self.object_ref(v, "bevobj"), props, anim: self.anim(v, "", &what)?, custom: self.custom(v, "id.properties"), name })
    }
    /// Hair curves: one spline a strand. Other attributes become number lists in `props` under their names.
    pub fn hair(&self, v: &View<'a>) -> Result<Curve> {
        let name = v.id_name(); let what = format!("hair curves '{name}'"); let g = v.sub("geometry").ok_or_else(|| invalid(format!("{what} have no geometry")))?;
        let (np, nc) = (count(&g, "point_size")?, count(&g, "curve_size")?);
        let offsets: Vec<u32> = if nc == 0 { vec![0] } else { cast::<u32>(g.raw("curve_offsets").unwrap_or(&[]), nc + 1, &what)? };
        if offsets.windows(2).any(|w| w[0] > w[1]) || *offsets.last().unwrap_or(&0) as usize != np { return Err(invalid(format!("the strands of {what} do not match their points"))); }
        let mut props = PropBag::new("types/Curves"); let (mut pos, mut radius, mut kinds, mut cyclic) = (None, None, None, None);
        for (n, _, data) in self.attributes(&g, &["point_data", "curve_data"], &|d| match d { 0 => Some(np), 4 => Some(nc), _ => None }, &what)? {
            match (n.as_str(), data) {
                ("position", AttrData::Float3(p)) => pos = Some(p), ("radius", AttrData::Float(r)) => radius = Some(r), ("curve_type", AttrData::Int(k)) => kinds = Some(k), ("cyclic", AttrData::Bool(c)) => cyclic = Some(c),
                (_, data) => { let f = |x: &f32| *x as f64; let list = match data { AttrData::Float(v) => v.iter().map(f).collect(), AttrData::Int(v) => v.iter().map(|x| *x as f64).collect(), AttrData::Bool(v) => v.iter().map(|x| *x as u8 as f64).collect(), AttrData::Float2(v) => v.iter().flat_map(|x| x.to_array()).map(|x| x as f64).collect(), AttrData::Float3(v) => v.iter().flat_map(|x| x.to_array()).map(|x| x as f64).collect(), AttrData::Color(v) | AttrData::Quat(v) => v.iter().flatten().map(f).collect(), AttrData::ByteColor(v) => v.iter().flatten().map(|x| *x as f64).collect(), AttrData::Str(v) => { props.set_raw(&n, PropValue::Strs(v)); continue; } };
                    props.set_raw(&n, PropValue::Floats(list)); }
            }
        }
        let pos = pos.ok_or_else(|| invalid(format!("{what} have no positions")))?;
        if kinds.as_ref().is_some_and(|k| k.iter().any(|k| *k > 1)) { self.note(format!("{what}: Bezier or NURBS strands are imported through their control points as poly lines")); }
        if let Some(o) = self.object_ref(v, "surface") { props.set_raw("surface", DataRef::Object(o)); }
        if v.has("surface_uv_map") { props.set_raw("surface_uv_map", v.str("surface_uv_map")); }
        // Catmull-Rom strands (Blender's hair default) are drawn smooth; the renderer reads it from here.
        if let Some(k) = &kinds { props.set_raw("curve_type", PropValue::Floats(k.iter().map(|x| *x as f64).collect())); }
        self.spend(np, size_of::<SplinePoint>())?; self.spend(nc, size_of::<Spline>())?;
        let splines = offsets.windows(2).enumerate().map(|(i, w)| Spline { kind: "POLY".into(), points: (w[0] as usize..w[1] as usize).map(|p| point(pos[p], 1.0, radius.as_ref().map_or(0.01, |r| r[p]), 0.0)).collect(), cyclic: cyclic.as_ref().is_some_and(|c| c[i]), order: 2, use_endpoint: false, use_bezier: false, resolution: 1, smooth: true, material_index: 0, across: None }).collect();
        Ok(Curve { kind: "HAIR".into(), splines, materials: self.materials(v, "mat", usize::try_from(v.int("totcol")).unwrap_or(0))?, bevel_object: None, props, anim: self.anim(v, "", &what)?, custom: self.custom(v, "id.properties"), name })
    }
    pub fn curve_mapping(&self, c: &View<'a>) -> Result<CurveMap> {
        let n = |k, f| map::name_of("parts/CurveMapping", k, c.int(f)).to_string(); let mut curves = vec![];
        for i in 0..4 {
            let Some(m) = c.sub(&format!("cm[{i}]")) else { break }; let k = usize::try_from(m.int("totpoint")).unwrap_or(0); if k == 0 { break; }
            curves.push(m.array("curve", k)?.iter().map(|p| CurvePoint { x: p.f32("x"), y: p.f32("y"), handle: map::name_of("parts/CurveMapPoint", "handle_type", p.int("flag")).into() }).collect());
        }
        Ok(CurveMap { curves, use_clip: map::flag(c, "CurveMapping", "use_clip"), clip_min: [c.f32("clipr.xmin"), c.f32("clipr.ymin")], clip_max: [c.f32("clipr.xmax"), c.f32("clipr.ymax")], extend: n("extend", "flag") })
    }
}
pub(crate) fn count(v: &View, field: &str) -> Result<usize> { usize::try_from(v.int(field)).map_err(|_| invalid(format!("{}.{field} is negative", v.kind()))) }
fn point(co: Vec3, w: f32, radius: f32, tilt: f32) -> SplinePoint { SplinePoint { co, handle_left: co, handle_right: co, handle_left_type: String::new(), handle_right_type: String::new(), w, radius, tilt, flags: 0 } }

/// The knots Blender 5.2 keeps for `n` points of this order, or None where it has none; without them it draws nothing.
pub(crate) fn knots(n: usize, order: usize, cyclic: bool, ends: bool, bezier: bool) -> Option<Vec<f32>> {
    let k = order.max(2); if n < k || bezier && if cyclic { !n.is_multiple_of(k - 1) } else { !ends && n == k } { return None; }
    let len = n + k + if cyclic { k - 1 } else { 0 }; let mut o: Vec<f32> = Vec::with_capacity(len);
    // Closed with ends: the first point's knot repeats, and the whole goes on periodically.
    if cyclic && ends && !bezier { for i in 0..=n { o.push(if i == 0 { 0.0 } else { 1.0 + i.saturating_sub(k - 1) as f32 }); } let p = o[n]; while o.len() < len { o.push(o[o.len() - n] + p); } return Some(o); }
    let every = if bezier { k - 1 } else { 1 }; let mut left = match (ends, bezier) { (true, _) => if cyclic { 1 } else { k }, (false, true) => 2.min(k - 1), _ => 1 }; let mut v = 0.0;
    for i in 0..len { o.push(v); left -= 1; if left == 0 { left = every; if cyclic || !ends || i < n { v += 1.0; } } } Some(o)
}

#[cfg(test)]
mod tests {
    #[test] fn knots_are_blenders() {
        // (points, order, closed, ends, bezier), as Blender 5.2 answers.
        for (n, k, c, e, b, want) in [(4, 3, 0, 0, 0, "0123456"), (4, 3, 1, 0, 0, "012345678"), (5, 4, 0, 1, 0, "000012222"), (7, 4, 1, 1, 0, "01112345666789"), (4, 4, 1, 1, 0, "01112333455"), (7, 5, 0, 0, 1, "001111222233"), (8, 5, 1, 0, 1, "00111122223333444"), (7, 4, 0, 1, 1, "00001112222"), (4, 3, 1, 1, 1, "011223344"), (4, 2, 0, 1, 1, "001233"), (4, 4, 0, 0, 1, ""), (5, 3, 1, 1, 1, "")] {
            let got: String = super::knots(n, k, c == 1, e == 1, b == 1).unwrap_or_default().iter().map(|x| (*x as u32).to_string()).collect(); assert_eq!(got, want, "{n} {k} {c}{e}{b}");
        }
    }
}
