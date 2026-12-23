"""Times trees on about a million elements; run it in Blender and in Xen3D. `speed.py out.json`."""
import bpy, json, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kit import *

def big(t): return t.grid(1000, 1000, 10.0)
def fields(t):
    v = t.index()
    for i in range(24): v = t.math(('ADD', 'MULTIPLY', 'SINE', 'SQRT', 'POWER', 'SUBTRACT')[i % 6], v, 1.0 + i * .1)
    return t.store(big(t), 'v', v)
def noise(t): return t.store(big(t), 'v', t('ShaderNodeTexNoise'))
def displaced(t): return t('GeometryNodeSetPosition', None, Geometry=big(t), Offset=t('ShaderNodeCombineXYZ', None, Z=t('ShaderNodeTexNoise')))
def normals(t): return t.store(displaced(t), 'n', t('GeometryNodeInputNormal'), 'FLOAT_VECTOR')
def instances(t): return t('GeometryNodeInstanceOnPoints', None, Points=big(t), Instance=t('GeometryNodeMeshCube'), Rotation=t.rnd('FLOAT_VECTOR', 1), Scale=t.rnd('FLOAT_VECTOR', 2))
def realized(t): return t('GeometryNodeRealizeInstances', None, Geometry=t('GeometryNodeInstanceOnPoints', None, Points=t.grid(350, 350), Instance=t('GeometryNodeMeshCube')))
def distributed(t): return t('GeometryNodeDistributePointsOnFaces', None, Mesh=t.grid(300, 300, 10.0), Density=10000.0)
def poisson(t): return t('GeometryNodeDistributePointsOnFaces', {'distribute_method': 'POISSON'}, Mesh=t.grid(100, 100, 10.0), Distance_Min=.03, Density_Max=3000.0)
def extruded(t): return t('GeometryNodeExtrudeMesh', None, Mesh=t.grid(500, 500), Offset_Scale=.1)
def subdivided(t): return t('GeometryNodeSubdivisionSurface', None, Mesh=t.grid(120, 120), Level=3)
def triangulated(t): return t('GeometryNodeTriangulate', None, Mesh=displaced(t))
def deleted(t): return t('GeometryNodeDeleteGeometry', None, Geometry=big(t), Selection=t.rnd('BOOLEAN', 3))
def merged(t): return t('GeometryNodeMergeByDistance', None, Geometry=t('GeometryNodeSplitEdges', None, Mesh=t.grid(400, 400)))
def curves(t): return t('GeometryNodeCurveToMesh', None, Curve=t('GeometryNodeResampleCurve', None, Curve=t('GeometryNodeCurvePrimitiveCircle', None, Resolution=64), Count=100000), Profile_Curve=t('GeometryNodeCurvePrimitiveCircle', None, Resolution=8))
def nearest(t): return t.store(big(t), 'd', out(t('GeometryNodeProximity', None, Target=t('GeometryNodeMeshIcoSphere', None, Subdivisions=6)), 'Distance'))
def repeated(t):
    a, b = t('GeometryNodeRepeatInput'), t('GeometryNodeRepeatOutput'); a.pair_with_output(b); a.inputs[0].default_value = 100; t.g.links.new(t.grid(100, 100).outputs[0], a.inputs[1]); t.g.links.new(t('GeometryNodeSetPosition', None, Geometry=a.outputs[1], Offset=(0, 0, .1)).outputs[0], b.inputs[0]); return b
def each(t):
    a, b = t('GeometryNodeForeachGeometryElementInput'), t('GeometryNodeForeachGeometryElementOutput'); a.pair_with_output(b); b.domain = 'FACE'; t.g.links.new(t.grid(100, 100).outputs[0], a.inputs[0]); e = t('GeometryNodeExtrudeMesh', None, Mesh=next(s for s in a.outputs if s.name == 'Element'), Offset_Scale=t.math('MULTIPLY', a.outputs[0], .001))
    t.g.links.new(e.outputs[0], next(s for s in b.inputs if s.name == 'Geometry')); return [s for s in b.outputs if s.name == 'Geometry'][1]

if __name__ == '__main__':
    a = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else sys.argv[1:]; res = {}
    for f in (fields, noise, displaced, normals, instances, realized, distributed, poisson, extruded, subdivided, triangulated, deleted, merged, curves, nearest, repeated, each):
        if len(a) > 1 and a[1] not in f.__name__: continue
        t = Tree(); t.finish(f(t)); o = base(f.__name__); m = o.modifiers.new('GN', 'NODES'); m.node_group = t.g; best = 1e9
        for k in range(3):
            t.g.nodes.new('NodeReroute'); m.show_viewport = False; bpy.context.view_layer.update(); m.show_viewport = True
            s = time.perf_counter(); dg = bpy.context.evaluated_depsgraph_get(); dg.update(); g = o.evaluated_get(dg).evaluated_geometry(); g.mesh; best = min(best, time.perf_counter() - s)
        res[f.__name__] = round(best * 1000, 1); print(f.__name__, res[f.__name__], 'ms', flush=True); bpy.data.objects.remove(o)
    json.dump(res, open(a[0], 'w'))
