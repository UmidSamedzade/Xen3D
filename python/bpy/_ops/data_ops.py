"""Operators on data rather than objects: material.*, geometry.* attributes, image.*, text.*, wm.context_* and wm.properties_*."""
from .base import *


def _context(name): return getattr(_ctx(), name, None)
def _need(name, op):
    v = _context(name)
    if v is None: raise RuntimeError(f'Operator bpy.ops.{op}.poll() failed, context is incorrect (no {name}; give one with context.temp_override)')
    return v


# ---- materials ----
@op('material.new')
def _():
    """Like the button beside a material slot: a copy of the material in context, else a new one; nothing is assigned without a button."""
    from .._scene import Context
    m = Context._over.get('material')
    if m is None: _data().materials.new('Material').use_nodes = True
    else: m.copy()


# ---- attributes ----
def _mesh_data():
    o = _active()
    if o.type != 'MESH': raise RuntimeError(f'not supported by Xen3D: attributes of {o.type.lower()} objects through operators; use data.attributes')
    return o.data
@op('geometry.attribute_add', 'ACTIVE')
def _(name='', domain='POINT', data_type='FLOAT'):
    m = _mesh_data(); m.attributes.active = m.attributes.new(name or 'Attribute', data_type, domain); S.touch()
@op('geometry.attribute_remove', 'ACTIVE')
def _():
    m = _mesh_data(); a = m.attributes.active
    if a is None: return NO
    if a.name == 'position' or a.name.startswith('.'): raise RuntimeError(f"Error: Attribute '{a.name}' is required and cannot be removed")
    m.attributes.remove(a); S.touch()
def _values(a):
    w = {'FLOAT_VECTOR': (3, 'vector'), 'FLOAT2': (2, 'vector'), 'FLOAT_COLOR': (4, 'color'), 'BYTE_COLOR': (4, 'color'), 'QUATERNION': (4, 'value')}.get(a.data_type, (1, 'value'))
    v = np.zeros(len(a.data) * w[0], 'f8' if w[0] > 1 else {'INT': 'i4', 'INT8': 'i4', 'BOOLEAN': bool}.get(a.data_type, 'f8')); a.data.foreach_get(w[1], v)
    return v.reshape(len(a.data), w[0]).astype('f8'), w[1]
def _to_domain(m, v, old, new):
    """Values moved to another domain: the mean of the elements around each one."""
    if old == new: return v
    counts = {'POINT': len(m.vertices), 'EDGE': len(m.edges), 'FACE': len(m.polygons), 'CORNER': len(m.loops)}
    cv = X.mesh_array(m, 'l.vertex_index').astype('i8'); ce = X.mesh_array(m, 'l.edge_index').astype('i8'); total = X.mesh_array(m, 'p.loop_total').astype('i8'); cf = np.repeat(np.arange(len(total)), total)
    ev = X.mesh_array(m, 'e.vertices').reshape(-1, 2).astype('i8')
    corner = {'CORNER': None, 'POINT': cv, 'EDGE': ce, 'FACE': cf}
    def mean(index, values, n):
        out = np.stack([np.bincount(index, values[:, k], n) for k in range(values.shape[1])], 1); c = np.bincount(index, minlength=n); return out / np.maximum(c, 1)[:, None]
    if old == 'POINT' and new == 'EDGE': return v[ev].mean(1)
    if old == 'EDGE' and new == 'POINT': return mean(ev.ravel(), np.repeat(v, 2, axis=0), counts['POINT'])
    at_corners = v if old == 'CORNER' else v[corner[old]]
    return at_corners if new == 'CORNER' else mean(corner[new], at_corners, counts[new])
def _convert(m, a, domain, data_type):
    name = a.name; v, _f = _values(a); v = _to_domain(m, v, a.domain, domain)
    width = {'FLOAT_VECTOR': 3, 'FLOAT2': 2, 'FLOAT_COLOR': 4, 'BYTE_COLOR': 4, 'QUATERNION': 4}.get(data_type, 1)
    if v.shape[1] != width:
        if v.shape[1] == 1: v = np.repeat(v, width, 1)
        elif width == 1: v = v[:, :3].mean(1, keepdims=True)
        else: v = np.concatenate([v, np.ones((len(v), 4))], 1)[:, :width]
    colors = m.color_attributes; active = colors.active_color.name if colors.active_color else None
    m.attributes.remove(a); n = m.attributes.new(name, data_type, domain)
    field = {'FLOAT_VECTOR': 'vector', 'FLOAT2': 'vector', 'FLOAT_COLOR': 'color', 'BYTE_COLOR': 'color'}.get(data_type, 'value')
    n.data.foreach_set(field, v.ravel().astype('i4') if data_type in ('INT', 'INT8') else v.ravel() > 0 if data_type == 'BOOLEAN' else v.ravel().astype('f4'))
    if active == name and data_type in ('FLOAT_COLOR', 'BYTE_COLOR'): colors.active_color = n
    return n
