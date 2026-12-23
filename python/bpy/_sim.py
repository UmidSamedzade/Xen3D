"""Physics settings: rigid bodies, cloth, soft bodies, fields, particles, fluids, dynamic paint and their caches."""
import _xen3d as X
from . import _data, _scene, _state as S
from ._rna import cls, impl, sub, wrap, forget, bpy_prop_collection
if X.LITE:
    def _left_out(*_a, **_k): raise X.Error('physics and particles are not part of Xen3D Lite, which has modelling, materials and textures')
    for _n in ('fluid_cells', 'fluid_grid', 'sim_info', 'hairs', 'particles'): setattr(X, _n, _left_out)

_FORCE = {'FORCE', 'WIND', 'VORTEX', 'MAGNET', 'HARMONIC', 'CHARGE', 'LENNARDJ', 'TEXTURE', 'GUIDE', 'BOID', 'TURBULENCE', 'DRAG', 'FLUID_FLOW'}


def _below(name, path):
    """A group inside a group: one level further down the same address."""
    def get(self):
        t = self._where; return sub(cls(name), self._owner, (*t[:-1], f'{t[-1]}.{path}') if t[0] != 'psys' else ('psysdot', t[1], path), _owner=self._owner, _where=(*t[:-1], f'{t[-1]}.{path}') if t[0] != 'psys' else ('psysdot', t[1], path))
    return property(get)
def _at(name, owner, loc): return sub(cls(name), owner, loc, _owner=owner, _where=loc)


# ---- objects and the scene ----
def _group(name, path, there=None):
    def get(self): return _at(name, self, ('nested', path)) if (X.settings_has(self, path) if there is None else there(self)) else None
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
def _twins(name, others, k=1.0):
    """One value under several names, as Blender keeps it; `k` is what the others count for."""
    def put(self, v):
        if not isinstance(v, (int, float)): raise TypeError(f'bpy_struct: item.attr = val: {type(self).__name__}.{name} expected a float type, not {type(v).__name__}')
        self._set(name, float(v))
        for o in others: self._set(o, float(v) * k)
    return property(lambda self: self._get(name), put)
@impl('FieldSettings')
class FieldSettings:
    """A new kind of field starts with that kind's own values."""
    type = property(lambda self: self._get('type'))
    @type.setter
    def type(self, v):
        if v != 'NONE' and v not in _FORCE: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {("NONE", *sorted(_FORCE))}')
        self._set('type', v)
_same = [('strength', 'linear_drag', 'guide_minimum'), ('harmonic_damping', 'quadratic_drag'), ('flow', 'inflow'), ('size', 'rest_length')]
for _g in _same:
    for _n in _g: setattr(FieldSettings, _n, _twins(_n, [x for x in _g if x != _n]))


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
class FluidModifier:
    fluid_type = property(lambda self: self._get('fluid_type'))
    @fluid_type.setter
    def fluid_type(self, v):
        if v not in ('NONE', 'DOMAIN', 'FLOW', 'EFFECTOR'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'NONE\', \'DOMAIN\', \'FLOW\', \'EFFECTOR\')')
        self._set('fluid_type', v)
        if v == 'DOMAIN': self._object.display_type = 'WIRE'
    domain_settings = _mod('FluidDomainSettings', 'domain_settings', lambda m: m.fluid_type == 'DOMAIN'); flow_settings = _mod('FluidFlowSettings', 'flow_settings', lambda m: m.fluid_type == 'FLOW'); effector_settings = _mod('FluidEffectorSettings', 'effector_settings', lambda m: m.fluid_type == 'EFFECTOR')
@impl('ParticleSystemModifier')
class ParticleSystemModifier: particle_system = property(lambda self: ParticleSystems(self._object)[[n for n, k in X.modifier_names(self._object) if k == 'PARTICLE_SYSTEM'].index(self.name)])
def _added(o, name, kind):
    if kind == 'PARTICLE_SYSTEM': X.psys_edit(o, add=name, settings=_scene_data().particles.new('ParticleSettings')._h)
    elif kind == 'COLLISION' and not X.settings_has(o, 'collision'): X.settings_new(o, 'collision')
    elif kind == 'SOFT_BODY': X.settings_new(o, 'soft_body')
