# Build (and optionally export) the first-person guns: realistic shapes in the arena kit's flat colours.
# Parts are lofts (rounded cross-sections changing along a path: stocks, receivers, grips, magazines) and sweeps
# (thin tubes along a path: trigger guards, carry handles), with boolean cuts (ejection ports, serrations, grooves).
# Real-world sizes in metres (a striker pistol, a humpback pump shotgun, a compact SMG, a bullpup rifle, a top-fed
# LMG); each gun stands upright with its muzzle along +x (client/src/render/guns.ts fits it to the view).
# Three materials the game recolours: body (the weapon's colour), metal, brass.
# Prints each gun's bore height as a fraction of its height (BORE_HEIGHT in guns.ts).
# Preview inside Blender: p = "<repo>/client/assets-src/kit-clean/build_guns.py"; exec(open(p).read(), {"__file__": p}).
# Export: blender -b --factory-startup --python client/assets-src/kit-clean/build_guns.py -- --export
import math
import os

from mathutils import Matrix, Vector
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


# ---- shape helpers ----

def rounded_path(points, steps=4):
    """An open path [(x, z) or (x, z, r)...]: an inner point with r becomes a curve (r its reach)."""
    out = []
    for i, p in enumerate(points):
        if len(p) == 2 or i == 0 or i == len(points) - 1:
            out.append(p[:2])
            continue
        (x, z, r), a, b = p, points[i - 1], points[i + 1]

        def toward(q):
            dx, dz = q[0] - x, q[1] - z
            d = math.hypot(dx, dz)
            t = min(r, d * 0.45) / d
            return (x + dx * t, z + dz * t)
        p0, p2 = toward(a), toward(b)
        for k in range(steps + 1):
            t = k / steps
            out.append(((1 - t) ** 2 * p0[0] + 2 * (1 - t) * t * x + t * t * p2[0],
                        (1 - t) ** 2 * p0[1] + 2 * (1 - t) * t * z + t * t * p2[1]))
    return out


def _ring(cx, cz, ux, uz, h, w, n, y, ring):
    pts = []
    for i in range(ring):
        a = 2 * math.pi * i / ring
        ca, sa = math.cos(a), math.sin(a)
        c = math.copysign(abs(ca) ** (2 / n), ca)
        s = math.copysign(abs(sa) ** (2 / n), sa)
        pts.append((cx + ux * h / 2 * c, y + w / 2 * s, cz + uz * h / 2 * c))
    return pts


def loft(c, name, sections, mat, ring=20, vertical=False, y=0.0, smooth=True):
    """A loft through sections (cx, cz, h, w, n): a superellipse (n=2 ellipse, larger = boxier) of height h (across
    the path, in the side plane) and width w (sideways), centred on the path point. `vertical` keeps every ring
    upright (a receiver along x) instead of square to the path."""
    verts, faces_ = [], []
    m = len(sections)
    for i, (cx, cz, h, w, n) in enumerate(sections):
        if vertical:
            ux, uz = 0.0, 1.0
        else:
            a = sections[max(i - 1, 0)]
            b = sections[min(i + 1, m - 1)]
            tx, tz = b[0] - a[0], b[1] - a[1]
            d = math.hypot(tx, tz) or 1.0
            ux, uz = -tz / d, tx / d
        verts += _ring(cx, cz, ux, uz, h, w, n, y, ring)
    for i in range(m - 1):
        for k in range(ring):
            a, b = i * ring + k, i * ring + (k + 1) % ring
            faces_.append([a, b, b + ring, a + ring])
    faces_.append(list(range(ring))[::-1])
    faces_.append(list(range((m - 1) * ring, m * ring)))
    o = mesh(c, name, verts, faces_, mat)
    if smooth:
        for p in o.data.polygons:
            p.use_smooth = len(p.vertices) == 4
    return o


def loft_x(c, name, sections, mat, ring=20, y=0.0):
    """A loft along +x with upright rings: sections (x, z_bottom, z_top, w, n)."""
    return loft(c, name, [(x, (z0 + z1) / 2, z1 - z0, w, n) for x, z0, z1, w, n in sections], mat, ring=ring,
                vertical=True, y=y)


