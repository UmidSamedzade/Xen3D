"""A small arm with weights, a shape key and an animated pose, for file tests."""
import bpy, math
import numpy as np
from mathutils import Matrix, Quaternion
import kit as K


def skinned():
    a = bpy.data.armatures.new('rig'); o = K.link(bpy.data.objects.new('rig', a)); K.only(o); bpy.ops.object.mode_set(mode='EDIT')
    for n, h, t, p in (('root', (0, 0, 0), (0, 0, .5), None), ('upper', (0, 0, .5), (.1, .3, 1.5), 'root'), ('lower', (.1, .3, 1.5), (0, 0, 2.5), 'upper'), ('hand', (0, 0, 2.5), (0, -.3, 2.8), 'lower')): b = a.edit_bones.new(n); b.head, b.tail, b.parent = h, t, a.edit_bones.get(p) if p else None
    bpy.ops.object.mode_set(mode='OBJECT'); s = K.uv_sphere('arm', 1.25, 16, 16); s.data.transform(Matrix.Translation((0, 0, 1.4)) @ Matrix.Diagonal((.2, .2, 1, 1))); z = np.array([v.co.z for v in s.data.vertices])
    w = np.array([np.clip(1 - np.abs(z - c) / .8, 0, 1) for c in (.25, 1, 2, 2.65)]) + 1e-3; w /= w.sum(0)
    for i, n in enumerate(('root', 'upper', 'lower', 'hand')):
        g = s.vertex_groups.new(name=n)
        for j, x in enumerate(w[i]):
            if x > .005: g.add([j], float(x), 'REPLACE')
    s.shape_key_add(name='Basis'); k = s.shape_key_add(name='bulge')
    for v in k.data: v.co.x *= 1.3
    s.parent = o; K.mod(s, 'ARMATURE', object=o); p = o.pose.bones
    for f, x in ((1, 0), (11, .8), (21, -.4)):
        p['upper'].rotation_quaternion = Quaternion((1, 0, 0), x); p['lower'].rotation_quaternion = Quaternion((0, 1, .3), x)
        for n in ('upper', 'lower'): p[n].keyframe_insert('rotation_quaternion', frame=f)
    sc = bpy.context.scene; sc.frame_start, sc.frame_end = 1, 21; sc.frame_set(1); return o, s
