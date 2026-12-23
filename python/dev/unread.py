"""Writes bpy/_unread.json: properties that scripts can set but no crate reads, so that setting one says so once.
    python python/dev/unread.py"""
import glob, json, os, re, sys
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
KINDS = re.compile(r'Modifier$|Constraint$|^ShaderNode|Light$|^(Object|World|Camera|CameraDOFSettings|RenderSettings|CyclesRenderSettings|CyclesLightSettings|CyclesMaterialSettings|CyclesObjectSettings|BakeSettings|ImageFormatSettings|Material|TextCurve|Curve|ColorManagedViewSettings|FModifier.*|ShapeKey|Spline|PoseBone|Bone|SceneEEVEE)$')
# What only a window, a brush or the editor's own bookkeeping looks at.
SCREEN = re.compile(r'^(show_|display_|preview_|use_preview|ui_|bl_|is_|debug_|select|active|icon|color_tag|rna_|tag|use_pin|use_extra_user|use_fake|hide$|hide_select|location_ui|execution|width_hidden|height|dimensions|use_custom_color|color$|label|parent$|warning|threads|tile_|use_auto_tile|persistent|use_persistent|shading_system|motion_blur_pos|name|type$|asset|bbone_custom|custom_shape|use_bone_|gpu_|media_type|lock_|empty_|composition_|passepartout|use_lock_|use_grease|use_overwrite|use_placeholder|bbone_curve_dummy|.*_[xyz]$|open_|use_apply_on_spline)')
src = ''.join(open(f, encoding='utf8').read() for f in glob.glob(os.path.join(ROOT, 'crates', '*', 'src', '**', '*.rs'), recursive=True) if 'xen-py' not in f and 'xen-blend' not in f and 'xen-cli' not in f)
words = set(re.findall(r'"([a-z][a-z0-9_]*)"', src)) | set(re.findall(r'(?<![\w.])(?:self\.)?([a-z][a-z0-9_]+)(?=[\s,:(;=)])', src))
python = ''.join(open(f, encoding='utf8').read() for f in glob.glob(os.path.join(ROOT, 'python', 'bpy', '**', '*.py'), recursive=True) + glob.glob(os.path.join(ROOT, 'crates', 'xen-py', 'src', '*.rs'))); words |= set(re.findall(r'\.([a-z][a-z0-9_]+)', python)) | set(re.findall(r'"([a-z][a-z0-9_]*)"', python)); words |= {a or b for a, b in re.findall(r'\s([a-z][a-z0-9_]+) = property|def ([a-z][a-z0-9_]+)\(self', python)}
HOLE = re.compile(r'\{[^}]*\}')
built = re.compile('|'.join(sorted({'^' + '.+'.join(map(re.escape, HOLE.split(t))) + '$' for t in re.findall(r'"([a-z{][a-z0-9_{}:?]*)"', src) if HOLE.search(t) and len(HOLE.sub('', t).replace('_', '')) > 2})))  # names put together with format!
sys.path.insert(0, os.path.join(ROOT, 'python'))
from bpy import _rna  # noqa: E402
out = sorted(f'{c}.{n}' for c in _rna.names() if KINDS.search(c) for n, d in _rna.all_props(c).items() if not d.get('ro') and d['t'] not in ('POINTER', 'COLLECTION') and not SCREEN.search(n) and n not in words and not built.search(n))
json.dump(out, open(os.path.join(ROOT, 'python', 'bpy', '_unread.json'), 'w'), indent=0); print(len(out), 'properties nothing reads'); print(' '.join(out))
