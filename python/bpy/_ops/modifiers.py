from .base import *


# ---- modifiers ----
@op('object.modifier_add', 'ACTIVE')
def _(type='SUBSURF', use_selected_objects=False): _active().modifiers.new(type.replace('_', ' ').title(), type)
@op('object.modifier_remove', 'ACTIVE')
def _(modifier='', **k): o = _active(); o.modifiers.remove(o.modifiers[modifier])
@op('object.modifier_apply', 'ACTIVE')
def _(modifier='', all_keyframes=False, merge_customdata=True, report=False, single_user=False, use_selected_objects=False):
    if S.mode == 'EDIT': raise RuntimeError('Error: Modifiers cannot be applied in edit mode')
    o = _active(); m = o.modifiers.get(modifier)
    if m is None: return NO
    if o.data.users > 1:
        if not single_user: raise RuntimeError('Error: Modifiers cannot be applied to multi-user data')
        o.data = o.data.copy()
    if o.type == 'MESH' and o.data.shape_keys is not None and m.type not in ('ARMATURE',): raise RuntimeError(f"Error: Modifier cannot be applied to a mesh with shape keys")
    if o.type == 'MESH' and not m.show_viewport: raise RuntimeError('Error: Modifier is disabled, skipping apply')
    if X.modifier_names(o)[0][0] != modifier: print("Info: Applied modifier was not first, result may not be as expected")
    from .._rna import forget
    X.apply_modifier(S.doc, o._h, modifier); forget(o, ('mod', modifier)); S.touch()
@op('object.modifier_move_to_index', 'ACTIVE')
def _(modifier='', index=0, **k): o = _active(); o.modifiers.move(o.modifiers.find(modifier), index)
@op('object.surfacedeform_bind', 'ACTIVE')
def _(modifier=''):
    """Binds, or lets go of what was bound."""
    o = _active(); m = X.Struct(S.doc, o._h, ('mod', modifier))
    if m._get('is_bound'): m._set('is_bound', False); [m._unset(k) for k in ('bind_rest', 'bind_target')]
    else: X.bind_modifier(S.doc, o._h, modifier)
    S.touch()
@op('object.correctivesmooth_bind', 'ACTIVE')
def _(modifier=''): X.bind_modifier(S.doc, _active()._h, modifier); S.touch()


# ---- vertex groups ----
@op('object.vertex_group_add', 'ACTIVE')
def _(): _active().vertex_groups.new(name='Group')
@op('object.vertex_group_remove', 'ACTIVE')
def _(all=False, all_unlocked=False): g = _active().vertex_groups; g.clear() if all else g.remove(g.active)
def _weights(f):
    m = _active().data; w = X.weights_array(m); X.set_weights(m, X.group_names(m), f(w)); S.touch()
@op('object.vertex_group_normalize_all', 'ACTIVE')
def _(**k): _weights(lambda w: w / np.where(w.sum(1, keepdims=True) > 0, w.sum(1, keepdims=True), 1))
@op('object.vertex_group_clean', 'ACTIVE')
def _(group_select_mode='ACTIVE', limit=0.0, keep_single=False):
    def f(w): i = _active().vertex_groups.active_index; k = w <= limit; k = k if group_select_mode == 'ALL' else k & (np.arange(w.shape[1]) == i); return np.where(k, 0, w)
    _weights(f)
@op('object.vertex_group_limit_total', 'ACTIVE')
def _(group_select_mode='ALL', limit=4): _weights(lambda w: w if w.shape[1] <= limit else np.where(w < np.sort(w, 1)[:, [-limit]], 0, w))
