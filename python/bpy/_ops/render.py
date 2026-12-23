from .base import *
from .._layers import render_doc


# ---- rendering ----
def _picture(path, rgba, lin):
    s = S.scene().render.image_settings; f = s.file_format; os.makedirs(os.path.dirname(path) or '.', exist_ok=True)
    if f == 'OPEN_EXR_MULTILAYER' and X.write_multilayer(S.doc, path, int(s.color_depth), s.exr_codec, bool(s._get('use_exr_interleave'))): return
    deep = f in ('PNG', 'TIFF') and s.color_depth == '16'
    if deep or f in ('OPEN_EXR', 'OPEN_EXR_MULTILAYER', 'HDR'): X.write_float_picture(S.doc, path, lin, f if f != 'OPEN_EXR_MULTILAYER' else 'OPEN_EXR', s.color_mode, int(s.color_depth), s.exr_codec)
    elif f == 'FFMPEG': raise RuntimeError('not supported by Xen3D: rendering to video; render PNG frames')
    else: X.write_picture(path, rgba, f, s.color_mode, s.quality)
@op('render.render')
def _(animation=False, write_still=False, frame_start=0, frame_end=0, scene='', layer='', **k):
    if scene and scene != S.scene().name:
        old = S.doc.current_scene(); target = _data().scenes.get(scene)
        if target is None: raise RuntimeError(f"Error: Scene '{scene}' not found")
        S.activate(target._scene)
        try: return _impl['render.render'](animation=animation, write_still=write_still, frame_start=frame_start, frame_end=frame_end, layer=layer, **k)
        finally: S.activate(old)
    from .. import app, path as P
    sc = S.scene(); h = app.handlers
    if sc.camera is None: raise RuntimeError('Error: Cannot render, no camera')
    def one(p):
        h._run('render_pre', sc); t = time.perf_counter(); lin, px = _cropped(sc, *_draw(sc)); _result(lin); h._run('render_post', sc)
        if p: _picture(p, px, lin); h._run('render_write', sc); print(f"Saved: '{p}'")
        print(f'Time: {time.perf_counter() - t:.2f}s'); h._run('render_complete', sc)
    h._run('render_init', sc)
    if animation:
        f0 = sc.frame_current
        for f in range(frame_start or sc.frame_start, (frame_end or sc.frame_end) + 1, sc.frame_step): sc.frame_set(f); one(sc.render.frame_path(frame=f))
        sc.frame_set(f0); return DONE
    S.touch(); p = P.abspath(sc.render.filepath) if write_still else None
    if p and sc.render.use_file_extension and not p.lower().endswith(sc.render.file_extension) and not (sc.render.file_extension == '.jpg' and p.lower().endswith('.jpeg')): p += sc.render.file_extension
    one(p)
def _say(text):
    if text not in _said: _said.add(text); print(f'xen3d: {text}', file=sys.stderr)
_said = set()
def _draw(sc):
    """(linear, display) pictures by the scene's engine: path traced for Cycles, quicker ones for the other two."""
    e = sc.render.engine
    if e == 'BLENDER_EEVEE':
        n = min(sc.eevee.taa_render_samples, 64); _say(f'EEVEE is stood in for by the path tracer with {n} samples'); return X.render(render_doc(), n, None, None, True)
    if e != 'BLENDER_WORKBENCH': return X.render(render_doc())
    s = sc.display.shading; r = sc.render; k = r.resolution_percentage / 100; w, h = max(int(r.resolution_x * k), 1), max(int(r.resolution_y * k), 1); _say('Workbench is stood in for by the raster preview')
    style = 'wire' if s.type == 'WIREFRAME' else 'albedo' if s.light == 'FLAT' else 'clay' if s.light == 'MATCAP' else 'material' if s.color_type in ('MATERIAL', 'TEXTURE') else 'solid'
    doc = render_doc()
    if style == 'material' and s.color_type == 'MATERIAL':  # Workbench shows the viewport colour, not what the nodes say
        doc = doc.snapshot()
        for m in doc.list('Material'):
            t = wrap(doc, m).node_tree
            if t: t.nodes.clear()
    px = X.preview(doc, [{}], {'width': w, 'height': h, 'style': style, 'render': True, 'cavity': float(s.show_cavity), 'xray': s.xray_alpha if s.show_xray else 0.0, 'background': 'transparent' if r.film_transparent else [.05, .05, .05]})[0]
    from .._data import _to_linear
    lin = _to_linear(px.reshape(-1, 4) / 255).reshape(h, w, 4); lin[..., :3] *= lin[..., 3:]; return lin.astype('f4'), px