def _removed(o, name):
    kind = dict(X.modifier_names(o)).get(name)
    if kind == 'PARTICLE_SYSTEM': X.psys_edit(o, remove=[n for n, k in X.modifier_names(o) if k == kind].index(name)); forget(o, ('psys',)); forget(o, ('psysdot',))
    elif kind == 'SOFT_BODY': X.settings_remove(o, 'soft_body')
def _scene_data(): from ._blenddata import data; return data
_M = _data.Modifiers; _new, _remove, _clear = _M.new, _M.remove, _M.clear
def _m_new(self, name, type):
    if type == 'SOFT_BODY' and _with(type)(self._o): raise RuntimeError('Error: Only one modifier of this type is allowed')
    if X.LITE and type in ('CLOTH', 'SOFT_BODY', 'FLUID', 'DYNAMIC_PAINT', 'PARTICLE_SYSTEM', 'PARTICLE_INSTANCE', 'EXPLODE', 'COLLISION'): raise X.Error(f'the {type} modifier is not part of Xen3D Lite, which has modelling, materials and textures')
    m = _new(self, name, type)
    if m is not None: _added(self._o, m.name, type)
    return m
def _m_remove(self, m): _removed(self._o, m.name); _remove(self, m)
def _m_clear(self):
    for n in self._names(): _removed(self._o, n)
    _clear(self)
_M.new, _M.remove, _M.clear = _m_new, _m_remove, _m_clear


# ---- fluids ----
_WET = {'use_flip_particles': ('Liquid', 'Liquid Particle System', 'LiquidParticleSettings', 'FLIP'), 'use_spray_particles': ('Spray', 'Spray Particle System', 'SprayParticleSettings', 'SPRAY'), 'use_foam_particles': ('Foam', 'Foam Particle System', 'FoamParticleSettings', 'FOAM'), 'use_bubble_particles': ('Bubbles', 'Bubble Particle System', 'BubbleParticleSettings', 'BUBBLE'), 'use_tracer_particles': ('Tracers', 'Tracer Particle System', 'TracerParticleSettings', 'TRACER')}
_SIDES = ['use_collision_border_' + s for s in ('front', 'back', 'left', 'right', 'top', 'bottom')]
def _wet(key):
    name, mod, settings, kind = _WET[key]
    def put(self, v):
        o = self._owner; old = [m for m in o.modifiers if m.type == 'PARTICLE_SYSTEM' and m.particle_system.settings.type == kind]; self._set(key, bool(v))
        if v and not old: m = o.modifiers.new(mod, 'PARTICLE_SYSTEM'); p = m.particle_system; p.name = name; s = p.settings; s.name = settings; s._set('type', kind); s.physics_type = 'NO'
        elif not v: [o.modifiers.remove(m) for m in old]
    return property(lambda self: bool(self._get(key)), put)
def _vec3(v): from mathutils import Vector; return Vector(v)
def _cells(self): S.fresh(); o = self._owner; return X.fluid_cells(o._doc, o._h)
def _grid(name, k=lambda s: 1.0):
    def get(self):
        import numpy as np
        S.fresh(); o = self._owner; g = X.fluid_grid(o._doc, o._h, name)
        if g is None: return np.zeros(0, np.float32)
        n, at, whole, fine, raw = g; c = len(raw) // 4 // max(n[0] * n[1] * n[2], 1) if raw else 1; a = np.frombuffer(raw, np.float32).reshape(n[2], n[1], n[0], c) * k(self)
        if name == 'color': d = np.frombuffer(X.fluid_grid(o._doc, o._h, 'density')[4], np.float32); d = d.reshape(n[2], n[1], n[0], 1) if d.size == n[0] * n[1] * n[2] else np.ones_like(a[..., :1]); a = np.concatenate([a * d, d], -1); c = 4
        if not self.use_adaptive_domain:
            f = np.zeros((*[w * fine for w in reversed(whole)], c), np.float32); z, y, x = (v * fine for v in reversed(at)); f[z:z + n[2], y:y + n[1], x:x + n[0]] = a; a = f
        return a.reshape(-1)
    return property(get)
