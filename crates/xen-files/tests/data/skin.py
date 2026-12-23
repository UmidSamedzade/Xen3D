# Blender 5.2.1: makes skin.usda and prints where the skin ends up (tests/usd.rs). blender -b -P skin.py -- OUTDIR
import bpy,sys,math
D=bpy.data; bpy.ops.wm.read_factory_settings(use_empty=True); sc=bpy.context.scene; col=sc.collection; o=sys.argv[-1]
def obj(n,d,loc=(0,0,0)): x=D.objects.new(n,d); col.objects.link(x); x.location=loc; return x
img=D.images.new('Env',8,4,float_buffer=True); img.pixels=[(i%7)/7 for i in range(128)]; img.filepath_raw=o+'/env.exr'; img.file_format='OPEN_EXR'; img.save()
W=D.worlds.new('World'); sc.world=W; nt=W.node_tree; e=nt.nodes.new('ShaderNodeTexEnvironment'); e.image=img; mp=nt.nodes.new('ShaderNodeMapping'); mp.inputs['Rotation'].default_value=(0,0,.5); tc=nt.nodes.new('ShaderNodeTexCoord'); nt.links.new(tc.outputs['Generated'],mp.inputs[0]); nt.links.new(mp.outputs[0],e.inputs[0]); nt.links.new(e.outputs[0],nt.nodes['Background'].inputs[0])
ar=D.armatures.new('Arm'); ao=obj('Rig',ar); bpy.context.view_layer.objects.active=ao; bpy.ops.object.mode_set(mode='EDIT'); b1=ar.edit_bones.new('Root'); b1.head=(0,0,0); b1.tail=(0,0,1); b2=ar.edit_bones.new('Tip'); b2.head=(0,0,1); b2.tail=(0,.3,2); b2.parent=b1; bpy.ops.object.mode_set(mode='OBJECT')
ao.location=(5,0,0); ao.rotation_euler=(0,0,1); ao.scale=(2,2,2)
bpy.ops.mesh.primitive_cylinder_add(vertices=6,depth=2,location=(0,0,1)); sk=bpy.context.object; sk.name='Skin'; sk.parent=ao; sk.modifiers.new('a','ARMATURE').object=ao
for n in('Root','Tip'): vg=sk.vertex_groups.new(name=n); [vg.add([v.index],1.0 if (v.co.z>0)==(n=='Tip') else .25,'REPLACE') for v in sk.data.vertices]
pb=ao.pose.bones['Tip']; pb.rotation_mode='XYZ'; pb.rotation_euler.x=.5
bpy.ops.mesh.primitive_cube_add(location=(0,-5,0)); c=bpy.context.object; c.name='Keyed'; c.shape_key_add(name='Basis'); k=c.shape_key_add(name='Big'); [setattr(x,'co',x.co*2) for x in k.data]; k.value=.3
# faces with several materials, one never used; alpha from a picture
m=D.materials.new('Al'); nt=m.node_tree; t=nt.nodes.new('ShaderNodeTexImage'); t.image=img; b=nt.nodes['Principled BSDF']; nt.links.new(t.outputs[1],b.inputs['Alpha']); sp=nt.nodes.new('ShaderNodeSeparateColor'); nt.links.new(t.outputs[0],sp.inputs[0]); nt.links.new(sp.outputs[1],b.inputs['Roughness']); nt.links.new(sp.outputs[2],b.inputs['Metallic']); c.data.materials.append(m)
bpy.context.view_layer.update(); bpy.context.preferences.filepaths.save_version=0; bpy.ops.wm.save_as_mainfile(filepath=o+'/t3.blend',compress=False,copy=True); bpy.ops.wm.usd_export(filepath=o+'/t3.usda')
dg=bpy.context.evaluated_depsgraph_get(); ev=sk.evaluated_get(dg); print('EV skin',[[round(x,4) for x in ev.matrix_world@v.co] for v in list(ev.data.vertices)[:3]])
