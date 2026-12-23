enable wgpu_binding_array;
struct Globals {
    view: mat4x4f, proj: mat4x4f,
    half_: vec2f, shift: vec2f,
    size: vec2f, ss: f32, ortho: f32,
    near: f32, far: f32, ztop: f32, zbottom: f32,
    style: u32, flags: u32, cavity: f32, xray: f32,
    bg0: vec4f, bg1: vec4f,
    pixel: f32, matcap: u32, floor: u32, tint: u32,
};
struct Object { m: mat4x4f, n0: vec4f, n1: vec4f, n2: vec4f, color: vec4f, id: u32, slots: u32, slot_count: u32, mirrored: u32 };
struct Material { base: vec4f, id_color: vec4f, emission: vec4f, uv0: vec4f, uv1: vec4f, tex: i32, metallic: f32, roughness: f32, clip: u32 };
struct Push { object: u32, mask: u32, color: u32, width: f32, bias: f32, mode: u32 };

const SOLID = 0u; const MATCAP = 1u; const NORMALS = 2u; const FACES = 3u; const UV = 4u; const MATERIAL = 5u; const OBJECT_ID = 6u; const MATERIAL_ID = 7u; const DEPTH = 8u; const ALBEDO = 9u;
const F_OUTLINE = 1u; const F_FLAT = 2u;
const UNLIT = 0x80000000u;

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> objects: array<Object>;
@group(0) @binding(2) var<storage, read> slot_map: array<u32>;
@group(0) @binding(3) var<storage, read> materials: array<Material>;
@group(2) @binding(0) var samp: sampler;
@group(2) @binding(1) var tex: binding_array<texture_2d<f32>>;
var<immediate> push: Push;

struct V {
    @invariant @builtin(position) clip: vec4f,
    @location(0) normal: vec3f, @location(1) uv: vec2f, @location(2) view_pos: vec3f,
    @location(3) @interpolate(flat) slot: u32,
};

fn unoct(e: vec2f) -> vec3f {
    var n = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0); n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}
fn normal_to_world(o: u32, n: vec3f) -> vec3f { return n.x * objects[o].n0.xyz + n.y * objects[o].n1.xyz + n.z * objects[o].n2.xyz; }
fn eye_dir(p: vec3f) -> vec3f { return select(-normalize(p), vec3f(0.0, 0.0, 1.0), g.ortho > 0.5); }

@vertex fn vs_mesh(@location(0) p: vec3f, @location(1) n: vec2f, @location(2) slot: u32, @location(3) uv: vec2f) -> V {
    var o: V;
    let w = objects[push.object].m * vec4f(p, 1.0); let v = g.view * w;
    o.clip = g.proj * v; o.view_pos = v.xyz; o.uv = uv; o.slot = slot;
    o.normal = (g.view * vec4f(normal_to_world(push.object, unoct(n)), 0.0)).xyz;
    return o;
}
fn at_end(i: u32) -> bool { return i == 1u || i == 2u || i == 4u; }
fn on_side(i: u32) -> f32 { return select(-1.0, 1.0, i == 2u || i == 4u || i == 5u); }
// A strand segment as a ribbon that faces the viewer.
@vertex fn vs_strand(@builtin(vertex_index) i: u32, @location(0) a: vec4f, @location(1) b: vec4f, @location(2) uv: vec2f) -> V {
    var o: V;
    let m = objects[push.object].m; let s = length(m[0].xyz);
    let va = (g.view * (m * vec4f(a.xyz, 1.0))).xyz; let vb = (g.view * (m * vec4f(b.xyz, 1.0))).xyz;
    let c = select(va, vb, at_end(i)); let e = eye_dir(c);
    var x = cross(vb - va, e); let l = length(x); x = select(vec3f(1.0, 0.0, 0.0), x / l, l > 1e-20);
    // Never thinner than a sample, or hair breaks into dots.
    let r = max(select(a.w, b.w, at_end(i)) * s, 0.5 * g.pixel * select(-c.z, 1.0, g.ortho > 0.5) / g.ss);
    let p = c + x * on_side(i) * r;
    o.clip = g.proj * vec4f(p, 1.0); o.view_pos = p; o.normal = normalize(e + x * on_side(i) * 0.8); o.uv = uv; o.slot = push.mask;
    return o;
}