def _cropped(sc, *pictures):
    """With a border and `use_crop_to_border` the picture is the border's part only; without, the rest stays empty."""
    r = sc.render
    if not (r.use_border and r.use_crop_to_border): return pictures
    h, w = pictures[0].shape[:2]; f = lambda v, n: int(min(max(v, 0), 1) * n + 1e-5); x0, x1, y0, y1 = f(r.border_min_x, w), f(r.border_max_x, w), f(r.border_min_y, h), f(r.border_max_y, h)
    return pictures if x0 >= x1 or y0 >= y1 else tuple(np.ascontiguousarray(p[y0:y1, x0:x1]) for p in pictures)
def _result(lin):
    """The last picture stays readable as bpy.data.images['Render Result']."""
    d = _data().images; i = d.get('Render Result'); h, w = lin.shape[:2]
    if i is None or tuple(i.size) != (w, h):
        if i is not None: _drop(i)
        i = d.new('Render Result', w, h, alpha=True, float_buffer=True); i.alpha_mode = 'PREMUL'
    X.image_set_pixels(S.doc, i._h, lin)
@op('object.bake', 'ACTIVE')
def _(**k): return _bake(**k)
def _bake(type='COMBINED', pass_filter=None, save_mode='INTERNAL', target='IMAGE_TEXTURES', filepath='', width=512, height=512, uv_layer='', use_automatic_name=False, use_split_materials=False, cage_object='', **k):
    """Bakes into the active image node of the active object's materials."""
    from .bake_targets import vertex_colors
    b = S.scene().render.bake; o = _active()
    if 'target' not in k and target == 'IMAGE_TEXTURES': target = b.target
    if o.type != 'MESH': raise RuntimeError(f'Error: Object "{o.name}" is not a mesh')
    names = {'use_selected_to_active', 'cage_extrusion', 'max_ray_distance', 'use_cage', 'use_clear', 'margin', 'margin_type', 'normal_space', 'normal_r', 'normal_g', 'normal_b'}; old = {n: b._get(n) for n in names | {'use_pass_direct', 'use_pass_indirect', 'use_pass_color', 'use_pass_emit', 'use_pass_diffuse', 'use_pass_glossy', 'use_pass_transmission', 'cage_object'}}
    try:
        for n in names & k.keys(): b._set(n, k[n])
        if cage_object: b._set('cage_object', _data().objects[cage_object])
        if pass_filter is not None:
            for p in ('DIRECT', 'INDIRECT', 'COLOR', 'EMIT', 'DIFFUSE', 'GLOSSY', 'TRANSMISSION'): b._set('use_pass_' + p.lower(), p in pass_filter)
        sources = [x._h for x in _sel() if x != o and x.type == 'MESH'] if b.use_selected_to_active else []
        if b.use_selected_to_active and not sources: raise RuntimeError('Error: No valid selected objects')
        if target == 'VERTEX_COLORS': S.touch(); vertex_colors(o, type, sources, b); return
        images = {}
        for s in o.material_slots:
            if s.material is None: continue
            n = s.material.node_tree.nodes.active if s.material.node_tree else None; i = getattr(n, 'image', None) if n is not None else None
            if i is None: raise RuntimeError(f'Error: No active image found in material "{s.material.name}" ({s._i}) for object "{o.name}"')
            images.setdefault(i, set()).add(s._i)
        if not images: raise RuntimeError(f'Error: No active image found, add a material or bake to an external file')
        for img, slots in images.items(): _bake_into(o, type, sources, img, slots if len(images) > 1 else None, uv_layer, b.use_clear)
    finally:
        for n, v in old.items(): b._set(n, wrap(S.doc, v.h) if isinstance(v, X.Handle) else v)
def _bake_into(o, type, sources, img, slots, uv_layer, clear):
    """One image; `slots`: only the faces of these material slots."""
    from .bake_targets import only_faces
    S.touch(); w, h = img.size; data = img.colorspace_settings.is_data or img.is_float; doc = S.doc
    if slots is not None:
        idx = np.empty(len(o.data.polygons), 'i4'); o.data.polygons.foreach_get('material_index', idx); keep = np.isin(np.clip(idx, 0, max(len(o.material_slots) - 1, 0)), sorted(slots))
        if not keep.any(): return
        doc = only_faces(o, keep, uv_layer)
    lin = None if clear else np.array(img.pixels[:], 'f4')
    if lin is not None and not data: from .._data import _to_linear; lin = _to_linear(lin)
    px, _covered, (texels, covered, missed, over) = X.bake(doc, type, o._h, sources, w, h, lin, uv_layer); px = px.ravel()
    if not data: from .._data import _to_srgb; px = _to_srgb(px)
    img.pixels.foreach_set(px)
    if texels == 0: raise RuntimeError(f'Error: nothing was baked: the UV map of "{o.name}" covers no texel')
