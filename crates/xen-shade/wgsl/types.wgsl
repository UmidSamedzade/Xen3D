// Shared structs; fields, order and size as in src/types.rs, which documents them.
const XEN_MAX_CLOSURES: u32 = 16u;
struct Hit {
  position: vec3<f32>, ray_length: f32,
  normal: vec3<f32>, flags: u32,
  ng: vec3<f32>, u: f32,
  incoming: vec3<f32>, v: f32,
  dpdu: vec3<f32>, instance: u32,
  dpdv: vec3<f32>, prim: u32,
  dpdx: vec3<f32>, ray_depth: u32,
  dpdy: vec3<f32>, diffuse_depth: u32,
  glossy_depth: u32, transparent_depth: u32, transmission_depth: u32, seed: u32,
  time: f32, pad0: f32, pad1: f32, pad2: f32,
}
struct ObjectInfo { to_world: mat4x4<f32>, to_object: mat4x4<f32>, color: vec4<f32>, index: f32, random: f32, pad: vec2<f32> }
struct CameraInfo { to_camera: mat4x4<f32>, to_world: mat4x4<f32>, to_window: mat4x4<f32> }
struct Closure {
  weight: vec3<f32>, kind: u32,
  normal: vec3<f32>, sample_weight: f32,
  tangent: vec3<f32>, alpha_x: f32,
  c0: vec3<f32>, alpha_y: f32,
  c1: vec3<f32>, ior: f32,
  c2: vec3<f32>, energy_scale: f32,
  c3: vec3<f32>, param: f32,
  film_thickness: f32, film_ior: f32, fresnel: u32, extra: f32,
}
struct Closures {
  emission: vec3<f32>, count: u32,
  transparent: vec3<f32>, flags: u32,
  holdout: vec3<f32>, pad: f32,
  normal: vec3<f32>, pad2: f32,
  list: array<Closure, XEN_MAX_CLOSURES>,
}
// What one lobe (or all of them) scatters: value is f * |cos| (for the *_all functions times the weights).
struct BsdfEval { value: vec3<f32>, pdf: f32 }
// label 0: no sample. Bits: 1 transmit, 2 reflect, 4 diffuse, 8 glossy, 16 singular, 32 straight through, 64 ray portal.
struct BsdfSample { wo: vec3<f32>, label: u32, value: vec3<f32>, pdf: f32, roughness: vec2<f32>, eta: f32, lobe: u32 }
