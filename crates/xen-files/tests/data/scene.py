# Blender 5.2.1: makes scene.abc (tests/abc.rs) and other files of the same scene. blender -b -P scene.py -- OUTDIR
import bpy,sys,math,numpy as np
from mathutils import Matrix
D=bpy.data; bpy.ops.wm.read_factory_settings(use_empty=True); sc=bpy.context.scene; col=sc.collection
W=D.worlds.new('World'); sc.world=W; W.use_nodes=True; W.node_tree.nodes['Background'].inputs[0].default_value=(.1,.2,.3,1); W.node_tree.nodes['Background'].inputs[1].default_value=.5
def obj(n,d,loc=(0,0,0)): o=D.objects.new(n,d); col.objects.link(o); o.location=loc; return o
img=D.images.new('Tex',4,4); img.pixels=[i/64 for i in range(64)]; img.filepath_raw=sys.argv[-1]+'/tex.png'; img.file_format='PNG'; img.save()
m=D.materials.new('Paint'); m.use_nodes=True; nt=m.node_tree; b=nt.nodes['Principled BSDF']; t=nt.nodes.new('ShaderNodeTexImage'); t.image=img; nt.links.new(t.outputs[0],b.inputs['Base Color']); b.inputs['Roughness'].default_value=.3; b.inputs['Metallic'].default_value=.7
uvn=nt.nodes.new('ShaderNodeUVMap'); uvn.uv_map='UVMap'; mp=nt.nodes.new('ShaderNodeMapping'); mp.inputs['Scale'].default_value=(2,3,1); nt.links.new(uvn.outputs[0],mp.inputs[0]); nt.links.new(mp.outputs[0],t.inputs[0])
nm=nt.nodes.new('ShaderNodeNormalMap'); t2=nt.nodes.new('ShaderNodeTexImage'); t2.image=img; nt.links.new(t2.outputs[0],nm.inputs[1]); nt.links.new(nm.outputs[0],b.inputs['Normal'])
m2=D.materials.new('Flat'); m2.use_nodes=True; m2.node_tree.nodes['Principled BSDF'].inputs[0].default_value=(1,0,0,1); m2.node_tree.nodes['Principled BSDF'].inputs['Alpha'].default_value=.5; m2.node_tree.nodes['Principled BSDF'].inputs['Emission Color'].default_value=(0,1,0,1);  m2.node_tree.nodes['Principled BSDF'].inputs['Emission Strength'].default_value=2
bpy.ops.mesh.primitive_cube_add(); c=bpy.context.object; c.name='Cube A'; me=c.data; me.name='CubeMesh'; me.materials.append(m); me.materials.append(m2); me.polygons[2].material_index=1; c.rotation_euler=(.1,.2,.3); c.location=(1,2,3); c.scale=(1,2,1); c['prop']=5; c['text']='hi'; me['mprop']=2.5
for p in me.polygons: p.use_smooth=p.index%2==0
me.attributes.new('Col','FLOAT_COLOR','CORNER'); [setattr(x,'color',(i/24,.5,.25,1)) for i,x in enumerate(me.color_attributes[0].data)]
me.attributes.new('val','FLOAT','POINT'); me.attributes.new('fint','INT','FACE'); me.attributes.new('vec','FLOAT_VECTOR','POINT'); cr=me.attributes.new('crease_edge','FLOAT','EDGE'); cr.data[0].value=.5; me.attributes.new('bcol','BYTE_COLOR','POINT')
ch=obj('Child',D.meshes.new('ChildM'),(0,0,1)); ch.data.from_pydata([(0,0,0),(1,0,0),(1,1,0),(0,1,0),(3,3,3)],[(3,4)],[(0,1,2,3)]); ch.parent=c
sub=obj('Subd',D.meshes.new('SubM')); sub.data.from_pydata([(0,0,0),(1,0,0),(1,1,0),(0,1,0)],[],[(0,1,2,3)]); sub.modifiers.new('s','SUBSURF')
ca=D.cameras.new('Cam'); co=obj('Camera',ca,(5,5,5)); ca.lens=35; ca.dof.use_dof=True; ca.dof.focus_distance=4; ca.shift_x=.1
co2=D.cameras.new('Ortho'); co2.type='ORTHO'; co2.ortho_scale=4; obj('OrthoCam',co2)
for k in ('POINT','SUN','SPOT','AREA'):
    l=D.lights.new('L'+k,k); l.energy=100 if k!='SUN' else 3; l.color=(1,.5,.25); obj('Light '+k,l,(2,0,0))
    if k=='SPOT': l.spot_size=1; l.spot_blend=.3
    if k=='AREA': l.shape='RECTANGLE'; l.size=2; l.size_y=3
    if k in('POINT','SPOT'): l.shadow_soft_size=.2
    if k=='SUN': l.angle=.02
