"""Behaviour of Blender's data types over the native document: datablocks, meshes, materials, armatures, curves, images."""
import math, os
from _xen3d_lazy import json
import _xen3d as X
from mathutils import Vector, Matrix, Euler, Quaternion, Color
from . import _state as S
from . import _rigs, _nla
from ._rigs import BoneCollections
from ._rna import (impl, cls, wrap, sub, mine, free, bpy_struct, bpy_prop_collection, EmptyCollection, relocate, forget, reindex, fill, notice, nearest, kind_of, info, all_props, MISSING)

IDENT = Matrix()


def handle(x): return None if x is None else x._h


def _need(v, name, what):
    if not isinstance(v, X.Struct) or not isinstance(v, cls(name)): raise TypeError(f'{what} expected a {name} type, not {type(v).__name__}')
    return v


class Bag:
    """A pointer to the settings of the same datablock under another RNA type."""


# ---- every datablock ----
@impl('ID')
class ID:
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v):
        if not isinstance(v, str): raise TypeError(f'bpy_struct: item.attr = val: {type(self).__name__}.name expected a string type, not {type(v).__name__}')
        self._doc.rename(self._h, v)
    name_full = property(lambda self: self.name)
    id_type = property(lambda self: {'Curve': {'TextCurve': 'FONT', 'Curves': 'CURVES'}.get(type(self).__name__, 'CURVE'), 'NodeGroup': 'NODETREE'}.get(kind_of(self._h), kind_of(self._h).upper()))
    session_uid = property(lambda self: self._h & 0xffffffff)
    @property
    def users(self): return self._doc.users(self._h) + (self._h in S.fake_users)
    @property
    def use_fake_user(self): return self._h in S.fake_users
    @use_fake_user.setter
    def use_fake_user(self, v): (S.fake_users.add if v else S.fake_users.discard)(self._h)
    is_evaluated = property(lambda self: self._doc is not S.doc)
    @property
    def original(self): return wrap(S.doc, self._h) if self.is_evaluated else self
    library = override_library = asset_data = preview = library_weak_reference = None
    is_editable = True; is_embedded_data = is_missing = is_library_indirect = is_runtime_data = False
    @property
    def tag(self): return self.__dict__.get('_tag', False)
    @tag.setter
    def tag(self, v): self.__dict__['_tag'] = bool(v)
    def rename(self, name, mode='NEVER'): self.name = name; return 'RENAMED_NO_COLLISION'
    def copy(self): return wrap(self._doc, self._doc.copy(self._h))
    def update_tag(self, refresh=None): pass
    def make_local(self, **k): return self
    def user_clear(self): S.fake_users.discard(self._h)
    def user_remap(self, new_id): X.remap(self._doc, self._h, new_id._h)
    def user_of_id(self, id): return int(self._h in self._doc.uses(id._h))
    def evaluated_get(self, depsgraph):
        if self._doc is not S.doc and all(self._doc is not e['doc'] for e in S._eval.values()):
            n = self._get('name'); raise X.Error(f"'{n}' is in an xen3d.Scene() of its own, not in bpy's document, which this depsgraph covers: read the finished mesh with s.mesh('{n}'), or work in s = xen3d.Scene.current()")
        return wrap(depsgraph._eval_doc(), self._h)
    def asset_mark(self): pass
    def asset_clear(self): pass
    def preview_ensure(self): return None
    @property
    def animation_data(self):
        a, _ = X.anim_action(self)
        return sub(cls('AnimData'), self, ()) if a is not None or X.driver_list(self) or self.__dict__.get('_anim') or X.nla_names(self, []) else None
    def animation_data_create(self): self.__dict__['_anim'] = True; return self.animation_data
    def animation_data_clear(self):
        self.__dict__['_anim'] = False; X.anim_action(self, -1, ''); X.nla_json(self, '[]')
        for i in range(len(X.driver_list(self)) - 1, -1, -1): X.driver_remove(self, i)


# ---- objects ----
@impl('Object')
class Object:
    @property
    def data(self): 
        if self._doc is not S.doc: S.eval_object(self)
        v = self._get('data')
        if v: return wrap(self._doc, v.h)
        i = self._custom_get('_xen:image'); return wrap(self._doc, i.h) if isinstance(i, X.Handle) else None
    @data.setter
    def data(self, v):
        old = self._get('data')
        if old is None and self._get('type') == 'EMPTY' and (v is None or isinstance(v, cls('Image'))): self._custom_del('_xen:image') if v is None else self._custom_set('_xen:image', v); return
        if old is None and v is not None: raise TypeError("bpy_struct: item.attr = val: an empty cannot take object data; make a new object with it")
        if old is not None and (not isinstance(v, X.Struct) or v._h is None or v._h >> 56 != old.h >> 56): raise TypeError(f'bpy_struct: item.attr = val: Object.data expected a {kind_of(old.h)} type, not {type(v).__name__}')
        self._set('data', v)
    @property
    def parent(self): v = self._get('parent'); return wrap(self._doc, v.h) if v else None
    @parent.setter
    def parent(self, v):
        if v is not None: mine(self._doc, _need(v, 'Object', 'bpy_struct: item.attr = val: Object.parent'))
        if v == self: raise TypeError('bpy_struct: item.attr = val: Object.parent ID type does not support assignment to itself')
        self._set('parent', v)
        if v is not None and self.__dict__.get('_ptype') == 'BONE': self._set('parent_bone', self.__dict__.get('_pbone', ''))
    @property
    def parent_type(self): t = self.__dict__.get('_ptype'); return t if t and not self._get('parent_bone') else self._get('parent_type')
    @parent_type.setter
    def parent_type(self, v):
        if v not in ('OBJECT', 'ARMATURE', 'LATTICE', 'VERTEX', 'VERTEX_3', 'BONE'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in Object.parent_type')
        self.__dict__['_ptype'] = v; self._set('parent_type', v)
        if v != 'BONE': self._set('parent_bone', '')
    @property
    def parent_bone(self): return self._get('parent_bone')
    @parent_bone.setter
    def parent_bone(self, v): self.__dict__['_pbone'] = v; self._set('parent_bone', v if self.parent_type == 'BONE' else '')
    children = property(lambda self: tuple(wrap(self._doc, h) for h in self._doc.children_of(self._h)))
    @property
    def children_recursive(self):
        out = []
        for c in self.children: out += [c, *c.children_recursive]
        return out
    users_collection = property(lambda self: tuple(S.scene().collection if h == S.scene().collection._h else wrap(self._doc, h) for h in self._doc.users_collection(self._h)))
    users_scene = property(lambda self: tuple(S.scene(u) for u, _n in self._doc.scenes()[0] if self._h in self._doc.scene_objects(u)))
    modifiers = property(lambda self: Modifiers(self))
    constraints = property(lambda self: Constraints(self))
    vertex_groups = property(lambda self: VertexGroups(self))
    material_slots = property(lambda self: MaterialSlots(self))
    @property
    def pose(self): return sub(cls('Pose'), self, ('settings', '_pose')) if self._get('type') == 'ARMATURE' else None
    @property
    def mode(self): return S.mode if self._h == S.active and S.mode != 'OBJECT' else 'OBJECT'
    @property
    def active_material(self): s = self.material_slots; i = self.active_material_index; return s[i].material if i < len(s) else None
    @active_material.setter
    def active_material(self, m):
        s = self.material_slots; i = self.active_material_index
        if len(s) == 0: self._get('data') and self.data.materials.append(m)
        else: s[min(i, len(s) - 1)].material = m
    @property
    def active_shape_key_index(self): return self._get('active_shape_key_index') or 0
    @active_shape_key_index.setter
    def active_shape_key_index(self, i): self._set('active_shape_key_index', int(i))
    @property
    def active_shape_key(self): d = self.data; k = getattr(d, 'shape_keys', None); return k.key_blocks[self.active_shape_key_index] if k and self.active_shape_key_index < len(k.key_blocks) else None

    # Selection and visibility.
    def select_set(self, state, view_layer=None):
        if not _scene.in_layer(self._doc, self._h): raise RuntimeError(f"Error: Object '{self.name}' can't be selected because it is not in View Layer 'ViewLayer'!")
        if state: S.selected[self._h] = True
        else: S.selected.pop(self._h, None)
    def select_get(self, view_layer=None): return self._h in S.selected
    def hide_set(self, state, view_layer=None):
        if state: S.hidden.add(self._h); S.selected.pop(self._h, None)
        else: S.hidden.discard(self._h)
    def hide_get(self, view_layer=None): return self._h in S.hidden
    def visible_get(self, view_layer=None, viewport=None): return self._h not in S.hidden and not self.hide_viewport and _scene.in_layer(self._doc, self._h)
    def holdout_get(self, view_layer=None): return self.is_holdout or self._h in _scene.layer_flagged('holdout', view_layer)
    def indirect_only_get(self, view_layer=None): return self._h in _scene.layer_flagged('indirect', view_layer)
    def visible_in_viewport_get(self, viewport=None): return self.visible_get()

    # Geometry.
    def _bounds(self):
        d = self.data
        if d is None: return (0, 0, 0), (0, 0, 0)
        m = d if isinstance(d, cls('Mesh')) else None
        if m is None and self._get('type') in ('CURVE', 'FONT', 'SURFACE', 'META'): m = self.evaluated_get(depsgraph()).to_mesh()
        if m is None and self._get('type') in ('LATTICE', 'POINTCLOUD', 'VOLUME'): from ._blocks import bounds; return bounds(self)
        b = X.mesh_measure(m)[2] if m is not None else None
        return b or ((-1, -1, -1), (1, 1, 1))
    @property
    def bound_box(self): (a, b, c), (d, e, f) = self._bounds(); return BoundBox([(a, b, c), (a, b, f), (a, e, f), (a, e, c), (d, b, c), (d, b, f), (d, e, f), (d, e, c)])
    def _mu_get(self, key):
        if key == 'dimensions': a, b = self._bounds(); return [abs((y - x) * s) for x, y, s in zip(a, b, self.scale)]
        return super()._mu_get(key)
    @property
    def dimensions(self): return X.owned('Vector', self, 'dimensions', self._mu_get('dimensions'))
    @dimensions.setter
    def dimensions(self, v): a, b = self._bounds(); self.scale = [w / (y - x) if y != x else s for x, y, s, w in zip(a, b, self.scale, v)]
    def to_mesh(self, preserve_all_data_layers=False, depsgraph=None):
        d = self.data
        if isinstance(d, cls('Mesh')) and self._doc is S.doc: d = wrap(S.doc, S.doc.copy(d._h)); self.__dict__['_tmp'] = d
        if isinstance(d, cls('Curve')) or isinstance(d, cls('MetaBall')):
            src = X.eval_mesh(self._doc, self._h); doc = self._doc; d = wrap(doc, doc.create('Mesh', d.name, '')); X.mesh_replace(d, src); self.__dict__['_tmp'] = d
        if d is None or not isinstance(d, cls('Mesh')): raise RuntimeError('Error: Object does not have geometry data')
        return d
    def to_mesh_clear(self):
        t = self.__dict__.pop('_tmp', None)
        if t is not None and t._alive(): t._doc.remove(t._h)
    def ray_cast(self, origin, direction, distance=1.70141e+38, depsgraph=None):
        from mathutils.bvhtree import BVHTree
        t = BVHTree._of(self._eval_mesh(depsgraph)); p, n, i, _ = t.ray_cast(origin, direction, distance)
        return (True, p, n, i) if p is not None else (False, Vector(), Vector(), -1)
    def closest_point_on_mesh(self, origin, distance=1.84467e+19, depsgraph=None):
        from mathutils.bvhtree import BVHTree
        t = BVHTree._of(self._eval_mesh(depsgraph)); p, n, i, _ = t.find_nearest(origin, distance)
        return (True, p, n, i) if p is not None else (False, Vector(), Vector(), -1)
    def _eval_mesh(self, dg=None): return self.data if self._doc is not S.doc else self.evaluated_get(dg or depsgraph()).data
    def find_armature(self):
        for m in self.modifiers:
            if m.type == 'ARMATURE' and m.object: return m.object
        return self.parent if self.parent and self.parent.type == 'ARMATURE' else None
    motion_path = property(lambda self: _nla.memo(self).get('path')); animation_visualization = property(lambda self: _visual(self))
    def convert_space(self, pose_bone=None, matrix=IDENT, from_space='WORLD', to_space='WORLD'):
        # What the bone's own transform is relative to, whatever constraints make of the bone.
        def base(): from ._bake import matrices; return pose_bone.matrix @ Matrix(matrices([(self, pose_bone.name, 'local')], [self._doc.frame])[0, 0].tolist()).inverted()
        to_world = lambda s: IDENT if s == 'WORLD' else self.matrix_world if s in ('POSE',) or pose_bone is None else self.matrix_world @ base() if s == 'LOCAL' else self.matrix_world @ pose_bone.bone.matrix_local
        if pose_bone is None: to_world = lambda s: IDENT if s == 'WORLD' else self.matrix_world @ self.matrix_basis.inverted()
        return to_world(to_space).inverted() @ to_world(from_space) @ matrix
    def update_from_editmode(self): return S.mode == 'EDIT' and self._h == S.active  # edits are made on the mesh itself
    def local_view_get(self, viewport): return False
    def cache_release(self): pass
    def camera_fit_coords(self, depsgraph, coordinates):
        """Where to put this camera, without turning it, so that all the points (flat list of world x y z) are in frame:
        (location, orthographic scale)."""
        if self.type != 'CAMERA': raise RuntimeError(f"Error: Object '{self.name}' is not a camera")
        import numpy as np
        cam = self.data; pts = np.array(coordinates, 'f8').reshape(-1, 3); rot = np.array(self.matrix_world.to_quaternion().to_matrix(), 'f8'); local = pts @ rot
        frame = [np.array(v, 'f8') for v in cam.view_frame(scene=S.scene())]; fx, fy, fz = np.array(frame).T
        x0, x1, y0, y1 = fx.min(), fx.max(), fy.min(), fy.max()
        if cam.type == 'ORTHO':
            lo, hi = local.min(0), local.max(0); mid = (lo + hi) / 2
            sx, sy = cam.shift_x, cam.shift_y; w, h = x1 - x0, y1 - y0; size = max((hi[0] - lo[0]) / w, (hi[1] - lo[1]) / h) * cam.ortho_scale
            pos = np.array([mid[0] - (x0 + x1) / 2 / cam.ortho_scale * size, mid[1] - (y0 + y1) / 2 / cam.ortho_scale * size, hi[2] + 1.0 + cam.clip_start])
            return Vector(rot @ pos), float(size)
        depth = -fz[0]; out = np.zeros(3); need = []
        for axis, a, b in ((0, x0 / depth, x1 / depth), (1, y0 / depth, y1 / depth)):
            # The two planes through the eye and a side of the frame: a*(-z) <= x <= b*(-z).
            low = (local[:, axis] + a * local[:, 2]).min(); high = (local[:, axis] + b * local[:, 2]).max()
            z = (high - low) / (b - a); need.append((z, low, high, a, b))
        out[2] = max(need[0][0], need[1][0])
        for axis, (z, low, high, a, b) in enumerate(need): out[axis] = low - a * z + (a + b) / 2 * (out[2] - z)  # tight at this side's own distance, then back along the frame's centre line, as Blender places it
        return Vector(rot @ out), 1.0
    def calc_matrix_camera(self, depsgraph, x=1, y=1, scale_x=1.0, scale_y=1.0): from bpy_extras.object_utils import _projection; return _projection(self.data, x, y, scale_x, scale_y)

    # Shape keys.
    def shape_key_add(self, name='', from_mix=True):
        n = X.key_add(self.data, name or '', from_mix); return self.data.shape_keys.key_blocks[n]
    def shape_key_remove(self, key): X.key_remove(self.data, key.name); forget(self.data, ('key', key.name))
    def shape_key_clear(self): X.key_clear(self.data); forget(self.data, ('key',))
    def is_modified(self, scene, settings): return len(self.modifiers) > 0
    def is_deform_modified(self, scene, settings): return any(m.type in ('ARMATURE', 'HOOK', 'LATTICE') for m in self.modifiers)
    def crazyspace_eval(self, *a): raise X.Error('not supported by Xen3D: Object.crazyspace_eval()')


class BoundBox(list):
    """Eight corners, each a tuple."""


def depsgraph(): return DEPSGRAPH()


# ---- modifiers and constraints ----
_MODS = {'LAPLACIANDEFORM': 'LaplacianDeformModifier', 'LAPLACIANSMOOTH': 'LaplacianSmoothModifier', 'UV_PROJECT': 'UVProjectModifier', 'UV_WARP': 'UVWarpModifier'}
_CONS = {'IK': 'KinematicConstraint', 'SPLINE_IK': 'SplineIKConstraint', 'LIMIT_DISTANCE': 'LimitDistanceConstraint'}
def _typed(kind, suffix, special=None):
    n = (special or _MODS).get(kind) or ''.join(w.capitalize() for w in kind.split('_')) + suffix
    return cls(n) if info(n) else cls({'Modifier': 'Modifier', 'Constraint': 'Constraint'}[suffix])


class Modifiers(bpy_prop_collection):
    _what = 'ObjectModifiers'
    def __init__(self, o): self._o = o
    def _names(self): return [n for n, _ in X.modifier_names(self._o)]
    def _items(self): return [sub(_typed(k, 'Modifier'), self._o, ('mod', n), _object=self._o) for n, k in X.modifier_names(self._o)]
    def new(self, name, type):
        from ._blocks import fits
        if not fits(self._o._get('type'), type): notice(f"Object '{self._o.name}'", 'modifiers', f'takes no {type} modifier in Blender: none was added'); return None
        n = X.modifier_new(self._o, name, type); self._o._custom_del('_xen:active_mod'); l = self._items(); at = next((i for i, m in enumerate(l[:-1]) if m.use_pin_to_last), None)
        if at is not None: self.move(len(l) - 1, at)  # pinned ones stay last
        return self[n]
    def remove(self, m): X.modifier_remove(self._o, m.name); forget(self._o, ('mod', m.name))
    def clear(self):
        for n in self._names(): X.modifier_remove(self._o, n)
        forget(self._o, ('mod',))
    def move(self, from_index, to_index): X.modifier_move(self._o, from_index, to_index)
    @property
    def active(self): i = self._items(); n = self._o._custom_get('_xen:active_mod'); return next((m for m in i if m.name == n), i[-1] if i else None)
    @active.setter
    def active(self, m): self._o._custom_set('_xen:active_mod', m.name) if m is not None else self._o._custom_del('_xen:active_mod')


@impl('BevelModifier')
class BevelModifier:
    """`width` and `width_pct` are one number under two names."""
    def _put(self, v): self._set('width', v); self._set('width_pct', v)
    width = property(lambda self: self._get('width_pct' if self.offset_type == 'PERCENT' else 'width'), _put); width_pct = property(lambda self: self._get('width_pct' if self.offset_type == 'PERCENT' else 'width'), _put)
@impl('Modifier')
class Modifier:
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): old = self.name; n = X.modifier_rename(self._object, old, v); relocate(self._object, ('mod', old), ('mod', n))
    type = property(lambda self: self._get('type'))
    def _repr_path(self): return f'modifiers["{self.name}"]'
    @property
    def id_data(self): return self._object
    is_active = property(lambda self: Modifiers(self._object).active == self)
    # Custom values of a geometry nodes modifier: m["Socket_2"] = 1.0
    def __setitem__(self, k, v): self._set(k, v if not hasattr(v, 'to_list') else v.to_list())
    def __getitem__(self, k):
        v = self._get(k)
        if v is None: raise KeyError(f'bpy_struct[key]: key "{k}" not found')
        return wrap(self._doc, v.h) if isinstance(v, X.Handle) else v
    def get(self, k, default=None): v = self._get(k); return default if v is None else wrap(self._doc, v.h) if isinstance(v, X.Handle) else v


