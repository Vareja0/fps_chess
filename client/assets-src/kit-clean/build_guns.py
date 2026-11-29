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
    shaped(c, "slide", [(-0.1, 0.09), (0.1, 0.09), (0.1, 0.12, 0.006), (0.09, 0.13, 0.004), (-0.096, 0.13, 0.004),
                        (-0.102, 0.122, 0.004)], 0.013, METAL)
    shaped(c, "frame", [(0.09, 0.09), (-0.096, 0.09), (-0.104, 0.082, 0.006), (-0.1, 0.06), (-0.11, -0.03, 0.004),
                        (-0.064, -0.03, 0.004), (-0.054, 0.02, 0.006), (-0.05, 0.068, 0.004), (0.09, 0.07, 0.004)],
           0.0125, BODY)
    guard(c, -0.05, 0.07, 0.05, 0.026, METAL)
    shaped(c, "base_plate", [(-0.113, -0.038), (-0.061, -0.038), (-0.062, -0.03), (-0.111, -0.03)], 0.015, BRASS,
           bevel=0.0012)
    shaped(c, "sight", [(0.083, 0.13), (0.094, 0.13), (0.092, 0.137, 0.002), (0.086, 0.137)], 0.0025, BRASS,
           bevel=0.0)
    rod(c, "barrel", 0.0075, 0.1, 0.105, 0.11, METAL, segments=12)
    return 0.11


def shotgun(c):
    shaped(c, "stock", [(0.0, -0.05, 0.006), (0.07, -0.03), (0.125, -0.01, 0.02), (0.13, -0.05, 0.006),
                        (0.16, -0.055, 0.008), (0.17, 0.0), (0.17, 0.05), (0.11, 0.046, 0.03), (0.0, 0.04, 0.006)],
           0.018, BODY, bevel=0.004)
    shaped(c, "receiver", [(0.165, 0.0), (0.31, 0.0), (0.31, 0.044), (0.3, 0.056, 0.01), (0.18, 0.058, 0.012),
                           (0.165, 0.05)], 0.02, METAL, bevel=0.003)
    guard(c, 0.175, 0.0, 0.055, 0.03, METAL)
    rod(c, "barrel", 0.0125, 0.31, 0.64, 0.04, METAL, segments=12, r1=0.011)
    rod(c, "tube", 0.011, 0.31, 0.57, 0.015, METAL, segments=12)
    shaped(c, "pump", [(0.36, -0.004, 0.012), (0.49, -0.004, 0.012), (0.5, 0.016), (0.49, 0.035, 0.012),
                       (0.36, 0.035, 0.012), (0.35, 0.016)], 0.02, BODY, bevel=0.003)
    rod(c, "band", 0.0135, 0.6, 0.61, 0.039, BRASS, segments=12)
    rod(c, "bead", 0.003, 0.626, 0.632, 0.053, BRASS, segments=6)
    return 0.04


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
    shaped(c, "stock", [(0.0, -0.03, 0.006), (0.15, 0.0), (0.15, 0.052), (0.09, 0.05, 0.02), (0.05, 0.06, 0.012),
                        (0.0, 0.058, 0.006)], 0.019, BODY, bevel=0.004)
    shaped(c, "receiver", [(0.145, 0.0), (0.33, 0.0, 0.012), (0.35, 0.02), (0.35, 0.062), (0.31, 0.068, 0.006),
                           (0.3, 0.084, 0.006), (0.175, 0.084, 0.006), (0.165, 0.066, 0.006), (0.145, 0.06)],
           0.021, BODY, bevel=0.003)
    shaped(c, "handguard", [(0.35, 0.006), (0.47, 0.012, 0.006), (0.48, 0.022), (0.48, 0.05),
                            (0.47, 0.058, 0.006), (0.35, 0.062)], 0.02, METAL, bevel=0.004)
    rod(c, "band", 0.024, 0.48, 0.488, 0.034, BRASS, segments=12)
    rod(c, "barrel", 0.008, 0.488, 0.548, 0.034, METAL, segments=12)
    rod(c, "brake", 0.012, 0.548, 0.575, 0.034, METAL, segments=12, r1=0.01)
    shaped(c, "grip", [(0.168, 0.0), (0.206, 0.0), (0.196, -0.04, 0.012), (0.194, -0.075, 0.006),
                       (0.158, -0.076, 0.006), (0.16, -0.03, 0.015)], 0.016, METAL, bevel=0.003)
    guard(c, 0.206, 0.0, 0.044, 0.026, METAL)
    shaped(c, "magazine", [(0.25, 0.0), (0.288, 0.0), (0.296, -0.06, 0.03), (0.318, -0.11, 0.004),
                           (0.284, -0.122, 0.004), (0.262, -0.065, 0.03)], 0.013, METAL, bevel=0.002)
    shaped(c, "mag_plate", [(0.283, -0.122), (0.319, -0.109), (0.322, -0.116), (0.286, -0.13)], 0.015, BRASS,
           bevel=0.001)
    return 0.034


def heavy(c):
    shaped(c, "stock", [(0.0, -0.04, 0.008), (0.17, 0.0), (0.17, 0.066), (0.1, 0.06, 0.025), (0.0, 0.052, 0.008)],
           0.022, BODY, bevel=0.004)
    shaped(c, "grip", [(0.168, 0.0), (0.206, 0.0), (0.196, -0.04, 0.012), (0.194, -0.075, 0.006),
                       (0.158, -0.076, 0.006), (0.16, -0.03, 0.015)], 0.017, BODY, bevel=0.003)
    guard(c, 0.206, 0.0, 0.046, 0.028, METAL)
    shaped(c, "receiver", [(0.165, 0.0), (0.385, 0.0, 0.012), (0.4, 0.02), (0.4, 0.064, 0.008),
                           (0.38, 0.076), (0.18, 0.076, 0.01), (0.165, 0.066)], 0.025, BODY, bevel=0.004)
    shaped(c, "magazine", [(0.25, 0.07), (0.3, 0.07), (0.31, 0.12, 0.03), (0.345, 0.168, 0.004),
                           (0.302, 0.184, 0.004), (0.272, 0.13, 0.03)], 0.014, METAL, bevel=0.002)
    shaped(c, "mag_cap", [(0.301, 0.184), (0.346, 0.167), (0.35, 0.174), (0.304, 0.192)], 0.016, BRASS, bevel=0.001)
    shaped(c, "handle", [(0.325, 0.074), (0.333, 0.074), (0.336, 0.096, 0.004), (0.372, 0.096, 0.004),
                         (0.375, 0.074), (0.383, 0.074), (0.38, 0.105, 0.008), (0.328, 0.105, 0.008)], 0.006, METAL,
           bevel=0.001)
    rod(c, "barrel", 0.013, 0.4, 0.7, 0.04, METAL, segments=12, r1=0.011)
    for k, x in enumerate((0.43, 0.47, 0.51)):  # cooling fins
        rod(c, f"fin_{k}", 0.019, x, x + 0.018, 0.04, METAL, segments=12)
    rod(c, "band", 0.0155, 0.69, 0.7, 0.04, BRASS, segments=12)
    rod(c, "flash_hider", 0.013, 0.7, 0.735, 0.04, METAL, segments=12, r1=0.017)
    shaped(c, "bipod", [(0.5, 0.004, 0.004), (0.675, 0.004), (0.69, -0.006, 0.004), (0.69, 0.016),
                        (0.5, 0.016, 0.004)], 0.016, METAL, bevel=0.002)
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
