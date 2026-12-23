"""Operators named anim.*: keys on what is selected, keying sets, channels, actions and their slots."""
from .base import *
from .. import _anim
from .._rna import sub
from .keys import raw, curves, owners, clash, emptied, C_
from .._nla import built_in, key_set


# ---- keys on what is selected ----
def _S(): from .._scene import context; return context.scene
def _set(type):
    s = _S(); k = s.keying_sets_all; made = {x.bl_idname: x for x in built_in()}
    if type in ('', 'DEFAULT'): return k.active or made['LocRotScale']
    x = made.get(type) or k.get(type)
    if x is None: raise TypeError(f'Converting py args to operator properties: enum "{type}" not found in the keying sets')
    return x
def _insert(type, delete=False):
    ks = _set(type); n = key_set(ks, S.doc.frame, delete); S.touch()
    if not n: clash(f"Keying Set '{ks.bl_label}' - could not find any animatable properties") if not delete else clash(f"Keying Set '{ks.bl_label}' - no keyframes removed")
@op('anim.keyframe_insert')
def _(type='DEFAULT'): _insert(type)
@op('anim.keyframe_insert_by_name')
def _(type=''): _insert(type)
@op('anim.keyframe_insert_menu')
def _(type='DEFAULT', always_prompt=False): _insert(type)
@op('anim.keyframe_delete')
def _(type='DEFAULT'): _insert(type, True)
@op('anim.keyframe_delete_by_name')
def _(type=''): _insert(type, True)
def _own():
    """Curves of the selected objects, in pose mode of the selected bones."""
    from .._rigs import bone_of
    pose = S.mode == 'POSE'; out = []
    for o in _sel():
        a = o.animation_data
        if a is None or a.action is None or a.action_slot is None: continue
        s = {b.name for b in o.pose.bones if b.select} if pose and o.type == 'ARMATURE' else None
        out.append((o, [f for f in a.action_curves() if s is None or bone_of(f.data_path)[0] in s]))
    return out
@op('anim.keyframe_delete_v3d')
def _(confirm=True):
    n = 0; t = S.doc.frame
    for o, l in _own():
        for f in reversed(l):
            k = X.curve_keys(f); r = [x for x in k if abs(x[0][0] - t) > .01]
            if len(r) == len(k): continue
            n += 1; X.curve_keys(f, r); r or _drop_curve(f)
    S.touch()
    if not n: return NO
@op('anim.keyframe_clear_v3d')
def _(confirm=True):
    for o, l in _own(): [_drop_curve(f) for f in reversed(l)]
    S.touch()
def _drop_curve(f):
    slot = X.curve_list(f._a)[X.place_of(f)[1]][3]
    for b in f._a.layers[0].strips[0].channelbags:
        if b.slot.identifier == slot: b.fcurves.remove(f); return


# ---- keying sets ----
@op('anim.keying_set_add')
def _(): _S().keying_sets.new()
@op('anim.keying_set_remove')
def _():
    k = _S().keying_sets
    if k.active is None or k.active_index < 0: clash('No active Keying Set to remove')
    k.remove_active()
@op('anim.keying_set_path_add')
def _():
    k = _S().keying_sets.active
    if k is None: clash('No active Keying Set to add empty path to')
    k.paths.add(None, '')
@op('anim.keying_set_path_remove')
def _():
    k = _S().keying_sets.active
    if k is None or k.paths.active is None: clash('No active Keying Set path to remove')
    k.paths.remove(k.paths.active)
@op('anim.keying_set_active_set')
def _(type='DEFAULT'):
    k = _S().keying_sets_all; x = None if type == 'DEFAULT' else _set(type); k.active = x


# ---- channels ----
def _picked(): return [q for q in raw(False) if q[0].select]
@op('anim.channels_select_all')
def _(action='TOGGLE'):
    l = [q[0] for q in raw(False)]
    if action == 'TOGGLE': action = 'DESELECT' if any(f.select for f in l) else 'SELECT'
    for f in l: f.select = not f.select if action == 'INVERT' else action == 'SELECT'
@op('anim.channels_delete')
def _():
    l = _picked()
    if not l: return NO
    [_drop_curve(q[0]) for q in reversed(l)]; S.touch()
@op('anim.channels_clean_empty')
def _():
    for o in owners():
        a = getattr(o, 'animation_data', None)
        if a is not None and a.action is None and not len(a.nla_tracks) and not len(a.drivers): o.animation_data_clear()
    S.touch()
@op('anim.channels_fcurves_enable')
def _(): return DONE
@op('anim.channels_group')
def _(name='New Group'):
    l = _picked()
    if not l: return NO
    for a in {id(q[0]._a): q[0]._a for q in l}.values():
        m = [q[0] for q in l if q[0]._a is a]; have = {c[2] for c in X.curve_list(a)}; n = name
        i = 1
        while n in have: n = f'{name}.{i:03d}'; i += 1
        for f in m: f._set('group', n)
