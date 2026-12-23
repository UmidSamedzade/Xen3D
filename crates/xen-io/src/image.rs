//! Image files. Pixels are RGBA, rows bottom to top (Blender's `Image.pixels`), encoded in the image's colour space.
//!
//! 8-bit files load as `Pixels::U8`; 16-bit, TIFF float, HDR and EXR load as `Pixels::F32`. PNG/TGA/TIFF and friends keep
//! straight alpha; EXR keeps the premultiplied values of the file (`alpha_mode` "PREMUL"). Saving converts between the two
//! and between sRGB and linear when the target format calls for it ("Non-Color" data is never converted).
use crate::util;
use ::image::{codecs, ColorType, ExtendedColorType, ImageEncoder, ImageFormat, ImageReader};
use exr::prelude::{self as ex, ReadChannels, ReadLayers, WritableImage};
use rayon::prelude::*;
use std::{io::Cursor, path::Path, sync::Arc};
use xen_core::{CustomProps, Document, Id, Image, Pixels, PropBag, Result, XenError};

/// How to write an image. Empty strings and zero depth mean "from the path / the image".
#[derive(Clone, Debug)]
pub struct SaveOptions {
    /// Blender's `file_format`: PNG JPEG TARGA TARGA_RAW BMP TIFF WEBP HDR OPEN_EXR OPEN_EXR_MULTILAYER; empty: from the extension.
    pub format: String,
    /// BW, RGB or RGBA; empty: RGBA if the format has alpha and the source file had it, else RGB or BW.
    pub color_mode: String,
    /// 8 or 16 (integer formats; 16 is half for EXR), 32 (EXR float). 0: the format's default (8; EXR 16).
    pub color_depth: u8,
    /// JPEG quality 1..100. WebP is always written lossless.
    pub quality: u8,
    /// PNG compression effort 0..100, as Blender's.
    pub compression: u8,
    /// EXR: NONE ZIP ZIPS PIZ RLE PXR24 B44 B44A.
    pub exr_codec: String,
}
impl Default for SaveOptions { fn default() -> Self { Self { format: String::new(), color_mode: String::new(), color_depth: 0, quality: 90, compression: 15, exr_codec: "ZIP".into() } } }
impl SaveOptions {
    /// From "types/ImageFormatSettings" (only values that were set override the defaults above).
    pub fn from_settings(p: &PropBag) -> Self {
        let d = Self::default();
        Self { format: p.str("file_format").into(), color_mode: p.str("color_mode").into(), color_depth: p.str("color_depth").parse().unwrap_or(0), quality: if p.values.contains_key("quality") { p.i32("quality").clamp(0, 100) as u8 } else { d.quality }, compression: if p.values.contains_key("compression") { p.i32("compression").clamp(0, 100) as u8 } else { d.compression }, exr_codec: if p.str("exr_codec").is_empty() { d.exr_codec } else { p.str("exr_codec").into() } }
    }
}

