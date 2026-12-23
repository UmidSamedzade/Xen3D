import bpy, math, os, tempfile
D, C, O = bpy.data, bpy.context, bpy.ops
R = lambda v: [round(float(x), 3) for x in v]
def reset(): O.wm.read_factory_settings(); return D.objects['Cube']
# materials
o = reset(); fact('mat_new', [sorted(O.material.new()), [m.name for m in D.materials if m.name != 'Dots Stroke'], [s.material.name if s.material else None for s in o.material_slots], D.materials['Material'].users])
m = o.active_material; m.node_tree.nodes['Principled BSDF'].inputs['Roughness'].default_value = .2
fact('mat_copy', [sorted(O.material.new()), [x.name for x in D.materials if x.name != 'Dots Stroke']])

# attributes
def attrs(me): return [[a.name, a.data_type, a.domain] for a in me.attributes if not a.name.startswith('.') and a.name not in ('position', 'sharp_face')]
o = reset(); me = o.data
fact('attr_add', [sorted(O.geometry.attribute_add(name='w', data_type='FLOAT', domain='FACE')), sorted(O.geometry.attribute_add(name='w', data_type='INT', domain='POINT')), attrs(me), me.attributes.active.name])
fact('attr_remove', [sorted(O.geometry.attribute_remove()), attrs(me)])
me.attributes.active = me.attributes['w']; 
for i, d in enumerate(me.attributes['w'].data): d.value = i * .25
fact('attr_convert', [sorted(O.geometry.attribute_convert(data_type='INT', domain='POINT')), attrs(me), [d.value for d in me.attributes['w'].data]])
def colors(me): return [[a.name, a.data_type, a.domain, [R(d.color) for d in a.data][:2]] for a in me.color_attributes]
o = reset(); me = o.data
fact('color_add', [sorted(O.geometry.color_attribute_add(name='Col', color=(1, 0, 0, 1))), sorted(O.geometry.color_attribute_add(domain='CORNER', data_type='BYTE_COLOR', color=(0, .5, 0, 1))), colors(me), me.color_attributes.active_color.name, me.color_attributes.render_color_index, me.color_attributes.active_color_index])
fact('color_dup', [sorted(O.geometry.color_attribute_duplicate()), colors(me), me.color_attributes.active_color.name])
fact('color_render', [sorted(O.geometry.color_attribute_render_set(name='Col')), me.color_attributes.render_color_index])
fact('color_convert', [sorted(O.geometry.color_attribute_convert(domain='POINT', data_type='FLOAT_COLOR')), colors(me)])
fact('color_remove', [sorted(O.geometry.color_attribute_remove()), colors(me), me.color_attributes.active_color.name if me.color_attributes.active_color else None])

# wm context
o = reset()
fact('set_value', [sorted(O.wm.context_set_value(data_path='scene.render.resolution_x', value='128*2')), C.scene.render.resolution_x])
fact('toggle', [sorted(O.wm.context_toggle(data_path='object.hide_render')), o.hide_render])
fact('set_bool', [sorted(O.wm.context_set_boolean(data_path='object.show_name', value=True)), o.show_name])
fact('set_int', [sorted(O.wm.context_set_int(data_path='object.pass_index', value=4)), o.pass_index])
fact('set_float', [sorted(O.wm.context_set_float(data_path='scene.camera.data.lens', value=70)), C.scene.camera.data.lens])
fact('set_string', [sorted(O.wm.context_set_string(data_path='object.name', value='Box')), o.name])
fact('set_enum', [sorted(O.wm.context_set_enum(data_path='object.display_type', value='WIRE')), o.display_type])
fact('cycle_enum', [sorted(O.wm.context_cycle_enum(data_path='object.display_type', wrap=True)), o.display_type, sorted(O.wm.context_cycle_enum(data_path='object.display_type', reverse=True)), o.display_type])
fact('cycle_int', [sorted(O.wm.context_cycle_int(data_path='object.pass_index')), o.pass_index, sorted(O.wm.context_cycle_int(data_path='object.pass_index', reverse=True)), o.pass_index])
fact('scale_float', [sorted(O.wm.context_scale_float(data_path='scene.camera.data.lens', value=.5)), C.scene.camera.data.lens])
fact('set_id', [sorted(O.wm.context_set_id(data_path='scene.camera', value='Light')), C.scene.camera.name])

# wm properties
o = reset()
fact('prop_add', [sorted(O.wm.properties_add(data_path='object')), sorted(o.keys()), o.get('prop')])
fact('prop_add2', [sorted(O.wm.properties_add(data_path='object')), sorted(o.keys())])
fact('prop_remove', [sorted(O.wm.properties_remove(data_path='object', property_name='prop')), sorted(o.keys())])

# images
o = reset(); d = tempfile.mkdtemp()
fact('img_new', [sorted(O.image.new(name='T', width=4, height=2, color=(1, .5, .25, 1))), [i.name for i in D.images if i.name == 'T'], list(D.images['T'].size), R(D.images['T'].pixels[:4]), D.images['T'].is_float, D.images['T'].generated_type, D.images['T'].source])
i = D.images['T']; px = [0.0] * 32
for k in range(8): px[4 * k:4 * k + 4] = [k / 8, 1 - k / 8, 0, 1]
i.pixels = px; i.update()
def on(f):
    try:
        with C.temp_override(edit_image=i): return f()
    except Exception as e: return 'raises ' + type(e).__name__
fact('save_as', [on(lambda: sorted(O.image.save_as(filepath=d + '/a.png'))), os.path.isfile(d + '/a.png'), i.source, os.path.basename(i.filepath)])
i.save_render(d + '/b.png') if not os.path.isfile(d + '/a.png') else None
if not os.path.isfile(d + '/a.png'): i.filepath_raw = d + '/a.png'; i.file_format = 'PNG'; i.save()

# text
O.text.new(); fact('text_new', [[t.name for t in D.texts], D.texts[0].as_string()])
open(d + '/s.py', 'w').write("import bpy\nbpy.data.objects['Cube']['ran'] = 1\n")
fact('text_open', [sorted(O.text.open(filepath=d + '/s.py')), [t.name for t in D.texts]])
def run():
    with C.temp_override(edit_text=D.texts['s.py']): return [sorted(O.text.run_script()), o.get('ran')] if 'Cube' in D.objects else None
attempt('text_run', run)

# drop material, duplicate linked
o = reset(); D.materials.new('Red'); fact('drop_mat', [sorted(O.object.drop_named_material(name='Red')) if False else None])
fact('dup_linked', [sorted(O.object.duplicate_move_linked(TRANSFORM_OT_translate={'value': (1, 0, 0)})), [[x.name, x.data.name, R(x.location), x.select_get()] for x in D.objects], C.object.name])
