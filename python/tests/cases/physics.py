import bpy
O, D = bpy.ops, bpy.data
def clear(): O.wm.read_factory_settings(use_empty=True); return bpy.context.scene
def ev(o): return o.evaluated_get(bpy.context.evaluated_depsgraph_get())
def cube(z=0, size=1, x=0): O.mesh.primitive_cube_add(size=size, location=(x, 0, z)); return bpy.context.object
# rigid bodies: falling, and a stack of two at rest
sc = clear(); g = cube(-.5); g.scale = (10, 10, 1); O.rigidbody.object_add(type='PASSIVE'); g.rigid_body.collision_shape = 'BOX'; l = []
for z in (1, 1.5):
    b = cube(z, .2, .02 * len(l)); O.rigidbody.object_add(); r = b.rigid_body; r.collision_shape = 'BOX'; r.use_margin = True; r.collision_margin = .001; l.append(b)
for f in range(1, 121):
    sc.frame_set(f)
    if f == 6: fact('falling ~', [b.matrix_world.translation.z for b in l])
fact('stack at rest', [[round(b.matrix_world.translation.z + 1e-6, 2), abs(b.matrix_world.translation.x - x) < .03] for b, x in zip(l, (0, .02))])
fact('rigid body', [r.type, r.mass, r.friction, r.enabled, sc.rigidbody_world.substeps_per_frame, sc.rigidbody_world.point_cache.frame_end])
# particles: how many live, how they fall, what a collision does
sc = clear(); O.mesh.primitive_plane_add(size=2); o = bpy.context.object; o.modifiers.new('p', 'PARTICLE_SYSTEM'); s = o.particle_systems[0].settings; s.count = 100; s.frame_end = 20; s.lifetime = 10
for f in range(1, 25):
    sc.frame_set(f)
    if f in (1, 12, 24): p = ev(o).particle_systems[0].particles; fact(f'particles {f}', sorted((q.alive_state, round(q.birth_time, 3)) for q in p)); fact(f'fall {f} ~', sorted([q.location.z, q.velocity.z] for q in p if q.alive_state == 'ALIVE'))
sc = clear(); O.mesh.primitive_plane_add(size=.01, location=(0, 0, 1)); o = bpy.context.object; o.modifiers.new('p', 'PARTICLE_SYSTEM'); s = o.particle_systems[0].settings; s.count = s.frame_end = 1; s.normal_factor = 0; s.lifetime = 100; O.mesh.primitive_plane_add(size=10); q = bpy.context.object; q.modifiers.new('c', 'COLLISION'); q.collision.damping_factor = .5; r = []
for f in range(1, 21): sc.frame_set(f); r.append(ev(o).particle_systems[0].particles[0].velocity.z)
fact('bounce sign', [v > 0 for v in r]); fact('before the bounce ~', r[:9])
# dynamic paint: colours by distance, drying
sc = clear(); O.mesh.primitive_grid_add(x_subdivisions=20, y_subdivisions=20, size=4); c = bpy.context.object; c.modifiers.new('d', 'DYNAMIC_PAINT'); O.dpaint.type_toggle(type='CANVAS'); O.dpaint.output_toggle(output='A'); O.dpaint.output_toggle(output='B'); u = c.modifiers[0].canvas_settings.canvas_surfaces[0]; fact('surface', [u.name, u.surface_type, u.surface_format, u.output_name_a, u.output_name_b, sorted(a.name for a in c.data.color_attributes)])
O.mesh.primitive_uv_sphere_add(radius=.55); b = bpy.context.object; b.modifiers.new('d', 'DYNAMIC_PAINT').ui_type = 'BRUSH'; O.dpaint.type_toggle(type='BRUSH'); b.modifiers[0].brush_settings.paint_color = (.2, .4, .8)
for f in (1, 2, 3): sc.frame_set(f); a = ev(c).data.attributes['dp_paintmap']; fact(f'paint {f}', [a.domain, a.data_type, sum(x.color_srgb[3] > .5 for x in a.data), max(round(x.color_srgb[2], 3) for x in a.data)])