pub fn srgb_to_linear(c: f32) -> f32 { if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
pub fn linear_to_srgb(c: f32) -> f32 { if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }

/// Loads a file. The image is named after the file ("wood.png") and `filepath` is the path given.
pub fn load(path: impl AsRef<Path>) -> Result<Image> {
    let path = path.as_ref();
    let bytes = util::read(path)?;
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut img = load_bytes(&name, &bytes).map_err(|e| XenError::file(path, e))?;
    img.filepath = path.to_string_lossy().into_owned();
    Ok(img)
}

/// Decodes an image held in memory. `name` becomes the image name; its extension identifies formats without a signature (TGA).
pub fn load_bytes(name: &str, bytes: &[u8]) -> Result<Image> {
    // Third-party decoders should not panic on broken files; if one does, report it as the error it is.
    std::panic::catch_unwind(|| decode(name, bytes)).unwrap_or_else(|_| Err(XenError::invalid(format!("'{name}': the image data is corrupt (decoder failure)"))))
}

fn decode(name: &str, bytes: &[u8]) -> Result<Image> {
    let bad = |m: String| XenError::invalid(format!("'{name}': {m}"));
    if bytes.starts_with(&[0x76, 0x2f, 0x31, 0x01]) { return decode_exr(name, bytes); }
    let format = ::image::guess_format(bytes).ok().or_else(|| Path::new(name).extension().and_then(ImageFormat::from_extension))
        .ok_or_else(|| bad("unknown image format (supported: PNG, JPEG, TGA, BMP, TIFF, WebP, HDR, EXR)".into()))?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = ::image::Limits::default();
    limits.max_alloc = Some(4 << 30);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| bad(e.to_string()))?;
    let (width, height) = (img.width(), img.height());
    let color = img.color();
    let row = width as usize * 4;
    let pixels = match color {
        ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8 => Pixels::U8(Arc::new(flip_rows(&img.into_rgba8().into_raw(), row))),
        ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16 => {
            let v: Vec<f32> = img.into_rgba16().into_raw().par_iter().map(|&x| x as f32 / 65535.0).collect();
            Pixels::F32(Arc::new(flip_rows(&v, row)))
        }
        _ => Pixels::F32(Arc::new(flip_rows(&img.into_rgba32f().into_raw(), row))),
    };
    let linear = matches!(format, ImageFormat::Hdr) || matches!(color, ColorType::Rgb32F | ColorType::Rgba32F);
    Ok(make_image(name, width, height, pixels, if linear { "Linear Rec.709" } else { "sRGB" }, "STRAIGHT", color.channel_count()))
}

fn make_image(name: &str, width: u32, height: u32, pixels: Pixels, colorspace: &str, alpha: &str, channels: u8) -> Image {
    Image { name: name.into(), filepath: String::new(), source: "FILE".into(), width, height, colorspace: colorspace.into(), alpha_mode: alpha.into(), file_channels: channels, pixels: Some(pixels), packed: None, props: PropBag::new("types/Image"), custom: CustomProps::new() }
}

pub(crate) fn flip_rows<T: Copy>(v: &[T], row: usize) -> Vec<T> {
    let mut o = Vec::with_capacity(v.len());
    if row > 0 { for r in v.chunks_exact(row).rev() { o.extend_from_slice(r); } }
    o
}

/// Fills `pixels` of an image from its packed bytes or its file. Settings such as `colorspace` are kept.
pub fn ensure_loaded(doc: &mut Document, id: Id<Image>) -> Result<()> {
    let img = doc.images.get(id).ok_or_else(|| XenError::not_found("image"))?;
    if img.pixels.is_some() { return Ok(()); }
    let loaded = match &img.packed {
        Some(b) => load_bytes(if img.filepath.is_empty() { &img.name } else { &img.filepath }, b)?,
        None if !img.filepath.is_empty() => load(doc.abspath(&img.filepath))?,
        None => return Err(XenError::invalid(format!("image '{}' has neither pixels, packed data nor a file path", img.name))),
    };
    let img = doc.images.get_mut(id).ok_or_else(|| XenError::not_found("image"))?;
    img.width = loaded.width;
    img.height = loaded.height;
    img.file_channels = loaded.file_channels;
    img.pixels = loaded.pixels;
    Ok(())
}

fn format_of(path: &Path, opt: &SaveOptions) -> Result<String> {
    if !opt.format.is_empty() { return Ok(opt.format.clone()); }
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    Ok(match ext.as_str() {
        "png" => "PNG", "jpg" | "jpeg" => "JPEG", "tga" => "TARGA", "bmp" => "BMP", "tif" | "tiff" => "TIFF", "webp" => "WEBP", "hdr" => "HDR", "exr" => "OPEN_EXR",
        _ => return Err(XenError::file(path, "unknown image extension: use png, jpg, tga, bmp, tif, webp, hdr or exr, or set the format")),
    }.into())
}

