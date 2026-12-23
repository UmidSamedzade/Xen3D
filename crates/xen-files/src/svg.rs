//! SVG pictures as Bezier curves, sized and named as Blender 5.2.1 does it: a pixel is 1/90 inch, every shape is a flat curve on XY, all in a
//! collection with the file's name. Styles from <style> sheets and symbols, which Blender leaves out, are followed as well.
use crate::xml::{El, parse};
use std::{collections::HashMap, path::Path};
use xen_core::{glam::*, *};

const DOT: f64 = 0.0254 / 90.0;
/// A length in pixels; a percentage is one of `of`.
fn length(s: &str, of: f64) -> Option<f64> { let s = s.trim(); let e = s.find(|c: char| c.is_ascii_alphabetic() && !(c == 'e' || c == 'E') || c == '%').or_else(|| s.find("em").or(s.find("ex"))).unwrap_or(s.len()); let v: f64 = s[..e].trim().parse().ok()?; Some(v * match s[e..].trim() { "" | "px" => 1.0, "pt" => 1.25, "pc" => 15.0, "mm" => 90.0 / 25.4, "cm" => 900.0 / 25.4, "in" => 90.0, "em" => 16.0, "ex" => 8.0, "%" => of / 100.0, _ => return None }) }
/// The numbers of a list as SVG writes them: "1-2.5.5e3"; `None` at something else.
struct Nums<'a> { s: &'a [u8], p: usize }
impl Nums<'_> {
    fn gap(&mut self) { while self.p < self.s.len() && (self.s[self.p].is_ascii_whitespace() || self.s[self.p] == b',') { self.p += 1; } }
    fn next(&mut self) -> Option<f64> {
        self.gap(); let a = self.p; let mut i = a; let at = |i: usize| self.s.get(i).copied().unwrap_or(0); if matches!(at(i), b'+' | b'-') { i += 1; } let d = i; while at(i).is_ascii_digit() { i += 1; } if at(i) == b'.' { i += 1; while at(i).is_ascii_digit() { i += 1; } } if i == d || i == d + 1 && at(d) == b'.' { return None; }
        if matches!(at(i), b'e' | b'E') { let mut j = i + 1; if matches!(at(j), b'+' | b'-') { j += 1; } if at(j).is_ascii_digit() { while at(j).is_ascii_digit() { j += 1; } i = j; } } self.p = i; std::str::from_utf8(&self.s[a..i]).ok()?.parse().ok()
    }
    /// The flags of arcs may stand without a gap.
    fn flag(&mut self) -> Option<bool> { self.gap(); let c = *self.s.get(self.p)?; self.p += 1; match c { b'0' => Some(false), b'1' => Some(true), _ => None } }
}
fn list(s: &str) -> Vec<f64> { let mut n = Nums { s: s.as_bytes(), p: 0 }; std::iter::from_fn(|| n.next()).collect() }
fn transform(s: &str) -> DAffine2 {
    let mut m = DAffine2::IDENTITY; for part in s.split(')') { let Some((k, v)) = part.split_once('(') else { continue }; let v = list(v); let a = |i: usize, d: f64| v.get(i).copied().unwrap_or(d); if v.is_empty() { continue; }
        m *= match k.trim_matches(|c: char| c.is_whitespace() || c == ',') { "matrix" if v.len() == 6 => DAffine2::from_cols_array(&[v[0], v[1], v[2], v[3], v[4], v[5]]), "translate" => DAffine2::from_translation(dvec2(v[0], a(1, 0.0))), "scale" => DAffine2::from_scale(dvec2(v[0], a(1, v[0]))), "rotate" => { let c = dvec2(a(1, 0.0), a(2, 0.0)); DAffine2::from_translation(c) * DAffine2::from_angle(v[0].to_radians()) * DAffine2::from_translation(-c) } "skewX" => DAffine2::from_cols_array(&[1.0, 0.0, v[0].to_radians().tan(), 1.0, 0.0, 0.0]), "skewY" => DAffine2::from_cols_array(&[1.0, v[0].to_radians().tan(), 0.0, 1.0, 0.0, 0.0]), _ => continue }; } m
}
#[derive(Clone, Copy, Debug)]
struct Knot { l: DVec2, c: DVec2, r: DVec2, lv: bool, rv: bool }
#[derive(Clone, Debug, Default)]
struct Line { k: Vec<Knot>, ring: bool }
#[derive(Default)]
struct Pen { l: Vec<Line>, at: DVec2, start: DVec2 }
impl Pen {
    fn to(&mut self, p: DVec2) { self.l.push(Line { k: vec![Knot { l: p, c: p, r: p, lv: false, rv: false }], ring: false }); self.at = p; self.start = p; }
    fn open(&mut self) { if self.l.last().is_none_or(|l| l.ring) { let s = self.start; self.to(s); } }
    fn line(&mut self, p: DVec2) { self.open(); let a = self.at; if p == a { return; } self.join(a + (p - a) / 3.0, p - (p - a) / 3.0, p, true); }
    fn cubic(&mut self, b: DVec2, c: DVec2, p: DVec2) { self.open(); self.join(b, c, p, false); }
    fn join(&mut self, b: DVec2, c: DVec2, p: DVec2, straight: bool) { if let Some(l) = self.l.last_mut() { if let Some(k) = l.k.last_mut() { k.r = b; k.rv = straight; } l.k.push(Knot { l: c, c: p, r: p, lv: straight, rv: false }); } self.at = p; }
    fn close(&mut self) {
        let Some(l) = self.l.last_mut().filter(|l| !l.ring) else { return }; l.ring = true; let n = l.k.len(); let (first, last) = (l.k[0].c, l.k[n - 1].c); if n > 1 && first.abs_diff_eq(last, 1e-9 * (1.0 + first.length())) { let e = l.k.pop().expect("two or more"); l.k[0].l = e.l; l.k[0].lv = e.lv; } else if n > 1 { l.k[n - 1].r = last + (first - last) / 3.0; l.k[n - 1].rv = true; l.k[0].l = first - (first - last) / 3.0; l.k[0].lv = true; } self.at = self.start;
    }
    fn arc(&mut self, mut r: DVec2, turn: f64, large: bool, sweep: bool, p: DVec2) {
        // From the end points to centre and angles: SVG 1.1, appendix F.6.
        self.open(); let a = self.at; if a == p { return; } r = r.abs(); if r.x == 0.0 || r.y == 0.0 { self.line(p); return; } let q = DMat2::from_angle(turn.to_radians()); let h = q.transpose() * ((a - p) / 2.0); let over = (h.x / r.x).powi(2) + (h.y / r.y).powi(2); if over > 1.0 { r *= over.sqrt(); }
        let d = (r.x * h.y).powi(2) + (r.y * h.x).powi(2); let mut f = (((r.x * r.y).powi(2) - d) / d).max(0.0).sqrt(); if large == sweep { f = -f; } let c0 = dvec2(f * r.x * h.y / r.y, -f * r.y * h.x / r.x); let c = q * c0 + (a + p) / 2.0; let ang = |v: DVec2| v.y.atan2(v.x); let t0 = ang((h - c0) / r); let mut dt = ang((-h - c0) / r) - t0; let tau = std::f64::consts::TAU; if sweep && dt < 0.0 { dt += tau; } if !sweep && dt > 0.0 { dt -= tau; }
        let n = (dt.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0) as usize; let s = dt / n as f64; let k = 4.0 / 3.0 * (s / 4.0).tan(); let at = |t: f64| c + q * (r * dvec2(t.cos(), t.sin())); let slope = |t: f64| q * (r * dvec2(-t.sin(), t.cos())); for i in 0..n { let (x, y) = (t0 + s * i as f64, t0 + s * (i + 1) as f64); let e = if i + 1 == n { p } else { at(y) }; self.join(at(x) + slope(x) * k, e - slope(y) * k, e, false); }
    }
}
/// The commands of a path. What stands before a mistake is drawn, as the standard asks.
fn path(d: &str) -> Vec<Line> {
    let mut n = Nums { s: d.as_bytes(), p: 0 }; let mut pen = Pen::default(); let mut cmd = b' '; let (mut cubic, mut quad): (Option<DVec2>, Option<DVec2>) = (None, None);
    let mut step = || -> Option<()> {
        loop {
            n.gap(); let c = *n.s.get(n.p)?; if c.is_ascii_alphabetic() { cmd = c; n.p += 1; if matches!(c, b'z' | b'Z') { pen.close(); (cubic, quad) = (None, None); continue; } } else if cmd == b' ' || matches!(cmd, b'z' | b'Z') { return None; }
            let from = if cmd.is_ascii_lowercase() { pen.at } else { DVec2::ZERO }; macro_rules! xy { () => { from + dvec2(n.next()?, n.next()?) } } let (was, turned) = (cubic.take(), quad.take());
            match cmd.to_ascii_uppercase() {
                b'M' => { let p = xy!(); pen.to(p); cmd = if cmd == b'm' { b'l' } else { b'L' }; } b'L' => { let p = xy!(); pen.line(p); } b'H' => { let p = dvec2(from.x + n.next()?, pen.at.y); pen.line(p); } b'V' => { let p = dvec2(pen.at.x, from.y + n.next()?); pen.line(p); }
                b'C' => { let (b, c, p) = (xy!(), xy!(), xy!()); pen.cubic(b, c, p); cubic = Some(c); } b'S' => { let (c, p) = (xy!(), xy!()); let b = was.map_or(pen.at, |w| pen.at * 2.0 - w); pen.cubic(b, c, p); cubic = Some(c); }
                k @ (b'Q' | b'T') => { let a = pen.at; let b = if k == b'Q' { xy!() } else { turned.map_or(a, |w| a * 2.0 - w) }; let p = xy!(); pen.cubic(a + (b - a) * 2.0 / 3.0, p + (b - p) * 2.0 / 3.0, p); quad = Some(b); }
                b'A' => { let r = dvec2(n.next()?, n.next()?); let t = n.next()?; let (l, s) = (n.flag()?, n.flag()?); let p = xy!(); pen.arc(r, t, l, s, p); } _ => return None,
            }
        }
    }; step(); pen.l.retain(|l| l.k.len() > 1); pen.l
}
fn color(s: &str) -> Option<[f32; 3]> {
    let s = s.trim().to_lowercase(); if let Some(h) = s.strip_prefix('#') { let v = u32::from_str_radix(h, 16).ok()?; let b = |x: u32| (x & 255) as f32 / 255.0; return match h.len() { 3 => Some([v >> 8 & 15, v >> 4 & 15, v & 15].map(|x| x as f32 / 15.0)), 6 => Some([b(v >> 16), b(v >> 8), b(v)]), _ => None }; }
    if let Some(l) = s.strip_prefix("rgb(").or(s.strip_prefix("rgba(")) { let v: Vec<f32> = l.trim_end_matches(')').split([',', ' ', '/']).filter(|x| !x.is_empty()).filter_map(|x| match x.strip_suffix('%') { Some(p) => p.parse::<f32>().ok().map(|p| p / 100.0), None => x.parse::<f32>().ok().map(|x| x / 255.0) }).collect(); return (v.len() >= 3).then(|| [v[0], v[1], v[2]]); }
    // The sixteen basic names of CSS and the most used others.
    let v = match s.as_str() { "black" => 0, "white" => 0xFFFFFF, "red" => 0xFF0000, "green" => 0x008000, "blue" => 0x0000FF, "yellow" => 0xFFFF00, "cyan" | "aqua" => 0x00FFFF, "magenta" | "fuchsia" => 0xFF00FF, "gray" | "grey" => 0x808080, "silver" => 0xC0C0C0, "maroon" => 0x800000, "olive" => 0x808000, "lime" => 0x00FF00, "teal" => 0x008080, "navy" => 0x000080, "purple" => 0x800080, "orange" => 0xFFA500, "pink" => 0xFFC0CB, "brown" => 0xA52A2A, "gold" => 0xFFD700, "violet" => 0xEE82EE, "indigo" => 0x4B0082, "lightgray" | "lightgrey" => 0xD3D3D3, "darkgray" | "darkgrey" => 0xA9A9A9, "tan" => 0xD2B48C, "beige" => 0xF5F5DC, "crimson" => 0xDC143C, "coral" => 0xFF7F50, "salmon" => 0xFA8072, "skyblue" => 0x87CEEB, "steelblue" => 0x4682B4, "tomato" => 0xFF6347, "turquoise" => 0x40E0D0, "darkgreen" => 0x006400, "darkblue" => 0x00008B, "darkred" => 0x8B0000, _ => return None }; Some([v >> 16 & 255, v >> 8 & 255, v & 255].map(|x| x as f32 / 255.0))
}
/// What shapes take from the elements round them.
#[derive(Clone)]
struct Style { fill: Option<String>, hidden: bool }
struct Im<'a> { doc: &'a mut Document, ids: HashMap<String, &'a El>, sheet: Vec<(String, Vec<(String, String)>)>, notes: Vec<String>, made: Vec<Id<Object>>, mats: HashMap<String, Id<Material>>, collection: Id<Collection>, size: DVec2 }
fn rules(s: &str) -> Vec<(String, String)> { s.split(';').filter_map(|r| r.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().trim_end_matches("!important").trim().to_string())).collect() }
impl Im<'_> {
    fn note(&mut self, s: String) { if !self.notes.contains(&s) { self.notes.push(s); } }
    fn style(&self, e: &El, s: &Style) -> Style {
        let mut o = s.clone(); let mut put = |k: &str, v: &str| match k { "fill" if v != "inherit" => o.fill = Some(v.into()), "display" => if v == "none" { o.hidden = true; }, _ => {} }; for k in ["fill", "display"] { if let Some(v) = e.get(k) { put(k, v); } }
        for pass in 0..3 { for (sel, r) in &self.sheet { let hit = match sel.as_bytes().first() { Some(b'.') if pass == 1 => e.get("class").is_some_and(|c| c.split_whitespace().any(|c| c == &sel[1..])), Some(b'#') if pass == 2 => e.get("id") == Some(&sel[1..]), Some(b'.' | b'#') => false, _ => pass == 0 && *sel == e.tag }; if hit { for (k, v) in r { put(k, v); } } } } for (k, v) in rules(e.get("style").unwrap_or("")) { put(&k, &v); } o
    }
    fn walk(&mut self, e: &El, m: DAffine2, s: &Style, name: Option<&str>, deep: u32) -> Result<()> {
        if deep > 200 { return Err(XenError::invalid("an SVG file whose elements are nested too deeply or use themselves")); } let s = self.style(e, s); if s.hidden { return Ok(()); } let mut m = m * e.get("transform").map_or(DAffine2::IDENTITY, transform); let id = name.or(e.get("id")); let num = |k: &str, of: f64| e.get(k).and_then(|v| length(v, of)).unwrap_or(0.0); let size = self.size;
        let shape = match e.tag.as_str() {
            "svg" | "g" | "a" | "switch" => { if e.tag == "svg" && deep > 0 { m *= DAffine2::from_translation(dvec2(num("x", size.x), num("y", size.y))) * fit(e, dvec2(num("width", size.x), num("height", size.y))); } for k in &e.kids { self.walk(k, m, &s, None, deep + 1)?; } return Ok(()); }
            "use" => { let Some(t) = e.get("href").and_then(|h| h.strip_prefix('#')).and_then(|h| self.ids.get(h).copied()) else { self.note(format!("a <use> of '{}' has nothing to show", e.get("href").unwrap_or(""))); return Ok(()) }; m *= DAffine2::from_translation(dvec2(num("x", size.x), num("y", size.y))); if t.tag == "symbol" { let w = |k: &str, o: f64| e.get(k).or(t.get(k)).and_then(|v| length(v, o)).unwrap_or(o); m *= fit(t, dvec2(w("width", size.x), w("height", size.y))); for k in &t.kids { self.walk(k, m, &s, None, deep + 1)?; } return Ok(()); } return self.walk(t, m, &s, None, deep + 1); }
            "path" => path(e.get("d").unwrap_or("")),
            "line" => { let mut p = Pen::default(); p.to(dvec2(num("x1", size.x), num("y1", size.y))); p.line(dvec2(num("x2", size.x), num("y2", size.y))); p.l }
            "polyline" | "polygon" => { let v = list(e.get("points").unwrap_or("")); let mut p = Pen::default(); for (i, c) in v.as_chunks::<2>().0.iter().enumerate() { if i == 0 { p.to(DVec2::from(*c)); } else { p.line(DVec2::from(*c)); } } if e.tag == "polygon" { p.close(); } p.l }
            "circle" | "ellipse" => { let c = dvec2(num("cx", size.x), num("cy", size.y)); let r = if e.tag == "circle" { DVec2::splat(num("r", size.x)) } else { dvec2(num("rx", size.x), num("ry", size.y)) }; if r.x <= 0.0 || r.y <= 0.0 { return Ok(()); } let mut p = Pen::default(); p.to(c - dvec2(r.x, 0.0)); for d in [dvec2(0.0, -r.y), dvec2(r.x, 0.0), dvec2(0.0, r.y), dvec2(-r.x, 0.0)] { p.arc(r, 0.0, false, true, c + d); } p.close(); p.l }
            "rect" => {
                let (a, w) = (dvec2(num("x", size.x), num("y", size.y)), dvec2(num("width", size.x), num("height", size.y))); if w.x <= 0.0 || w.y <= 0.0 { return Ok(()); } let (rx, ry) = (e.get("rx").and_then(|v| length(v, size.x)), e.get("ry").and_then(|v| length(v, size.y))); let r = dvec2(rx.or(ry).unwrap_or(0.0).clamp(0.0, w.x / 2.0), ry.or(rx).unwrap_or(0.0).clamp(0.0, w.y / 2.0)); let b = a + w; let mut p = Pen::default();
                if r.x == 0.0 || r.y == 0.0 { p.to(a); p.line(dvec2(b.x, a.y)); p.line(b); p.line(dvec2(a.x, b.y)); } else { p.to(dvec2(a.x + r.x, a.y)); p.line(dvec2(b.x - r.x, a.y)); p.arc(r, 0.0, false, true, dvec2(b.x, a.y + r.y)); p.line(dvec2(b.x, b.y - r.y)); p.arc(r, 0.0, false, true, dvec2(b.x - r.x, b.y)); p.line(dvec2(a.x + r.x, b.y)); p.arc(r, 0.0, false, true, dvec2(a.x, b.y - r.y)); p.line(dvec2(a.x, a.y + r.y)); p.arc(r, 0.0, false, true, dvec2(a.x + r.x, a.y)); } p.close(); p.l
            }
            "text" | "image" | "foreignObject" => { self.note(format!("<{}> is not imported, as in Blender", e.tag)); return Ok(()); } _ => return Ok(()),
        }; if shape.is_empty() { return Ok(()); }
        // What is filled is closed. The ends of straight lines keep their direction.
        let none = s.fill.as_deref() == Some("none"); let mut shape = shape; for l in &mut shape { let n = l.k.len(); if l.ring { continue; } let (a, b) = (l.k[0], l.k[n - 1]); if a.rv { l.k[0].lv = true; l.k[0].l = if none { a.c * 2.0 - a.r } else { a.c + (b.c - a.c) / 3.0 }; } if b.lv { l.k[n - 1].rv = true; l.k[n - 1].r = if none { b.c * 2.0 - b.l } else { b.c + (a.c - b.c) / 3.0 }; } l.ring = !none; }
        let flat = !none && e.tag != "line"; let name = unique_name(id.unwrap_or("Curve"), |n| self.doc.curves.iter().any(|c| c.1.name == n)); let mut c = Curve { name: name.clone(), kind: "CURVE".into(), props: PropBag::new("types/Curve"), ..Default::default() }; c.props.set_raw("dimensions", if none { "3D" } else { "2D" }); c.props.set_raw("fill_mode", if none { "FULL" } else if flat { "BOTH" } else { "NONE" });
        let p = |v: DVec2| { let v = m.transform_point2(v); vec3((v.x * DOT) as f32, (-v.y * DOT) as f32, 0.0) }; let ty = |v: bool| if v { "VECTOR" } else { "FREE" }.to_string(); for l in shape { c.splines.push(Spline { kind: "BEZIER".into(), cyclic: l.ring, points: l.k.iter().map(|k| SplinePoint { co: p(k.c), handle_left: p(k.l), handle_right: p(k.r), handle_left_type: ty(k.lv), handle_right_type: ty(k.rv), radius: 1.0, ..Default::default() }).collect(), ..Default::default() }); }
        if c.splines.iter().flat_map(|s| &s.points).any(|p| !(p.co.is_finite() && p.handle_left.is_finite() && p.handle_right.is_finite())) { return Err(XenError::invalid("an SVG shape whose size is not a number")); }
        if flat { let f = s.fill.unwrap_or_else(|| "black".into()); let known = color(&f); if known.is_none() { self.note(format!("fill '{f}' is not a plain colour: black instead")); } let x = self.material(known.unwrap_or([0.0; 3]))?; c.materials.push(Some(x)); }
        let k = self.doc.curves.insert(c); let on = unique_name(&name, |n| self.doc.objects.iter().any(|o| o.1.name == n)); let o = self.doc.objects.insert(Object::new(&on, ObjectData::Curve(k))); if let Some(c) = self.doc.collections.get_mut(self.collection) { c.objects.push(o); } self.made.push(o); Ok(())
    }
    fn material(&mut self, c: [f32; 3]) -> Result<Id<Material>> {
        let key = format!("{c:?}"); if let Some(m) = self.mats.get(&key) { return Ok(*m); } let l = c.map(xen_io::image::srgb_to_linear); let l = [l[0], l[1], l[2], 1.0]; let mut t = NodeTree::default(); let b = t.add("ShaderNodeBsdfDiffuse", None)?; let o = t.add("ShaderNodeOutputMaterial", None)?; t.nodes[&o].location = [300.0, 0.0]; t.nodes[&b].set_input("Color", l)?; t.link_named(&b, "BSDF", &o, "Surface")?;
        let id = self.doc.new_material("SVGMat"); if let Some(m) = self.doc.materials.get_mut(id) { m.tree = t; m.props.set_raw("diffuse_color", l); } self.mats.insert(key, id); Ok(id)
    }
}
/// The view box of an element into the room it has.
fn fit(e: &El, room: DVec2) -> DAffine2 { let v = list(e.get("viewBox").unwrap_or("")); if v.len() != 4 || v[2] <= 0.0 || v[3] <= 0.0 || room.x <= 0.0 || room.y <= 0.0 { return DAffine2::IDENTITY; } let k = dvec2(room.x / v[2], room.y / v[3]); let how = e.get("preserveAspectRatio").unwrap_or("xMidYMid"); if how.starts_with("none") { return DAffine2::from_scale(k) * DAffine2::from_translation(-dvec2(v[0], v[1])); } let s = if how.contains("slice") { k.x.max(k.y) } else { k.x.min(k.y) }; let rest = room - dvec2(v[2], v[3]) * s; let part = |a: &str| if how.contains(&format!("{a}Min")) { 0.0 } else if how.contains(&format!("{a}Max")) { 1.0 } else { 0.5 }; DAffine2::from_translation(rest * dvec2(part("x"), part("Y"))) * DAffine2::from_scale(DVec2::splat(s)) * DAffine2::from_translation(-dvec2(v[0], v[1])) }