@impl('NodesModifier')
class NodesModifier:
    @property
    def node_group(self): v = self._get('node_group'); return wrap(self._doc, v.h) if v else None
    @node_group.setter
    def node_group(self, g): self._set('node_group', g)


@impl('SurfaceDeformModifier')
class SurfaceDeformModifier:
    is_bound = property(lambda self: bool(self._get('is_bound')))


class Constraints(bpy_prop_collection):
    """`owner` is an object or a pose bone; `path` leads to it."""
    _what = 'Constraints'
    def __init__(self, owner, bone=None): self._o = owner; self._b = bone
    def _loc(self, n): return ('pbcon', self._b, n) if self._b is not None else ('con', n)
    def _names(self): return [n for n, _ in X.constraint_names(self._o)]
    def _items(self): return [sub(_typed(k, 'Constraint', _CONS), self._o, self._loc(n), _holder=self._o, _bone=self._b) for n, k in X.constraint_names(self._o)]
    def new(self, type): n = X.constraint_new(self._o, type); self._o._set('_active_constraint', n); return self[n]
    def remove(self, c): X.constraint_remove(self._o, c.name); forget(self._o, self._loc(c.name))
    def clear(self):
        for n in self._names(): X.constraint_remove(self._o, n); forget(self._o, self._loc(n))
    def move(self, from_index, to_index): X.constraint_move(self._o, from_index, to_index)
    def copy(self, c):
        n = self[X.constraint_copy(c._holder, c.name, self._o)]; self.active = n
        return n
    @property
    def active(self): n = self._o._get('_active_constraint'); return self.get(n) if n else None
    @active.setter
    def active(self, c): self._o._set('_active_constraint', c.name if c is not None else '')


@impl('Constraint')
class Constraint:
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v):
        old = self.name; n = X.constraint_rename(self._holder, old, v); head = ('pbcon', self._bone) if self._bone is not None else ('con',)
        relocate(self._holder, head + (old,), head + (n,))
    type = property(lambda self: self._get('type'))
    is_valid = True; error_location = error_rotation = 0.0
    def _repr_path(self): return (f'pose.bones["{self._bone}"].' if self._bone is not None else '') + f'constraints["{self.name}"]'
    @property
    def targets(self):
        if self.type != 'ARMATURE': raise AttributeError(f"'{type(self).__name__}' object has no attribute 'targets'")
        return ConstraintTargets(self)


class ConstraintTargets(bpy_prop_collection):
    def __init__(self, c): self._c = c
    def _items(self):
        c = self._c; head = ('pbtgt', c._bone, c.name) if c._bone is not None else ('tgt', c.name)
        return [sub(cls('ConstraintTargetBone'), c._holder, head + (i,)) for i in range(X.constraint_targets(c))]
    def new(self): X.constraint_targets(self._c, 1); return self[-1]
    def remove(self, t): X.constraint_targets(self._c, 0, self._items().index(t))
    def clear(self):
        while X.constraint_targets(self._c): X.constraint_targets(self._c, 0, 0)


# ---- vertex groups ----
class VertexGroups(bpy_prop_collection):
    _what = 'VertexGroups'
    def __init__(self, o): self._o = o; self._m = o.data if o._get('type') in ('MESH', 'LATTICE') else None
    def _names(self): return X.group_names(self._m) if self._m is not None else []
    def _items(self): return [self._wrap(i, n) for i, n in enumerate(self._names())]
    def _wrap(self, i, n):
        w = self._m.__dict__.setdefault('_vg', {}).get(n)
        if w is None: w = self._m.__dict__['_vg'][n] = free('VertexGroup', self._o._doc, _m=self._m, _n=n, _object=self._o)
        return w
    def new(self, name='Group'):
        if self._m is None: raise TypeError(f"Error: Object '{self._o.name}' cannot have vertex groups")
        i, n = X.group_new(self._m, name); self.active_index = i; return self._wrap(i, n)
    def remove(self, g): X.group_remove(self._m, g.index); self._m.__dict__.get('_vg', {}).pop(g._n, None)
    def clear(self):
        while self._names(): X.group_remove(self._m, 0)
        self._m.__dict__.pop('_vg', None)
    @property
    def active_index(self): return min(int(self._m._custom_get('_xen:vga') or 0), max(len(self) - 1, 0)) if self._m is not None else 0
    @active_index.setter
    def active_index(self, i): self._m._custom_set('_xen:vga', int(i))
    @property
    def active(self): return self[self.active_index] if len(self) else None
    @active.setter
    def active(self, g): self.active_index = g.index


@impl('VertexGroup')
class VertexGroup:
    @property
    def index(self): return X.group_names(self._m).index(self._n)
    @property
    def name(self): return self._n
    @name.setter
    def name(self, v): c = self._m.__dict__.get('_vg', {}); c.pop(self._n, None); n = X.group_rename(self._m, self.index, v); self._n = n; c[n] = self
    lock_weight = property(lambda self: self._n in (self._m._custom_get('_xen:locks') or '').split('\n'), lambda self, v: self._m._custom_set('_xen:locks', '\n'.join(sorted(set((self._m._custom_get('_xen:locks') or '').split('\n')) - {'', self._n} | ({self._n} if v else set())))))
    def add(self, index, weight, type):
        if type not in ('REPLACE', 'ADD', 'SUBTRACT'): raise TypeError(f'VertexGroup.add(): enum "{type}" not found in (\'REPLACE\', \'ADD\', \'SUBTRACT\')')
        X.group_assign(self._m, self.index, [index] if isinstance(index, int) else index if hasattr(index, 'dtype') else list(index), weight, type)
    def remove(self, index): X.group_assign(self._m, self.index, list(index), 0.0, 'REMOVE')
    def weight(self, index):
        i = self.index
        for g, w in X.vert_groups(self._m, index):
            if g == i: return w
        raise RuntimeError(f"Error: Vertex not in group")
    def __repr__(self): return f"bpy.data.objects['{self._object.name}'].vertex_groups[\"{self._n}\"]"


# ---- material slots ----
class MaterialSlots(bpy_prop_collection):
    _what = 'Object.material_slots'
    def __init__(self, o): self._o = o
    def __len__(self): d = self._o._get('data'); return len(X.material_slots(self._o.data)) if d and (d.kind in ('Mesh', 'Curve') or self._o._get('type') in ('META', 'VOLUME', 'POINTCLOUD')) else 0
    def _names(self): return [s.name for s in self._items()]
    def _items(self): return [free('MaterialSlot', self._o._doc, _o=self._o, _i=i) for i in range(len(self))]


@impl('MaterialSlot')
class MaterialSlot:
    slot_index = property(lambda self: self._i)
    @property
    def name(self): m = self.material; return m.name if m else ''
    @property
    def link(self): return 'DATA' if X.slot_override(self._o, self._i) is None else 'OBJECT'
    @link.setter
    def link(self, v):
        if v == 'DATA': X.slot_override(self._o, self._i, None, True)
        elif v == 'OBJECT': 
            if X.slot_override(self._o, self._i) is None: X.slot_override(self._o, self._i, -1)
        else: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'OBJECT\', \'DATA\')')
    @property
    def material(self):
        o = X.slot_override(self._o, self._i)
        if o is not None: return wrap(self._o._doc, o) if o >= 0 else None
        return wrap(self._o._doc, X.material_slots(self._o.data)[self._i])
    @material.setter
    def material(self, m):
        if m is not None: mine(self._o._doc, _need(m, 'Material', 'bpy_struct: item.attr = val: MaterialSlot.material'))
        if self.link == 'OBJECT': X.slot_override(self._o, self._i, -1 if m is None else m._h)
        else: self._o.data.materials[self._i] = m
    def __repr__(self): return f"bpy.data.objects['{self._o.name}'].material_slots[{self._i}]"


class Materials(bpy_prop_collection):
    """`mesh.materials`: a list of materials, some of which may be None."""
    _what = 'IDMaterials'
    def __init__(self, d): self._d = d
    def _hs(self): return X.material_slots(self._d)
    def __len__(self): return len(self._hs())
    def _names(self): return [m.name if m else '' for m in self._items()]
    def _items(self): return [wrap(self._d._doc, h) for h in self._hs()]
    def __contains__(self, k): return (k in self._names()) if isinstance(k, str) else handle(k) in self._hs()
    def __setitem__(self, i, m):
        h = self._hs(); h[i] = handle(mine(self._d._doc, m)); X.material_slots(self._d, h)
    def append(self, m):
        if m is not None: mine(self._d._doc, _need(m, 'Material', 'IDMaterials.append():'))
        X.material_slots(self._d, self._hs() + [handle(m)])
    def pop(self, index=-1): h = self._hs(); m = h.pop(index); X.material_slots(self._d, h); return wrap(self._d._doc, m)
    def clear(self): X.material_slots(self._d, [])


# ---- meshes ----
class ElemCollection(bpy_prop_collection):
    """Vertices, edges, loops, polygons: arrays behind an object interface."""
    def __init__(self, m, letter, i, name, elem, domain): self._m, self._l, self._i, self._what, self._c, self._d = m, letter, i, name, elem, domain
    def __len__(self): return X.mesh_counts(self._m)[self._i]
    def _names(self): return [''] * len(self)
    def _items(self): c = self._c; m = self._m; return [c(m, i) for i in range(len(self))]
    def __iter__(self):
        c, m = self._c, self._m
        for i in range(len(self)): yield c(m, i)
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return self._c(self._m, i % n)
    def __getitem__(self, k):
        if isinstance(k, slice): return [self._c(self._m, i) for i in range(*k.indices(len(self)))]
        return bpy_prop_collection.__getitem__(self, k)
    def foreach_get(self, attr, out):
        k = f'{self._l}.{attr}'
        if not X.mesh_copy_into(self._m, k, out): fill(out, X.mesh_array(self._m, k), attr)
    def foreach_set(self, attr, v): X.mesh_assign(self._m, f'{self._l}.{attr}', v)
    def add(self, count): X.mesh_grow(self._m, self._d, count)
    @property
    def active(self): i = self._m.__dict__.get('_active_' + self._l, -1); return self[i] if 0 <= i < len(self) else None
    @active.setter
    def active(self, i): self._m.__dict__['_active_' + self._l] = i


class Elem:
    """One element of a mesh. Kept light: loops over elements make millions of these."""
    __slots__ = ('_m', '_i', '__weakref__'); _l = ''; _rna = ''; _coll = ''
    def __init__(self, m, i): self._m = m; self._i = i
    @property
    def index(self): return self._i
    @property
    def id_data(self): return self._m
    @property
    def bl_rna(self): from ._rna import RnaInfo; return RnaInfo(self._rna)
    def _mu_get(self, key): return X.mesh_elem(self._m, key, self._i, 3)
    def _mu_set(self, key, v): X.mesh_set_elem(self._m, key, self._i, v)
    def __eq__(self, o): return type(o) is type(self) and o._i == self._i and o._m == self._m
    def __hash__(self): return hash((self._l, self._i))
    def __repr__(self): return f'{self._m!r}.{self._coll}[{self._i}]'


def _efield(key, width=1, kind=None, ro=False, cast=None):
    if kind: get = lambda s: X.owned(kind, s, key, X.mesh_elem(s._m, key, s._i, width))
    else: get = lambda s: X.mesh_elem(s._m, key, s._i, width)
    return property(get, None if ro else lambda s, v: X.mesh_set_elem(s._m, key, s._i, v))


class MeshVertex(Elem):
    __slots__ = (); _l = 'v'; _rna = 'MeshVertex'; _coll = 'vertices'
    co = _efield('v.co', 3, 'Vector'); undeformed_co = _efield('v.co', 3, 'Vector', True); select = _efield('v.select'); hide = _efield('v.hide')
    @property
    def normal(self): return Vector(self._m._cached('v.normal')[self._i])
    @property
    def groups(self): return [GroupElem(self._m, self._i, g, w) for g, w in X.vert_groups(self._m, self._i)]


