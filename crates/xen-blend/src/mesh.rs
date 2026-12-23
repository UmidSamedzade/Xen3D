//! Meshes: attribute storage (5.x), attribute layers (4.x) and the older struct layers (3.x).
use crate::{curve::count, file::*, load::*, map, normals};
use rayon::prelude::*;
use std::borrow::Cow;
use xen_core::*;

/// One attribute as stored. `n` values of a type named as in Blender's Python ("FLOAT_VECTOR"), or "layer 31" for an unknown one.
struct Raw<'a> { name: String, domain: i64, ty: Cow<'static, str>, d: Cow<'a, [u8]>, n: usize }

fn width(ty: &str) -> Option<usize> { Some(match ty { "BOOLEAN" | "INT8" => 1, "INT" | "FLOAT" | "INT16_2D" | "BYTE_COLOR" => 4, "INT32_2D" | "FLOAT2" => 8, "FLOAT_VECTOR" => 12, "FLOAT_COLOR" | "QUATERNION" | "FLOAT4" => 16, "FLOAT4X4" => 64, "STRING" => 256, "UV_STRUCT" => 12, _ => return None }) }

impl<'a> Loader<'a> {
    fn raw_attributes(&self, v: &View<'a>, layers: &[&str], len: &dyn Fn(i64) -> Option<usize>, what: &str) -> Result<Vec<Raw<'a>>> {
        let mut o: Vec<Raw> = vec![];
        for (domain, field) in layers.iter().enumerate() {
            let domain = if *field == "curve_data" { 4 } else { domain as i64 };
            for l in v.array(&format!("{field}.layers"), usize::try_from(v.int(&format!("{field}.totlayer"))).unwrap_or(0))? {
                let name = l.str("name"); let Some(n) = len(domain) else { continue };
                let ty = match l.int("type") {
                    _ if name == "custom_normal" && l.raw("data").is_some_and(|d| d.len() == n * 4) => "INT16_2D",
                    29 | 30 | 10 => "FLOAT", 11 => "INT", 12 => "STRING", 16 => "UV_STRUCT", 17 => "BYTE_COLOR", 20 => "FLOAT4X4", 33 => "INT16_2D", 41 => "INT16_2D", 45 => "INT8", 46 => "INT32_2D", 47 => "FLOAT_COLOR", 48 => "FLOAT_VECTOR", 49 => "FLOAT2", 50 => "BOOLEAN", 52 => "QUATERNION",
                    // Vertex weights, old structs (read apart), caches.
                    0..=7 | 13 | 14 | 25..=28 => continue,
                    36 => { self.note(format!("{what}: the Skin modifier's vertex data is not imported")); continue; }
                    t => { self.note(format!("{what}: a data layer of type {t} ('{name}') is not imported")); continue; }
                };
                let name = match l.int("type") { 41 => "custom_normal".into(), 30 => if domain == 0 { "crease_vert".into() } else { "crease_edge".into() }, 29 => if domain == 0 { "bevel_weight_vert".into() } else { "bevel_weight_edge".into() }, _ => name };
                if n == 0 { continue; } let d = l.raw("data").ok_or_else(|| invalid(format!("{what}: layer '{name}' has no data")))?;
                if d.len() < n * width(ty).unwrap_or(0) { return Err(invalid(format!("{what}: layer '{name}' is too short"))); }
                o.push(Raw { name, domain, ty: ty.into(), d: d.into(), n });
            }
        }
        for a in v.array("attribute_storage.dna_attributes", usize::try_from(v.int("attribute_storage.dna_attributes_num")).unwrap_or(0))? {
            let name = a.str("name"); let domain = a.int("domain"); let ty = map::name_of("parts/Attribute", "data_type", a.int("data_type")); let Some(n) = len(domain) else { continue };
            let Some(w) = width(ty) else { self.note(format!("{what}: attribute '{name}' has the unknown type {}: not imported", a.int("data_type"))); continue };
            if n == 0 { o.push(Raw { name, domain, ty: ty.into(), d: Cow::Borrowed(&[]), n }); continue; }
            let missing = || invalid(format!("{what}: attribute '{name}' has no data")); let s = a.to("data").ok_or_else(missing)?; let d = s.raw("data").ok_or_else(missing)?;
            let single = a.int("storage_type") == 1 || s.int("is_single") != 0;
            let d: Cow<[u8]> = if single { if d.len() < w { return Err(missing()); } self.spend(n, w)?; d[..w].repeat(n).into() } else if d.len() / w >= n { d.into() } else { return Err(invalid(format!("{what}: attribute '{name}' is too short"))) };
            o.push(Raw { name, domain, ty: ty.into(), d, n });
        }
        Ok(o)
    }
    fn data(&self, r: &Raw, what: &str) -> Result<Option<AttrData>> {
        let (d, n) = (&r.d[..], r.n); let w = &r.name;
        Ok(Some(match &*r.ty {
            "BOOLEAN" => AttrData::Bool(d[..n].iter().map(|b| *b != 0).collect()), "INT8" => AttrData::Int(d[..n].iter().map(|b| *b as i8 as i32).collect()),
            "INT" => AttrData::Int(cast(d, n, w)?), "FLOAT" => AttrData::Float(cast(d, n, w)?), "FLOAT2" => AttrData::Float2(cast(d, n, w)?), "FLOAT_VECTOR" => AttrData::Float3(cast(d, n, w)?),
            "FLOAT_COLOR" => AttrData::Color(cast(d, n, w)?), "BYTE_COLOR" => AttrData::ByteColor(cast(d, n, w)?), "QUATERNION" => AttrData::Quat(cast(d, n, w)?),
            "FLOAT4" => { self.note(format!("{what}: attribute '{w}' (4 numbers) is imported as a colour attribute")); AttrData::Color(cast(d, n, w)?) }
            "INT32_2D" => { self.note(format!("{what}: attribute '{w}' (2 integers) is imported as 2 floats")); AttrData::Float2(cast::<[i32; 2]>(d, n, w)?.into_iter().map(|x| Vec2::new(x[0] as f32, x[1] as f32)).collect()) }
            "UV_STRUCT" => AttrData::Float2(cast::<[f32; 3]>(d, n, w)?.into_iter().map(|x| Vec2::new(x[0], x[1])).collect()),
            "STRING" => { self.spend(n, 24)?; AttrData::Str(d.as_chunks::<256>().0.iter().take(n).map(|c| String::from_utf8_lossy(&c[..(c[255] as usize).min(255)]).into_owned()).collect()) }
            t => { self.note(format!("{what}: attribute '{w}' of type {t} is not imported")); return Ok(None); }
        }))
    }
    pub fn attributes(&self, v: &View<'a>, layers: &[&str], len: &dyn Fn(i64) -> Option<usize>, what: &str) -> Result<Vec<(String, i64, AttrData)>> {
        let mut o = vec![]; for r in self.raw_attributes(v, layers, len, what)? { if let Some(d) = self.data(&r, what)? { o.push((r.name, r.domain, d)); } } Ok(o)
    }

    pub fn mesh(&self, v: &View<'a>) -> Result<Mesh> {
        let name = v.id_name(); let what = format!("mesh '{name}'"); let n = [count(v, "totvert")?, count(v, "totedge")?, count(v, "totpoly")?, count(v, "totloop")?]; let [nv, ne, nf, nc] = n;
        let mut m = Mesh { name, custom: self.custom(v, "id.properties"), ..Default::default() };
        let (mut verts, mut edges, mut cv, mut ce) = (vec![], None, None, None); let mut packed = None; let bad = |x: &str| invalid(format!("{what}: {x}"));
        for r in self.raw_attributes(v, &["vdata", "edata", "pdata", "ldata"], &|d| n.get(usize::try_from(d).ok()?).copied(), &what)? {
            match (r.name.as_str(), &*r.ty) {
                ("position", "FLOAT_VECTOR") => verts = cast::<Vec3>(&r.d, nv, "positions")?, (".edge_verts", "INT32_2D") => edges = Some(cast::<[u32; 2]>(&r.d, ne, "edges")?),
                (".corner_vert", "INT") => cv = Some(cast::<u32>(&r.d, nc, "corners")?), (".corner_edge", "INT") => ce = Some(cast::<u32>(&r.d, nc, "corners")?),
                ("custom_normal", "INT16_2D") if r.domain == 3 => packed = Some(cast::<[i16; 2]>(&r.d, nc, "custom normals")?),
                _ => { let domain = [Domain::Point, Domain::Edge, Domain::Face, Domain::Corner][r.domain as usize]; if let Some(data) = self.data(&r, &what)? { m.attributes.insert(r.name, Attribute { domain, data }); } }
            }
        }
        m.face_offsets = if nf == 0 { vec![] } else if v.ptr("poly_offset_indices") != 0 { cast::<u32>(v.raw("poly_offset_indices").unwrap_or(&[]), nf + 1, "face offsets")? } else { vec![] };
        if verts.is_empty() && nv > 0 { self.old_mesh(v, n, &mut m, &mut verts, &mut edges, &mut cv, &mut ce)?; }
        m.positions = verts; m.edges = edges.unwrap_or_default(); m.corner_vert = cv.unwrap_or_default(); m.corner_edge = ce.unwrap_or_default();
        if m.positions.len() != nv || m.edges.len() != ne || m.corner_vert.len() != nc || m.corner_edge.len() != nc { return Err(bad("part of its geometry is missing")); }
        if m.edges.par_iter().any(|e| e[0] as usize >= nv || e[1] as usize >= nv) || m.corner_vert.par_iter().any(|&x| x as usize >= nv) || m.corner_edge.par_iter().any(|&x| x as usize >= ne) { return Err(bad("an edge or corner uses a missing vertex or edge")); }
        if nf > 0 && (m.face_offsets.len() != nf + 1 || m.face_offsets[0] != 0 || m.face_offsets[nf] as usize != nc || m.face_offsets.windows(2).any(|w| w[1] < w[0] + 3)) || nf == 0 && nc > 0 { return Err(bad("its faces do not match its corners")); }

        // UV maps are the 2D corner attributes; which is active is kept by name (5.x, 4.x) or in the layers (3.x).
        m.uv_maps = m.attributes.iter().filter(|(k, a)| a.domain == Domain::Corner && matches!(a.data, AttrData::Float2(_)) && !k.starts_with('.')).map(|(k, _)| k.clone()).collect();
        let at = |s: String| m.uv_maps.iter().position(|u| *u == s);
        let layer = |k: &str| -> Option<usize> { let l = v.array("ldata.layers", count(v, "ldata.totlayer").ok()?).ok()?; let uv: Vec<_> = l.iter().filter(|l| matches!(l.int("type"), 16 | 49)).collect(); let i = usize::try_from(uv.first()?.int(k)).ok()?; at(uv.get(i)?.str("name")) };
        (m.active_uv, m.active_render_uv) = (at(v.str("active_uv_map_attribute")).or_else(|| layer("active")).unwrap_or(0), at(v.str("default_uv_map_attribute")).or_else(|| layer("active_rnd")).unwrap_or(0));
        m.active_color = Some(v.str("active_color_attribute")).filter(|s| m.attributes.contains_key(s));
        m.materials = self.materials(v, "mat", count(v, "totcol")?)?;
        self.weights(v, &mut m, &what)?;

        if self.f.version < 401 {
            let auto = v.int("flag") & 32 != 0;
            if auto { let limit = v.f32("smoothresh"); let f = m.face_normals(); let ec = m.edge_corners(); let faces = m.corner_faces(); let mut s = m.bools("sharp_edge", Domain::Edge).map(|s| s.to_vec()).unwrap_or(vec![false; ne]); for (e, (c, k)) in ec.iter().enumerate() { if *k == 2 && f[faces[c[0] as usize] as usize].dot(f[faces[c[1] as usize] as usize]) < limit.cos() { s[e] = true; } } if s.contains(&true) { m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(s))?; self.note(format!("{what}: Auto Smooth became sharp edges")); } }
            else { packed = None; if m.attributes.shift_remove("sharp_edge").is_some() { self.note(format!("{what}: sharp edges are dropped, because Auto Smooth was off and they had no effect")); } }
        }
        if let Some(p) = packed { let d = normals::decode(&m, &p); m.set_attr("custom_normal", Domain::Corner, AttrData::Float3(d))?; }
        else if let Some(a) = m.attributes.get("custom_normal").filter(|a| a.domain != Domain::Corner) {
            // Free normals on another domain: the same vector for each corner there.
            let from = match a.domain { Domain::Point => m.corner_vert.clone(), Domain::Face => m.corner_faces(), _ => m.corner_edge.clone() }; let d = a.data.gather(&from);
            if matches!(d, AttrData::Float3(_)) { m.set_attr("custom_normal", Domain::Corner, d)?; } else { m.attributes.shift_remove("custom_normal"); }
        }
        if v.ptr("adt") != 0 && (v.ptr("adt>action") != 0 || v.ptr("adt>drivers.first") != 0) { self.note(format!("{what}: animation on the mesh itself is not imported")); }
        if v.ptr("texcomesh") != 0 { self.note(format!("{what}: its texture-space mesh is not imported")); }
        if let Some(k) = v.to("key") { m.shape_keys = Some(self.shape_keys(&k, nv, &what)?); }
        Ok(m)
    }
    pub fn shape_keys(&self, k: &View<'a>, nv: usize, what: &str) -> Result<ShapeKeys> {
        let blocks = k.list("block")?; let total = blocks.len();
        let keys = blocks.iter().map(|b| {
            let name = b.str("name"); let n = count(b, "totelem")?; if n != nv { return Err(invalid(format!("{what}: shape key '{name}' has {n} points for {nv} vertices"))); }
            Ok(ShapeKey { value: b.f32("curval"), slider_min: b.f32("slidermin"), slider_max: b.f32("slidermax"), mute: map::flag(b, "ShapeKey", "mute"), relative_to: usize::try_from(b.int("relative")).ok().filter(|r| *r < total).unwrap_or(0), vertex_group: b.str("vgroup"), positions: cast::<Vec3>(b.raw("data").unwrap_or(&[]), n, "shape key")?, name })
        }).collect::<Result<Vec<_>>>()?;
        Ok(ShapeKeys { relative: map::flag(k, "Key", "use_relative"), eval_time: k.f32("ctime"), keys, anim: self.anim(k, "", &format!("the shape keys of {what}"))? })
    }
    fn weights(&self, v: &View<'a>, m: &mut Mesh, what: &str) -> Result<()> {
        m.vertex_groups = v.list("vertex_group_names")?.iter().map(|g| g.str("name")).collect(); let nv = m.positions.len();
        let layers = v.array("vdata.layers", count(v, "vdata.totlayer")?)?; let Some(l) = layers.iter().find(|l| l.int("type") == 2) else { return Ok(()) };
        if nv == 0 || l.ptr("data") == 0 { return Ok(()); }
        let Some(first) = self.f.find(v.owner, l.ptr("data")) else { return Err(invalid(format!("the weights of {what} are missing"))) };
        let verts = l.array("data", nv)?; let (sw, sp, sn) = match (self.f.struct_named("MDeformWeight"), verts[0].slot("dw"), verts[0].slot("totweight")) { (Some(w), Some(a), Some(b)) => (&self.f.structs[w as usize], a.field.offset, b.field.offset), _ => return Err(invalid(format!("{what} has weights in an unknown form"))) };
        let (Some(og), Some(ow)) = (sw.field("def_nr").map(|f| f.offset), sw.field("weight").map(|f| f.offset)) else { return Err(invalid(format!("{what} has weights in an unknown form"))) };
        // The lists follow each other in the file, so the next block is nearly always the right one.
        let mut hint = first; let mut dropped = 0; let groups = m.vertex_groups.len(); let i32_at = |d: &[u8], p: usize| i32::from_le_bytes(d[p..p + 4].try_into().expect("4 bytes"));
        m.weights = verts.iter().map(|x| {
            let old = u64::from_le_bytes(x.d[sp..sp + 8].try_into().expect("8 bytes")); let n = usize::try_from(i32_at(x.d, sn)).unwrap_or(0); let mut o = VertWeights::new(); if old == 0 || n == 0 { return Ok(o); }
            let b = match self.f.blocks.get(hint as usize + 1) { Some(b) if b.old == old && b.owner == v.owner => hint + 1, _ => self.f.find(v.owner, old).ok_or_else(|| invalid(format!("weights of {what} are missing")))? }; hint = b;
            let d = self.f.bytes(b); if d.len() / sw.size < n { return Err(invalid(format!("weights of {what} are too short"))); }
            for w in d.chunks_exact(sw.size).take(n) { let g = i32_at(w, og); if g < 0 || g as usize >= groups { dropped += 1; continue; }
                if !o.iter().any(|x: &(u16, f32)| x.0 as i32 == g) { o.push((g as u16, f32::from_bits(i32_at(w, ow) as u32))); } }
            Ok(o)
        }).collect::<Result<_>>()?;
        if dropped > 0 { self.note(format!("{what}: {dropped} weights of vertex groups that do not exist are dropped")); }
        Ok(())
    }
    /// Blender 3.x kept vertices, edges, faces and corners as arrays of structs.
    #[allow(clippy::too_many_arguments)]
    fn old_mesh(&self, v: &View<'a>, n: [usize; 4], m: &mut Mesh, verts: &mut Vec<Vec3>, edges: &mut Option<Vec<[u32; 2]>>, cv: &mut Option<Vec<u32>>, ce: &mut Option<Vec<u32>>) -> Result<()> {
        let layer = |field: &str, ty: i64, ptr: &str, n: usize| -> Result<Vec<View<'a>>> {
            for l in v.array(&format!("{field}.layers"), count(v, &format!("{field}.totlayer"))?)? { if l.int("type") == ty { return l.array("data", n); } } v.array(ptr, n)
        };
        let byte = |x: &View, f: &str| x.f32(f) / 255.0; let mut put = |name: &str, domain, data: AttrData, on: bool| { if on && !m.attributes.contains_key(name) { m.attributes.insert(name.into(), Attribute { domain, data }); } };
        let vs = layer("vdata", 0, "mvert", n[0])?; *verts = vs.iter().map(|x| vec3(x.floats("co"))).collect();
        let b: Vec<f32> = vs.iter().map(|x| byte(x, "bweight")).collect(); let on = b.iter().any(|x| *x != 0.0); put("bevel_weight_vert", Domain::Point, AttrData::Float(b), on);
        if edges.is_none() {
            let es = layer("edata", 3, "medge", n[1])?; *edges = Some(es.iter().map(|x| [x.int("v1") as u32, x.int("v2") as u32]).collect());
            for (name, bit) in [("uv_seam", 4), ("sharp_edge", 512)] { let f: Vec<bool> = es.iter().map(|x| x.int("flag") & bit != 0).collect(); let on = f.contains(&true); put(name, Domain::Edge, AttrData::Bool(f), on); }
            for (name, f) in [("crease_edge", "crease"), ("bevel_weight_edge", "bweight")] { let w: Vec<f32> = es.iter().map(|x| byte(x, f)).collect(); let on = w.iter().any(|x| *x != 0.0); put(name, Domain::Edge, AttrData::Float(w), on); }
        }
        if m.face_offsets.is_empty() && n[2] > 0 {
            let ps = layer("pdata", 25, "mpoly", n[2])?; let mut at = 0;
            let mut offsets = vec![0u32]; for p in &ps { if p.int("loopstart") != at { return Err(invalid(format!("mesh '{}' keeps its faces out of order", v.id_name()))); } at += p.int("totloop"); offsets.push(u32::try_from(at).map_err(|_| invalid("a face has a negative size"))?); }
            let mut put = |name: &str, data: AttrData, on: bool| { if on && !m.attributes.contains_key(name) { m.attributes.insert(name.into(), Attribute { domain: Domain::Face, data }); } };
            let s: Vec<bool> = ps.iter().map(|p| p.int("flag") & 1 == 0).collect(); let on = s.contains(&true); put("sharp_face", AttrData::Bool(s), on);
            let i: Vec<i32> = ps.iter().map(|p| p.int("mat_nr") as i32).collect(); let on = i.iter().any(|x| *x != 0) && ps[0].has("mat_nr"); put("material_index", AttrData::Int(i), on);
            m.face_offsets = offsets;
        }
        if cv.is_none() { let ls = layer("ldata", 26, "mloop", n[3])?; *cv = Some(ls.iter().map(|x| x.int("v") as u32).collect()); *ce = Some(ls.iter().map(|x| x.int("e") as u32).collect()); }
        Ok(())
    }
}
