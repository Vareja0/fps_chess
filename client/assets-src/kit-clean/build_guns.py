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


def shaped(c, name, points, half, mat, bevel=0.0025, y=0.0):
    """A contoured part: a side profile (rounded corners allowed) extruded either side of `y`, edges softened."""
    o = prism(c, name, outline(points), y - half, y + half, mat, axis="y")
    if bevel > 0:
        bm = bmesh.new()
        bm.from_mesh(o.data)
        bmesh.ops.bevel(bm, geom=list(bm.edges), offset=bevel, segments=1, affect="EDGES", profile=0.5,
                        clamp_overlap=True)
        bm.to_mesh(o.data)
        bm.free()
    return o


def guard(c, x, z, length, depth, mat):
    """A trigger guard: a U-shaped loop hanging below `z` from `x` to `x + length`, and the trigger inside it."""
    t = 0.005
    shaped(c, "guard", [(x, z), (x + t, z), (x + t, z - depth + t, 0.006), (x + length - t, z - depth + t, 0.006),
                        (x + length - t * 0.4, z), (x + length + t * 0.6, z), (x + length, z - depth, 0.01),
                        (x, z - depth, 0.008)], 0.004, METAL, bevel=0.001)
    shaped(c, "trigger", [(x + length * 0.45, z), (x + length * 0.6, z), (x + length * 0.5, z - depth * 0.6, 0.006),
                          (x + length * 0.36, z - depth * 0.7)], 0.003, METAL, bevel=0.0)


def pistol(c):
    # a boxy striker pistol: flat-topped slide, angled grip, a short rail under the dust cover
    shaped(c, "slide", [(-0.1, 0.096), (0.1, 0.096), (0.1, 0.124, 0.003), (0.096, 0.128), (-0.094, 0.128, 0.003),
                        (-0.1, 0.12)], 0.0125, METAL)
    shaped(c, "frame", [(0.098, 0.096), (-0.098, 0.096), (-0.1, 0.088, 0.004), (-0.095, 0.075),
                        (-0.106, 0.004, 0.006), (-0.07, 0.0, 0.004), (-0.056, 0.05, 0.01), (-0.048, 0.072, 0.004),
                        (0.02, 0.074), (0.026, 0.08), (0.098, 0.083, 0.003)], 0.012, BODY)
    guard(c, -0.048, 0.074, 0.052, 0.026, METAL)
    shaped(c, "base_plate", [(-0.109, -0.006), (-0.067, -0.01), (-0.069, 0.002), (-0.107, 0.006)], 0.0135, BRASS,
           bevel=0.001)
    shaped(c, "sight", [(0.084, 0.128), (0.094, 0.128), (0.092, 0.134, 0.002), (0.086, 0.134)], 0.0025, BRASS,
           bevel=0.0)
    rod(c, "barrel", 0.007, 0.1, 0.104, 0.112, METAL, segments=12)
    return 0.112


def shotgun(c):
    # a humpback pump gun: the receiver is highest at its rear and slopes down to a long barrel
    shaped(c, "stock", [(0.0, -0.045, 0.006), (0.03, -0.04), (0.15, -0.012), (0.18, -0.02), (0.2, -0.045, 0.01),
                        (0.225, -0.04, 0.006), (0.225, 0.02), (0.21, 0.034), (0.0, 0.04, 0.006)], 0.018, BODY,
           bevel=0.004)
    shaped(c, "receiver", [(0.225, -0.008), (0.36, -0.008), (0.36, 0.046, 0.004), (0.25, 0.062, 0.012),
                           (0.225, 0.05, 0.006)], 0.02, METAL, bevel=0.003)
    guard(c, 0.24, -0.008, 0.05, 0.028, METAL)
    rod(c, "barrel", 0.0115, 0.36, 0.64, 0.036, METAL, segments=12, r1=0.0105)
    rod(c, "tube", 0.0105, 0.36, 0.5, 0.012, METAL, segments=12)
    rod(c, "tube_cap", 0.0115, 0.5, 0.51, 0.012, BRASS, segments=12)
    shaped(c, "pump", [(0.375, -0.006, 0.01), (0.475, -0.006, 0.01), (0.482, 0.012), (0.475, 0.03, 0.01),
                       (0.375, 0.03, 0.01), (0.368, 0.012)], 0.019, BODY, bevel=0.003)
    rod(c, "bead", 0.003, 0.628, 0.634, 0.048, BRASS, segments=6)
    return 0.036


def smg(c):
    shaped(c, "receiver", [(0.06, 0.004, 0.006), (0.24, 0.0), (0.244, 0.045, 0.006), (0.225, 0.062, 0.012),
                           (0.08, 0.062, 0.012), (0.06, 0.05, 0.006)], 0.02, BODY, bevel=0.003)
    rod(c, "shroud", 0.015, 0.24, 0.31, 0.04, METAL, segments=12, r1=0.012)
    rod(c, "muzzle", 0.009, 0.31, 0.338, 0.04, METAL, segments=12)
    rod(c, "band", 0.016, 0.24, 0.247, 0.04, BRASS, segments=12)
    shaped(c, "grip", [(0.085, 0.0), (0.124, 0.0), (0.112, -0.035, 0.012), (0.11, -0.07, 0.006),
                       (0.072, -0.072, 0.006), (0.078, -0.03, 0.015)], 0.015, BODY, bevel=0.003)
    guard(c, 0.124, 0.0, 0.045, 0.026, METAL)
    shaped(c, "magazine", [(0.15, 0.0), (0.18, 0.0), (0.184, -0.06, 0.02), (0.18, -0.12, 0.004),
                           (0.152, -0.12, 0.004), (0.155, -0.06, 0.02)], 0.012, METAL, bevel=0.002)
    shaped(c, "stock", [(0.062, 0.05), (0.0, 0.05, 0.008), (-0.01, 0.02), (0.0, -0.012, 0.008), (0.062, 0.004),
                        (0.062, 0.012), (0.008, 0.0, 0.004), (0.002, 0.02), (0.008, 0.042, 0.004), (0.062, 0.042)],
           0.006, METAL, bevel=0.0015)
    return 0.04


