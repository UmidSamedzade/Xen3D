"""Operators of the NLA editor, of markers, and baking."""
from .base import *
from .. import _anim
from .._nla import memo, edit_tracks, _unique, _all_names
from .keys import owners, now, marks, fps, clash, copy_mods, paste_mods, _get, _assigned


# ---- tracks as plain lists ----
def animated():
    """Datablocks in view that have tracks or an action."""
    return [o for o in owners() if getattr(o, 'animation_data', None) is not None]
def new_track(t, at=None, name='NlaTrack'):
    n = {**json.loads(_BLANK), 'name': _unique(name, [x['name'] for x in t])}; t.insert(len(t) if at is None else at, n); return n
_BLANK = '{"mute": false, "solo": false, "strips": []}'
def names(t):
    def walk(l):
        for s in l: yield s['name']; yield from walk(s['strips'])
    return [n for x in t for n in walk(x['strips'])]
def chosen(s): return bool(prop(s, 'select'))
def plain(v, d=None): return d if v is None else next(iter(v.values())) if isinstance(v, dict) else v
def prop(s, k, d=None): return plain(s['props']['values'].get(k), d)
def fits(t, a, b, but=()): return all(s['frame_end'] <= a + 1e-3 or s['frame_start'] >= b - 1e-3 for s in t['strips'] if not any(s is x for x in but))
def place(t, s): t['strips'].append(s); t['strips'].sort(key=lambda s: s['frame_start'])
def locked(t): return bool(plain(t.get('ui', {}).get('lock')))
def strips(o, f=None):
    """Live strips in tracks that are not locked."""
    a = o.animation_data; return [s for t in a.nla_tracks if not t.lock for s in t.strips if (s.select if f is None else f(s))]
def everywhere(f):
    """Runs an edit on the tracks of every datablock in view; whether anything changed."""
    r = [edit_tracks(o, lambda t: f(o, t)) for o in animated() if len(o.animation_data.nla_tracks)]; S.touch(); return DONE if any(r) else NO
def select_only(o, wanted):
    for t in o.animation_data.nla_tracks:
        for s in t.strips: s.select = s.name in wanted


# ---- strips ----
@op('nla.delete')
def _():
    def f(o, t):
        n = 0
        for x in t:
            if locked(x): continue
            l = x['strips']; gone = [chosen(s) for s in l]
            # A transition cannot stand without both neighbours.
            for i, s in enumerate(l):
                if s['kind'] == 'TRANSITION' and (i and gone[i - 1] or i + 1 < len(l) and gone[i + 1]): gone[i] = True
            x['strips'] = [s for s, g in zip(l, gone) if not g]; n += sum(gone)
        return n
    return everywhere(f)
@op('nla.duplicate')
def _(linked=False, mode='TRANSLATION', **_kw):
    for o in animated():
        s0 = [s.name for s in strips(o)]
        if not s0: continue
        new = []
        def f(t):
            for x in list(t):
                for s in [s for s in x['strips'] if s['name'] in s0 and not locked(x)]:
                    c = json.loads(json.dumps(s)); c['name'] = _unique(s['name'], names(t)); new.append(c['name']); i = next(i for i, y in enumerate(t) if y is x)
                    home = next((y for y in t[i:] if not locked(y) and fits(y, c['frame_start'], c['frame_end'])), None); place(home or new_track(t), c)
        edit_tracks(o, f); select_only(o, new)
        if not linked: [own_action(s) for s in strips(o)]
    S.touch()
def own_action(s):
    a = s.action
    if a is not None: slot = s.last_slot_identifier; s.action = a.copy(); n = s.action.slots.get(slot); s.action_slot = n if n is not None else s.action_slot
@op('nla.duplicate_move')
def _(**kw): return _dup(False, kw)
@op('nla.duplicate_linked_move')
def _(**kw): return _dup(True, kw)
def _dup(linked, kw):
    _impl['nla.duplicate'](linked=linked); d = (kw.get('TRANSFORM_OT_translate') or {}).get('value', (0, 0, 0))[0]
    if d: _moved(lambda s: s['frame_start'] + d)
@op('nla.make_single_user')
def _(confirm=True):
    n = 0
    for o in animated():
        for s in reversed(strips(o)):
            if s.action is not None and s.action.users > 1: own_action(s); n += 1
    S.touch(); return DONE if n else NO
@op('nla.mute_toggle')
def _():
    for o in animated():
        for s in strips(o): s.mute = not s.mute
    S.touch()