def sweep(c, name, path, h, w, mat, n=2.4, y=0.0, ring=10):
    """A thin tube (h across, w sideways) along a rounded open path."""
    pts = rounded_path(path)
    return loft(c, name, [(x, z, h, w, n) for x, z in pts], mat, ring=ring, y=y)


def tube(c, name, r, x0, x1, z, mat, r1=None, y=0.0, segments=20):
    """A smooth cylinder or cone along +x."""
    o = rod(c, name, r, x0, x1, z, mat, segments=segments, y=y, r1=r1)
    for p in o.data.polygons:
        p.use_smooth = len(p.vertices) == 4
    return o


def block(c, name, mn, mx, mat, bevel=0.0015):
    return box(c, name, mn, mx, mat, bevel=bevel, segments=2)


def cut(o, mn, mx):
    """Carve an axis-aligned box out of `o` (an ejection port, a groove)."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    for v in bm.verts:
        v.co = Vector([mn[i] if v.co[i] < 0 else mx[i] for i in range(3)])
    me = bpy.data.meshes.new("cutter")
    bm.to_mesh(me)
    bm.free()
    cutter = bpy.data.objects.new("cutter", me)
    o.users_collection[0].objects.link(cutter)
    mod = o.modifiers.new("cut", "BOOLEAN")
    mod.operation = "DIFFERENCE"
    mod.solver = "EXACT"
    mod.object = cutter
    dg = bpy.context.evaluated_depsgraph_get()
    new = bpy.data.meshes.new_from_object(o.evaluated_get(dg))
    o.modifiers.remove(mod)
    old = o.data
    o.data = new
    bpy.data.meshes.remove(old)
    bpy.data.objects.remove(cutter, do_unlink=True)
    bpy.data.meshes.remove(me)
    return o


# ---- the guns ----

def pistol(c):
    # a striker pistol (about 186 x 138 mm): squared slide with chamfered top, ejection port, rear serrations,
    # polymer frame with a rail, a 22-degree grip, a squared trigger guard
    slide = loft_x(c, "slide", [(-0.093, 0.1, 0.129, 0.0245, 5), (-0.09, 0.1, 0.131, 0.0255, 6),
                                (0.082, 0.1, 0.131, 0.0255, 6), (0.093, 0.101, 0.126, 0.0235, 5)], METAL)
    for k in range(7):
        x = -0.086 + k * 0.0045
        cut(slide, (x, -0.02, 0.105), (x + 0.0018, -0.0118, 0.128))
        cut(slide, (x, 0.0118, 0.105), (x + 0.0018, 0.02, 0.128))
    cut(slide, (0.0, 0.004, 0.118), (0.046, 0.02, 0.14))  # ejection port (right side)
    block(c, "hood", (0.001, -0.0075, 0.112), (0.045, 0.0075, 0.127), METAL, bevel=0.002)
    tube(c, "barrel", 0.0068, 0.088, 0.0935, 0.112, METAL)
    block(c, "rear_sight", (-0.087, -0.0085, 0.13), (-0.077, 0.0085, 0.1365), METAL, bevel=0.0012)
    block(c, "front_sight", (0.082, -0.0018, 0.13), (0.089, 0.0018, 0.1365), BRASS, bevel=0.0008)
    frame = loft_x(c, "frame", [(-0.09, 0.088, 0.1005, 0.026, 4), (-0.04, 0.084, 0.1005, 0.026, 4),
                                (0.0, 0.082, 0.1005, 0.023, 4), (0.088, 0.082, 0.1005, 0.023, 4),
                                (0.091, 0.086, 0.1, 0.021, 3)], BODY)
    for k in range(3):  # rail slots
        x = 0.035 + k * 0.016
        cut(frame, (x, -0.02, 0.081), (x + 0.006, 0.02, 0.085))
    # the grip: fuller at the top (the beavertail), a palm swell, slimmer above the magazine base
    loft(c, "grip", [(-0.0665, 0.092, 0.054, 0.026, 3), (-0.068, 0.084, 0.056, 0.028, 3), (-0.073, 0.062, 0.05, 0.03, 2.8),
                     (-0.08, 0.04, 0.051, 0.031, 2.8), (-0.087, 0.018, 0.049, 0.03, 3), (-0.09, 0.008, 0.049, 0.031, 3)],
         BODY)
    loft(c, "base_plate", [(-0.0905, 0.006, 0.055, 0.033, 4), (-0.0918, 0.001, 0.055, 0.033, 4)], BRASS, ring=12)
    sweep(c, "guard", [(-0.05, 0.07), (-0.044, 0.058, 0.006), (0.006, 0.056, 0.008), (0.012, 0.07, 0.004),
                       (0.012, 0.083)], 0.0055, 0.01, METAL)
    sweep(c, "trigger", [(-0.016, 0.082), (-0.014, 0.072, 0.004), (-0.019, 0.063)], 0.004, 0.006, METAL)
    # the magazine body, hidden inside the grip until it drops (the base plate rides on it)
    loft(c, "magazine", [(-0.069, 0.078, 0.04, 0.021, 4), (-0.08, 0.04, 0.04, 0.022, 4), (-0.089, 0.008, 0.04, 0.022, 4)],
         METAL)
    return 0.112


def shotgun(c):
    # a humpback pump shotgun (about 1.12 m): walnut stock with a pistol-grip wrist and a rubber pad, a receiver
    # that is highest at its rear, a long barrel with a brass bead, a grooved pump on the magazine tube
    loft_x(c, "stock", [(0.0, -0.088, 0.035, 0.04, 2.6), (0.08, -0.078, 0.037, 0.04, 2.6),
                        (0.2, -0.055, 0.032, 0.036, 2.4), (0.27, -0.038, 0.026, 0.031, 2.2),
                        (0.31, -0.05, 0.026, 0.033, 2.3), (0.34, -0.052, 0.03, 0.036, 2.6),
                        (0.36, -0.032, 0.036, 0.04, 3)], BODY)
    loft_x(c, "butt_pad", [(-0.016, -0.089, 0.036, 0.04, 2.8), (0.0, -0.089, 0.036, 0.041, 2.8)], METAL, ring=16)
    rec = loft_x(c, "receiver", [(0.358, -0.03, 0.05, 0.041, 5), (0.44, -0.03, 0.054, 0.042, 5),
                                 (0.5, -0.028, 0.04, 0.041, 5), (0.56, -0.024, 0.03, 0.038, 4)], METAL)
    cut(rec, (0.43, 0.012, 0.0), (0.5, 0.03, 0.03))  # ejection port (right)
    cut(rec, (0.4, -0.012, -0.04), (0.5, 0.012, -0.024))  # loading port (bottom)
    sweep(c, "guard", [(0.37, -0.026), (0.372, -0.052, 0.008), (0.43, -0.054, 0.01), (0.44, -0.026)], 0.006,
          0.011, METAL)
    sweep(c, "trigger", [(0.402, -0.027), (0.4, -0.04, 0.005), (0.394, -0.048)], 0.005, 0.006, METAL)
    tube(c, "barrel", 0.0108, 0.56, 1.12, 0.018, METAL, r1=0.0102)
    tube(c, "bead", 0.0022, 1.105, 1.11, 0.0302, BRASS, segments=8)
    tube(c, "tube", 0.0112, 0.56, 0.95, -0.008, METAL)
    tube(c, "tube_cap", 0.0118, 0.95, 0.965, -0.008, BRASS)
    tube(c, "shell", 0.0095, 0.42, 0.49, -0.045, BRASS, segments=12)  # loaded through the port; hidden at rest
    pump = loft_x(c, "pump", [(0.62, -0.032, 0.012, 0.04, 2.4), (0.625, -0.034, 0.014, 0.045, 2.4),
                              (0.795, -0.034, 0.014, 0.045, 2.4), (0.8, -0.032, 0.012, 0.04, 2.4)], BODY)
    for k in range(7):  # grooves round the pump
        x = 0.645 + k * 0.021
        cut(pump, (x, -0.04, -0.045), (x + 0.005, 0.04, 0.03))
        block(c, f"groove_{k}", (x, -0.019, -0.031), (x + 0.005, 0.019, 0.011), BODY, bevel=0.0)
    return 0.018


def smg(c):
    # a compact SMG (about 0.55 m, stock collapsed): round receiver tube, cocking tube over the barrel, a curved
    # magazine ahead of the grip, a slim handguard, a retractable stock on two rails
    tube(c, "receiver", 0.021, 0.17, 0.4, 0.012, METAL)
    tube(c, "end_cap", 0.022, 0.16, 0.17, 0.012, METAL)
    tube(c, "cocking_tube", 0.011, 0.4, 0.5, 0.024, METAL)
    block(c, "cocking_handle", (0.47, -0.026, 0.018), (0.478, -0.01, 0.03), METAL, bevel=0.0015)
    loft_x(c, "lower", [(0.17, -0.032, -0.004, 0.032, 4), (0.31, -0.032, -0.004, 0.032, 4),
                        (0.32, -0.02, -0.004, 0.03, 3)], BODY)
    loft(c, "grip", [(0.215, -0.03, 0.036, 0.029, 3), (0.208, -0.07, 0.038, 0.03, 3), (0.198, -0.11, 0.036, 0.031, 3)],
         BODY)
    sweep(c, "guard", [(0.232, -0.031), (0.236, -0.055, 0.006), (0.288, -0.056, 0.008), (0.296, -0.031)], 0.0055,
          0.01, METAL)
    sweep(c, "trigger", [(0.256, -0.032), (0.255, -0.042, 0.004), (0.25, -0.05)], 0.004, 0.006, METAL)
    loft_x(c, "mag_well", [(0.325, -0.03, 0.0, 0.03, 4), (0.37, -0.03, 0.0, 0.03, 4)], METAL, ring=16)
    loft(c, "magazine", [(0.347, -0.025, 0.032, 0.019, 4), (0.35, -0.07, 0.033, 0.019, 4),
                         (0.36, -0.115, 0.033, 0.019, 4), (0.378, -0.16, 0.032, 0.019, 4)], METAL)
    loft(c, "mag_plate", [(0.379, -0.163, 0.036, 0.022, 4), (0.381, -0.168, 0.036, 0.022, 4)], BRASS, ring=12)
    loft_x(c, "handguard", [(0.4, -0.03, 0.012, 0.04, 2.6), (0.49, -0.028, 0.012, 0.038, 2.6),
                            (0.5, -0.02, 0.01, 0.03, 2.4)], BODY)
    tube(c, "barrel", 0.0075, 0.5, 0.548, 0.004, METAL)
    tube(c, "band", 0.0095, 0.53, 0.538, 0.004, BRASS)
    block(c, "front_sight", (0.475, -0.009, 0.034), (0.488, 0.009, 0.05), METAL, bevel=0.002)
    rs = tube(c, "rear_sight", 0.009, -0.009, 0.009, 0.0, METAL, segments=12)  # a drum, turned sideways
    rs.rotation_euler = (0, 0, math.radians(90))
    rs.location = (0.19, 0.0, 0.042)
    for sgn in (-1, 1):  # stock rails
        tube(c, f"rail_{sgn}", 0.004, 0.02, 0.17, 0.012, METAL, y=sgn * 0.016, segments=10)
    loft_x(c, "butt", [(0.0, -0.045, 0.035, 0.04, 3), (0.02, -0.045, 0.035, 0.038, 3)], METAL, ring=16)
    return 0.004


def assault_rifle(c):
    # a bullpup rifle (about 0.76 m): a deep body that is its own stock (cheek rest, rubber pad), the magazine
    # behind the grip, a long carry handle over the top, a full-hand trigger guard, a ringed muzzle
    body = loft_x(c, "body", [(0.0, -0.068, 0.04, 0.046, 4), (0.03, -0.072, 0.056, 0.048, 4),
                              (0.15, -0.065, 0.058, 0.048, 4), (0.18, -0.06, 0.05, 0.048, 4),
                              (0.27, -0.048, 0.048, 0.046, 4), (0.3, -0.022, 0.045, 0.044, 4),
                              (0.44, -0.022, 0.04, 0.044, 4), (0.47, -0.03, 0.038, 0.046, 3),
                              (0.6, -0.028, 0.032, 0.04, 3), (0.615, -0.018, 0.024, 0.03, 2.6)], BODY)
    cut(body, (0.2, 0.016, 0.005), (0.26, 0.03, 0.03))  # ejection port (right)
    loft_x(c, "butt_pad", [(-0.014, -0.069, 0.041, 0.046, 4), (0.0, -0.069, 0.041, 0.047, 4)], METAL, ring=16)
    sweep(c, "handle", [(0.09, 0.05), (0.11, 0.094, 0.012), (0.52, 0.094, 0.012), (0.56, 0.035)], 0.016, 0.02,
          METAL, n=3)
    loft(c, "grip", [(0.335, -0.02, 0.036, 0.029, 3), (0.328, -0.06, 0.038, 0.03, 3), (0.318, -0.105, 0.036, 0.031, 3)],
         METAL)
    sweep(c, "guard", [(0.31, -0.11), (0.41, -0.112, 0.012), (0.43, -0.03)], 0.007, 0.022, METAL)
    sweep(c, "trigger", [(0.365, -0.024), (0.364, -0.036, 0.004), (0.358, -0.045)], 0.004, 0.006, METAL)
    loft(c, "magazine", [(0.21, -0.06, 0.06, 0.024, 4), (0.214, -0.1, 0.06, 0.024, 4), (0.225, -0.14, 0.059, 0.024, 4),
                         (0.243, -0.175, 0.058, 0.024, 4)], METAL)
    loft(c, "mag_plate", [(0.244, -0.177, 0.064, 0.027, 4), (0.247, -0.183, 0.064, 0.027, 4)], BRASS, ring=12)
    tube(c, "barrel", 0.009, 0.6, 0.7, 0.004, METAL)
    tube(c, "band", 0.0125, 0.69, 0.7, 0.004, BRASS)
    tube(c, "muzzle", 0.011, 0.7, 0.757, 0.004, METAL)
    for k in range(3):
        tube(c, f"ring_{k}", 0.013, 0.71 + k * 0.014, 0.716 + k * 0.014, 0.004, METAL)
    block(c, "front_sight", (0.52, -0.004, 0.096), (0.53, 0.004, 0.11), METAL, bevel=0.001)
    block(c, "charging_handle", (0.4, -0.005, 0.04), (0.412, 0.005, 0.072), METAL, bevel=0.0015)  # under the handle
    return 0.004


def heavy(c):
    # a top-fed light machine gun (about 1.16 m): a butt narrowing to the receiver, a long boxy receiver, a magazine
    # curving up and forward, a barrel with a carrying handle, a gas cylinder underneath, a folded bipod, a cone
    # flash hider
    loft_x(c, "butt", [(0.0, -0.09, 0.022, 0.044, 3.5), (0.04, -0.09, 0.026, 0.045, 3.5),
                       (0.12, -0.075, 0.03, 0.043, 3.2), (0.2, -0.05, 0.033, 0.04, 3), (0.24, -0.036, 0.033, 0.036, 2.8),
                       (0.28, -0.034, 0.04, 0.046, 4)], BODY)
    loft_x(c, "butt_pad", [(-0.014, -0.091, 0.023, 0.044, 3.5), (0.0, -0.091, 0.023, 0.045, 3.5)], METAL, ring=16)
    rec = loft_x(c, "receiver", [(0.28, -0.035, 0.042, 0.05, 6), (0.56, -0.035, 0.042, 0.05, 6),
                                 (0.59, -0.026, 0.034, 0.044, 4)], BODY)
    cut(rec, (0.4, -0.012, -0.04), (0.47, 0.012, -0.028))  # ejection opening (bottom)
    loft(c, "grip", [(0.345, -0.03, 0.04, 0.03, 3), (0.336, -0.07, 0.042, 0.031, 3), (0.325, -0.115, 0.04, 0.032, 3)],
         BODY)
    sweep(c, "guard", [(0.362, -0.034), (0.366, -0.062, 0.006), (0.42, -0.064, 0.008), (0.428, -0.034)], 0.006,
          0.011, METAL)
    sweep(c, "trigger", [(0.388, -0.036), (0.386, -0.048, 0.005), (0.38, -0.056)], 0.0045, 0.006, METAL)
    loft(c, "magazine", [(0.43, 0.035, 0.075, 0.03, 4), (0.432, 0.08, 0.075, 0.03, 4), (0.445, 0.13, 0.074, 0.03, 4),
                         (0.472, 0.18, 0.072, 0.03, 4)], METAL)
    loft(c, "mag_cap", [(0.474, 0.182, 0.078, 0.033, 4), (0.478, 0.189, 0.078, 0.033, 4)], BRASS, ring=12)
    tube(c, "barrel", 0.0135, 0.59, 1.1, 0.0, METAL, r1=0.012)
    tube(c, "barrel_nut", 0.02, 0.59, 0.625, 0.0, METAL)
    sweep(c, "handle", [(0.64, 0.012), (0.648, 0.062, 0.01), (0.72, 0.062, 0.01), (0.728, 0.012)], 0.012, 0.016,
          METAL, n=3)
    tube(c, "gas_cylinder", 0.011, 0.6, 0.94, -0.032, METAL)
    block(c, "gas_block", (0.93, -0.012, -0.045), (0.96, 0.012, 0.012), METAL, bevel=0.004)
    tube(c, "bipod_clamp", 0.016, 0.84, 0.86, -0.032, METAL)
    for sgn in (-1, 1):  # bipod legs folded back along the gas cylinder
        sweep(c, f"bipod_{sgn}", [(0.85, -0.036), (0.64, -0.05)], 0.009, 0.008, METAL, y=sgn * 0.019)
        block(c, f"foot_{sgn}", (0.625, sgn * 0.019 - 0.007, -0.06), (0.645, sgn * 0.019 + 0.007, -0.042), METAL,
              bevel=0.002)
    block(c, "front_sight", (1.06, -0.004, 0.012), (1.07, 0.004, 0.034), METAL, bevel=0.001)
    block(c, "cocking_handle", (0.5, 0.024, -0.006), (0.52, 0.042, 0.01), METAL, bevel=0.002)  # right side
    tube(c, "band", 0.0135, 1.09, 1.1, 0.0, BRASS)
    tube(c, "flash_hider", 0.013, 1.1, 1.156, 0.0, METAL, r1=0.021)
    return 0.0


# ---- the reload clips: one per gun, frames 0..100 = reload progress 0..1, rest pose at both ends ----

FRAMES = 100


def part(c, name):
    """The collection's object called `name` (Blender may have suffixed it)."""
    return next(o for o in c.objects if o.name == name or o.name.startswith(name + "."))