/// Writes an image atomically.
pub fn save(img: &Image, path: impl AsRef<Path>, opt: &SaveOptions) -> Result<()> {
    let path = path.as_ref();
    let bytes = encode(img, &format_of(path, opt)?, opt).map_err(|e| XenError::file(path, e))?;
    util::write_atomic(path, &bytes)
}

/// Encodes to a file's bytes. `format` is a Blender `file_format` name.
pub fn encode(img: &Image, format: &str, opt: &SaveOptions) -> Result<Vec<u8>> {
    let (w, h) = (img.width, img.height);
    let n = w as usize * h as usize;
    let Some(pixels) = &img.pixels else { return Err(XenError::invalid(format!("image '{}' is not loaded; call ensure_loaded first", img.name))) };
    let len = match pixels { Pixels::U8(v) => v.len(), Pixels::F32(v) => v.len() };
    if n == 0 || len != n * 4 { return Err(XenError::invalid(format!("image '{}' is {w}x{h} but holds {len} values", img.name))); }
    let float_out = matches!(format, "HDR" | "OPEN_EXR" | "OPEN_EXR_MULTILAYER");
    let data = img.colorspace == "Non-Color" || img.colorspace == "Raw";
    let linear_in = img.colorspace.starts_with("Linear") || img.colorspace == "scene_linear";
    let premul_in = img.alpha_mode == "PREMUL";
    let premul_out = matches!(format, "OPEN_EXR" | "OPEN_EXR_MULTILAYER");
    let straight_in = img.alpha_mode == "STRAIGHT";
    let has_alpha_format = matches!(format, "PNG" | "TARGA" | "TARGA_RAW" | "TIFF" | "WEBP" | "OPEN_EXR" | "OPEN_EXR_MULTILAYER");
    let mode = match opt.color_mode.as_str() {
        "" => match img.file_channels { 1 => "BW", 3 => "RGB", _ => "RGBA" },
        "BW" => "BW", "RGB" => "RGB", "RGBA" => "RGBA",
        m => return Err(XenError::invalid(format!("color_mode '{m}' is not BW, RGB or RGBA"))),
    };
    let mode = if mode == "RGBA" && !has_alpha_format { "RGB" } else { mode };
    let depth = match (format, opt.color_depth) {
        ("PNG" | "TIFF", d @ (0 | 8 | 16)) => d.max(8),
        ("OPEN_EXR" | "OPEN_EXR_MULTILAYER", d @ (0 | 16 | 32)) => if d == 0 { 16 } else { d },
        ("HDR", _) => 32,
        ("JPEG" | "TARGA" | "TARGA_RAW" | "BMP" | "WEBP", 0 | 8) => 8,
        ("PNG" | "TIFF" | "OPEN_EXR" | "OPEN_EXR_MULTILAYER" | "JPEG" | "TARGA" | "TARGA_RAW" | "BMP" | "WEBP", d) => return Err(XenError::invalid(format!("{format} cannot be written with {d} bits a channel"))),
        _ => return Err(XenError::unsupported(format!("image format '{format}'"))),
    };
    let convert = |p: [f32; 4]| -> [f32; 4] {
        let mut p = p;
        let a = p[3];
        if premul_in && !premul_out && a > 0.0 && a < 1.0 { for c in &mut p[..3] { *c /= a; } }
        if !data {
            if float_out && !linear_in { for c in &mut p[..3] { *c = srgb_to_linear(*c); } }
            if !float_out && linear_in { for c in &mut p[..3] { *c = linear_to_srgb(c.max(0.0)); } }
        }
        if straight_in && premul_out && a < 1.0 { for c in &mut p[..3] { *c *= a; } }
        p
    };
    let get = |i: usize| -> [f32; 4] { match pixels { Pixels::U8(v) => [0, 1, 2, 3].map(|k| v[i * 4 + k] as f32 / 255.0), Pixels::F32(v) => [0, 1, 2, 3].map(|k| v[i * 4 + k]) } };
    // Top-to-bottom rows of converted pixels.
    let channels = match mode { "BW" => 1, "RGB" => 3, _ => 4 };
    let top = |i: usize| (h as usize - 1 - i / w as usize) * w as usize + i % w as usize;
    let luma = |p: [f32; 4]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
    if float_out {
        if format != "HDR" {
            let px: Vec<[f32; 4]> = (0..n).into_par_iter().map(|i| convert(get(i))).collect();
            let names: &str = match mode { "BW" => "Y", "RGB" => "RGB", _ => "RGBA" };
            let px = if mode == "BW" { px.into_iter().map(|p| { let y = luma(p); [y, y, y, 1.0] }).collect() } else { px };
            return exr_bytes(w, h, &[ExrLayer { name: String::new(), channels: names.into(), pixels: px }], depth, &opt.exr_codec);
        }
        let rgb: Vec<::image::Rgb<f32>> = (0..n).into_par_iter().map(|i| { let p = convert(get(top(i))); ::image::Rgb([p[0], p[1], p[2]]) }).collect();
        let mut out = vec![];
        codecs::hdr::HdrEncoder::new(&mut out).encode(&rgb, w as usize, h as usize).map_err(|e| XenError::invalid(e.to_string()))?;
        return Ok(out);
    }
    // An untouched 8-bit copy keeps the exact bytes.
    let identity = !(premul_in && !premul_out) && (data || !linear_in);
    let mut buf8 = vec![];
    let mut buf16: Vec<u16> = vec![];
    let pick = |p: [f32; 4], k: usize| match (mode, k) { ("BW", _) => luma(p), (_, k) => p[k] };
    let q = |v: f32, max: f32| (v.clamp(0.0, 1.0) * max + 0.5) as u32;
    match (pixels, depth) {
        (Pixels::U8(v), 8) if identity && mode != "BW" => {
            buf8 = Vec::with_capacity(n * channels);
            for r in v.chunks_exact(w as usize * 4).rev() { if channels == 4 { buf8.extend_from_slice(r); } else { for p in r.chunks_exact(4) { buf8.extend_from_slice(&p[..3]); } } }
        }
        (_, 8) => {
            buf8 = vec![0; n * channels];
            buf8.par_chunks_mut(channels).enumerate().for_each(|(i, o)| { let p = convert(get(top(i))); for (k, o) in o.iter_mut().enumerate() { *o = q(pick(p, k), 255.0) as u8; } });
        }
        _ => {
            buf16 = vec![0; n * channels];
            buf16.par_chunks_mut(channels).enumerate().for_each(|(i, o)| { let p = convert(get(top(i))); for (k, o) in o.iter_mut().enumerate() { *o = q(pick(p, k), 65535.0) as u16; } });
        }
    }
    let (bytes, color): (&[u8], ExtendedColorType) = if depth == 16 {
        (bytemuck::cast_slice(&buf16), match channels { 1 => ExtendedColorType::L16, 3 => ExtendedColorType::Rgb16, _ => ExtendedColorType::Rgba16 })
    } else {
        (&buf8, match channels { 1 => ExtendedColorType::L8, 3 => ExtendedColorType::Rgb8, _ => ExtendedColorType::Rgba8 })
    };
    let mut out = vec![];
    let err = |e: ::image::ImageError| XenError::invalid(e.to_string());
    match format {
        "PNG" => {
            use codecs::png::{CompressionType, FilterType};
            let level = (opt.compression as u32 * 9).div_ceil(100).clamp(1, 9) as u8;
            codecs::png::PngEncoder::new_with_quality(&mut out, CompressionType::Level(level), FilterType::Adaptive).write_image(bytes, w, h, color).map_err(err)?;
        }
        "JPEG" => codecs::jpeg::JpegEncoder::new_with_quality(&mut out, opt.quality.clamp(1, 100)).write_image(bytes, w, h, color).map_err(err)?,
        "TARGA" => codecs::tga::TgaEncoder::new(&mut out).write_image(bytes, w, h, color).map_err(err)?,
        "TARGA_RAW" => codecs::tga::TgaEncoder::new(&mut out).disable_rle().write_image(bytes, w, h, color).map_err(err)?,
        "BMP" => codecs::bmp::BmpEncoder::new(&mut out).write_image(bytes, w, h, color).map_err(err)?,
        "WEBP" => {
            if channels == 1 { return Err(XenError::unsupported("BW WebP images; use RGB")); }
            codecs::webp::WebPEncoder::new_lossless(&mut out).write_image(bytes, w, h, color).map_err(err)?
        }
        "TIFF" => {
            let mut c = Cursor::new(vec![]);
            codecs::tiff::TiffEncoder::new(&mut c).write_image(bytes, w, h, color).map_err(err)?;
            out = c.into_inner();
        }
        _ => return Err(XenError::unsupported(format!("image format '{format}'"))),
    }
    Ok(out)
}

