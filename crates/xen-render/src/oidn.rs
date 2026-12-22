//! Intel OpenImageDenoise 2.x, loaded at run time from the path in XEN_OIDN or from beside the executable. Never required.
use crate::film::Guides;
use glam::Vec3;
use xen_core::Result;
#[cfg(not(windows))]
pub fn run(_w: usize, _h: usize, _color: &[Vec3], _g: &Guides) -> Result<Option<Vec<Vec3>>> { if std::env::var_os("XEN_OIDN").is_some() { return Err(xen_core::XenError::unsupported("XEN_OIDN on this system: the library is only loaded on Windows")); } Ok(None) }
/// Whether there is a library to load (it may still fail to).
pub fn has_library() -> bool { find().is_some() }
fn find() -> Option<std::path::PathBuf> { if let Some(p) = std::env::var_os("XEN_OIDN").filter(|p| !p.is_empty()) { return Some(p.into()); } let p = std::env::current_exe().ok()?.parent()?.join("OpenImageDenoise.dll"); p.is_file().then_some(p) }
#[cfg(windows)]
pub use win::run;
#[cfg(windows)]
mod win {
    use super::*;
    use std::{ffi::{CStr, CString, c_char, c_void}, os::windows::ffi::OsStrExt, sync::OnceLock};
    use xen_core::XenError;
    type P = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" { fn LoadLibraryExW(name: *const u16, file: P, flags: u32) -> P; fn GetProcAddress(m: P, name: *const c_char) -> P; }
    struct Lib { new_device: unsafe extern "C" fn(i32) -> P, commit: unsafe extern "C" fn(P), error: unsafe extern "C" fn(P, *mut *const c_char) -> i32, free_device: unsafe extern "C" fn(P), new_filter: unsafe extern "C" fn(P, *const c_char) -> P,
        image: unsafe extern "C" fn(P, *const c_char, *mut c_void, i32, usize, usize, usize, usize, usize), flag: unsafe extern "C" fn(P, *const c_char, bool), commit_filter: unsafe extern "C" fn(P), run: unsafe extern "C" fn(P), free_filter: unsafe extern "C" fn(P) }
    fn load(p: &std::path::Path) -> std::result::Result<Lib, String> {
        // Windows wants a full path with backslashes for this kind of search.
        let p = &std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?; let wide = |p: &std::path::Path| -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() };
        // The library loads its CPU part itself, which then only looks for TBB in the usual places: have it in memory before.
        let tbb = wide(&p.with_file_name("tbb12.dll"));
        // SAFETY: a zero-terminated path; failing is fine, another copy may be found.
        unsafe { LoadLibraryExW(tbb.as_ptr(), std::ptr::null_mut(), 0x1100); } let wide = wide(p);
        // SAFETY: a zero-terminated path; 0x1100 looks for dependencies beside the library and in the default folders only.
        let m = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0x1100) }; if m.is_null() { return Err(format!("cannot load {}: {}", p.display(), std::io::Error::last_os_error())); }
        macro_rules! get { ($n:literal) => {{
            // SAFETY: the name is zero-terminated, and the signature is the one in OpenImageDenoise 2's public header.
            unsafe { let f = GetProcAddress(m, concat!($n, "\0").as_ptr().cast()); if f.is_null() { return Err(format!("{} has no {}", p.display(), $n)); } #[allow(clippy::missing_transmute_annotations, reason = "the field's type says it")] std::mem::transmute::<P, _>(f) }
        }} }
        Ok(Lib { new_device: get!("oidnNewDevice"), commit: get!("oidnCommitDevice"), error: get!("oidnGetDeviceError"), free_device: get!("oidnReleaseDevice"), new_filter: get!("oidnNewFilter"), image: get!("oidnSetSharedFilterImage"), flag: get!("oidnSetFilterBool"), commit_filter: get!("oidnCommitFilter"), run: get!("oidnExecuteFilter"), free_filter: get!("oidnReleaseFilter") })
    }
    static LIB: OnceLock<Option<std::result::Result<Lib, String>>> = OnceLock::new();
    pub fn run(w: usize, h: usize, color: &[Vec3], g: &Guides) -> Result<Option<Vec<Vec3>>> {
        let lib = match LIB.get_or_init(|| find().map(|p| load(&p))) { None => return Ok(None), Some(Err(e)) => return Err(XenError::invalid(format!("OpenImageDenoise: {e}"))), Some(Ok(l)) => l };
        let mean = |v: &[[Vec3; 2]]| -> Vec<Vec3> { v.iter().map(|x| (x[0] + x[1]) * 0.5).collect() }; let mut color = color.to_vec(); let (mut al, mut no) = (mean(&g.albedo), mean(&g.normal)); let mut out = vec![Vec3::ZERO; w * h];
        for v in [&color, &al, &no] { if v.len() != w * h { return Err(XenError::invalid("denoising data does not fit the picture")); } }
        // SAFETY: every image has w * h tightly packed three-float pixels that outlive the filter; handles are released once each.
        unsafe {
            let d = (lib.new_device)(1); if d.is_null() { return Err(XenError::invalid("OpenImageDenoise: no CPU device")); } (lib.commit)(d);
            let go = |set: &[(&CStr, *mut Vec3)], flags: &[&CStr]| { let f = (lib.new_filter)(d, c"RT".as_ptr()); if f.is_null() { return; } for (n, p) in set { (lib.image)(f, n.as_ptr(), p.cast(), 3, w, h, 0, 12, 12 * w); } for n in flags { (lib.flag)(f, n.as_ptr(), true); } (lib.commit_filter)(f); (lib.run)(f); (lib.free_filter)(f); };
            // Clean the guides first, then trust them, as Blender's "Accurate" setting.
            go(&[(c"albedo", al.as_mut_ptr()), (c"output", al.as_mut_ptr())], &[]); go(&[(c"normal", no.as_mut_ptr()), (c"output", no.as_mut_ptr())], &[]);
            go(&[(c"color", color.as_mut_ptr()), (c"albedo", al.as_mut_ptr()), (c"normal", no.as_mut_ptr()), (c"output", out.as_mut_ptr())], &[c"hdr", c"cleanAux"]);
            let mut msg = std::ptr::null(); let e = (lib.error)(d, &mut msg); let text = if msg.is_null() { CString::default() } else { CStr::from_ptr(msg).to_owned() }; (lib.free_device)(d); if e != 0 { return Err(XenError::invalid(format!("OpenImageDenoise: {}", text.to_string_lossy()))); }
        }
        Ok(Some(out))
    }
}
