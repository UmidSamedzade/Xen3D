//! Sharp edges, corner normals and MikkTSpace against Blender 5.2.1 (fixtures/make_shade.py).
use xen_core::*;
use xen_mesh::{normals, tangent};

#[derive(serde::Deserialize)]
struct Case { name: String, v: Vec<[f32; 3]>, f: Vec<Vec<u32>>, e: Vec<[u32; 2]>, uv: Vec<[f32; 2]>, angle: f32, keep: bool, sharp: Vec<u32>, n: Vec<[f32; 3]>, t: Option<Vec<[f32; 4]>> }

#[test]
fn shading_matches_blender() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("fixtures/shade.json")).unwrap(); let mut bad = vec![]; assert!(cases.len() >= 40); let (mut corners, mut worst) = (0, 0f32);
    for c in cases {
        let key = |a: u32, b: u32| (a.min(b), a.max(b)); let mut m = Mesh { positions: c.v.iter().map(|p| Vec3::from(*p)).collect(), face_offsets: std::iter::once(0).chain(c.f.iter().scan(0, |a, f| { *a += f.len() as u32; Some(*a) })).collect(), corner_vert: c.f.iter().flatten().copied().collect(), ..Default::default() };
        xen_mesh::edit::rebuild_edges(&mut m); m.set_uv("UVMap", c.uv.iter().map(|u| Vec2::from(*u)).collect()).unwrap(); if c.keep { let k = key(c.e[3][0], c.e[3][1]); let s = m.edges.iter().map(|e| key(e[0], e[1]) == k).collect(); m.set_attr("sharp_edge", Domain::Edge, AttrData::Bool(s)).unwrap(); }
        normals::shade_smooth_by_angle(&mut m, c.angle, c.keep).unwrap(); let mut want: Vec<_> = c.sharp.iter().map(|&i| key(c.e[i as usize][0], c.e[i as usize][1])).collect(); want.sort(); let s = m.bools("sharp_edge", Domain::Edge); let mut got: Vec<_> = (0..m.edges_len()).filter(|&i| s.is_some_and(|s| s[i])).map(|i| key(m.edges[i][0], m.edges[i][1])).collect(); got.sort(); if got != want { bad.push(format!("{}: {} sharp edges, want {}", c.name, got.len(), want.len())); continue; }
        let n = m.corner_normals(); let e = n.iter().zip(&c.n).map(|(a, b)| a.distance(Vec3::from(*b))).fold(0.0, f32::max); if e > 1e-6 { bad.push(format!("{}: corner normals off by {e}", c.name)); }
        if let Some(w) = &c.t { let n: Vec<Vec3> = c.n.iter().map(|n| Vec3::from(*n)).collect(); let uv: Vec<Vec2> = c.uv.iter().map(|u| Vec2::from(*u)).collect(); let t = tangent::tangents(&m, &uv, &n).unwrap(); let miss: Vec<usize> = (0..t.len()).filter(|&i| { let d = Vec4::from(t[i]).distance(Vec4::from(w[i])); if d <= 0.01 { worst = worst.max(d); } d > 0.01 }).collect(); corners += t.len(); if !miss.is_empty() { bad.push(format!("{}: {} of {} tangents differ, first corner {}: {:?} want {:?}", c.name, miss.len(), t.len(), miss[0], t[miss[0]], w[miss[0]])); } }
    }
    println!("{corners} tangents, worst difference {worst}"); assert!(bad.is_empty(), "{}", bad.join("\n"));
}