class GroupElem:
    __slots__ = ('_m', '_v', 'group', '_w')
    def __init__(self, m, v, g, w): self._m, self._v, self.group, self._w = m, v, g, w
    @property
    def weight(self): return self._w
    @weight.setter
    def weight(self, w): X.group_assign(self._m, self.group, [self._v], float(w), 'REPLACE'); self._w = w
    def __repr__(self): return f'<VertexGroupElement group={self.group} weight={self._w:.4f}>'


class MeshEdge(Elem):
    __slots__ = (); _l = 'e'; _rna = 'MeshEdge'; _coll = 'edges'
    vertices = _efield('e.vertices', 2); select = _efield('e.select'); hide = _efield('e.hide'); use_seam = _efield('e.use_seam'); use_edge_sharp = _efield('e.use_edge_sharp'); is_loose = _efield('e.is_loose', ro=True)
    @property
    def key(self): return tuple(sorted(self.vertices))


class MeshLoop(Elem):
    __slots__ = (); _l = 'l'; _rna = 'MeshLoop'; _coll = 'loops'
    vertex_index = _efield('l.vertex_index'); edge_index = _efield('l.edge_index'); bitangent_sign = _efield('l.bitangent_sign', ro=True)
    normal = property(lambda s: Vector(s._m._cached('l.normal')[s._i])); tangent = property(lambda s: Vector(s._m._cached('l.tangent')[s._i])); bitangent = property(lambda s: s.normal.cross(s.tangent) * s.bitangent_sign)


class MeshPolygon(Elem):
    __slots__ = (); _l = 'p'; _rna = 'MeshPolygon'; _coll = 'polygons'
    material_index = _efield('p.material_index'); select = _efield('p.select'); hide = _efield('p.hide'); use_smooth = _efield('p.use_smooth'); loop_start = _efield('p.loop_start'); loop_total = _efield('p.loop_total', ro=True); area = _efield('p.area', ro=True)
    normal = property(lambda s: Vector(X.mesh_elem(s._m, 'p.normal', s._i, 3))); center = property(lambda s: Vector(X.mesh_elem(s._m, 'p.center', s._i, 3)))
    @property
    def vertices(self): return X.mesh_elem(self._m, 'p.vertices', self._i, 0)
    @vertices.setter
    def vertices(self, v):
        for k, x in enumerate(v): X.mesh_set_elem(self._m, 'l.vertex_index', self.loop_start + k, x)
    @property
    def loop_indices(self): s = self.loop_start; return range(s, s + self.loop_total)
    @property
    def edge_keys(self): v = self.vertices; return [tuple(sorted((v[i], v[(i + 1) % len(v)]))) for i in range(len(v))]
    def flip(self):
        import numpy as np
        w = np.zeros(len(self._m.polygons), bool); w[self._i] = True; X.mesh_flip(self._m, w)


class LoopTriangle(Elem):
    __slots__ = (); _l = 't'; _rna = 'MeshLoopTriangle'; _coll = 'loop_triangles'
    vertices = property(lambda s: tuple(s._m._cached('t.vertices')[s._i].tolist())); loops = property(lambda s: tuple(s._m._cached('t.loops')[s._i].tolist())); polygon_index = property(lambda s: int(s._m._cached('t.polygon_index')[s._i])); material_index = property(lambda s: int(s._m._cached('t.material_index')[s._i])); use_smooth = property(lambda s: bool(s._m._cached('t.use_smooth')[s._i]))
    normal = property(lambda s: Vector(s._m._cached('t.normal')[s._i])); area = property(lambda s: float(s._m._cached('t.area')[s._i])); split_normals = property(lambda s: tuple(tuple(x) for x in s._m._cached('t.split_normals')[3 * s._i:3 * s._i + 3].tolist()))


class LoopTriangles(ElemCollection):
    def __len__(self): return len(self._m._cached('t.polygon_index'))


class NormalValues(bpy_prop_collection):
    """`corner_normals`, `vertex_normals`, `polygon_normals`."""
    def __init__(self, m, key, what): self._m, self._k, self._what = m, key, what
    def __len__(self): return len(self._m._cached(self._k))
    def _names(self): return [''] * len(self)
    def _items(self): return [NormalValue(v) for v in self._m._cached(self._k)]
    def _at(self, i): return NormalValue(self._m._cached(self._k)[i])
    def foreach_get(self, attr, out):
        if attr != 'vector': raise AttributeError(f'foreach_get: no such field {attr!r}')
        if not X.mesh_copy_into(self._m, self._k, out): fill(out, X.mesh_array(self._m, self._k), attr)
class NormalValue:
    __slots__ = ('vector',)
    def __init__(self, v): self.vector = Vector(v)


@impl('Mesh')
class Mesh:
    vertices = property(lambda self: ElemCollection(self, 'v', 0, 'MeshVertices', MeshVertex, 'POINT'))
    edges = property(lambda self: ElemCollection(self, 'e', 1, 'MeshEdges', MeshEdge, 'EDGE'))
    polygons = property(lambda self: ElemCollection(self, 'p', 2, 'MeshPolygons', MeshPolygon, 'FACE'))
    loops = property(lambda self: ElemCollection(self, 'l', 3, 'MeshLoops', MeshLoop, 'CORNER'))
    loop_triangles = property(lambda self: LoopTriangles(self, 't', 0, 'MeshLoopTriangles', LoopTriangle, ''))
    loop_triangle_polygons = property(lambda self: [free('ReadOnlyInteger')] and self._cached('t.polygon_index'))
    corner_normals = property(lambda self: NormalValues(self, 'l.normal', 'Mesh.corner_normals')); vertex_normals = property(lambda self: NormalValues(self, 'v.normal', 'Mesh.vertex_normals')); polygon_normals = property(lambda self: NormalValues(self, 'p.normal', 'Mesh.polygon_normals'))
    uv_layers = property(lambda self: UVLayers(self)); attributes = property(lambda self: Attributes(self)); color_attributes = property(lambda self: ColorAttributes(self)); vertex_colors = property(lambda self: ColorAttributes(self, legacy=True)); materials = property(lambda self: Materials(self))
    @property
    def animation_data(self): return None
    def animation_data_create(self): raise X.Error('not supported by Xen3D: animation on mesh datablocks; animate the object or its shape keys')
    def animation_data_clear(self): pass
    def _cached(self, key):
        """Computed arrays, one row an element, kept until the mesh changes."""
        c = self.__dict__.setdefault('_cache', {}); w = self._doc.writes
        if c.get(0) != w:  # something was written somewhere: look whether it was this mesh
            stamp = X.mesh_stamp(self)
            if c.get('') != stamp: c.clear(); c[''] = stamp
            c[0] = w
        if key not in c:
            a = X.mesh_array(self, key); c[key] = a.reshape(-1, 3) if key in ('v.normal', 'l.normal', 'l.tangent', 'p.normal', 't.normal', 't.vertices', 't.loops', 't.split_normals') else a
        return c[key]
    @property
    def shape_keys(self): return sub(cls('Key'), self, ()) if X.key_names(self) is not None else None
    @property
    def has_custom_normals(self): return any(n == 'custom_normal' for n, _, _ in X.mesh_attributes(self))
    @property
    def normals_domain(self):
        if self.has_custom_normals or any(n == 'sharp_edge' for n, _, _ in X.mesh_attributes(self)): return 'CORNER'
        s = X.mesh_array(self, 'p.use_smooth'); return 'POINT' if s.all() else 'FACE' if not s.any() else 'CORNER'
    edge_keys = property(lambda self: [tuple(sorted(e)) for e in X.mesh_array(self, 'e.vertices').reshape(-1, 2).tolist()])
    total_vert_sel = property(lambda self: int(X.mesh_array(self, 'v.select').sum())); total_edge_sel = property(lambda self: int(X.mesh_array(self, 'e.select').sum())); total_face_sel = property(lambda self: int(X.mesh_array(self, 'p.select').sum()))
    is_editmode = property(lambda self: S.mode == 'EDIT' and S.active is not None and X.Struct(S.doc, S.active)._get('data') == X.Handle(self._h))
    def from_pydata(self, vertices, edges, faces, shade_flat=True):
        X.mesh_from_pydata(self, vertices, edges, faces)
        if shade_flat and X.mesh_counts(self)[2]: X.mesh_shade(self, False)
    def update(self, calc_edges=False, calc_edges_loose=False): X.mesh_update(self, calc_edges)
    def calc_loop_triangles(self): pass
    def update_gpu_tag(self): pass
    def validate(self, verbose=False, clean_customdata=True):
        """True if something had to be repaired."""
        p = X.mesh_validate(self); n = X.mesh_counts(self)[2]
        if p is None and n > 1:  # the same corners twice
            import numpy as np
            v, s, c = (X.mesh_array(self, k) for k in ('l.vertex_index', 'p.loop_start', 'p.loop_total'))
            for k in np.unique(c):
                w = np.sort(v[s[c == k][:, None] + np.arange(k)], 1)
                if len(np.unique(w, axis=0)) < len(w): p = 'faces with the same vertices'; break
        if p is None: return False
        if verbose: print(p)
        X.mesh_repair(self); return True
    def validate_material_indices(self):
        import numpy as np
        a = X.mesh_array(self, 'p.material_index'); n = max(len(self.materials) - 1, 0); bad = (a > n) | (a < 0)
        if bad.any(): X.mesh_assign(self, 'p.material_index', np.clip(a, 0, n))
        return bool(bad.any())
    def transform(self, matrix, shape_keys=False): X.mesh_transform(self, matrix)
    def flip_normals(self): X.mesh_flip(self)
    def clear_geometry(self): X.mesh_clear(self)
    def shade_smooth(self): X.mesh_shade(self, True)
    def shade_flat(self): X.mesh_shade(self, False)
    def set_sharp_from_angle(self, angle=math.pi): X.set_sharp_from_angle(self, angle)
    def normals_split_custom_set(self, normals): X.set_custom_normals(self, normals, False)
    def normals_split_custom_set_from_vertices(self, normals): X.set_custom_normals(self, normals, True)
    def calc_tangents(self, uvmap=''): X.calc_tangents(self, uvmap)
    def free_tangents(self):
        for n in ('_xen:tangent', '_xen:bitangent_sign'): X.mesh_remove_attribute(self, n)
    def calc_smooth_groups(self, use_bitflags=False, use_boundary_vertices_for_bitflags=False): return X.smooth_groups(self, use_bitflags)
    def split_faces(self): X.split_faces(self)
    def count_selected_items(self): return (self.total_vert_sel, self.total_edge_sel, self.total_face_sel)
    def unit_test_compare(self, mesh=None, threshold=7.1526e-06): return 'Same' if X.MeshData._of(self)._same(mesh) else 'The meshes differ'


# ---- UV maps and attributes ----
class AttrData(bpy_prop_collection):
    """`attribute.data`, `uv_layer.data`, `uv_layer.uv`: items with one value field."""
    def __init__(self, m, name, field, kind): self._m, self._n, self._f, self._k = m, name, field, kind; self._what = f'Attribute.{field}'
    def _key(self): return _ATTR_KEYS.get(self._n, 'a.' + self._n)
    def _array(self): return X.mesh_array(self._m, self._key())
    def __len__(self):
        n = X.mesh_len(self._m, self._n)
        return n if n is not None else len(self._array()) // _WIDTH[self._k] if self._k != 'STRING' else X.attr_strings(self._m, self._n).__len__()
    def _names(self): return [''] * len(self)
    def _items(self): return [AttrItem(self, i) for i in range(len(self))]
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return AttrItem(self, i % n)
    def foreach_get(self, attr, out):
        self._check(attr)
        if self._k == 'BYTE_COLOR': return fill(out, _byte_out(self._array(), attr), attr)
        if self._k == 'FLOAT_COLOR' and attr == 'color_srgb': return fill(out, _to_srgb(self._array()), attr)
        if not X.mesh_copy_into(self._m, self._key(), out): fill(out, self._array(), attr)
    def foreach_set(self, attr, v):
        self._check(attr)
        if self._k == 'BYTE_COLOR': v = _byte_in(v, attr)
        elif self._k == 'FLOAT_COLOR' and attr == 'color_srgb': v = _to_linear(v)
        X.mesh_assign(self._m, self._key(), v)
    def _check(self, attr):
        if attr != self._f and not (self._f == 'color' and attr == 'color_srgb') and not (self._k == 'UV' and attr in ('uv', 'vector')): raise AttributeError(f'foreach: no such field {attr!r} on {self._k} data; it is {self._f!r}')


_WIDTH = {'BOOLEAN': 1, 'INT': 1, 'INT8': 1, 'FLOAT': 1, 'FLOAT2': 2, 'UV': 2, 'FLOAT_VECTOR': 3, 'FLOAT_COLOR': 4, 'BYTE_COLOR': 4, 'QUATERNION': 4, 'STRING': 1, 'INT32_2D': 2}
_FIELD = {'FLOAT2': 'vector', 'UV': 'uv', 'FLOAT_VECTOR': 'vector', 'FLOAT_COLOR': 'color', 'BYTE_COLOR': 'color'}
_ATTR_KEYS = {'position': 'v.co', '.edge_verts': 'e.vertices', '.corner_vert': 'l.vertex_index', '.corner_edge': 'l.edge_index'}
_ATTR_CLASS = {'FLOAT': 'FloatAttribute', 'INT': 'IntAttribute', 'INT8': 'ByteIntAttribute', 'BOOLEAN': 'BoolAttribute', 'FLOAT2': 'Float2Attribute', 'FLOAT_VECTOR': 'FloatVectorAttribute', 'FLOAT_COLOR': 'FloatColorAttribute', 'BYTE_COLOR': 'ByteColorAttribute', 'QUATERNION': 'QuaternionAttribute', 'STRING': 'StringAttribute', 'INT32_2D': 'Int2Attribute'}


def _to_linear(v):
    import numpy as np
    v = np.array(v, 'f4').reshape(-1, 4); c = v[:, :3]; v[:, :3] = np.where(c <= 0.04045, c / 12.92, ((np.maximum(c, 0) + 0.055) / 1.055) ** 2.4); return v.ravel()
def _to_srgb(v):
    import numpy as np
    v = np.array(v, 'f4').reshape(-1, 4); c = v[:, :3]; v[:, :3] = np.where(c <= 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - 0.055); return v.ravel()
def _byte_out(a, attr): v = a.astype('f4') / 255; return v if attr == 'color_srgb' else _to_linear(v)
def _byte_in(v, attr):
    import numpy as np
    v = np.asarray(v, 'f4').ravel(); return np.clip(np.rint((v if attr == 'color_srgb' else _to_srgb(v)) * 255), 0, 255).astype('i4')


class AttrItem:
    __slots__ = ('_d', '_i')
    def __init__(self, d, i): object.__setattr__(self, '_d', d); object.__setattr__(self, '_i', i)
    def _mu_get(self, key): d = self._d; return X.mesh_elem(d._m, d._key(), self._i, _WIDTH[d._k])
    def _mu_set(self, key, v): d = self._d; X.mesh_set_elem(d._m, d._key(), self._i, v)
    def __getattr__(self, n):
        d = self._d
        if n[0] == '_': raise AttributeError(n)
        d._check(n); k = d._k
        if k == 'STRING': return X.attr_strings(d._m, d._n)[self._i]
        v = self._mu_get(n)
        if k in ('FLOAT2', 'UV', 'FLOAT_VECTOR'): return X.owned('Vector', self, n, v)
        if k == 'BYTE_COLOR': import numpy as np; return tuple(_byte_out(np.array(v), n).tolist())
        if k == 'FLOAT_COLOR': return X.owned('Array', self, n, v) if n == 'color' else tuple(_to_srgb(v).tolist())
        return v
    def __setattr__(self, n, v):
        d = self._d; d._check(n)
        if d._k == 'STRING': s = X.attr_strings(d._m, d._n); s[self._i] = v; return X.attr_strings(d._m, d._n, s)
        if d._k == 'BYTE_COLOR': v = _byte_in(v, n).tolist()
        elif d._k == 'FLOAT_COLOR' and n == 'color_srgb': v = _to_linear(v).tolist()
        self._mu_set(n, v)