@op('anim.channels_ungroup')
def _():
    for q in _picked(): q[0]._set('group', '')
@op('anim.channels_move')
def _(direction='DOWN'):
    n = 0
    for a in {id(q[0]._a): q[0]._a for q in _picked()}.values():
        l = X.curve_list(a); sel = [X.place_of(q[0])[1] for q in _picked() if q[0]._a is a]; order = list(range(len(l))); slots = {l[i][3] for i in sel}
        for s in slots:
            at = [i for i in range(len(l)) if l[i][3] == s]; mine = [i for i in at if i in sel]; rest = [i for i in at if i not in sel]
            if direction == 'TOP': new = mine + rest
            elif direction == 'BOTTOM': new = rest + mine
            else:
                new = list(at); step = range(1, len(new)) if direction == 'UP' else range(len(new) - 2, -1, -1); d = -1 if direction == 'UP' else 1
                for k in step:
                    if new[k] in sel and new[k + d] not in sel: new[k], new[k + d] = new[k + d], new[k]
            for p, i in zip(at, new): order[p] = i
        if order != list(range(len(l))): X.curves_order(a, order); n += 1; _anim.forget(a, ('fc',)); _anim.forget(a, ('kp',)); _anim.forget(a, ('fmod', 'fc')); _anim.forget(a, ('fpoint', 'fc'))
    S.touch(); return DONE if n else NO
def _setting(mode, type):
    k = {'PROTECT': 'lock', 'MUTE': 'mute'}[type]; l = [q[0] for q in _picked_all()]
    if not l: return NO
    if mode == 'TOGGLE': mode = 'DISABLE' if any(getattr(f, k) for f in l) else 'ENABLE'
    for f in l: setattr(f, k, not getattr(f, k) if mode == 'INVERT' else mode == 'ENABLE')
    S.touch()
def _picked_all():
    """Selected curves, locked ones too."""
    out = []
    for o in owners():
        a = getattr(o, 'animation_data', None)
        if a is not None and a.action is not None and a.action_slot is not None: out += [(f, o) for f in a.action_curves() if f.select]
    return out
@op('anim.channels_setting_toggle')
def _(mode='TOGGLE', type='PROTECT'): return _setting(mode, type)
@op('anim.channels_setting_enable')
def _(mode='ENABLE', type='PROTECT'): return _setting(mode, type)
@op('anim.channels_setting_disable')
def _(mode='DISABLE', type='PROTECT'): return _setting(mode, type)
@op('anim.channels_editable_toggle')
def _(mode='TOGGLE', type='PROTECT'): return _setting(mode, type)
@op('anim.channel_select_keys')
def _(extend=False):
    for c in curves(False):
        if c.fc.select: c.k = [[*k[:7], 7, *k[8:]] for k in c.k]; c.save(False)
        elif not extend: c.k = [[*k[:7], 0, *k[8:]] for k in c.k]; c.save(False)
@op('anim.channels_bake')
def _(range=(0, 0), use_scene_range=True, step=1.0, remove_outside_range=False, interpolation_type='BEZIER', bake_modifiers=True):
    s = _S(); a, b = (s.frame_start, s.frame_end) if use_scene_range else range
    if b < a: clash('Invalid Range')
    for f, *_ in _picked(): f.bake(start=a, end=b, step=step, remove='OUT_RANGE' if remove_outside_range else 'IN_RANGE') if bake_modifiers or not len(f.modifiers) else _bake_raw(f, a, b, step, remove_outside_range)
    for f, *_ in _picked(): X.curve_keys(f, [(*k[:3], {'LIN': 'LINEAR', 'CONST': 'CONSTANT'}.get(interpolation_type, interpolation_type), *k[4:]) if a - .01 <= k[0][0] <= b + .01 else k for k in X.curve_keys(f)])
    if bake_modifiers:
        for f, *_ in _picked(): [f.modifiers.remove(m) for m in list(f.modifiers)]
    S.touch()
def _bake_raw(f, a, b, step, only):
    t = [a + i * step for i in np.arange(int((b - a) / step + 1e-6) + 1).tolist()]; v = X.curve_sample(f, t, True); old = [k for k in X.curve_keys(f) if not only and not a - .01 <= k[0][0] <= b + .01]; X.curve_keys(f, old + [_anim.plain_key(x, y) for x, y in zip(t, v)])


# ---- time ----
@op('anim.change_frame')
def _(frame=0.0, snap=False, **_kw): frame = math.floor(frame + .5) if snap else frame; _S().frame_set(math.floor(frame), subframe=frame % 1)
@op('anim.start_frame_set')
def _(): s = _S(); s.frame_start = s.frame_current
@op('anim.end_frame_set')
def _(): s = _S(); s.frame_end = s.frame_current
@op('anim.scene_range_frame')
def _(): return DONE
@op('anim.previewrange_set')
def _(xmin=0, xmax=0, **_kw): s = _S(); s.use_preview_range = True; s.frame_preview_start = xmin; s.frame_preview_end = max(xmin, xmax)
@op('anim.previewrange_clear')
def _(): s = _S(); s.use_preview_range = False; s.frame_preview_start = s.frame_preview_end = 0


