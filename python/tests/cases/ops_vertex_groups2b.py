import bpy
D, C, O = bpy.data, bpy.context, bpy.ops
O.mesh.primitive_grid_add(x_subdivisions=2, y_subdivisions=1); o = C.object
def names(a, b):
    o.vertex_groups.clear(); o.vertex_groups.new(name=a).add([0], .5, 'REPLACE')
    if b != a: o.vertex_groups.new(name=b)
    O.object.vertex_group_mirror(mirror_weights=False, all_groups=True)
    return [o.vertex_groups[g.group].name for g in o.data.vertices[0].groups]
pairs = [('L','R'), ('a.L','a.R'), ('a.R.001','a.L.001'), ('L.a','R.a'), ('R_b','L_b'), ('b-l','b-r'), ('b r','b l'), ('left','right'), ('Right','Left'), ('armLEFT','armRIGHT'), ('RightArm','LeftArm'), ('leftarm','rightarm'), ('Lx','Rx'), ('a.left.003','a.right.003'), ('aleftb','arightb'), ('c.Left','c.Right'), ('l.x','r.x'), ('x_r','x_l'), ('LEFT_x','RIGHT_x'), ('a.l.b','a.r.b'), ('.L', '.R'), ('a.L.b.R', 'a.L.b.L'), ('mid', 'mid'), ('left.L', 'right.L'), ('left.L', 'left.R')]
for a, b in pairs: fact('flip %s %s' % (a, b), names(a, b))
