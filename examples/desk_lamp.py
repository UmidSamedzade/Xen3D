"""A desk lamp with two jointed arms, a spun shade and a glowing bulb.

    xen build examples/desk_lamp.py --max-tris 40000
"""
import numpy as np
import xen3d as x
from xen3d import mesh as m

paint = x.Material("Paint", "#d9482b", roughness=.3, coat=.5)
steel = x.Material("Steel", "#b4b8bd", roughness=.25, metallic=1)
dark = x.Material("Rubber", "#1c1d20", roughness=.6)
glow = x.Material("Bulb", "#fff1d6", emission="#ffd9a0", emission_strength=6)

s = x.Scene()
s.add("Base", m.revolve([(0, 0), (.09, 0, .004), (.09, .016, .008), (.02, .024, .01), (.014, .045, .003), (0, .045)]), materials=[paint])

foot, elbow, head = (0, 0, .055), (-.11, 0, .27), (.11, 0, .42)
for name, a, b in (("Lower arm", foot, elbow), ("Upper arm", elbow, head)):
    for side, y in (("left", -.012), ("right", .012)):
        s.add(f"{name} {side}", m.bar((a[0], y, a[2]), (b[0], y, b[2]), .0042, rounding=.002), materials=[steel])
for name, p in (("Foot joint", foot), ("Elbow joint", elbow), ("Head joint", head)):
    pin = m.revolve([(0, -.021), (.013, -.021, .003), (.013, .021, .003), (0, .021)])
    s.add(name, m.transform(pin, move=p, rotate=(90, 0, 0)), materials=[dark])

aim = np.array([.55, 0, -.84]); aim /= np.linalg.norm(aim)
shade = m.revolve([(0, 0), (.022, 0, .006), (.026, .035, .012), (.07, .1)], wall=.0018, rim=.0022)
s.add("Shade", m.place(shade, np.array(head) + aim * .008, z=aim), materials=[paint])
s.add("Bulb", m.place(m.transform(m.sphere(.024), move=(0, 0, .062)), np.array(head) + aim * .008, z=aim), materials=[glow])
s.add("Socket", m.place(m.transform(m.cylinder(.013, .042), move=(0, 0, .022)), np.array(head) + aim * .008, z=aim), materials=[dark])