@op('geometry.attribute_convert', 'ACTIVE')
def _(mode='GENERIC', domain='POINT', data_type='FLOAT'):
    m = _mesh_data(); a = m.attributes.active
    if a is None: return NO
    if mode == 'VERTEX_GROUP':
        o = _active(); v, _f = _values(a); v = _to_domain(m, v, a.domain, 'POINT')[:, 0]; g = o.vertex_groups.new(name=a.name)
        for i, x in enumerate(v.tolist()): g.add([i], x, 'REPLACE')
        m.attributes.remove(m.attributes[g.name])
    else: m.attributes.active = _convert(m, a, domain, data_type)
    S.touch()
@op('geometry.color_attribute_add', 'ACTIVE')
def _(name='', domain='POINT', data_type='FLOAT_COLOR', color=(0.0, 0.0, 0.0, 1.0)):
    m = _mesh_data(); a = m.color_attributes.new(name or 'Attribute', data_type, domain)
    a.data.foreach_set('color', np.tile(np.array(color, 'f4'), len(a.data))); m.color_attributes.active_color = a; m.attributes.active = a; S.touch()
def _active_color():
    m = _mesh_data(); return m, m.color_attributes.active_color
@op('geometry.color_attribute_remove', 'ACTIVE')
def _():
    m, a = _active_color()
    if a is None: return NO
    i = m.color_attributes.find(a.name); m.attributes.remove(m.attributes[a.name]); names = m.color_attributes.keys()
    X.mesh_active_color(m, names[min(i, len(names) - 1)] if names else ''); S.touch()
@op('geometry.color_attribute_duplicate', 'ACTIVE')
def _():
    m, a = _active_color()
    if a is None: return NO
    v = np.zeros(len(a.data) * 4, 'f4'); a.data.foreach_get('color', v); n = m.color_attributes.new(a.name, a.data_type, a.domain); n.data.foreach_set('color', v); m.color_attributes.active_color = n; S.touch()
@op('geometry.color_attribute_render_set', 'ACTIVE')
def _(name='Color'):
    m = _mesh_data()
    if name not in m.color_attributes.keys(): return NO
    m.color_attributes.render_color_index = m.color_attributes.find(name); S.touch()
@op('geometry.color_attribute_convert', 'ACTIVE')
def _(domain='POINT', data_type='FLOAT_COLOR'):
    m, a = _active_color()
    if a is None: return NO
    X.mesh_active_color(m, _convert(m, a, domain, data_type).name); S.touch()


# ---- images ----
def _pixels(i):
    w, h = i.size; v = np.empty(w * h * 4, 'f4'); i.pixels.foreach_get(v); return v.reshape(h, w, 4)
@op('image.new')
def _(name='Untitled', width=1024, height=1024, color=(0.0, 0.0, 0.0, 1.0), alpha=True, generated_type='BLANK', float=False, use_stereo_3d=False, tiled=False):
    if generated_type != 'BLANK': raise RuntimeError(f'not supported by Xen3D: image.new(generated_type={generated_type!r})')
    i = _data().images.new(name, width, height, alpha=alpha, float_buffer=float, tiled=tiled); i.generated_color = tuple(color) if alpha else (*color[:3], 1.0); S.touch()
@op('image.open')
def _(filepath='', check_existing=False, directory='', files=(), **k):
    paths = [os.path.join(directory, f['name'] if isinstance(f, dict) else f.name) for f in files or ()] or [filepath]
    for p in paths: _data().images.load(p, check_existing=check_existing)
    S.touch()
@op('image.flip')
def _(use_flip_x=False, use_flip_y=False):
    i = _need('edit_image', 'image.flip'); v = _pixels(i)
    if use_flip_x: v = v[:, ::-1]
    if use_flip_y: v = v[::-1]
    i.pixels.foreach_set(np.ascontiguousarray(v).ravel())
@op('image.invert')
def _(invert_r=False, invert_g=False, invert_b=False, invert_a=False):
    i = _need('edit_image', 'image.invert'); v = _pixels(i)
    for c, on in enumerate((invert_r, invert_g, invert_b, invert_a)):
        if on: v[..., c] = 1 - v[..., c]
    i.pixels.foreach_set(v.ravel())
@op('image.resize')
def _(size=(0, 0), all_udims=False):
    i = _need('edit_image', 'image.resize'); w, h = size if all(size) else i.size; i.scale(w, h)
@op('image.save')
def _(): i = _need('edit_image', 'image.save'); i.save()
@op('image.save_as')
def _(filepath='', copy=False, save_as_render=False, **k):
    i = _need('edit_image', 'image.save_as')
    if not filepath: raise RuntimeError('Error: image.save_as needs a filepath')
    if save_as_render: i.save_render(filepath)
    else: i.save(filepath=filepath, save_copy=copy)