/// Adds the shapes of a picture. Returns the new objects, and what could not be read.
pub fn import(doc: &mut Document, path: impl AsRef<Path>) -> Result<(Vec<Id<Object>>, Vec<String>)> {
    let path = path.as_ref(); let raw = std::fs::read(path).map_err(|e| XenError::file(path, e))?; let raw = if raw.starts_with(&[0x1F, 0x8B]) { let mut o = vec![]; std::io::Read::read_to_end(&mut flate2::read::MultiGzDecoder::new(&raw[..]), &mut o).map_err(|e| XenError::file(path, e))?; o } else { raw }; let top = parse(&raw)?; if top.tag != "svg" { return Err(XenError::file(path, "not an SVG picture")); }
    fn gather<'a>(e: &'a El, ids: &mut HashMap<String, &'a El>, css: &mut String) { if let Some(i) = e.get("id") { ids.entry(i.into()).or_insert(e); } if e.tag == "style" { css.push_str(&e.text); } for k in &e.kids { gather(k, ids, css); } } let (mut ids, mut css) = (HashMap::new(), String::new()); gather(&top, &mut ids, &mut css);
    while let Some(a) = css.find("/*") { let b = css[a..].find("*/").map_or(css.len(), |b| a + b + 2); css.replace_range(a..b, ""); } let sheet = css.split('}').filter_map(|r| r.split_once('{')).flat_map(|(s, r)| { let r = rules(r); s.split(',').map(move |s| (s.trim().to_string(), r.clone())).collect::<Vec<_>>() }).filter(|s| !s.0.is_empty()).collect();
    let b = list(top.get("viewBox").unwrap_or("")); let own = if b.len() == 4 { dvec2(b[2], b[3]) } else { DVec2::ZERO }; let (w, h) = (top.get("width").and_then(|v| length(v, own.x)), top.get("height").and_then(|v| length(v, own.y))); let room = dvec2(w.unwrap_or(own.x), h.unwrap_or(own.y)); let mut d = doc.clone();
    let name = unique_name(&path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), |n| d.collections.iter().any(|c| c.1.name == n)); let collection = d.collections.insert(Collection { name, ..Default::default() }); let root = d.scene.root; if let Some(r) = d.collections.get_mut(root) { r.children.push(collection); }
    let mut im = Im { doc: &mut d, ids, sheet, notes: vec![], made: vec![], mats: HashMap::new(), collection, size: if own == DVec2::ZERO { room } else { own } }; im.walk(&top, DAffine2::from_translation(dvec2(0.0, -room.y)) * fit(&top, room), &Style { fill: None, hidden: false }, None, 0)?; let (made, notes) = (im.made, im.notes); *doc = d; Ok((made, notes))
}
