"""Every common shader node as a flat square of emission: no lighting, so errors are the node's own."""
import bpy, math, os
import numpy as np
import kit as K


def node(t, kind, vec=None, inputs=None, **kw):
    n = t.nodes.new('ShaderNode' + kind)
    for k, v in kw.items(): setattr(n, k, v)
    for k, v in (inputs or {}).items(): n.inputs[k].default_value = v
    if vec is not None: t.links.new(vec, n.inputs['Vector'])
    return n
def uv(t, scale=1.): c = t.nodes.new('ShaderNodeTexCoord'); m = node(t, 'Mapping', c.outputs['UV'], {'Scale': (scale,) * 3, 'Location': (.13, .27, .31)}); return m.outputs[0]
def tex(kind, scale=4., out='Color', vec=1., **kw):
    inp = kw.pop('inputs', {})
    def f(t):
        n = node(t, 'Tex' + kind, uv(t, vec), None, **kw)
        for k, v in {**({'Scale': scale} if scale else {}), **inp}.items(): n.inputs[k].default_value = v
        return n.outputs[out]
    return f
def ramp_xy(t):
    s = node(t, 'SeparateXYZ', None); t.links.new(uv(t), s.inputs[0]); return s.outputs[0], s.outputs[1]
def show(items, cols=8, spp=64, **k): K.world((0, 0, 0), 0); K.render('grid', spp=spp, **K.tiles(items, cols), **k)

@K.case
def noise():
    d = {f'{b} {n}D': tex('Noise', noise_dimensions=f'{n}D', noise_type=b, inputs={'Detail': 3.}) for n in (1, 2, 3, 4) for b in ('FBM', 'MULTIFRACTAL', 'RIDGED_MULTIFRACTAL', 'HYBRID_MULTIFRACTAL', 'HETERO_TERRAIN') if n > 1}
    d.update(factor=tex('Noise', out=0), detail0=tex('Noise', inputs={'Detail': 0.}), detail15=tex('Noise', inputs={'Detail': 15.}), rough=tex('Noise', inputs={'Roughness': .9, 'Lacunarity': 2.7}), distort=tex('Noise', inputs={'Distortion': 1.5}), raw=tex('Noise', normalize=False), huge=tex('Noise', scale=900., inputs={'Detail': 1.}), fraction=tex('Noise', inputs={'Detail': 2.5})); show(d)
@K.case
def voronoi():
    d = {f'{f} {m}': tex('Voronoi', out='Distance', feature=f, distance=m) for f in ('F1', 'F2', 'SMOOTH_F1') for m in ('EUCLIDEAN', 'MANHATTAN', 'CHEBYCHEV', 'MINKOWSKI')}
    d.update({'edge': tex('Voronoi', out='Distance', feature='DISTANCE_TO_EDGE'), 'radius': tex('Voronoi', out='Radius', feature='N_SPHERE_RADIUS'), 'color': tex('Voronoi'), 'position': tex('Voronoi', out='Position'), '2D': tex('Voronoi', voronoi_dimensions='2D', out='Distance'), '4D': tex('Voronoi', voronoi_dimensions='4D', out='Distance'), 'detail': tex('Voronoi', out='Distance', inputs={'Detail': 3., 'Roughness': .7}), 'random': tex('Voronoi', out='Distance', inputs={'Randomness': .3}), 'normal': tex('Voronoi', out='Distance', normalize=True)}); show(d)
@K.case
def patterns():
    d = {f'wave {w} {p}': tex('Wave', wave_type=w, wave_profile=p) for w in ('BANDS', 'RINGS') for p in ('SIN', 'SAW', 'TRI')}; d.update({'wave distort': tex('Wave', inputs={'Distortion': 3., 'Detail': 2.}), 'magic': tex('Magic'), 'magic5': tex('Magic', turbulence_depth=5), 'checker': tex('Checker', 5.), 'brick': tex('Brick', 3.), 'brick offset': tex('Brick', 3., offset=.3, squash=2., squash_frequency=3), 'white 3D': tex('WhiteNoise', None), 'white value': tex('WhiteNoise', None, 'Value', noise_dimensions='2D'), 'gabor': tex('Gabor', out='Value')})
    d.update({f'gradient {g}': tex('Gradient', None, gradient_type=g) for g in ('LINEAR', 'QUADRATIC', 'EASING', 'DIAGONAL', 'SPHERICAL', 'QUADRATIC_SPHERE', 'RADIAL')}); show(d)
