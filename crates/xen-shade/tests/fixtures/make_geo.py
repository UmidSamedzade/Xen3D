# Nodes that read the shading point, images, bump and node chains, on one tilted, unevenly scaled, smooth triangle seen by a tilted
# perspective camera, from the front and from behind. Also world shaders in a panorama. Writes geo.json and geo.bin.
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from harness import *
from mathutils import Matrix, Euler, Vector
r = np.random.RandomState(5); A = 'ShaderNode'
def n(node, out, props=None, inputs=None, **k): return dict(node=A + node, out=out, props=props or {}, inputs=inputs or {}, **k)
W, H = 7, 5; pix = r.uniform(0, 1, (W * H, 4)); pix[:, 3] = np.where(np.arange(W * H) % 3 == 0, 1, pix[:, 3]); bright = pix.copy(); bright[:, :3] *= 3
images = [dict(name='byte', float=False, space='sRGB', px=np.round(pix * 255) / 255), dict(name='data', float=False, space='Non-Color', px=np.round(pix * 255) / 255), dict(name='float', float=True, space='Linear Rec.709', px=bright), dict(name='opaque', float=False, space='sRGB', px=np.where(np.arange(4) == 3, 1, np.round(pix * 255) / 255))]
cases = []
def case(node, outputs, props=None, inputs=None, **k): cases.append(dict(node=A + node, outputs=outputs, props=props or {}, inputs=inputs or {}, **k))
case('NewGeometry', ['Position', 'Normal', 'Tangent', 'True Normal', 'Incoming', 'Parametric', 'Backfacing']); case('TexCoord', ['Generated', 'Normal', 'UV', 'Object', 'Camera', 'Window', 'Reflection'])
case('CameraData', ['View Vector', 'View Z Depth', 'View Distance']); case('ObjectInfo', ['Location', 'Color', 'Alpha', 'Object Index', 'Material Index']); case('LightPath', ['Is Camera Ray', 'Is Shadow Ray', 'Is Diffuse Ray', 'Is Glossy Ray', 'Is Singular Ray', 'Is Reflection Ray', 'Is Transmission Ray', 'Ray Length', 'Ray Depth', 'Diffuse Depth', 'Glossy Depth', 'Transparent Depth', 'Transmission Depth'])
case('UVMap', ['UV'], dict(uv_map='UVMap')); case('UVMap', ['UV']); case('Attribute', ['Color', 'Vector', 'Fac', 'Alpha'], dict(attribute_name='Col')); case('VertexColor', ['Color', 'Alpha'], dict(layer_name='Col')); case('Attribute', ['Color', 'Vector', 'Fac', 'Alpha'], dict(attribute_name='warmth')); case('Attribute', ['Color', 'Vector', 'Fac', 'Alpha'], dict(attribute_name='nothing'))
case('Attribute', ['Color', 'Vector', 'Fac', 'Alpha'], dict(attribute_name='shine', attribute_type='OBJECT')); case('Attribute', ['Color', 'Vector', 'Fac', 'Alpha'], dict(attribute_name='tint', attribute_type='OBJECT'))
for a in 'XYZ': case('Tangent', ['Tangent'], dict(direction_type='RADIAL', axis=a))
case('Tangent', ['Tangent'], dict(direction_type='UV_MAP', uv_map='UVMap')); case('Tangent', ['Tangent'], dict(direction_type='UV_MAP'))
case('Fresnel', ['Fac'], {}, {'IOR': 1.4}); case('LayerWeight', ['Fresnel', 'Facing'], {}, {'Blend': 0.3}); case('Wireframe', ['Fac'], {}, {'Size': 0.8})
co = n('TexCoord', 'Object'); uv = n('TexCoord', 'UV'); nor = n('NewGeometry', 'Normal')
for t in ('POINT', 'VECTOR', 'NORMAL'):
    for a in ('WORLD', 'OBJECT', 'CAMERA'):
        for b in ('WORLD', 'OBJECT', 'CAMERA'): case('VectorTransform', ['Vector'], dict(vector_type=t, convert_from=a, convert_to=b), {'Vector': co})
col = n('Attribute', 'Color', dict(attribute_name='Col'))
for sp in ('TANGENT', 'OBJECT', 'WORLD', 'BLENDER_OBJECT', 'BLENDER_WORLD'):
    for st in (1.0, 0.4, 1.7): case('NormalMap', ['Normal'], dict(space=sp, uv_map='UVMap'), {'Color': col, 'Strength': st})