/// A PNG file of RGBA bytes, the top row first; without `alpha` that channel is left out.
pub fn png(px: &[u8], w: u32, h: u32, alpha: bool) -> Result<Vec<u8>> {
    use codecs::png::{CompressionType, FilterType, PngEncoder}; let mut out = vec![]; let rgb: Vec<u8>; let (d, c) = if alpha { (px, ExtendedColorType::Rgba8) } else { rgb = px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(); (&rgb[..], ExtendedColorType::Rgb8) };
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive).write_image(d, w, h, c).map_err(|e| XenError::invalid(format!("PNG: {e}")))?; Ok(out)
}

/// One named layer (render pass) of an EXR. `channels` are the channel letters, taken from the pixel components in order
/// ("RGBA", "RGB", "XYZ", "Z"); an empty name writes the bare letters.
#[derive(Clone, Debug)]
pub struct ExrLayer { pub name: String, pub channels: String, /// Rows bottom to top.
    pub pixels: Vec<[f32; 4]> }

/// Writes a multilayer EXR as Blender does: one part with channels "<layer>.<letter>". `depth` 16 (half) or 32 (float).
pub fn write_exr_layers(path: impl AsRef<Path>, width: u32, height: u32, layers: &[ExrLayer], depth: u8, codec: &str) -> Result<()> {
    let path = path.as_ref();
    util::write_atomic(path, &exr_bytes(width, height, layers, depth, codec).map_err(|e| XenError::file(path, e))?)
}
/// The same with one part a layer, as Blender writes unless told to interleave, and `header` as text attributes of the first part.
pub fn write_exr_parts(path: impl AsRef<Path>, layers: &[ExrLayer], size: [u32; 2], depth: u8, codec: &str, header: &[(String, String)], interleave: bool) -> Result<()> {
    let path = path.as_ref(); let make = || -> Result<Vec<u8>> {
        let mut out = if interleave { vec![exr_layer(size[0], size[1], layers, depth, codec)?] } else { layers.iter().map(|l| { let mut e = exr_layer(size[0], size[1], std::slice::from_ref(l), depth, codec)?; e.attributes.layer_name = ex::Text::new_or_none(&l.name); Ok(e) }).collect::<Result<Vec<_>>>()? };
        if let Some(l) = out.first_mut() { for (k, v) in header { if let (Some(k), Some(v)) = (ex::Text::new_or_none(k), ex::Text::new_or_none(v)) { l.attributes.other.insert(k, exr::meta::attribute::AttributeValue::Text(v)); } } }
        let attributes = ex::ImageAttributes::new(ex::IntegerBounds::from_dimensions((size[0] as usize, size[1] as usize))); let mut b = Cursor::new(vec![]); ex::Image::from_layers(attributes, out).write().to_buffered(&mut b).map_err(|e| XenError::invalid(e.to_string()))?; Ok(b.into_inner())
    };
    util::write_atomic(path, &make().map_err(|e| XenError::file(path, e))?)
}

