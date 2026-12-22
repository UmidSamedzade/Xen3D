"""`bpy.app`."""
import sys, os
version = version_file = (5, 2, 1); version_string = '5.2.1 LTS'; version_cycle = 'release'; background = True; factory_startup = True; debug = debug_python = debug_value = False
online_access = online_access_override = False; module = False; portable = False; tempdir = os.environ.get('TEMP', '/tmp') + os.sep; binary_path = sys.executable; build_type = b'Release'; build_platform = b'Xen3D'; build_hash = b'xen3d'; build_date = b''; build_branch = b''; autoexec_fail = False; use_event_simulate = False; cachedir = ''; binary_path_python = sys.executable


def persistent(f): f._bpy_persistent = True; return f
class _Handlers:
    persistent = staticmethod(persistent)
    def __init__(self): self.__dict__.update({n: [] for n in 'animation_playback_post animation_playback_pre annotation_post annotation_pre blend_import_post blend_import_pre composite_cancel composite_post composite_pre depsgraph_update_post depsgraph_update_pre frame_change_post frame_change_pre load_factory_preferences_post load_factory_startup_post load_post load_post_fail load_pre object_bake_cancel object_bake_complete object_bake_pre redo_post redo_pre render_cancel render_complete render_init render_post render_pre render_stats render_write save_post save_post_fail save_pre translation_update_post undo_post undo_pre version_update xr_session_start_pre'.split()})
    def _run(self, name, *args):
        for f in list(getattr(self, name)):
            n = f.__code__.co_argcount if hasattr(f, '__code__') else 1; f(*(args + (None, None))[:n if n else 0] if n else ())
    def _drop(self):
        """Opening a file removes handlers that are not marked persistent."""
        for v in self.__dict__.values(): v[:] = [f for f in v if getattr(f, '_bpy_persistent', False)]
handlers = _Handlers()
class _Timers:
    """Timers run when the script has ended, as far as they fall due at once; there is no event loop to wait in."""
    def __init__(self): self._l = []
    def register(self, function, *, first_interval=0, persistent=False): self._l.append(function)
    def unregister(self, f): self._l.remove(f)
    def is_registered(self, f): return f in self._l
timers = _Timers()
class _Translations:
    locale = 'en_US'; locales = ('en_US',)
    def pgettext(self, s, ctxt=None): return s
    pgettext_iface = pgettext_tip = pgettext_data = pgettext_n = pgettext_rpt = pgettext
    def register(self, *a): pass
    def unregister(self, *a): pass
translations = _Translations()
class _Tools: supported = True; version = (0, 0, 0); version_string = 'built in'
alembic = oiio = opensubdiv = usd = ocio = openvdb = ffmpeg = _Tools
class build_options: bullet = fluid = freestyle = alembic = usd = hydra = opencolorio = False; cycles = cycles_osl = openvdb = io_wavefront_obj = io_ply = io_stl = image_openexr = image_hdr = True
def is_job_running(t): return False
def memory_usage_undo(): return 0
def help_text(all=False): return 'Xen3D'

from ._state import driver_namespace  # noqa: E402 -- a plain dict; driver expressions themselves only know math and their variables
