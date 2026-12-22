"""`bpy_extras.object_utils`."""
import math
from mathutils import Matrix, Vector


def object_data_add(context, obdata, operator=None, name=None):
    import bpy
    o = bpy.data.objects.new(name or obdata.name, obdata); context.collection.objects.link(o); [x.select_set(False) for x in context.selected_objects]; o.select_set(True); context.view_layer.objects.active = o; return o
class AddObjectHelper: pass
def add_object_align_init(context, operator): return Matrix()


def _view_frame(cam, scene=None):
    """Corners of the camera's view in its own space: top right, bottom right, bottom left, top left."""
    ax = ay = 1.0
    if scene is not None: r = scene.render; ax, ay = r.resolution_x * r.pixel_aspect_x, r.resolution_y * r.pixel_aspect_y
    fit = cam.sensor_fit
    if fit == 'AUTO': fit = 'HORIZONTAL' if ax >= ay else 'VERTICAL'; sensor = cam.sensor_width
    else: sensor = cam.sensor_width if fit == 'HORIZONTAL' else cam.sensor_height
    if cam.type == 'ORTHO': size, depth = cam.ortho_scale, None
    else: size, depth = cam.display_size * sensor / max(sensor, 1e-9), cam.display_size * cam.lens / sensor
    w, h = (size, size * ay / ax) if fit == 'HORIZONTAL' else (size * ax / ay, size); sx, sy = cam.shift_x * size, cam.shift_y * size
    z = -cam.display_size if cam.type == 'ORTHO' else -depth
    return tuple(Vector((x * w / 2 + sx, y * h / 2 + sy, z)) for x, y in ((1, 1), (1, -1), (-1, -1), (-1, 1)))


def world_to_camera_view(scene, obj, coord):
    """x and y from 0 to 1 across the picture, z the distance in front of the camera."""
    co = obj.matrix_world.normalized().inverted() @ coord; z = -co.z; f = [v / -v.z for v in _view_frame(obj.data, scene)] if obj.data.type != 'ORTHO' else _view_frame(obj.data, scene)
    if obj.data.type != 'ORTHO':
        if z == 0.0: return Vector((0.5, 0.5, 0.0))
        f = [-(v / (v.z / z)) for v in _view_frame(obj.data, scene)]; f = [Vector((-v.x, -v.y, v.z)) for v in f]
    lo_x, hi_x = f[2].x, f[1].x; lo_y, hi_y = f[1].y, f[0].y; return Vector(((co.x - lo_x) / (hi_x - lo_x), (co.y - lo_y) / (hi_y - lo_y), z))


def _projection(cam, x, y, sx, sy):
    """OpenGL projection matrix of a camera for an x by y picture."""
    ax, ay = x * sx, y * sy; fit = cam.sensor_fit
    if fit == 'AUTO': fit = 'HORIZONTAL' if ax >= ay else 'VERTICAL'; sensor = cam.sensor_width
    else: sensor = cam.sensor_width if fit == 'HORIZONTAL' else cam.sensor_height
    n, f = cam.clip_start, cam.clip_end; size = cam.ortho_scale if cam.type == 'ORTHO' else sensor * n / cam.lens; pix = size / (ax if fit == 'HORIZONTAL' else ay); w, h = pix * ax / 2, pix * ay / 2; cx, cy = cam.shift_x * size, cam.shift_y * size
    l, r, b, t = cx - w, cx + w, cy - h, cy + h
    if cam.type == 'ORTHO': return Matrix(((2 / (r - l), 0, 0, -(r + l) / (r - l)), (0, 2 / (t - b), 0, -(t + b) / (t - b)), (0, 0, -2 / (f - n), -(f + n) / (f - n)), (0, 0, 0, 1)))
    return Matrix(((2 * n / (r - l), 0, (r + l) / (r - l), 0), (0, 2 * n / (t - b), (t + b) / (t - b), 0), (0, 0, -(f + n) / (f - n), -2 * f * n / (f - n)), (0, 0, -1, 0)))