@op('image.save_all_modified')
def _():
    for i in _data().images:
        if i.is_dirty and i.filepath and i.source == 'FILE': i.save()
@op('image.reload')
def _(): _need('edit_image', 'image.reload').reload()
@op('image.pack')
def _(): _need('edit_image', 'image.pack').pack()
@op('image.unpack')
def _(method='USE_LOCAL', id=''):
    i = _data().images.get(id) if id else _need('edit_image', 'image.unpack'); i.unpack(method=method)


# ---- text blocks ----
@op('text.new')
def _(): _data().texts.new('Text')
@op('text.open')
def _(filepath='', internal=False, check_existing=False, **k): _data().texts.load(filepath)
@op('text.run_script')
def _(): _need('edit_text', 'text.run_script').as_module()


# ---- wm: values by path from the context ----
def _path(data_path):
    """The owner and the last step of a path from `bpy.context`, or None if something on the way is absent."""
    head, _dot, last = data_path.rpartition('.')
    o = _ctx()
    try:
        for part in (head.split('.') if head else []):
            o = getattr(o, part)
            if o is None: return None
    except AttributeError: return None
    return (o, last) if hasattr(o, last) else None
def _set(data_path, make):
    t = _path(data_path)
    if t is None: return NO
    o, p = t; setattr(o, p, make(getattr(o, p))); S.touch()
def _eval(text):
    import math, mathutils
    return eval(text, {'bpy': __import__('bpy'), 'math': math, 'mathutils': mathutils, **{n: getattr(mathutils, n) for n in ('Vector', 'Matrix', 'Euler', 'Quaternion', 'Color')}})
@op('wm.context_set_value')
def _(data_path='', value=''): return _set(data_path, lambda old: _eval(value))
@op('wm.context_set_boolean')
def _(data_path='', value=True): return _set(data_path, lambda old: value)
@op('wm.context_set_int')
def _(data_path='', value=0, relative=False): return _set(data_path, lambda old: old + value if relative else value)
@op('wm.context_set_float')
def _(data_path='', value=0.0, relative=False): return _set(data_path, lambda old: old + value if relative else value)
@op('wm.context_set_string')
@op('wm.context_set_enum')
def _(data_path='', value=''): return _set(data_path, lambda old: value)
@op('wm.context_set_id')
def _(data_path='', value=''):
    t = _path(data_path)
    if t is None: return NO
    o, p = t; kind = o.bl_rna.properties[p].fixed_type
    name = {'Object': 'objects', 'Mesh': 'meshes', 'Material': 'materials', 'Image': 'images', 'World': 'worlds', 'Action': 'actions', 'Camera': 'cameras', 'Collection': 'collections', 'Scene': 'scenes'}.get(kind.identifier if kind else 'Object', 'objects')
    setattr(o, p, getattr(_data(), name).get(value)); S.touch()
@op('wm.context_toggle')
def _(data_path='', module=''): return _set(data_path, lambda old: not old)
@op('wm.context_scale_float')
def _(data_path='', value=1.0): return _set(data_path, lambda old: old * value)
@op('wm.context_scale_int')
def _(data_path='', value=1.0, always_step=True):
    def f(old):
        new = int(value * old)
        return old + (1 if value > 1 else -1) if always_step and new == old and value != 1 else new
    return _set(data_path, f)
@op('wm.context_toggle_enum')
def _(data_path='', value_1='', value_2=''): return _set(data_path, lambda old: value_2 if old == value_1 else value_1)
@op('wm.context_cycle_int')
def _(data_path='', reverse=False, wrap=False):
    t = _path(data_path)
    if t is None: return NO
    o, p = t; old = getattr(o, p); new = old - 1 if reverse else old + 1; setattr(o, p, new)
    if wrap and getattr(o, p) != new: setattr(o, p, 2147483647 if reverse else -2147483648)
    S.touch()
@op('wm.context_cycle_enum')
def _(data_path='', reverse=False, wrap=False):
    t = _path(data_path)
    if t is None: return NO
    o, p = t; items = [i.identifier for i in o.bl_rna.properties[p].enum_items]; i = items.index(getattr(o, p)) + (-1 if reverse else 1)
    if not 0 <= i < len(items):
        if not wrap: return NO
        i %= len(items)
    setattr(o, p, items[i]); S.touch()
def _owner(data_path):
    t = _path(data_path)
    return None if t is None else getattr(*t)
@op('wm.properties_add')
def _(data_path=''):
    o = _owner(data_path)
    if o is None: return NO
    name, i = 'prop', 1
    while name in o.keys(): name = f'prop{i}'; i += 1
    o[name] = 1.0
@op('wm.properties_remove')
def _(data_path='', property_name=''):
    o = _owner(data_path)
    if o is None or property_name not in o.keys(): return NO
    del o[property_name]