@impl('FluidDomainSettings')
class FluidDomainSettings:
    """The grids are numpy arrays, x fastest. Velocities are in cells a time unit of 0.4 seconds, as in Blender."""
    effector_weights = property(lambda self: _at('EffectorWeights', self._owner, ('modnested', self._where[1], 'domain_settings.effector_weights')))
    domain_type = property(lambda self: self._get('domain_type'))
    @domain_type.setter
    def domain_type(self, v):
        if v not in ('GAS', 'LIQUID'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'GAS\', \'LIQUID\')')
        self._set('domain_type', v); wet = v == 'LIQUID'
        for s in _SIDES: self._set(s, wet)
        self.use_flip_particles = wet
        if not wet: self.use_spray_particles = self.use_foam_particles = self.use_bubble_particles = self.use_tracer_particles = False
        self._owner.display_type = 'SOLID' if wet else 'WIRE'
    density_grid = _grid('density'); flame_grid = _grid('flame'); heat_grid = _grid('heat', lambda s: 0.5); color_grid = _grid('color'); velocity_grid = _grid('velocity', lambda s: 0.4 / _cells(s)[1])
    @property
    def temperature_grid(self): f = self.flame_grid; return (f > 0) * (self.flame_ignition + f * (self.flame_max_temp - self.flame_ignition))
    cell_size = property(lambda self: (lambda n: _vec3([1 / x if x else 0.0 for x in n]))(self.domain_resolution)); start_point = property(lambda self: _vec3([min(c[i] for c in self._owner.bound_box) for i in range(3)]) if any(self.domain_resolution) else _vec3((0, 0, 0)))
    @property
    def domain_resolution(self):
        c = _cells(self); o = self._owner; g = X.fluid_grid(o._doc, o._h, 'velocity')
        return (0, 0, 0) if g is None and self.domain_type == 'GAS' or c is None else tuple(g[0]) if g and self.use_adaptive_domain else tuple(c[0])
for _k in _WET: setattr(FluidDomainSettings, _k, _wet(_k))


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
_STATE = ('UNBORN', 'ALIVE', 'DEAD')
class _Sys:
    """A look at all particles of a system at the current frame, kept until the scene is updated."""
    def __init__(self, ps):
        o = ps._owner; self.version = S.version; self.render = False; d = o._doc; i = ps._where[1]; hair = ps.settings.type == 'HAIR'; self.p = self.hair = None
        if hair: self.hair = X.hairs(d, o._h, i, False)
        else: self.p = X.particles(d, o._h, i, False)
    def arr(self, k, n=1):
        import numpy as np
        a = np.frombuffer(self.p[k], np.float32); return a.reshape(-1, n) if n > 1 else a
def _sys(ps):
    c = ps._owner.__dict__.get('_sys_' + str(ps._where[1])); S.fresh()
    if c is None or c.version != S.version: c = ps._owner.__dict__['_sys_' + str(ps._where[1])] = _Sys(ps)
    return c
_FIELDS = {'location': 3, 'velocity': 3, 'rotation': 4, 'angular_velocity': 3, 'birth_time': 1, 'die_time': 1, 'size': 1}
class Particles(bpy_prop_collection):
    """The particles themselves; `foreach_get` is the fast way to many of them."""
    _what = 'Particles'
    def __init__(self, ps): self._ps = ps; self._s = _sys(ps)
    def __len__(self): s = self._s; return s.p['count'] if s.p else len(s.hair[1]) // (12 * s.hair[0]) if s.hair and s.hair[0] else 0
    def _items(self): return [Particle(self._s, i, self._ps) for i in range(len(self))]
    def __getitem__(self, k):
        if isinstance(k, int):
            n = len(self)
            if not -n <= k < n: raise IndexError(f'bpy_prop_collection[index]: index {k} out of range, size {n}')
            return Particle(self._s, k % n, self._ps)
        return super().__getitem__(k)
    def __iter__(self): return iter(self._items())
    def foreach_get(self, attr, seq):
        import numpy as np
        from ._rna import fill
        if attr == 'alive_state': v = np.frombuffer(self._s.p['state'], np.uint8).astype(np.int32)
        elif attr == 'lifetime': v = self._s.arr('die_time') - self._s.arr('birth_time')
        elif attr in _FIELDS: v = self._s.arr(attr) if attr in self._s.p else np.zeros(len(self) * _FIELDS[attr], np.float32)
        else: raise TypeError(f"foreach_get(attr, sequence): '{attr}' is not a number of a particle")
        fill(seq, v, attr)
