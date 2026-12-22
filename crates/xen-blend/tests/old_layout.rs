//! The layout of Blender 3.x and 4.x files, from a file written here: small block headers, structs for vertices, edges, faces and corners, Auto Smooth,
//! and actions with a plain curve list. No old Blender was at hand, so this checks the reader against the published layout, not against a real file.
use xen_core::*;

const DNA: &[(&str, &[&str])] = &[
    ("Link", &["void *next", "void *prev"]), ("ListBase", &["void *first", "void *last"]),
    ("ID", &["void *next", "void *prev", "ID *newid", "void *lib", "char name[66]", "short flag", "int us", "void *properties"]),
    ("CustomDataLayer", &["int type", "int offset", "int flag", "int active", "int active_rnd", "int active_clone", "int active_mask", "int uid", "char name[64]", "void *data"]),
    ("CustomData", &["CustomDataLayer *layers", "int totlayer", "int maxlayer"]),
    ("MVert", &["float co[3]", "char flag", "char bweight", "char _pad[2]"]), ("MEdge", &["int v1", "int v2", "char crease", "char bweight", "short flag"]), ("MPoly", &["int loopstart", "int totloop", "short mat_nr", "char flag", "char _pad"]), ("MLoop", &["int v", "int e"]), ("MLoopUV", &["float uv[2]", "int flag"]),
    ("bDeformGroup", &["bDeformGroup *next", "bDeformGroup *prev", "char name[64]", "char flag", "char _pad0[7]"]), ("MDeformWeight", &["int def_nr", "float weight"]), ("MDeformVert", &["MDeformWeight *dw", "int totweight", "int flag"]),
    ("Mesh", &["ID id", "Material **mat", "int totvert", "int totedge", "int totpoly", "int totloop", "CustomData vdata", "CustomData edata", "CustomData pdata", "CustomData ldata", "ListBase vertex_group_names", "short flag", "short totcol", "float smoothresh"]),
    ("Material", &["ID id", "float r", "float g", "float b", "float a", "float metallic", "float roughness"]),
    ("Object", &["ID id", "AnimData *adt", "short type", "short partype", "char _pad[4]", "Object *parent", "void *data", "float loc[3]", "float rot[3]", "float quat[4]", "float size[3]", "float parentinv[4][4]", "short rotmode", "short _pad2", "int totcol"]),
    ("AnimData", &["bAction *action"]), ("bAction", &["ID id", "ListBase curves", "int flag", "int _pad"]), ("BezTriple", &["float vec[3][3]", "float alfa", "float weight", "float radius", "char ipo", "char h1", "char h2", "char f1", "char f2", "char f3", "char hide", "char easing"]),
    ("FCurve", &["FCurve *next", "FCurve *prev", "ListBase modifiers", "BezTriple *bezt", "int totvert", "short flag", "short extend", "int array_index", "int _pad", "char *rna_path"]),
];
fn base(t: &str) -> usize { match t { "char" | "void" => 1, "short" => 2, "int" | "float" => 4, s => DNA.iter().find(|x| x.0 == s).unwrap().1.iter().map(|f| field(f).1).sum() } }
/// (name, size) of "type *name[2]".
fn field(f: &str) -> (&str, usize) { let (t, n) = f.split_once(' ').unwrap(); let k: usize = n.split('[').skip(1).map(|x| x.trim_end_matches(']').parse::<usize>().unwrap()).product(); let name = n.trim_start_matches('*'); (name.split('[').next().unwrap(), if n.starts_with('*') { 8 } else { base(t) } * k) }

