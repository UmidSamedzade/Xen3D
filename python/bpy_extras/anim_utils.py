"""`bpy_extras.anim_utils`."""
def action_get_channelbag_for_slot(action, slot):
    """The curves of one slot of an action, or None."""
    if action is None or slot is None: return None
    for layer in action.layers:
        for strip in layer.strips:
            b = strip.channelbag(slot)
            if b is not None: return b
    return None
def action_ensure_channelbag_for_slot(action, slot):
    l = action.layers[0] if len(action.layers) else action.layers.new('Layer'); return l.strips[0].channelbag(slot, ensure=True)
def action_get_first_suitable_slot(action, id_type): return next((s for s in action.slots if s.target_id_type in (id_type, 'UNSPECIFIED')), None)
def animdata_get_channelbag_for_assigned_slot(anim_data): return action_get_channelbag_for_slot(anim_data.action, anim_data.action_slot)
class BakeOptions:
    """What `bake_action` takes down, and what it clears afterwards."""
    __slots__ = _names = ('only_selected', 'do_pose', 'do_object', 'do_visual_keying', 'do_constraint_clear', 'do_parents_clear', 'do_clean', 'do_location', 'do_rotation', 'do_scale', 'do_bbone', 'do_custom_props')
    def __init__(self, *a, **kw):
        if len(a) + len(kw) != len(self._names) or set(self._names[:len(a)]) & set(kw) or set(kw) - set(self._names): raise TypeError(f'BakeOptions needs exactly: {", ".join(self._names)}')
        for k, v in {**dict(zip(self._names, a)), **kw}.items(): setattr(self, k, v)
def bake_action(obj, *, action, frames, bake_options):
    """Bakes one object's motion; a new action when `action` is None. Gives the action."""
    return bake_action_objects([(obj, action)], frames=frames, bake_options=bake_options)[0]
def bake_action_objects(object_action_pairs, *, frames, bake_options):
    from bpy._bake import bake
    q = bake_options; p = list(object_action_pairs); r = []
    if not (q.do_pose or q.do_object): return []
    c = {n for n, on in (('LOCATION', q.do_location), ('ROTATION', q.do_rotation), ('SCALE', q.do_scale), ('BBONE', q.do_bbone), ('PROPS', q.do_custom_props)) if on}
    r = bake([o for o, _ in p], frames, pose=q.do_pose, obj=q.do_object, only_selected=q.only_selected, visual=q.do_visual_keying, clear_constraints=q.do_constraint_clear, clear_parents=q.do_parents_clear, clean=q.do_clean, channels=c, actions=[a for _, a in p])
    return r or [None] * len(p)