@K.case
def image_texture():
    n = 16; rng = np.random.default_rng(1); px = np.concatenate([rng.random((n, n, 3)), np.ones((n, n, 1))], -1).astype(np.float32)
    def im(space): i = bpy.data.images.new(space, n, n); i.colorspace_settings.name = space; i.pixels.foreach_set(px.ravel()); i.pack(); return i
    a, b = im('sRGB'), im('Non-Color'); d = {f'{p} {e}': tex('Image', None, image=a, interpolation=p, extension=e, vec=2.) for p in ('Linear', 'Closest', 'Cubic') for e in ('REPEAT', 'EXTEND', 'CLIP', 'MIRROR')}; d.update({'non-color': tex('Image', None, image=b), 'sphere': tex('Image', None, image=a, projection='SPHERE'), 'tube': tex('Image', None, image=a, projection='TUBE'), 'box': tex('Image', None, image=a, projection='BOX', projection_blend=.2), 'environment': tex('Environment', None, image=a), 'alpha': tex('Image', None, 'Alpha', image=a)}); show(d)
@K.case
def math_all():
    ops = 'ADD SUBTRACT MULTIPLY DIVIDE MULTIPLY_ADD POWER LOGARITHM SQRT INVERSE_SQRT ABSOLUTE EXPONENT MINIMUM MAXIMUM LESS_THAN GREATER_THAN SIGN COMPARE SMOOTH_MIN SMOOTH_MAX ROUND FLOOR CEIL TRUNC FRACT MODULO FLOORED_MODULO WRAP SNAP PINGPONG SINE COSINE TANGENT ARCSINE ARCCOSINE ARCTANGENT ARCTAN2 SINH COSH TANH RADIANS DEGREES'.split()
    def f(op):
        def g(t): x, y = ramp_xy(t); m = node(t, 'Math', operation=op); a = node(t, 'MapRange', None, {'To Min': -1.5, 'To Max': 1.5}); t.links.new(x, a.inputs['Value']); t.links.new(a.outputs[0], m.inputs[0]); t.links.new(y, m.inputs[1]); m.inputs[2].default_value = .4; return m.outputs[0]
        return g
    show({o: f(o) for o in ops}, 9)
@K.case
def vector_math_all():
    ops = 'ADD SUBTRACT MULTIPLY DIVIDE MULTIPLY_ADD CROSS_PRODUCT PROJECT REFLECT REFRACT FACEFORWARD DOT_PRODUCT DISTANCE LENGTH SCALE NORMALIZE ABSOLUTE MINIMUM MAXIMUM FLOOR CEIL FRACTION MODULO WRAP SNAP SINE COSINE TANGENT POWER SIGN'.split()
    def f(op):
        def g(t):
            m = node(t, 'VectorMath', operation=op); t.links.new(uv(t, 2.), m.inputs[0]); m.inputs[1].default_value = (.6, -.3, .74); m.inputs[2].default_value = (.2, .1, .9)
            if 'Scale' in m.inputs: m.inputs['Scale'].default_value = .7
            return next(o for o in m.outputs if o.enabled)
        return g
    show({o: f(o) for o in ops}, 8)
