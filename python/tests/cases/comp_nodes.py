# kit: comp_kit
# Compositor nodes with exact kernels: every pixel of the picture they make.
f = r.image_settings; f.file_format = 'OPEN_EXR'; f.color_mode = 'RGBA'; f.color_depth = '32'
A, B = ramp('A'), ramp('B', 12, 12)  # sizes at which Blender's own rounding does not repeat a column
def run(name, build):
    t = D.node_groups.new('T', 'CompositorNodeTree'); t.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor'); sc.compositing_node_group = t; o = t.nodes.new('NodeGroupOutput')
    def node(kind, image=None, **k):
        n = t.nodes.new('CompositorNode' + kind if kind[:6] != 'Shader' else kind)
        if image is not None: n.image = image
        for a, v in k.items():
            if a in n.inputs: n.inputs[a].default_value = v
            else: setattr(n, a, v)
        return n
    t.links.new(build(t, node), o.inputs[0]); size, p = shot('n'); show(name, p); D.node_groups.remove(t)
def one(kind, out=0, inp='Image', **k):
    def build(t, node): a = node('Image', A); n = node(kind); [setattr(n.inputs[a_.replace('_', ' ')], 'default_value', v) for a_, v in k.items()]; t.links.new(a.outputs[0], n.inputs[inp]); return n.outputs[out]
    run(kind + ''.join(f' {v}' for v in k.values()), build)
def two(kind, x, y, **k):
    def build(t, node): a, b, n = node('Image', A), node('Image', B), node(kind); [setattr(n.inputs[a_.replace('_', ' ')], 'default_value', v) for a_, v in k.items()]; t.links.new(a.outputs[0], n.inputs[x]); t.links.new(b.outputs[0], n.inputs[y]); return n.outputs[0]
    run(kind + ''.join(f' {v}' for v in k.values()), build)
one('Exposure', Exposure=.7); one('BrightContrast', Brightness=.2, Contrast=.3); one('HueSat', Hue=.4, Saturation=1.4, Value=.8); one('Invert', inp='Color'); one('Posterize', Steps=5.0); one('Flip', Flip_X=True); one('Flip', Flip_Y=True)
one('Translate', X=3.0, Y=2.0); one('Scale', X=1.5, Y=.75); one('Rotate', Angle=.3); one('Crop', X=4, Y=2, Width=16, Height=12); one('Blur', Size=(4.0, 2.0)); one('Filter', Type='Sobel'); one('Filter', Type='Box Sharpen')
one('Pixelate', inp='Color', Size=4); one('Despeckle'); one('LumaMatte', Minimum=.2, Maximum=.8); one('ColorSpill'); one('RGBToBW')
two('AlphaOver', 'Background', 'Foreground'); two('AlphaOver', 'Background', 'Foreground', Factor=.4); two('SetAlpha', 'Image', 'Alpha'); two('Zcombine', 'A', 'B')
def group(t, node):
    g = D.node_groups.new('G', 'CompositorNodeTree'); g.interface.new_socket('In', in_out='INPUT', socket_type='NodeSocketColor'); s = g.interface.new_socket('Much', in_out='INPUT', socket_type='NodeSocketFloat'); s.default_value = 1.0; g.interface.new_socket('Out', in_out='OUTPUT', socket_type='NodeSocketColor')
    i, e, o = g.nodes.new('NodeGroupInput'), g.nodes.new('CompositorNodeExposure'), g.nodes.new('NodeGroupOutput'); g.links.new(i.outputs[0], e.inputs['Image']); g.links.new(i.outputs[1], e.inputs['Exposure']); g.links.new(e.outputs[0], o.inputs[0])
    n = node('Group'); n.node_tree = g; n.inputs[1].default_value = -1.5; t.links.new(node('Image', A).outputs[0], n.inputs[0]); return n.outputs[0]
run('group', group)
