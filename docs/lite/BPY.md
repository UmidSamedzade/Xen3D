# Blender scripts in Xen3D
Run them unchanged. In Lite: `bpy.data`, `bpy.context`, `bpy.ops` for objects, meshes, curves, text, UVs, materials, images, modifiers, import, export,
render and bake; `bmesh`, `mathutils`; node materials with procedural and picture textures; geometry nodes; modifiers; armatures, poses, constraints, drivers, shape keys, keyframes and NLA.
- Read whole arrays with `foreach_get` / `foreach_set`; it is far faster than a loop.
- Prefer `bmesh` or `xen3d` to operators in edit mode.
- As in Blender, saving leaves out data that nothing uses unless `use_fake_user` is set.

## Not in Lite
Physics: rigid bodies, cloth, soft bodies, fluids, particles, dynamic paint. A call to one raises an error that contains
`not part of Xen3D Lite`. Do not look for a way round it: do that step elsewhere, or drop it. Anything else unsupported raises
`not supported by Xen3D: ...` with the name of what is missing.

## Known differences from Blender
- Element numbers may differ after booleans, and on UV spheres made by `bmesh.ops.create_uvsphere`. Choose elements by position, angle or name, never by a number copied from Blender.
- Bake margins of type `ADJACENT_FACES` differ from Blender's in a few pixels outside the islands.
- `python/tests` of the project compares about 7,300 facts for this edition with Blender 5.2.1; about 96 % agree within tolerance, the rest are listed there.
