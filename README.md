# Xen3D

A headless-first 3D creation engine in Rust, made for AI agents: modelling from code, exact booleans, bevels, UVs, node materials,
baking, path tracing, rigs and file exchange, without a window, modes or hidden selection state.

> **Under construction.** The data model works and is tested. The other crates are being built; expect gaps until the first release.

- **Runs existing `bpy` scripts** through a compatibility layer, and has a stateless native Python API, a CLI and an MCP server.
- **Measured against Blender 5.2.1**, not asserted to match it: see [the plan](docs/PLAN.md) for the acceptance tests and speed targets.
- **Out of scope for the first version**: sculpting, simulation, video editing, compositing, writing `.blend` files directly.

Xen3D is an independent project, not affiliated with the Blender Foundation. No Blender source code is included.

## Build
Rust 1.99 or newer.
```
cargo test -p xen-core
```

## Licence
[Apache License 2.0](LICENSE). Third-party notices: [NOTICE](NOTICE).