@op('nla.split')
def _():
    t = float(now())
    for o in animated():
        for s in strips(o):
            cut = t if s.frame_start < t < s.frame_end else (s.frame_start + s.frame_end) / 2
            if s.type in ('TRANSITION',) or s.frame_end - s.frame_start < 1: continue
            edit_tracks(o, lambda l: _split(l, s.name, cut))
    S.touch()
def _split(t, name, cut):
    from .._nla import NlaStrip
    for x in t:
        for i, s in enumerate(x['strips']):
            if s['name'] != name: continue
            b = json.loads(json.dumps(s)); b['name'] = _unique(name, names(t)); k = abs(prop(s, 'scale', 1.0)) or 1.0; r = prop(s, 'repeat', 1.0)
            if s['kind'] == 'META':
                s['strips'], b['strips'] = [c for c in s['strips'] if c['frame_end'] <= cut + 1e-3], [c for c in b['strips'] if c['frame_end'] > cut + 1e-3]
            elif r == 1.0:
                m = s['action_start'] + (cut - s['frame_start']) / k
                if prop(s, 'use_reverse', False): m = s['action_end'] - (cut - s['frame_start']) / k; s['action_start'] = b['action_end'] = m
                else: s['action_end'] = b['action_start'] = m
            _put(s, 'blend_out', 0.0); _put(b, 'blend_in', 0.0); s['frame_end'] = b['frame_start'] = cut; x['strips'].insert(i + 1, b); return
def _put(s, k, v): s['props']['values'][k] = {'Float': v}
def _moved(to, near=False):
    """Moves chosen strips; one that finds no room goes to a track of its own above."""
    n = 0
    for o in animated():
        def f(t):
            c = 0
            for x in list(t):
                if locked(x): continue
                for s in [s for s in x['strips'] if chosen(s)]:
                    d = to(s) - s['frame_start']; c += 1; _slide(s, d); x['strips'] = [y for y in x['strips'] if y is not s]
                    i = next(i for i, y in enumerate(t) if y is x); place(x if fits(x, s['frame_start'], s['frame_end']) else new_track(t, i + 1), s)
            return c
        n += edit_tracks(o, f) or 0
    S.touch(); return DONE if n else NO
def _slide(s, d): s['frame_start'] += d; s['frame_end'] += d; [_slide(c, d) for c in s['strips']]
@op('nla.snap')
def _(type='CFRA'):
    f, m = fps(), marks()
    if type == 'NEAREST_MARKER' and not m: return NO
    return _moved({'CFRA': lambda s: float(now()), 'NEAREST_FRAME': lambda s: math.floor(s['frame_start'] + .5), 'NEAREST_SECOND': lambda s: math.floor(s['frame_start'] / f + .5) * f, 'NEAREST_MARKER': lambda s: float(min(m, key=lambda k: abs(k - s['frame_start'])))}[type])
@op('nla.swap')
def _():
    def f(o, t):
        n = 0
        for x in t:
            s = [s for s in x['strips'] if chosen(s)]
            if len(s) != 2 or locked(x): continue
            a, b = s; la, lb = a['frame_end'] - a['frame_start'], b['frame_end'] - b['frame_start']; pa, pb = a['frame_start'], b['frame_start']
            if pa + lb > pb + 1e-3 or not fits(x, pa, pa + lb, s) or not fits(x, pb, pb + la, s): continue
            _slide(a, pb - pa); _slide(b, pa - pb); x['strips'].sort(key=lambda s: s['frame_start']); n += 1
        return n
    everywhere(f)
def _shifted(by):
    def f(o, t):
        n = 0; order = range(len(t) - 1, -1, -1) if by > 0 else range(len(t))
        for i in order:
            if not 0 <= i + by < len(t) or locked(t[i]) or locked(t[i + by]): continue
            for s in [s for s in t[i]['strips'] if chosen(s)]:
                if fits(t[i + by], s['frame_start'], s['frame_end']): t[i]['strips'].remove(s); place(t[i + by], s); n += 1
        return n
    return everywhere(f)