fn to_linear(c: vec3f) -> vec3f { return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c < vec3f(0.04045)); }
fn to_srgb(c: vec3f) -> vec3f { let x = clamp(c, vec3f(0.0), vec3f(1.0)); return select(1.055 * pow(x, vec3f(1.0 / 2.4)) - 0.055, x * 12.92, x < vec3f(0.0031308)); }
fn no_uv(uv: vec2f) -> bool { return all(abs(uv) > vec2f(1e29)); }

fn checker(uv: vec2f, w: vec2f) -> vec3f {
    if no_uv(uv) { return vec3f(0.35, 0.02, 0.25); }
    // 8 x 8 tiles a unit; the hue follows u and v, so mirrored and rotated islands show.
    let t = floor(uv * 8.0); let f = fract(uv * 8.0); let odd = (i32(t.x) + i32(t.y)) & 1; let c = fract(uv);
    var col = mix(vec3f(0.75), vec3f(0.25 + 0.6 * c.x, 0.35 + 0.3 * (1.0 - c.x), 0.25 + 0.6 * c.y), 0.75) * select(0.55, 1.0, odd == 1);
    // A bright corner at every tile's origin, longer along u, shows which way the map runs.
    if f.x < 0.42 && f.y < 0.12 || f.x < 0.12 && f.y < 0.25 { col = vec3f(0.9, 0.55, 0.05); }
    let d = min(c, 1.0 - c); if d.x < w.x || d.y < w.y { col = vec3f(0.02); }
    return col;
}

/// Base colour, or the picture in its place.
fn tinted(m: Material, at: vec2f, gx: vec2f, gy: vec2f) -> vec4f {
    var c = m.base;
    if m.tex >= 0 && !no_uv(at) {
        let a = mat2x2f(m.uv0.xy, m.uv0.zw); let uv = a * at + m.uv1.xy;
        let t = textureSampleGrad(tex[m.tex], samp, uv, a * gx, a * gy);
        var rgb = t.rgb; if m.uv1.z > 0.5 { rgb = to_linear(rgb); }
        let outside = m.clip == 1u && (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)));
        c = vec4f(select(rgb, vec3f(0.0), outside), m.base.a);
        if m.uv1.w > 0.5 { c.a *= select(t.a, 0.0, outside); }
    }
    return c;
}

struct Surf { color: vec3f, alpha: f32, n: vec3f, metallic: f32, roughness: f32, id: u32 };
fn surface(v: V, front_: bool) -> Surf {
    let ob = objects[push.object]; let front = front_ != (ob.mirrored == 1u); let e = eye_dir(v.view_pos);
    var s: Surf;
    var n = normalize(v.normal); if !front { n = -n; }
    s.metallic = 0.0; s.roughness = 0.5; s.id = ob.id; s.alpha = 1.0; s.color = vec3f(0.55);
    let m = materials[slot_map[ob.slots + min(v.slot, ob.slot_count - 1u)]];
    let gx = dpdx(v.uv); let gy = dpdy(v.uv);
    switch g.style {
        case SOLID: { if g.tint == 1u { let c = tinted(m, v.uv, gx, gy); s.color = c.rgb; } else if g.tint == 2u { s.color = to_linear(ob.color.rgb) * 0.8; } }
        case NORMALS: { let w = select(-n, n, front) * mat3x3f(g.view[0].xyz, g.view[1].xyz, g.view[2].xyz); s.color = to_linear(0.5 + 0.5 * w); s.id |= UNLIT; }
        case FACES: { s.color = select(vec3f(0.75, 0.03, 0.03), vec3f(0.06, 0.16, 0.8), front); }
        case UV: { s.color = checker(v.uv, abs(gx) + abs(gy)); }
        case OBJECT_ID: { s.color = to_linear(ob.color.rgb); s.id |= UNLIT; }
        case MATERIAL_ID: { s.color = to_linear(m.id_color.rgb); s.id |= UNLIT; }
        case MATERIAL, ALBEDO: {
            let c = tinted(m, v.uv, gx, gy);
            s.color = c.rgb; s.alpha = c.a; s.metallic = m.metallic; s.roughness = m.roughness;
            if any(m.emission.rgb > vec3f(0.0)) && g.style == MATERIAL { s.color = c.rgb * 0.3 + m.emission.rgb * select(vec3f(1.0), c.rgb, m.emission.a > 0.5); s.id |= UNLIT; }
            if g.style == ALBEDO { s.id |= UNLIT; }
        }
        default: {}
    }
    if (g.flags & F_FLAT) != 0u { s.id |= UNLIT; }
    // Interpolated normals may lean away at silhouettes; bend them back so lighting stays smooth.
    let d = dot(n, e); if d < 0.02 { n = normalize(n + e * (0.02 - d)); }
    s.n = n;
    return s;
}

