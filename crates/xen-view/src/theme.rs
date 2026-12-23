//! Colours, letters and the small drawings on buttons. All of them are this program's own.
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, TextStyle, Vec2, pos2, vec2};
use std::sync::Arc;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 { Color32::from_rgb(r, g, b) }
pub const DEEP: Color32 = rgb(22, 23, 26);
pub const PANEL: Color32 = rgb(36, 38, 42);
pub const BAR: Color32 = rgb(29, 30, 34);
pub const RAISED: Color32 = rgb(47, 50, 56);
pub const FIELD: Color32 = rgb(56, 60, 67);
pub const HOVER: Color32 = rgb(74, 79, 88);
pub const LINE: Color32 = rgb(18, 19, 21);
pub const TEXT: Color32 = rgb(222, 225, 230);
pub const DIM: Color32 = rgb(146, 151, 161);
pub const ACCENT: Color32 = rgb(66, 122, 230);
pub const CHOSEN: Color32 = rgb(255, 160, 60);
pub const KEYED: Color32 = rgb(214, 190, 62);
pub const ANIMATED: Color32 = rgb(92, 158, 84);
pub const DRIVEN: Color32 = rgb(158, 96, 190);
pub const BAD: Color32 = rgb(240, 100, 90);
pub const AXES: [Color32; 3] = [rgb(237, 73, 92), rgb(133, 200, 52), rgb(66, 140, 245)];

