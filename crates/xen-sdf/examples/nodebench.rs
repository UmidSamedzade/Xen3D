//! Times sparse meshing of a hand-sized solid at 1024 voxels across. With a path argument, writes a coarse one as OBJ.
use std::io::Write;
use std::time::Instant;
use xen_core::{Mat4, Vec3};
use xen_sdf::{mesh_node, mesh_to_sdf, Node};

fn solid() -> Node {
    let bx = |x, y, z, round| Node::Box { half: Vec3::new(x, y, z), round };
    let body = Node::Union { children: vec![bx(0.09, 0.02, 0.03, 0.006), bx(0.022, 0.016, 0.06, 0.008).transform(Mat4::from_translation(Vec3::new(-0.04, 0.0, -0.06)) * Mat4::from_rotation_y(0.3))], smooth: 0.01 };
    Node::Subtract { base: Box::new(body), cuts: vec![
        Node::Cylinder { radius: 0.008, half_height: 0.12, round: 0.0 }.transform(Mat4::from_translation(Vec3::new(0.0, 0.0, 0.01)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        bx(0.004, 0.03, 0.012, 0.0).translate(Vec3::new(0.05, 0.0, 0.028)),
        bx(0.004, 0.03, 0.012, 0.0).translate(Vec3::new(0.065, 0.0, 0.028)),
        Node::Torus { major: 0.018, minor: 0.004 }.transform(Mat4::from_translation(Vec3::new(0.02, 0.02, 0.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2)),
    ], smooth: 0.0 }
}

fn main() {
    let n = solid();
    if let Some(path) = std::env::args().nth(1) {
        let m = mesh_node(&n, 0.0006, true).expect("mesh");
        let mut f = std::io::BufWriter::new(std::fs::File::create(path).expect("obj"));
        for p in &m.positions { writeln!(f, "v {} {} {}", p.x, p.y, p.z).expect("write"); }
        for face in m.iter_faces() { writeln!(f, "f {}", face.iter().map(|v| (v + 1).to_string()).collect::<Vec<_>>().join(" ")).expect("write"); }
        println!("wrote {} faces", m.faces_len());
        return;
    }
    let voxel = 0.18 / 1024.0;
    for sharp in [false, true] {
        let t = Instant::now();
        let m = mesh_node(&n, voxel, sharp).expect("mesh");
        println!("mesh_node 1024 sharp {sharp}: {:.2} s, {} faces, volume {:.8}", t.elapsed().as_secs_f64(), m.faces_len(), m.volume());
    }
    let coarse = mesh_node(&n, 0.0008, true).expect("mesh");
    let t = Instant::now();
    let g = mesh_to_sdf(&coarse, 0.0007, 0.0028).expect("sdf");
    println!("mesh_to_sdf {:?} from {} faces: {:.2} s", g.dims, coarse.faces_len(), t.elapsed().as_secs_f64());
}
