//! `xen doctor` and `xen bench`.
use crate::{cli::{Args, Fail, Res}, convert, load, python, view_math as vm};
use std::{process::Stdio, time::Instant};
use xen_core::{Document, ObjectData};

/// Starts `xen gpu-prepare` detached and at low priority. It ends by itself; a second one finds the first and leaves.
pub fn spawn_gpu_prepare() -> Res {
    let mut c = std::process::Command::new(std::env::current_exe()?);
    c.arg("gpu-prepare").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | BELOW_NORMAL_PRIORITY_CLASS
        c.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0000_4000);
    }
    c.spawn()?;
    Ok(())
}

/// Compiles the GPU path tracer's fixed kernels into the disk cache.
pub fn gpu_prepare(a: Args) -> Res {
    if !a.finish()?.is_empty() { return Err(Fail::usage("usage: xen gpu-prepare")); }
    if xen_gpu::ready() { println!("the GPU kernels are ready"); return Ok(()); }
    // One at a time: the lock file is held open for as long as the compile runs, and a stale one is taken over.
    let lock = std::env::temp_dir().join("xen3d-gpu-prepare.lock");
    let age = lock.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    if age.is_some_and(|a| a.as_secs() < 600) { println!("another process is preparing the GPU kernels"); return Ok(()); }
    let _ = std::fs::remove_file(&lock);
    if std::fs::OpenOptions::new().write(true).create_new(true).open(&lock).is_err() { return Ok(()); }
    let start = Instant::now();
    let result = xen_gpu::prepare();
    let _ = std::fs::remove_file(&lock);
    result?;
    println!("the GPU kernels are ready ({:.1} s)", start.elapsed().as_secs_f32());
    Ok(())
}

pub fn doctor(a: Args) -> Res {
    if !a.finish()?.is_empty() { return Err(Fail::usage("usage: xen doctor")); }
    let mut bad = false;
    println!("xen {} on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    println!("edition: {}", if cfg!(feature = "sim") { "full" } else { "Lite: modelling, materials and textures; no rigging, animation or physics" });
    println!("CPU threads: {}", std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1));
    match xen_gpu::available() {
        Ok(g) => println!("GPU: {} ({}, driver {}), hardware ray queries: {}, {:.1} GB free", g.name, g.backend, g.driver, if g.ray_query { "yes" } else { "no" }, g.memory_free as f64 / 1e9),
        Err(e) => println!("GPU: not available ({e}). The CPU renderer still works; preview pictures need a GPU."),
    }
    println!("GPU path tracer kernels: {}", if xen_gpu::ready() { "compiled" } else { "not compiled yet (`xen gpu-prepare` does it; `render` starts it by itself)" });
    let packages = python::package_dir();
    match python::interpreter() {
        Ok(p) => {
            let v = std::process::Command::new(&p).args(["-c", "import sys, numpy; print('%s, numpy %s' % (sys.version.split()[0], numpy.__version__))"]).output();
            match v { Ok(o) if o.status.success() => println!("Python: {} ({})", String::from_utf8_lossy(&o.stdout).trim(), p.display()), _ => { bad = true; println!("Python: {} does not import numpy", p.display()) } }
        }
        Err(e) => { bad = true; println!("Python: {}", e.msg) }
    }
    match &packages {
        Ok(p) => {
            println!("packages: {}", p.display());
            let ok = python::command().ok().and_then(|mut c| c.args(["-c", "import bpy, xen3d, xen3d.runner"]).output().ok());
            match ok {
                Some(o) if o.status.success() => println!("import bpy, xen3d: ok"),
                Some(o) => { bad = true; println!("import bpy, xen3d: FAILED\n{}", String::from_utf8_lossy(&o.stderr).trim_end()) }
                None => bad = true,
            }
        }
        Err(e) => { bad = true; println!("packages: {}", e.msg) }
    }
    println!("Blender (only for `convert` to .blend): {}", convert::find_blender().map(|p| p.display().to_string()).unwrap_or_else(|| "not installed".into()));
    if bad { return Err(Fail { code: 1, msg: "scripting is not ready; see above".into() }); }
    Ok(())
}

/// A procedural scene: a grid of spheres.
fn bench_scene(n: u32) -> Res<Document> {
    let mut doc = Document::new();
    let mesh = doc.add_mesh(xen_mesh::prim::uv_sphere(64, 32, 0.4)?);
    for i in 0..n * n {
        let o = doc.add_object("Sphere", ObjectData::Mesh(mesh));
        if let Some(o) = doc.objects.get_mut(o) { o.trs.location = xen_core::Vec3::new((i % n) as f32, (i / n) as f32, 0.0); }
    }
    Ok(doc)
}

pub fn bench(mut a: Args) -> Res {
    let repeat: u32 = a.parsed("--repeat")?.unwrap_or(3);
    if !a.finish()?.is_empty() { return Err(Fail::usage("usage: xen bench [--repeat N]")); }
    // Best of N, in milliseconds.
    let time = |name: &str, f: &mut dyn FnMut() -> Res| {
        let mut best = f64::MAX;
        for _ in 0..repeat.max(1) {
            let t = Instant::now();
            if let Err(e) = f() { println!("{name:<34} failed: {}", e.msg); return; }
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        }
        println!("{name:<34} {best:>9.1} ms");
    };
    let doc = bench_scene(4)?;
    time("evaluate 16 spheres, 63k tris", &mut || load::evaluate(&doc, None, false).map(|_| ()));
    time("lint a 65k triangle mesh", &mut || { let m = xen_mesh::prim::uv_sphere(256, 129, 1.0)?; xen_mesh::check::lint(&m); Ok(()) });
    time("save and load .xen", &mut || { let b = xen_io::xen::to_bytes(&doc)?; xen_io::xen::from_bytes(&b)?; Ok(()) });
    let views = vm::parse_views("front,right,back,left,top,left34,right34,rear34", false)?;
    let look = crate::render::Look { width: 640, height: 640, ..Default::default() };
    time("8 view preview sheet, 640 px", &mut || crate::render::contact_sheet(&[("", &doc)], None, &views, &look, Default::default(), None).map(|_| ()));
    time("CPU path trace 400x288, 32 spp", &mut || {
        let look = crate::render::Look { width: 400, height: 288, samples: Some(32), engine: crate::render::Engine::Cpu, ..Default::default() };
        crate::render::pictures(&doc, None, &vm::parse_views("left34", false)?, &look, Default::default(), false).map(|_| ())
    });
    time("GPU path trace 400x288, 32 spp", &mut || {
        let look = crate::render::Look { width: 400, height: 288, samples: Some(32), engine: crate::render::Engine::Gpu, ..Default::default() };
        crate::render::pictures(&doc, None, &vm::parse_views("left34", false)?, &look, Default::default(), false).map(|_| ())
    });
    time("Python start to first line", &mut || {
        let ok = python::command()?.args(["-c", "import bpy"]).status()?.success();
        if ok { Ok(()) } else { Err(Fail::job("import bpy failed")) }
    });
    Ok(())
}
