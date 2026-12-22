# Regenerates the PLY and STL reference dumps; BLENDER names the Blender 5.2 executable.
"$BLENDER" -b --factory-startup --python ../dump_scene.py -- ply a.ply a.ply.json ply b.ply b.ply.json stl a.stl a.stl.json stl b.stl b.stl.json
"$BLENDER" -b --factory-startup --python ../dump_scene.py -- stl a.stl facet.stl.json use_facet_normal=true global_scale=2.0 forward_axis=NEGATIVE_Z up_axis=Y