def pivot_at_centre(o):
    """Move the object's origin to its bounding-box centre, the mesh staying put (so scaling hides it in place)."""
    pts = [Vector(v) for v in o.bound_box]
    centre = sum(pts, Vector()) / 8
    o.data.transform(Matrix.Translation(-centre))
    o.location = o.location + centre


def ride(child, parent):
    """`child` moves with `parent` (a base plate on its magazine, sights on the slide)."""
    bpy.context.view_layer.update()
    child.parent = parent
    child.matrix_parent_inverse = parent.matrix_world.inverted()


def keys(o, frames, rest_scale=1.0):
    """Keyframes [(progress, (dx, dy, dz), scale)...] relative to the rest pose; the clip starts and ends at rest."""
    rest = o.location.copy()
    for t, d, s in [(0.0, (0, 0, 0), rest_scale)] + frames + [(1.0, (0, 0, 0), rest_scale)]:
        f = round(t * FRAMES)
        o.location = rest + Vector(d)
        o.scale = (s, s, s)
        o.keyframe_insert("location", frame=f)
        o.keyframe_insert("scale", frame=f)
    o.location = rest
    o.scale = (rest_scale,) * 3


def along(axis, dist):
    n = math.hypot(axis[0], axis[1])
    return (axis[0] / n * dist, 0.0, axis[1] / n * dist)