fn exr_layer(w: u32, h: u32, layers: &[ExrLayer], depth: u8, codec: &str) -> Result<ex::Layer<ex::AnyChannels<ex::FlatSamples>>> {
    if depth != 16 && depth != 32 { return Err(XenError::invalid(format!("EXR depth must be 16 or 32, not {depth}"))); }
    let compression = match codec {
        "NONE" => ex::Compression::Uncompressed, "ZIP" => ex::Compression::ZIP16, "ZIPS" => ex::Compression::ZIP1, "PIZ" => ex::Compression::PIZ,
        "RLE" => ex::Compression::RLE, "PXR24" => ex::Compression::PXR24, "B44" => ex::Compression::B44, "B44A" => ex::Compression::B44A,
        c => return Err(XenError::unsupported(format!("EXR codec '{c}'"))),
    };
    let (wu, hu) = (w as usize, h as usize);
    let mut channels = ex::SmallVec::<[ex::AnyChannel<ex::FlatSamples>; 4]>::new();
    for l in layers {
        if l.pixels.len() != wu * hu || wu * hu == 0 { return Err(XenError::invalid(format!("EXR layer '{}' has {} pixels for {w}x{h}", l.name, l.pixels.len()))); }
        if l.channels.is_empty() || l.channels.chars().count() > 4 { return Err(XenError::invalid("an EXR layer needs 1 to 4 channel letters")); }
        for (k, letter) in l.channels.chars().enumerate() {
            let top = (0..wu * hu).map(|i| l.pixels[(hu - 1 - i / wu) * wu + i % wu][k]);
            let samples = if depth == 16 { ex::FlatSamples::F16(top.map(ex::f16::from_f32).collect()) } else { ex::FlatSamples::F32(top.collect()) };
            let name = if l.name.is_empty() { letter.to_string() } else { format!("{}.{letter}", l.name) };
            let name = ex::Text::new_or_none(&name).ok_or_else(|| XenError::invalid(format!("EXR channel name '{name}' must be ASCII and short")))?;
            channels.push(ex::AnyChannel::new(name, samples));
        }
    }
    let encoding = ex::Encoding { compression, blocks: ex::Blocks::ScanLines, line_order: ex::LineOrder::Increasing };
    Ok(ex::Layer::new((wu, hu), ex::LayerAttributes::default(), encoding, ex::AnyChannels::sort(channels)))
}
fn exr_bytes(w: u32, h: u32, layers: &[ExrLayer], depth: u8, codec: &str) -> Result<Vec<u8>> {
    let layer = exr_layer(w, h, layers, depth, codec)?; let mut out = Cursor::new(vec![]);
    ex::Image::from_layer(layer).write().to_buffered(&mut out).map_err(|e| XenError::invalid(e.to_string()))?;
    Ok(out.into_inner())
}

