mod common;
use common::*;
use std::sync::Arc;
use xen_core::*;
use xen_io::{image, xen};

fn sample() -> Document {
    let mut doc = Document::new();
    xen_io::obj::import(&mut doc, fixture("obj/full.obj"), &Default::default()).expect("obj");
    let mut m = Mesh::from_polygons("keys", vec![Vec3::ZERO, Vec3::X, Vec3::Y], &[], [[0u32, 1, 2]]).expect("mesh");
    m.vertex_groups = vec!["a".into(), "b".into()];
    m.weights = vec![[(0, 0.25), (1, 0.75)].into_iter().collect(), Default::default(), [(1, 1.0)].into_iter().collect()];
    m.set_attr("tag", Domain::Point, AttrData::Str(vec!["x".into(), "y".into(), "z".into()])).expect("attr");
    m.set_attr("flag", Domain::Point, AttrData::Bool(vec![true, false, true])).expect("attr");
    m.shape_keys = Some(ShapeKeys { relative: true, eval_time: 0.0, anim: Default::default(), keys: vec![ShapeKey { name: "Basis".into(), value: 1.0, slider_min: 0.0, slider_max: 1.0, mute: false, relative_to: 0, vertex_group: String::new(), positions: m.positions.clone() }] });
    let mid = doc.add_mesh(m);
    let o = doc.add_object("keys", ObjectData::Mesh(mid));
    doc.objects.get_mut(o).expect("object").custom.insert("nan".into(), PropValue::Float(f64::NAN));
    let mut img = Image::generated("big", 700, 500, [0.5, 0.25, 1.0, 1.0], true);
    img.packed = Some(Arc::new(vec![1, 2, 3]));
    doc.images.insert(img);
    doc
}

#[test]
fn round_trips_everything() {
    let doc = sample();
    let path = scratch("xen").join("a.xen");
    xen::save(&doc, &path).expect("save");
    xen::save(&doc, &path).expect("replace");
    let back = xen::load(&path).expect("load");
    assert_eq!(back.filepath.as_deref(), Some(path.as_path()));
    assert_eq!(back.meshes.len(), doc.meshes.len());
    for (a, b) in doc.meshes.iter().zip(back.meshes.iter()) { assert_eq!(a.0, b.0); assert_eq!(a.1, b.1); }
    for (a, b) in doc.images.iter().zip(back.images.iter()) { assert_eq!(a.1, b.1); }
    for (a, b) in doc.materials.iter().zip(back.materials.iter()) { assert_eq!(a.1, b.1); }
    assert_eq!(back.scene, doc.scene);
    let nan = back.objects.get(back.object_named("keys").expect("keys")).expect("object").custom["nan"].clone();
    assert!(matches!(nan, PropValue::Float(x) if x.is_nan()));
    assert_eq!(std::fs::read_dir(path.parent().expect("dir")).expect("dir").count(), 1, "no temporary files left");
}

#[test]
fn reports_damage_and_newer_versions() {
    let bytes = xen::to_bytes(&sample()).expect("bytes");
    let message = |b: &[u8]| xen::from_bytes(b).expect_err("must fail").to_string();
    let mut newer = bytes.clone();
    newer[8] = 9;
    assert!(message(&newer).contains("newer Xen3D"), "{}", message(&newer));
    assert!(message(b"hello").contains("not a .xen"));
    for at in 0..bytes.len() {
        let mut b = bytes.clone();
        b[at] ^= 0x40;
        assert!(xen::from_bytes(&b).is_err(), "flipped byte {at} of {} went unnoticed", bytes.len());
    }
    for n in (0..bytes.len()).step_by(bytes.len() / 53 + 1) { assert!(xen::from_bytes(&bytes[..n]).is_err(), "cut at {n}"); }
}

/// A 3x2 RGBA pattern with a different value in every channel.
fn pattern(float: bool, alpha: f32) -> Image {
    let mut img = Image::generated("p", 3, 2, [0.0; 4], float);
    let v: Vec<f32> = (0..24).map(|i| if i % 4 == 3 { alpha } else { (i as f32 * 9.0) / 255.0 }).collect();
    img.pixels = Some(if float { Pixels::F32(Arc::new(v)) } else { Pixels::U8(Arc::new(v.iter().map(|x| (x * 255.0).round() as u8).collect())) });
    img
}
fn values(i: &Image) -> Vec<f32> { (0..i.height).flat_map(|y| (0..i.width).flat_map(move |x| i.pixel(x, y))).collect() }

