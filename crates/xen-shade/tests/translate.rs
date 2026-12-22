//! src/generated.rs is the Rust translation of the WGSL library. Run with XEN_UPDATE=1 after editing wgsl/*.wgsl.
#[path = "common/translate.rs"]
mod translate;

#[test]
fn generated_code_is_current() {
    let dir = env!("CARGO_MANIFEST_DIR"); let out = format!("{dir}/src/generated.rs");
    let lib: String = xen_shade::wgsl::LIBRARY_FILES.iter().map(|f| std::fs::read_to_string(format!("{dir}/wgsl/{f}")).unwrap().replace("\r\n", "\n")).collect();
    let new = translate::translate(&lib, xen_shade::OVERRIDES).unwrap_or_else(|e| panic!("{e}"));
    if std::env::var_os("XEN_UPDATE").is_some() { std::fs::write(&out, &new).unwrap(); return; }
    let old = std::fs::read_to_string(&out).unwrap_or_default().replace("\r\n", "\n");
    assert!(old == new, "wgsl/*.wgsl changed: run XEN_UPDATE=1 cargo test -p xen-shade --test translate");
}