case('NormalMap', ['Normal'], dict(space='TANGENT', convention='DIRECTX'), {'Color': col}); case('NormalMap', ['Normal'], dict(space='TANGENT', uv_map='absent'), {'Color': col})
flat = n('VectorMath', 'Value', dict(operation='DOT_PRODUCT'), {'Vector': co, 'Vector_001': (0.3, -0.5, 0.2)}); noise = n('TexNoise', 'Fac', {}, {'Vector': co, 'Scale': 0.4, 'Detail': 0.0})
for inv in (False, True):
    for h in (flat, noise): case('Bump', ['Normal'], dict(invert=inv), {'Height': h, 'Strength': 0.7, 'Distance': 0.8, 'Filter Width': 0.1}, tol=1e-2 if h is noise else 1e-3)
case('Bump', ['Normal'], {}, {'Height': noise, 'Normal': n('NormalMap', 'Normal', dict(space='TANGENT'), {'Color': col}), 'Strength': 1.0, 'Distance': 0.5}, tol=1e-2)
case('Bump', ['Normal'], {}, {'Height': n('MapRange', 'Result', {}, {'Value': n('SeparateXYZ', 'X', {}, {'Vector': uv}), 'To Max': 6.0}), 'Strength': 1.0, 'Distance': 0.5}, tol=1e-3)
# Images
wide = n('VectorMath', 'Vector', dict(operation='MULTIPLY_ADD'), {'Vector': uv, 'Vector_001': (2.7, 2.3, 0), 'Vector_002': (-0.8, -0.6, 0)})
for im in ('byte', 'data', 'float', 'opaque'):
    for ip in ('Linear', 'Closest', 'Cubic'): case('TexImage', ['Color', 'Alpha'], dict(interpolation=ip), {'Vector': wide}, image=im)
    case('TexImage', ['Color'], dict(extension='EXTEND'), {'Vector': wide}, image=im) if im != 'float' else None
for ex in ('EXTEND', 'CLIP', 'MIRROR'):
    for ip in ('Linear', 'Closest', 'Cubic'): case('TexImage', ['Color', 'Alpha'], dict(interpolation=ip, extension=ex), {'Vector': wide}, image='float')
case('TexImage', ['Color', 'Alpha'], {}, image='byte'); case('TexImage', ['Color', 'Alpha'], {}, {'Vector': wide})
for pr in ('BOX', 'SPHERE', 'TUBE'):
    for bl in ((0.0, 0.3, 1.0) if pr == 'BOX' else (0.0,)): case('TexImage', ['Color', 'Alpha'], dict(projection=pr, projection_blend=bl), {'Vector': n('TexCoord', 'Object') if pr == 'BOX' else n('TexCoord', 'Generated')}, image='byte')
for pr in ('EQUIRECTANGULAR', 'MIRROR_BALL'): case('TexEnvironment', ['Color'], dict(projection=pr), {'Vector': co}, image='float'); case('TexEnvironment', ['Color'], dict(projection=pr, interpolation='Closest'), {'Vector': nor}, image='byte')
# Defaults of unlinked coordinates
for t in ('TexNoise', 'TexVoronoi', 'TexWave', 'TexMagic', 'TexGradient', 'TexChecker', 'TexBrick', 'TexGabor', 'TexWhiteNoise'): case(t, ['Color'] if t not in ('TexGabor',) else ['Value'], {}, {'Scale': 1.3} if t not in ('TexGradient', 'TexWhiteNoise') else {})
# Muted nodes, reroutes, groups
rich = n('HueSaturation', 'Color', {}, {'Hue': 0.7, 'Color': col})
case('Gamma', ['Color'], {}, {'Color': n('HueSaturation', 'Color', {}, {'Hue': 0.7, 'Color': col}, mute=True), 'Gamma': 1.5}); case('Gamma', ['Color'], {}, {'Color': n('Mix', 'Result_Color', dict(data_type='RGBA'), {'Factor_Float': 0.5, 'A_Color': rich, 'B_Color': col}, mute=True), 'Gamma': 1.0})
case('Math', ['Value'], dict(operation='ADD'), {'Value': n('Math', 'Value', dict(operation='MULTIPLY'), {'Value': n('SeparateXYZ', 'Y', {}, {'Vector': uv}), 'Value_001': 7.0}, mute=True), 'Value_001': 0.0}); case('Math', ['Value'], dict(operation='ADD'), {'Value': n('Math', 'Value', dict(operation='MULTIPLY'), {'Value': 3.0, 'Value_001': n('SeparateXYZ', 'Y', {}, {'Vector': uv})}, mute=True), 'Value_001': 0.0})
case('Gamma', ['Color'], {}, {'Color': n('TexNoise', 'Color', {}, {'Vector': co}, mute=True)}); case('Gamma', ['Color'], {}, {'Color': n('Mapping', 'Vector', {}, {'Vector': co, 'Scale': (2, 2, 2)}, mute=True)})
# Type conversions on links
case('Gamma', ['Color'], {}, {'Color': n('SeparateXYZ', 'Y', {}, {'Vector': uv})}); case('Math', ['Value'], dict(operation='ADD'), {'Value': col, 'Value_001': 0.0}); case('Math', ['Value'], dict(operation='ADD'), {'Value': co, 'Value_001': 0.0}); case('Mapping', ['Vector'], {}, {'Vector': col})

