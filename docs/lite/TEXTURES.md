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
- `uv.smart(mesh)` cuts by angle, `uv.unwrap(mesh)` follows seams (`m.name_edges(mesh, "seam", edges)`), `uv.project` boxes or planes, `uv.pack` and `uv.even` fill the square and even out the density.
- From a detailed mesh onto a light one: `bake.bake(s, "Low", ["High"], ("normal", "ao"), size=2048, folder="tex")`, or
  `XEN bake a.xen --low Low --high High --maps normal,ao,diffuse,roughness --size 2048 --out textures`. `bake.orm` packs ambient occlusion, roughness and metal into one picture.
- `x.Material(name, color, roughness=, metallic=, emission=, transmission=, coat=, texture=, normal_map=, orm=, nodes=)`; `nodes(tree)` builds any graph with Blender's node names.
- Look at the result with `XEN sheet part.xen --style material` (`uv` shows stretching). `XEN check` reports overlap, wasted space and faces without UVs.