/// Reads every layer of an EXR (parts and "name." channel prefixes), converting samples to f32.
pub fn read_exr_layers(bytes: &[u8]) -> Result<(u32, u32, Vec<ExrLayer>)> {
    let image = ex::read().no_deep_data().largest_resolution_level().all_channels().all_layers().all_attributes()
        .from_buffered(Cursor::new(bytes)).map_err(|e| XenError::invalid(format!("EXR: {e}")))?;
    let mut out: Vec<ExrLayer> = vec![];
    let mut size = None;
    for layer in &image.layer_data {
        let (w, h) = (layer.size.0, layer.size.1);
        if *size.get_or_insert((w, h)) != (w, h) { return Err(XenError::unsupported("EXR parts of different sizes")); }
        let part = layer.attributes.layer_name.as_ref().map(|t| t.to_string()).unwrap_or_default();
        // Group channels by the prefix before the last dot.
        let mut groups: Vec<(String, Vec<(String, &ex::FlatSamples)>)> = vec![];
        for c in &layer.channel_data.list {
            let full = c.name.to_string();
            let (prefix, letter) = full.rsplit_once('.').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((String::new(), full.clone()));
            let prefix = match (part.is_empty(), prefix.is_empty()) { (true, _) => prefix, (false, true) => part.clone(), _ if prefix == part || prefix.starts_with(&format!("{part}.")) => prefix, _ => format!("{part}.{prefix}") };
            match groups.iter_mut().find(|g| g.0 == prefix) { Some(g) => g.1.push((letter, &c.sample_data)), None => groups.push((prefix, vec![(letter, &c.sample_data)])) }
        }
        for (name, mut chans) in groups {
            let rank = |l: &str| match l { "R" | "r" | "X" => 0, "G" | "g" | "Y" => 1, "B" | "b" | "Z" => 2, "A" | "a" => 3, _ => 4 };
            chans.sort_by_key(|c| rank(&c.0));
            if chans.len() > 4 { return Err(XenError::unsupported(format!("EXR layer '{name}' with {} channels", chans.len()))); }
            let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; w * h];
            let names: String = chans.iter().map(|c| c.0.as_str()).collect();
            for (k, (letter, s)) in chans.iter().enumerate() {
                // Colour channels go to their own component; data channels (Z, U, V...) fill in order.
                let slot = if matches!(letter.as_str(), "A" | "a") && names.len() > 1 { 3 } else { k };
                if s.len() != w * h { return Err(XenError::unsupported("subsampled EXR channels")); }
                for (i, v) in s.values_as_f32().enumerate() { pixels[(h - 1 - i / w) * w + i % w][slot] = v; }
            }
            out.push(ExrLayer { name, channels: names, pixels });
        }
    }
    let (w, h) = size.ok_or_else(|| XenError::invalid("EXR without layers"))?;
    Ok((w as u32, h as u32, out))
}