/// The system's own letters where there are some, then ours, which hold the arrows and the other alphabets it may lack.
fn fonts() -> FontDefinitions {
    let first = |list: &[&str]| list.iter().find_map(|p| std::fs::read(p).ok()); let mut f = FontDefinitions::empty(); let mut names = vec![];
    let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into()); let w = |n: &str| format!("{win}/Fonts/{n}");
    if let Some(d) = first(&[&w("segoeui.ttf"), "/System/Library/Fonts/SFNS.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf"]) { f.font_data.insert("system".into(), Arc::new(FontData::from_owned(d))); names.push("system".to_string()); }
    f.font_data.insert("dejavu".into(), Arc::new(FontData::from_static(include_bytes!("../fonts/DejaVuSans.ttf")))); names.push("dejavu".into());
    f.families.insert(FontFamily::Proportional, names.clone()); f.families.insert(FontFamily::Monospace, names); f
}
/// Letters for names in Chinese, Japanese and Korean are large files: read once such a name turns up.
pub fn more_fonts(ctx: &egui::Context) {
    let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into()); let mut f = fonts();
    for (n, list) in [("cjk", vec![format!("{win}/Fonts/msyh.ttc"), format!("{win}/Fonts/YuGothR.ttc"), "/System/Library/Fonts/PingFang.ttc".into(), "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into()]), ("korean", vec![format!("{win}/Fonts/malgun.ttf")])] {
        if let Some(d) = list.iter().find_map(|p| std::fs::read(p).ok()) { f.font_data.insert(n.into(), Arc::new(FontData::from_owned(d))); for v in f.families.values_mut() { v.push(n.into()); } }
    }
    ctx.set_fonts(f);
}
pub fn dress(ctx: &egui::Context) {
    ctx.set_fonts(fonts()); ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        for (t, size) in [(TextStyle::Body, 12.5), (TextStyle::Button, 12.5), (TextStyle::Small, 11.0), (TextStyle::Heading, 15.0), (TextStyle::Monospace, 12.0)] { s.text_styles.insert(t, FontId::proportional(size)); }
        s.spacing.item_spacing = vec2(5.0, 4.0); s.spacing.button_padding = vec2(7.0, 2.0); s.spacing.interact_size = vec2(24.0, 20.0); s.spacing.indent = 12.0; s.spacing.menu_margin = egui::Margin::same(5); s.spacing.combo_width = 60.0; s.spacing.scroll.floating = true;
        s.interaction.tooltip_delay = 0.55; s.interaction.selectable_labels = false; s.animation_time = 0.08;
        let v = &mut s.visuals; v.dark_mode = true; v.panel_fill = PANEL; v.window_fill = rgb(33, 35, 39); v.window_stroke = Stroke::new(1.0, rgb(60, 63, 70)); v.extreme_bg_color = rgb(27, 28, 32); v.faint_bg_color = rgb(40, 42, 47); v.override_text_color = None;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.75); v.selection.stroke = Stroke::new(1.0, TEXT); v.window_corner_radius = CornerRadius::same(6); v.menu_corner_radius = CornerRadius::same(5); v.hyperlink_color = rgb(120, 170, 255);
        let w = &mut v.widgets; let c = CornerRadius::same(4);
        for (x, bg, line, text) in [(&mut w.noninteractive, PANEL, rgb(58, 61, 68), TEXT), (&mut w.inactive, FIELD, Color32::TRANSPARENT, TEXT), (&mut w.hovered, HOVER, Color32::TRANSPARENT, Color32::WHITE), (&mut w.active, ACCENT, Color32::TRANSPARENT, Color32::WHITE), (&mut w.open, HOVER, Color32::TRANSPARENT, Color32::WHITE)] {
            x.bg_fill = bg; x.weak_bg_fill = bg; x.bg_stroke = Stroke::new(1.0, line); x.fg_stroke = Stroke::new(1.0, text); x.corner_radius = c; x.expansion = 0.0;
        }
        w.noninteractive.fg_stroke.color = rgb(205, 208, 214);
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon { Mesh, Armature, Light, Camera, Empty, Curve, Text, Lattice, Volume, Collection, Eye, Shut, Print, Bone, Move, Rotate, Scale, Pointer, Play, Pause, First, Last, NextKey, LastKey, Record, WireBall, SolidBall, ColorBall, TracedBall, Plus, Minus, Close, Right, Down, Lock, Open, Magnet, Pivot, Wrench, Chain, World, Scene, Material, Search, Overlay, Xray, Mute, Up, Action, Key, Tool, Vertex, Edge, Face, Grid, Undo, Redo, Spread }

/// Draws an icon into a square.
pub fn icon(p: &Painter, r: Rect, i: Icon, c: Color32) {
    use Icon::*; let s = r.width().min(r.height()); let o = r.center() - Vec2::splat(s * 0.5); let at = |x: f32, y: f32| -> Pos2 { pos2(o.x + x * s / 16.0, o.y + y * s / 16.0) }; let w = (s / 16.0 * 1.25).max(1.0); let st = Stroke::new(w, c); let faint = c.gamma_multiply(0.45);
    let l = |v: &[(f32, f32)]| { p.add(Shape::line(v.iter().map(|q| at(q.0, q.1)).collect(), st)); }; let z = |v: &[(f32, f32)]| { p.add(Shape::closed_line(v.iter().map(|q| at(q.0, q.1)).collect(), st)); }; let f = |v: &[(f32, f32)], c: Color32| { p.add(Shape::convex_polygon(v.iter().map(|q| at(q.0, q.1)).collect(), c, Stroke::NONE)); };
    let ring = |x: f32, y: f32, r: f32| { p.circle_stroke(at(x, y), r * s / 16.0, st); }; let disc = |x: f32, y: f32, r: f32, c: Color32| { p.circle_filled(at(x, y), r * s / 16.0, c); };
    match i {
        Mesh => { z(&[(8.0, 2.5), (13.5, 12.5), (2.5, 12.5)]); for q in [(8.0, 2.5), (13.5, 12.5), (2.5, 12.5)] { disc(q.0, q.1, 1.6, c); } }
        Armature => { ring(8.0, 3.8, 1.8); l(&[(8.0, 5.8), (8.0, 10.0)]); l(&[(3.5, 7.5), (12.5, 7.5)]); l(&[(4.8, 14.0), (8.0, 10.0), (11.2, 14.0)]); }
        Bone | Tool => { f(&[(3.0, 13.0), (4.2, 8.6), (13.0, 3.0), (7.4, 11.8)], faint); z(&[(3.0, 13.0), (4.2, 8.6), (13.0, 3.0), (7.4, 11.8)]); }
        Light => { ring(8.0, 7.0, 3.6); l(&[(6.3, 13.0), (9.7, 13.0)]); l(&[(6.8, 11.0), (9.2, 11.0)]); for q in [(8.0, 1.2, 8.0, 2.2), (2.6, 7.0, 3.4, 7.0), (12.6, 7.0, 13.4, 7.0)] { l(&[(q.0, q.1), (q.2, q.3)]); } }
        Camera | Print => { z(&[(1.8, 5.0), (10.0, 5.0), (10.0, 12.0), (1.8, 12.0)]); if i == Print { ring(6.0, 8.5, 1.8); } f(&[(10.6, 8.0), (14.2, 5.4), (14.2, 11.6), (10.6, 9.0)], c); }
        Empty | Pivot => { l(&[(8.0, 1.8), (8.0, 14.2)]); l(&[(1.8, 8.0), (14.2, 8.0)]); if i == Pivot { ring(8.0, 8.0, 3.2); } else { l(&[(4.0, 12.0), (12.0, 4.0)]); } }
        Curve => l(&[(2.0, 12.0), (3.4, 7.4), (6.0, 5.0), (8.0, 8.0), (10.2, 11.0), (12.6, 8.4), (14.0, 4.0)]),
        Text => { l(&[(3.5, 4.8), (3.5, 3.2), (12.5, 3.2), (12.5, 4.8)]); l(&[(8.0, 3.2), (8.0, 13.0)]); l(&[(6.2, 13.0), (9.8, 13.0)]); }
        Lattice | Grid => for k in [3.0, 8.0, 13.0] { l(&[(3.0, k), (13.0, k)]); l(&[(k, 3.0), (k, 13.0)]); },
        Volume => { ring(6.0, 9.0, 3.2); ring(10.4, 8.4, 3.0); ring(8.4, 6.0, 2.6); }
        Collection => { z(&[(2.2, 5.2), (13.8, 5.2), (13.8, 13.0), (2.2, 13.0)]); l(&[(2.2, 3.0), (13.8, 3.0)]); l(&[(6.0, 8.2), (10.0, 8.2)]); }
        Eye => { z(&[(1.6, 8.0), (4.6, 4.9), (8.0, 3.9), (11.4, 4.9), (14.4, 8.0), (11.4, 11.1), (8.0, 12.1), (4.6, 11.1)]); disc(8.0, 8.0, 2.1, c); }
        Shut => { l(&[(1.6, 7.4), (4.6, 10.2), (8.0, 11.2), (11.4, 10.2), (14.4, 7.4)]); l(&[(4.2, 10.0), (3.0, 12.0)]); l(&[(8.0, 11.2), (8.0, 13.4)]); l(&[(11.8, 10.0), (13.0, 12.0)]); }
        Move => for k in 0..4 { let t = |x: f32, y: f32| match k { 0 => (8.0 + x, 8.0 + y), 1 => (8.0 - y, 8.0 + x), 2 => (8.0 - x, 8.0 - y), _ => (8.0 + y, 8.0 - x) }; l(&[t(0.0, -1.4), t(0.0, -5.4)]); f(&[t(-2.0, -4.4), t(0.0, -7.2), t(2.0, -4.4)], c); },
        Rotate | Redo | Undo => { let flip = |x: f32| if i == Undo { 16.0 - x } else { x }; l(&(0..=20).map(|k| { let a = 0.6 + k as f32 * 0.24; (flip(8.0 + 5.2 * a.cos()), 8.4 + 5.2 * a.sin()) }).collect::<Vec<_>>()); f(&[(flip(10.4), 6.6), (flip(15.6), 6.9), (flip(13.6), 2.4)], c); }
        Scale => { z(&[(2.4, 8.4), (7.6, 8.4), (7.6, 13.6), (2.4, 13.6)]); l(&[(6.6, 2.6), (13.4, 2.6), (13.4, 9.4)]); l(&[(8.6, 7.4), (12.4, 3.6)]); }
        Pointer => f(&[(4.0, 2.0), (12.6, 9.0), (8.4, 9.4), (5.6, 13.2)], c),
        Play => f(&[(4.4, 2.8), (13.2, 8.0), (4.4, 13.2)], c),
        Pause => { f(&[(4.0, 3.0), (6.8, 3.0), (6.8, 13.0), (4.0, 13.0)], c); f(&[(9.2, 3.0), (12.0, 3.0), (12.0, 13.0), (9.2, 13.0)], c); }
        First | Last | LastKey | NextKey => { let m = |x: f32| if matches!(i, Last | NextKey) { 16.0 - x } else { x }; f(&[(m(12.0), 3.4), (m(5.6), 8.0), (m(12.0), 12.6)], c); if matches!(i, First | Last) { l(&[(m(4.0), 3.4), (m(4.0), 12.6)]); } else { f(&[(m(1.4), 8.0), (m(3.6), 5.8), (m(5.8), 8.0), (m(3.6), 10.2)], c); } }
        Record => disc(8.0, 8.0, 4.4, c),
        WireBall => { ring(8.0, 8.0, 5.6); l(&[(2.4, 8.0), (13.6, 8.0)]); l(&[(8.0, 2.4), (8.0, 13.6)]); }
        SolidBall => disc(8.0, 8.0, 5.8, c),
        ColorBall => { ring(8.0, 8.0, 5.6); f(&[(8.0, 2.4), (4.0, 4.0), (2.4, 8.0), (4.0, 12.0), (8.0, 13.6)], c); }
        TracedBall => { ring(8.0, 8.0, 5.6); disc(6.2, 6.2, 1.9, c); l(&[(5.0, 11.4), (8.0, 12.2), (11.0, 10.6)]); }
        Plus => { l(&[(8.0, 3.6), (8.0, 12.4)]); l(&[(3.6, 8.0), (12.4, 8.0)]); }
        Minus => l(&[(3.6, 8.0), (12.4, 8.0)]),
        Close => { l(&[(4.4, 4.4), (11.6, 11.6)]); l(&[(11.6, 4.4), (4.4, 11.6)]); }
        Right => l(&[(6.0, 4.0), (10.4, 8.0), (6.0, 12.0)]), Down => l(&[(4.0, 6.0), (8.0, 10.4), (12.0, 6.0)]), Up => l(&[(4.0, 10.4), (8.0, 6.0), (12.0, 10.4)]),
        Lock | Open => { z(&[(3.6, 7.6), (12.4, 7.6), (12.4, 13.4), (3.6, 13.4)]); let e = if i == Lock { 7.6 } else { 5.4 }; l(&[(5.4, 7.6), (5.4, 4.6), (6.6, 2.8), (9.4, 2.8), (10.6, 4.6), (10.6, e)]); }
        Magnet => { l(&[(4.2, 3.0), (4.2, 8.6), (5.6, 11.6), (8.0, 12.6), (10.4, 11.6), (11.8, 8.6), (11.8, 3.0)]); l(&[(2.8, 5.0), (5.6, 5.0)]); l(&[(10.4, 5.0), (13.2, 5.0)]); }
        Wrench => { l(&[(3.0, 13.0), (9.0, 7.0)]); l(&[(13.4, 4.4), (11.0, 6.6), (9.4, 5.0), (11.6, 2.6), (9.4, 2.6), (7.6, 4.6), (8.0, 7.6), (9.0, 8.4), (11.4, 8.4), (13.4, 6.6), (13.4, 4.4)]); }
        Chain => { ring(5.4, 10.4, 3.0); ring(10.6, 5.6, 3.0); l(&[(6.6, 9.4), (9.4, 6.6)]); }
        World => { ring(8.0, 8.0, 5.6); l(&[(2.6, 6.4), (13.4, 6.4)]); l(&[(2.6, 9.6), (13.4, 9.6)]); l(&[(8.0, 2.4), (5.6, 5.4), (5.6, 10.6), (8.0, 13.6), (10.4, 10.6), (10.4, 5.4), (8.0, 2.4)]); }
        Scene => { z(&[(5.0, 2.8), (8.0, 12.8), (2.0, 12.8)]); ring(11.2, 9.8, 2.8); }
        Material => { ring(8.0, 8.0, 5.6); f(&[(2.8, 6.0), (6.0, 2.8), (13.2, 10.0), (10.0, 13.2)], faint); disc(6.0, 6.0, 1.4, c); }
        Search => { ring(6.8, 6.8, 4.0); l(&[(9.8, 9.8), (13.6, 13.6)]); }
        Overlay => { ring(6.2, 8.0, 4.2); p.circle_filled(at(10.0, 8.0), 4.0 * s / 16.0, faint); }
        Xray => { z(&[(2.6, 2.6), (10.0, 2.6), (10.0, 10.0), (2.6, 10.0)]); z(&[(6.0, 6.0), (13.4, 6.0), (13.4, 13.4), (6.0, 13.4)]); }
        Mute => { f(&[(2.6, 6.2), (5.4, 6.2), (8.6, 3.4), (8.6, 12.6), (5.4, 9.8), (2.6, 9.8)], c); l(&[(10.6, 6.2), (13.8, 9.8)]); l(&[(13.8, 6.2), (10.6, 9.8)]); }
        Action => { l(&[(2.4, 13.0), (13.6, 13.0)]); f(&[(8.0, 3.0), (11.6, 6.6), (8.0, 10.2), (4.4, 6.6)], c); }
        Key => f(&[(8.0, 2.8), (13.0, 8.0), (8.0, 13.2), (3.0, 8.0)], c),
        Vertex => { z(&[(3.6, 3.6), (12.4, 3.6), (12.4, 12.4), (3.6, 12.4)]); disc(3.6, 12.4, 2.6, c); }
        Edge => { p.add(Shape::closed_line([(3.6, 3.6), (12.4, 3.6), (12.4, 12.4), (3.6, 12.4)].map(|q| at(q.0, q.1)).to_vec(), Stroke::new(w, faint))); p.line_segment([at(3.6, 3.0), at(3.6, 13.0)], Stroke::new(w * 2.2, c)); }
        Face => { f(&[(3.6, 3.6), (12.4, 3.6), (12.4, 12.4), (3.6, 12.4)], c.gamma_multiply(0.8)); z(&[(3.6, 3.6), (12.4, 3.6), (12.4, 12.4), (3.6, 12.4)]); }
        Spread => { ring(8.0, 8.0, 5.8); disc(8.0, 8.0, 2.4, c); }
    }
}