class _NamedAttr:
    """What an attribute and a UV layer share: a mesh, a name, renaming."""
    @property
    def name(self): return self._n
    @name.setter
    def name(self, v): c = self._m.__dict__.get('_attrs', {}); c.pop((type(self), self._n), None); self._n = X.mesh_rename_attribute(self._m, self._n, v); c[(type(self), self._n)] = self
    @property
    def id_data(self): return self._m


def _attr_wrap(m, c, n, **kw):
    cache = m.__dict__.setdefault('_attrs', {}); w = cache.get((c, n))
    if w is None:
        w = cache[(c, n)] = c(m._doc, None, ('free',)); w._m = m; w._n = n
    for k, v in kw.items(): setattr(w, k, v)
    return w


@impl('MeshUVLoopLayer')
class UVLayer(_NamedAttr):
    data = property(lambda self: AttrData(self._m, self._n, 'uv', 'UV')); uv = property(lambda self: AttrData(self._m, self._n, 'vector', 'UV'))
    pin = property(lambda self: AttrData(self._m, '.pn.' + self._n, 'value', 'BOOLEAN'))
    def pin_ensure(self):
        if '.pn.' + self._n not in [a[0] for a in X.mesh_attributes(self._m)]: X.mesh_add_attribute(self._m, '.pn.' + self._n, 'BOOLEAN', 'CORNER', True)
        return self.pin
    @property
    def active(self): n, a, _ = X.mesh_uvs(self._m); return a < len(n) and n[a] == self._n
    @active.setter
    def active(self, v):
        if v: X.mesh_set_active_uv(self._m, active=X.mesh_uvs(self._m)[0].index(self._n))
    @property
    def active_render(self): n, _, r = X.mesh_uvs(self._m); return r < len(n) and n[r] == self._n
    @active_render.setter
    def active_render(self, v):
        if v: X.mesh_set_active_uv(self._m, render=X.mesh_uvs(self._m)[0].index(self._n))


class UVLayers(bpy_prop_collection):
    _what = 'UVLoopLayers'
    def __init__(self, m): self._m = m
    def _names(self): return X.mesh_uvs(self._m)[0]
    def _items(self): return [_attr_wrap(self._m, cls('MeshUVLoopLayer'), n) for n in self._names()]
    def new(self, name='UVMap', do_init=True):
        old, act, _ = X.mesh_uvs(self._m); src = X.mesh_array(self._m, 'a.' + old[act]) if old and do_init else None
        n = X.mesh_add_attribute(self._m, name, 'FLOAT2', 'CORNER')
        if src is not None: X.mesh_assign(self._m, 'a.' + n, src)
        elif do_init: X.default_uv(self._m, n)
        if not old: X.mesh_set_active_uv(self._m, 0, 0)
        return self[n]
    def remove(self, layer): X.mesh_remove_attribute(self._m, layer._n); self._m.__dict__.get('_attrs', {}).pop((type(layer), layer._n), None)
    @property
    def active_index(self): return X.mesh_uvs(self._m)[1]
    @active_index.setter
    def active_index(self, i): X.mesh_set_active_uv(self._m, active=i)
    @property
    def active(self): n, a, _ = X.mesh_uvs(self._m); return self[a] if a < len(n) else None
    @active.setter
    def active(self, l): X.mesh_set_active_uv(self._m, active=self._names().index(l._n))


@impl('Attribute')
class Attribute(_NamedAttr):
    def _meta(self): return next(((k, d) for n, k, d in _attrs(self._m) if n == self._n), ('FLOAT', 'POINT'))
    data_type = property(lambda self: self._meta()[0]); domain = property(lambda self: self._meta()[1]); storage_type = 'ARRAY'
    is_internal = property(lambda self: self._n.startswith('.')); is_required = property(lambda self: self._n in _ATTR_KEYS)
    data = property(lambda self: AttrData(self._m, self._n, _FIELD.get(self.data_type, 'value'), self.data_type))


def _attrs(m):
    v, e, p, l = X.mesh_counts(m); fixed = [('position', 'FLOAT_VECTOR', 'POINT')] + ([('.edge_verts', 'INT32_2D', 'EDGE')] if e else []) + ([('.corner_vert', 'INT', 'CORNER'), ('.corner_edge', 'INT', 'CORNER')] if l else [])
    return fixed + [a for a in X.mesh_attributes(m) if not a[0].startswith('_xen:')]


class Attributes(bpy_prop_collection):
    _what = 'AttributeGroupMesh'
    def __init__(self, m): self._m = m
    def _list(self): return _attrs(self._m)
    def _names(self): return [a[0] for a in self._list()]
    def _items(self): return [_attr_wrap(self._m, cls(_ATTR_CLASS[k]), n) for n, k, _ in self._list()]
    def new(self, name, type, domain):
        n = X.mesh_add_attribute(self._m, name, type, domain)
        if type in ('FLOAT_COLOR', 'BYTE_COLOR') and X.mesh_active_color(self._m) is None: X.mesh_active_color(self._m, n)
        return self[n]
    def remove(self, a): X.mesh_remove_attribute(self._m, a._n); self._m.__dict__.get('_attrs', {}).pop((type(a), a._n), None)
    def domain_size(self, domain): return X.mesh_counts(self._m)[{'POINT': 0, 'EDGE': 1, 'FACE': 2, 'CORNER': 3}[domain]]
    @property
    def active(self): i = self.active_index; return self[i] if 0 <= i < len(self) else None
    @active.setter
    def active(self, a): self._m._custom_set('_xen:active_attr', a._n)
    @property
    def active_index(self): n = self._m._custom_get('_xen:active_attr'); return self.find(n) if n else -1
    @active_index.setter
    def active_index(self, i): self._m._custom_set('_xen:active_attr', self._names()[i])
    @property
    def active_color(self): n = X.mesh_active_color(self._m); return self.get(n) if n else None
    @active_color.setter
    def active_color(self, a): X.mesh_active_color(self._m, a._n if a is not None else '')
    @property
    def active_color_name(self): return X.mesh_active_color(self._m) or ''
    @active_color_name.setter
    def active_color_name(self, n): X.mesh_active_color(self._m, n)
    default_color_name = active_color_name
    @property
    def active_color_index(self): return ColorAttributes(self._m).find(self.active_color_name)
    @active_color_index.setter
    def active_color_index(self, i): X.mesh_active_color(self._m, ColorAttributes(self._m)._names()[i])
    @property
    def render_color_index(self):
        names = ColorAttributes(self._m)._names(); n = self._m._custom_get('_xen:render_color')
        return names.index(n) if n in names else 0 if names else -1
    @render_color_index.setter
    def render_color_index(self, i): self._m._custom_set('_xen:render_color', ColorAttributes(self._m)._names()[i])


class ColorAttributes(Attributes):
    def __init__(self, m, legacy=False): self._m = m; self._legacy = legacy
    def _list(self): return [a for a in _attrs(self._m) if a[1] in ('FLOAT_COLOR', 'BYTE_COLOR') and a[2] in ('POINT', 'CORNER') and (not self._legacy or a[2] == 'CORNER')]
    def new(self, name='Col', type='BYTE_COLOR', domain='CORNER', do_init=True):
        a = Attributes.new(self, name, type, domain)
        if self._legacy:
            import numpy as np
            X.mesh_assign(self._m, 'a.' + a._n, np.full(len(a.data) * 4, 255))
        return a
    @property
    def active(self): return self.active_color
    @active.setter
    def active(self, a): self.active_color = a


# ---- shape keys ----
@impl('Key')
class Key:
    _mesh = property(lambda self: wrap(self._doc, self._h)); user = _mesh
    name = property(lambda self: 'Key'); name_full = name; id_type = 'KEY'
    key_blocks = property(lambda self: KeyBlocks(self._mesh))
    reference_key = property(lambda self: self.key_blocks[0] if len(self.key_blocks) else None)
    def __repr__(self): return "bpy.data.shape_keys['Key']"


class KeyBlocks(bpy_prop_collection):
    _what = 'Key.key_blocks'
    def __init__(self, m): self._m = m
    def _names(self): return X.key_names(self._m) or []
    def _items(self): return [sub(cls('ShapeKey'), self._m, ('key', n), _m=self._m) for n in self._names()]
    def foreach_get(self, attr, out):
        import numpy as np
        fill(out, np.array([getattr(k, attr) for k in self._items()]), attr)


@impl('ShapeKey')
class ShapeKey:
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): old = self.name; n = X.key_rename(self._m, old, v); relocate(self._m, ('key', old), ('key', n))
    data = property(lambda self: KeyPoints(self._m, self.name)); points = data
    @property
    def relative_key(self): n = self._get('relative_key'); return KeyBlocks(self._m)[n] if n else None
    @relative_key.setter
    def relative_key(self, k): self._set('relative_key', k.name)
    frame = property(lambda self: 10.0 * KeyBlocks(self._m).find(self.name))
    lock_shape = property(lambda self: self.name in (self._m._custom_get('_xen:keylock') or '').split('\n'), lambda self, v: self._m._custom_set('_xen:keylock', '\n'.join(sorted(set((self._m._custom_get('_xen:keylock') or '').split('\n')) - {'', self.name} | ({self.name} if v else set())))))
    id_data = property(lambda self: self._m.shape_keys)
    def _repr_path(self): return f'key_blocks["{self.name}"]'
    def __repr__(self): return f"bpy.data.shape_keys['Key'].key_blocks[\"{self.name}\"]"
    def normals_vertex_get(self): return self._normals('v.normal')
    def normals_polygon_get(self): return self._normals('p.normal')
    def normals_split_get(self): return self._normals('l.normal')
    def _normals(self, key): m = X.MeshData._of(self._m); X.mesh_assign(m, 'v.co', X.mesh_array(self._m, 'k.' + self.name)); return X.mesh_array(m, key).tolist()


class KeyPoints(bpy_prop_collection):
    _what = 'ShapeKey.data'
    def __init__(self, m, n): self._m, self._n = m, n
    def __len__(self): return X.mesh_counts(self._m)[0]
    def _names(self): return [''] * len(self)
    def _items(self): return [KeyPoint(self._m, i, self._n) for i in range(len(self))]
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return KeyPoint(self._m, i % n, self._n)
    def foreach_get(self, attr, out):
        k = 'k.' + self._n
        if attr != 'co': raise AttributeError(f'foreach_get: no such field {attr!r}')
        if not X.mesh_copy_into(self._m, k, out): fill(out, X.mesh_array(self._m, k), attr)
    def foreach_set(self, attr, v): X.mesh_assign(self._m, 'k.' + self._n, v)


class KeyPoint(Elem):
    __slots__ = ('_n',)
    def __init__(self, m, i, n): self._m, self._i, self._n = m, i, n
    @property
    def co(self): k = 'k.' + self._n; return X.owned('Vector', self, k, X.mesh_elem(self._m, k, self._i, 3))
    @co.setter
    def co(self, v): X.mesh_set_elem(self._m, 'k.' + self._n, self._i, v)


# ---- node trees ----
with open(os.path.join(os.path.dirname(__file__), '_sockets.json'), 'rb') as _f: _SOCKETS = X.json(_f.read())
_SOCKET_KIND = {'NodeSocketFloat': 'VALUE', 'NodeSocketInt': 'INT', 'NodeSocketBool': 'BOOLEAN', 'NodeSocketVector': 'VECTOR', 'NodeSocketRotation': 'ROTATION', 'NodeSocketMatrix': 'MATRIX', 'NodeSocketColor': 'RGBA', 'NodeSocketShader': 'SHADER', 'NodeSocketString': 'STRING', 'NodeSocketObject': 'OBJECT', 'NodeSocketImage': 'IMAGE', 'NodeSocketGeometry': 'GEOMETRY', 'NodeSocketCollection': 'COLLECTION', 'NodeSocketMaterial': 'MATERIAL', 'NodeSocketMenu': 'MENU', 'NodeSocketBundle': 'BUNDLE', 'NodeSocketClosure': 'CLOSURE'}
_KIND_SOCKET = {v: k for k, v in _SOCKET_KIND.items()}
_SOCKET_DEFAULT = {'VALUE': 0.0, 'INT': 0, 'BOOLEAN': False, 'VECTOR': (0.0, 0.0, 0.0), 'ROTATION': (0.0, 0.0, 0.0), 'RGBA': (0.0, 0.0, 0.0, 1.0), 'STRING': '', 'MENU': ''}


def node_tree(o): return sub(cls('ShaderNodeTree'), o, (), _holder=o)


@impl('NodeTree')
class NodeTree:
    def get_output_node(self, target='ALL'):
        """The output node an engine uses: of its own kind before the general one, the active one first."""
        if target not in ('ALL', 'EEVEE', 'CYCLES'): raise TypeError(f'bpy_struct: function get_output_node: enum "{target}" not found in (\'ALL\', \'EEVEE\', \'CYCLES\')')
        outs = [n for n in self.nodes if n.bl_idname in ('ShaderNodeOutputMaterial', 'ShaderNodeOutputWorld', 'ShaderNodeOutputLight') and n.target in ('ALL', target)]
        return max(outs, key=lambda n: (n.target == target, n.is_active_output), default=None)
    def contains_tree(self, sub_tree):
        seen, todo = set(), [self]
        while todo:
            t = todo.pop()
            if t == sub_tree: return True
            for n in t.nodes:
                g = getattr(n, 'node_tree', None) if n.bl_idname.endswith('Group') else None
                if g is not None and g.name not in seen: seen.add(g.name); todo.append(g)
        return False
    @property
    def name(self): return self._get('name') if kind_of(self._h) == 'NodeGroup' else 'Shader Nodetree'
    @name.setter
    def name(self, v): self._doc.rename(self._h, v)
    nodes = property(lambda self: Nodes(self)); links = property(lambda self: Links(self))
    @property
    def interface(self):
        if kind_of(self._h) != 'NodeGroup': raise AttributeError('only node groups have an interface')
        return free('NodeTreeInterface', self._doc, _t=self)
    type = property(lambda self: 'GEOMETRY' if type(self).__name__ == 'GeometryNodeTree' else 'SHADER'); bl_idname = property(lambda self: type(self).__name__)
    def interface_update(self, context=None): pass
    def _path(self): return 'node_tree' if kind_of(self._h) != 'NodeGroup' else ''
    def _repr_path(self): return self._path()
    # A tree inside a material, world or light is animated with it.
    @property
    def animation_data(self): return ID.animation_data.fget(self) if kind_of(self._h) == 'NodeGroup' else wrap(self._doc, self._h).animation_data
    def animation_data_create(self): return ID.animation_data_create(self if kind_of(self._h) == 'NodeGroup' else wrap(self._doc, self._h))
    def animation_data_clear(self): ID.animation_data_clear(self if kind_of(self._h) == 'NodeGroup' else wrap(self._doc, self._h))
    @property
    def id_data(self): return self


class Nodes(bpy_prop_collection):
    _what = 'Nodes'
    def __init__(self, t): self._t = t
    def _names(self): return [n for n, _ in X.node_names(self._t)]
    def _wrap(self, n, idname): return sub(cls(idname) if info(idname) else cls('Node'), self._t, ('node', n), _tree=self._t)
    def _items(self): return [self._wrap(n, i) for n, i in X.node_names(self._t)]
    def _named(self, k):
        for n, i in X.node_names(self._t):
            if n == k: return self._wrap(n, i)
    def new(self, type):
        type = _NODE_ALIAS.get(type, type)
        try: n = X.node_new(self._t, type)
        except X.Error as e: raise RuntimeError(f'Error: Node type {type} undefined: {e}') from None
        w = self[n]
        if type in ('NodeGroupInput', 'NodeGroupOutput'): X.node_sync_group(self._t, n)
        return w
    def remove(self, node): n = node.name; X.node_remove(self._t, n); forget(self._t, ('node', n)); forget(self._t, ('in', n)); forget(self._t, ('out', n))
    def clear(self):
        X.node_clear(self._t)
        for k in ('node', 'in', 'out'): forget(self._t, (k,))
    @property
    def active(self): n = X.node_active(self._t); return self.get(n) if n else None
    @active.setter
    def active(self, n): X.node_active(self._t, n.name if n is not None else '')