class Particle:
    """One particle as it is at the current frame."""
    def __init__(self, s, i, ps): self._s, self._i, self._ps = s, i, ps
    def _v(self, k, d=(0.0, 0.0, 0.0)): from mathutils import Vector; return Vector([float(x) for x in self._s.arr(k, _FIELDS[k])[self._i]]) if self._s.p and k in self._s.p else Vector(d)
    def _f(self, k, d=0.0): return float(self._s.arr(k)[self._i]) if self._s.p else d
    @property
    def rotation(self): from mathutils import Quaternion; return Quaternion([float(x) for x in self._s.arr('rotation', 4)[self._i]]) if self._s.p else Quaternion()
    @property
    def location(self): return self._v('location') if self._s.p else self._ps._owner.matrix_world @ self.hair_keys[-1].co
    velocity = property(lambda self: self._v('velocity')); angular_velocity = property(lambda self: self._v('angular_velocity')); birth_time = property(lambda self: self._f('birth_time')); die_time = property(lambda self: self._f('die_time', 100.0)); lifetime = property(lambda self: self.die_time - self.birth_time); size = property(lambda self: self._f('size', self._ps.settings.particle_size))
    alive_state = property(lambda self: _STATE[self._s.p['state'][self._i]] if self._s.p else 'ALIVE'); is_exist = is_visible = True; prev_location = location
    @property
    def hair_keys(self):
        h = self._s.hair
        if not h: return []
        import numpy as np
        from mathutils import Vector
        n = h[0]; a = np.frombuffer(h[1], np.float32).reshape(-1, 3)[self._i * n:(self._i + 1) * n]; inv = self._ps._owner.matrix_world.inverted(); q = np.frombuffer(h[4], np.float32).reshape(-1, 6)[self._i]; x, z = Vector([float(v) for v in q[:3]]), Vector([float(v) for v in q[3:]]); y = z.cross(x); p0 = inv @ Vector([float(v) for v in a[0]]); out = []
        for k, p in enumerate(a): c = inv @ Vector([float(v) for v in p]); d = c - p0; out.append(HairKey(c, Vector((x.dot(d), y.dot(d), z.dot(d))), k / max(n - 1, 1)))
        return out
class HairKey:
    def __init__(self, co, local, t): self.co = co; self.co_local = local; self.time = t * 100; self.weight = 1.0
    def co_object(self, object, modifier, particle): return self.co.copy()
class Kids(bpy_prop_collection):
    _what = 'ChildParticles'
    def __init__(self, n): self._n = n
    def __len__(self): return self._n
    def _items(self): return [Kid() for _ in range(self._n)]
class Kid: size = 1.0
def _drawn(self):
    h = _sys(self).hair
    if not h: return 0, None, None
    import numpy as np
    return len(h[2]) - 1, h[2], np.frombuffer(h[3], np.float32).reshape(-1, 3)
def _co_hair(self, object, particle_no=0, step=0):
    """A point of a drawn strand in the world; guides come first, as in Blender."""
    from mathutils import Vector
    n, at, p = _drawn(self); s = self.settings; g = len(self.particles); guided = s.child_type == 'NONE' or s.use_parent_particles
    if not guided: 
        if particle_no < g: k = self.particles[particle_no].hair_keys; t = min(step / 2 ** s.display_step, 1.0) * (len(k) - 1); i = min(int(t), len(k) - 2); return self._owner.matrix_world @ k[i].co.lerp(k[i + 1].co, t - i)
        particle_no -= g
    if particle_no >= n: return Vector((0, 0, 0))
    return Vector([float(x) for x in p[min(at[particle_no] + step, at[particle_no + 1] - 1)]])
def _kids(self): s = self.settings; return Kids(0 if s.child_type == 'NONE' else len(self.particles) * s.child_percent)
ParticleSystem.particles = property(Particles); ParticleSystem.child_particles = property(_kids); ParticleSystem.co_hair = _co_hair; ParticleSystem.cloth = None; ParticleSystem.has_multiple_caches = False; ParticleSystem.is_edited = False