struct G { @location(0) color: vec4f, @location(1) normal: vec4f, @location(2) id: u32 };
@fragment fn fs_g(v: V, @builtin(front_facing) front: bool) -> G {
    let s = surface(v, front); let p = vec2u(v.clip.xy);
    // Partly transparent surfaces drop samples in a 2x2 order; the downsample turns that into a blend.
    if s.alpha < 0.99 && (f32((p.x & 1u) * 2u + ((p.x ^ p.y) & 1u)) + 0.5) * 0.25 > s.alpha { discard; }
    return G(vec4f(s.color, s.roughness), vec4f(s.n, s.metallic), s.id);
}

// --- lighting, in view space, linear output ---
struct Lamp { d: vec3f, c: vec3f };
fn lamp(i: u32) -> Lamp {
    switch i {
        case 0u: { return Lamp(normalize(vec3f(-0.5, 0.62, 0.6)), vec3f(0.66, 0.645, 0.61)); }
        case 1u: { return Lamp(normalize(vec3f(0.85, 0.05, 0.5)), vec3f(0.20, 0.23, 0.27)); }
        default: { return Lamp(normalize(vec3f(0.25, 0.55, -0.8)), vec3f(0.42, 0.45, 0.50)); }
    }
}
fn studio_env(d: vec3f, rough: f32) -> vec3f {
    let soft = 0.06 + rough * 0.7;
    var c = mix(vec3f(0.07, 0.065, 0.06), vec3f(0.42, 0.45, 0.50), smoothstep(-0.5 - soft, 0.6 + soft, d.y));
    for (var i = 0u; i < 3u; i++) { let l = lamp(i); c += l.c * 1.9 * smoothstep(0.88 - soft, 0.90 + soft * 0.4, dot(d, l.d)) * (1.0 - 0.75 * rough); }
    return c;
}
fn solid(n: vec3f, v: vec3f, albedo: vec3f, gloss: f32) -> vec3f {
    var e = mix(vec3f(0.085, 0.08, 0.078), vec3f(0.22, 0.235, 0.255), n.y * 0.5 + 0.5); var s = 0.0;
    for (var i = 0u; i < 3u; i++) { let l = lamp(i); let w = 0.15; e += l.c * max((dot(n, l.d) + w) / (1.0 + w), 0.0); s += l.c.x * pow(max(dot(n, normalize(l.d + v)), 0.0), 48.0); }
    return albedo * e + s * gloss;
}
fn pbr(n: vec3f, v: vec3f, albedo: vec3f, metallic: f32, rough: f32) -> vec3f {
    let f0 = mix(vec3f(0.04), albedo, metallic); let nv = max(dot(n, v), 0.02); let r = max(rough, 0.04);
    // Karis' fit of the split-sum BRDF.
    let q = r * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04); let a = min(q.x * q.x, exp2(-9.28 * nv)) * q.x + q.y; let ab = vec2f(-1.04, 1.04) * a + q.zw;
    return solid(n, v, albedo * (1.0 - metallic), 0.0) + studio_env(reflect(-v, n), r) * (f0 * ab.x + ab.y);
}
fn matcap(n: vec3f, v: vec3f) -> vec3f {
    let r = reflect(-v, n);
    switch g.matcap {
        case 1u: { return studio_env(r, 0.12) * vec3f(0.95, 0.96, 1.0) + 0.02; } // polished metal
        case 2u: { // zebra: breaks in the stripes show breaks in the surface's curvature
            let s = smoothstep(-0.12, 0.12, sin(asin(clamp(r.y, -1.0, 1.0)) * 22.0)); return mix(vec3f(0.015), vec3f(0.85), s) * (0.75 + 0.25 * n.z);
        }
        default: { return solid(n, v, vec3f(0.62, 0.36, 0.25), 0.12) + pow(1.0 - max(dot(n, v), 0.0), 3.0) * vec3f(0.12, 0.08, 0.06); } // clay
    }
}
fn light(n: vec3f, v: vec3f, color: vec3f, metallic: f32, rough: f32) -> vec3f {
    if g.style == MATCAP { return matcap(n, v); }
    if g.style == MATERIAL { return pbr(n, v, color, metallic, rough); }
    return solid(n, v, color, 0.08);
}

