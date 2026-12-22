"""Round trips and cross reading: every program writes, then reads its own file and (through run order) the reference's file."""
import bpy, math, os, shutil
import numpy as np
from mathutils import Matrix, Quaternion
import kit as K
import rig_kit
REF = os.path.join(os.path.dirname(K.OUT), 'blender')  # the files Blender wrote


def scene():
    a = K.uv_sphere('ball', .5, 16, 8, (1, 2, 3)); a.rotation_euler = (.3, .2, .1); a.scale = (1, 1.5, 1); b = K.box('block', (1, 2, .5), (-1, 0, 0)); b.parent = a
    l = b.data.uv_layers.new(name='UVMap'); l.data.foreach_set('uv', np.tile([0, 0, 1, 0, 1, 1, 0, 1], 6).astype(np.float32)); K.paint(a, K.mat('red', Base_Color=(.8, .1, .05), Roughness=.3, Metallic=.0)); m = K.mat('steel', Base_Color=(.5, .5, .55), Roughness=.2, Metallic=1.); K.paint(b, m); b.data.materials.append(bpy.data.materials['red']); b.data.polygons[2].material_index = 1; bpy.context.view_layer.update(); return a, b
def describe(tag, tol=1e-4, mats=True, uv=True):
    bpy.context.view_layer.update(); o = sorted((x for x in bpy.data.objects if x.type == 'MESH'), key=lambda x: x.name); K.fact(tag + '.names', [x.name for x in o], 0)
    for x in o:
        r = K.measure(x.data, x.matrix_world); n = f'{tag}.{x.name}.'; K.fact(n + 'counts', [r['verts'], r['faces']], 0); K.fact(n + 'world box', r['lo'] + r['hi'], tol, abs=True); K.fact(n + 'volume', r['volume'], 1e-3); K.fact(n + 'area', r['area'], 1e-3)
        a = np.empty(len(x.data.loops) * 3, np.float32); x.data.corner_normals.foreach_get('vector', a); a = a.reshape(-1, 3) @ np.linalg.inv(np.array(x.matrix_world)[:3, :3]); a /= np.linalg.norm(a, axis=1)[:, None]; c = np.empty(len(x.data.loops), np.int32); x.data.loops.foreach_get('vertex_index', c); p = np.array([v.co for v in x.data.vertices]) @ np.array(x.matrix_world)[:3, :3].T + np.array(x.matrix_world)[:3, 3]
        K.fact(n + 'normals', [float((a * p[c]).sum()), *np.abs(a).mean(0)], 2e-3, abs=False)
        if x.data.uv_layers and uv: u = np.empty(len(x.data.loops) * 2, np.float32); x.data.uv_layers.active.data.foreach_get('uv', u); u = u.reshape(-1, 2); K.fact(n + 'uv', [*u.mean(0), *(u[:, None, :] * p[c][:, :, None]).mean(0).ravel()], 1e-4, abs=True)
        if mats:
            K.fact(n + 'materials', [s.material.name if s.material else None for s in x.material_slots], 0)
            for s in x.material_slots:
                b = next((q for q in s.material.node_tree.nodes if q.type == 'BSDF_PRINCIPLED'), None) if s.material and s.material.node_tree else None
                if b: K.fact(f'{n}{s.material.name}', [*b.inputs['Base Color'].default_value][:3] + [b.inputs['Roughness'].default_value, b.inputs['Metallic'].default_value], 2e-3, abs=True)
def fresh(): bpy.ops.wm.read_factory_settings(use_empty=True)
def trip(ext, write, read, **k):  # uv=False: the file's own UVs are not comparable
    scene(); p = os.path.join(K.OUT, 'scene.' + ext); write(p); K.fact('written', os.path.getsize(p) > 200, 0); fresh(); read(p); describe('own', **k)
    q = os.path.join(REF, 'scene.' + ext); fresh(); read(q); describe('from Blender', **k)