@impl('Node')
class Node:
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v):
        old = self.name; n = X.node_rename(self._tree, old, v)
        for k in ('node', 'in', 'out'): relocate(self._tree, (k, old), (k, n))
    type = property(lambda self: self._get('type')); bl_idname = property(lambda self: self._get('bl_idname')); bl_static_type = type; bl_label = property(lambda self: self._get('bl_label')); bl_description = ''; bl_icon = 'NONE'
    inputs = property(lambda self: Sockets(self, False)); outputs = property(lambda self: Sockets(self, True)); id_data = property(lambda self: self._tree)
    internal_links = panel_states = ()
    parent = None
    dimensions = property(lambda self: Vector((0.0, 0.0)))
    @property
    def select(self): return self.__dict__.get('_sel', False)
    @select.setter
    def select(self, v): self.__dict__['_sel'] = bool(v)
    def _repr_path(self): p = self._tree._path(); return (p + '.' if p else '') + f'nodes["{self.name}"]'
    def _masks(self):
        d = _SOCKETS.get(self.bl_idname)
        return d['masks'].get('|'.join(str(getattr(self, k)) for k in d['keys'])) if d else None
    @classmethod
    def poll(cls, tree): return True
    @staticmethod
    def is_registered_node_type(): return True
    def update(self): pass
    def __getattr__(self, name):
        # Settings that some node types keep in structures: colour ramps and curves.
        if name == 'color_ramp' and self._get('color_ramp'): return ColorRamp(self)
        if name == 'mapping' and self._get('mapping') is not None: return CurveMapping(self)
        return bpy_struct.__getattr__(self, name)


for _n in ('ShaderNodeValToRGB',):
    @impl(_n)
    class RampNode:
        @property
        def color_ramp(self): return ColorRamp(self)
for _n, _c in (('ShaderNodeRGBCurve', 4), ('ShaderNodeVectorCurve', 3), ('ShaderNodeFloatCurve', 1), ('ShaderNodeRadialTiling', 0)):
    if _c:
        @impl(_n)
        class CurveNode:
            _curves = _c
            @property
            def mapping(self): return CurveMapping(self, self._curves)


class _GroupNode:
    @property
    def node_tree(self): v = self._get('node_tree'); return wrap(self._doc, v.h) if v else None
    @node_tree.setter
    def node_tree(self, g):
        if g is not None: mine(self._doc, _need(g, 'NodeTree', 'bpy_struct: item.attr = val: node_tree'))
        self._set('node_tree', g); X.node_sync_group(self._tree, self.name)
@impl('ShaderNodeGroup')
class ShaderNodeGroup(_GroupNode): pass
@impl('GeometryNodeGroup')
class GeometryNodeGroup(_GroupNode): pass


class _ImageNode:
    @property
    def image(self): v = self._get('image'); return wrap(self._doc, v.h) if isinstance(v, X.Handle) else None
    @image.setter
    def image(self, i):
        if i is not None: mine(self._doc, _need(i, 'Image', f'bpy_struct: item.attr = val: {type(self).__name__}.image'))
        self._set('image', i)
    @property
    def image_user(self): return self.__dict__.setdefault('_iu', free('ImageUser', self._doc))
@impl('ShaderNodeTexImage')
class ShaderNodeTexImage(_ImageNode): pass
@impl('ShaderNodeTexEnvironment')
class ShaderNodeTexEnvironment(_ImageNode): pass


@impl('GeometryNodeCaptureAttribute')
class GeometryNodeCaptureAttribute:
    @property
    def capture_items(self): return CaptureItems(self)


class CaptureItems(bpy_prop_collection):
    """Each captured value has an input and an output socket."""
    def __init__(self, n): self._n = n
    def _names(self): return [n for n, i, k in X.node_sockets(self._n._tree, self._n.name, False) if k not in ('GEOMETRY', 'CUSTOM')]
    def _items(self): return [CaptureItem(self._n, n) for n in self._names()]
    def new(self, socket_type, name): 
        kind = {'FLOAT': 'VALUE', 'VECTOR': 'VECTOR', 'INT': 'INT', 'BOOLEAN': 'BOOLEAN', 'RGBA': 'RGBA', 'ROTATION': 'ROTATION', 'MATRIX': 'MATRIX'}.get(socket_type)
        if kind is None: raise TypeError(f'capture_items.new(): enum "{socket_type}" not found')
        X.node_add_socket(self._n._tree, self._n.name, name, kind, True, True, _SOCKET_DEFAULT.get(kind)); return self._items()[-1]
    def clear(self): X.node_clear_sockets(self._n._tree, self._n.name, ['GEOMETRY'])
class CaptureItem:
    def __init__(self, node, name): self._n, self.name = node, name


class Sockets(bpy_prop_collection):
    def __init__(self, node, out): self._n, self._out = node, out; self._what = 'NodeOutputs' if out else 'NodeInputs'
    def _list(self): return X.node_sockets(self._n._tree, self._n.name, self._out)
    def _names(self): return [s[0] for s in self._list()]
    def _wrap(self, i, kind): c = _KIND_SOCKET.get(kind, 'NodeSocketVirtual'); return sub(cls(c), self._n._tree, ('out' if self._out else 'in', self._n.name, i), _node=self._n, _index=i, _isout=self._out)
    def _items(self): return [self._wrap(i, s[2]) for i, s in enumerate(self._list())]
    def _at(self, i):
        l = self._list()
        if not -len(l) <= i < len(l): raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {len(l)}')
        i %= len(l); return self._wrap(i, l[i][2])
    def _named(self, k):
        """The first available socket of that name, as Blender looks them up; else the first of that identifier."""
        m = self._n._masks(); on = m[self._out] if m else None; l = self._list()
        for i, s in enumerate(l):
            if s[0] == k and (on is None or i >= len(on) or on[i] == '1'): return self._wrap(i, s[2])
        for i, s in enumerate(l):
            if s[0] == k or s[1] == k: return self._wrap(i, s[2])
    def new(self, type, name, identifier='', use_multi_input=False): raise X.Error('not supported by Xen3D: adding sockets to a node; add them to the group interface')


@impl('NodeSocket')
class NodeSocket:
    node = property(lambda self: self._node); is_output = property(lambda self: self._isout); id_data = property(lambda self: self._node._tree)
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): self._set('name', v)
    label = property(lambda self: ''); identifier = property(lambda self: self._get('identifier')); bl_idname = property(lambda self: type(self).__name__); description = ''
    type = property(lambda self: self._get('type')); is_multi_input = property(lambda self: self._node.bl_idname == 'GeometryNodeJoinGeometry' and not self._isout); is_unavailable = property(lambda self: not self.enabled)
    @property
    def enabled(self): m = self._node._masks(); m = m[self._isout] if m else ''; return self._index >= len(m) or m[self._index] == '1'
    @enabled.setter
    def enabled(self, v): notice('NodeSocket', 'enabled')
    @property
    def hide(self): return self.__dict__.get('_hide', False)
    @hide.setter
    def hide(self, v): self.__dict__['_hide'] = bool(v)
    def _links(self):
        me = (self._node.name, self._index); return [l for l in Links(self._node._tree)._items() if (l._k[0:2] if self._isout else l._k[2:4]) == me]
    links = property(lambda self: tuple(self._links())); is_linked = property(lambda self: bool(self._links()))
    def _repr_path(self): return f'{self._node._repr_path()}.{"outputs" if self._isout else "inputs"}[{self._index}]'
    def __getattr__(self, n):
        if n == 'default_value':
            k = self.type; v = self._get('default_value')
            if k in ('SHADER', 'GEOMETRY', 'CUSTOM', 'BUNDLE', 'CLOSURE', 'MATRIX'): raise AttributeError(f"'{type(self).__name__}' object has no attribute 'default_value'")
            if isinstance(v, X.Handle): return wrap(self._doc, v.h)
            if v is None: v = _SOCKET_DEFAULT.get(k)
            if k in ('VECTOR', 'ROTATION') and isinstance(v, tuple): return X.owned('Vector' if k == 'VECTOR' and len(v) == 3 else 'Array', self, 'default_value', v)
            if isinstance(v, tuple): return X.owned('Array', self, 'default_value', v)
            return float(v) if k == 'VALUE' else int(v) if k == 'INT' else bool(v) if k == 'BOOLEAN' else v
        return bpy_struct.__getattr__(self, n)
    def _mu_get(self, key): return self._get(key)
    def _put_value(self, v):
        k = self.type; bad = lambda want: TypeError(f'bpy_struct: item.attr = val: {type(self).__name__}.default_value expected {want}, not {type(v).__name__}')
        if k in ('VALUE', 'INT', 'BOOLEAN'):
            if isinstance(v, str) or hasattr(v, '__len__'): raise bad('a number')
            v = float(v) if k == 'VALUE' else int(v) if k == 'INT' else bool(v)
        elif k in ('RGBA', 'VECTOR', 'ROTATION'):
            if not hasattr(v, '__iter__'): raise bad(f'a sequence of {4 if k == "RGBA" else 3} numbers')
            v = [float(x) for x in v]; old = self._get('default_value'); n = len(old) if isinstance(old, tuple) else 4 if k == 'RGBA' else 3
            if len(v) != n: raise ValueError(f'bpy_struct: item.attr = val: sequences of dimension 0 should contain {n} items, not {len(v)}')
        elif k in ('STRING', 'MENU'):
            if not isinstance(v, str): raise bad('a string')
        elif k in ('SHADER', 'GEOMETRY', 'CUSTOM'): raise AttributeError(f"'{type(self).__name__}' object has no attribute 'default_value'")
        if isinstance(v, float) : v = Vector((v, 0))[0]
        elif isinstance(v, list): v = [x for x in Vector(v)]
        self._set('default_value', v)


def _socket_default(c):
    """`default_value` is a data descriptor on the socket classes that have one."""
    get = lambda self: NodeSocket.__getattr__(self, 'default_value')
    return property(get, NodeSocket._put_value)
for _n in ('NodeSocketFloat', 'NodeSocketInt', 'NodeSocketBool', 'NodeSocketVector', 'NodeSocketRotation', 'NodeSocketColor', 'NodeSocketString', 'NodeSocketObject', 'NodeSocketImage', 'NodeSocketCollection', 'NodeSocketMaterial', 'NodeSocketMenu'):
    impl(_n)(type(_n + 'Value', (), {'default_value': _socket_default(_n)}))


class Links(bpy_prop_collection):
    _what = 'NodeLinks'
    def __init__(self, t): self._t = t
    def _names(self): return [''] * len(self)
    def __len__(self): return len(X.links(self._t))
    def _items(self): return [NodeLink(self._t, k) for k in X.links(self._t)]
    def new(self, input, output, verify_limits=True, handle_dynamic_sockets=False):
        a, b = (input, output) if input._isout else (output, input)
        if a._isout == b._isout: raise RuntimeError('Same input/output direction of sockets')
        if b._get('type') == 'CUSTOM' or a._get('type') == 'CUSTOM': a, b = self._extend(a, b)
        X.link_new(self._t, a._node.name, a._index, b._node.name, b._index); return NodeLink(self._t, (a._node.name, a._index, b._node.name, b._index))
    def _extend(self, a, b):
        """Linking to the empty last socket of a group input or output adds one to the interface."""
        new, other = (b, a) if b._get('type') == 'CUSTOM' else (a, b); node = new._node
        if node.bl_idname == 'GeometryNodeCaptureAttribute': node.capture_items.new({'VALUE': 'FLOAT'}.get(other.type, other.type), other.name); s = node.inputs[-1]
        else: self._t.interface.new_socket(other.name, in_out='INPUT' if new._isout else 'OUTPUT', socket_type=type(other).__name__); s = (node.outputs if new._isout else node.inputs)[-2]
        return (a, s) if new is b else (s, b)
    def remove(self, l): X.link_remove(self._t, *l._k)
    def clear(self):
        for k in X.links(self._t): X.link_remove(self._t, *k)


class NodeLink:
    def __init__(self, t, k): self._t, self._k = t, tuple(k)
    from_node = property(lambda self: Nodes(self._t)[self._k[0]]); to_node = property(lambda self: Nodes(self._t)[self._k[2]])
    from_socket = property(lambda self: self.from_node.outputs[self._k[1]]); to_socket = property(lambda self: self.to_node.inputs[self._k[3]])
    is_valid = True; is_muted = is_hidden = False
    def __eq__(self, o): return isinstance(o, NodeLink) and o._t == self._t and o._k == self._k
    def __hash__(self): return hash(self._k)
    def __repr__(self): return f'<NodeLink {self._k[0]}.{self.from_socket.name} -> {self._k[2]}.{self.to_socket.name}>'


@impl('NodeTreeInterface')
class NodeTreeInterface:
    items_tree = property(lambda self: InterfaceItems(self._t)); active = None; active_index = 0
    def new_socket(self, name, description='', in_out='INPUT', socket_type='DEFAULT', parent=None):
        if socket_type == 'DEFAULT': socket_type = 'NodeSocketFloat'
        kind = _SOCKET_KIND.get(socket_type)
        if kind is None: raise TypeError(f'NodeTreeInterface.new_socket(): enum "{socket_type}" not found in {tuple(_SOCKET_KIND)}')
        inp = in_out == 'INPUT'; X.interface(self._t, ('add', inp, name, kind, _SOCKET_DEFAULT.get(kind))); self._sync(); return [i for i in self.items_tree if i.in_out == in_out][-1]
    def new_panel(self, name, description='', default_closed=False): return free('NodeTreeInterfacePanel', self._t._doc, _name=name)
    def remove(self, item, move_content_to_parent=True): X.interface(self._t, ('remove', item.identifier)); self._sync()
    def clear(self): X.interface(self._t, ('clear',)); self._sync()
    def _sync(self):
        """Every node that shows this group follows its interface."""
        for n in self._t.nodes:
            if n.bl_idname in ('NodeGroupInput', 'NodeGroupOutput'): X.node_sync_group(self._t, n.name)
        for t in _all_trees(self._t._doc):
            for n in t.nodes:
                if n.bl_idname in ('ShaderNodeGroup', 'GeometryNodeGroup') and n.node_tree == self._t: X.node_sync_group(t, n.name)


def _all_trees(doc):
    return [wrap(doc, h) for h in doc.list('NodeGroup')] + [node_tree(wrap(doc, h)) for k in ('Material', 'World') for h in doc.list(k)]


class InterfaceItems(bpy_prop_collection):
    def __init__(self, t): self._t = t
    def _names(self): return [n for _, n, _, _ in X.interface(self._t)]
    def _items(self):
        c = {True: 0, False: 0}; out = []
        for inp, n, ident, kind in X.interface(self._t):
            out.append(sub(cls('NodeTreeInterfaceSocket' + _KIND_SOCKET[kind][10:]), self._t, ('gin' if inp else 'gout', c[inp]), _in=inp, _kind=kind)); c[inp] += 1
        return out


class _Output:
    """Of several output nodes one counts: the one marked, else the first."""
    @property
    def is_active_output(self):
        l = [n for n in self._tree.nodes if type(n) is type(self)]; on = [n for n in l if n._get('is_active_output')]; return (on or l)[0] == self
    @is_active_output.setter
    def is_active_output(self, v):
        if v: [n._set('is_active_output', n == self) for n in self._tree.nodes if type(n) is type(self)]
for _n in ('ShaderNodeOutputMaterial', 'ShaderNodeOutputWorld', 'ShaderNodeOutputLight', 'NodeGroupOutput'): impl(_n)(type(_n, (_Output,), {}))


