//! Finding Python and the packages in python/, and `xen run` with Blender's command line.
use crate::cli::{Fail, Res};
use std::{ffi::OsString, path::{Path, PathBuf}, process::{Command, Stdio}};

const NEEDS: &str = "Xen3D needs Python 3.11 or newer with numpy. Install them (Windows: python.org, then `py -m pip install numpy`; Linux: `python3 -m pip install numpy` or the package python3-numpy), or set XEN_PYTHON to such an interpreter";
const PROBE: &str = "import sys, numpy\nif sys.version_info < (3, 11): sys.exit(3)\nprint(sys.executable)\nprint(numpy.__file__)";

/// The folder holding bpy/, xen3d/ and _xen3d.
pub fn package_dir() -> Res<PathBuf> {
    let good = |p: &Path| p.join("bpy").is_dir();
    if let Some(p) = std::env::var_os("XEN_PYTHONPATH").map(PathBuf::from) {
        return if good(&p) { Ok(p) } else { Err(Fail::job(format!("XEN_PYTHONPATH={} does not hold the bpy package", p.display()))) };
    }
    let exe = std::env::current_exe().ok();
    let beside = exe.iter().flat_map(|e| e.ancestors().skip(1).take(4)).map(|d| d.join("python"));
    beside.chain([Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python")]).find(|p| good(p))
        .ok_or_else(|| Fail::job("the python/ packages of Xen3D were not found beside xen; set XEN_PYTHONPATH to that folder"))
}

fn probe(program: &str, pre: &[&str]) -> Option<(PathBuf, PathBuf)> {
    let out = Command::new(program).args(pre).args(["-c", PROBE]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() { return None; }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines().map(str::trim);
    Some((lines.next()?.into(), lines.next()?.into()))
}

fn cache_file() -> Option<PathBuf> {
    let base = std::env::var_os("XEN3D_CACHE_DIR").map(PathBuf::from).or_else(|| {
        let (var, sub) = if cfg!(windows) { ("LOCALAPPDATA", "xen3d") } else { ("HOME", ".cache/xen3d") };
        std::env::var_os(var).map(|d| PathBuf::from(d).join(sub))
    })?;
    Some(base.join("python.txt"))
}

/// The Python that came in the package, in runtime/ beside the program.
fn bundled() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?; let p = exe.parent()?.join("runtime").join(if cfg!(windows) { "python.exe" } else { "bin/python3" }); p.is_file().then_some(p)
}

/// XEN_PYTHON, then the packaged one, then the py launcher, then PATH. The choice is remembered so that later runs start at once.
pub fn interpreter() -> Res<PathBuf> {
    if let Some(p) = std::env::var_os("XEN_PYTHON").filter(|p| !p.is_empty()) { return Ok(p.into()); }
    if let Some(p) = bundled() { return Ok(p); }
    let key = format!("{:?}", std::env::var_os("PATH").map(|p| p.len()));
    let cache = cache_file();
    if let Some(text) = cache.as_ref().and_then(|c| std::fs::read_to_string(c).ok()) {
        let v: Vec<&str> = text.lines().collect();
        if v.len() == 3 && v[0] == key && Path::new(v[1]).is_file() && Path::new(v[2]).is_file() { return Ok(v[1].into()); }
    }
    let mut candidates: Vec<(&str, Vec<&str>)> = vec![];
    if cfg!(windows) { candidates.push(("py", vec!["-3"])); for v in ["-3.14", "-3.13", "-3.12", "-3.11"] { candidates.push(("py", vec![v])); } }
    candidates.extend([("python3", vec![]), ("python", vec![])]);
    for (program, pre) in candidates {
        if let Some((exe, numpy)) = probe(program, &pre) {
            if let Some(c) = &cache {
                // Failing to remember only costs time on the next run.
                if c.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) { let _ = std::fs::write(c, format!("{key}\n{}\n{}\n", exe.display(), numpy.display())); }
            }
            return Ok(exe);
        }
    }
    Err(Fail::job(NEEDS))
}

/// A Python command that imports Xen3D's packages; next comes Blender's arguments, `-c CODE` or `-file SCRIPT` (python/xen_start.py).
pub fn command() -> Res<Command> {
    let packages = package_dir()?;
    let mut path = OsString::from(&packages);
    if let Some(old) = std::env::var_os("PYTHONPATH").filter(|p| !p.is_empty()) { path.push(if cfg!(windows) { ";" } else { ":" }); path.push(old); }
    let mut c = Command::new(interpreter()?);
    // The packaged Python looks at nothing else that is installed; on Windows its ._pth file sees to that.
    if !cfg!(windows) && std::env::var_os("XEN_PYTHON").is_none_or(|p| p.is_empty()) && bundled().is_some() { c.arg("-I"); }
    c.args(["-X", "utf8"]).arg(packages.join("xen_start.py")).env("PYTHONPATH", path).env("PYTHONUTF8", "1").env("XEN_EXE", std::env::current_exe().unwrap_or_default());
    Ok(c)
}

/// Hands Blender-style arguments to `xen3d.runner` and returns the script's exit code. Output passes straight through.
pub fn runner(args: &[String]) -> Res<i32> {
    if !package_dir()?.join("xen3d").join("runner.py").is_file() {
        return Err(Fail::job("python/xen3d/runner.py is missing, so scripts cannot run in this build"));
    }
    let mut c = command()?;
    let status = c.args(args).status().map_err(|e| Fail::job(format!("could not start Python: {e}. {NEEDS}")))?;
    Ok(status.code().unwrap_or(3))
}

/// `xen review` and `xen build`: python/xen3d/review.py and build.py do the work.
pub fn tool(name: &str, args: &[String]) -> Res<i32> {
    let status = command()?.args(["-c", &format!("import sys; from xen3d import {name}; sys.exit({name}.main(sys.argv[1:]))")]).args(args).status().map_err(|e| Fail::job(format!("could not start Python: {e}. {NEEDS}")))?;
    Ok(status.code().unwrap_or(3))
}

/// `xen run [file.blend|file.xen] script.py [-- args]` and `--expr CODE`, turned into the runner's form.
pub fn run_args(args: &[String]) -> Res<Vec<String>> {
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let (mine, rest) = args.split_at(split);
    let (mut file, mut out, mut ran) = (None, vec![], false);
    let mut it = mine.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or_else(|| Fail::usage(format!("{name} needs a value; see `xen run --help`")));
        match a.as_str() {
            "--expr" | "--python-expr" => { out.extend(["--python-expr".into(), value(a)?]); ran = true; }
            "--python" | "-P" => { out.extend(["--python".into(), value(a)?]); ran = true; }
            "--python-exit-code" => out.extend([a.clone(), value(a)?]),
            "--factory-startup" | "-b" | "--background" => out.push(a.clone()),
            o if o.starts_with('-') => return Err(Fail::usage(format!("`xen run` has no option '{o}'; script arguments go after `--`"))),
            path => match load::extension(Path::new(path)).as_str() {
                "blend" | "xen" if file.is_none() && !ran => file = Some(path.to_string()),
                e if e != "py" && load::IMPORTS.split(' ').any(|x| x[1..] == *e) => return Err(Fail::usage(format!("`xen run` runs Python scripts and opens .xen and .blend, not '{path}'; read it in the script with xen3d.Scene.open('{path}'), or `xen convert {path} part.xen` first"))),
                _ if !ran => { out.extend(["--python".into(), path.to_string()]); ran = true; }
                _ => return Err(Fail::usage(format!("unexpected argument '{path}'; script arguments go after `--`"))),
            },
        }
    }
    if !ran { return Err(Fail::usage("usage: xen run [FILE.blend|FILE.xen] SCRIPT.py [-- args], or xen run --expr CODE")); }
    Ok(file.into_iter().chain(out).chain(rest.iter().cloned()).collect())
}

use crate::load;

#[cfg(test)]
mod tests {
    use super::*;
    fn v(a: &[&str]) -> Vec<String> { a.iter().map(|s| s.to_string()).collect() }
    #[test]
    fn run_forms() {
        assert_eq!(run_args(&v(&["a.blend", "s.py", "--", "--out", "x"])).unwrap(), v(&["a.blend", "--python", "s.py", "--", "--out", "x"]));
        assert_eq!(run_args(&v(&["s.py"])).unwrap(), v(&["--python", "s.py"]));
        assert_eq!(run_args(&v(&["a.xen", "--expr", "print(1)"])).unwrap(), v(&["a.xen", "--python-expr", "print(1)"]));
        assert_eq!(run_args(&v(&[])).unwrap_err().code, 2);
        assert!(run_args(&v(&["part.glb"])).unwrap_err().msg.contains("Scene.open"));
        assert_eq!(run_args(&v(&["s.py", "extra"])).unwrap_err().code, 2);
    }
}