def swap(o, axis, t0, out_at, gone_at, back_at, in_at):
    """A magazine swap: out along `axis` (x, z), away and hidden, a fresh one appears below and slides home."""
    keys(o, [(t0, (0, 0, 0), 1.0), (out_at, along(axis, 0.08), 1.0), (gone_at, along(axis, 0.2), 0.0),
             (back_at - 0.04, along(axis, 0.12), 0.0), (back_at, along(axis, 0.12), 1.0),
             (in_at - 0.03, along(axis, 0.004), 1.0), (in_at, (0, 0, 0), 1.0)])


def rack(o, t0, back_at, home_at, dist, lift=0.0):
    """A slide, pump or handle pulled back `dist` (and lifted into a notch), then let go."""
    frames = [(t0, (0, 0, 0), 1.0), (back_at, (-dist, 0, 0), 1.0)]
    if lift:
        frames.append((back_at + 0.03, (-dist, 0, lift), 1.0))
    frames.append((home_at, (0, 0, 0), 1.0))
    keys(o, frames)


def anim_pistol(c):
    mag, slide = part(c, "magazine"), part(c, "slide")
    pivot_at_centre(mag)
    ride(part(c, "base_plate"), mag)
    for n in ("hood", "barrel", "rear_sight", "front_sight"):
        ride(part(c, n), slide)
    swap(mag, (-0.0235, -0.084), 0.1, 0.24, 0.3, 0.4, 0.56)
    rack(slide, 0.64, 0.71, 0.75, 0.024)