@K.case
def obj_trip(): trip('obj', lambda p: bpy.ops.wm.obj_export(filepath=p), lambda p: bpy.ops.wm.obj_import(filepath=p))
@K.case
def obj_axes(): trip('axes.obj', lambda p: bpy.ops.wm.obj_export(filepath=p, forward_axis='Y', up_axis='Z', global_scale=100, export_materials=False, export_triangulated_mesh=True), lambda p: bpy.ops.wm.obj_import(filepath=p, forward_axis='Y', up_axis='Z', global_scale=.01), mats=False, uv=False)
@K.case
def stl_trip(): trip('stl', lambda p: bpy.ops.wm.stl_export(filepath=p), lambda p: bpy.ops.wm.stl_import(filepath=p), mats=False)
@K.case
def ply_trip(): trip('ply', lambda p: bpy.ops.wm.ply_export(filepath=p), lambda p: bpy.ops.wm.ply_import(filepath=p), mats=False, uv=False)
@K.case
def glb_trip(): trip('glb', lambda p: bpy.ops.export_scene.gltf(filepath=p, export_format='GLB'), lambda p: bpy.ops.import_scene.gltf(filepath=p))
@K.case
def gltf_separate(): trip('gltf', lambda p: bpy.ops.export_scene.gltf(filepath=p, export_format='GLTF_SEPARATE'), lambda p: bpy.ops.import_scene.gltf(filepath=p))
@K.case
def fbx_trip(): trip('fbx', lambda p: bpy.ops.export_scene.fbx(filepath=p), lambda p: bpy.ops.import_scene.fbx(filepath=p))
@K.case
def fbx_game_axes(): trip('game.fbx', lambda p: bpy.ops.export_scene.fbx(filepath=p, apply_scale_options='FBX_SCALE_ALL', axis_forward='-Z', axis_up='Y', bake_space_transform=True, mesh_smooth_type='FACE', use_tspace=False), lambda p: bpy.ops.import_scene.fbx(filepath=p))
def rigged(ext, write, read):
    o, b = rig_kit.skinned(); K.only(o); p = os.path.join(K.OUT, 'rig.' + ext); write(p)
    for who, f in (('own', p), ('from Blender', os.path.join(REF, 'rig.' + ext))):
        fresh(); read(f); bpy.context.view_layer.update(); a = next(x for x in bpy.data.objects if x.type == 'ARMATURE'); m = next(x for x in bpy.data.objects if x.type == 'MESH' and x.vertex_groups)
        K.fact(who + '.bones', sorted(q.name for q in a.data.bones), 0); K.fact(who + '.heads', [c for n in ('root', 'upper', 'lower', 'hand') for c in a.matrix_world @ a.data.bones[n].head_local], 1e-4, abs=True); K.fact(who + '.parents', [a.data.bones[n].parent.name for n in ('upper', 'lower', 'hand')], 0); K.fact(who + '.shape keys', [k.name for k in m.data.shape_keys.key_blocks] if m.data.shape_keys else [], 0)
        w = {}
        for v in m.data.vertices:
            for g in v.groups: n = m.vertex_groups[g.group].name; w[n] = w.get(n, 0) + g.weight * (1 + (m.matrix_world @ v.co).z)
        K.fact(who + '.weights', {k: w[k] for k in sorted(w)}, 1e-3)
        r = []
        for f in (1, 6, 11, 16, 21): bpy.context.scene.frame_set(f); r += [c for n in ('lower', 'hand') for c in a.matrix_world @ a.pose.bones[n].head]
        K.fact(who + '.animation', r, 2e-3, abs=True); e, me = K.evaluated(m); q = K.measure(me, m.matrix_world); K.fact(who + '.skinned box', q['lo'] + q['hi'], 2e-3, abs=True)