T = dict(co=[(-6, -4, .5), (7, -5, -.3), (0, 8, .2)], no=[Vector((.2, -.1, 1)).normalized()[:], Vector((-.3, .2, .9)).normalized()[:], Vector((.1, .4, .8)).normalized()[:]], uv=[(.1, .2), (1.3, 0), (.4, 1.1)], col=[(1, .2, .1, .9), (.1, .8, .3, .5), (.2, .3, 1, .2)], heat=[.2, 1.5, -.7])
world = Matrix.Translation((.3, -.2, .4)) @ Euler((.3, .4, .5)).to_matrix().to_4x4() @ Matrix.Diagonal((1.2, .8, 1.5, 1)); arrays = []; meta = dict(points=PTS, params=[], tri=T, to_world=[list(x) for x in world], images=[], sides=[])
def build(g, c, made):
    k = g.node(c['node'])
    for p, v in c['props'].items(): setattr(k, p, v)
    if 'image' in c: k.image = made[c['image']]
    k.mute = c.get('mute', False)
    for i, v in c['inputs'].items():
        s = next(x for x in k.inputs if x.identifier == i)
        if isinstance(v, dict): f = build(g, v, made); g.t.links.new(next(x for x in f.outputs if x.identifier == v['out']), s)
        elif isinstance(v, tuple): s.default_value = v
        else: s.default_value = v
    return k
def make_images():
    out = {}
    for d in images:
        im = bpy.data.images.new(d['name'], W, H, alpha=True, float_buffer=d['float']); im.colorspace_settings.name = d['space']; im.pixels.foreach_set(d['px'].astype(np.float32).ravel()); im.update(); im.pack(); out[d['name']] = im
    return out
for side in ('front', 'back'):
    lit = [c for c in cases if c['node'] == A + 'Bump']; cases = [c for c in cases if c['node'] != A + 'Bump'] + lit
    rec = dict(side=side, cases=[])
    for at in range(0, len(cases), 40):
        s = reset(); made = make_images(); m = bpy.data.meshes.new("t"); order = [0, 1, 2]; m.from_pydata(T['co'], [], [order]); u = m.uv_layers.new(name="UVMap")
        for i in range(3): u.data[i].uv = T['uv'][i]
        m.color_attributes.new("Col", 'FLOAT_COLOR', 'POINT'); m.attributes.new("warmth", 'FLOAT', 'POINT'); ca = m.attributes['Col']; h = m.attributes['warmth']
        for i in range(3): ca.data[i].color = T['col'][i]; h.data[i].value = T['heat'][i]
        m.polygons[0].use_smooth = True; m.normals_split_custom_set(T['no']); o = bpy.data.objects.new("t", m); s.collection.objects.link(o); o.matrix_world = world; o.color = (.3, .6, .9, .4); o.pass_index = 7; o["shine"] = 0.35; o["tint"] = [0.2, 0.4, 0.8]
        c = s.camera; c.data.type = 'PERSP'; c.data.lens = 90; mid = world @ (sum((Vector(x) for x in T['co']), Vector()) / 3); eye = Vector((1, -2, 14) if side == 'front' else (-1, 1, -13)); c.matrix_world = Matrix.Translation(eye) @ (mid - eye).to_track_quat('-Z', 'Y').to_matrix().to_4x4() @ Euler((.02, .03, .4)).to_matrix().to_4x4()
        mat = bpy.data.materials.new("m"); mat.pass_index = 3; m.materials.append(mat); g = Graph(mat.node_tree, {}); g.node('ShaderNodeOutputMaterial'); want = []
        pos = g.node('ShaderNodeNewGeometry'); a = g.node('ShaderNodeOutputAOV', aov_name='pos'); g.t.links.new(pos.outputs['Position'], a.inputs['Color']); v = s.view_layers[0].aovs.add(); v.name = 'pos'
        for ci, c_ in enumerate(cases[at:at + 40]):
            k = build(g, c_, made); q = dict(c_, outputs=[])
            for oi, ident in enumerate(c_['outputs']):
                sock = next(x for x in k.outputs if x.identifier == ident); single = sock.type == 'VALUE'; name = f"a{ci}_{oi}"; a = g.node('ShaderNodeOutputAOV', aov_name=name); v = s.view_layers[0].aovs.add(); v.name = name; v.type = 'VALUE' if single else 'COLOR'; g.t.links.new(sock, a.inputs['Value' if single else 'Color']); want.append((name, single)); q['outputs'].append([ident, 1 if single else 3])
            rec['cases'].append(q)
        out = render(s)
        if at == 0:
            P = channel(out, 'pos', 'RGB'); assert (np.abs(P).max(1) > 0).all(), "camera misses the triangle"; arrays.append(P); dg = bpy.context.evaluated_depsgraph_get(); rec['camera'] = [list(x) for x in c.matrix_world]; rec['projection'] = [list(x) for x in c.calc_matrix_camera(dg, x=N, y=N)]
        em = g.node('ShaderNodeEmission'); g.t.links.new(em.outputs[0], next(x for x in g.t.nodes if x.type == 'OUTPUT_MATERIAL').inputs[0])
        for (name, single), c_ in zip(want, [c_ for c_ in cases[at:at + 40] for _ in c_['outputs']]):
            # Bump does nothing on its way to an AOV.
            if c_ in lit: k = build(g, c_, made); g.t.links.new(k.outputs[0], em.inputs[0]); arrays.append(channel(render(s), 'Combined', 'RGB'))
            else: arrays.append(channel(out, name, ['X'] if single else ['R', 'G', 'B']))
    meta['sides'].append(rec)
