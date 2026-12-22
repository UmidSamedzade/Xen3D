//! Windows: load the windowing and graphics DLLs only when a command first needs them, so that `xen run` and
//! friends start without bringing up the display driver.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "msvc" { return; }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    // Some builds of the graphics stack do not import every one of these; that is not an error.
    println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
    for dll in ["opengl32.dll", "setupapi.dll", "gdi32.dll", "user32.dll", "shell32.dll", "ole32.dll", "oleaut32.dll", "imm32.dll", "dwmapi.dll", "uxtheme.dll"] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}");
    }
}
