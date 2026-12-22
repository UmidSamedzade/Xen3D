from .base import *
from .objects import _pick


# ---- poses ----
def _posed(selected=True): o = _active(); return [b for b in o.pose.bones if not selected or b.bone.select]
@op('pose.select_all', 'POSE')
def _(action='TOGGLE'): b = _posed(False); n = [x.name for x in b]; new = _pick(action, [x.name for x in b if x.bone.select], n); [setattr(x.bone, 'select', x.name in new) for x in b]
@op('armature.select_all', 'EDIT_ARM')
def _(action='TOGGLE'): b = list(_active().data.edit_bones); n = [x.name for x in b]; new = _pick(action, [x.name for x in b if x.select], n); [setattr(x, 'select', x.name in new) for x in b]
@op('pose.loc_clear', 'POSE')
def _(): [setattr(b, 'location', (0, 0, 0)) for b in _posed()]; S.touch()
@op('pose.scale_clear', 'POSE')
def _(): [setattr(b, 'scale', (1, 1, 1)) for b in _posed()]; S.touch()
@op('pose.rot_clear', 'POSE')
def _():
    for b in _posed(): b.rotation_euler = (0, 0, 0); b.rotation_quaternion = (1, 0, 0, 0); b.rotation_axis_angle = (0, 0, 1, 0)
    S.touch()
@op('pose.transforms_clear', 'POSE')
def _(): [_impl['pose.' + k + '_clear']() for k in ('loc', 'rot', 'scale')]
@op('pose.armature_apply', 'POSE')
def _(selected=False):
    """The pose becomes the rest pose."""
    o = _active(); a = o.data; S.touch(); keep = {b.name: (b.matrix.copy(), b.length) for b in o.pose.bones if not selected or b.bone.select}
    if selected and len(keep) != len(o.pose.bones): raise RuntimeError('not supported by Xen3D: pose.armature_apply(selected=True) with only some bones selected')
    old = {b.name: b.length for b in a.bones}
    for n, (m, _l) in keep.items():
        s = X.Struct(S.doc, a._h, ('bone', n)); l = old[n] * m.to_scale()[1]; h = m.to_translation(); r = m.to_3x3().normalized().to_4x4(); s._set('head', list(h)); s._set('tail', list(h + r.to_3x3() @ Vector((0, l, 0)))); s._set('roll', X.roll_from_matrix(r))
    for b in o.pose.bones: b.matrix_basis = Matrix()
    S.touch()
