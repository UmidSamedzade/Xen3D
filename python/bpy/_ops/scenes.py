"""scene.*: scenes of the file and view layers."""
from .base import *
from .._layers import copy_scene, data_of, view_layer, make_current


@op('scene.new')
def _(type='NEW'):
    from .._scene import WINDOW
    if type not in ('NEW', 'EMPTY', 'LINK_COPY', 'FULL_COPY'): raise RuntimeError(f'not supported by Xen3D: scene.new type {type}')
    new = copy_scene(S.scene(), type, 'Scene' if type == 'NEW' else None); WINDOW.scene = new
@op('scene.delete')
def _():
    all_ = _data().scenes
    if len(all_) < 2: return NO
    all_.remove(S.scene())
@op('scene.view_layer_add')
def _(type='NEW'):
    d = data_of(); src = next(x for x in d['layers'] if x['name'] == d['active']); name = view_layer().name; head, _u, tail = name.rpartition('_'); base = head if head and tail.isdigit() else name; n, i = f'{base}_001', 1
    while n in S.scene().view_layers.keys(): i += 1; n = f'{base}_{i:03d}'
    v = S.scene().view_layers.new(n)
    if type == 'COPY':
        from .._layers import change
        change(v.name, None, exclude=list(src['exclude']), holdout=list(src['holdout']), indirect=list(src['indirect']), override=src['override'])
    elif type == 'EMPTY':
        from .._layers import change
        change(v.name, None, exclude=[c.name for c in S.scene().collection.children])
    make_current(v)
@op('scene.view_layer_remove')
def _():
    l = S.scene().view_layers
    if len(l) < 2: return NO
    l.remove(view_layer()); S.touch()
