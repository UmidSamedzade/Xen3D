# Every value node over random inputs, one AOV an output. Writes nodes.json (what was set) and nodes.bin (inputs, then results).
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from harness import *
P = params(7, dict(V=[(-4, 4)] * 3, W=[(-1.5, 1.5)] * 3, U=[(-1.5, 1.5)] * 3, T=[(-1.5, 1.5)] * 3, A=[(0, 1)] * 3, B=[(0, 1)] * 3, C=[(0, 1)] * 3, D=[(0, 6), (1.5, 3), (0.2, 3)], H=[(0, 2)] * 3, L=[(-60, 60)] * 3, K=[(700, 13000), (370, 790), (0.5, 3)], G=[(-1e-1, 1.1)] * 3))
cases = []
def case(node, props=None, inputs=None, outputs=None, **extra): cases.append(dict(node='ShaderNode' + node, props=props or {}, inputs=inputs or {}, outputs=outputs, **extra))
M = [i.identifier for i in bpy.types.ShaderNodeMath.bl_rna.properties['operation'].enum_items]
for op in M:
    case('Math', dict(operation=op), {'Value': 'W.x', 'Value_001': 'U.x', 'Value_002': 'A.x'}, ['Value'])
    case('Math', dict(operation=op), {'Value': 'H.x', 'Value_001': 'H.y', 'Value_002': 'T.y'}, ['Value'])
case('Math', dict(operation='ADD', use_clamp=True), {'Value': 'W.x', 'Value_001': 'U.x'}, ['Value'])
for op in [i.identifier for i in bpy.types.ShaderNodeVectorMath.bl_rna.properties['operation'].enum_items]:
    case('VectorMath', dict(operation=op), {'Vector': 'V', 'Vector_001': 'W', 'Vector_002': 'U', 'Scale': 'H.x'}, ['Value'] if op in ('DOT_PRODUCT', 'DISTANCE', 'LENGTH') else ['Vector'])
blends = [i.identifier for i in bpy.types.ShaderNodeMix.bl_rna.properties['blend_type'].enum_items]
for b in blends: case('Mix', dict(data_type='RGBA', blend_type=b), {'Factor_Float': 'A.x', 'A_Color': 'B', 'B_Color': 'C'}, ['Result_Color'])
for b in ['MIX', 'COLOR', 'ADD', 'BURN', 'DODGE', 'DIVIDE']: case('Mix', dict(data_type='RGBA', blend_type=b, clamp_factor=False, clamp_result=True), {'Factor_Float': 'W.x', 'A_Color': 'H', 'B_Color': 'C'}, ['Result_Color'])
for b in ['MIX', 'MULTIPLY', 'SATURATION']: case('MixRGB', dict(blend_type=b, use_clamp=True), {'Fac': 'W.x', 'Color1': 'H', 'Color2': 'C'}, ['Color'])
for c in (True, False):
    case('Mix', dict(data_type='FLOAT', clamp_factor=c), {'Factor_Float': 'W.x', 'A_Float': 'V.x', 'B_Float': 'U.y'}, ['Result_Float'])
    case('Mix', dict(data_type='VECTOR', clamp_factor=c), {'Factor_Float': 'W.x', 'A_Vector': 'V', 'B_Vector': 'U'}, ['Result_Vector'])
    case('Mix', dict(data_type='VECTOR', factor_mode='NON_UNIFORM', clamp_factor=c), {'Factor_Vector': 'W', 'A_Vector': 'V', 'B_Vector': 'U'}, ['Result_Vector'])
for i in ['LINEAR', 'STEPPED', 'SMOOTHSTEP', 'SMOOTHERSTEP']:
    for c in (True, False):
        case('MapRange', dict(interpolation_type=i, clamp=c), {'Value': 'W.x', 'From Min': 'U.x', 'From Max': 'U.y', 'To Min': 'T.x', 'To Max': 'T.y', 'Steps': 'D.x'}, ['Result'])
        case('MapRange', dict(data_type='FLOAT_VECTOR', interpolation_type=i, clamp=c), {'Vector': 'W', 'From_Min_FLOAT3': 'U', 'From_Max_FLOAT3': 'V', 'To_Min_FLOAT3': 'T', 'To_Max_FLOAT3': 'A', 'Steps_FLOAT3': 'D'}, ['Vector'])