@K.case
def mix_modes():
    def f(mode, clamp=False):
        def g(t):
            m = node(t, 'Mix', data_type='RGBA', blend_type=mode, clamp_result=clamp); a = node(t, 'TexNoise', uv(t)); t.links.new(a.outputs['Color'], next(i for i in m.inputs if i.identifier == 'A_Color')); next(i for i in m.inputs if i.identifier == 'B_Color').default_value = (.8, .3, .1, 1); x, y = ramp_xy(t); t.links.new(x, m.inputs[0]); return next(o for o in m.outputs if o.identifier == 'Result_Color')
        return g
    show({m: f(m) for m in 'MIX DARKEN MULTIPLY BURN LIGHTEN SCREEN DODGE ADD OVERLAY SOFT_LIGHT LINEAR_LIGHT DIFFERENCE EXCLUSION SUBTRACT DIVIDE HUE SATURATION COLOR VALUE'.split()} | {'clamped add': f('ADD', True)}, 7)
@K.case
def color_and_converters():
    def on(kind, out=0, sock=0, src='noise', inputs=None, setup=None, **kw):
        def g(t):
            n = node(t, kind, None, inputs, **kw); s = node(t, 'TexNoise', uv(t)).outputs['Color'] if src == 'noise' else ramp_xy(t)[0]; t.links.new(s, n.inputs[sock])
            if setup: setup(n)
            return n.outputs[out]
        return g
    def ramp(mode, space='RGB'):
        def s(n): r = n.color_ramp; r.color_mode = space; r.elements[0].color = (.1, .2, .8, 1); r.elements[1].position = .8; e = r.elements.new(.4); e.color = (.9, .6, .1, 1); (setattr(r, 'interpolation', mode) if space == 'RGB' else setattr(r, 'hue_interpolation', mode))
        return s
    def curve(n): c = n.mapping.curves[3]; c.points[0].location = (0, .1); p = c.points.new(.4, .7); n.mapping.curves[0].points.new(.5, .3); n.mapping.update()
    d = {f'ramp {m}': on('ValToRGB', src='x', setup=ramp(m)) for m in ('LINEAR', 'EASE', 'CONSTANT', 'CARDINAL', 'B_SPLINE')}; d.update({f'ramp hsv {m}': on('ValToRGB', src='x', setup=ramp(m, 'HSV')) for m in ('NEAR', 'FAR', 'CW')})
    d.update({f'range {i}': on('MapRange', src='x', interpolation_type=i, inputs={'From Min': .2, 'From Max': .9, 'To Min': 1., 'To Max': .1}) for i in ('LINEAR', 'STEPPED', 'SMOOTHSTEP', 'SMOOTHERSTEP')}); d.update({'range free': on('MapRange', src='x', clamp=False, inputs={'From Max': .5}), 'clamp': on('Clamp', src='x', inputs={'Min': .3, 'Max': .6}), 'hue sat': on('HueSaturation', sock='Color', inputs={'Hue': .7, 'Saturation': 1.4, 'Value': .8}), 'bright': on('BrightContrast', inputs={'Bright': .1, 'Contrast': .4}), 'gamma': on('Gamma', inputs={'Gamma': 2.2}), 'invert': on('Invert', sock='Color', inputs={'Fac': .8}), 'curves': on('RGBCurve', sock='Color', setup=curve), 'bw': on('RGBToBW'), 'separate HSV': on('SeparateColor', mode='HSV'), 'separate HSL': on('SeparateColor', out=2, mode='HSL'), 'combine HSV': on('CombineColor', src='x', mode='HSV', inputs={1: .7, 2: .6}), 'blackbody': lambda t: node(t, 'Blackbody', None, {0: 3200.}).outputs[0], 'wavelength': lambda t: node(t, 'Wavelength', None, {0: 560.}).outputs[0]}); show(d)
