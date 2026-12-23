"""Run in Blender: writes the values that simulation settings have when Blender makes them. The type table alone has zeros for many.
blender -b --factory-startup --python tools/dump_sim_defaults.py -- out.json"""
import bpy, json, sys
SKIP = {'rna_type', 'bl_rna'}
def plain(v):
    if isinstance(v, (bool, int, float, str)): return v
    if isinstance(v, set): return sorted(v)
    try: return [plain(x) for x in v]
    except TypeError: return None
def dump(s):
    out = {}
    for p in s.bl_rna.properties:
        if p.identifier in SKIP or p.type in ('POINTER', 'COLLECTION'): continue
        try: v = plain(getattr(s, p.identifier))
        except Exception: continue
        if v is not None: out[p.identifier] = v
    return out
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_plane_add(); o = bpy.context.object; D = {}
def mod(kind): return o.modifiers.new(kind, kind)
m = mod('SOFT_BODY'); D['SoftBodySettings'] = dump(m.settings); D['EffectorWeights'] = dump(m.settings.effector_weights); D['PointCache'] = dump(m.point_cache)
m = mod('CLOTH'); D['ClothSettings'] = dump(m.settings); D['ClothCollisionSettings'] = dump(m.collision_settings); o.modifiers.clear()
m = mod('COLLISION'); D['CollisionSettings'] = dump(o.collision); o.modifiers.clear()
m = mod('PARTICLE_SYSTEM'); s = o.particle_systems[0]; D['ParticleSystem'] = dump(s); D['ParticleSettings'] = dump(s.settings); s.settings.physics_type = 'BOIDS'; D['BoidSettings'] = dump(s.settings.boids); D['BoidRule'] = [[r.type, r.name] for r in s.settings.boids.states[0].rules]; s.settings.physics_type = 'FLUID'; D['SPHFluidSettings'] = dump(s.settings.fluid)
o.modifiers.clear(); m = mod('FLUID')
for t, a in (('DOMAIN', 'domain_settings'), ('FLOW', 'flow_settings'), ('EFFECTOR', 'effector_settings')): m.fluid_type = t; x = getattr(m, a); D[type(x).__name__] = dump(x)
m.fluid_type = 'DOMAIN'; m.domain_settings.domain_type = 'LIQUID'; a, b = D['FluidDomainSettings'], dump(m.domain_settings); D['liquid_domain_differs'] = {k: v for k, v in b.items() if a.get(k) != v}
o.modifiers.clear(); m = mod('DYNAMIC_PAINT'); m.ui_type = 'CANVAS'; bpy.ops.dpaint.type_toggle(type='CANVAS'); D['DynamicPaintCanvasSettings'] = dump(m.canvas_settings); D['DynamicPaintSurface'] = dump(m.canvas_settings.canvas_surfaces[0]); bpy.ops.dpaint.type_toggle(type='BRUSH'); D['DynamicPaintBrushSettings'] = dump(m.brush_settings)
o.modifiers.clear(); bpy.ops.rigidbody.object_add(); D['RigidBodyObject'] = dump(o.rigid_body); D['RigidBodyWorld'] = dump(bpy.context.scene.rigidbody_world); bpy.ops.rigidbody.constraint_add(); D['RigidBodyConstraint'] = dump(o.rigid_body_constraint)
D['field_by_type'] = {}
for t in ('FORCE', 'WIND', 'VORTEX', 'MAGNET', 'HARMONIC', 'CHARGE', 'LENNARDJ', 'TEXTURE', 'GUIDE', 'BOID', 'TURBULENCE', 'DRAG', 'FLUID'):
    try: bpy.ops.object.effector_add(type=t); D['field_by_type'][t] = dump(bpy.context.object.field)
    except Exception as e: D['field_by_type'][t] = str(e)
base = D['field_by_type']['FORCE']; D['FieldSettings'] = base; D['field_by_type'] = {k: v if isinstance(v, str) else {a: b for a, b in v.items() if base.get(a) != b} for k, v in D['field_by_type'].items()}
bpy.context.view_layer.objects.active = o; bpy.ops.object.forcefield_toggle(); D['toggled_field'] = {a: b for a, b in dump(o.field).items() if base.get(a) != b}
D['toggled_on_mesh'] = o.field.type
json.dump(D, open(sys.argv[sys.argv.index('--') + 1], 'w'), indent=0)