// --- x-ray: weighted blended transparency (McGuire and Bavoil 2013) ---
struct Oit { @location(0) accum: vec4f, @location(1) reveal: f32 };
@fragment fn fs_xray(v: V, @builtin(front_facing) front: bool) -> Oit {
    let s = surface(v, front); let e = eye_dir(v.view_pos);
    var c = s.color; if (s.id & UNLIT) == 0u { c = light(s.n, e, s.color, s.metallic, s.roughness); }
    // Edge-on surfaces are longer to look through.
    let a = clamp(g.xray * (0.6 + 0.9 * pow(1.0 - abs(dot(s.n, e)), 2.0)), 0.0, 0.95) * s.alpha;
    let z = clamp((-v.view_pos.z - g.ztop) / max(g.zbottom - g.ztop, 1e-9), 0.0, 1.0); let w = a * max(pow(1.0 - z, 3.0) * 100.0, 0.01);
    return Oit(vec4f(c * w, w), a);
}

// --- shading of the G-buffer ---
@group(1) @binding(0) var t_color: texture_2d<f32>;
@group(1) @binding(1) var t_normal: texture_2d<f32>;
@group(1) @binding(2) var t_id: texture_2d<u32>;
@group(1) @binding(3) var t_depth: texture_depth_2d;
@group(1) @binding(4) var t_reveal: texture_2d<f32>;

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0); }
fn linear_z(d: f32) -> f32 { // distance along the view axis
    if g.ortho > 0.5 { return g.far - d * (g.far - g.near); }
    return g.near * g.far / (d * (g.far - g.near) + g.near);
}
fn view_at(p: vec2f, z: f32) -> vec3f {
    let q = vec2f(p.x / g.size.x * 2.0 - 1.0, 1.0 - p.y / g.size.y * 2.0) * g.half_ + g.shift;
    return vec3f(q * select(z, 1.0, g.ortho > 0.5), -z);
}
fn background(y: f32) -> vec4f { return mix(g.bg0, g.bg1, y / g.size.y); }

