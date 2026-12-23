//! Strip pictures against what Blender 5.2 renders.
use xen_comp::seq::{blend, wipe, Picture, Place};
type Bytes = [[u8; 4]; 3];
const BELOW: Bytes = [[107, 81, 128, 255], [188, 202, 128, 255], [228, 40, 128, 255]]; const ABOVE: Bytes = [[174, 141, 34, 124], [53, 189, 149, 216], [215, 213, 36, 94]];
/// Three pixels of `ABOVE` over `BELOW` with an opacity of 0.7.
const BLENDS: &[(&str, Bytes)] = &[
    ("ADD", [[165, 128, 139, 255], [219, 255, 215, 255], [255, 94, 137, 255]]),
    ("ALPHA_OVER", [[130, 101, 96, 255], [108, 194, 140, 255], [225, 85, 104, 255]]),
    ("ALPHA_UNDER", [[107, 81, 128, 255], [188, 202, 128, 255], [228, 40, 128, 255]]),
    ("BURN", [[84, 53, 84, 255], [76, 191, 74, 255], [226, 29, 95, 255]]),
    ("COLOR", [[114, 88, 93, 255], [109, 202, 146, 255], [228, 87, 105, 255]]),
    ("CROSS", [[153, 122, 62, 163], [93, 192, 142, 227], [218, 160, 63, 142]]),
    ("DARKEN", [[107, 81, 96, 255], [108, 194, 128, 255], [225, 40, 105, 255]]),
    ("DIFFERENCE", [[93, 73, 116, 255], [156, 90, 64, 255], [173, 73, 118, 255]]),
    ("DODGE", [[156, 114, 134, 255], [217, 233, 203, 255], [234, 91, 133, 255]]),
    ("EXCLUSION", [[116, 98, 127, 255], [172, 136, 127, 255], [184, 76, 127, 255]]),
    ("GAMMA_CROSS", [[147, 116, 63, 158], [87, 193, 142, 227], [220, 125, 67, 134]]),
    ("HARD_LIGHT", [[125, 87, 96, 255], [122, 217, 141, 255], [232, 77, 104, 255]]),
    ("HUE", [[114, 92, 112, 255], [152, 202, 158, 255], [228, 87, 105, 255]]),
    ("LIGHTEN", [[130, 101, 128, 255], [188, 202, 140, 255], [228, 84, 128, 255]]),
    ("LINEAR_BURN", [[79, 53, 84, 255], [76, 162, 65, 255], [217, 29, 95, 255]]),
    ("LINEAR_LIGHT", [[138, 90, 84, 255], [99, 233, 154, 255], [234, 83, 95, 255]]),
    ("MULTIPLY", [[83, 55, 50, 163], [84, 165, 90, 227], [203, 35, 51, 142]]),
    ("OVERLAY", [[119, 83, 96, 255], [165, 217, 141, 255], [232, 46, 105, 255]]),
    ("PIN_LIGHT", [[107, 81, 107, 255], [139, 202, 128, 255], [228, 73, 113, 255]]),
    ("SATURATION", [[98, 62, 128, 255], [179, 202, 85, 255], [228, 39, 127, 255]]),
    ("SCREEN", [[141, 113, 133, 255], [196, 225, 172, 255], [233, 85, 132, 255]]),
    ("SOFT_LIGHT", [[115, 83, 112, 255], [171, 214, 134, 255], [232, 46, 116, 255]]),
    ("SUBTRACT", [[49, 34, 117, 255], [157, 91, 41, 255], [173, 0, 119, 255]]),
    ("VALUE", [[119, 90, 143, 255], [180, 194, 122, 255], [224, 39, 125, 255]]),
    ("VIVID_LIGHT", [[127, 84, 84, 255], [132, 233, 142, 255], [234, 60, 95, 255]]),
];
fn picture(p: &[[u8; 4]]) -> Picture { Picture { w: p.len(), h: 1, px: p.iter().map(|p| p.map(|v| v as f32 / 255.0)).collect(), bytes: true } }
fn bytes(p: &Picture) -> Vec<[i32; 4]> { p.px.iter().map(|p| p.map(|v| (v * 255.0).round() as i32)).collect() }
#[test]
fn blend_modes() {
    let mut bad = vec![];
    for (mode, want) in BLENDS { let got = bytes(&blend(&picture(&BELOW), &picture(&ABOVE), mode, 0.7).unwrap()); for (g, w) in got.iter().zip(want) { if g.iter().zip(w).any(|(g, w)| (g - *w as i32).abs() > 2) { bad.push(format!("{mode}: {g:?}, Blender has {w:?}")); } } }
    assert!(bad.is_empty(), "{}", bad.join("\n")); assert!(blend(&picture(&BELOW), &picture(&ABOVE), "NO_SUCH", 1.0).is_err()); assert!(blend(&picture(&BELOW), &Picture::empty(2, 2), "ADD", 1.0).is_err());
}
#[test]
fn placing_and_wiping() {
    let p = picture(&[[255, 0, 0, 255], [0, 255, 0, 255]]); let at = |offset| Place { scale: [1.0; 2], offset, rotation: 0.0, origin: [0.5; 2], crop: [0.0; 4], flip: [false; 2] };
    let o = bytes(&p.clone().place(4, 1, &at([0.0, 0.0]), "NEAREST").unwrap()); assert_eq!(o, [[0; 4], [255, 0, 0, 255], [0, 255, 0, 255], [0; 4]]); let o = bytes(&p.place(4, 1, &at([1.0, 0.0]), "NEAREST").unwrap()); assert_eq!(o, [[0; 4], [0; 4], [255, 0, 0, 255], [0, 255, 0, 255]]);
    let (a, b) = (Picture::full(8, 8, [1.0, 0.0, 0.0, 1.0]), Picture::full(8, 8, [0.0, 0.0, 1.0, 1.0])); let n = |f| wipe(&a, &b, f, "SINGLE", false, 0.0, 0.0).unwrap().px.iter().filter(|p| p[2] > 0.5).count(); assert!(n(0.25) < n(0.75) && n(0.75) < 64, "{} {}", n(0.25), n(0.75));
}
