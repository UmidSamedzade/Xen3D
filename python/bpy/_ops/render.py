from .base import *
from .._layers import render_doc


# ---- rendering ----
def save(path, lin, s, as_render=True, doc=None):
    """Writes a linear picture as the image settings say, through the scene's view transform unless `as_render` is off."""
    f = s.file_format; os.makedirs(os.path.dirname(path) or '.', exist_ok=True); doc = doc or S.doc
    if f == 'FFMPEG': raise RuntimeError('Error: a single picture cannot be written as a video')
    deep = f in ('PNG', 'TIFF') and s.color_depth == '16'
    if not as_render and f not in ('OPEN_EXR', 'OPEN_EXR_MULTILAYER', 'HDR'): doc = _plain_view(doc)
    if deep or f in ('OPEN_EXR', 'OPEN_EXR_MULTILAYER', 'HDR'): X.write_float_picture(doc, path, lin, f if f != 'OPEN_EXR_MULTILAYER' else 'OPEN_EXR', s.color_mode, int(s.color_depth), s.exr_codec)
    else: X.write_picture(path, X.comp_display(doc, lin), f, s.color_mode, int(s.quality))
def _plain_view(doc):
    from .._scene import settings
    doc = doc.snapshot(); v = settings('ColorManagedViewSettings', X.Struct(doc)); v._set('view_transform', 'Standard'); v._set('look', 'None'); v._set('exposure', 0.0); v._set('gamma', 1.0); return doc
def _picture(path, rgba, lin, own):
    """`own`: the picture is what the renderer made, not the compositor."""
    s = S.scene().render.image_settings; f = s.file_format; os.makedirs(os.path.dirname(path) or '.', exist_ok=True)
    if f == 'OPEN_EXR_MULTILAYER' and own and X.write_multilayer(S.doc, path, int(s.color_depth), s.exr_codec, bool(s._get('use_exr_interleave'))): return
    if rgba is None or f in ('OPEN_EXR', 'OPEN_EXR_MULTILAYER', 'HDR') or f in ('PNG', 'TIFF') and s.color_depth == '16': save(path, lin, s)
    else: X.write_picture(path, rgba, f, s.color_mode, s.quality)
def _for_comp(sc, n, noisy):
    """Renders a view layer and keeps it for the compositor; the picture before denoising is only made when a node reads it."""
    c = sc.view_layers[n].cycles; old = c.denoising_store_passes
    if noisy: c.denoising_store_passes = True
    try: r = _draw(sc, n)
    finally:
        if noisy: c.denoising_store_passes = old
    X.comp_layer(sc._scene, n, r[0], sc.render.engine != 'BLENDER_WORKBENCH'); return r
def _layers_drawn(sc, only=None, noisy=False):
    """Renders every view layer that is on (or the one named) and keeps them for the compositor; the first is the picture."""
    from .._layers import data_of
    names = [only] if only else [l['name'] for l in data_of()['layers'] if l['use']]
    if not names: raise RuntimeError('Error: All render layers are disabled')
    first = None
    for n in names: r = _for_comp(sc, n, noisy); first = first or r
    return first
def render_frame(sc, only=None):
    """(linear, display or None, whether it is the renderer's own) of the current scene at the current frame, sequencer and compositor included."""
    from .. import _comp
    r = sc.render; tree = sc.compositing_node_group if r.use_compositing else None; X.comp_clear()
    if tree is not None and any(n.bl_idname == 'NodeGroupOutput' for n in tree.nodes) and not _comp.reads_render(tree):  # nothing to render for
        w, h = _comp.resolution(sc); out = _comp.run(sc, tree, (w, h), np.zeros((h, w, 4), 'f4'))
        if out is not None: return (*_cropped(sc, out), None, False)
    noisy = tree is not None and _comp.noisy(tree); lin, px = _layers_drawn(sc, only, noisy)
    if tree is None or not len(tree.nodes): return (*_cropped(sc, lin, px), True)
    for s, n in _comp.needed(sc, tree):
        old = S.doc.current_scene(); S.activate(s._scene); q = s.render; keep = q.resolution_x, q.resolution_y, q.resolution_percentage; q.resolution_x, q.resolution_y, q.resolution_percentage = lin.shape[1], lin.shape[0], 100
        try: _for_comp(s, n, noisy)
        finally: q.resolution_x, q.resolution_y, q.resolution_percentage = keep; S.activate(old)
    out = _comp.run(sc, tree, (lin.shape[1], lin.shape[0]), lin)
    if out is None: return (*_cropped(sc, lin, px), True)
    return (*_cropped(sc, out), None, False)
