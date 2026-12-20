"""Rebuild the original Orbiter demo with Blender 4.5+.

blender --background --factory-startup --python examples/agent/orbiter.py -- orbiter.glb
The export is in metres, Y-up, with the optical axis pointing along +Z.
"""
from collections import defaultdict
from math import cos, sin, pi, tau, radians
from pathlib import Path
import sys

import bmesh
import bpy
import numpy as np

bpy.ops.wm.read_factory_settings(use_empty=True)
out = (Path(sys.argv[sys.argv.index("--") + 1]) if "--" in sys.argv
       else Path(__file__).with_suffix(".glb")).resolve()
out.parent.mkdir(parents=True, exist_ok=True)

# The workshop coordinate tuple is (right, forward, up). Custom sweeps
# let the same panel and grooved ring tools dress both engines and optics.
parts = defaultdict(lambda: ([], []))
coatings = {}


def material(name, color, rough, metallic, emission=0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.use_backface_culling = True
    shader = m.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Roughness"].default_value = rough
    shader.inputs["Metallic"].default_value = metallic
    if emission:
        shader.inputs["Emission Color"].default_value = (*color, 1)
        shader.inputs["Emission Strength"].default_value = emission
    coatings[name] = m
    return name


ivory = material("Porcelain enamel", (1, 1, 1), .28, .14)
orange = material("Rescue orange", (.98, .135, .009), .3, .31)
graphite = material("Graphite coating", (.047, .062, .08), .36, .44)
black = material("Rubber bellows", (.008, .012, .018), .53, .09)
steel = material("Brushed aluminium", (.44, .54, .62), .23, .79)
alloy = material("Titanium rotor", (.148, .188, .212), .25, .75)
optic = material("Sapphire optic", (.004, .031, .047), .085, .66)
cyan = material("Ion blue", (.008, .68, 1), .13, 0, 5)
lamp = material("Cold white", (.44, .91, 1), .16, 0, 6)
red = material("Beacon", (1, .022, .003), .23, 0, 6)

# Fine paint grain and sparse chips. Pack the texture into the GLB to
# exercise the toolkit's embedded glTF image path without external files.
rng = np.random.default_rng(411)
n = 512
surface = np.ones((n, n, 4), dtype=np.float32)
grain = rng.normal(.825, .017, (n, n, 1))
for scale in (4, 8, 32):
    grid = rng.normal(0, .009, (n // scale, n // scale, 1))
    grain += grid.repeat(scale, axis=0).repeat(scale, axis=1)
for x, y in rng.integers(0, n, (330, 2)):
    grain[x, y:y + rng.integers(1, 5)] *= rng.uniform(.26, .8)
surface[:, :, :3] = grain * [1, .973, .883]
img = bpy.data.images.new("Ivory paint", n, n, alpha=False)
img.pixels.foreach_set(surface.ravel())
img.pack()
tree = coatings[ivory].node_tree
texture = tree.nodes.new("ShaderNodeTexImage")
texture.image = img
tree.links.new(texture.outputs["Color"], tree.nodes.get("Principled BSDF").inputs["Base Color"])


def loft(mat, rings, closed=False):
    """Sweep a closed profile, welding the last segment for complete rings."""
    points, faces = parts[mat]
    first = len(points)
    width = len(rings[0])
    count = len(rings)
    for ring in rings:
        points.extend((x, -depth, z + 1.4) for x, depth, z in ring)
    for k in range(count if closed else count - 1):
        a, b = first + k*width, first + ((k+1) % count)*width
        for i in range(width):
            j = (i+1) % width
            faces.append((a+i, a+j, b+j, b+i))
    if not closed:
        faces.append(tuple(range(first, first+width)))
        faces.append(tuple(range(first+(count-1)*width, first+count*width)))


def polar(r, d, angle, center=(0, 0, 0)):
    return center[0] + r*cos(angle), center[1] + d, center[2] + r*sin(angle)


def lathe(mat, profile, center=(0, 0, 0), span=(0, 360), steps=48):
    start, stop = map(radians, span)
    complete = stop - start >= tau - 1.e-6
    loft(mat, [[polar(r, d, start + (stop-start)*i/steps, center) for r, d in profile]
               for i in range(steps if complete else steps + 1)], complete)


def band(mat, outer, inner, depth, length, center=(0, 0, 0), span=(0, 360), steps=48, bevel=0):
    front, back = depth + length*.5, depth - length*.5
    profile = [(inner, back), (outer, back)]
    if bevel:
        b = min(bevel, length*.45, (outer-inner)*.4)
        profile.extend([(outer, front-b), (outer-b, front), (inner+b, front), (inner, front-b)])
    else:
        profile.extend([(outer, front), (inner, front)])
    lathe(mat, profile, center, span, steps)


def box(mat, center, dims, angle=0, corner=0):
    x, y, z = center
    a, d, b = (s / 2 for s in dims)
    c = min(corner, a*.8, b*.8)
    shape = [(-a, -b), (a, -b), (a, b), (-a, b)] if not c else [
        (-a+c, -b), (a-c, -b), (a, -b+c), (a, b-c), (a-c, b), (-a+c, b), (-a, b-c), (-a, -b+c)]
    loft(mat, [[(x + cos(angle)*u - sin(angle)*v, j, z + sin(angle)*u + cos(angle)*v)
                for u, v in shape] for j in (y-d, y+d)])


def shell(mat, r, start, stop, a, b, count, thickness=.034):
    """Spherical armour trimmed along meridians, with rolled edges."""
    steps = max(2, round((stop - start) / 8))
    arc = [(start, r - thickness), (start, r-.009)]
    arc += [(start+.6 + (stop-start-1.2)*i/steps, r) for i in range(steps + 1)]
    arc += [(stop, r-.009), (stop, r-thickness)]
    arc += [(stop - (stop-start)*i/steps, r-thickness) for i in range(1, steps)]
    lathe(mat, [(rad*sin(radians(d)), rad*cos(radians(d))) for d, rad in arc],
          span=(a, b), steps=count)


# Central pressure hull and roll cage. Sandwich the bright enameled shell
# between a recessed dark collar and a protective metal leading edge.
shell(black, .796, 1, 179, 0, 360, 40, .045)
shell(alloy, .813, 31, 149, 0, 360, 40, .028)
for i in range(4):
    a = 90*i
    shell(graphite, .838, 40, 141, a+1, a+89, 15, .043)
    shell(steel, .846, 78, 82, a+1, a+89, 15)
    shell(black, .855, 84, 100, a+4, a+86, 15)
    shell(orange, .868, 90, 95, a+4, a+86, 15)
for i in range(2):
    a = 180 * i
    shell(ivory, .865, 39.5, 76.6, a+36, a+144, 24)
    shell(orange, .873, 39.5, 76.6, a+81, a+99, 5)
    shell(ivory, .858, 103, 148, a+35, a+145, 22)
    shell(orange, .864, 103, 148, a+81, a+99, 5)
    shell(orange, .862, 39.5, 77, a-34, a+34, 15)
    shell(graphite, .859, 103, 145, a-33, a+33, 14)
    shell(graphite, .872, 40, 72.6, a-11, a+11, 6)
    for j in range(4):
        shell(black, .882, 42+7*j, 45.4+7*j, a-8, a+8, 4)
    for j in range(6):
        slant = a+47+4*j
        shell(graphite, .876, 57, 70, slant, slant+2.2, 2)
        shell(black, .872, 116, 135, slant, slant+2.2, 2)
    for j in (-1, 1):
        base = a + 90 + j * 32
        shell(graphite, .872, 46, 49, base-5, base+5, 3)
        shell(steel, .884, 46.7, 48, base-2, base+2, 2)

# Main eye, ribbed focusing barrel, iris mask and glass glints.
band(black, .559, .26, .648, .245, bevel=.023, steps=72)
band(steel, .546, .488, .725, .087, bevel=.008, steps=72)
band(graphite, .525, .43, .779, .121, bevel=.016, steps=72)
for i in range(4):
    a = i*90
    band(ivory if i % 2 == 0 else orange, .534, .484, .778, .107,
         span=(a+4, a+86), steps=17, bevel=.006)
for i in range(32):
    a = i*tau/32
    box(steel if i % 4 == 0 else black, polar(.466, .842, a), (.026, .016, .011), a)
band(black, .455, .21, .835, .097, steps=72, bevel=.009)
band(alloy, .434, .354, .892, .075, bevel=.012, steps=80)
band(steel, .398, .381, .933, .024, steps=80)
band(optic, .379, .003, .91, .061, steps=80, bevel=.015)
band(cyan, .352, .318, .945, .013, steps=80)
band(black, .314, .259, .952, .019, steps=64)
for i in range(12):
    a = i * 30
    band(lamp if i in (0, 1, 5, 6, 8) else cyan, .297, .281, .965, .009,
         span=(a+1, a+28), steps=6)
    band(alloy, .253, .188, .955, .022, span=(a+.7, a+29.3), steps=6, bevel=.003)
band(black, .188, .002, .964, .038, steps=48)
band(cyan, .166, .151, .986, .01, steps=48)
lathe(optic, [(.001, .984), (.146, .984), (.147, .996), (.129, 1.012),
              (.087, 1.029), (.037, 1.038), (.001, 1.038)], steps=48)
band(cyan, .039, .001, 1.038, .008, steps=32)
band(lamp, .02, .001, 1.04, .01, center=(-.071, 0, .063), steps=16)
band(lamp, .008, .001, 1.04, .008, center=(-.033, 0, .086), steps=12)
for i in range(8):
    a = (i+.5)*tau/8
    band(black, .016, .001, .841, .021, center=polar(.504, 0, a), steps=10)
    band(steel, .009, .004, .85, .009, center=polar(.504, 0, a), steps=8)

# Rear heat exchanger.
band(graphite, .527, .002, -.673, .24, bevel=.023)
band(black, .457, .002, -.801, .048)
band(orange, .435, .41, -.825, .037)
for j in range(-5, 6):
    box(alloy, (0, -.839, j*.068), (2*(.395**2-(j*.068)**2)**.5, .04, .023))

for j in range(10):
    a = (j+.5)*tau/10
    band(steel, .019, .008, -.803, .029, center=polar(.476, 0, a), steps=8)
for i in [-2, -1, 0, 1, 2]:
    box(red if i == 0 else cyan, (0, -.827, (i-.5)*.068), (.34, .018, .013))
for side in (-1, 1):
    # Floating yokes, dorsal air brakes and landing skids.
    box(graphite, (side*.808, 0, .025), (.461, .47, .31), side*.23, .057)
    box(alloy, (side*.854, .26, .018), (.321, .091, .183), side*.23, .044)
    box(black, (side*.854, .309, .018), (.281, .025, .084), side*.23, .023)
    for j in range(3):
        box(cyan, (side*(.807+.059*j), .326, -.002+.016*j), (.031, .017, .045), side*.23)
    box(black, (side*.936, -.285, .404), (.187, .27, .834), side*-.52, .059)
    box(orange, (side*.966, -.299, .528), (.208, .291, .662), side*-.52, .068)
    def fin(mat, u, v, d, dims, trim=.01):
        x = .966 + .868*u + .497*v
        z = .528 - .497*u + .868*v
        box(mat, (side*x, -.299+d, z), dims, -side*.52, trim)

    fin(ivory, 0, .269, 0, (.214, .308, .077))
    fin(graphite, 0, .215, 0, (.214, .308, .013))
    fin(graphite, 0, .175, 0, (.214, .308, .019))
    for f in (-1, 1):
        fin(graphite, 0, -.035, f*.148, (.148, .023, .336), .034)
        fin(black, 0, -.031, f*.161, (.118, .017, .278), .034)
        for j in range(6):
            fin(alloy, 0, -.137+j*.042, f*.173, (.091, .018, .01))
        fin(cyan, 0, .268, f*.161, (.118, .015, .015))
        for sign in (-1, 1):
            fin(steel, sign*.051, -.233, f*.148, (.016, .018, .016), .004)
    # Shoulder panel hardware and a high-contrast wingtip identifier.
    for j in range(3):
        base = 13+j*4.3 + (180 if side < 0 else 0)
        shell(ivory, .87, 47, 59, base, base+2.6, 2)
    for j in (114, 132):
        base = 180 if side < 0 else 0
        shell(alloy, .873, j, j+11, base-21, base+21, 7)
        for k in range(4):
            shell(black, .884, j + 1.4 + k*2.35, j+2.6+k*2.35, base-17, base+17, 7)

    box(graphite, (side*.691, -.037, -.536), (.125, .244, .728), side*.62, .055)
    box(orange, (side*.825, -.037, -.72), (.15, .252, .26), side*.62, .025)
    box(black, (side*.863, -.109, -.848), (.203, .593, .115), 0, .041)
    box(alloy, (side*.863, -.109, -.801), (.217, .496, .054))
    band(steel, .048, .014, .093, .045, center=(side*.819, 0, -.714), steps=16)

    # Opposed running lights and under-eye sensors.
    box(black, (side*.336, .53, -.569), (.26, .182, .105), side*.5, .033)
    box(lamp, (side*.336, .635, -.569), (.174, .042, .032), side*.5, .011)
    band(black, .057, .001, .593, .101, center=(side*.362, 0, .536), steps=20)
    band(steel, .051, .041, .646, .013, center=(side*.362, 0, .536), steps=20)
    band(red if side > 0 else cyan, .03, .002, .643, .012, center=(side*.362, 0, .536), steps=20)

    # Hollow ducted turbines with separately twisted blades and armoured
    # fairing segments. A slight stagger breaks the mirror in the rotors.
    pivot = (side*1.297, -.072, .087)
    band(black, .414, .315, .014, .472, pivot, bevel=.016)
    band(alloy, .417, .314, .252, .085, pivot, bevel=.015)
    band(graphite, .389, .342, -.231, .092, pivot)
    band(steel, .34, .316, .28, .042, pivot, bevel=.005)
    band(cyan, .318, .303, .247, .032, pivot)
    band(orange, .405, .354, -.262, .044, pivot, bevel=.008)
    for i in range(6):
        a = i*60
        span = a+1, a+59
        band(orange if i in (1, 4) else ivory, .447, .392, .115, .367,
             pivot, span, 10, .016)
        band(graphite, .436, .403, -.147, .128, pivot, span, 10, .008)
        band(steel, .428, .373, .289, .053, pivot, (a+24, a+36), 3, .006)
        band(black, .016, .003, .326, .025, polar(.405, 0, radians(a+30), pivot), steps=9)
    for i in range(13):
        a = (i+.12*side)*tau/13
        rows = []
        for j in range(4):
            t = j/3
            slope = a + side * (.053 + .31 * t*t)
            rows.append([polar(.064 + t*.25, .143 + d, slope + side*s, pivot)
                         for s, d in [(-.185, -.046), (.19, .027), (.19, .046), (-.185, -.026)]])
        loft(alloy, rows)
    band(black, .095, .002, .092, .255, pivot, steps=32)
    band(steel, .098, .066, .223, .036, pivot, steps=32, bevel=.008)
    band(cyan, .069, .053, .237, .021, pivot, steps=28)
    band(graphite, .05, .001, .248, .019, pivot, steps=24)
    # Three rear bearing supports hold each rotor clear of its yoke.
    for i in range(3):
        a = i*tau/3 + side*.26
        box(graphite, polar(.197, -.158, a, pivot), (.31, .074, .059), a)
        box(alloy, polar(.209, -.196, a, pivot), (.245, .013, .023), a)
    band(graphite, .102, .004, -.126, .244, pivot, steps=32)
    band(steel, .108, .088, -.207, .063, pivot, steps=32)
    band(red, .07, .054, -.25, .016, pivot, steps=32)
    band(alloy, .046, .018, -.253, .026, pivot, steps=20)
    for i in range(8):
        a = 45*i
        band(steel, .393, .365, -.28, .031, pivot, (a-3, a+3), 2)
    for i in range(4):
        a = 90*i
        band(steel, .453, .441, .141, .012, pivot, (a-17, a+17), 6)
        for j in range(4):
            band(graphite, .454, .443, .107-.032*j, .019, pivot, (a-11, a+11), 4)

# Offset communications mast and folded whip.
box(graphite, (-.336, -.233, .808), (.189, .166, .146), .1, .03)
box(steel, (-.381, -.233, .955), (.028, .028, .286), .26)
box(black, (-.425, -.233, 1.107), (.039, .038, .113), .26)
box(red, (-.445, -.233, 1.169), (.044, .044, .042), .26)

# One primitive per material, with a top-level transform for the rig.
root = bpy.data.objects.new("Orbiter", None)
bpy.context.collection.objects.link(root)
for name, (points, faces) in parts.items():
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(points, [], faces)
    bm = bmesh.new()
    bm.from_mesh(mesh)
    bmesh.ops.recalc_face_normals(bm, faces=list(bm.faces))
    for f in bm.faces:
        f.smooth = True
    for edge in bm.edges:
        edge.smooth = edge.calc_face_angle(0.) < radians(34)
    bm.to_mesh(mesh)
    bm.free()
    mesh.update()
    uv = mesh.uv_layers.new()
    for poly in mesh.polygons:
        axis = max(range(3), key=lambda k: abs(poly.normal[k]))
        for i in poly.loop_indices:
            p = mesh.vertices[mesh.loops[i].vertex_index].co
            uv.data[i].uv = p[(axis+1) % 3], p[(axis+2) % 3]
    obj = bpy.data.objects.new(name, mesh)
    obj.parent = root
    obj.data.materials.append(coatings[name])
    bpy.context.collection.objects.link(obj)
    mesh.calc_loop_triangles()
    print(name, len(mesh.loop_triangles))
bpy.ops.export_scene.gltf(filepath=str(out), export_format="GLB", export_yup=True,
                          export_materials="EXPORT", export_animations=False)