for t in ['MINMAX', 'RANGE']: case('Clamp', dict(clamp_type=t), {'Value': 'V.x', 'Min': 'U.x', 'Max': 'U.y'}, ['Result'])
for m in ['RGB', 'HSV', 'HSL']:
    case('SeparateColor', dict(mode=m), {'Color': 'A'}, ['Red', 'Green', 'Blue']); case('SeparateColor', dict(mode=m), {'Color': 'H'}, ['Red', 'Green', 'Blue'])
    case('CombineColor', dict(mode=m), {'Red': 'A.x', 'Green': 'A.y', 'Blue': 'A.z'}, ['Color']); case('CombineColor', dict(mode=m), {'Red': 'W.x', 'Green': 'A.y', 'Blue': 'H.z'}, ['Color'])
case('SeparateXYZ', {}, {'Vector': 'V'}, ['X', 'Y', 'Z']); case('CombineXYZ', {}, {'X': 'V.y', 'Y': 'W.x', 'Z': 0.25}, ['Vector'])
case('HueSaturation', {}, {'Hue': 'A.x', 'Saturation': 'H.x', 'Value': 'H.y', 'Fac': 'A.y', 'Color': 'B'}, ['Color']); case('HueSaturation', {}, {'Hue': 'W.x', 'Saturation': 'H.x', 'Value': 'H.y', 'Fac': 1.0, 'Color': 'H'}, ['Color'])
case('BrightContrast', {}, {'Color': 'A', 'Bright': 'W.x', 'Contrast': 'U.x'}, ['Color']); case('Gamma', {}, {'Color': 'A', 'Gamma': 'H.x'}, ['Color']); case('Gamma', {}, {'Color': 'W', 'Gamma': 'H.x'}, ['Color'])
case('Invert', {}, {'Fac': 'A.x', 'Color': 'B'}, ['Color']); case('RGBToBW', {}, {'Color': 'H'}, ['Val']); case('Blackbody', {}, {'Temperature': 'K.x'}, ['Color']); case('Wavelength', {}, {'Wavelength': 'K.y'}, ['Color'])
case('Blackbody', {}, {'Temperature': 1500.0}, ['Color'])
for t in ['POINT', 'TEXTURE', 'VECTOR', 'NORMAL']: case('Mapping', dict(vector_type=t), {'Vector': 'V', 'Location': 'W', 'Rotation': 'U', 'Scale': 'H'}, ['Vector']); case('Mapping', dict(vector_type=t), {'Vector': 'V', 'Location': (.5, 1, -2), 'Rotation': (.3, 0, 0), 'Scale': (2, 1, 3)}, ['Vector'])
for t in ['AXIS_ANGLE', 'X_AXIS', 'Y_AXIS', 'Z_AXIS', 'EULER_XYZ']:
    for inv in (False, True): case('VectorRotate', dict(rotation_type=t, invert=inv), {'Vector': 'V', 'Center': 'W', **({'Rotation': 'U'} if t == 'EULER_XYZ' else {'Axis': 'T', 'Angle': 'V.x'} if t == 'AXIS_ANGLE' else {'Angle': 'V.x'})}, ['Vector'])
case('Normal', {}, {'Normal': 'W'}, ['Normal', 'Dot'], out_vector=[0.36, 0.48, 0.8])
case('Fresnel', {}, {'IOR': 'K.z', 'Normal': 'W'}, ['Fac']); case('LayerWeight', {}, {'Blend': 'A.x', 'Normal': 'W'}, ['Fresnel', 'Facing'])
# Curves and ramps.
stops = [[0.1, [1, 0, 0, 1]], [0.35, [0.1, 0.8, 0.2, 0.5]], [0.36, [0, 0, 1, 1]], [0.8, [1, 0.9, 0.3, 0]]]
for i in ['CONSTANT', 'LINEAR', 'EASE', 'CARDINAL', 'B_SPLINE']: case('ValToRGB', {}, {'Fac': 'G.x'}, ['Color', 'Alpha'], ramp=dict(interpolation=i, stops=stops))
case('ValToRGB', {}, {'Fac': 'G.x'}, ['Color', 'Alpha'], ramp=dict(interpolation='LINEAR', stops=[[0, [0, 0, 0, 1]], [1, [1, 1, 1, 1]]]))
for m in ['HSV', 'HSL']:
    for h in ['NEAR', 'FAR', 'CW', 'CCW']: case('ValToRGB', {}, {'Fac': 'G.x'}, ['Color', 'Alpha'], ramp=dict(interpolation='LINEAR', stops=stops, color_mode=m, hue_interpolation=h))