@fragment fn fs_shade_xray(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let p = vec2i(at.xy); let bg = background(at.y); let a = textureLoad(t_color, p, 0); let r = textureLoad(t_reveal, p, 0).x;
    if a.a <= 0.0 { return bg; }
    let cover = 1.0 - r + bg.a * r;
    return vec4f((a.rgb / a.a * (1.0 - r) + bg.rgb * bg.a * r) / cover, cover);
}
@fragment fn fs_shade(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let p = vec2i(at.xy); let hi = vec2i(g.size) - 1; let id = textureLoad(t_id, p, 0).x;
    if id == 0u { return background(at.y); }
    let step = i32(g.ss + 0.5);
    var off = array<vec2i, 4>(vec2i(-step, 0), vec2i(step, 0), vec2i(0, step), vec2i(0, -step)); // left right down up
    var edge = false; let z = linear_z(textureLoad(t_depth, p, 0));
    var zn: array<f32, 4>; var nn: array<vec3f, 4>; var same: array<bool, 4>;
    for (var i = 0; i < 4; i++) {
        let q = clamp(p + off[i], vec2i(0), hi); let d = textureLoad(t_depth, q, 0);
        if d <= 0.0 { zn[i] = 1e30; } else { zn[i] = linear_z(d); }
        nn[i] = textureLoad(t_normal, q, 0).xyz; same[i] = textureLoad(t_id, q, 0).x == id;
    }
    let px = g.pixel * select(z, 1.0, g.ortho > 0.5);
    let n4 = textureLoad(t_normal, p, 0); let n = normalize(n4.xyz); let pos = view_at(at.xy, z); let v = eye_dir(pos);
    let base = textureLoad(t_color, p, 0);
    if g.style == DEPTH { let t = clamp((z - g.ztop) / max(g.zbottom - g.ztop, 1e-9), 0.0, 1.0); return vec4f(to_linear(vec3f(1.0 - 0.92 * t)), 1.0); }
    // Depth steps beyond what the surface's own tilt explains are breaks.
    let brk = 6.0 * px + 4.0 * px / max(dot(n, v), 0.05);
    for (var i = 0; i < 4; i++) { if (!same[i] && zn[i] >= z) || zn[i] - z > brk { edge = true; } }
    var c = base.rgb;
    if (id & UNLIT) == 0u {
        c = light(n, v, base.rgb, n4.w, base.a);
        if g.cavity > 0.0 {
            // Curvature from neighbouring normals: ridges catch light, creases go dark.
            var k = 0.0;
            if same[0] && same[1] && abs(zn[0] + zn[1] - 2.0 * z) < brk { k += nn[1].x - nn[0].x; }
            if same[2] && same[3] && abs(zn[2] + zn[3] - 2.0 * z) < brk { k += nn[3].y - nn[2].y; }
            k = clamp(k * 0.5, -0.8, 0.8); c *= 1.0 + g.cavity * select(k * 0.9, k * 0.6, k > 0.0);
            c += g.cavity * max(k, 0.0) * 0.10;
            // Occlusion within a fixed distance on screen. Four rotations over each 2x2 block average out in the downsample, without noise.
            let rad = 26.0 * px; var occ = 0.0; let turn = f32((p.x & 1) + 2 * (p.y & 1)) * 0.3927;
            for (var i = 0; i < 12; i++) {
                let r = sqrt((f32(i) + 0.5) / 12.0); let a = f32(i) * 2.39996 + turn; let o = vec2f(cos(a), sin(a)) * r * 26.0 * g.ss;
                let q = clamp(p + vec2i(o), vec2i(0), hi); let d = textureLoad(t_depth, q, 0); if d <= 0.0 { continue; }
                let w = view_at(vec2f(q) + 0.5, linear_z(d)) - pos; let l = length(w); if l <= 0.0 { continue; }
                occ += max(dot(w / l, n) - 0.12, 0.0) * clamp(1.6 - l / rad, 0.0, 1.0);
            }
            c *= 1.0 - g.cavity * min(occ / 12.0 * 2.2, 0.75);
        }
    }
    if (g.flags & F_OUTLINE) != 0u && edge { c *= 0.25; } else if (g.flags & F_OUTLINE) != 0u && g.style == SOLID {
        // A faint line along creases and small steps: seen straight on, faces of one direction have one shade.
        var turn = 0.0; for (var i = 0; i < 4; i++) { if same[i] { turn = max(turn, length(normalize(nn[i]) - n)); } }
        var rise = 0.0; if same[0] && same[1] { rise = abs(zn[0] + zn[1] - 2.0 * z); } if same[2] && same[3] { rise = max(rise, abs(zn[2] + zn[3] - 2.0 * z)); }
        c *= 1.0 - 0.45 * max(smoothstep(0.35, 0.8, turn), smoothstep(1.0, 2.5, rise / px * max(dot(n, v), 0.05)));
    }
    return vec4f(max(c, vec3f(0.0)), 1.0);
}