@K.case
def glb_rig(): rigged('glb', lambda p: bpy.ops.export_scene.gltf(filepath=p, export_format='GLB'), lambda p: bpy.ops.import_scene.gltf(filepath=p))
@K.case
def fbx_rig(): rigged('fbx', lambda p: bpy.ops.export_scene.fbx(filepath=p, add_leaf_bones=False), lambda p: bpy.ops.import_scene.fbx(filepath=p))
@K.case
def blend_open():
    """Opens the .blend that Blender wrote, with modifiers, a rig, drivers and materials."""
    if not K.XEN:
        a, b = scene(); K.mod(b, 'BEVEL', width=.05, segments=2); o, s = rig_kit.skinned(); K.cam((3, -8, 4)); K.light('AREA', (3, -3, 5), 200, size=2.); d = a.driver_add('location', 0).driver; d.type = 'SCRIPTED'; v = d.variables.new(); v.name = 'x'; v.targets[0].id = o; v.targets[0].data_path = 'location.x'; d.expression = 'x + frame / 10'; bpy.ops.wm.save_as_mainfile(filepath=os.path.join(K.OUT, 'scene.blend'), compress=True)
    else: shutil.copy(os.path.join(REF, 'scene.blend'), os.path.join(K.OUT, 'scene.blend'))
    fresh(); bpy.ops.wm.open_mainfile(filepath=os.path.join(K.OUT, 'scene.blend')); bpy.context.scene.frame_set(11); describe('file'); K.fact('objects', sorted((o.name, o.type) for o in bpy.data.objects), 0); K.fact('camera', [bpy.context.scene.camera.data.lens, *bpy.context.scene.camera.location], 1e-5); l = next(o for o in bpy.data.objects if o.type == 'LIGHT').data; K.fact('light', [l.energy, l.size, l.type], 1e-5)
    K.mesh('bevelled', bpy.data.objects['block']); K.mesh('skinned', bpy.data.objects['arm'], closed=False); K.fact('modifiers', [[m.type for m in o.modifiers] for o in sorted(bpy.data.objects, key=lambda o: o.name)], 0); K.fact('driven', bpy.data.objects['ball'].location[0], 1e-5)
@K.case
def save_and_reopen():
    a, b = scene(); K.mod(b, 'BEVEL', width=.05, segments=2); a['note'] = 'hello'; a['n'] = [1, 2, 3]; p = os.path.join(K.OUT, 'saved.blend'); bpy.ops.wm.save_as_mainfile(filepath=p); fresh(); K.fact('empty', len(bpy.data.objects), 0); bpy.ops.wm.open_mainfile(filepath=p); describe('again'); K.fact('custom', [bpy.data.objects['ball']['note'], *bpy.data.objects['ball']['n']], 0); K.mesh('bevel', bpy.data.objects['block'])
@K.case
def image_formats():
    n = 32; y, x = np.mgrid[0:n, 0:n] / (n - 1); px = np.stack([x, y, .5 + .5 * np.sin(6 * x), np.where(x > .5, 1, .25)], -1).astype(np.float32)
    for f, e, tol in (('PNG', 'png', 3e-3), ('TARGA', 'tga', 5e-3), ('OPEN_EXR', 'exr', 1e-3), ('TIFF', 'tif', 5e-3), ('JPEG', 'jpg', .06), ('HDR', 'hdr', .02)):
        i = bpy.data.images.new('i_' + e, n, n, alpha=True, float_buffer=e in ('exr', 'hdr')); q = px.copy(); q[..., 3] = 1 if e in ('exr', 'hdr') else px[..., 3]; i.pixels.foreach_set(q.ravel()); i.filepath_raw = os.path.join(K.OUT, 'im.' + e); i.file_format = f; i.save()
        for who, d in (('own', K.OUT), ('from Blender', REF)): j = bpy.data.images.load(os.path.join(d, 'im.' + e)); q = np.empty(n * n * 4, np.float32); j.pixels.foreach_get(q); q = q.reshape(n, n, 4); K.info(f'{e}.{who}.space', j.colorspace_settings.name); K.fact(f'{e}.{who}.size', [*j.size, j.channels, j.is_float], 0); (K.info(f'{e}.own', 'Blender writes display values into an untagged HDR') if (e, who) == ('hdr', 'own') else K.fact(f'{e}.{who}', q[::5, ::5].ravel(), tol, abs=True))

K.main()