def anim_shotgun(c):
    shell, pump = part(c, "shell"), part(c, "pump")
    pivot_at_centre(shell)
    for k in range(7):
        ride(part(c, f"groove_{k}"), pump)
    frames = [(0.1, (0, 0, -0.05), 0.0)]
    for k in range(4):  # four shells: up from below into the port, pushed forward into the tube
        t = 0.12 + k * 0.15
        frames += [(t, (0, 0, -0.05), 0.0), (t + 0.02, (0, 0, -0.05), 1.0), (t + 0.07, (0, 0, 0.0), 1.0),
                   (t + 0.12, (0.05, 0, 0.03), 1.0), (t + 0.13, (0.05, 0, 0.03), 0.0)]
    keys(shell, frames, rest_scale=0.0)  # hidden at rest
    rack(pump, 0.78, 0.85, 0.91, 0.08)


def anim_smg(c):
    mag, handle = part(c, "magazine"), part(c, "cocking_handle")
    pivot_at_centre(mag)
    ride(part(c, "mag_plate"), mag)
    keys(handle, [(0.05, (0, 0, 0), 1.0), (0.13, (-0.07, 0, 0), 1.0), (0.16, (-0.07, 0, 0.008), 1.0),
                  (0.74, (-0.07, 0, 0.008), 1.0), (0.77, (-0.07, 0, 0), 1.0), (0.8, (0, 0, 0), 1.0)])
    swap(mag, (0.031, -0.135), 0.22, 0.34, 0.4, 0.5, 0.66)


