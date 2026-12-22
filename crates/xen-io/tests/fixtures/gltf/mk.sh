# Regenerates the glTF files and Blender's reference dumps; BLENDER names the Blender 5.2 executable.
python -I make.py
"$BLENDER" -b --factory-startup --python ../dump_scene.py -- gltf static.glb static.json gltf skin.gltf skin.json gltf moved.glb moved.json
