"""What editing needs besides the data: the 3D cursor and the orientation that transforms work in."""
from _xen3d_lazy import json
import _xen3d as X
from mathutils import Matrix, Vector, Euler, Quaternion
_NAMES = ('GLOBAL', 'LOCAL', 'NORMAL', 'GIMBAL', 'VIEW', 'CURSOR', 'PARENT')


class _Kept:
    """Values kept with the scene, as JSON in a hidden custom property."""
    _key = ''; _plain = {}
    def __init__(self, scene): self._s = scene
    def _get(self, k): return json.loads(self._s._custom_get(self._key) or '{}').get(k, self._plain[k])
    def _set(self, k, v): d = json.loads(self._s._custom_get(self._key) or '{}'); d[k] = v; self._s._custom_set(self._key, json.dumps(d))


class Cursor(_Kept):
    """`scene.cursor`."""
    _key = '_xen:cursor'; _plain = {'location': [0.0] * 3, 'rotation': [1.0, 0, 0, 0], 'rotation_mode': 'XYZ'}
    def _mu_get(self, k): return self._get('location') if k == 'location' else list(getattr(self, k))
    def _mu_set(self, k, v): self._set('location', list(v)) if k == 'location' else setattr(self, k, v)
    location = property(lambda self: X.owned('Vector', self, 'location', self._get('location')), lambda self, v: self._set('location', [float(x) for x in v]))
    rotation_mode = property(lambda self: self._get('rotation_mode'), lambda self, v: self._set('rotation_mode', v))
    rotation_quaternion = property(lambda self: Quaternion(self._get('rotation')), lambda self, v: self._set('rotation', list(v)))
    rotation_euler = property(lambda self: Quaternion(self._get('rotation')).to_euler(self.rotation_mode if len(self.rotation_mode) == 3 else 'XYZ'), lambda self, v: self._set('rotation', list((v if isinstance(v, Euler) else Euler(v)).to_quaternion())))
    @property
    def rotation_axis_angle(self): a, w = Quaternion(self._get('rotation')).to_axis_angle(); return (w, *a)
    @rotation_axis_angle.setter
    def rotation_axis_angle(self, v): self._set('rotation', list(Quaternion(v[1:], v[0])))
    @property
    def matrix(self): return Matrix.Translation(self._get('location')) @ Quaternion(self._get('rotation')).to_matrix().to_4x4()
    @matrix.setter
    def matrix(self, m): m = Matrix(m); self.location = m.to_translation(); self.rotation_quaternion = m.to_quaternion()


class Slot(_Kept):
    """One of `scene.transform_orientation_slots`."""
    _key = '_xen:orient'; _plain = {'type': 'GLOBAL', 'custom': {}, 'use': False}
    type = property(lambda self: self._get('type'))
    @type.setter
    def type(self, v):
        if v not in _NAMES and v not in self._get('custom'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {(*_NAMES, *self._get("custom"))}')
        self._set('type', v)
    use = property(lambda self: self._get('use'), lambda self, v: self._set('use', bool(v)))
    @property
    def custom_orientation(self): n = self.type; m = self._get('custom').get(n); return m and type('TransformOrientation', (), {'name': n, 'matrix': Matrix(m)})()
def slots(scene): return [Slot(scene)]