@K.case
def inputs_and_vectors():
    def coord(o): return lambda t: node(t, 'TexCoord').outputs[o]
    def geo(o): return lambda t: node(t, 'NewGeometry').outputs[o]
    def rot(k, **i): return lambda t: node(t, 'VectorRotate', uv(t), i, rotation_type=k).outputs[0]
    def mapp(k): return lambda t: node(t, 'Mapping', uv(t), {'Rotation': (.3, .5, .7), 'Scale': (1, 2, .5)}, vector_type=k).outputs[0]
    d = {f'coord {o}': coord(o) for o in ('Generated', 'Normal', 'UV', 'Object', 'Camera', 'Window')}; d.update({f'geometry {o}': geo(o) for o in ('Position', 'Normal', 'True Normal', 'Incoming', 'Backfacing', 'Pointiness')}); d.update({f'map {k}': mapp(k) for k in ('POINT', 'TEXTURE', 'VECTOR', 'NORMAL')}); d.update({f'rotate {k}': rot(k, Angle=.8) for k in ('AXIS_ANGLE', 'X_AXIS', 'Z_AXIS')}); d['rotate euler'] = rot('EULER_XYZ', Rotation=(.2, .4, .6))
    d.update({'fresnel': lambda t: node(t, 'Fresnel').outputs[0], 'facing': lambda t: node(t, 'LayerWeight', None, {'Blend': .3}).outputs['Fresnel'], 'camera': lambda t: node(t, 'CameraData').outputs['View Distance'], 'light path': lambda t: node(t, 'LightPath').outputs['Is Camera Ray'], 'object': lambda t: node(t, 'ObjectInfo').outputs['Location'], 'uv map': lambda t: node(t, 'UVMap', uv_map='UVMap').outputs[0], 'attribute': lambda t: node(t, 'Attribute', attribute_name='UVMap').outputs['Vector'], 'wire': lambda t: node(t, 'Wireframe', None, {'Size': .1}).outputs[0], 'transform': lambda t: node(t, 'VectorTransform', None, {0: (.3, .5, .7)}, convert_from='CAMERA', convert_to='WORLD').outputs[0], 'tangent': lambda t: node(t, 'Tangent', direction_type='UV_MAP').outputs[0]}); show(d)
@K.case
def bump_and_normal():
    def bump(**k):
        def g(t): b = node(t, 'Bump', None, k); t.links.new(node(t, 'TexNoise', uv(t), {'Scale': 6.}).outputs[0], b.inputs['Height']); return b.outputs[0]
        return g
    def nmap(space): return lambda t: node(t, 'NormalMap', None, {'Color': (.7, .4, .9, 1), 'Strength': .8}, space=space).outputs[0]
    show({'bump': bump(Distance=.05), 'bump far': bump(Distance=.2, Strength=.5), **{f'map {s}': nmap(s) for s in ('TANGENT', 'OBJECT', 'WORLD')}, 'ao': lambda t: node(t, 'AmbientOcclusion', samples=8).outputs['AO'], 'bevel': lambda t: node(t, 'Bevel', samples=4).outputs[0]}, 4)

@K.case
def radial_tiling():
    """Every output of the node, over whole and broken numbers of sides, sharp, bevelled and round."""
    def f(out, sides, r, norm):
        def g(t):
            v = node(t, 'VectorMath', uv(t, 3.), operation='SUBTRACT'); v.inputs[1].default_value = (1.7, 1.6, 0); n = node(t, 'RadialTiling', v.outputs[0], {'Sides': sides, 'Roundness': r}, normalize=norm); o = n.outputs[out]; m = node(t, 'VectorMath', None, operation='MULTIPLY_ADD'); t.links.new(o, m.inputs[0]); m.inputs[1].default_value = m.inputs[2].default_value = (.15,) * 3; return m.outputs[0]
        return g
    d = {f'{out} {s} {r} {n}': f(out, s, r, n) for out in ('Segment Coordinates', 'Segment Width', 'Segment Rotation') for s in (2., 5., 2.6, 4.3, 7.8) for r in (0., .4, 1.) if (s, r) != (2., .4) for n in (False, True)[:2 if out == 'Segment Coordinates' else 1]}  # two sides, partly round: Cycles divides by cos(pi / 2), so only rounding errors are left
    d.update({f'id {s}': f('Segment ID', s, 0., False) for s in (1., 5., 4.3)}); show(d, cols=10)
K.main()
