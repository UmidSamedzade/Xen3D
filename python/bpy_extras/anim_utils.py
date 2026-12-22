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
