"""A watering can: hollow, with spout and handle blended into one skin.

    xen build examples/watering_can.py --max-tris 30000
"""
import xen3d as x
from xen3d import mesh as m

body = m.revolve([(0, 0), (.075, 0, .012), (.07, .15, .01), (.05, .16), (0, .16)])
spout = m.tube([(.03, 0, .03), (.12, 0, .07, "~"), (.2, 0, .19)], (.017, .012, .009))
grip = m.tube([(-.06, 0, .13), (-.13, 0, .15, .03), (-.13, 0, .04, .03), (-.06, 0, .03)], .007)
can = m.fuse(body, spout, grip, radius=.008)
can = m.cut(can, m.revolve([(0, .003), (.072, .003, .009), (.067, .149, .008), (.047, .157), (.047, .2), (0, .2)]),
            m.tube([(.03, 0, .03), (.12, 0, .07, "~"), (.2, 0, .19), (.22, 0, .22)], (.014, .009, .0065, .0065)))
s = x.Scene()
s.add("Can", m.smooth(can), materials=[x.Material("Enamel", "#2f7a68", roughness=.22, coat=.6)])
