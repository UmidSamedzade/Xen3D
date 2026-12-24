"""Everyday jobs, timed in milliseconds inside a running program; the same file runs in Blender and in Xen3D.
  blender -b --factory-startup --python tests/speed/everyday.py -- out.json"""
import bpy,bmesh,time,math,sys,json
import numpy as np
P=time.perf_counter; R={}
def obj(me): o=bpy.data.objects.new('o',me); bpy.context.scene.collection.objects.link(o); return o
def sphere(seg,rings):
    u=np.arange(seg)*2*math.pi/seg; v=np.arange(1,rings)*math.pi/rings
    p=np.stack([np.outer(np.sin(v),np.cos(u)),np.outer(np.sin(v),np.sin(u)),np.outer(np.cos(v),np.ones(seg))],-1).reshape(-1,3); p=np.vstack([p,[[0,0,1],[0,0,-1]]]); p*=1+.05*np.sin(p[:,:1]*9)*np.sin(p[:,1:2]*11); n=len(p); f=[]
    for i in range(rings-2):
        for j in range(seg): k=(j+1)%seg; f.append((i*seg+j,(i+1)*seg+j,(i+1)*seg+k,i*seg+k))
    f+=[(n-2,j,(j+1)%seg) for j in range(seg)]+[(n-1,(rings-2)*seg+(j+1)%seg,(rings-2)*seg+j) for j in range(seg)]
    me=bpy.data.meshes.new('s'); me.from_pydata(p.tolist(),[],f); return me
def job(n,make,run,k=3):
    t=[]
    for _ in range(k): s=make(); a=P(); run(s); t.append(P()-a)
    R[n]=min(t)*1e3
def edit(f):
    def g(me): o=obj(me.copy()); bpy.context.view_layer.objects.active=o; [x.select_set(x==o) for x in bpy.context.scene.objects]; bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); f(); bpy.ops.object.mode_set(mode='OBJECT'); bpy.data.objects.remove(o)
    return g
def mod(k,**kw):
    def g(me): o=obj(me.copy()); m=o.modifiers.new('m',k); [setattr(m,a,b) for a,b in kw.items()]; x=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh(); len(x.vertices); bpy.data.objects.remove(o)
    return g
S,B=sphere(128,64),sphere(512,256); same=lambda m:lambda:m
job('new mesh 131k faces from lists',lambda:None,lambda s:sphere(512,256))
job('smart uv 131k',same(B),edit(lambda:bpy.ops.uv.smart_project(island_margin=.003)))
job('unwrap 8k',same(S),edit(lambda:bpy.ops.uv.unwrap(method='ANGLE_BASED')))
job('edit bevel 8k',same(S),edit(lambda:bpy.ops.mesh.bevel(offset=.002,segments=2)))
job('edit subdivide 131k',same(B),edit(lambda:bpy.ops.mesh.subdivide(number_cuts=1)))
job('edit extrude 131k',same(B),edit(lambda:bpy.ops.mesh.extrude_region_shrink_fatten(TRANSFORM_OT_shrink_fatten={'value':.1})))
job('edit inset 8k individual',same(S),edit(lambda:bpy.ops.mesh.inset(thickness=.002,use_individual=True)))
job('edit triangulate 131k',same(B),edit(lambda:bpy.ops.mesh.quads_convert_to_tris()))
for k,kw in (('SOLIDIFY',{'thickness':.02}),('MIRROR',{}),('ARRAY',{'count':5}),('TRIANGULATE',{}),('WELD',{'merge_threshold':.001}),('REMESH',{'mode':'VOXEL','voxel_size':.02}),('SMOOTH',{'iterations':10}),('WIREFRAME',{}),('SCREW',{}),('SIMPLE_DEFORM',{}),('DISPLACE',{'strength':.1}),('WEIGHTED_NORMAL',{})): job(k.lower()+' 131k',same(B),mod(k,**kw))
def loop(me):
    bm=bmesh.new(); bm.from_mesh(me)
    for v in bm.verts: v.co*=1.01
    n=sum(1 for f in bm.faces if f.normal.z>.5); bm.free()
job('bmesh python loop 8k',same(S),loop)
def many(_):
    for i in range(200): bpy.ops.mesh.primitive_cube_add(location=(i,0,0)); bpy.context.object.name='c%d'%i
job('200 cube operators',same(0),many,1)
def nodes(_):
    for i in range(100):
        m=bpy.data.materials.new('m'); m.use_nodes=True; t=m.node_tree; n=t.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value=5; t.links.new(n.outputs[0],t.nodes['Principled BSDF'].inputs['Base Color'])
job('100 node materials',same(0),nodes,1)
import os,tempfile; d=tempfile.mkdtemp()
job('save .blend',same(0),lambda s:bpy.ops.wm.save_as_mainfile(filepath=d+'/a.blend')); job('export glb',same(0),lambda s:bpy.ops.export_scene.gltf(filepath=d+'/a.glb')); job('export obj',same(0),lambda s:bpy.ops.wm.obj_export(filepath=d+'/a.obj'))
job('open .blend',same(0),lambda s:bpy.ops.wm.open_mainfile(filepath=d+'/a.blend'))
json.dump(R,open(sys.argv[sys.argv.index('--')+1],'w'))