/// What the stored values are, from the header's `colorInteropID` (Blender writes it); untagged files are linear.
fn exr_colorspace(bytes: &[u8]) -> &'static str {
    use exr::meta::attribute::AttributeValue;
    let Ok(meta) = exr::meta::MetaData::read_from_buffered(Cursor::new(bytes), false) else { return "Linear Rec.709" };
    let key = exr::meta::attribute::Text::from("colorInteropID");
    let Some(h) = meta.headers.first() else { return "Linear Rec.709" };
    match h.own_attributes.other.get(&key).or_else(|| h.shared_attributes.other.get(&key)) {
        Some(AttributeValue::Text(t)) if t.to_string().starts_with("srgb_") => "sRGB",
        Some(AttributeValue::Text(t)) if t.to_string() == "data" => "Non-Color",
        _ => "Linear Rec.709",
    }
}

/// An EXR as one image: the unnamed layer, else "Combined", else the first.
fn decode_exr(name: &str, bytes: &[u8]) -> Result<Image> {
    let (w, h, layers) = read_exr_layers(bytes).map_err(|e| XenError::invalid(format!("'{name}': {e}")))?;
    let l = layers.iter().find(|l| l.name.is_empty()).or_else(|| layers.iter().find(|l| l.name.ends_with("Combined"))).or_else(|| layers.first())
        .ok_or_else(|| XenError::invalid(format!("'{name}': EXR without channels")))?;
    let count = l.channels.chars().count() as u8;
    let mut px: Vec<f32> = bytemuck::cast_slice(&l.pixels).to_vec();
    if count == 1 { for p in px.chunks_exact_mut(4) { p[1] = p[0]; p[2] = p[0]; } }
    Ok(make_image(name, w, h, Pixels::F32(Arc::new(px)), exr_colorspace(bytes), "PREMUL", count))
}

