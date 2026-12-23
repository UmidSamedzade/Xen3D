import bpy, math
D, C, O = bpy.data, bpy.context, bpy.ops
def tree(c): return [c.name, sorted(o.name for o in c.objects), [tree(k) for k in c.children]]
def state(): return [[s.name, tree(s.collection), s.render.resolution_x, s.frame_current, s.camera.name if s.camera else None, s.world.name if s.world else None] for s in D.scenes] + [C.scene.name, sorted(o.name for o in D.objects), sorted(m.name for m in D.meshes), sorted(c.name for c in D.collections)]
def fresh():
    O.wm.read_factory_settings()
    C.scene.render.resolution_x = 320; C.scene.frame_set(7)
fresh(); fact('start', state())
for t in ('NEW', 'EMPTY', 'LINK_COPY', 'FULL_COPY'):
    fresh(); r = O.scene.new(type=t); fact('new ' + t, [sorted(r), state(), [o.name for o in C.scene.objects]])
    fact('delete ' + t, [sorted(O.scene.delete()), state()])
fresh(); s = D.scenes.new('Other'); fact('data_new', [s.name, state(), list(o.name for o in s.objects), len(s.view_layers), s.render.resolution_x])
s.render.resolution_x = 64; s.frame_current = 3; s.collection.objects.link(D.objects['Cube']); fact('set_other', [C.scene.render.resolution_x, s.render.resolution_x, s.frame_current, [o.name for o in s.objects], [x.name for x in D.objects['Cube'].users_scene], D.objects['Cube'].users])
C.window.scene = s; fact('switch', [C.scene.name, C.scene.render.resolution_x, [o.name for o in C.scene.objects], [o.name for o in C.selected_objects]])
C.window.scene = D.scenes['Scene']; fact('back', [C.scene.name, C.scene.render.resolution_x, C.scene.frame_current])
with C.temp_override(scene=s): fact('override', [C.scene.name, C.scene.render.resolution_x])
fact('after_override', C.scene.name)
c = s.copy(); fact('copy', [c.name, [o.name for o in c.objects], c.render.resolution_x])
D.scenes.remove(c); D.scenes.remove(s); fact('removed', state())

# view layers
fresh(); col = D.collections.new('Hidden'); C.scene.collection.children.link(col); o = D.objects.new('H', D.meshes['Cube']); col.objects.link(o)
vl = C.view_layer; vl.update(); fact('layer', [vl.name, [l.name for l in C.scene.view_layers], sorted(o.name for o in vl.objects)])
lc = vl.layer_collection.children['Hidden']; fact('lc', [lc.name, lc.exclude, lc.holdout, lc.indirect_only])
lc.exclude = True; C.view_layer.update(); fact('excluded', [sorted(o.name for o in vl.objects), o.visible_get(), sorted(x.name for x in C.scene.objects), sorted(x.name for x in C.visible_objects), o.hide_render, col.hide_render])
v2 = C.scene.view_layers.new('Second'); fact('second', [v2.name, sorted(o.name for o in v2.objects), v2.layer_collection.children['Hidden'].exclude, C.view_layer.name])
C.window.view_layer = v2; C.view_layer.update(); fact('current', [C.view_layer.name, o.visible_get(), sorted(x.name for x in C.visible_objects)])
v2.layer_collection.children['Hidden'].holdout = True; v2.layer_collection.children['Hidden'].indirect_only = True
fact('flags', [o.holdout_get(), o.indirect_only_get(), o.is_holdout, D.objects['Cube'].holdout_get()])
m = D.materials.new('Ov'); v2.material_override = m; fact('override_mat', [v2.material_override.name, vl.material_override])
for t in ('NEW', 'COPY', 'EMPTY'):
    fact('layer_add ' + t, [sorted(O.scene.view_layer_add(type=t)), C.view_layer.name, [l.name for l in C.scene.view_layers], [c.exclude for c in C.view_layer.layer_collection.children], C.view_layer.material_override.name if C.view_layer.material_override else None])
fact('layer_remove', [sorted(O.scene.view_layer_remove()), [l.name for l in C.scene.view_layers]])
C.scene.view_layers.remove(C.scene.view_layers['Second']); fact('removed_layer', [[l.name for l in C.scene.view_layers], C.view_layer.name])