def anim_rifle(c):
    mag, handle = part(c, "magazine"), part(c, "charging_handle")
    pivot_at_centre(mag)
    ride(part(c, "mag_plate"), mag)
    swap(mag, (0.033, -0.115), 0.12, 0.27, 0.33, 0.44, 0.62)
    rack(handle, 0.7, 0.78, 0.83, 0.09)


def anim_heavy(c):
    mag, handle = part(c, "magazine"), part(c, "cocking_handle")
    pivot_at_centre(mag)
    ride(part(c, "mag_cap"), mag)
    swap(mag, (0.042, 0.145), 0.1, 0.26, 0.32, 0.45, 0.62)  # lifted up off the top, a fresh one seated
    rack(handle, 0.7, 0.8, 0.86, 0.14)


ANIMS = {
    "Pistola_Limpo": anim_pistol,
    "Escopeta_Limpo": anim_shotgun,
    "Submetralhadora_Limpo": anim_smg,
    "Fuzil_Limpo": anim_rifle,
    "Metralhadora_Limpo": anim_heavy,
}
scene.render.fps = FRAMES
scene.frame_start, scene.frame_end = 0, FRAMES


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
    mn, mx = bounds(c)  # the rest pose (before the clip's keys)
    ANIMS[name](c)
    scene.frame_set(0)
    print(f"{name}: faces {faces(c)}, size {[round(mx[i] - mn[i], 3) for i in range(3)]}, "
          f"bore height {round((bore - mn[2]) / (mx[2] - mn[2]), 3)}")
    if EXPORT:
        export(c, os.path.join(ASSETS, name + ".glb"), animations=True)
