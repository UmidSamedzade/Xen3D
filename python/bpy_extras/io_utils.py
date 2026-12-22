"""`bpy_extras.io_utils`."""
import os
from bpy.props import StringProperty, BoolProperty, EnumProperty
from mathutils import Matrix, Vector


class ExportHelper:
    filepath: StringProperty(name='File Path', maxlen=1024, subtype='FILE_PATH'); check_existing: BoolProperty(default=True)
    def invoke(self, context, event): return self.execute(context)
    def check(self, context): return False
class ImportHelper:
    filepath: StringProperty(name='File Path', maxlen=1024, subtype='FILE_PATH')
    def invoke(self, context, event): return self.execute(context)
    def check(self, context): return False
    def invoke_popup(self, context, confirm_text=''): return self.execute(context)
def orientation_helper(axis_forward='Y', axis_up='Z'):
    ax = [(a, a, '') for a in ('X', 'Y', 'Z', '-X', '-Y', '-Z')]
    def w(cls): cls.__annotations__ = {**cls.__dict__.get('__annotations__', {}), 'axis_forward': EnumProperty(items=ax, default=axis_forward), 'axis_up': EnumProperty(items=ax, default=axis_up)}; return cls
    return w
_AX = {'X': (1, 0, 0), 'Y': (0, 1, 0), 'Z': (0, 0, 1), '-X': (-1, 0, 0), '-Y': (0, -1, 0), '-Z': (0, 0, -1)}
def axis_conversion(from_forward='Y', from_up='Z', to_forward='Y', to_up='Z'):
    def basis(f, u): f, u = Vector(_AX[f]), Vector(_AX[u]); r = f.cross(u); return Matrix((r, f, u)).transposed()
    if (from_forward, from_up) == (to_forward, to_up): return Matrix.Identity(3)
    if from_forward[-1] == from_up[-1] or to_forward[-1] == to_up[-1]: raise Exception('Invalid axis arguments passed, can\'t use up/forward on the same axis')
    return basis(to_forward, to_up) @ basis(from_forward, from_up).transposed()
def axis_conversion_ensure(op, a, b): return False
def create_derived_objects(depsgraph, objects): return {o: [(o, o.matrix_world)] for o in objects}
def unpack_list(l): return [x for y in l for x in y]
def path_reference_mode(*a): return None
def path_reference(filepath, base_src, base_dst, mode='AUTO', copy_subdir='', copy_set=None, library=None):
    p = filepath if os.path.isabs(filepath) else os.path.join(base_src, filepath); return p if mode == 'ABSOLUTE' else os.path.basename(p) if mode == 'STRIP' else os.path.relpath(p, base_dst)
def unique_name(key, name, name_dict, name_max=-1, clean_func=None, sep='.'):
    if key in name_dict: return name_dict[key]
    n = clean_func(name) if clean_func else name; b, i = n, 1
    while n in name_dict.values(): n = f'{b}{sep}{i:03d}'; i += 1
    name_dict[key] = n; return n
def poll_file_object_drop(context): return False
