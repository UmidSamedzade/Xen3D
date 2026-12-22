"""Run before a copy of the shim is accepted: its Python and native halves must fit together."""
import bpy, bmesh, mathutils, os, tempfile
bpy.ops.mesh.primitive_cube_add(); o = bpy.context.object; o.modifiers.new('b', 'BEVEL'); bpy.context.view_layer.update(); assert len(o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data.vertices) > 8
s = bpy.context.scene; c = bpy.data.objects.new('c', bpy.data.cameras.new('c')); s.collection.objects.link(c); s.camera = c; s.render.engine = 'CYCLES'; s.cycles.device = 'CPU'; s.cycles.samples = 1; s.render.resolution_x = s.render.resolution_y = 8; s.render.image_settings.file_format = 'OPEN_EXR'; s.render.image_settings.color_depth = '16'
with tempfile.TemporaryDirectory() as d: s.render.filepath = os.path.join(d, 'a.exr'); bpy.ops.render.render(write_still=True); assert os.path.exists(s.render.filepath)