@op('nla.move_up')
def _(): _shifted(1)
@op('nla.move_down')
def _(): _shifted(-1)
@op('nla.meta_add')
def _():
    for o in animated():
        made = []
        def f(t):
            for x in t:
                if locked(x): continue
                i = 0
                while i < len(x['strips']):
                    j = i
                    while j < len(x['strips']) and chosen(x['strips'][j]): j += 1
                    if j == i: i += 1; continue
                    l = x['strips'][i:j]; m = json.loads(X.nla_blank('META')); m['name'] = _unique('Meta', names(t)); m['strips'] = l; m['frame_start'] = l[0]['frame_start']; m['frame_end'] = l[-1]['frame_end']; x['strips'][i:j] = [m]; made.append(m['name']); i += 1
        edit_tracks(o, f)
        for t in o.animation_data.nla_tracks:
            for s in t.strips:
                if s.name in made: s.select = True
    S.touch()
@op('nla.meta_remove')
def _():
    def f(o, t):
        n = 0
        for x in t:
            if locked(x): continue
            l = []
            for s in x['strips']:
                if s['kind'] == 'META' and chosen(s): l += s['strips']; n += 1
                else: l.append(s)
            x['strips'] = l
        return n
    return everywhere(f)
@op('nla.transition_add')
def _():
    n = 0
    for o in animated():
        made = []
        def f(t):
            for x in t:
                if locked(x): continue
                i = 0
                while i + 1 < len(x['strips']):
                    a, b = x['strips'][i:i + 2]
                    if chosen(a) and chosen(b) and 'TRANSITION' not in (a['kind'], b['kind']) and b['frame_start'] - a['frame_end'] > 1e-3:
                        m = json.loads(X.nla_blank('TRANSITION')); m['name'] = _unique('Transition', names(t)); m['frame_start'] = a['frame_end']; m['frame_end'] = b['frame_start']; x['strips'].insert(i + 1, m); made.append(m['name']); i += 1
                    i += 1
        edit_tracks(o, f); n += len(made)
        for t in o.animation_data.nla_tracks:
            for s in t.strips:
                if s.name in made: s.select = True
    S.touch()
    if not n: clash('Needs at least a pair of adjacent selected strips with a gap between them')
@op('nla.apply_scale')
def _():
    n = 0
    for o in animated():
        for s in strips(o):
            if s.action is None or s.use_animated_time: continue
            if s.action.users > 1: own_action(s)
            a, slot = s.action, s.last_slot_identifier; k, a0, f0 = s.scale, s.action_frame_start, s.frame_start; to = lambda x: (x - a0) * k + f0
            for i, c in enumerate(X.curve_list(a)):
                if c[3] != slot: continue
                f = _anim.sub(cls('FCurve'), a, ('fc', i), _a=a); X.curve_keys(f, [((to(q[0][0]), q[0][1]), (to(q[1][0]), q[1][1]), (to(q[2][0]), q[2][1]), *q[3:]) for q in X.curve_keys(f)])
            e = to(s.action_frame_end); end = s.frame_end; s._set('scale', 1.0); s._set('action_frame_start', to(a0)); s._set('action_frame_end', e); s._set('frame_end', end); n += 1
    S.touch(); return DONE if n else NO
@op('nla.clear_scale')
def _():
    for o in animated():
        for s in strips(o): s.scale = 1.0
    S.touch()
@op('nla.action_sync_length')
def _(active=True):
    l = [s for o in animated() for s in strips(o, (lambda s: s.active) if active else None)]
    if not l: return NO
    for s in l:
        if s.type == 'CLIP' and s.action is not None: a, b = s.action.frame_range; s.action_frame_start = a; s.action_frame_end = b
    S.touch()


# ---- selecting ----
def _all(f):
    for o in animated():
        for s in strips(o, lambda s: True): s.select = f(s)
@op('nla.select_all')
def _(action='TOGGLE'):
    if action == 'TOGGLE': action = 'DESELECT' if any(strips(o) for o in animated()) else 'SELECT'
    _all((lambda s: not s.select) if action == 'INVERT' else (lambda s: action == 'SELECT'))
@op('nla.select_leftright')
def _(mode='CHECK', extend=False):
    if mode == 'CHECK': return NO
    t = now(); hit = (lambda s: s.frame_start <= t) if mode == 'LEFT' else (lambda s: s.frame_end >= t); _all(lambda s: s.select != hit(s) if extend else hit(s))


# ---- tracks ----
@op('nla.tracks_add')
def _(above_selected=False):
    n = 0
    for o in animated() or [_active()]:
        if o is None: continue
        t = o.animation_data_create().nla_tracks; sel = [x.name for x in t if x.select]
        if above_selected:
            for k in sel: t.new(prev=t[k]); n += 1
        elif sel or not len(t): t.new(prev=t[-1] if len(t) else None); n += 1
    S.touch(); return DONE if n else NO