A_, V_, C_ = 'AUTO', 'VECTOR', 'AUTO_CLAMPED'
c1 = [[0, 0.1, A_], [0.3, 0.7, A_], [0.6, 0.35, V_], [1, 0.9, A_]]; c2 = [[0, 0, A_], [0.5, 0.8, C_], [0.7, 0.85, C_], [1, 1, A_]]; c3 = [[0, 0, A_], [1, 1, A_]]; c4 = [[0.2, 0, V_], [0.9, 1.2, V_]]
for e in ['EXTRAPOLATED', 'HORIZONTAL']:
    case('RGBCurve', {}, {'Fac': 'A.x', 'Color': 'H'}, ['Color'], curves=dict(curves=[c1, c2, c4, c2], extend=e)); case('RGBCurve', {}, {'Fac': 1.0, 'Color': 'G'}, ['Color'], curves=dict(curves=[c3, c3, c3, c1], extend=e))
    case('VectorCurve', {}, {'Fac': 'A.x', 'Vector': 'W'}, ['Vector'], curves=dict(curves=[[[-1, -1, A_], [0.2, 0.5, A_], [1, 1, A_]], c1, [[-1, 1, V_], [1, -0.5, V_]]], extend=e)); case('FloatCurve', {}, {'Factor': 'A.x', 'Value': 'G.y'}, ['Value'], curves=dict(curves=[c1], extend=e))
# Textures.
for d in ['1D', '2D', '3D', '4D']:
    vec = {} if d == '1D' else {'Vector': 'V'}; w = {'W': 'W.x'} if d in ('1D', '4D') else {}
    case('TexWhiteNoise', dict(noise_dimensions=d), {**vec, **w}, ['Value', 'Color'])
    for t in ['FBM', 'MULTIFRACTAL', 'HYBRID_MULTIFRACTAL', 'RIDGED_MULTIFRACTAL', 'HETERO_TERRAIN']:
        for n in ([True, False] if t == 'FBM' else [True]):
            extra = {} if t in ('FBM', 'MULTIFRACTAL') else {'Offset': 'A.y'}
            if t in ('HYBRID_MULTIFRACTAL', 'RIDGED_MULTIFRACTAL'): extra['Gain'] = 'H.y'
            case('TexNoise', dict(noise_dimensions=d, noise_type=t, normalize=n), {**vec, **w, **extra, 'Scale': 'D.z', 'Detail': 'D.x', 'Roughness': 'A.x', 'Lacunarity': 'D.y', 'Distortion': 'T.x'}, ['Fac', 'Color'])
    case('TexNoise', dict(noise_dimensions=d), {**vec, **w}, ['Fac', 'Color'])
    for f in ['F1', 'F2', 'SMOOTH_F1', 'DISTANCE_TO_EDGE', 'N_SPHERE_RADIUS']:
        outs = ['Radius'] if f == 'N_SPHERE_RADIUS' else ['Distance'] if f == 'DISTANCE_TO_EDGE' else ['Distance', 'Color'] + (['Position'] if d != '1D' else []) + (['W'] if d in ('1D', '4D') else [])
        for m in (['EUCLIDEAN', 'MANHATTAN', 'CHEBYCHEV', 'MINKOWSKI'] if f in ('F1', 'F2', 'SMOOTH_F1') and d != '1D' else ['EUCLIDEAN']):
            for n in ([False, True] if f != 'N_SPHERE_RADIUS' else [False]):
                i = {**vec, **w, 'Scale': 'D.z', 'Randomness': 'A.z'}
                if f != 'N_SPHERE_RADIUS': i.update({'Detail': 'H.x' if n else 0.0, 'Roughness': 'A.x', 'Lacunarity': 'D.y'})
                if f == 'SMOOTH_F1': i['Smoothness'] = 'B.x'
                if m == 'MINKOWSKI': i['Exponent'] = 'K.z'
                case('TexVoronoi', dict(voronoi_dimensions=d, feature=f, distance=m, normalize=n), i, outs)
