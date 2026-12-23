//! What to render and how well.
use std::time::Duration;
use xen_core::EvalScene;

/// Named after Blender's passes. Values are scene linear; numbers (depth, ids) fill all channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pass { Combined, /// Distance along the view axis; 1e10 where there is nothing.
    Depth, /// World space.
    Normal, Position, /// Colour of the surface without light, as the denoiser uses.
    Albedo, Emission, Ao, ObjectId, MaterialId, Uv,
    /// Light over the colour of the lobes it came through, and those colours.
    DiffuseDirect, DiffuseIndirect, DiffuseColor, GlossyDirect, GlossyIndirect, GlossyColor, TransmissionDirect, TransmissionIndirect, TransmissionColor, VolumeDirect, VolumeIndirect,
    Environment, Mist, /// Pixels moved since the last frame (xy) and to the next (zw).
    Vector, ShadowCatcher, DenoisingDepth, DenoisingNormal, DenoisingSpecular, DenoisingRoughness, /// Before denoising.
    Noisy, Samples, /// By their place in `RenderOptions::light_groups` and `aovs`.
    LightGroup(u8), Aov(u8), /// Object, material or asset; two names and weights each.
    Crypto(u8, u8) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter { Box, Gaussian, BlackmanHarris }

/// Defaults are Blender's; `from_scene` reads the scene's Cycles and output settings.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderOptions {
    pub width: u32, pub height: u32,
    /// Pixels to render: x0, y0, x1, y1 from the bottom left. The rest of the frame stays empty.
    pub crop: Option<[u32; 4]>,
    /// Pixel height over width shapes the picture as in Blender (1, 1: square).
    pub pixel_aspect: [f32; 2],
    pub samples: u32,
    /// Stop sampling a pixel when its error estimate falls below this. None: every pixel gets all samples.
    pub adaptive_threshold: Option<f32>, /// 0: chosen from the threshold.
    pub adaptive_min_samples: u32,
    pub denoise: bool, pub seed: u32,
    pub max_bounces: u32, pub diffuse_bounces: u32, pub glossy_bounces: u32, pub transmission_bounces: u32, pub volume_bounces: u32,
    /// See-through surfaces a path may meet, one more than Blender's setting as Cycles counts them.
    pub transparent_bounces: u32,
    pub min_light_bounces: u32, pub min_transparent_bounces: u32,
    /// 0: no limit.
    pub clamp_direct: f32, pub clamp_indirect: f32,
    /// "Filter Glossy": blurs glossy bounces after a blurry one.
    pub blur_glossy: f32,
    pub caustics_reflective: bool, pub caustics_refractive: bool,
    pub transparent_film: bool, /// Glass smoother than this (as a material's roughness) lets a transparent film show through. None: no glass does.
    pub transparent_glass: Option<f32>, pub exposure: f32, pub filter: Filter, pub filter_width: f32,
    pub passes: Vec<Pass>,
    /// The Ambient Occlusion pass's distance; 0: unlimited.
    pub ao_distance: f32,
    /// Fast GI: after some bounces light comes only from the sky, as far as nothing is near; or some light is added everywhere.
    pub fast_gi: Option<FastGi>, pub time_limit: Option<Duration>,
    /// Motion blur: when the shutter opens and closes, in frames from the scene's.
    pub shutter: Option<[f32; 2]>, /// Rows are read one after the other, top first; the number is the share of the time that each is exposed.
    pub rolling_shutter: Option<f32>,
    pub light_groups: Vec<String>, /// Name, and whether it is a colour.
    pub aovs: Vec<(String, bool)>, pub crypto_levels: u32, /// Start, depth and exponent.
    pub mist: [f32; 3],
}
impl Pass {
    /// What only the CPU renders.
    pub fn is_new(&self) -> bool { !matches!(self, Self::Combined | Self::Depth | Self::Normal | Self::Position | Self::Albedo | Self::Emission | Self::Ao | Self::ObjectId | Self::MaterialId | Self::Uv | Self::ShadowCatcher | Self::Samples) }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FastGi { pub add: bool, pub bounces: u32, pub distance: f32, pub factor: f32 }
impl Default for RenderOptions {
    fn default() -> Self {
        Self { width: 1920, height: 1080, crop: None, pixel_aspect: [1.0; 2], samples: 4096, adaptive_threshold: Some(0.01), adaptive_min_samples: 0, denoise: true, seed: 0, max_bounces: 12, diffuse_bounces: 4, glossy_bounces: 4, transmission_bounces: 12, volume_bounces: 0, transparent_bounces: 9, min_light_bounces: 0, min_transparent_bounces: 0,
            clamp_direct: 0.0, clamp_indirect: 10.0, blur_glossy: 1.0, caustics_reflective: true, caustics_refractive: true, transparent_film: false, transparent_glass: None, exposure: 1.0, filter: Filter::BlackmanHarris, filter_width: 1.5, passes: vec![Pass::Combined], ao_distance: 10.0, fast_gi: None, time_limit: None, shutter: None, rolling_shutter: None, light_groups: vec![], aovs: vec![], crypto_levels: 6, mist: [5.0, 25.0, 1.0] }
    }
}
impl RenderOptions {
    pub fn from_scene(s: &EvalScene) -> Self {
        let (r, c) = (s.doc.scene.get("RenderSettings"), s.doc.scene.get("CyclesRenderSettings")); let u = |k: &str| c.i32(k).max(0) as u32;
        let size = |k: &str| (r.i32(k) as i64 * r.i32("resolution_percentage") as i64 / 100).max(1) as u32; let (width, height) = (size("resolution_x"), size("resolution_y"));
        // Blender's border is measured from the bottom left, in shares of the frame.
        let crop = r.bool("use_border").then(|| { let f = |k: &str, n: u32| (r.f32(k).clamp(0.0, 1.0) * n as f32).round() as u32; [f("border_min_x", width), f("border_min_y", height), f("border_max_x", width), f("border_max_y", height)] }).filter(|b| b[0] < b[2] && b[1] < b[3]);
        let ao = s.doc.scene.world.and_then(|w| s.doc.worlds.get(w)).map_or((10.0, 1.0), |w| { let g = |k: &str, d: f32| w.props.get(&format!("light_settings.{k}")).and_then(|v| v.as_f64()).map_or(d, |v| v as f32); (g("distance", 10.0), g("ao_factor", 1.0)) });
        let eevee = r.str("engine").contains("EEVEE"); let time = c.f32("time_limit");
        let samples = if eevee { s.doc.scene.get("EEVEE").i32("taa_render_samples").max(1) as u32 } else { u("samples").max(1) };
        Self {
            width, height, crop, pixel_aspect: [r.f32("pixel_aspect_x"), r.f32("pixel_aspect_y")], samples, adaptive_threshold: (c.bool("use_adaptive_sampling") && !eevee).then(|| c.f32("adaptive_threshold")), adaptive_min_samples: u("adaptive_min_samples"),
            denoise: c.bool("use_denoising"), seed: if c.bool("use_animated_seed") { (c.i32("seed") as u32).wrapping_add(crate::rng::hash(s.frame as i32 as u32)) } else { c.i32("seed") as u32 },
            max_bounces: u("max_bounces"), diffuse_bounces: u("diffuse_bounces"), glossy_bounces: u("glossy_bounces"), transmission_bounces: u("transmission_bounces"), volume_bounces: u("volume_bounces"), transparent_bounces: u("transparent_max_bounces") + 1, min_light_bounces: u("min_light_bounces"), min_transparent_bounces: u("min_transparent_bounces"),
            clamp_direct: c.f32("sample_clamp_direct"), clamp_indirect: c.f32("sample_clamp_indirect"), blur_glossy: c.f32("blur_glossy"), caustics_reflective: c.bool("caustics_reflective"), caustics_refractive: c.bool("caustics_refractive"),
            transparent_glass: c.bool("film_transparent_glass").then(|| c.f32("film_transparent_roughness")), transparent_film: r.bool("film_transparent"), exposure: c.f32("film_exposure"), filter: match c.str("pixel_filter_type") { "BOX" => Filter::Box, "GAUSSIAN" => Filter::Gaussian, _ => Filter::BlackmanHarris }, filter_width: c.f32("filter_width"),
            passes: vec![Pass::Combined], ao_distance: ao.0, fast_gi: c.bool("use_fast_gi").then(|| FastGi { add: c.str("fast_gi_method") == "ADD", bounces: u("ao_bounces_render"), distance: ao.0, factor: ao.1 }).filter(|g| g.add || g.bounces > 0), light_groups: vec![], aovs: vec![], crypto_levels: 6, mist: [5.0, 25.0, 1.0], time_limit: (time > 0.0).then(|| Duration::from_secs_f32(time)), shutter: xen_core::block::Motion::shutter(&s.doc), rolling_shutter: (c.str("rolling_shutter_type") == "TOP").then(|| c.f32("rolling_shutter_duration")),
        }
    }
    pub fn window(&self) -> [u32; 4] { self.crop.map(|c| [c[0].min(self.width), c[1].min(self.height), c[2].min(self.width), c[3].min(self.height)]).unwrap_or([0, 0, self.width, self.height]) }
}