class DotList(bpy_prop_collection):
    """A list kept in the settings under dotted names: `<name>` is how many, `<name>.<i>.<property>` their values."""
    def __init__(self, holder, name, of, typed=None): self._h, self._n, self._of, self._typed = holder, name, of, typed; self._what = name
    def __len__(self): return int(self._h._get(self._n) or 0)
    def _loc(self, i): w = self._h._where; return ('psysdot', w[1], f'{self._n}.{i}') if w[0] == 'psys' else (*w[:-1], f'{w[-1]}.{self._n}.{i}')
    def _item(self, i):
        o = self._h._owner; l = self._loc(i); c = self._of
        if self._typed: c = self._typed.get(sub(cls(c), o, l)._get('type'), c); forget(o, l)
        return _at(c, o, l)
    def _items(self): return [self._item(i) for i in range(len(self))]
    def _names(self): return [x._get('name') or '' for x in self._items()]
    def _values(self, i): from ._rna import all_props; x = self._item(i); return {k: x._get(k) for k in all_props(type(x).__name__) if x._is_set(k)}
    def _put(self, i, v):
        from ._rna import all_props
        x = self._item(i); [x._unset(k) for k in all_props(type(x).__name__)]; [x._set(k, y) for k, y in v.items()]
    def add(self, **v): n = len(self); self._h._set(self._n, n + 1); self._put(n, v); return self._item(n)
    def drop(self, i): l = [self._values(k) for k in range(len(self))]; l.pop(i); self.refill(l)
    def move(self, i, j): l = [self._values(k) for k in range(len(self))]; l.insert(j, l.pop(i)); self.refill(l)
    def refill(self, l):
        self._h._set(self._n, len(l))
        for i, v in enumerate(l): self._put(i, v)
def _index(name, default=0): return property(lambda self: int(self._get(name) or default), lambda self, i: self._set(name, i) and None)
ParticleSystem.targets = property(lambda self: DotList(self, 'targets', 'ParticleTarget')); ParticleSystem.active_particle_target_index = _index('active_particle_target_index')
ParticleSystem.active_particle_target = property(lambda self: self.targets[self.active_particle_target_index] if len(self.targets) else None)
_RULES = {'GOAL': 'BoidRuleGoal', 'AVOID': 'BoidRuleAvoid', 'AVOID_COLLISION': 'BoidRuleAvoidCollision', 'FOLLOW_LEADER': 'BoidRuleFollowLeader', 'AVERAGE_SPEED': 'BoidRuleAverageSpeed', 'FIGHT': 'BoidRuleFight'}
@impl('BoidSettings')
class BoidSettings:
    """One state holds the rules: Blender's further states have no way to be entered either."""
    def _rules(self):
        l = DotList(self, 'rules', 'BoidRule', _RULES)
        if not self._is_set('rules'): l.refill([{'type': 'SEPARATE', 'name': 'Separate'}, {'type': 'FLOCK', 'name': 'Flock'}])
        return l
    active_boid_state = property(lambda self: BoidStateView(self)); states = property(lambda self: States(self))
class States(bpy_prop_collection):
    _what = 'BoidSettings.states'
    def __init__(self, b): self._b = b
    def _items(self): return [BoidStateView(self._b)]
class BoidStateView:
    name = 'State'
    def __init__(self, b): self._b = b
    rules = property(lambda self: self._b._rules()); active_boid_rule_index = property(lambda self: int(self._b._get('rule_index') or 0), lambda self, i: self._b._set('rule_index', i) and None)
    active_boid_rule = property(lambda self: self.rules[self.active_boid_rule_index] if len(self.rules) else None)
    ruleset_type = property(lambda self: self._b._get('ruleset_type') or 'FUZZY', lambda self, v: self._b._set('ruleset_type', v) and None); rule_fuzzy = property(lambda self: 0.5 if (v := self._b._get('rule_fuzzy')) is None else v, lambda self, v: self._b._set('rule_fuzzy', v) and None)
class Weights(bpy_prop_collection):
    """How often each object of the instance collection is used."""
    _what = 'ParticleSettings.instance_weights'
    def __init__(self, s): self._s = s
    def _all(self): c = self._s.instance_collection; return list(c.all_objects) if c else []
    def _items(self): return [Weight(self._s, i, o) for i, o in enumerate(self._all())]