for d in images: meta['images'].append(dict(name=d['name'], float=d['float'], space=d['space'], width=W, height=H)); arrays.append(d['px'])
# Worlds
worlds = []; WW, WH = 32, 16
def sky(t, **k): worlds.append(dict(node=A + 'TexSky', out='Color', props=dict(sky_type=t, **k), inputs={}))
for t in ('SINGLE_SCATTERING', 'MULTIPLE_SCATTERING'): sky(t, sun_disc=True, sun_elevation=.3, sun_rotation=.5, sun_size=1.5, sun_intensity=.7, altitude=500.0); sky(t, sun_disc=True, sun_elevation=-.2, sun_rotation=2.5, sun_size=1.2, sun_intensity=.3, altitude=9000.0)
worlds += [dict(n('TexEnvironment', 'Color'), image='float'), dict(n('TexEnvironment', 'Color', dict(projection='MIRROR_BALL')), image='byte'), n('TexNoise', 'Color', {}, {'Scale': 2.0}), n('TexCoord', 'Generated'), n('TexCoord', 'Object'), n('TexCoord', 'Normal'), n('TexCoord', 'Reflection'), n('NewGeometry', 'Position'), n('NewGeometry', 'Normal'), n('NewGeometry', 'Incoming'), n('TexImage', 'Color', {}, {'Vector': n('TexCoord', 'Generated')}, image='float')]
for c_ in worlds:
    s = reset(); made = make_images(); s.render.resolution_x = WW; s.render.resolution_y = WH; c = s.camera; c.data.type = 'PANO'; c.data.panorama_type = 'EQUIRECTANGULAR'; c.location = (0, 0, 0); c.rotation_euler = (np.pi / 2, 0, 0); w = bpy.data.worlds.new("w"); s.world = w; g = Graph(w.node_tree, {}); o = g.node('ShaderNodeOutputWorld'); b = g.node('ShaderNodeBackground'); g.t.links.new(b.outputs[0], o.inputs[0]); k = build(g, c_, made); g.t.links.new(next(x for x in k.outputs if x.identifier == c_['out']), b.inputs[0]); out = render(s); arrays.append(channel(out, 'Combined', 'RGB'))
meta['worlds'] = worlds; meta['world_size'] = [WW, WH]
# What every node passes through when muted
mutes = {}; mat = bpy.data.materials.new("x"); t = mat.node_tree
for name in sorted(dir(bpy.types)):
    if not name.startswith('ShaderNode') or name in ('ShaderNodeGroup', 'ShaderNodeCustomGroup', 'ShaderNodeTree'): continue
    t.nodes.clear()
    try: k = t.nodes.new(name)
    except RuntimeError: continue
    k.mute = True; bpy.context.view_layer.update(); mutes[name] = {l.to_socket.identifier: l.from_socket.identifier for l in k.internal_links}
meta['mutes'] = mutes; save('geo', meta, arrays)