@op('nla.tracks_delete')
def _():
    n = 0
    for o in animated():
        t = o.animation_data.nla_tracks
        for k in [x.name for x in t if x.select]: t.remove(t[k]); n += 1
    S.touch(); return DONE if n else NO
@op('nla.selected_objects_add')
def _():
    for o in _sel(): o.animation_data_create()


# ---- actions ----
def push(o, a):
    """The action becomes a strip of its own on a new track on top."""
    act = a.action; slot = a.action_slot; t = a.nla_tracks; x = t.new(prev=t[-1] if len(t) else None); x.name = act.name; s = x.strips.new(act.name, int(act.frame_range[0]), act); s.action_slot = slot
    s.blend_type = a.action_blend_type if a.action_blend_type in ('REPLACE', 'ADD', 'SUBTRACT', 'MULTIPLY', 'COMBINE') else 'REPLACE'; s.influence = a.action_influence; s.extrapolation = a.action_extrapolation; a.action = None; S.touch(); return s
@op('nla.action_pushdown')
def _(track_index=-1):
    i = 0
    for o in animated():
        a = o.animation_data; i += 1
        if a.action is not None and (track_index < 0 and (o in _sel() or o == _active()) or track_index == i):
            push(o, a)
            if track_index >= 0: return
        elif track_index == i: break
        i += 1 + len(a.nla_tracks)
    if track_index >= 0: clash(f'No animation channel found at index {track_index}')
@op('nla.action_unlink', 'ACTIVE')
def _(force_delete=False): o, a = _assigned(); _impl['action.unlink'](force_delete=force_delete)
@op('nla.actionclip_add')
def _(action=''):
    acts = _data().actions; act = acts.get(action) if action else next(iter(acts), None)
    if act is None: clash('No valid action to add')
    n = 0; t0 = now()
    for o in animated():
        a = o.animation_data; fit = _anim.fitting_slot(o, act)
        if not fit: continue
        for x in [x for x in a.nla_tracks if x.select and not x.lock]:
            l = max(act.frame_range[1] - act.frame_range[0], 1.0)
            if not all(s.frame_end <= t0 or s.frame_start >= t0 + l for s in x.strips): x = a.nla_tracks.new(prev=a.nla_tracks[-1])
            s = x.strips.new(act.name, t0, act); s.select = True; n += 1
    S.touch()
    if not n: return NO
@op('nla.soundclip_add')
def _(): raise RuntimeError('not supported by Xen3D: nla.soundclip_add() (sounds of speakers)')
def tweak(o, on, up=False):
    """Edits the active strip's action in place: until it ends the datablock's action is the strip's, tracks above do not count."""
    a = o.animation_data; was = memo(o).get('tweak')
    if on:
        if was: return
        s = next((s for t in a.nla_tracks for s in t.strips if s.active and s.type == 'CLIP'), None) or next((s for t in a.nla_tracks if t.select for s in t.strips if s.select and s.type == 'CLIP'), None)
        if s is None: return
        i = X.place_of(s)[1]; memo(o)['tweak'] = {'action': a.action, 'slot': a.action_slot, 'strip': s.name, 'at': X.place_of(s)[1:]}; slot = s.action_slot; a.action = s.action; a.action_slot = slot
        edit_tracks(o, lambda t: [x.setdefault('ui', {}).__setitem__('tweak', {'Int': 1 if k > i and not up else 2}) for k, x in enumerate(t) if k >= i])
    elif was:
        edit_tracks(o, lambda t: [x.get('ui', {}).pop('tweak', None) for x in t]); memo(o).pop('tweak'); a.action = was['action']
        if was['action'] is not None: a.action_slot = was['slot']
        s = next((s for t in a.nla_tracks for s in t.strips if s.name == was['strip']), None)
        if s is not None and s.use_sync_length and s.action is not None: s.action_frame_start, s.action_frame_end = s.action.frame_range
    S.touch()
@op('nla.tweakmode_enter')
def _(isolate_action=False, use_upper_stack_evaluation=False):
    n = 0
    for o in animated(): tweak(o, True, use_upper_stack_evaluation); n += bool(memo(o).get('tweak'))
    if not n: clash('No active strip(s) to enter tweak mode on')
    if isolate_action:
        for o in animated():
            k = memo(o).get('tweak')
            for t in o.animation_data.nla_tracks: t.is_solo = bool(k) and k['strip'] in t.strips
