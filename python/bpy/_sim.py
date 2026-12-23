"""Physics settings: rigid bodies, cloth, soft bodies, fields, particles, fluids, dynamic paint and their caches."""
import _xen3d as X
from . import _data, _scene, _state as S
from ._rna import cls, impl, sub, wrap, forget, bpy_prop_collection

_FORCE = {'FORCE', 'WIND', 'VORTEX', 'MAGNET', 'HARMONIC', 'CHARGE', 'LENNARDJ', 'TEXTURE', 'GUIDE', 'BOID', 'TURBULENCE', 'DRAG', 'FLUID_FLOW'}


def _below(name, path):
    """A group inside a group: one level further down the same address."""
    def get(self):
        t = self._where; return sub(cls(name), self._owner, (*t[:-1], f'{t[-1]}.{path}') if t[0] != 'psys' else ('psysdot', t[1], path), _owner=self._owner, _where=(*t[:-1], f'{t[-1]}.{path}') if t[0] != 'psys' else ('psysdot', t[1], path))
    return property(get)
def _at(name, owner, loc): return sub(cls(name), owner, loc, _owner=owner, _where=loc)


# ---- objects and the scene ----
def _group(name, path, there=None):
    def get(self): return _at(name, self, ('nested', path)) if (X.group_has(self, path) if there is None else there(self)) else None
    return property(get)
def _with(kind): return lambda o: any(k == kind for _, k in X.modifier_names(o))
_O = _data.Object
_O.rigid_body = _group('RigidBodyObject', 'rigid_body'); _O.rigid_body_constraint = _group('RigidBodyConstraint', 'rigid_body_constraint')
_O.field = _group('FieldSettings', 'field'); _O.collision = _group('CollisionSettings', 'collision', _with('COLLISION')); _O.soft_body = _group('SoftBodySettings', 'soft_body', _with('SOFT_BODY'))
_scene.Scene.rigidbody_world = _group('RigidBodyWorld', 'rigidbody_world')
@impl('RigidBodyWorld')
class RigidBodyWorld: effector_weights = _below('EffectorWeights', 'effector_weights'); point_cache = _below('PointCache', 'point_cache')
@impl('SoftBodySettings')
class SoftBodySettings: effector_weights = _below('EffectorWeights', 'effector_weights')
@impl('ClothSettings')
class ClothSettings:
    effector_weights = _below('EffectorWeights', 'effector_weights')
    @property
    def rest_shape_key(self): d = self._owner.data; n = self._get('rest_shape_key'); return d.shape_keys.key_blocks.get(n) if n and getattr(d, 'shape_keys', None) else None
    @rest_shape_key.setter
    def rest_shape_key(self, k): self._set('rest_shape_key', k.name if k is not None else '')
@impl('FieldSettings')
class FieldSettings:
    """A new kind of field starts with that kind's own values."""
    type = property(lambda self: self._get('type'))
    @type.setter
    def type(self, v):
        if v != 'NONE' and v not in _FORCE: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {("NONE", *sorted(_FORCE))}')
        self._set('type', v)


# ---- modifiers ----
def _mod(name, path, when=None):
    def get(self): return _at(name, self._object, ('modnested', self.name, path)) if when is None or when(self) else None
    return property(get)
@impl('ClothModifier')
class ClothModifier: settings = _mod('ClothSettings', 'settings'); collision_settings = _mod('ClothCollisionSettings', 'collision_settings'); point_cache = _mod('PointCache', 'point_cache'); solver_result = None
@impl('SoftBodyModifier')
class SoftBodyModifier: settings = property(lambda self: self._object.soft_body); point_cache = property(lambda self: _at('PointCache', self._object, ('nested', 'soft_body.point_cache')))
@impl('CollisionModifier')
class CollisionModifier: settings = property(lambda self: self._object.collision)
@impl('FluidModifier')
class FluidModifier: domain_settings = _mod('FluidDomainSettings', 'domain_settings', lambda m: m.fluid_type == 'DOMAIN'); flow_settings = _mod('FluidFlowSettings', 'flow_settings', lambda m: m.fluid_type == 'FLOW'); effector_settings = _mod('FluidEffectorSettings', 'effector_settings', lambda m: m.fluid_type == 'EFFECTOR')
@impl('ParticleSystemModifier')
class ParticleSystemModifier: particle_system = property(lambda self: ParticleSystems(self._object)[[n for n, k in X.modifier_names(self._object) if k == 'PARTICLE_SYSTEM'].index(self.name)])
def _added(o, name, kind):
    if kind == 'PARTICLE_SYSTEM': X.psys_edit(o, add=name, settings=_scene_data().particles.new('ParticleSettings')._h)
    elif kind == 'COLLISION' and not X.group_has(o, 'collision'): X.group_new(o, 'collision')
    elif kind == 'SOFT_BODY': X.group_new(o, 'soft_body')
