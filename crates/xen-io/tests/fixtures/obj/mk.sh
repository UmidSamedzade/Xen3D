# Regenerates the OBJ reference dumps; BLENDER names the Blender 5.2 executable.
"$BLENDER" -b --factory-startup --python ../dump_scene.py -- obj full.obj full.json obj groups.obj groups.json obj mats.obj mats.json
"$BLENDER" -b --factory-startup --python ../dump_scene.py -- obj groups.obj groups_opts.json use_split_groups=true import_vertex_groups=true forward_axis=X up_axis=Z global_scale=2.0
"$BLENDER" -b --factory-startup --python ../dump_scene.py -- obj groups.obj groups_vg.json import_vertex_groups=true
