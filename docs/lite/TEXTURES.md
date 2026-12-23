# UVs, materials and baking
```python
import xen3d as x
from xen3d import bake, mesh as m, render, uv

part = uv.smart(m.smooth(m.bevel(m.box((.2, .1, .05)), m.edges_where(m.box((.2, .1, .05)), angle=30), .004, 3)))     # UVs last: cuts and bevels change them
print(uv.stats(part)["overlap"], uv.stats(part)["coverage"])
s = x.Scene()
s.add("Part", part, materials=[x.Material("Paint", "#b3452c", roughness=.4, bump=.1, bump_scale=300)])
maps = bake.bake(s, "Part", (), ("color", "roughness", "normal", "ao"), size=1024, folder="tex")                        # its own material into pictures
render.contact_sheet(s, "sheet.png")
```
- `uv.smart(mesh)` cuts by angle, `uv.unwrap(mesh)` follows seams (`m.name_edges(mesh, "seam", edges)`), `uv.project` boxes or planes, `uv.pack` and `uv.even` fill the square and even out the density. `margin` is the same gap in all of them, a fraction of the square's side.
- From a detailed mesh onto a light one: `bake.bake(s, "Low", ["High"], ("normal", "ao"), size=2048, folder="tex")`, or
  `XEN bake a.xen --low Low --high High --maps normal,ao,diffuse,roughness --size 2048 --out textures`. The cage is fitted to what the detailed mesh stands out (`cage_extrusion=` or `--extrusion` sets it, in metres); warnings tell of texels that missed. `bake.orm` packs ambient occlusion, roughness and metal into one picture.
- `x.Material(name, color, roughness=, metallic=, emission=, transmission=, coat=, texture=, normal_map=, orm=, nodes=)`; `nodes(tree)` builds any graph with Blender's node names. Files know only numbers and pictures: what `bump=` and `nodes=` make must be baked before `.glb` or `.fbx`; the export names what it cannot hold. `orm=` carries ambient occlusion into `.glb` too.
- Look at the result with `XEN render part.xen --view left34 --out part.png`. `XEN sheet --style material` is quick but shows only colours, colour pictures and emission, **not** normal maps, bump, roughness and metal pictures or coat; it says so (`--style uv` shows stretching). `XEN check` judges a UV map where a picture uses it; `XEN check part.xen --uv` judges every map for a bake: overlap, corners outside the square, uneven density, faces without UVs.
