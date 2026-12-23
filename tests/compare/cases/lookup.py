"""Nodes that read lamp distributions, and nodes that look around in the scene."""
import bpy, os, tempfile
import kit as K

V = [0, 30, 60, 90, 120, 180]; Q = [[1000, 900, 700, 400, 200, 100], [1000, 800, 500, 300, 100, 100], [1000, 600, 300, 100, 50, 100]]
def ies(name, h, rows, v=V, kind=1, more='1 1 100'):
    p = os.path.join(tempfile.gettempdir(), f'xen_compare_{os.getpid()}_{name}.ies'); one = lambda r: ' '.join(map(str, r))
    open(p, 'w').write('\n'.join(['IESNA:LM-63-1995', 'TILT=NONE', f'1 1000 1 {len(v)} {len(h)} {kind} 2 0 0 0', more, one(v), one(h), *map(one, rows)]) + '\n'); return p
def globe(path, vector=True):
    """The distribution as the light of a ball that is looked at from the side."""
    m = bpy.data.materials.new('m'); m.use_nodes = True; t = m.node_tree; t.nodes.clear(); o = t.nodes.new('ShaderNodeOutputMaterial'); e = t.nodes.new('ShaderNodeEmission'); n = t.nodes.new('ShaderNodeTexIES'); n.mode = 'EXTERNAL'; n.filepath = path; n.inputs['Strength'].default_value = .02
    if vector: c = t.nodes.new('ShaderNodeTexCoord'); t.links.new(c.outputs['Object'], n.inputs[0])
    t.links.new(n.outputs[0], e.inputs['Color']); t.links.new(e.outputs[0], o.inputs[0]); K.paint(K.uv_sphere('b', 1., 96, 48, (0, 0, 0)), m); K.cam((2, -3.4, 1.), (0, 0, 0)); K.render('a', (120, 120), bounces=0)
@K.case
def ies_quarter(): globe(ies('q', [0, 45, 90], Q))
@K.case
def ies_half(): globe(ies('h', [0, 90, 180], Q))
@K.case
def ies_turned(): globe(ies('t', [90, 180, 270], Q))
@K.case
def ies_type_b(): globe(ies('b', [0, 45, 90], [r[:4] for r in Q], [0, 30, 60, 90], 2))
@K.case
def ies_type_a(): globe(ies('a', [0, 45, 90], [[100, 900, 1000, 400, 50], [100, 800, 900, 300, 50], [100, 600, 800, 100, 50]], [-90, -45, 0, 45, 90], 3))
@K.case
def ies_by_normal(): globe(ies('n', [0, 90, 180], Q), False)
@K.case
def ies_lamp():
    l = K.light('POINT', (0, 0, 1.5), 60, shadow_soft_size=.02); d = l.data; d.use_nodes = True; t = d.node_tree; e = next(n for n in t.nodes if n.type == 'EMISSION'); n = t.nodes.new('ShaderNodeTexIES'); n.mode = 'EXTERNAL'; n.filepath = ies('l', [0, 90, 180], Q); n.inputs['Strength'].default_value = .05; t.links.new(n.outputs[0], e.inputs['Strength'])
    l.rotation_euler = (.3, .5, 0); K.paint(K.box('floor', (6, 6, .1), (0, 0, -.05)), K.mat('f', Base_Color=(.7, .7, .7))); K.paint(K.box('wall', (6, .1, 3), (0, 2, 1.5)), K.mat('w', Base_Color=(.6, .7, .8))); K.cam((0, -5, 3), (0, .5, .6)); K.render('a', (160, 120), bounces=2)

def looking(pick, local=False, link=True):
    K.world((.2, .2, .2)); K.light('AREA', (3, -3, 4), 200, size=1.); m = K.mat('look', Base_Color=(0, 0, 0), Emission_Strength=.5); t = m.node_tree; r = t.nodes.new('ShaderNodeRaycast'); r.only_local = local; r.inputs['Length'].default_value = 1.5; b = next(x for x in t.nodes if x.type == 'BSDF_PRINCIPLED')
    if link: g = t.nodes.new('ShaderNodeNewGeometry'); t.links.new(g.outputs['Position'], r.inputs['Position']); r.inputs['Direction'].default_value = (.3, .2, .9)
    half = t.nodes.new('ShaderNodeVectorMath'); half.operation = 'MULTIPLY_ADD'; half.inputs[1].default_value = half.inputs[2].default_value = (.4, .4, .4); t.links.new(r.outputs[pick], half.inputs[0]); t.links.new(half.outputs[0], b.inputs['Emission Color']); K.paint(K.box('floor', (6, 6, .1), (0, 0, -.05)), m); K.paint(K.uv_sphere('b', .5, 48, 24, (-.6, 0, .9)), m if local else K.mat('b', Base_Color=(.8, .2, .1))); K.paint(K.box('c', (.8, .8, .5), (.9, .4, .6)), K.mat('c', Base_Color=(.2, .5, .8))); K.cam((0, -5, 4), (0, 0, .4)); K.render('a', (160, 120), bounces=2)
@K.case
def ray_hit(): looking('Is Hit')
@K.case
def ray_distance(): looking('Hit Distance')
@K.case
def ray_position(): looking('Hit Position')
@K.case
def ray_normal(): looking('Hit Normal')
@K.case
def ray_only_local(): looking('Self Hit', True)
@K.case
def ray_unlinked(): looking('Is Hit', link=False)

K.main()
