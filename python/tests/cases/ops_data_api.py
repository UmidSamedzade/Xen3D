import bpy, math
from mathutils import Vector
D, C, O = bpy.data, bpy.context, bpy.ops
R = lambda v: [round(float(x), 3) for x in v]
def fit(kind, shift, rot, res):
    O.wm.read_factory_settings(); cam = D.objects['Camera']; cam.data.type = kind; cam.data.shift_x, cam.data.shift_y = shift; cam.rotation_euler = rot; C.scene.render.resolution_x, C.scene.render.resolution_y = res
    C.view_layer.update(); pts = [(1, 1, 1), (-1, -1, -1), (3, 0, 0), (0, 2, -1), (-1, 0, 2)]
    co, scale = cam.camera_fit_coords(C.evaluated_depsgraph_get(), [c for p in pts for c in p]); return [R(co), round(scale, 3)]
for i, (shift, rot, res) in enumerate((((0, 0), (1.1, 0, .8), (1920, 1080)), ((.2, -.1), (1.3, .2, 2.0), (500, 900)), ((0, 0), (0, 0, 0), (100, 100)))):
    fact('fit persp %d' % i, fit('PERSP', shift, rot, res)); fact('fit ortho %d' % i, fit('ORTHO', shift, rot, (500, 500)))
O.wm.read_factory_settings(); o = D.objects['Cube']
fact('em', [o.update_from_editmode(), o.local_view_get(None) if False else False])
O.wm.read_factory_settings(); t = D.materials['Material'].node_tree; g = D.node_groups.new('G', 'ShaderNodeTree'); inner = D.node_groups.new('H', 'ShaderNodeTree'); g.nodes.new('ShaderNodeGroup').node_tree = inner
n = t.nodes.new('ShaderNodeGroup'); n.node_tree = g
fact('tree', [t.contains_tree(g), t.contains_tree(inner), g.contains_tree(t), inner.contains_tree(g)])
c = t.nodes.new('ShaderNodeOutputMaterial'); c.target = 'CYCLES'; c.name = 'Cy'
fact('output', [t.get_output_node(k).name for k in ('ALL', 'EEVEE', 'CYCLES')])