@impl('NodeTreeInterfaceSocket')
class NodeTreeInterfaceSocket:
    item_type = 'SOCKET'; in_out = property(lambda self: 'INPUT' if self._in else 'OUTPUT'); identifier = property(lambda self: self._get('identifier')); socket_type = property(lambda self: _KIND_SOCKET[self._kind]); bl_socket_idname = socket_type; index = property(lambda self: self._t_index())
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v): self._set('name', v); NodeTreeInterface._sync(free('NodeTreeInterface', self._doc, _t=wrap(self._doc, self._h)))
    @property
    def default_value(self): v = self._get('default_value'); return X.owned('Array', self, 'default_value', v) if isinstance(v, tuple) else wrap(self._doc, v.h) if isinstance(v, X.Handle) else v
    @default_value.setter
    def default_value(self, v): self._set('default_value', [float(x) for x in v] if hasattr(v, '__iter__') and not isinstance(v, str) and not isinstance(v, X.Struct) else v)


# ---- colour ramps and curves ----
class ColorRamp:
    """Edits go straight to the node."""
    def __init__(self, n): self._n = n
    def _d(self): return self._n._get('color_ramp') or {'stops': [(0.0, [0, 0, 0, 1]), (1.0, [1, 1, 1, 1])], 'interpolation': 'LINEAR', 'color_mode': 'RGB', 'hue_interpolation': 'NEAR'}
    def _put(self, **k): d = self._d(); d.update(k); self._n._set('color_ramp', d)
    elements = property(lambda self: RampElements(self))
    def evaluate(self, position): return X.ramp_eval(self._d(), position)
def _ramp_enum(name, items):
    def put(self, v):
        if v not in items: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {items}')
        self._put(**{name: v})
    return property(lambda self: self._d()[name], put)
ColorRamp.interpolation = _ramp_enum('interpolation', ('EASE', 'CARDINAL', 'LINEAR', 'B_SPLINE', 'CONSTANT')); ColorRamp.color_mode = _ramp_enum('color_mode', ('RGB', 'HSV', 'HSL')); ColorRamp.hue_interpolation = _ramp_enum('hue_interpolation', ('NEAR', 'FAR', 'CW', 'CCW'))


class RampElements(bpy_prop_collection):
    _what = 'ColorRampElements'
    def __init__(self, r): self._r = r
    def __len__(self): return len(self._r._d()['stops'])
    def _names(self): return [''] * len(self)
    def _items(self): return [RampElement(self._r, i) for i in range(len(self))]
    def new(self, position):
        s = self._r._d()['stops']; c = list(self._r.evaluate(position)); i = sum(p <= position for p, _ in s); s.insert(i, (Vector((position, 0))[0], c)); self._r._put(stops=s); return self[i]
    def remove(self, e):
        s = self._r._d()['stops']
        if len(s) < 2: raise RuntimeError('Element not found in element collection or last element')
        del s[e._i]; self._r._put(stops=s)


class RampElement:
    def __init__(self, r, i): self._r, self._i = r, i
    def _mu_get(self, k): return self._r._d()['stops'][self._i][1]
    def _mu_set(self, k, v): self.color = v
    @property
    def position(self): return self._r._d()['stops'][self._i][0]
    @position.setter
    def position(self, p):
        # Elements stay in order; this one keeps pointing at the stop it moved.
        s = self._r._d()['stops']; x = (min(max(float(p), 0.0), 1.0), s[self._i][1]); del s[self._i]; i = sum(q[0] <= x[0] for q in s) if s and not (self._i <= len(s) and all(q[0] <= x[0] for q in s[:self._i]) and all(q[0] >= x[0] for q in s[self._i:])) else self._i
        s.insert(i, x); self._r._put(stops=s); self._i = i
    @property
    def color(self): return X.owned('Array', self, 'color', self._mu_get(''))
    @color.setter
    def color(self, c):
        c = [float(x) for x in c]
        if len(c) != 4: raise ValueError(f'bpy_struct: item.attr = val: sequences of dimension 0 should contain 4 items, not {len(c)}')
        s = self._r._d()['stops']; s[self._i] = (s[self._i][0], c); self._r._put(stops=s)
    @property
    def alpha(self): return self._mu_get('')[3]
    @alpha.setter
    def alpha(self, a): c = list(self._mu_get('')); c[3] = a; self.color = c


class CurveMapping:
    def __init__(self, n, curves=4): self._n, self._c = n, curves
    def _d(self):
        lo = -1.0 if self._c == 3 else 0.0
        return self._n._get('mapping') or {'curves': [[(lo, lo, 'AUTO'), (1.0, 1.0, 'AUTO')] for _ in range(self._c)], 'use_clip': True, 'clip_min': [lo, lo], 'clip_max': [1.0, 1.0], 'extend': 'EXTRAPOLATED'}
    def _put(self, **k): d = self._d(); d.update(k); self._n._set('mapping', d)
    curves = property(lambda self: [CurveMap(self, i) for i in range(len(self._d()['curves']))])
    use_clip = property(lambda self: self._d()['use_clip'], lambda self, v: self._put(use_clip=bool(v))); extend = property(lambda self: self._d()['extend'], lambda self, v: self._put(extend=v))
    clip_min_x = property(lambda self: self._d()['clip_min'][0], lambda self, v: self._put(clip_min=[v, self.clip_min_y])); clip_min_y = property(lambda self: self._d()['clip_min'][1], lambda self, v: self._put(clip_min=[self.clip_min_x, v]))
    clip_max_x = property(lambda self: self._d()['clip_max'][0], lambda self, v: self._put(clip_max=[v, self.clip_max_y])); clip_max_y = property(lambda self: self._d()['clip_max'][1], lambda self, v: self._put(clip_max=[self.clip_max_x, v]))
    def update(self): d = self._d(); self._put(curves=[sorted(c) for c in d['curves']])
    def initialize(self): pass
    def reset_view(self): pass
    def evaluate(self, curve, position): return X.curve_map_eval(self._d(), curve._i, position)


class CurveMap:
    def __init__(self, m, i): self._m, self._i = m, i
    points = property(lambda self: CurveMapPoints(self))
class CurveMapPoints(bpy_prop_collection):
    def __init__(self, c): self._c = c
    def _l(self): return self._c._m._d()['curves'][self._c._i]
    def _names(self): return [''] * len(self)
    def _items(self): return [CurveMapPoint(self._c, i) for i in range(len(self._l()))]
    def _write(self, l): d = self._c._m._d(); d['curves'][self._c._i] = l; self._c._m._put(curves=d['curves'])
    def new(self, position, value): l = self._l(); p = (float(position), float(value), 'AUTO'); i = sum(q[0] <= p[0] for q in l); l.insert(i, p); self._write(l); return CurveMapPoint(self._c, i)
    def remove(self, p): l = self._l(); del l[p._i]; self._write(l)
class CurveMapPoint:
    def __init__(self, c, i): self._c, self._i = c, i
    select = False
    def _set(self, k, v): l = self._c.points._l(); p = list(l[self._i]); p[k] = v; l[self._i] = tuple(p); self._c.points._write(l)
    def _mu_get(self, k): return self._c.points._l()[self._i][:2]
    def _mu_set(self, k, v): self.location = v
    @property
    def location(self): return X.owned('Vector', self, 'location', self._mu_get(''))
    @location.setter
    def location(self, v): self._set(0, float(v[0])); self._set(1, float(v[1]))
    handle_type = property(lambda self: self._c.points._l()[self._i][2], lambda self, v: self._set(2, v))


# ---- materials, worlds, lights ----
class _Tree:
    @property
    def node_tree(self): return node_tree(self) if len(X.node_names(self)) or self._get('use_nodes') else None
    @property
    def use_nodes(self): return bool(self._get('use_nodes'))
    @use_nodes.setter
    def use_nodes(self, v): self._set('use_nodes', bool(v))


@impl('Material')
class Material(_Tree):
    @property
    def blend_method(self): return self._get('blend_method') or 'HASHED'
    @blend_method.setter
    def blend_method(self, v): self._set('blend_method', v)
    is_grease_pencil = False
    def inline_shader_nodes(self): raise X.Error('not supported by Xen3D: Material.inline_shader_nodes()')
@impl('World')
class World(_Tree): pass
@impl('Light')
class Light(_Tree):
    @property
    def type(self): return self._get('type')
    @type.setter
    def type(self, v):
        if v not in ('POINT', 'SUN', 'SPOT', 'AREA'): raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in (\'POINT\', \'SUN\', \'SPOT\', \'AREA\')')
        self._set('type', v); self._recast()
    def _recast(self):
        from ._rna import class_for, _live
        c = class_for(self._doc, self._h)
        if c is not type(self): _live.pop((id(self._doc), self._h), None); self.__class__ = c


# ---- cameras ----
@impl('Camera')
class Camera:
    dof = property(lambda self: sub(cls('CameraDOFSettings'), self, ('dof',)))
    def _angle(self, sensor): return 2 * math.atan(sensor / (2 * self.lens))
    angle = property(lambda self: self._angle(self.sensor_height if self.sensor_fit == 'VERTICAL' else self.sensor_width), lambda self, a: setattr(self, 'lens', (self.sensor_height if self.sensor_fit == 'VERTICAL' else self.sensor_width) / (2 * math.tan(a / 2))))
    angle_x = property(lambda self: self._angle(self.sensor_width), lambda self, a: setattr(self, 'lens', self.sensor_width / (2 * math.tan(a / 2))))
    angle_y = property(lambda self: self._angle(self.sensor_height), lambda self, a: setattr(self, 'lens', self.sensor_height / (2 * math.tan(a / 2))))
    def view_frame(self, scene=None): from bpy_extras.object_utils import _view_frame; return _view_frame(self, scene)
    background_images = property(lambda self: EmptyCollection('Camera.background_images'))


# ---- images ----
@impl('Image')
class Image:
    @property
    def filepath(self): return self._get('filepath')
    @filepath.setter
    def filepath(self, v): self._set('filepath', v)
    filepath_raw = filepath
    def _load(self):
        if not self._get('has_data'): X.image_load(self._doc, self._h)
    @property
    def size(self): self._load_quiet(); return SizeArray(self._get('size'))
    def _load_quiet(self):
        try: self._load()
        except (X.Error, OSError): pass
    source = property(lambda self: self._get('source'), lambda self, v: self._set('source', v) and None)
    type = property(lambda self: 'IMAGE' if self.source == 'FILE' else 'UV_TEST' if self._get('generated_type') not in (None, 'BLANK') else 'IMAGE')
    has_data = property(lambda self: bool(self._get('has_data'))); is_float = property(lambda self: (self._load_quiet(), bool(self._get('is_float')))[1])
    @property
    def channels(self): self._load_quiet(); return 4 if self._get('has_data') else 0
    @property
    def depth(self): f = self.is_float; return self._get('channels') * (32 if f else 8)  # the file's own planes
    @property
    def is_dirty(self): return bool(self.__dict__.get('_dirty'))
    @property
    def colorspace_settings(self): return free('ColorManagedInputColorspaceSettings', self._doc, _image=self)
    @property
    def pixels(self): self._load(); return Pixels(self)
    @pixels.setter
    def pixels(self, v): self._load_quiet(); Pixels(self).foreach_set(v)
    @property
    def packed_file(self): return PackedFile(self) if self._get('packed') else None
    packed_files = property(lambda self: [self.packed_file] if self._get('packed') else [])
    generated_width = property(lambda self: self._get('size')[0] and int(self._get('size')[0]), lambda self, w: self.scale(w, int(self._get('size')[1])))
    generated_height = property(lambda self: self._get('size')[1] and int(self._get('size')[1]), lambda self, h: self.scale(int(self._get('size')[0]), h))
    @property
    def generated_color(self): v = self._get('generated_color'); return X.owned('Array', self, 'generated_color', v or (0.0, 0.0, 0.0, 1.0))
    @generated_color.setter
    def generated_color(self, c):
        self._set('generated_color', [float(x) for x in c])
        if self.source == 'GENERATED' and not self.is_dirty: X.image_fill(self._doc, self._h, [float(x) for x in c])
    def _file_format(self): return self._get('file_format') or {'.jpg': 'JPEG', '.jpeg': 'JPEG', '.tga': 'TARGA', '.hdr': 'HDR', '.exr': 'OPEN_EXR', '.bmp': 'BMP', '.tif': 'TIFF', '.tiff': 'TIFF', '.webp': 'WEBP'}.get(os.path.splitext(self.filepath)[1].lower(), 'PNG')
    file_format = property(_file_format, lambda self, v: self._set('file_format', v) and None)
    def save(self, filepath='', quality=0, save_copy=False):
        """Writes the pixels as they are, in the file format of the image."""
        p = filepath or self.filepath
        if not p: raise RuntimeError(f"Error: Image '{self.name}' does not have a file path; set image.filepath_raw or pass filepath")
        from .path import abspath
        self._load(); X.image_save(self._doc, self._h, abspath(p), self.file_format, quality or 90)
        if not save_copy:
            self.__dict__['_dirty'] = False
            if filepath: self.filepath = filepath
            if self.source == 'GENERATED': self._set('source', 'FILE')
    def save_render(self, filepath, scene=None, quality=0):
        from .path import abspath
        s = scene or S.scene(); self._load(); X.image_save_render(self._doc, self._h, abspath(filepath), s.render.image_settings.file_format, s.render.image_settings.color_mode, s.render.image_settings.color_depth, quality or s.render.image_settings.quality)
    def pack(self, data=None, data_len=0): X.image_pack(self._doc, self._h, bytes(data[:data_len or None]) if data else None)
    def unpack(self, method='USE_LOCAL'):
        d = X.image_packed(self._doc, self._h)
        if d is None: raise RuntimeError(f"Error: Image '{self.name}' is not packed")
        from .path import abspath
        if method != 'REMOVE' and self.filepath:
            p = abspath(self.filepath) if method.endswith('ORIGINAL') else abspath('//textures/' + os.path.basename(self.filepath.replace('\\', '/')))
            if method.startswith('WRITE') or not os.path.exists(p): os.makedirs(os.path.dirname(p) or '.', exist_ok=True); open(p, 'wb').write(d)
            self.filepath = p
        X.image_unpack(self._doc, self._h)
    def reload(self): X.image_unload(self._doc, self._h); self.__dict__['_dirty'] = False
    def update(self): pass
    def scale(self, width, height, frame=0, tile_index=0): self._load(); X.image_scale(self._doc, self._h, int(width), int(height)); self.__dict__['_dirty'] = True
    def gl_load(self, *a, **k): return 0
    def gl_touch(self, *a, **k): return 0
    def gl_free(self): pass
    def buffers_free(self):
        if self.source == 'FILE' and not self.is_dirty: X.image_unload(self._doc, self._h)
    def filepath_from_user(self, image_user=None): from .path import abspath; return abspath(self.filepath)


class SizeArray(tuple):
    def __new__(c, v): return tuple.__new__(c, (int(x) for x in v))
    def foreach_get(self, out): out[:] = self


@impl('ColorManagedInputColorspaceSettings')
class ColorspaceSettings:
    @property
    def name(self): return self._image._get('colorspace')
    @name.setter
    def name(self, v):
        v = {'Linear': 'Linear Rec.709', 'Raw': 'Non-Color', 'Generic Data': 'Non-Color'}.get(v, v); known = ('ACEScg', 'ACES2065-1', 'AgX Base Display P3', 'AgX Base Rec.1886', 'AgX Base Rec.2020', 'AgX Base sRGB', 'AgX Log', 'Display P3', 'Filmic Log', 'Filmic sRGB', 'Khronos PBR Neutral sRGB', 'Linear CIE-XYZ D65', 'Linear CIE-XYZ E', 'Linear DCI-P3 D65', 'Linear FilmLight E-Gamut', 'Linear Rec.2020', 'Linear Rec.709', 'Non-Color', 'Rec.1886', 'Rec.2020', 'sRGB')
        if v not in known: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {known}')
        self._image._set('colorspace', v)
    @property
    def is_data(self): return self.name == 'Non-Color'
    @is_data.setter
    def is_data(self, v): self.name = 'Non-Color' if v else 'sRGB'