@op('nla.tweakmode_exit')
def _(isolate_action=False):
    for o in animated():
        tweak(o, False)
        if isolate_action: [setattr(t, 'is_solo', False) for t in o.animation_data.nla_tracks]
@op('nla.previewrange_set')
def _():
    from .._scene import context
    l = [s for o in animated() for s in strips(o)] or [s for o in animated() for s in strips(o, lambda s: True)]
    if not l: return NO
    s = context.scene; s.use_preview_range = True; s.frame_preview_start = int(math.floor(min(x.frame_start for x in l) + .5)); s.frame_preview_end = int(math.floor(max(x.frame_end for x in l) + .5))
def _mod_strips(only): return [s for o in animated() for s in strips(o) if not only or s.active]
@op('nla.fmodifier_add')
def _(type='NULL', only_active=True): [s.modifiers.new(type) for s in _mod_strips(only_active)]; S.touch()
@op('nla.fmodifier_copy')
def _(): copy_mods(next((l for s in _mod_strips(False) if (l := _get(s.modifiers._c))), []))
@op('nla.fmodifier_paste')
def _(only_active=True, replace=False): [paste_mods(s.modifiers._c, replace) for s in _mod_strips(only_active)]; S.touch()


# ---- markers ----
def _M(): from .._scene import context; return context.scene.timeline_markers
@op('marker.add')
def _():
    m = _M(); t = now(); S.keep_marker = None
    if any(x.frame == t for x in m): return
    for x in m: x.select = False
    m.new(f'F_{t:02d}', frame=t)
@op('marker.move')
def _(frames=0, tweak=False): [setattr(x, 'frame', x.frame + frames) for x in _M() if x.select]; S.touch()
@op('marker.duplicate')
def _(frames=0):
    m = _M(); r = m._raw(); m._items(); new = [(n, f + frames, True, c) for n, f, s, c in r if s]; m._c[:0] = [None] * len(new); m._write(new[::-1] + [(n, f, False, c) for n, f, s, c in r]); S.touch()
@op('marker.select_all')
def _(action='TOGGLE'):
    m = _M()
    if action == 'TOGGLE': action = 'DESELECT' if any(x.select for x in m) else 'SELECT'
    for x in m: x.select = not x.select if action == 'INVERT' else action == 'SELECT'
@op('marker.select_leftright')
def _(mode='LEFT', extend=False):
    t = now()
    for x in _M(): x.select = bool(extend and x.select) or (x.frame <= t if mode == 'LEFT' else x.frame >= t)
@op('marker.delete')
def _(confirm=True): m = _M(); [m.remove(x) for x in list(m) if x.select]; S.touch()
@op('marker.rename')
def _(name='RenamedMarker'):
    l = [x for x in _M() if x.select]
    if not l: return NO
    l[0].name = name
@op('marker.camera_bind', 'ACTIVE')
def _():
    m = _M(); o = _active(); t = now(); x = next((x for x in m if x.frame == t), None)
    if o.type != 'CAMERA': raise RuntimeError('Operator bpy.ops.marker.camera_bind.poll() failed, context is incorrect (the active object is not a camera)')
    if x is None:
        for y in m: y.select = False
        x = m.new(f'F_{t:02d}', frame=t)
    x.camera = o; from .._scene import context; context.scene.frame_set(t)
@op('marker.make_links_scene')
def _(scene=''):
    s = _data().scenes.get(scene)
    if s is None: clash('Scene not found')
    for x in _M():
        if x.select: n = s.timeline_markers.new(x.name, frame=x.frame); n.camera = x.camera


# ---- baking ----
@op('nla.bake', 'ACTIVE')
def _(frame_start=1, frame_end=250, step=1, only_selected=True, visual_keying=False, clear_constraints=False, clear_parents=False, use_current_action=False, clean_curves=False, bake_types={'POSE'}, channel_types={'LOCATION', 'ROTATION', 'SCALE', 'BBONE', 'PROPS'}):
    from .._bake import bake
    o = [x for x in _sel()] or [_active()]; pose = 'POSE' in bake_types; obj = 'OBJECT' in bake_types
    if pose and not obj: o = [x for x in o if x.type == 'ARMATURE' and x.pose] or o
    if not bake(o, range(frame_start, frame_end + 1, step), pose=pose, obj=obj, only_selected=only_selected, visual=visual_keying, clear_constraints=clear_constraints, clear_parents=clear_parents, reuse=use_current_action, clean=clean_curves, channels=set(channel_types)): raise RuntimeError('Info: Nothing to bake')