# ---- actions and slots ----
@op('anim.clear_useless_actions')
def _(only_unused=True):
    for a in list(_data().actions):
        if not X.curve_list(a) and (not only_unused or a.users == 0): _data().actions.remove(a)
    S.touch()
@op('anim.replace_action')
def _(old_session_uid=0, new_session_uid=0):
    d = {a.session_uid: a for a in _data().actions}; a, b = d.get(old_session_uid), d.get(new_session_uid)
    if a is None or b is None: clash('Could not find the actions by their session uid')
    _replace(a, b)
@op('anim.replace_action_new')
def _(old_session_uid=0):
    a = next((a for a in _data().actions if a.session_uid == old_session_uid), None)
    if a is None: clash('Could not find the action by its session uid')
    _replace(a, _data().actions.new(a.name))
def _replace(a, b):
    for o in _blocks():
        d = o.animation_data
        if d.action == a: s = d.last_slot_identifier; d.action = b; n = b.slots.get(s); d.action_slot = n if n is not None else d.action_slot
    S.touch()
def _blocks(): return [x for c in ('objects', 'meshes', 'curves', 'armatures', 'cameras', 'lights', 'materials', 'worlds', 'node_groups', 'scenes', 'lattices', 'metaballs', 'speakers', 'textures', 'shape_keys', 'particles') for x in getattr(_data(), c, ()) if getattr(x, 'animation_data', None) is not None]
@op('anim.slot_unassign_from_id')
def _():
    from .._scene import context
    a = getattr(context, 'animated_id', None) or _active(); d = a.animation_data if a is not None else None
    if d is None or d.action_slot is None: clash('No slot assigned')
    d.action_slot = None; S.touch()
@op('anim.slot_new_for_id')
def _():
    from .._scene import context
    a = getattr(context, 'animated_id', None) or _active(); d = a.animation_data if a is not None else None
    if d is None or d.action is None: clash('Set an action first')
    d.action_slot = d.action.slots.new(_anim.id_type(a), a.name)
@op('anim.slot_unassign_from_nla_strip')
def _():
    from .nla import animated, strips
    for o in animated():
        for s in strips(o, lambda s: s.active): s.action_slot = None
    S.touch()
@op('anim.slot_unassign_from_constraint')
def _():
    from .._scene import context
    c = getattr(context, 'constraint', None)
    if c is None or c.type != 'ACTION': clash('No Action constraint in the context')
    c.action_slot = None; S.touch()
def _split_slot(a, ident):
    """The curves of a slot in an action of their own."""
    n = a.copy(); n._set_slots([s for s in n._slots() if s == ident]); X.curves_keep(n, ident); X.curves_drop(a, ident); a._set_slots([s for s in a._slots() if s != ident]); return n
@op('anim.separate_slots', 'ACTIVE')
def _():
    o = _active(); a = o.animation_data.action if o.animation_data else None
    if a is None: clash('Active object has no action')
    names = a._slots(); users = _blocks()
    for ident in names[1:]:
        u = [x for x in users if x.animation_data.action == a and x.animation_data.last_slot_identifier == ident]; n = _split_slot(a, ident); n.name = ident[2:]
        for x in u: x.animation_data.action = n; x.animation_data.action_slot = n.slots[0]
    S.touch()
@op('anim.merge_animation', 'ACTIVE')
def _():
    """The selected objects' curves move into the active object's action, each in a slot of its own."""
    o = _active(); d = o.animation_data
    if d is None or d.action is None: clash('Active object has no action')
    n = 0
    for x in _sel():
        q = x.animation_data
        if x == o or q is None or q.action is None or q.action == d.action or q.action_slot is None: continue
        old = q.action; ident = q.action_slot.identifier; s = d.action.slots.new(_anim.id_type(x), x.name); X.curves_move(old, ident, d.action, s.identifier); old._set_slots([k for k in old._slots() if k != ident]); q.action = d.action; q.action_slot = d.action.slots.get(s.identifier); n += 1
    S.touch()
    if not n: clash('No action to merge')
@op('anim.update_animated_transform_constraints')
def _(use_convert_to_radians=True): return NO  # only files from before 2.8 have such curves
@op('anim.version_bone_hide_property')
def _(): return NO  # only files from before 5.0
for _n in ('channels_click', 'channels_collapse', 'channels_expand', 'channels_select_box', 'channels_select_filter', 'channels_view_selected', 'channel_view_pick', 'channels_rename', 'view_curve_in_graph_editor'): op('anim.' + _n)(lambda **_kw: NO)  # these only change what a window shows
