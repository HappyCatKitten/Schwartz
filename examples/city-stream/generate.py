#!/usr/bin/env python3
"""An original 4 km square streaming fixture. No UE project or downloaded assets required."""

import argparse
from pathlib import Path
import sys
import tempfile

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.agent.city_cook import Cook
from tools.agent.city import player
from tools.agent.project import write
from tools.surface_cook import box, vertices


def facade(cook, seed):
    """Four floors of window bays with metal frames, blinds, roughness and occupied rooms."""
    rng = np.random.default_rng(seed)
    side = cook.side
    y, x = np.indices((side, side))
    u, v = x * 4 / side % 1, y * 4 / side % 1
    bay = (x * 4 // side) + (y * 4 // side) * 4
    brick = seed % 5 in (0, 3)
    wall = np.array([[195, 164, 135], [76, 90, 101], [134, 139, 142],
                     [160, 97, 69], [188, 184, 164]])[seed % 5]
    glass = np.array([[50, 80, 95], [36, 76, 104], [59, 86, 91], [43, 61, 70]])[seed % 4]
    panes = (abs(u - 0.5) < (.32 if brick else .478)) & (abs(v - .5) < (.34 if brick else .44))
    bars = (abs(u - 0.5) < .02) | ((v > .68) & (v < .715))
    panes &= ~bars
    shade = rng.uniform(.68, 1.36, 16)[bay]
    blinds = (v > rng.uniform(.5, 1.6, 16)[bay]) & panes
    windows = (shade * (.74 + v * .48))[..., None] * glass
    windows[blinds] *= 1.48
    rgb = np.where(panes[..., None], windows, wall)
    rgb[(v > .93) | (v < .06)] *= .6
    rgb += rng.normal(0, 2.1, x.shape)[..., None]
    a = np.empty((side, side, 4), np.uint8)
    a[..., :3] = np.clip(rgb, 0, 255)
    a[..., 3] = np.where(panes, 216, 248)
    b = np.full_like(a, 128)
    b[..., 2] = np.where(panes, 48, 171)
    b[..., 3] = np.where(panes, 132, 22)
    b[..., 0] = np.where(u < .04, 89, np.where(u > .96, 167, 128))
    c = np.zeros_like(a)
    c[..., 3] = 255
    c[(rng.random(16)[bay] < .11) & panes, :3] = [255, 188, 90]
    return cook.material([1., 1., 1., cook.layer([a, b, c]), .7, 1., 1., .65, 0, 0, 1., 1.])


def solid(cook, rgb, rough=.62, metal=0, glow=0):
    return cook.material([*rgb, -1, 1, rough, metal, glow, 0, 0, 1, 1])


# Reuse a single unit box with per-face UV directions so all facades have upright windows.
template, indices = box(np.zeros(3), np.full(3, .5))
p = template["POSITION"]
n = template["NORMAL"]
horizontal = np.column_stack((n[:, 2], np.zeros(len(n)), -n[:, 0]))
horizontal[abs(n[:, 1]) > .5] = [1., 0., 0.]
template["TANGENT"] = np.column_stack((horizontal, -np.ones(len(n))))
unit, indices = vertices(template, indices, 0)


class Parts:
    def __init__(self):
        self.items = []
        self.materials = []

    def block(self, pos, size, mat, texture=False, taper=None):
        if mat not in self.materials:
            self.materials.append(mat)
        v = unit.copy()
        local = p * size
        if taper:
            roof = local[:, 1] > 0
            for dim, ratio in zip((0, 2), taper):
                local[roof, dim] *= ratio
                v[:, 4] += abs(n[:, dim]) * (1.-ratio) * size[dim] * .5 / size[1]
            v[:, 3:6] /= np.linalg.norm(v[:, 3:6], axis=1, keepdims=True)
        v[:, :3] = pos + local
        if texture:
            v[:, 6] = (local * horizontal).sum(axis=1) / 12
            v[:, 7] = local[:, 1] / 14
        v[:, 11] = 32 + self.materials.index(mat)
        self.items.append(v)

    def mesh(self, cook):
        ix = np.vstack([indices + i * len(unit) for i in range(len(self.items))])
        return cook.model(np.vstack(self.items), ix, self.materials)


def tower(cook, seed):
    rng = np.random.default_rng(seed + 500)
    glass = facade(cook, seed)
    rim = solid(cook, [.36, .34, .29] if seed % 3 else [.18, .2, .22], .42, .28)
    dark = solid(cook, [.045, .06, .075], .47, .44)
    silver = solid(cook, [.52, .55, .54], .31, .48)
    width, length = rng.uniform(27., 36., 2)
    floors = 6 + int((seed % 64) ** 1.09 * .61)
    h = floors * 3.5
    art = Parts()
    art.block([0, 2.7, 0], [width+.5, 5.4, length+.5], dark)
    art.block([0, 3.2, 0], [width+2.2, .35, length+2.2], rim)
    art.block([0, 3.83, 0], [width+1, 1.16, length+1], glass, True)
    height = 5.4
    for i, rise in enumerate((h * .72, h * .28) if seed % 3 else (h,)):
        if i:
            width -= rng.uniform(3., 8.)
            length -= rng.uniform(2., 6.)
        art.block([0, height+rise/2, 0], [width, rise, length], glass, True)
        if seed % 4 in (0, 1):
            for x in (-width/2, width/2):
                for z in (-length/2, length/2):
                    art.block([x, height+rise/2, z], [1., rise+.6, 1.], rim)
        if seed % 4 == 2:
            for x in np.linspace(-width*.45, width*.45, 5):
                art.block([x, height+rise/2, 0], [.45, rise, length+.9], silver)
        step = 10.5 if seed % 5 == 1 else 24.5
        for y in np.arange(step, rise-1., step):
            art.block([0, height+y, 0], [width+.8, .65, length+.8], rim)
        height += rise
        art.block([0, height, 0], [width+1., .8, length+1.], rim)
        art.block([0, height+.52, 0], [width-.8, .35, length-.8], dark)
    art.block([0, height+2.1, 0], [width*.54, 4., length*.47], rim)
    art.block([0, height+4.1, 0], [width*.54+.35, .35, length*.47+.4], silver)
    for i in range(3):
        art.block([width*.36, height+1.3, (i-1)*3.1], [2.4, 1.4, 2.6], silver)
    if seed % 7 == 0:
        art.block([1.5, height+10, -1.], [.4, 19, .4], dark)
        art.block([1.5, height+19.5, -1.], [.55, .6, .55], solid(cook, [.9, .06, .01], glow=3))
    return art.mesh(cook)


def street(cook):
    road = solid(cook, [.038,.044,.052],.77)
    concrete = solid(cook, [.34,.32,.28],.75)
    edge = solid(cook, [.73,.72,.68])
    ochre = solid(cook, [.9,.46,.05])
    street = Parts()
    street.block([0, -.26, 0], [100., .52, 100.], road)
    street.block([0, .1, 0], [83., .2, 83.], concrete)
    for side in (-1, 1):
        for axis in (0, 2):
            def stripe(x, z, w, d, material):
                pos, size = [x, .012, z], [w, .02, d]
                if axis == 2:
                    pos.reverse()
                    size.reverse()
                street.block(pos, size, material)
            stripe(side*49.7, 0., .15, 80., ochre)
            for i in range(8):
                stripe(side*45.9, i*10-35, .13, 4., edge)
            for i in range(6):
                for end in (-1, 1):
                    stripe(side*(42.6 + i*1.25), end*39., .62, 3.1, edge)
    return street.mesh(cook)


def furniture(cook):
    steel = solid(cook, [.08, .10, .11], .41, .5)
    lamp = solid(cook, [1., .84, .55], glow=2.6)
    red = solid(cook, [1., .02, .002], glow=3.)
    green = solid(cook, [.035, .9, .23], glow=2.5)
    parts = Parts()
    for side in (-1, 1):
        for axis in (0, 2):
            def bar(x, y, z, w, h, d, material):
                pos, size = [x, y, z], [w, h, d]
                if axis:
                    pos.reverse()
                    size.reverse()
                parts.block(pos, size, material)
            for along in (-36., 0., 36.):
                bar(side*40.7, 3.8, along, .18, 7.2, .18, steel)
                bar(side*40.7, .69, along, .4, .98, .4, steel)
                bar(side*42., 7.4, along, 2.8, .13, .14, steel)
                bar(side*43.2, 7.26, along, 1.4, .24, .45, steel)
                bar(side*43.2, 7.13, along, 1.34, .04, .4, lamp)
            bar(side*43.1, 5.78, side*36, 4.9, .13, .14, steel)
            bar(side*45.4, 5.28, side*36, .51, 1.34, .42, steel)
            bar(side*45.4, 5.65 if axis else 4.92, side*36, .25, .26, .44, red if axis else green)
    return parts.mesh(cook)


def vehicle(cook, paint):
    car = Parts()
    body = solid(cook, paint, .22, .58)
    glass = solid(cook, [.019, .042, .07], .15, .41)
    rubber = solid(cook, [.015, .016, .018], .75)
    trim = solid(cook, [.38, .4, .43], .25, .65)
    car.block([0, .48, 0], [1.83, .55, 4.36], body)
    car.block([0, .83, 0], [1.89, .26, 4.46], body, taper=(.94,.97))
    car.block([0, 1.19, .13], [1.77, .5, 2.94], glass, taper=(.8,.57))
    car.block([0, 1.46, .13], [1.43, .06, 1.72], body, taper=(.95,.94))
    car.block([0, .75, 2.24], [1.79, .09, .04], solid(cook, [1., .05, .02], glow=1.7))
    car.block([0, .41, 2.19], [1.64, .18, .04], rubber)
    car.block([0, .51, -2.19], [1.58, .25, .04], rubber)
    for side in (-1, 1):
        car.block([side*.68, .77, -2.23], [.43,.1,.05], solid(cook, [.72,.91,1.],glow=.94))
        for z in (-1.35,1.35):
            car.block([side*.85,.32,z],[.32,.63,.66],rubber,taper=(1.,.72))
            car.block([side*1.012,.32,z],[.024,.34,.34],trim)
    return car.mesh(cook)


def silhouette(cook, parts):
    verts = []
    for pos, size, color in parts:
        shape = unit.copy()
        shape[:, :3] = p * size + pos
        if isinstance(color, tuple):
            material, repeat = color
            shape[:, 6] = (p * horizontal).sum(axis=1) * 2.5
            shape[:, 7] = shape[:, 1] * repeat
            shape[:, 11] = 32 + material
            flat = abs(n[:, 1]) > .5
            shape[flat, 8:11] = [.18, .19, .2]
            shape[flat, 11] = 0
        else:
            shape[:, 8:11] = color
            shape[:, 11] = 0
        verts.append(shape)
    return cook.silhouette(np.vstack(verts), np.vstack([indices + i*len(unit) for i in range(len(verts))]))


def generate(cook, width=40, variants=320, parked=4):
    # Reuse five of the actual window maps across every distant district.
    finish = [facade(cook, i) for i in range(5)]
    buildings = [tower(cook, i) for i in range(variants)]
    base = street(cook)
    road = silhouette(cook, [
        ([0, -.139, 0], [1., .722, 1.], [.038, .044, .052]),
        ([0, .36, 0], [.83, .28, .83], [.31, .29, .25]),
        ([-.496, .238, 0], [.003, .03, 1.], [.78, .43, .06]),
        ([0, .238, -.496], [1., .03, .003], [.78, .43, .06]),
    ])
    cook.use_silhouette(base, road)
    for k in range(10):
        body = (finish[k % 5], 5. if k < 5 else 11.)
        band = [.28,.295,.3]
        setback = [1.,.84,.93,.8,1.][k % 5]
        parts = [
            ([0,-.165,0], [1.,.67,1.], body),
            ([0,.31,0], [setback,.28,setback], body),
            ([0,.45,0], [setback+.03,.008,setback+.03], band),
            ([0,.475,0], [.48,.05,.43], [.16,.17,.18]),
            ([.306,.468,-.1],[.09,.025,.32],band),
        ]
        for y in ((-.327,-.166,0.,.17) if k % 5 == 1 else (.17,)):
            parts.append(([0,y,0], [1.01,.006,1.01], band))
        if k in (3, 5, 7):
            for x in (-.49,.49):
                for z in (-.49,.49):
                    parts.append(([x,-.165,z],[.026,.67,.026],band))
        model = silhouette(cook, parts)
        for i in range(k % 5, len(buildings), 5):
            if (i % 64 >= 28) == (k >= 5):
                cook.use_silhouette(buildings[i], model)
    fixtures = furniture(cook)
    posts = [([x,0.,z],[.002,1.,.002],[.055,.065,.07])
             for x in (-.45,.45) for z in (-.395,.395)]
    cook.use_silhouette(fixtures, silhouette(cook, posts))
    cars = [vehicle(cook, paint) for paint in ([.34,.04,.027],[.48,.53,.58],[.045,.09,.16])]
    car_proxy = silhouette(cook, [([0.,0.,0.], [1.,1.,1.], [.07,.06,.05])])
    for car in cars:
        cook.use_silhouette(car, car_proxy)
    rng = np.random.default_rng(16)
    traffic = np.random.default_rng(935)
    turns = [(0., np.sin(i*np.pi/4), 0., np.cos(i*np.pi/4)) for i in range(4)]
    for col in range(width):
        for row in range(width):
            x, z = (np.array((col, row)) + .5 - width / 2) * 100
            cook.place(base, [x,0.,z])
            cook.place(fixtures, [x,0.,z])
            for dx in (-20., 20.):
                for dz in (-20., 20.):
                    variant = int(rng.integers(len(buildings)))
                    height = .57 + .58*np.exp(-((x+180)**2+(z+220)**2)/(width*19)**2)
                    cook.place(buildings[variant],[x+dx,.2,z+dz],scale=[1.,height,1.],
                               tint=rng.uniform(.8,1.2))
            for i, spot in enumerate(traffic.choice(60, parked, replace=False)):
                edge, offset = divmod(int(spot), 15)
                along = (offset-7)*4.88 + traffic.uniform(-.12,.12)
                dx, dz = [(43,along),(along,-43),(-43,along),(along,43)][edge]
                cook.place(cars[(col*17+row+i) % len(cars)],[x+dx,0,z+dz],
                           quaternion=turns[edge], tint=traffic.uniform(.5,1.15))
            # Keep the skyline identical across different parking densities.
            rng.random(8)
    return cook.finish([1.3, 92., 161., -.23, -.28, 62.])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory",type=Path)
    parser.add_argument("--size",type=int,default=64)
    parser.add_argument("--blocks",type=int,default=40,help="Even number of blocks per side, 40 to 192")
    parser.add_argument("--parked",type=int,default=4,help="Parked vehicles per block, 0 to 60")
    parser.add_argument("--no-build",action="store_true")
    args = parser.parse_args()
    if not 40 <= args.blocks <= 192 or args.blocks % 2 or not 0 <= args.parked <= 60:
        parser.error("Choose an even 40 to 192 blocks and 0 to 60 parked vehicles per block")
    args.directory.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as work, (args.directory/"city.sccity").open("xb") as file:
        cooker = Cook(file, Path(work)/"placements.db", size=args.size, pitch=100)
        try:
            stats = generate(cooker, width=args.blocks, parked=args.parked)
        finally:
            cooker.close()
    stats.update(project="Crosswind", fixture="crosswind", blocks=args.blocks, parked=args.parked,
                 scope="Original generated district streaming test")
    write(args.directory/"report.json", stats)
    if not args.no_build:
        player(args.directory)
    print(stats)