#[test]
fn lossless_formats_keep_pixels_and_row_order() {
    let dir = scratch("img");
    for (ext, depth) in [("png", 8), ("tga", 8), ("bmp", 8), ("tif", 8), ("webp", 8), ("png", 16), ("tif", 16)] {
        let img = pattern(depth == 16, 1.0);
        let path = dir.join(format!("a{depth}.{ext}"));
        image::save(&img, &path, &image::SaveOptions { color_depth: depth, color_mode: "RGBA".into(), ..Default::default() }).expect("save");
        let back = image::load(&path).unwrap_or_else(|e| panic!("{ext} {depth}: {e}"));
        assert_eq!((back.width, back.height), (3, 2), "{ext}");
        for (a, b) in values(&img).iter().zip(values(&back)) { assert!((a - b).abs() < 1.0 / 500.0, "{ext} {depth}: {a} {b}"); }
    }
}

#[test]
fn float_formats_convert_colour_and_alpha() {
    let dir = scratch("float");
    // EXR: a float linear image with straight alpha is stored premultiplied.
    let mut img = pattern(true, 0.5);
    img.colorspace = "Linear Rec.709".into();
    for depth in [16, 32] {
        let path = dir.join(format!("a{depth}.exr"));
        image::save(&img, &path, &image::SaveOptions { color_depth: depth, color_mode: "RGBA".into(), ..Default::default() }).expect("exr");
        let back = image::load(&path).expect("load");
        assert_eq!((back.colorspace.as_str(), back.alpha_mode.as_str()), ("Linear Rec.709", "PREMUL"));
        for (i, (a, b)) in values(&img).iter().zip(values(&back)).enumerate() {
            let want = if i % 4 == 3 { *a } else { a * 0.5 };
            assert!((want - b).abs() < 1e-3, "{depth} {i}: {want} {b}");
        }
        // And back to PNG: unpremultiplied and encoded as sRGB.
        let png = dir.join("back.png");
        image::save(&back, &png, &image::SaveOptions { color_mode: "RGBA".into(), ..Default::default() }).expect("png");
        let p = image::load(&png).expect("load").pixel(2, 1);
        let src = img.pixel(2, 1);
        assert!((p[0] - image::linear_to_srgb(src[0])).abs() < 0.01, "{p:?} {src:?}");
        assert!((p[3] - 0.5).abs() < 0.01);
    }
    let mut hdr = pattern(true, 1.0);
    hdr.colorspace = "Linear Rec.709".into();
    let path = dir.join("a.hdr");
    image::save(&hdr, &path, &Default::default()).expect("hdr");
    let back = image::load(&path).expect("load");
    for (a, b) in values(&hdr).iter().zip(values(&back)) { assert!((a - b).abs() < 0.01, "{a} {b}"); }
}

#[test]
fn exr_layers_round_trip() {
    let px: Vec<[f32; 4]> = (0..12).map(|i| [i as f32, i as f32 + 0.5, -(i as f32), 1.0]).collect();
    let layers = [image::ExrLayer { name: "ViewLayer.Combined".into(), channels: "RGBA".into(), pixels: px.clone() }, image::ExrLayer { name: "ViewLayer.Depth".into(), channels: "Z".into(), pixels: px.clone() }];
    let path = scratch("layers").join("l.exr");
    image::write_exr_layers(&path, 4, 3, &layers, 32, "ZIP").expect("write");
    let (w, h, back) = image::read_exr_layers(&std::fs::read(&path).expect("read")).expect("read");
    assert_eq!((w, h, back.len()), (4, 3, 2));
    let get = |n: &str| back.iter().find(|l| l.name == n).expect("layer");
    assert_eq!(get("ViewLayer.Combined").pixels, px);
    assert_eq!(get("ViewLayer.Depth").pixels.iter().map(|p| p[0]).collect::<Vec<_>>(), px.iter().map(|p| p[0]).collect::<Vec<_>>());
}

#[test]
fn broken_images_are_errors() {
    let good = image::encode(&pattern(false, 1.0), "PNG", &Default::default()).expect("png");
    for n in 0..good.len() - 12 { assert!(image::load_bytes("x.png", &good[..n]).is_err(), "cut at {n}"); }
    assert!(image::load_bytes("x.dat", b"nothing here").is_err());
    let exr = image::encode(&pattern(true, 1.0), "OPEN_EXR", &Default::default()).expect("exr");
    for at in 4..exr.len() { let mut b = exr.clone(); b[at] ^= 0xff; let _ = image::load_bytes("x.exr", &b); let _ = image::load_bytes("x.exr", &exr[..at]); }
}

#[test]
fn exr_color_tag_sets_the_color_space() {
    // Saved by Blender from a float image holding linear 0.5: the values are sRGB encoded and tagged so.
    let img = xen_io::image::load(fixture("blender_float.exr")).expect("load");
    assert_eq!(img.colorspace, "sRGB");
    assert!((img.pixel(0, 0)[0] - 0.735).abs() < 2e-3, "{:?}", img.pixel(0, 0));
}