for t in ['2D', '3D']: case('TexGabor', dict(gabor_type=t), {'Vector': 'V', 'Scale': 'D.z', 'Frequency': 'D.y', 'Anisotropy': 'A.x', **({'Orientation 2D': 'W.x'} if t == '2D' else {'Orientation 3D': 'U'})}, ['Value', 'Phase', 'Intensity'])
for d in ['X', 'Y', 'Z', 'DIAGONAL']: case('TexWave', dict(bands_direction=d), {'Vector': 'V', 'Scale': 'D.z', 'Phase Offset': 'W.x'}, ['Color', 'Fac'])
for d in ['X', 'Y', 'Z', 'SPHERICAL']: case('TexWave', dict(wave_type='RINGS', rings_direction=d, wave_profile={'X': 'SIN', 'Y': 'SAW', 'Z': 'TRI', 'SPHERICAL': 'SIN'}[d]), {'Vector': 'V', 'Scale': 'A.x', 'Distortion': 'H.x', 'Detail': 'D.x', 'Detail Scale': 'D.z', 'Detail Roughness': 'A.y'}, ['Color', 'Fac'])
for n in (0, 2, 5, 10): case('TexMagic', dict(turbulence_depth=n), {'Vector': 'V', 'Scale': 'D.z', 'Distortion': 'H.x'}, ['Color', 'Fac'])
for t in ['LINEAR', 'QUADRATIC', 'EASING', 'DIAGONAL', 'SPHERICAL', 'QUADRATIC_SPHERE', 'RADIAL']: case('TexGradient', dict(gradient_type=t), {'Vector': 'W'}, ['Color', 'Fac'])
case('TexChecker', {}, {'Vector': 'V', 'Color1': 'A', 'Color2': 'B', 'Scale': 'D.z'}, ['Color', 'Fac'])
case('TexBrick', {}, {'Vector': 'V', 'Color1': 'A', 'Color2': 'B', 'Mortar': 'C'}, ['Color', 'Fac'])
case('TexBrick', dict(offset=0.3, offset_frequency=3, squash=1.4, squash_frequency=2), {'Vector': 'V', 'Color1': 'A', 'Color2': 'B', 'Mortar': 'C', 'Scale': 'D.z', 'Mortar Size': 0.1, 'Mortar Smooth': 'A.x', 'Bias': 'W.x'}, ['Color', 'Fac'])
import math
for i, (e, r, disc) in enumerate([(0.26, 0.0, False), (0.9, 1.2, False), (-0.05, 0.4, False)]):
    for t in ['SINGLE_SCATTERING', 'MULTIPLE_SCATTERING']: case('TexSky', dict(sky_type=t, sun_elevation=e, sun_rotation=r, sun_disc=disc, altitude=[100, 2000, 0][i], air_density=[1, 1.5, 0.7][i], aerosol_density=[1, 0.4, 2][i], ozone_density=[1, 2, 0.5][i]), {'Vector': 'W'}, ['Color'])
for tb in (2.2, 5.0): case('TexSky', dict(sky_type='PREETHAM', turbidity=tb, sun_direction=(0.36, 0.48, 0.8)), {'Vector': 'W'}, ['Color'])

only = [a[5:] for a in sys.argv if a.startswith('only=')]
if only: cases = [c for c in cases if only[0] in c['node']]
arrays = [P[k] for k in P]; meta = dict(points=PTS, params=list(P), cases=[]); CHUNK = 40
for at in range(0, len(cases), CHUNK):
    s = reset(); o = plane(); mat = bpy.data.materials.new("m"); o.data.materials.append(mat); g = Graph(mat.node_tree, {k: image(k, v) for k, v in P.items()}); t = g.t; want = []
    out = g.node('ShaderNodeOutputMaterial')
    for ci, c in enumerate(cases[at:at + CHUNK]):
        n = g.node(c['node'])
        for k, v in c['props'].items(): setattr(n, k, v)
        if 'ramp' in c: ramp(n, c['ramp'])
        if 'curves' in c: curves(n, c['curves'])
        if 'out_vector' in c: n.outputs[0].default_value = c['out_vector']
        g.set(n, c['inputs']); rec = dict(c, outputs=[])
        for oi, ident in enumerate(c['outputs']):
            sock = next(x for x in n.outputs if x.identifier == ident); single = sock.type == 'VALUE'; name = f"a{ci}_{oi}"; a = g.node('ShaderNodeOutputAOV', aov_name=name)
            v = s.view_layers[0].aovs.add(); v.name = name; v.type = 'VALUE' if single else 'COLOR'; t.links.new(sock, a.inputs['Value' if single else 'Color']); want.append((name, single)); rec['outputs'].append([ident, 1 if single else 3])
        meta['cases'].append(rec)
    o_ = render(s)
    for name, single in want: arrays.append(channel(o_, name, ['X'] if single else ['R', 'G', 'B']))
save('nodes' if not only else 'tmp', meta, arrays)
