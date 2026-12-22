"""A drilled, bevelled bracket with a knob: modelling, checking, UVs, a picture and export, without Blender.

    xen run examples/bracket.py -- out
"""
import os, sys
import xen3d as x
from xen3d import mesh as m, render, uv

out = sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv else "out"
os.makedirs(out, exist_ok=True)

# Metres. A plate with its two front corners rounded and a wall at the back, drilled in one call.
corners = [(-.05, -.03), (.05, -.03), (.05, .03), (-.05, .03)]
plate = m.extrude(m.round_corners(corners, [.008, .008, 0, 0]), .008)
wall = m.transform(m.box((.10, .008, .05)), move=(0, .026, .029))
body = m.union(plate, wall)
holes = [m.transform(m.cylinder(.004, .05, 48), move=(px, -.012, 0)) for px in (-.035, 0, .035)]
body = m.cut(body, *holes)
body = m.bevel(body, m.edges_where(body, angle=40), .0012, 3)
body = m.smooth(body, 35)

knob = m.revolve([(0, 0), (.012, 0), (.012, .004), (.009, .007), (.009, .014), (.007, .016), (0, .016)], segments=72)
knob = m.smooth(m.transform(knob, move=(0, .021, .036), rotate=(90, 0, 0)), 35)

for name, part in (("body", body), ("knob", knob)):
    report = x.check(part, closed=True, uv=False)
    print(name, m.facts(part)["volume"], "problems:", report.problems)

body, knob = uv.smart(body), uv.smart(knob)
print("body UVs:", {k: v for k, v in uv.stats(body).items() if k in ("coverage", "overlap")})

scene = x.Scene()
scene.add("body", body, materials=[x.Material("steel", "#8a8f98", metallic=1.0, roughness=.32)])
scene.add("knob", knob, materials=[x.Material("orange", "#c8501e", roughness=.4)])
render.contact_sheet(scene, os.path.join(out, "bracket_sheet.png"))
render.render(scene, ["hero"], samples=96, path=os.path.join(out, "bracket.png"))
x.export(scene, os.path.join(out, "bracket.glb"))
