//! Windows: load the windowing and graphics DLLs only when something is drawn on the GPU. Loading and unloading them
//! costs a process about 65 ms, more than starting Python.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "msvc" { return; }
    println!("cargo:rustc-cdylib-link-arg=delayimp.lib");
    println!("cargo:rustc-cdylib-link-arg=/IGNORE:4199");
    for dll in ["opengl32.dll", "setupapi.dll", "gdi32.dll", "user32.dll", "shell32.dll", "ole32.dll", "oleaut32.dll", "advapi32.dll"] {
        println!("cargo:rustc-cdylib-link-arg=/DELAYLOAD:{dll}");
    }
}