// --- lines ---
struct L { @builtin(position) clip: vec4f, @location(0) @interpolate(flat) color: vec4f };
@vertex fn vs_line(@builtin(vertex_index) i: u32, @location(0) a: vec3f, @location(1) b: vec3f, @location(2) f: u32) -> L {
    var o: L; o.clip = vec4f(2.0, 2.0, 2.0, 1.0); o.color = vec4f(0.0);
    if push.mode == 0u && (f & push.mask) == 0u { return o; }
    var p = vec3f(0.0); var q = vec3f(0.0);
    if push.mode == 0u { let m = objects[push.object].m; p = (g.view * (m * vec4f(a, 1.0))).xyz; q = (g.view * (m * vec4f(b, 1.0))).xyz; } else { p = (g.view * vec4f(a, 1.0)).xyz; q = (g.view * vec4f(b, 1.0)).xyz; }
    let near = -g.near - 1e-4 * abs(g.near); if p.z > near && q.z > near { return o; }
    if p.z > near { p = mix(p, q, (near - p.z) / (q.z - p.z)); } else if q.z > near { q = mix(q, p, (near - q.z) / (p.z - q.z)); }
    // Towards the eye by a few pixels' worth, which does not move the line on screen.
    if g.ortho > 0.5 { p.z += push.bias * g.pixel; q.z += push.bias * g.pixel; } else { let k = 1.0 - push.bias * g.pixel; p *= k; q *= k; }
    let cp = g.proj * vec4f(p, 1.0); let cq = g.proj * vec4f(q, 1.0);
    let sp = cp.xy / cp.w * 0.5 * g.size; let sq = cq.xy / cq.w * 0.5 * g.size;
    var t = sq - sp; let l = length(t); t = select(vec2f(1.0, 0.0), t / l, l > 1e-6);
    let hw = push.width * g.ss * 0.5;
    let c = select(cp, cq, at_end(i)); let s = select(sp, sq, at_end(i)) + (t * select(-0.5, 0.5, at_end(i)) + vec2f(-t.y, t.x) * on_side(i)) * hw;
    o.clip = vec4f(s / (0.5 * g.size) * c.w, clamp(c.z, 0.0, c.w), c.w);
    let col = unpack4x8unorm(select(push.color, f, push.mode == 1u)); o.color = vec4f(to_linear(col.rgb), col.a);
    // Dense wires fade instead of turning the surface black.
    if push.mode == 0u && push.mask == 16u { o.color.a *= clamp(l / g.ss / (4.0 * push.width), 0.12, 1.0); }
    return o;
}
@fragment fn fs_line(v: L) -> @location(0) vec4f { return v.color; }

// --- averaging the samples of each pixel ---
@fragment fn fs_down(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let k = i32(g.ss + 0.5); let o = vec2i(at.xy) * k; var s = vec4f(0.0);
    for (var y = 0; y < k; y++) { for (var x = 0; x < k; x++) { let c = textureLoad(t_color, o + vec2i(x, y), 0); s += vec4f(clamp(c.rgb, vec3f(0.0), vec3f(1.0)) * c.a, c.a); } }
    if s.a <= 0.0 { return vec4f(0.0); }
    return vec4f(to_srgb(s.rgb / s.a), s.a / f32(k * k));
}

// --- marks: what an editor draws over the scene. push.mode bits: 1 lit by a lamp beside the viewer, 2 round dots ---
fn nearer(p: vec3f) -> vec3f { if g.ortho > 0.5 { return p + vec3f(0.0, 0.0, push.bias * g.pixel); } return p * (1.0 - push.bias * g.pixel); }
struct Face { @builtin(position) clip: vec4f, @location(0) color: vec4f, @location(1) view_pos: vec3f };
@vertex fn vs_face(@location(0) p: vec3f, @location(1) f: u32) -> Face {
    var o: Face; let v = nearer((g.view * vec4f(p, 1.0)).xyz); let c = unpack4x8unorm(f);
    o.clip = g.proj * vec4f(v, 1.0); o.view_pos = v; o.color = vec4f(to_linear(c.rgb), c.a); return o;
}
@fragment fn fs_face(v: Face) -> @location(0) vec4f {
    let n = normalize(cross(dpdx(v.view_pos), dpdy(v.view_pos))); let l = 0.35 + 0.65 * abs(dot(n, normalize(vec3f(-0.4, 0.5, 0.77))));
    return vec4f(v.color.rgb * select(1.0, l, (push.mode & 1u) != 0u), v.color.a);
}
struct Dot { @builtin(position) clip: vec4f, @location(0) @interpolate(flat) color: vec4f, @location(1) at: vec2f };
@vertex fn vs_dot(@builtin(vertex_index) i: u32, @location(0) p: vec3f, @location(1) f: u32) -> Dot {
    var o: Dot; let v = nearer((g.view * vec4f(p, 1.0)).xyz); let c = g.proj * vec4f(v, 1.0); let col = unpack4x8unorm(f);
    o.at = vec2f(select(-1.0, 1.0, at_end(i)), on_side(i)); o.color = vec4f(to_linear(col.rgb), col.a); o.clip = vec4f(2.0, 2.0, 2.0, 1.0);
    if g.ortho < 0.5 && v.z > -g.near { return o; }
    o.clip = vec4f(c.xy + o.at * push.width * g.ss / g.size * c.w, clamp(c.z, 0.0, c.w), c.w); return o;
}
@fragment fn fs_dot(v: Dot) -> @location(0) vec4f { if (push.mode & 2u) != 0u && length(v.at) > 1.0 { discard; } return v.color; }

