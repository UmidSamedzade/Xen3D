//! `xen`: the command line of Xen3D.
mod bake;
mod canvas;
mod cli;
mod convert;
mod doctor;
mod font;
mod help;
mod info;
mod load;
mod mcp;
mod python;
mod render;
mod view;
mod view_math;

use cli::{Args, Fail, Res};

const COMMANDS: [&str; 14] = ["gpu-prepare", "build", "review", "run", "render", "sheet", "info", "check", "convert", "bake", "view", "mcp", "doctor", "bench"];

/// Blender's command line begins with an option or a scene file, never with one of our command names.
fn blender_style(first: &str) -> bool {
    let ext = load::extension(std::path::Path::new(first));
    (first.starts_with('-') && !matches!(first, "-h" | "--help" | "-V" | "--version" | "-v")) || ext == "blend" || ext == "xen"
}

fn dispatch(mut args: Vec<String>) -> Res<i32> {
    let Some(first) = args.first().cloned() else { println!("{}", help::MAIN); return Ok(2) };
    if matches!(first.as_str(), "-h" | "--help" | "help") {
        println!("{}", args.get(1).map(|c| help::command(c)).unwrap_or(help::MAIN));
        return Ok(0);
    }
    if matches!(first.as_str(), "-V" | "-v" | "--version") { println!("xen {}", env!("CARGO_PKG_VERSION")); return Ok(0); }
    if blender_style(&first) { return python::runner(&args); }
    let Some(&command) = COMMANDS.iter().find(|c| **c == first) else {
        let near = xen_core::schema::nearest(&first, COMMANDS.iter().copied()).map(|c| format!(" (did you mean '{c}'?)")).unwrap_or_default();
        return Err(Fail::usage(format!("unknown command '{first}'{near}; run `xen --help`")));
    };
    args.remove(0);
    if args.iter().take_while(|a| *a != "--").any(|a| a == "-h" || a == "--help") { println!("{}", help::command(command)); return Ok(0); }
    if command == "run" { return python::runner(&python::run_args(&args)?); }
    if command == "review" || command == "build" { return python::tool(command, &args); }
    let a = Args::new(command, args);
    if !a.rest.is_empty() { return Err(Fail::usage(format!("`--` passes arguments to scripts; `xen {command}` takes none"))); }
    match command {
        "render" => render::render(a),
        "sheet" => render::sheet(a),
        "info" => info::info_command(a),
        "check" => info::check_command(a),
        "convert" => convert::command(a),
        "bake" => bake::command(a),
        "view" => view::command(a),
        "mcp" => mcp::command(a),
        "doctor" => doctor::doctor(a),
        "gpu-prepare" => doctor::gpu_prepare(a),
        _ => doctor::bench(a),
    }
    .map(|()| 0)
}

fn main() {
    let usual = std::panic::take_hook(); // `xen check --json | head`: who reads has had enough, which is no fault
    std::panic::set_hook(Box::new(move |p| { if p.payload_as_str().is_some_and(|s| s.starts_with("failed printing to std")) { std::process::exit(0); } usual(p) }));
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let code = dispatch(args).unwrap_or_else(|e| {
        eprintln!("xen: {}", e.msg);
        e.code
    });
    std::process::exit(code);
}