struct File(Vec<u8>);
impl File {
    fn block(&mut self, code: &[u8; 4], st: &str, old: u64, count: usize, d: &[u8]) { self.0.extend(code); self.0.extend((d.len() as i32).to_le_bytes()); self.0.extend(old.to_le_bytes()); self.0.extend((DNA.iter().position(|x| x.0 == st).unwrap() as i32).to_le_bytes()); self.0.extend((count as i32).to_le_bytes()); self.0.extend(d); }
    fn dna(&mut self) {
        let mut names: Vec<&str> = vec![]; let mut types = vec!["char", "short", "int", "float", "void"]; types.extend(DNA.iter().map(|x| x.0));
        for f in DNA.iter().flat_map(|x| x.1) { let n = f.split_once(' ').unwrap().1; if !names.contains(&n) { names.push(n); } }
        let mut d = b"SDNANAME".to_vec(); let pad = |d: &mut Vec<u8>| while !d.len().is_multiple_of(4) { d.push(0) }; let list = |d: &mut Vec<u8>, l: &[&str]| { d.extend((l.len() as u32).to_le_bytes()); for s in l { d.extend(s.bytes()); d.push(0); } pad(d); };
        list(&mut d, &names); d.extend(b"TYPE"); list(&mut d, &types); d.extend(b"TLEN"); for t in &types { d.extend((if *t == "void" { 0 } else { base(t) } as u16).to_le_bytes()); } pad(&mut d); d.extend(b"STRC"); d.extend((DNA.len() as u32).to_le_bytes());
        for (s, f) in DNA { d.extend((types.iter().position(|t| t == s).unwrap() as u16).to_le_bytes()); d.extend((f.len() as u16).to_le_bytes()); for x in *f { let (t, n) = x.split_once(' ').unwrap(); d.extend((types.iter().position(|y| *y == t).unwrap() as u16).to_le_bytes()); d.extend((names.iter().position(|y| *y == n).unwrap() as u16).to_le_bytes()); } }
        self.block(b"DNA1", "Link", 1, 1, &d); self.block(b"ENDB", "Link", 0, 0, &[]);
    }
}
/// A struct filled by name: "vdata.layers" reaches into nested ones.
struct S(&'static str, Vec<u8>);
impl S {
    fn new(t: &'static str) -> Self { S(t, vec![0; base(t)]) }
    fn at(t: &str, path: &str) -> usize { let (head, rest) = path.split_once('.').map_or((path, None), |(a, b)| (a, Some(b))); let mut o = 0; for f in DNA.iter().find(|x| x.0 == t).unwrap().1 { let (n, s) = field(f); if n == head { return o + rest.map_or(0, |r| S::at(f.split_once(' ').unwrap().0, r)); } o += s; } panic!("{t}.{path}") }
    fn put(mut self, path: &str, d: &[u8]) -> Self { let o = S::at(self.0, path); self.1[o..o + d.len()].copy_from_slice(d); self }
    fn int(self, p: &str, v: i32) -> Self { self.put(p, &v.to_le_bytes()) } fn short(self, p: &str, v: i16) -> Self { self.put(p, &v.to_le_bytes()) } fn ptr(self, p: &str, v: u64) -> Self { self.put(p, &v.to_le_bytes()) }
    fn floats(self, p: &str, v: &[f32]) -> Self { let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect(); self.put(p, &b) }
}
fn many(l: Vec<S>) -> Vec<u8> { l.into_iter().flat_map(|s| s.1).collect() }

#[test]
fn a_3x_file_is_read() {
    // A tent: two quads folded by 90 degrees along the edge 1-2, with Auto Smooth at 30 degrees.
    let co = [[0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [1.0, 2.0, 1.0], [0.0, 2.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]]; let edges = [(0, 1), (1, 2), (2, 3), (3, 0), (1, 4), (4, 5), (5, 2)]; let loops = [(0, 0), (1, 1), (2, 2), (3, 3), (1, 4), (4, 5), (5, 6), (2, 1)];
    let mut f = File(b"BLENDER-v306".to_vec());
    let layer = |ty: i32, name: &str, data: u64| S::new("CustomDataLayer").int("type", ty).put("name", name.as_bytes()).ptr("data", data);
    let id = |s: S, n: &str| s.put("id.name", n.as_bytes());
    f.block(b"MA\0\0", "Material", 900, 1, &id(S::new("Material"), "MASteel").floats("roughness", &[0.25]).1);
    let m = id(S::new("Mesh"), "METent").ptr("mat", 101).int("totvert", 6).int("totedge", 7).int("totpoly", 2).int("totloop", 8).ptr("vdata.layers", 110).int("vdata.totlayer", 2).ptr("edata.layers", 120).int("edata.totlayer", 1).ptr("pdata.layers", 130).int("pdata.totlayer", 1).ptr("ldata.layers", 140).int("ldata.totlayer", 3)
        .ptr("vertex_group_names.first", 150).short("flag", 32).short("totcol", 2).floats("smoothresh", &[30f32.to_radians()]);
    f.block(b"ME\0\0", "Mesh", 100, 1, &m.1); f.block(b"DATA", "Link", 101, 1, &[900u64.to_le_bytes(), 0u64.to_le_bytes()].concat());
    f.block(b"DATA", "CustomDataLayer", 110, 2, &many(vec![layer(0, "", 111), layer(2, "", 112)])); f.block(b"DATA", "MVert", 111, 6, &many(co.iter().map(|c| S::new("MVert").floats("co", c)).collect()));
    f.block(b"DATA", "MDeformVert", 112, 6, &many((0..6).map(|i| if i == 4 { S::new("MDeformVert").ptr("dw", 113).int("totweight", 1) } else { S::new("MDeformVert") }).collect())); f.block(b"DATA", "MDeformWeight", 113, 1, &S::new("MDeformWeight").floats("weight", &[0.75]).1);
    f.block(b"DATA", "CustomDataLayer", 120, 1, &layer(3, "", 121).1); f.block(b"DATA", "MEdge", 121, 7, &many(edges.iter().enumerate().map(|(i, e)| S::new("MEdge").int("v1", e.0).int("v2", e.1).put("crease", &[if i == 2 { 255 } else { 0 }]).short("flag", if i == 5 { 4 } else { 0 })).collect()));
    f.block(b"DATA", "CustomDataLayer", 130, 1, &layer(25, "", 131).1); f.block(b"DATA", "MPoly", 131, 2, &many((0..2).map(|i| S::new("MPoly").int("loopstart", i * 4).int("totloop", 4).short("mat_nr", i as i16).put("flag", &[1])).collect()));
    f.block(b"DATA", "CustomDataLayer", 140, 3, &many(vec![layer(26, "", 141), layer(16, "First", 142), layer(16, "Main", 143).int("active", 0)].into_iter().enumerate().map(|(i, l)| if i > 0 { l.int("active", 1).int("active_rnd", 0) } else { l }).collect()));
    f.block(b"DATA", "MLoop", 141, 8, &many(loops.iter().map(|l| S::new("MLoop").int("v", l.0).int("e", l.1)).collect())); for p in [142, 143] { f.block(b"DATA", "MLoopUV", p, 8, &many((0..8).map(|i| S::new("MLoopUV").floats("uv", &[i as f32, p as f32])).collect())); }
    f.block(b"DATA", "bDeformGroup", 150, 1, &S::new("bDeformGroup").put("name", b"tip").1);
    let mut inverse = Mat4::IDENTITY.to_cols_array(); inverse[12] = 5.0;
    f.block(b"OB\0\0", "Object", 200, 1, &id(S::new("Object"), "OBTent").ptr("adt", 201).short("type", 1).ptr("data", 100).floats("loc", &[1.0, 2.0, 3.0]).floats("size", &[1.0, 1.0, 1.0]).floats("parentinv", &inverse).short("rotmode", 1).1); f.block(b"DATA", "AnimData", 201, 1, &S::new("AnimData").ptr("action", 300).1);
    f.block(b"AC\0\0", "bAction", 300, 1, &id(S::new("bAction"), "ACMove").ptr("curves.first", 301).1); f.block(b"DATA", "FCurve", 301, 1, &S::new("FCurve").ptr("bezt", 302).int("totvert", 2).int("array_index", 1).ptr("rna_path", 303).1);
    f.block(b"DATA", "BezTriple", 302, 2, &many((0..2).map(|i| S::new("BezTriple").floats("vec", &[0.0, 0.0, 0.0, 1.0 + 9.0 * i as f32, i as f32 * 4.0]).put("ipo", &[2])).collect())); f.block(b"DATA", "Link", 303, 1, b"location\0"); f.dna();

    let (d, notes) = xen_blend::load_bytes(f.0).unwrap(); let m = d.meshes.iter().next().unwrap().1; m.validate().unwrap();
    assert_eq!((m.verts_len(), m.edges_len(), m.faces_len(), m.corners_len()), (6, 7, 2, 8)); assert_eq!(m.positions[5], Vec3::new(2.0, 2.0, 0.0)); assert!((m.area() - 2.0 * 8f64.sqrt()).abs() < 1e-6);
    assert_eq!(m.uv_maps, ["First", "Main"]); assert_eq!((m.active_uv, m.active_render_uv), (1, 0)); assert_eq!(m.uv("Main").unwrap()[3], Vec2::new(3.0, 143.0));
    assert_eq!(m.weights[4].as_slice(), [(0, 0.75)]); assert_eq!(m.vertex_groups, ["tip"]); assert_eq!(m.ints("material_index", Domain::Face).unwrap(), [0, 1]); assert_eq!(m.materials[0], d.materials.ids().first().copied()); assert_eq!(m.materials[1], None);
    assert_eq!(m.floats("crease_edge", Domain::Edge).unwrap()[2], 1.0); assert!(m.bools("uv_seam", Domain::Edge).unwrap()[5]); assert_eq!(m.bools("sharp_edge", Domain::Edge).unwrap(), [false, true, false, false, false, false, false]); assert!(notes.iter().any(|n| n.contains("Auto Smooth became sharp edges")));
    let o = d.objects.iter().next().unwrap().1; assert_eq!(o.trs.location, Vec3::new(1.0, 2.0, 3.0)); assert_eq!(o.parent_inverse.w_axis.x, 5.0); assert!(matches!(o.data, ObjectData::Mesh(_)));
    let a = d.actions.get(o.anim.action.unwrap()).unwrap(); assert_eq!((a.curves[0].data_path.as_str(), a.curves[0].array_index, a.curves[0].keys[1].frame, a.curves[0].keys[1].value), ("location", 1, 10.0, 4.0)); assert_eq!(a.curves[0].keys[0].interpolation, "BEZIER");
    assert_eq!(d.materials.iter().next().unwrap().1.props.f32("roughness"), 0.25);
}
