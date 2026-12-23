# kit: comp_kit
# What a render writes: layers, scenes, the compositor on and off, File Output, frames.
def box(name, x, c, col=None):
    bpy.ops.mesh.primitive_plane_add(size=9, location=(x, 0, 0)); o = C.object; o.name = name; m = D.materials.new(name); m.use_nodes = True; t = m.node_tree; t.nodes.clear(); e = t.nodes.new('ShaderNodeEmission'); e.inputs[0].default_value = (*c, 1); t.links.new(e.outputs[0], t.nodes.new('ShaderNodeOutputMaterial').inputs[0]); o.data.materials.append(m)
    if col: C.collection.objects.unlink(o); col.objects.link(o)
    return m
cam = D.objects['Camera']; cam.location, cam.rotation_euler = (0, 0, 10), (0, 0, 0)
ca, cb = (D.collections.new(n) for n in 'AB'); [sc.collection.children.link(c) for c in (ca, cb)]; red = box('Red', 0, (1, 0, 0), ca); box('Green', 0, (0, 1, 0), cb)
a = sc.view_layers[0]; b = sc.view_layers.new('B'); a.layer_collection.children['B'].exclude = True; b.layer_collection.children['A'].exclude = True
r.image_settings.color_mode = 'RGBA'
mid = lambda s: np.round(s[1][8, 12] * 20).astype(int).tolist()
fact('two layers', mid(shot('two')))
t = D.node_groups.new('T', 'CompositorNodeTree'); t.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor'); out = t.nodes.new('NodeGroupOutput'); sc.compositing_node_group = t
l1, l2 = t.nodes.new('CompositorNodeRLayers'), t.nodes.new('CompositorNodeRLayers'); l2.layer = 'B'; m = t.nodes.new('ShaderNodeMix'); m.data_type = 'RGBA'; m.blend_type = 'ADD'; m.inputs[0].default_value = 1; c = [s for s in m.inputs if s.type == 'RGBA']
t.links.new(l1.outputs[0], c[0]); t.links.new(l2.outputs[0], c[1]); t.links.new([s for s in m.outputs if s.type == 'RGBA'][0], out.inputs[0])
a.use_pass_cryptomatte_object = True; fact('outputs', [s.name for s in l1.outputs if s.enabled]); a.use_pass_cryptomatte_object = False; fact('both', mid(shot('both'))); r.use_compositing = False; fact('off', mid(shot('off'))); r.use_compositing = True
b.material_override = red; fact('override', mid(shot('over'))); b.material_override = None; b.use = False; fact('unused layer', mid(shot('unused'))); b.use = True
o = t.nodes.new('CompositorNodeOutputFile'); o.directory = OUT; o.file_name = NAME + 'fo_'; o.format.media_type = 'IMAGE'; o.format.file_format = 'PNG'; o.file_output_items.new('RGBA', 'first'); o.file_output_items.new('FLOAT', 'second'); t.links.new(l2.outputs[0], o.inputs[0]); t.links.new(l1.outputs[1], o.inputs[1])
shot('main'); files = lambda: sorted(f[len(NAME):] for f in os.listdir(OUT) if f.startswith(NAME)); fact('files', files())
sc.frame_start, sc.frame_end, sc.frame_step = 3, 8, 2; r.filepath = os.path.join(OUT, NAME + 'an_'); bpy.ops.render.render(animation=True); fact('frames', files()); r.filepath = os.path.join(OUT, NAME + 'h##x'); bpy.ops.render.render(animation=True); fact('hash frames', files())
