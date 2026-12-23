# kit: edit_kit
"""UV operators with a selection of their own, on the image editor. Facts are the UVs, the pins and what is chosen."""
import sys
WIN = C.window_manager.windows[0] if bpy.app.version_string and C.window_manager.windows else None
def r5(x): return round(float(x), 5)
def layout(me, seed=2):
    """Each face a piece of its own where a seam or a split says so: a grid laid flat with some faces pulled away."""
    R = random.Random(seed); u = me.uv_layers.new(name='UVMap'); jit = [(R.uniform(-.01, .01), R.uniform(-.01, .01)) for _ in me.vertices]
    for p in me.polygons:
        dx = (.45 if p.index in (3, 4, 8, 9) else 0) + (0 if p.index != 12 else -.05)
        for l in p.loop_indices: v = me.loops[l].vertex_index; c = me.vertices[v].co; u.data[l].uv = ((c.x + 3) / 10 + dx + jit[v][0], (c.y + 3) / 7 + jit[v][1])


def state(ob):
    me = ob.data; b = bmesh.from_edit_mesh(me); b.faces.ensure_lookup_table(); u = b.loops.layers.uv.active; sync = C.tool_settings.use_uv_select_sync
    return [[[r5(x) for x in l[u].uv] for f in b.faces for l in f.loops], [i for i, l in enumerate(l for f in b.faces for l in f.loops) if l[u].pin_uv], [i for i, l in enumerate(l for f in b.faces for l in f.loops) if l.uv_select_vert], [i for i, l in enumerate(l for f in b.faces for l in f.loops) if l.uv_select_edge], [f.index for f in b.faces if f.uv_select], [e.index for e in b.edges if e.seam]]


def run(name, call, loops=(), kind='grid', mode='VERTEX', seams=(), faces='ALL', pins=()):
    """Chooses the UV corners given (by number, 'ALL', or faces as ('F', ...)), then runs the call where a UV editor would."""
    ob = make(kind, 1, 'FACE', faces); O.object.mode_set(mode='OBJECT'); me = ob.data; layout(me); [setattr(me.edges[i], 'use_seam', True) for i in seams]; O.object.mode_set(mode='EDIT'); ts = C.tool_settings; ts.use_uv_select_sync = False; ts.uv_select_mode = mode
    b = bmesh.from_edit_mesh(me); u = b.loops.layers.uv.active; b.faces.ensure_lookup_table(); L = [l for f in b.faces for l in f.loops]
    pick = set(range(len(L))) if loops == 'ALL' else {i for i, l in enumerate(L) if l.face.index in loops[1:]} if loops and loops[0] == 'F' else set(loops)
    on = [i in pick for i in range(len(L))]
    for i, l in enumerate(L): l.uv_select_vert = on[i]; l[u].pin_uv = i in pins
    for i, l in enumerate(L): l.uv_select_edge = l.uv_select_vert and l.link_loop_next.uv_select_vert
    for f in b.faces: f.uv_select = all(l.uv_select_vert for l in f.loops)
    b.uv_select_sync_valid = True; bmesh.update_edit_mesh(me)
    try:
        if WIN is not None and hasattr(WIN, 'screen') and WIN.screen and len(WIN.screen.areas):
            a = WIN.screen.areas[0]; a.ui_type = 'UV'
            with C.temp_override(window=WIN, area=a, region=[x for x in a.regions if x.type == 'WINDOW'][0]): x = sorted(call())
        else: x = sorted(call())
    except Exception as e: x = 'raises ' + type(e).__name__ + (': ' + str(e)[:200] if 'not supported by Xen3D' in str(e) else '')
    fact('u.' + name, [x, state(ob)])


U = O.uv; SOME = (5, 6, 7, 9, 14, 21, 22, 40, 41)
for a in ('SELECT', 'DESELECT', 'INVERT', 'TOGGLE'): run('all' + a, lambda: U.select_all(action=a), SOME); run('allface' + a, lambda: U.select_all(action=a), ('F', 1, 2, 6), mode='FACE')
for a in ('ALIGN_S', 'ALIGN_T', 'ALIGN_U', 'ALIGN_AUTO', 'ALIGN_X', 'ALIGN_Y'): run(a, lambda: U.align(axis=a), SOME); run(a + 'line', lambda: U.align(axis=a), (0, 1, 4, 5, 8, 9)); a[-1] in 'STU' or run(a + 'f', lambda: U.align(axis=a), ('F', 1, 6))
run('weld', lambda: U.weld(), SOME); run('weldf', lambda: U.weld(), ('F', 1, 8)); run('pin', lambda: U.pin(), SOME); run('unpin', lambda: U.pin(clear=True), SOME, pins=range(12)); run('pininv', lambda: U.pin(invert=True), SOME, pins=range(12)); run('selpin', lambda: U.select_pinned(), SOME, pins=(1, 2, 30))
run('linked', lambda: U.select_linked(), (0, 14)); run('more', lambda: U.select_more(), ('F', 6)); run('less', lambda: U.select_less(), 'ALL'); run('lessf', lambda: U.select_less(), ('F', 0, 1, 2, 5, 6, 7, 10, 11)); run('morev', lambda: U.select_more(), (20, 21)); run('split', lambda: U.select_split(), (0, 1, 2, 3, 4, 7, 12));
run('reset', lambda: U.reset(), ('F', 1, 2)); run('dbl', lambda: U.remove_doubles(threshold=.12), ('F', 0, 1, 5)); run('dblun', lambda: U.remove_doubles(threshold=.12, use_unselected=True), ('F', 0, 1)); run('seams', lambda: U.seams_from_islands(), ()); run('seamssh', lambda: U.seams_from_islands(mark_seams=False, mark_sharp=True), ()); run('markseam', lambda: U.mark_seam(), (0, 1, 2)); run('markseamc', lambda: U.mark_seam(clear=True), (0, 1, 2), seams=(0, 1, 2))
for t in ('PIXELS', 'CURSOR', 'CURSOR_OFFSET', 'ADJACENT_UNSELECTED'): run('snap' + t, lambda: U.snap_selected(target=t), SOME)
run('stitch', lambda: U.stitch(use_limit=False, snap_islands=False), 'ALL'); run('stitchs', lambda: U.stitch(use_limit=False, snap_islands=True), 'ALL'); run('seamsall', lambda: U.seams_from_islands(), 'ALL'); run('resetmix', lambda: U.reset(), (), kind='mix'); run('stitchf', lambda: U.stitch(use_limit=False, snap_islands=False), ('F', 7, 8, 12))
def follow(mode):
    def f(): b = bmesh.from_edit_mesh(C.object.data); b.faces.ensure_lookup_table(); b.faces.active = b.faces[7]; bmesh.update_edit_mesh(C.object.data); return U.follow_active_quads(mode=mode)
    return f
for m in ('EVEN', 'LENGTH', 'LENGTH_AVERAGE'): run('follow' + m, follow(m), 'ALL'); run('follows' + m, follow(m), 'ALL', seams=(9, 14, 25)); run('followf' + m, follow(m), 'ALL', faces=[6, 7, 8, 2, 12])
run('axis', lambda: U.move_on_axis(axis='X', distance=2, type='UDIM'), SOME); run('axisy', lambda: U.move_on_axis(axis='Y', distance=1, type='DYNAMIC'), SOME)
run('hide', lambda: U.hide(), ('F', 1, 6)); run('hideun', lambda: U.hide(unselected=True), ('F', 1, 6))
for m in ('VERTEX', 'EDGE', 'FACE'): run('mode' + m, lambda: U.select_mode(type=m), SOME)
