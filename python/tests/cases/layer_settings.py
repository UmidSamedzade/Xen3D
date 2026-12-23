import bpy
# Each view layer has passes, AOVs and light groups of its own, whichever is current; copies of a scene keep them.
s = bpy.context.scene; a = s.view_layers[0]; a.name = 'First'
b = s.view_layers.new('Second')
a.use_pass_z = True; a.use_pass_normal = False; b.use_pass_normal = True; b.use_pass_z = False; b.cycles.use_pass_volume_direct = True
x = b.aovs.add(); x.name = 'Heat'; x.type = 'VALUE'; a.aovs.add().name = 'Tint'; b.lightgroups.add(name='Lamps')
def facts(tag, s):
    for l in s.view_layers: fact(f'{tag}.{l.name}', [l.use, l.use_pass_z, l.use_pass_normal, l.cycles.use_pass_volume_direct, [(v.name, v.type) for v in l.aovs], [v.name for v in l.lightgroups]])
facts('start', s)
bpy.context.window.view_layer = b; b.use_pass_mist = True; facts('switched', s); fact('mist', [a.use_pass_mist, b.use_pass_mist]); fact('current', bpy.context.view_layer.name)
b.name = 'Other'; a.name = 'Base'; facts('renamed', s)
bpy.context.window.view_layer = a; facts('back', s)
bpy.ops.scene.new(type='LINK_COPY'); facts('copy', bpy.context.scene); bpy.context.scene.view_layers[1].use_pass_z = True; fact('apart', s.view_layers['Other'].use_pass_z)
bpy.context.window.scene = s; s.view_layers.remove(s.view_layers['Other']); facts('removed', s)
