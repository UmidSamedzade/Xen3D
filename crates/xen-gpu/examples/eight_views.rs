//! Time from process start to eight preview pictures of a 200k-triangle scene.
#[path = "../tests/common/mod.rs"] mod common;
use common::*;
use xen_core::*;
use xen_gpu::preview::*;
fn main() {
    let t = std::time::Instant::now();
    let mut b = Builder::new(); let m = b.material("steel", &[("Metallic", 1.0f32.into())]);
    b.add(sphere(400, 200, 0.7), Some(m), Mat4::IDENTITY); b.add(torus(1.0, 0.2, 200, 100), None, Mat4::IDENTITY); let s = b.build();
    println!("scene {:?}", t.elapsed());
    println!("{:?} at {:?}", xen_gpu::available().map(|i| i.name), t.elapsed());
    let mut p = Preview::new(&s).unwrap(); println!("uploaded at {:?}", t.elapsed());
    use Axis::*; let views: Vec<View> = [Front, Back, Left, Right, Top, Bottom].map(View::Axis).into_iter().chain([35.0, 215.0].map(|azimuth| View::Orbit { azimuth, elevation: 25.0, ortho: false })).collect();
    let v = p.render(&views, &PreviewOptions { width: 800, height: 576, ..Default::default() }).unwrap(); println!("{} views at {:?}", v.len(), t.elapsed());
    let (px, w, h) = sheet(&v, 800, 576, 4); save("eight_views.png", &px, w, h);
}