def assault_rifle(c):
    # a bullpup: the stock is the body, a long carry-handle loop over the top, the magazine behind the grip
    shaped(c, "body", [(0.0, -0.022, 0.004), (0.065, -0.022), (0.09, 0.0, 0.01), (0.33, 0.0), (0.36, 0.008, 0.008),
                       (0.47, 0.012), (0.475, 0.05, 0.004), (0.33, 0.058), (0.06, 0.058, 0.01), (0.0, 0.06, 0.004)],
           0.02, BODY, bevel=0.004)
    shaped(c, "handle", [(0.075, 0.056), (0.09, 0.126, 0.012), (0.44, 0.126, 0.012), (0.462, 0.05),
                         (0.442, 0.052), (0.426, 0.11, 0.008), (0.106, 0.11, 0.008), (0.094, 0.056)], 0.008, METAL,
           bevel=0.002)
    shaped(c, "grip", [(0.24, 0.0), (0.276, 0.0), (0.27, -0.035, 0.01), (0.268, -0.062, 0.005),
                       (0.236, -0.062, 0.005), (0.234, -0.025, 0.012)], 0.016, METAL, bevel=0.003)
    guard(c, 0.276, 0.0, 0.052, 0.058, METAL)
    shaped(c, "magazine", [(0.12, 0.0), (0.155, 0.0), (0.16, -0.035, 0.02), (0.172, -0.068, 0.004),
                           (0.138, -0.074, 0.004), (0.126, -0.04, 0.02)], 0.012, METAL, bevel=0.002)
    shaped(c, "mag_plate", [(0.137, -0.074), (0.173, -0.067), (0.175, -0.074), (0.139, -0.081)], 0.014, BRASS,
           bevel=0.001)
    rod(c, "band", 0.012, 0.475, 0.482, 0.03, BRASS, segments=12)
    rod(c, "barrel", 0.007, 0.482, 0.565, 0.03, METAL, segments=12)
    rod(c, "flash_hider", 0.0085, 0.565, 0.6, 0.03, METAL, segments=12, r1=0.0095)
    return 0.03


def heavy(c):
    # a top-fed light machine gun: a magazine curving up and forward, a barrel handle, a cone flash hider
    shaped(c, "stock", [(0.0, -0.04, 0.006), (0.05, -0.035), (0.17, 0.004), (0.2, 0.004), (0.2, 0.062),
                        (0.17, 0.064), (0.0, 0.056, 0.006)], 0.022, BODY, bevel=0.004)
    shaped(c, "grip", [(0.205, 0.0), (0.242, 0.0), (0.232, -0.04, 0.012), (0.23, -0.072, 0.006),
                       (0.196, -0.073, 0.006), (0.198, -0.03, 0.015)], 0.017, BODY, bevel=0.003)
    guard(c, 0.242, 0.0, 0.048, 0.028, METAL)
    shaped(c, "receiver", [(0.2, 0.0), (0.405, 0.0, 0.01), (0.42, 0.015), (0.42, 0.058, 0.006), (0.4, 0.07),
                           (0.2, 0.07)], 0.024, BODY, bevel=0.004)
    shaped(c, "magazine", [(0.285, 0.068), (0.33, 0.068), (0.36, 0.14, 0.03), (0.39, 0.188, 0.004),
                           (0.35, 0.2, 0.004), (0.315, 0.14, 0.03)], 0.014, METAL, bevel=0.002)
    shaped(c, "mag_cap", [(0.349, 0.2), (0.391, 0.187), (0.395, 0.194), (0.352, 0.208)], 0.016, BRASS, bevel=0.001)
    rod(c, "barrel", 0.012, 0.42, 0.7, 0.04, METAL, segments=12, r1=0.0105)
    shaped(c, "barrel_handle", [(0.45, 0.05), (0.462, 0.05), (0.5, 0.09, 0.004), (0.488, 0.096)], 0.005, METAL,
           bevel=0.001)
    rod(c, "gas_tube", 0.007, 0.42, 0.6, 0.014, METAL, segments=10)
    shaped(c, "bipod", [(0.56, 0.0, 0.004), (0.68, 0.0), (0.69, -0.008, 0.004), (0.69, 0.008), (0.56, 0.008, 0.004)],
           0.016, METAL, bevel=0.002)
    rod(c, "band", 0.014, 0.69, 0.7, 0.04, BRASS, segments=12)
    rod(c, "flash_hider", 0.012, 0.7, 0.75, 0.04, METAL, segments=12, r1=0.018)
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