// --- the floor: a grid without end, lines ten times further apart appearing as one moves away. g.floor: the axis it stands across ---
fn rules(uv: vec2f, w: vec2f, cell: f32) -> f32 { let a = abs(fract(uv / cell - 0.5) - 0.5) * cell / w; return 1.0 - min(min(a.x, a.y), 1.0); }
@fragment fn fs_floor(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let back = transpose(mat3x3f(g.view[0].xyz, g.view[1].xyz, g.view[2].xyz)); let q = view_at(at.xy, 1.0);
    let o = back * (select(vec3f(0.0), vec3f(q.xy, 0.0), g.ortho > 0.5) - g.view[3].xyz); let d = back * select(q, vec3f(0.0, 0.0, -1.0), g.ortho > 0.5);
    let k = g.floor; let slope = select(d[k], 1e-9, abs(d[k]) < 1e-9); let t = -o[k] / slope; let p = o + d * t;
    let u = select(0u, 1u, k == 0u); let v = select(2u, 1u, k == 2u); let uv = vec2f(p[u], p[v]);
    // How much of the plane a pixel covers, from the ray itself: derivatives break at the horizon.
    let step = g.pixel * select(abs(t), 1.0, g.ortho > 0.5) / g.ss * g.ss; let lean = abs(normalize(d)[k]); let w = vec2f(step) * (1.0 + (1.0 / max(lean, 1e-4) - 1.0) * abs(normalize(vec2f(d[u], d[v]) + 1e-12)));
    if g.ortho < 0.5 && t <= g.near { return vec4f(0.0); }
    let z = textureLoad(t_depth, vec2i(at.xy), 0); if z > 0.0 && linear_z(z) < t * select(0.99995, 1.0, g.ortho > 0.5) - 1e-5 { return vec4f(0.0); }
    let lod = log2(length(w) * 9.0) / log2(10.0) + 1.0; let part = fract(lod); let cell = pow(10.0, floor(lod));
    let a = max(max(rules(uv, w, cell) * (1.0 - part) * 0.35, rules(uv, w, cell * 10.0) * mix(0.6, 0.35, part)), rules(uv, w, cell * 100.0) * 0.6);
    let fade = smoothstep(0.01, 0.16, lean); var c = vec4f(vec3f(0.135), a * fade);
    var axis = array<vec3f, 3>(vec3f(0.62, 0.055, 0.075), vec3f(0.22, 0.46, 0.035), vec3f(0.045, 0.19, 0.68));
    let along = 1.0 - min(abs(uv) / (w * 1.1), vec2f(1.0)); if along.y > 0.0 { c = vec4f(axis[u], max(along.y * 0.9, c.a) * fade); } if along.x > along.y { c = vec4f(axis[v], max(along.x * 0.9, c.a) * fade); }
    return c;
}

// --- outlines of chosen objects: their numbers go into a mask, whose borders are drawn. push.color: number, chosen first ---
@fragment fn fs_mask(v: V) -> @location(0) vec4f {
    let z = textureLoad(t_depth, vec2i(v.clip.xy), 0); return vec4f(f32(push.mask) / 255.0, f32(push.color) / 255.0, select(0.0, 1.0, v.clip.z >= z * 0.9999 - 1e-7), 1.0);
}
@fragment fn fs_outline(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let p = vec2i(at.xy); let hi = vec2i(g.size) - 1; let me = textureLoad(t_color, p, 0); let r = i32(g.ss + 0.5); var best = me; var edge = false;
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 0.7853982; let o = vec2i(round(vec2f(cos(a), sin(a)) * f32(r) * 1.4)); let c = textureLoad(t_color, clamp(p + o, vec2i(0), hi), 0);
        if c.r != me.r { edge = true; if c.r > 0.0 && (best.r == 0.0 || c.b > best.b || c.g > best.g) { best = c; } }
    }
    if !edge { return vec4f(0.0); }
    return vec4f(select(vec3f(0.85, 0.13, 0.0), vec3f(1.0, 0.40, 0.05), best.g > 0.5), select(0.28, 1.0, best.b > 0.5));
}
