# Build (and optionally export) the clean first-person guns, in the arena kit's style: bevelled blocks, flat colours,
# a thin brass accent. Each gun stands upright with its muzzle along +x (client/src/render/guns.ts fits it to the view:
# only proportions matter), and uses three materials the game recolours: body (the weapon's colour), metal, brass.
# Prints each gun's bore height as a fraction of its height (BORE_HEIGHT in guns.ts).
# Preview inside Blender: p = "<repo>/client/assets-src/kit-clean/build_guns.py"; exec(open(p).read(), {"__file__": p}).
# Export: blender -b --factory-startup --python client/assets-src/kit-clean/build_guns.py -- --export
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE, "kit_lib.py")).read())
ASSETS = os.path.dirname(HERE)
EXPORT = "--export" in sys.argv

scene = bpy.data.scenes.get("Guns_clean") or bpy.data.scenes.new("Guns_clean")
if bpy.context.window:
    bpy.context.window.scene = scene
else:  # background export: build in the current (factory) scene
    scene = bpy.context.scene
BODY, METAL, BRASS = material("gun_body"), material("gun_metal"), material("brass")


def outline(points, steps=3):
    """A profile [(x, z) or (x, z, r)...]: a point with r is a rounded corner (a curve cutting it, r its reach)."""
    out = []
    n = len(points)
    for i, p in enumerate(points):
        if len(p) == 2:
            out.append(p)
            continue
        (x, z, r), a, b = p, points[i - 1], points[(i + 1) % n]
        def toward(q):
            dx, dz = q[0] - x, q[1] - z
            d = (dx * dx + dz * dz) ** 0.5
            t = min(r, d * 0.45) / d
            return (x + dx * t, z + dz * t)
        p0, p2 = toward(a), toward(b)
        for k in range(steps + 1):  # quadratic Bezier p0 -> (x, z) -> p2
            t = k / steps
            out.append(((1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * x + t * t * p2[0],
                        (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * z + t * t * p2[1]))
    return out


def shaped(c, name, points, half, mat, bevel=None, y=0.0, taper=None):
    """A contoured part: a side profile (rounded corners allowed) extruded either side of `y`, its outline edges
    rounded over (`bevel`, default 40% of the half thickness: a pillowed, not slab-like, cross-section);
    `taper(x, z)` scales the thickness along the part (a stock's wrist, a forend's nose)."""
    o = prism(c, name, outline(points), y - half, y + half, mat, axis="y")
    bm = bmesh.new()
    bm.from_mesh(o.data)
    if taper is not None:
        for v in bm.verts:
            v.co.y = y + (v.co.y - y) * taper(v.co.x, v.co.z)
    r = 0.4 * half if bevel is None else bevel
    if r > 0:
        caps = [e for e in bm.edges if abs(e.verts[0].co.y - e.verts[1].co.y) < 1e-9]
        bmesh.ops.bevel(bm, geom=caps, offset=r, segments=2, affect="EDGES", profile=0.5, clamp_overlap=True)
    bm.to_mesh(o.data)
    bm.free()
    for p in o.data.polygons:
        p.use_smooth = False
    return o


def narrow(at, width, by):
    """A taper: thinner by `by` (a fraction) around x = `at`, over `width` either side."""
    return lambda x, z: 1.0 - by * max(0.0, 1.0 - abs(x - at) / width)


def beyond(x0, by):
    """A taper: thinner by `by` for x past `x0` (a forend)."""
    return lambda x, z: 1.0 - by if x > x0 else 1.0


def guard(c, x, z, length, depth, mat):
    """A trigger guard: a U-shaped loop hanging below `z` from `x` to `x + length`, and the trigger inside it."""
    t = 0.005
    shaped(c, "guard", [(x, z), (x + t, z), (x + t, z - depth + t, 0.006), (x + length - t, z - depth + t, 0.006),
                        (x + length - t * 0.4, z), (x + length + t * 0.6, z), (x + length, z - depth, 0.01),
                        (x, z - depth, 0.008)], 0.004, METAL, bevel=0.0018)
    shaped(c, "trigger", [(x + length * 0.45, z), (x + length * 0.6, z), (x + length * 0.5, z - depth * 0.6, 0.006),
                          (x + length * 0.36, z - depth * 0.7)], 0.003, METAL, bevel=0.0)


def pistol(c):
    # a striker pistol: flat-topped slide rounded over, angled grip with a beavertail, a short rail under the dust cover
    shaped(c, "slide", [(-0.093, 0.098), (0.093, 0.098), (0.093, 0.122, 0.004), (0.088, 0.128, 0.003),
                        (-0.09, 0.128, 0.003), (-0.093, 0.123)], 0.0128, METAL, bevel=0.0045)
    shaped(c, "frame", [(0.09, 0.098), (-0.088, 0.098), (-0.1, 0.092, 0.005), (-0.094, 0.08, 0.006),
                        (-0.1, 0.05, 0.01), (-0.112, 0.006, 0.006), (-0.106, 0.0), (-0.072, 0.0),
                        (-0.066, 0.004, 0.004), (-0.056, 0.045, 0.012), (-0.05, 0.074, 0.004), (0.0, 0.076),
                        (0.02, 0.078), (0.028, 0.083), (0.088, 0.084, 0.004)], 0.0145, BODY, bevel=0.005,
           taper=beyond(-0.045, 0.15))
    guard(c, -0.05, 0.076, 0.056, 0.03, METAL)
    shaped(c, "base_plate", [(-0.114, -0.004), (-0.07, -0.004), (-0.071, 0.004), (-0.112, 0.007)], 0.0155, BRASS,
           bevel=0.002)
    shaped(c, "rear_sight", [(-0.088, 0.127), (-0.077, 0.127), (-0.078, 0.134, 0.002), (-0.087, 0.134)], 0.008,
           METAL, bevel=0.0015)
    shaped(c, "front_sight", [(0.082, 0.127), (0.09, 0.127), (0.088, 0.134, 0.002), (0.084, 0.134)], 0.0025, BRASS,
           bevel=0.0)
    rod(c, "barrel", 0.0068, 0.093, 0.0955, 0.112, METAL, segments=16)
    return 0.112


def shotgun(c):
    # a humpback pump gun: a rounded walnut stock narrowing at the wrist, the receiver highest at its rear,
    # a long barrel over the magazine tube, a round pump
    shaped(c, "stock", [(0.0, -0.052, 0.006), (0.03, -0.048), (0.17, -0.016, 0.02), (0.19, -0.03, 0.01),
                        (0.205, -0.042, 0.008), (0.225, -0.036, 0.008), (0.24, -0.008), (0.24, 0.036),
                        (0.2, 0.026, 0.02), (0.06, 0.036, 0.03), (0.0, 0.037, 0.006)], 0.02, BODY, bevel=0.009,
           taper=narrow(0.19, 0.08, 0.25))
    shaped(c, "butt_pad", [(-0.012, -0.054), (0.0, -0.052), (0.0, 0.037), (-0.012, 0.038)], 0.021, METAL,
           bevel=0.004)
    shaped(c, "receiver", [(0.24, -0.01), (0.39, -0.01), (0.39, 0.04, 0.004), (0.38, 0.046), (0.28, 0.064, 0.02),
                           (0.25, 0.066, 0.008), (0.24, 0.05, 0.006)], 0.019, METAL, bevel=0.006)
    guard(c, 0.25, -0.01, 0.055, 0.03, METAL)
    rod(c, "barrel", 0.0115, 0.39, 0.73, 0.034, METAL, segments=16, r1=0.0105)
    rod(c, "tube", 0.0105, 0.39, 0.58, 0.01, METAL, segments=16)
    rod(c, "tube_cap", 0.0112, 0.58, 0.59, 0.01, BRASS, segments=16)
    shaped(c, "pump", [(0.42, -0.008, 0.012), (0.54, -0.008, 0.012), (0.548, 0.011), (0.54, 0.03, 0.012),
                       (0.42, 0.03, 0.012), (0.412, 0.011)], 0.019, BODY, bevel=0.012)
    rod(c, "bead", 0.0028, 0.722, 0.728, 0.0465, BRASS, segments=8)
    return 0.034


def smg(c):
    shaped(c, "receiver", [(0.06, 0.004, 0.006), (0.24, 0.0), (0.244, 0.045, 0.006), (0.225, 0.062, 0.012),
                           (0.08, 0.062, 0.012), (0.06, 0.05, 0.006)], 0.02, BODY, bevel=0.008)
    rod(c, "shroud", 0.015, 0.24, 0.31, 0.04, METAL, segments=16, r1=0.012)
    rod(c, "muzzle", 0.009, 0.31, 0.338, 0.04, METAL, segments=16)
    rod(c, "band", 0.016, 0.24, 0.247, 0.04, BRASS, segments=16)
    shaped(c, "grip", [(0.085, 0.0), (0.124, 0.0), (0.112, -0.035, 0.012), (0.11, -0.07, 0.006),
                       (0.072, -0.072, 0.006), (0.078, -0.03, 0.015)], 0.015, BODY, bevel=0.006)
    guard(c, 0.124, 0.0, 0.045, 0.026, METAL)
    shaped(c, "magazine", [(0.15, 0.0), (0.18, 0.0), (0.184, -0.06, 0.02), (0.18, -0.12, 0.004),
                           (0.152, -0.12, 0.004), (0.155, -0.06, 0.02)], 0.012, METAL, bevel=0.0045)
    shaped(c, "stock", [(0.062, 0.05), (0.0, 0.05, 0.008), (-0.01, 0.02), (0.0, -0.012, 0.008), (0.062, 0.004),
                        (0.062, 0.012), (0.008, 0.0, 0.004), (0.002, 0.02), (0.008, 0.042, 0.004), (0.062, 0.042)],
           0.006, METAL, bevel=0.0024)
    return 0.04


def assault_rifle(c):
    # a bullpup: the stock is the body (a cheek rest at the rear), a long carry-handle loop over the top, the
    # magazine behind the grip, a large trigger guard
    shaped(c, "body", [(0.0, -0.03, 0.006), (0.07, -0.03, 0.01), (0.1, -0.006, 0.012), (0.36, -0.004),
                       (0.38, 0.006, 0.01), (0.5, 0.012, 0.006), (0.505, 0.05, 0.006), (0.36, 0.058), (0.1, 0.058),
                       (0.08, 0.07, 0.01), (0.02, 0.07, 0.01), (0.0, 0.062, 0.006)], 0.021, BODY, bevel=0.008,
           taper=beyond(0.38, 0.15))
    shaped(c, "butt_pad", [(-0.01, -0.03), (0.0, -0.03), (0.0, 0.062), (-0.01, 0.062)], 0.021, METAL, bevel=0.004)
    shaped(c, "handle", [(0.085, 0.068), (0.1, 0.14, 0.014), (0.46, 0.14, 0.014), (0.49, 0.054), (0.47, 0.056),
                         (0.448, 0.122, 0.01), (0.116, 0.122, 0.01), (0.103, 0.066)], 0.009, METAL, bevel=0.004)
    shaped(c, "grip", [(0.26, -0.004), (0.296, -0.004), (0.29, -0.04, 0.012), (0.288, -0.07, 0.006),
                       (0.254, -0.07, 0.006), (0.252, -0.03, 0.014)], 0.016, METAL, bevel=0.007)
    guard(c, 0.296, -0.004, 0.06, 0.066, METAL)
    shaped(c, "magazine", [(0.14, -0.004), (0.176, -0.004), (0.182, -0.04, 0.02), (0.192, -0.075, 0.004),
                           (0.156, -0.08, 0.004), (0.146, -0.042, 0.02)], 0.012, METAL, bevel=0.004)
    shaped(c, "mag_plate", [(0.155, -0.08), (0.193, -0.074), (0.195, -0.081), (0.157, -0.087)], 0.0135, BRASS,
           bevel=0.002)
    rod(c, "barrel", 0.0075, 0.505, 0.585, 0.03, METAL, segments=16)
    rod(c, "band", 0.0098, 0.585, 0.592, 0.03, BRASS, segments=16)
    rod(c, "flash_hider", 0.009, 0.592, 0.62, 0.03, METAL, segments=16, r1=0.0095)
    return 0.03


def heavy(c):
    # a top-fed light machine gun: a rounded stock, a magazine curving up and forward, a barrel handle,
    # a gas tube, a folded bipod and a cone flash hider
    shaped(c, "stock", [(0.0, -0.045, 0.008), (0.05, -0.04), (0.19, 0.0), (0.22, 0.0), (0.22, 0.066),
                        (0.19, 0.068), (0.12, 0.062, 0.03), (0.0, 0.058, 0.008)], 0.022, BODY, bevel=0.009,
           taper=narrow(0.2, 0.08, 0.2))
    shaped(c, "butt_pad", [(-0.012, -0.046), (0.0, -0.045), (0.0, 0.058), (-0.012, 0.058)], 0.023, METAL,
           bevel=0.004)
    shaped(c, "grip", [(0.225, 0.0), (0.262, 0.0), (0.252, -0.04, 0.012), (0.25, -0.074, 0.006),
                       (0.216, -0.075, 0.006), (0.218, -0.03, 0.015)], 0.017, BODY, bevel=0.007)
    guard(c, 0.262, 0.0, 0.05, 0.03, METAL)
    shaped(c, "receiver", [(0.22, 0.0), (0.43, 0.0, 0.01), (0.445, 0.015), (0.445, 0.06, 0.008), (0.425, 0.072),
                           (0.22, 0.072)], 0.025, BODY, bevel=0.007)
    shaped(c, "magazine", [(0.305, 0.07), (0.35, 0.07), (0.38, 0.14, 0.03), (0.41, 0.19, 0.004),
                           (0.37, 0.203, 0.004), (0.335, 0.142, 0.03)], 0.015, METAL, bevel=0.005)
    shaped(c, "mag_cap", [(0.369, 0.203), (0.411, 0.189), (0.415, 0.196), (0.372, 0.211)], 0.017, BRASS,
           bevel=0.002)
    rod(c, "barrel", 0.0125, 0.445, 0.73, 0.04, METAL, segments=16, r1=0.011)
    shaped(c, "barrel_handle", [(0.47, 0.05), (0.483, 0.05), (0.522, 0.09, 0.004), (0.51, 0.097)], 0.0055, METAL,
           bevel=0.002)
    rod(c, "gas_tube", 0.007, 0.445, 0.63, 0.014, METAL, segments=12)
    shaped(c, "gas_block", [(0.62, 0.004), (0.64, 0.004), (0.64, 0.05, 0.004), (0.62, 0.05, 0.004)], 0.012,
           METAL, bevel=0.004)
    shaped(c, "bipod", [(0.635, 0.0, 0.004), (0.71, 0.0), (0.722, -0.008, 0.004), (0.722, 0.01),
                        (0.635, 0.01, 0.004)], 0.014, METAL, bevel=0.003)  # folded, under the gas block
    rod(c, "band", 0.0125, 0.72, 0.73, 0.04, BRASS, segments=16)
    rod(c, "flash_hider", 0.011, 0.73, 0.78, 0.04, METAL, segments=16, r1=0.017)
    return 0.04


GUNS = {
    "Pistola_Limpo": pistol,
    "Escopeta_Limpo": shotgun,
    "Submetralhadora_Limpo": smg,
    "Fuzil_Limpo": assault_rifle,
    "Metralhadora_Limpo": heavy,
}

for name, build in GUNS.items():
    c = collection(name, scene)
    bore = build(c)
    mn, mx = bounds(c)
    print(f"{name}: faces {faces(c)}, size {[round(mx[i] - mn[i], 3) for i in range(3)]}, "
          f"bore height {round((bore - mn[2]) / (mx[2] - mn[2]), 3)}")
    if EXPORT:
        export(c, os.path.join(ASSETS, name + ".glb"))