class PackedFile:
    def __init__(self, i): self._i = i
    @property
    def data(self): return X.image_packed(self._i._doc, self._i._h)
    @property
    def size(self): return len(self.data)


class Pixels:
    """`image.pixels`: RGBA floats, bottom row first."""
    def __init__(self, i): self._i = i
    def _encoded(self): return self._i.is_float and self._i.colorspace_settings.name in ('sRGB', 'sRGB OETF')
    def _a(self):
        """Read only, kept until something is written. Float images give scene-linear values however their file is encoded; 8-bit ones give the file's."""
        i = self._i; w = i._doc.writes; c = i.__dict__.get('_pixels')
        if c is not None and c[0] == w: return c[1]
        a = X.image_pixels(i._doc, i._h); a = _to_linear(a) if self._encoded() else a; i.__dict__['_pixels'] = (i._doc.writes, a); return a
    def __len__(self): w, h = self._i._get('size'); return int(w * h * 4)
    def __getitem__(self, k): a = self._a()[k]; return tuple(a.tolist()) if isinstance(k, slice) else float(a)
    def __setitem__(self, k, v): a = self._a().copy(); a[k] = v; self.foreach_set(a)
    def __iter__(self): return iter(self._a().tolist())
    def foreach_get(self, out): fill(out, self._a(), 'pixels')
    def foreach_set(self, v):
        import numpy as np
        v = np.asarray(v, 'f4').ravel()
        if v.size != len(self): raise TypeError(f'foreach_set: {v.size} values for {len(self)} (width x height x 4)')
        X.image_set_pixels(self._i._doc, self._i._h, _to_srgb(v) if self._encoded() else v); self._i.__dict__['_dirty'] = True


# ---- collections ----
@impl('Collection')
class Collection:
    collection_objects = property(lambda self: _members(self, 'objects')); collection_children = property(lambda self: _members(self, 'children'))
    objects = property(lambda self: CollObjects(self)); children = property(lambda self: CollChildren(self))
    all_objects = property(lambda self: ObjectList(self._doc, self._doc.collection_all(self._h), 'Collection.all_objects'))
    @property
    def children_recursive(self):
        out = []
        for c in self.children: out += [c, *c.children_recursive]
        return out
    def __repr__(self):
        for u, n in self._doc.scenes()[0]:
            if S.scene(u)._get('collection').h == self._h: return f"bpy.data.scenes['{n}'].collection"
        return f"bpy.data.collections['{self.name}']"


def _members(c, of): from ._passes import Members; return Members(c, of)
class ObjectList(bpy_prop_collection):
    def __init__(self, doc, hs, what): self._doc, self._hs, self._what = doc, hs, what
    def __len__(self): return len(self._hs)
    def _items(self): return [wrap(self._doc, h) for h in self._hs]


class CollObjects(bpy_prop_collection):
    _what = 'CollectionObjects'
    def __init__(self, c): self._c = c
    def _items(self): return [wrap(self._c._doc, h) for h in self._c._doc.collection_items(self._c._h)[0]]
    def link(self, object): self._c._doc.link(self._c._h, mine(self._c._doc, _need(object, 'Object', 'CollectionObjects.link():'))._h)
    def unlink(self, object):
        self._c._doc.unlink(self._c._h, mine(self._c._doc, _need(object, 'Object', 'CollectionObjects.unlink():'))._h)
        if object._h not in self._c._doc.scene_objects():
            S.selected.pop(object._h, None)
            if S.active == object._h: S.active = None
class CollChildren(bpy_prop_collection):
    _what = 'CollectionChildren'
    def __init__(self, c): self._c = c
    def _items(self): return [wrap(self._c._doc, h) for h in self._c._doc.collection_items(self._c._h)[1]]
    def link(self, child): self._c._doc.link(self._c._h, mine(self._c._doc, _need(child, 'Collection', 'CollectionChildren.link():'))._h)
    def unlink(self, child): self._c._doc.unlink(self._c._h, child._h)


@impl('CameraDOFSettings')
class CameraDOFSettings:
    def _repr_path(self): return 'dof'


# ---- armatures ----
@impl('Armature')
class Armature:
    bones = property(lambda self: Bones(self))
    @property
    def edit_bones(self): return EditBones(self)
    collections = property(lambda self: BoneCollections(self)); collections_all = property(lambda self: BoneCollections(self, True))
    is_editmode = property(lambda self: S.mode == 'EDIT' and S.active is not None and X.Struct(S.doc, S.active)._get('data') == X.Handle(self._h))
    def transform(self, matrix):
        for n, _ in X.bone_names(self): b = sub(cls('EditBone'), self, ('bone', n), _arm=self); m = matrix @ b.matrix; l = b.length * matrix.median_scale; b.matrix = m; b.length = l


class Bones(bpy_prop_collection):
    _what = 'ArmatureBones'
    def __init__(self, a): self._a = a
    def _names(self): return [n for n, _ in X.bone_names(self._a)]
    def _wrap(self, n): return sub(cls('Bone'), self._a, ('bone', n, ), _arm=self._a)
    def _items(self): return [self._wrap(n) for n in self._names()]
    def _named(self, k): return self._wrap(k) if k in self._names() else None
    @property
    def active(self): n = S.active_bone.get(self._a._h); return self.get(n) if n else None
    @active.setter
    def active(self, b): S.active_bone[self._a._h] = b.name if b is not None else None


class _BoneBase:
    """What rest bones and edit bones share."""
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v):
        old = self.name; n = X.bone_rename(self._arm, old, v); _bone_moved(self._arm, old, n)
    def _end(k):
        def set(self, b):
            if b is not None and not isinstance(b, _BoneBase): raise TypeError(f'bpy_struct: item.attr = val: {type(self).__name__}.{k} expected a {type(self).__name__} type, not {type(b).__name__}')
            self._set(k, b.name if b is not None else '')
        return property(lambda self: getattr(self._arm, self._coll).get(self._get(k) or ''), set)
    bbone_custom_handle_start = _end('bbone_custom_handle_start'); bbone_custom_handle_end = _end('bbone_custom_handle_end'); del _end
    @property
    def id_data(self): return self._arm
    def _flag(bit):  # 1 the bone, 2 its head, 4 its tail
        def get(self): return bool(S.bones_selected.get(self._arm._h, {}).get(self.name, 0) & bit)
        def put(self, v):
            s = S.bones_selected.setdefault(self._arm._h, {}); n = self.name; f = s.get(n, 0); f = f | bit if v else f & ~bit
            if f: s[n] = f
            else: s.pop(n, None)
        return property(get, put)
    select = _flag(1); select_head = _flag(2); select_tail = _flag(4); del _flag
    children_recursive = property(lambda self: [x for c in self.children for x in (c, *c.children_recursive)]); parent_recursive = property(lambda self: [self.parent, *self.parent.parent_recursive] if self.parent else [])
    children_recursive_basename = property(lambda self: []); basename = property(lambda self: self.name.rsplit('.', 1)[0])
    @property
    def collections(self): return [c for c in self._arm.collections_all if c.name in (self._get('collections') or ())]
    @property
    def color(self): from ._nla import bone_color; return bone_color(self)
    def __repr__(self): return f"bpy.data.armatures['{self._arm.name}'].{self._coll}[\"{self.name}\"]"


def _bone_moved(arm, old, new):
    from ._rna import _live
    for k, w in list(_live.items()):
        if len(k) == 3 and k[0] == id(arm._doc) and k[2] and k[2][0] in ('bone', 'pb', 'pbcon') and k[2][1] == old and (k[1] == arm._h or k[2][0] != 'bone'):
            if k[2][0] != 'bone' and X.Struct(arm._doc, k[1])._get('data') != X.Handle(arm._h): continue
            loc = (k[2][0], new) + k[2][2:]; _live.pop(k); w._move(loc); _live[k[:2] + (loc,)] = w
            if k[2][0] == 'pbcon': w._bone = new
    for k in (arm._h, (arm._h, 'head'), (arm._h, 'tail')):
        s = S.bones_selected.get(k, {})
        if old in s: s[new] = s.pop(old)
    if S.active_bone.get(arm._h) == old: S.active_bone[arm._h] = new


@impl('Bone')
class Bone(_BoneBase):
    _coll = 'bones'
    @property
    def parent(self): n = self._get('parent'); return Bones(self._arm)[n] if n else None
    children = property(lambda self: [Bones(self._arm)[n] for n, p in X.bone_names(self._arm) if p == self.name])
    use_connect = property(lambda self: bool(self._get('use_connect'))); length = property(lambda self: self._get('length'))
    head_local = property(lambda self: Vector(self._get('head_local'))); tail_local = property(lambda self: Vector(self._get('tail_local')))
    @property
    def matrix_local(self): v = self._get('matrix_local'); return Matrix((v[0:4], v[4:8], v[8:12], v[12:16]))
    @property
    def matrix(self): m = self.matrix_local.to_3x3(); p = self.parent; return p.matrix_local.to_3x3().inverted() @ m if p else m
    @property
    def head(self): p = self.parent; return p.matrix_local.to_3x3().inverted() @ (self.head_local - p.tail_local) if p else self.head_local
    @property
    def tail(self): p = self.parent; return p.matrix_local.to_3x3().inverted() @ (self.tail_local - p.tail_local) if p else self.tail_local
    center = property(lambda self: (self.head_local + self.tail_local) / 2); vector = property(lambda self: self.tail_local - self.head_local)
    x_axis = property(lambda self: self.matrix_local.to_3x3().col[0].copy()); y_axis = property(lambda self: self.matrix_local.to_3x3().col[1].copy()); z_axis = property(lambda self: self.matrix_local.to_3x3().col[2].copy())
    @staticmethod
    def MatrixFromAxisRoll(axis, roll): v = X.bone_matrix((0, 0, 0), tuple(axis), roll); return Matrix((v[0:3], v[4:7], v[8:11]))
    @staticmethod
    def AxisRollFromMatrix(matrix, axis=(0, 0, 0)): m = Matrix(matrix).to_3x3(); a = Vector(axis); a = a if a.length else m.col[1].copy(); return a, X.roll_from_matrix(m.to_4x4())
    def evaluate_envelope(self, point): return X.bone_envelope(self._arm, self.name, tuple(point))
    def convert_local_to_pose(self, matrix, matrix_local, parent_matrix=IDENT, parent_matrix_local=IDENT, invert=False):
        base = parent_matrix @ parent_matrix_local.inverted() @ matrix_local; return (base.inverted() if invert else base) @ matrix


class EditBones(bpy_prop_collection):
    _what = 'ArmatureEditBones'
    def __init__(self, a): self._a = a
    def _names(self): return [n for n, _ in X.bone_names(self._a)] if self._a.is_editmode else []
    def _wrap(self, n): return sub(cls('EditBone'), self._a, ('bone', n), _arm=self._a) if True else None
    def _items(self): return [_edit(self._a, n) for n in self._names()]
    def _named(self, k): return _edit(self._a, k) if k in self._names() else None
    def new(self, name):
        if not self._a.is_editmode: raise RuntimeError(f"Error: Armature '{self._a.name}' not in edit mode, cannot add an editbone")
        n = X.bone_new(self._a, name); return _edit(self._a, n)
    def remove(self, b): n = b.name; X.bone_remove(self._a, n); self._a.__dict__.get('_edit', {}).pop(n, None); forget(self._a, ('bone', n))
    @property
    def active(self): n = S.active_bone.get(self._a._h); return self.get(n) if n else None
    @active.setter
    def active(self, b): S.active_bone[self._a._h] = b.name if b is not None else None


def _edit(arm, n):
    """Edit bones and rest bones are the same data here, so they need separate wrapper caches."""
    c = arm.__dict__.setdefault('_edit', {}); w = c.get(n)
    if w is None: w = c[n] = cls('EditBone')(arm._doc, arm._h, ('bone', n)); w._arm = arm
    return w


@impl('EditBone')
class EditBone(_BoneBase):
    _coll = 'edit_bones'
    @property
    def name(self): return self._get('name')
    @name.setter
    def name(self, v):
        c = self._arm.__dict__['_edit']; old = self.name; n = X.bone_rename(self._arm, old, v); c.pop(old, None); c[n] = self; self._move(('bone', n)); _bone_moved(self._arm, old, n)
        for k in c.values(): pass
    @property
    def parent(self): n = self._get('parent'); return _edit(self._arm, n) if n else None
    @parent.setter
    def parent(self, p):
        if p is not None:
            _need(p, 'EditBone', 'bpy_struct: item.attr = val: EditBone.parent'); q = p
            while q is not None:
                if q == self: raise RuntimeError('Error: a bone cannot be its own ancestor')
                q = q.parent
        self._set('parent', p.name if p is not None else None)
        if p is None: self._set('use_connect', False)
        elif self.use_connect: self.head = p.tail
    children = property(lambda self: [_edit(self._arm, n) for n, p in X.bone_names(self._arm) if p == self.name])
    @property
    def use_connect(self): return bool(self._get('use_connect'))
    @use_connect.setter
    def use_connect(self, v):
        self._set('use_connect', bool(v))
        if v and self.parent: self._set('head', self.parent.tail)
    def _mu_set(self, key, v): setattr(self, key, v)
    def _mu_get(self, key): return self._get(key)
    @property
    def head(self): return X.owned('Vector', self, 'head', self._get('head'))
    @head.setter
    def head(self, v):
        v = _v3(v); self._set('head', v); p = self.parent
        if self.use_connect and p: p._set('tail', v); [c._set('head', v) for c in p.children if c.use_connect]
    @property
    def tail(self): return X.owned('Vector', self, 'tail', self._get('tail'))
    @tail.setter
    def tail(self, v): v = _v3(v); self._set('tail', v); [c._set('head', v) for c in self.children if c.use_connect]
    @property
    def length(self): return self._get('length')
    @length.setter
    def length(self, l): h = Vector(self._get('head')); d = Vector(self._get('tail')) - h; self.tail = h + (d.normalized() if d.length else Vector((0, 0, 1))) * l
    vector = property(lambda self: self.tail - self.head); center = property(lambda self: (self.head + self.tail) / 2)
    @property
    def matrix(self): v = X.bone_matrix(self._get('head'), self._get('tail'), self._get('roll')); return Matrix((v[0:4], v[4:8], v[8:12], v[12:16]))
    @matrix.setter
    def matrix(self, m):
        m = Matrix(m).to_4x4(); l = self.length; h = m.to_translation(); y = m.to_3x3() @ Vector((0, 1, 0)); self.head = h; self.tail = h + y.normalized() * l; self.roll = X.roll_from_matrix(m)
    x_axis = property(lambda self: self.matrix.to_3x3().col[0].copy()); y_axis = property(lambda self: self.matrix.to_3x3().col[1].copy()); z_axis = property(lambda self: self.matrix.to_3x3().col[2].copy())
    def align_roll(self, vector): self.roll = X.align_roll(self._arm, self.name, tuple(vector))
    def align_orientation(self, other): self.tail = self.head + other.vector.normalized() * self.length; self.roll = other.roll
    def transform(self, matrix, scale=True, roll=True):
        z = matrix.to_3x3() @ self.matrix.to_3x3() @ Vector((0, 0, 1)); s = matrix.median_scale; self.tail = matrix @ self.tail; self.head = matrix @ self.head
        if scale: self.head_radius *= s; self.tail_radius *= s
        if roll: self.align_roll(z)


def _v3(v):
    v = list(v)
    if len(v) != 3: raise ValueError(f'bpy_struct: item.attr = val: sequences of dimension 0 should contain 3 items, not {len(v)}')
    return [float(x) for x in v]


# ---- poses ----
def _visual(x):
    """How motion paths are made and shown; kept while the session lasts."""
    k = 'pose' if type(x).__name__ == 'Pose' else 'object'; m = _nla.memo(x)
    if k not in m: v = m[k] = free('AnimViz', x._doc); v.__dict__['_mp'] = free('AnimVizMotionPaths', x._doc)
    return m[k]