class Weight:
    def __init__(self, s, i, o): self._s, self._i, self._o = s, i, o
    name = property(lambda self: f'{self._o.name}: {self.count}')
    def _at(self): return sub(cls('ParticleDupliWeight'), self._s, ('dot', f'instance_weights.{self._i}'))
    count = property(lambda self: 1 if (v := self._at()._get('count')) is None else v)
    @count.setter
    def count(self, v): self._s._set('instance_weights', len(Weights(self._s))); self._at()._set('count', int(v))
def _dot(name, path): return property(lambda self: _at(name, self, ('dot', path)))
@impl('ParticleSettings')
class ParticleSettings:
    hair_length = _twins('hair_length', ['normal_factor'], .25); normal_factor = _twins('normal_factor', ['hair_length'], 4.0)
    effector_weights = _dot('EffectorWeights', 'effector_weights'); force_field_1 = _dot('FieldSettings', 'force_field_1'); force_field_2 = _dot('FieldSettings', 'force_field_2'); boids = _dot('BoidSettings', 'boids'); fluid = _dot('SPHFluidSettings', 'fluid')
    instance_weights = property(Weights); active_instanceweight_index = _index('active_instanceweight_index'); active_instanceweight = property(lambda self: self.instance_weights[self.active_instanceweight_index] if len(self.instance_weights) else None)


# ---- what particle systems put into the scene ----
class SownInstance:
    """An instance a particle system made, as `depsgraph.object_instances` lists it."""
    is_instance = True; show_self = True; show_particles = False
    def __init__(self, d, r):
        from mathutils import Matrix
        self.object = self.instance_object = wrap(d, r[0]); self.parent = wrap(d, r[1]); m = r[4]; self.matrix_world = Matrix([[m[c * 4 + k] for c in range(4)] for k in range(4)]); self.persistent_id = (r[2], 0) + (2147483647,) * 6; self.random_id = r[3]; self.particle_system = next(iter(self.parent.particle_systems), None); self.orco = (0.0, 0.0, 0.0); self.uv = (0.0, 0.0)
_dg = _scene.Depsgraph; _plain = _dg.object_instances
def _instances(self): d = self._eval_doc(); l = _plain.fget(self); s = [] if X.LITE else [SownInstance(d, r) for r in X.sown(d, self._r)]; return list(l) + s if s else l
_dg.object_instances = property(_instances)


# ---- dynamic paint ----
def _has(path): return lambda self: _at({'canvas_settings': 'DynamicPaintCanvasSettings', 'brush_settings': 'DynamicPaintBrushSettings'}[path], self._object, ('modnested', self.name, path)) if X.settings_has(self, path) else None
@impl('DynamicPaintModifier')
class DynamicPaintModifier: canvas_settings = property(_has('canvas_settings')); brush_settings = property(_has('brush_settings'))
class Surfaces(DotList):
    active_index = property(lambda self: int(self._h._get('active_surface') or 0), lambda self, i: self._h._set('active_surface', int(i)))
    active = property(lambda self: self[min(self.active_index, len(self) - 1)] if len(self) else None)
@impl('DynamicPaintCanvasSettings')
class DynamicPaintCanvasSettings: canvas_surfaces = property(lambda self: Surfaces(self, 'canvas_surfaces', 'DynamicPaintSurface'))
_OUT = {'PAINT': ('dp_paintmap', 'dp_wetmap'), 'WEIGHT': ('dp_weight', ''), 'DISPLACE': ('dp_depth', ''), 'WAVE': ('', '')}
@impl('DynamicPaintSurface')
class DynamicPaintSurface:
    effector_weights = _below('EffectorWeights', 'effector_weights')
    point_cache = property(lambda self: _at('PointCache', self._owner, ('modnested', self._where[1], 'point_cache')))
    surface_type = property(lambda self: self._get('surface_type'))
    @surface_type.setter
    def surface_type(self, v):
        if v not in _OUT: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {tuple(_OUT)}')
        self._set('surface_type', v); a, b = _OUT[v]; self._set('output_name_a', a); self._set('output_name_b', b)
    def output_exists(self, object, index): n = self.output_name_b if index else self.output_name_a; return n in (object.vertex_groups if self.surface_type == 'WEIGHT' else object.data.attributes)