def _removed(o, name):
    kind = dict(X.modifier_names(o)).get(name)
    if kind == 'PARTICLE_SYSTEM': X.psys_edit(o, remove=[n for n, k in X.modifier_names(o) if k == kind].index(name)); forget(o, ('psys',)); forget(o, ('psysdot',))
    elif kind == 'SOFT_BODY': X.group_remove(o, 'soft_body')
def _scene_data(): from ._blenddata import data; return data
_M = _data.Modifiers; _new, _remove, _clear = _M.new, _M.remove, _M.clear
def _m_new(self, name, type):
    if type == 'SOFT_BODY' and _with(type)(self._o): raise RuntimeError('Error: Only one modifier of this type is allowed')
    m = _new(self, name, type); _added(self._o, m.name, type); return m
def _m_remove(self, m): _removed(self._o, m.name); _remove(self, m)
def _m_clear(self):
    for n in self._names(): _removed(self._o, n)
    _clear(self)
_M.new, _M.remove, _M.clear = _m_new, _m_remove, _m_clear


# ---- caches ----
@impl('PointCache')
class PointCache:
    """What a simulation keeps of the frames it has been through."""
    def _which(self):
        w = self._where; o = self._owner; h = getattr(o, '_h', None)
        if w[-1] == 'rigidbody_world.point_cache': return dict(bodies=True)
        if w[0] == 'modnested': return dict(object=h, name=w[1])
        if w[0] == 'psysdot': return dict(object=h, name=[n for n, k in X.modifier_names(o) if k == 'PARTICLE_SYSTEM'][w[1]])
        return dict(object=h, name=next(n for n, k in X.modifier_names(o) if k == 'SOFT_BODY'))
    is_baked = property(lambda self: bool(self._get('is_baked'))); is_baking = is_frame_skip = False
    is_outdated = property(lambda self: X.sim_info(S.doc, **self._which()) is None)
    @property
    def info(self):
        i = X.sim_info(S.doc, **self._which())
        if i is None: return ''
        return f'{i[0]} frames on disk' if i[3] else f'{i[0]} frames in memory ({i[2] / 1024:.0f} KiB).'
    point_caches = property(lambda self: PointCaches(self))
class PointCaches(bpy_prop_collection):
    _what = 'PointCaches'
    def __init__(self, c): self._c = c
    def _items(self): return [self._c]
    active_index = 0


# ---- particle systems ----
class ParticleSystems(bpy_prop_collection):
    _what = 'ParticleSystems'
    def __init__(self, o): self._o = o
    def _names(self): return [n for n, _ in X.psys_list(self._o)]
    def _items(self): return [_at('ParticleSystem', self._o, ('psys', i)) for i in range(len(X.psys_list(self._o)))]
    @property
    def active_index(self): n = len(self); return min(self._o.__dict__.get('_psys', n - 1), n - 1) if n else 0
    @active_index.setter
    def active_index(self, i): self._o.__dict__['_psys'] = i
    @property
    def active(self): n = len(self); return self[self.active_index] if n else None
_O.particle_systems = property(ParticleSystems)
@impl('ParticleSystem')
class ParticleSystem:
    effector_weights = property(lambda self: self.settings.effector_weights); point_cache = _below('PointCache', 'point_cache'); id_data = property(lambda self: self._owner)
    @property
    def name(self): return X.psys_list(self._owner)[self._where[1]][0]
    @name.setter
    def name(self, v): X.psys_edit(self._owner, index=self._where[1], name=v)
    @property
    def settings(self): h = X.psys_list(self._owner)[self._where[1]][1]; return wrap(self._doc, h.h) if h else None
    @settings.setter
    def settings(self, v): _data._need(v, 'ParticleSettings', 'bpy_struct: item.attr = val: ParticleSystem.settings'); X.psys_edit(self._owner, index=self._where[1], settings=v._h)
def _dot(name, path): return property(lambda self: _at(name, self, ('dot', path)))
@impl('ParticleSettings')
class ParticleSettings:
    effector_weights = _dot('EffectorWeights', 'effector_weights'); force_field_1 = _dot('FieldSettings', 'force_field_1'); force_field_2 = _dot('FieldSettings', 'force_field_2'); boids = _dot('BoidSettings', 'boids'); fluid = _dot('SPHFluidSettings', 'fluid')