@impl('AnimViz')
class AnimViz: motion_path = property(lambda self: self.__dict__['_mp'])
@impl('Pose')
class Pose:
    bones = property(lambda self: PoseBones(wrap(self._doc, self._h)))
    animation_visualization = property(lambda self: _visual(self))
    def _repr_path(self): return 'pose'
    def apply_pose_from_action(self, action, evaluation_time=0.0): _rigs.apply_action(wrap(self._doc, self._h), action, 1.0, evaluation_time)
    def blend_pose_from_action(self, action, blend_factor=1.0, evaluation_time=0.0): _rigs.apply_action(wrap(self._doc, self._h), action, blend_factor, evaluation_time)
    def backup_create(self, action): self.__dict__['_backup'] = {b.name: (b.location.copy(), b.matrix_basis.copy()) for b in self.bones}
    def backup_restore(self):
        for n, (_, m) in self.__dict__.pop('_backup', {}).items(): self.bones[n].matrix_basis = m
        return True
    def backup_clear(self): self.__dict__.pop('_backup', None)


class PoseBones(bpy_prop_collection):
    _what = 'Pose.bones'
    def __init__(self, o): self._o = o
    def _arm(self): return wrap(self._o._doc, self._o._get('data').h)
    def _names(self): return [n for n, _ in X.bone_names(self._arm())]
    def _wrap(self, n): return sub(cls('PoseBone'), self._o, ('pb', n), _object=self._o)
    def _items(self): return [self._wrap(n) for n in self._names()]
    def _named(self, k): return self._wrap(k) if k in self._names() else None


@impl('PoseBone')
class PoseBone:
    name = property(lambda self: self._get('name'))
    @name.setter
    def name(self, v): self.bone.name = v
    bone = property(lambda self: Bones(self._armature())[self.name]); constraints = property(lambda self: Constraints(self, self.name)); id_data = property(lambda self: self._object)
    def _armature(self): return wrap(self._doc, self._object._get('data').h)
    @property
    def parent(self): p = X.Struct(self._doc, self._armature()._h, ('bone', self.name))._get('parent'); return PoseBones(self._object)[p] if p else None
    children = property(lambda self: tuple(PoseBones(self._object)[n] for n, p in X.bone_names(self._armature()) if p == self.name)); child = property(lambda self: c[0] if len(c := self.children) == 1 else None); basename = property(lambda self: self.name.rsplit('.', 1)[0])
    children_recursive = property(lambda self: [x for c in self.children for x in (c, *c.children_recursive)]); parent_recursive = property(lambda self: [self.parent, *self.parent.parent_recursive] if self.parent else [])
    length = property(lambda self: (self.tail - self.head).length)
    head = property(lambda self: self.matrix.to_translation()); tail = property(lambda self: self.matrix @ Vector((0, self.bone.length, 0)))
    center = property(lambda self: (self.head + self.tail) / 2); vector = property(lambda self: self.tail - self.head)
    matrix_channel = property(lambda self: self.matrix @ self.bone.matrix_local.inverted())
    x_axis = property(lambda self: self.matrix.to_3x3().col[0].normalized()); y_axis = property(lambda self: self.matrix.to_3x3().col[1].normalized()); z_axis = property(lambda self: self.matrix.to_3x3().col[2].normalized())
    @property
    def is_in_ik_chain(self):
        def up(b, n): return [b] + (up(b.parent, n - 1) if n != 1 and b.parent is not None else [])
        return any(c.type == 'IK' and self in up(x, c.chain_count) for x in (self, *self.children_recursive) for c in x.constraints)
    motion_path = property(lambda self: _nla.memo(self).get('path'))
    @property
    def select(self): return self.bone.select
    @select.setter
    def select(self, v): self.bone.select = v
    @property
    def color(self): from ._nla import bone_color; return bone_color(self)
    @property
    def custom_shape(self): v = self._get('custom_shape'); return wrap(self._doc, v.h) if isinstance(v, X.Handle) else None
    @custom_shape.setter
    def custom_shape(self, o): self._set('custom_shape', o)
    @property
    def custom_shape_transform(self): v = self._get('custom_shape_transform'); return PoseBones(self._object).get(v) if isinstance(v, str) else None
    @custom_shape_transform.setter
    def custom_shape_transform(self, b): self._set('custom_shape_transform', b.name if b is not None else None)
    def _repr_path(self): return f'pose.bones["{self.name}"]'
    def evaluate_envelope(self, point): return X.bone_envelope(self._armature(), self.name, tuple(self.matrix_channel.inverted() @ Vector(point)))
    def bbone_segment_matrix(self, index, rest=False): v = X.bone_segment(self._object, self.name, index, bool(rest)); return Matrix() if v is None else Matrix((v[0:4], v[4:8], v[8:12], v[12:16]))


# ---- curves ----
@impl('Curve')
class Curve:
    resolution_u, resolution_v = (property(lambda self, k=k: self._get(k), lambda self, v, k=k: (self._set(k, v), [setattr(s, k, v) for s in self.splines])[0]) for k in ('resolution_u', 'resolution_v'))
    splines = property(lambda self: Splines(self)); materials = property(lambda self: Materials(self))
    @property
    def bevel_object(self): v = self._get('bevel_object'); return wrap(self._doc, v.h) if v else None
    @bevel_object.setter
    def bevel_object(self, o): self._set('bevel_object', o)
    @property
    def shape_keys(self): return None
    # 2D curves are filled in front and behind, 3D ones around their bevel: other names for the same setting.
    _fills = property(lambda self: ('NONE', 'FRONT', 'BACK', 'BOTH') if self._get('dimensions') == '2D' else ('FULL', 'BACK', 'FRONT', 'HALF'))
    @property
    def fill_mode(self): v = self._get('fill_mode') or 'FULL'; return {'FULL': 'NONE', 'HALF': 'BOTH'}.get(v, v) if self._get('dimensions') == '2D' else {'NONE': 'FULL', 'BOTH': 'HALF'}.get(v, v)
    @fill_mode.setter
    def fill_mode(self, v):
        if v not in self._fills: raise TypeError(f'bpy_struct: item.attr = val: enum "{v}" not found in {self._fills} for a {self._get("dimensions")} curve; set dimensions first')
        self._set('fill_mode', v)
    def transform(self, m, shape_keys=False):
        for s in self.splines:
            for p in s.bezier_points: p.handle_left = m @ p.handle_left; p.handle_right = m @ p.handle_right; p.co = m @ p.co
            for p in s.points: p.co = (*(m @ p.co.to_3d()), p.co[3])


class Splines(bpy_prop_collection):
    _what = 'CurveSplines'
    def __init__(self, c): self._c = c
    def _names(self): return [''] * len(self)
    def _items(self): return [sub(cls('Spline'), self._c, ('spl', i), _c=self._c, _i=i) for i in range(len(X.spline_kinds(self._c)))]
    def new(self, type):
        if type not in ('POLY', 'BEZIER', 'NURBS'): raise TypeError(f'CurveSplines.new(): enum "{type}" not found in (\'POLY\', \'BEZIER\', \'NURBS\')')
        s = self[X.spline_new(self._c, type)]
        for k in ('resolution_u', 'resolution_v'):
            if getattr(s, k) != (v := getattr(self._c, k)): setattr(s, k, v)
        return s
    def remove(self, s): i = s._i; X.spline_remove(self._c, i); reindex(self._c, ('spl',), i); reindex(self._c, ('pt',), i); [setattr(x, '_i', k) for k, x in enumerate(self._items())]
    def clear(self): X.spline_remove(self._c, None); forget(self._c, ('spl',)); forget(self._c, ('pt',))
    active = property(lambda self: self[-1] if len(self) else None)


@impl('Spline')
class Spline:
    bezier_points = property(lambda self: SplinePoints(self, True)); points = property(lambda self: SplinePoints(self, False))
    def calc_length(self, resolution=0): p = [q.co.to_3d() for q in (self.bezier_points or self.points)]; return sum((b - a).length for a, b in zip(p, p[1:] + (p[:1] if self.use_cyclic_u else [])))


class SplinePoints(bpy_prop_collection):
    def __init__(self, s, bez): self._s, self._b = s, bez; self._what = 'SplineBezierPoints' if bez else 'SplinePoints'
    def __len__(self): k, n = X.spline_kinds(self._s._c)[self._s._i]; return n if (k == 'BEZIER') == self._b else 0
    def _names(self): return [''] * len(self)
    def _at(self, i):
        n = len(self)
        if not -n <= i < n: raise IndexError(f'bpy_prop_collection[index]: index {i} out of range, size {n}')
        return sub(cls('BezierSplinePoint' if self._b else 'SplinePoint'), self._s._c, ('pt', self._s._i, i % n))
    def _items(self): return [self._at(i) for i in range(len(self))]
    def add(self, count=1): X.points_add(self._s._c, self._s._i, count)


# Hair curves: the `Curves` datablock, stored as poly or Catmull-Rom splines.
@impl('Curves')
class Curves:
    materials = property(lambda self: Materials(self))
    def _sizes(self): return [n for _, n in X.spline_kinds(self)]
    curves = property(lambda self: HairSlices(self)); points = property(lambda self: HairPoints(self)); position_data = property(lambda self: HairPoints(self, 'vector')); curve_offset_data = property(lambda self: HairOffsets(self))
    def add_curves(self, sizes):
        import numpy as np
        s = [int(x) for x in sizes]; old = self._sizes(); co, r = X.curves_read(self); X.curves_fill(self, old + s, np.concatenate([co, np.zeros(3 * sum(s), 'f4')]), np.concatenate([r, np.zeros(sum(s), 'f4')]), self.__dict__.get('_kind', 'CATMULL_ROM'))
    def set_types(self, type='CATMULL_ROM', indices=None): self.__dict__['_kind'] = type; co, r = X.curves_read(self); X.curves_fill(self, self._sizes(), co, r, type)
    attributes = property(lambda self: HairAttributes(self))
class HairSlices(bpy_prop_collection):
    def __init__(self, c): self._c = c
    def __len__(self): return len(self._c._sizes())
    def _names(self): return [''] * len(self)
    def _items(self):
        k, out = 0, []
        for i, n in enumerate(self._c._sizes()): out.append(HairSlice(self._c, i, k, n)); k += n
        return out
    def foreach_get(self, attr, out): import numpy as np; s = np.array(self._c._sizes(), 'i4'); fill(out, s if attr == 'points_length' else np.concatenate([[0], np.cumsum(s)[:-1]]) if len(s) else s, attr)
class HairSlice:
    def __init__(self, c, i, first, n): self._c, self.index, self.first_point_index, self.points_length = c, i, first, n
    points = property(lambda self: HairPoints(self._c)[self.first_point_index:self.first_point_index + self.points_length])
class HairPoints(bpy_prop_collection):
    def __init__(self, c, name='position'): self._c, self._n = c, name
    def __len__(self): return sum(self._c._sizes())
    def _names(self): return [''] * len(self)
    def _items(self): co, r = X.curves_read(self._c); return [HairPoint(self._c, i, co[3 * i:3 * i + 3], r[i]) for i in range(len(r))]
    def foreach_get(self, attr, out): co, r = X.curves_read(self._c); fill(out, r if attr in ('radius', 'value') else co, attr)
    def foreach_set(self, attr, v):
        import numpy as np
        co, r = X.curves_read(self._c); v = np.asarray(v, 'f4').ravel()
        if v.size != (len(r) if attr in ('radius', 'value') else len(co)): raise TypeError(f'foreach_set("{attr}"): wrong number of values ({v.size}) for {len(r)} points')
        X.curves_fill(self._c, self._c._sizes(), *((co, v) if attr in ('radius', 'value') else (v, r)), self._c.__dict__.get('_kind', 'CATMULL_ROM'))
class HairPoint:
    def __init__(self, c, i, p, r): self._c, self.index, self._p, self._r = c, i, p, float(r)
    position = property(lambda self: Vector(self._p), lambda self, v: self._put(v, self._r)); radius = property(lambda self: self._r, lambda self, r: self._put(self._p, r))
    def _put(self, p, r): co, rr = X.curves_read(self._c); co[3 * self.index:3 * self.index + 3] = list(p); rr[self.index] = r; X.curves_fill(self._c, self._c._sizes(), co, rr, self._c.__dict__.get('_kind', 'CATMULL_ROM')); self._p, self._r = co[3 * self.index:3 * self.index + 3], float(r)
class HairOffsets(bpy_prop_collection):
    def __init__(self, c): self._c = c
    def _names(self): return []
    def __len__(self): return len(self._c._sizes()) + 1
    def foreach_get(self, attr, out): import numpy as np; fill(out, np.concatenate([[0], np.cumsum(self._c._sizes())]), attr)
_NODE_ALIAS = {'ShaderNodeBsdfGlossy': 'ShaderNodeBsdfAnisotropic'}  # Blender still takes the old name
class HairAttributes(bpy_prop_collection):
    """Position and radius belong to the strands; anything else is a per-point or per-curve array in the document beside them."""
    def __init__(self, c): self._c = c
    def _extra(self): return dict(X.curves_attrs(self._c))
    def _names(self): return ['position', 'radius', *self._extra()]
    def _items(self): x = self._extra(); return [HairAttr(self._c, 'position', 'FLOAT_VECTOR'), HairAttr(self._c, 'radius', 'FLOAT'), *(HairAttr(self._c, n, *reversed(k.split())) for n, k in x.items())]
    def new(self, name, type, domain):
        if name in ('position', 'radius'): return self[name]
        n = (len(self._c._sizes()) if domain == 'CURVE' else sum(self._c._sizes())) * _WIDTH[type]; X.curves_attr(self._c, name, f'{domain} {type}', [0.0] * n); return HairAttr(self._c, name, type, domain)
    def remove(self, a): X.curves_attr(self._c, a.name, '', [])
class HairAttr:
    def __init__(self, c, n, k, d='POINT'): self._c, self.name, self.data_type, self.domain = c, n, k, d
    data = property(lambda self: HairPoints(self._c) if self.name in ('position', 'radius') else self)
    def _v(self): import numpy as np; return np.array(X.curves_attr(self._c, self.name), 'f4')
    def __len__(self): return len(self._v()) // _WIDTH[self.data_type]
    def foreach_set(self, attr, v):
        import numpy as np
        v = np.asarray(v, 'f8').ravel()
        if len(v) != len(self._v()): raise RuntimeError(f'foreach_set("{attr}"): the sequence has {len(v)} items, {len(self._v())} needed')
        X.curves_attr(self._c, self.name, f'{self.domain} {self.data_type}', v.tolist())
    def foreach_get(self, attr, out): fill(out, self._v(), attr)


# ---- text blocks ----
def new_text(name):
    base, i = name, 1
    while name in S.texts: name = f'{base}.{i:03d}'; i += 1
    t = S.texts[name] = free('Text', S.doc, _n=name, _t=''); return t


@impl('Text')
class Text:
    @property
    def name(self): return self._n
    @name.setter
    def name(self, v): S.texts.pop(self._n, None); self._n = v; S.texts[v] = self
    def from_string(self, text): self._t = text
    def as_string(self): return self._t
    def write(self, text): self._t += text
    def clear(self): self._t = ''
    lines = property(lambda self: [free('TextLine', self._doc, _body=l) for l in self._t.split('\n')]); filepath = ''; is_dirty = is_modified = False; is_in_memory = True; users = 1
    def as_module(self):
        """Runs the block as a module, as Blender does for registered scripts."""
        import types as T
        m = T.ModuleType(self._n.rsplit('.', 1)[0]); m.__file__ = self._n; exec(compile(self._t, self._n, 'exec'), m.__dict__); return m
    use_fake_user = True
@impl('TextLine')
class TextLine: body = property(lambda self: self._body)


# ---- animation data (the rest is in _anim.py) ----
from . import _anim, _scene, _blenddata, _sim  # noqa: E402  (they register their own types)
DEPSGRAPH = _scene.depsgraph