@op('render.render')
def _(animation=False, write_still=False, frame_start=0, frame_end=0, scene='', layer='', **k):
    if scene and scene != S.scene().name:
        old = S.doc.current_scene(); target = _data().scenes.get(scene)
        if target is None: raise RuntimeError(f"Error: Scene '{scene}' not found")
        S.activate(target._scene)
        try: return _impl['render.render'](animation=animation, write_still=write_still, frame_start=frame_start, frame_end=frame_end, layer=layer, **k)
        finally: S.activate(old)
    from .. import app, path as P, _comp
    sc = S.scene(); h = app.handlers; r = sc.render
    if sc.camera is None and not _sequenced(sc): raise RuntimeError('Error: Cannot render, no camera')
    if layer and layer not in [l.name for l in sc.view_layers]: raise RuntimeError(f"Error: View layer '{layer}' not found in scene '{sc.name}'")
    def one(p, film=None):
        h._run('render_pre', sc); t = time.perf_counter(); lin, px, own = _sequence(sc) if _sequenced(sc) else render_frame(sc, layer or None); _result(lin); h._run('render_post', sc)
        if film is not None: film.add(X.comp_display(S.doc, lin) if px is None else px); h._run('render_write', sc)
        elif p: _picture(p, px, lin, own); h._run('render_write', sc); print(f"Saved: '{p}'")
        print(f'Time: {time.perf_counter() - t:.2f}s'); h._run('render_complete', sc)
    h._run('render_init', sc)
    if animation:
        f0 = sc.frame_current; frames = range(frame_start or sc.frame_start, (frame_end or sc.frame_end) + 1, sc.frame_step); film = None; _comp.animating = True
        try:
            if r.is_movie_format: from .._video import Film; film = Film(sc, frames)
            for f in frames:
                p = None if film is not None else r.frame_path(frame=f)
                if p and os.path.exists(p) and not r.use_overwrite: print(f"skipping existing frame '{p}'"); continue
                if p and r.use_placeholder and not os.path.exists(p): os.makedirs(os.path.dirname(p) or '.', exist_ok=True); open(p, 'wb').close()
                sc.frame_set(f); one(p, film)
            if film is not None: print(f"Saved: '{film.close()}'"); film = None
        finally:
            _comp.animating = False; sc.frame_set(f0)
            if film is not None: film.drop()
        return DONE
    S.touch(); p = P.abspath(_comp.expand(sc, r.filepath)) if write_still else None
    if p and r.is_movie_format: raise RuntimeError('Error: Cannot write a single file with an animation format selected')
    if p and r.use_file_extension and not p.lower().endswith(r.file_extension) and not (r.file_extension == '.jpg' and p.lower().endswith('.jpeg')): p += r.file_extension
    one(p)
def _sequenced(sc): e = sc.sequence_editor; return sc.render.use_sequencer and e is not None and len(e.strips) > 0
def _sequence(sc):
    from .._strips import render
    return render(sc, solid=sc.render.image_settings.color_mode != 'RGBA'), None, False
def _say(text):
    if text not in _said: _said.add(text); print(f'xen3d: {text}', file=sys.stderr)
_said = set()
def _draw(sc, layer=None):
    """(linear, display) pictures by the scene's engine: path traced for Cycles, quicker ones for the other two."""
    e = sc.render.engine
    if e == 'BLENDER_EEVEE':
        n = min(sc.eevee.taa_render_samples, 64); _say(f'EEVEE is stood in for by the path tracer with {n} samples'); return X.render(render_doc(layer), n, None, None, True)
    if e != 'BLENDER_WORKBENCH': return X.render(render_doc(layer))
    s = sc.display.shading; r = sc.render; k = r.resolution_percentage / 100; w, h = max(int(r.resolution_x * k), 1), max(int(r.resolution_y * k), 1); _say('Workbench is stood in for by the raster preview')
    style = 'wire' if s.type == 'WIREFRAME' else 'albedo' if s.light == 'FLAT' else 'clay' if s.light == 'MATCAP' else 'material' if s.color_type in ('MATERIAL', 'TEXTURE') else 'solid'
    doc = render_doc(layer)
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
    from .._comp import keep_image
    keep_image('Render Result', lin)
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
    S.touch(); doc = S.doc
    if slots is not None:
        idx = np.empty(len(o.data.polygons), 'i4'); o.data.polygons.foreach_get('material_index', idx); keep = np.isin(np.clip(idx, 0, max(len(o.material_slots) - 1, 0)), sorted(slots))
        if not keep.any(): return
        doc = only_faces(o, keep, uv_layer)
    texels, *_ = X.bake_image(S.doc, doc, type, o._h, sources, img._h, clear, uv_layer); img.__dict__['_dirty'] = True
    if texels == 0: raise RuntimeError(f'Error: nothing was baked: the UV map of "{o.name}" covers no texel')