cu=D.curves.new('Bez','CURVE'); cu.dimensions='3D'; s=cu.splines.new('BEZIER'); s.bezier_points.add(2)
for i,p in enumerate(s.bezier_points): p.co=(i,i*i,0); p.handle_left_type=p.handle_right_type='AUTO'
cu.bevel_depth=.1; obj('BezOb',cu); cu2=D.curves.new('Nur','CURVE'); cu2.dimensions='3D'; s=cu2.splines.new('NURBS'); s.points.add(4); [setattr(p,'co',(i,i%2,0,1)) for i,p in enumerate(s.points)]; s.use_endpoint_u=True; obj('NurOb',cu2)
h=D.hair_curves.new('Hair'); h.add_curves([3,4]); [setattr(p,'position',(i,0,i*i)) for i,p in enumerate(h.points)]; obj('HairOb',h)
bpy.ops.object.select_all(action='DESELECT'); g=obj('Pts',D.meshes.new('pp')); g.data.from_pydata([(0,0,0),(1,2,3)],[],[]); g.select_set(True); bpy.context.view_layer.objects.active=g; bpy.ops.object.convert(target='POINTCLOUD')
# armature
ar=D.armatures.new('Arm'); ao=obj('Rig',ar); bpy.context.view_layer.objects.active=ao; bpy.ops.object.mode_set(mode='EDIT'); b1=ar.edit_bones.new('Root'); b1.head=(0,0,0); b1.tail=(0,0,1); b2=ar.edit_bones.new('Tip'); b2.head=(0,0,1); b2.tail=(0,.3,2); b2.parent=b1; b2.use_connect=True; bpy.ops.object.mode_set(mode='OBJECT')
bpy.ops.mesh.primitive_cylinder_add(vertices=6,depth=2,location=(0,0,1)); sk=bpy.context.object; sk.name='Skin'; sk.parent=ao; sk.modifiers.new('a','ARMATURE').object=ao
for n in('Root','Tip'): vg=sk.vertex_groups.new(name=n); [vg.add([v.index],1.0 if (v.co.z>0)==(n=='Tip') else .25,'REPLACE') for v in sk.data.vertices]
sk.shape_key_add(name='Basis'); k=sk.shape_key_add(name='Fat'); [setattr(x,'co',x.co*1.5) for x in k.data]; k.value=.2
pb=ao.pose.bones['Tip']; pb.rotation_mode='XYZ'
for f,a in((1,0),(5,1)): pb.rotation_euler.x=a; pb.keyframe_insert('rotation_euler',frame=f); k.value=a; k.keyframe_insert('value',frame=f); c.location.x=a; c.keyframe_insert('location',frame=f)
ic=D.collections.new('Inst'); io=D.objects.new('InstMesh',me); ic.objects.link(io); e=obj('Instancer',None,(0,5,0)); e.instance_type='COLLECTION'; e.instance_collection=ic
sc.frame_start=1; sc.frame_end=5; sc.frame_set(1)
o=sys.argv[-1]; bpy.context.preferences.filepaths.save_version=0; bpy.ops.wm.save_as_mainfile(filepath=o+'/s.blend',compress=False,copy=True)
bpy.ops.wm.usd_export(filepath=o+'/s.usda',export_hair=True); bpy.ops.wm.usd_export(filepath=o+'/anim.usdc',export_animation=True,export_hair=True); bpy.ops.wm.usd_export(filepath=o+'/inst.usda',use_instancing=True)
bpy.ops.wm.alembic_export(filepath=o+'/s.abc'); bpy.ops.export_scene.gltf(filepath=o+'/s.glb')
