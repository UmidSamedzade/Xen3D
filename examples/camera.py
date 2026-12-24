"""A rangefinder camera: plates, cuts, bevels, a turned lens and knurled dials.

    xen build examples/camera.py --max-tris 60000
"""
import xen3d as x
from xen3d import mesh as m

leather = x.Material("Leather", "#1d1a19", roughness=.65, bump=.6, bump_scale=900)
chrome = x.Material("Satin chrome", "#c9ccd0", roughness=.28, metallic=1)
black = x.Material("Black paint", "#101114", roughness=.35)
glass = x.Material("Lens glass", "#1a2440", roughness=.02, metallic=.6, coat=1)
red = x.Material("Red dot", "#c01818", roughness=.3)

s = x.Scene()
shape = m.rounded_rect(.136, .034, .016)
s.add("Body", m.transform(m.plate(shape, .052, .0005), move=(0, 0, .009)), materials=[leather])
s.add("Bottom plate", m.plate(shape, .009, .0004, .002), materials=[chrome])
top = m.transform(m.plate(shape, .017, .0022, .0004), move=(0, 0, .061))
window = lambda px, w, h: m.transform(m.box((w, .006, h)), move=(px, -.0175, .0705))
top = m.cut(top, window(.040, .016, .010), window(-.012, .009, .006))
s.add("Top plate", m.smooth(top), materials=[chrome])
for name, px, w, h in (("Viewfinder", .040, .0158, .0098), ("Rangefinder", -.012, .0088, .0058)):
    s.add(name, m.transform(m.box((w, .002, h)), move=(px, -.0146, .0705)), materials=[glass])

def front(mesh, px=0, pz=.036):                      # turned about Z, then faced to the front of the camera
    return m.transform(mesh, move=(px, -.0165, pz), rotate=(90, 0, 0))

def dial(radius, height, teeth):                     # a knurled ring: small grooves cut out of a turned disc
    disc = m.revolve([(0, 0), (radius, 0, .0004), (radius, height, .0006), (0, height)])
    groove = m.transform(m.cylinder(radius * .055, height * 3, segments=8), move=(radius * 1.02, 0, 0))
    return m.smooth(m.cut(disc, m.radial(groove, teeth)))

s.add("Mount", front(m.revolve([(0, -.002), (.0265, -.002), (.0265, .004, .0008), (0, .004)])), materials=[chrome])
s.add("Focus ring", front(m.transform(dial(.0245, .011, 48), move=(0, 0, .0035))), materials=[black])
s.add("Barrel", front(m.revolve([(0, .014), (.0215, .014), (.0215, .022, .0006), (.0195, .022), (.0195, .031, .0008), (.0165, .031), (.0135, .0245), (0, .0245)])), materials=[chrome])
s.add("Lens", front(m.revolve([(0, .0235), (.0137, .0235), (.0137, .0247), (.009, .0265, "~"), (0, .0275)])), materials=[glass])
s.add("Red dot", front(m.revolve([(0, -.001), (.0025, -.001), (.0025, .0012, .0004), (0, .0012)]), .0, .0655), materials=[red])

on_top = lambda mesh, px: m.transform(mesh, move=(px, 0, .0775))
s.add("Speed dial", on_top(dial(.0095, .006, 40), -.030), materials=[chrome])
s.add("Rewind knob", on_top(dial(.0085, .008, 36), .052), materials=[chrome])
s.add("Shutter collar", on_top(m.revolve([(0, 0), (.0065, 0), (.0065, .003, .0006), (0, .003)]), -.052), materials=[chrome])
s.add("Shutter button", on_top(m.revolve([(0, .0025), (.0036, .0025), (.0036, .0056, .001), (0, .0056)]), -.052), materials=[chrome])
shoe = m.sheet(m.rounded_rect(.020, .018, .0008), .0012)
s.add("Accessory shoe", on_top(shoe, .008), materials=[black])
