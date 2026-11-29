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


def side(c, name, outline, half, mat, y=0.0):
    """A side profile [(x, z)...] extruded `half` either side of the plane at `y`."""
    return prism(c, name, outline, y - half, y + half, mat, axis="y")


def trigger(c, x, z, size=1.0):
    """A trigger guard (bottom bar, front post) and a curved trigger, below `z` at `x` (the guard's rear)."""
    k = size
    box(c, "guard_bottom", (x, -0.004, z - 0.03 * k), (x + 0.05 * k, 0.004, z - 0.024 * k), METAL, bevel=0.0)
    side(c, "guard_front", [(x + 0.044 * k, z - 0.03 * k), (x + 0.05 * k, z - 0.03 * k), (x + 0.056 * k, z),
                            (x + 0.048 * k, z)], 0.004, METAL)
    side(c, "trigger", [(x + 0.022 * k, z), (x + 0.03 * k, z), (x + 0.026 * k, z - 0.012 * k),
                        (x + 0.018 * k, z - 0.02 * k), (x + 0.016 * k, z - 0.016 * k), (x + 0.021 * k, z - 0.01 * k)],
         0.003, METAL)


def rail(c, x0, x1, z, width, teeth):
    """A top rail: a base strip and evenly spaced teeth."""
    box(c, "rail_base", (x0, -width, z), (x1, width, z + 0.006), METAL, bevel=0.0)
    step = (x1 - x0) / teeth
    for k in range(teeth):
        a = x0 + k * step + step * 0.2
        box(c, f"rail_tooth_{k}", (a, -width - 0.002, z + 0.006), (a + step * 0.6, width + 0.002, z + 0.012), METAL,
            bevel=0.0)


def pistol(c):
    side(c, "slide", [(-0.1, 0.09), (0.1, 0.09), (0.1, 0.121), (0.093, 0.13), (-0.096, 0.13), (-0.1, 0.126)], 0.013,
         METAL)
    for k in range(4):  # rear serrations, cut as body-coloured strips on both sides
        x = -0.09 + k * 0.008
        for sgn in (-1, 1):
            box(c, f"serration_{k}_{sgn}", (x, sgn * 0.0131 - 0.0006, 0.097), (x + 0.003, sgn * 0.0131 + 0.0006, 0.124),
                BODY, bevel=0.0)
    box(c, "port", (0.0, 0.0125, 0.108), (0.042, 0.0138, 0.127), BODY, bevel=0.0)
    box(c, "rear_sight", (-0.094, -0.008, 0.13), (-0.084, 0.008, 0.138), METAL, bevel=0.001)
    box(c, "front_sight", (0.084, -0.0025, 0.13), (0.092, 0.0025, 0.137), BRASS, bevel=0.0)
    rod(c, "barrel", 0.0075, 0.1, 0.105, 0.11, METAL)
    side(c, "frame", [(-0.09, 0.07), (0.06, 0.07), (0.09, 0.076), (0.095, 0.09), (-0.09, 0.09)], 0.012, BODY)
    box(c, "dust_rail", (0.04, -0.01, 0.066), (0.09, 0.01, 0.07), BODY, bevel=0.0)
    box(c, "slide_stop", (-0.03, 0.012, 0.084), (0.005, 0.0145, 0.09), METAL, bevel=0.0)
    box(c, "hammer", (-0.106, -0.005, 0.112), (-0.1, 0.005, 0.124), METAL, bevel=0.0)
    side(c, "grip", [(-0.092, 0.072), (-0.048, 0.072), (-0.052, 0.04), (-0.06, 0.03), (-0.056, 0.015), (-0.064, 0.002),
                     (-0.066, -0.03), (-0.108, -0.03), (-0.1, 0.03), (-0.104, 0.06)], 0.014, BODY)
    for k in range(3):  # grip panel lines
        z = 0.0 + k * 0.018
        for sgn in (-1, 1):
            box(c, f"grip_line_{k}_{sgn}", (-0.098 + k * 0.004, sgn * 0.0142 - 0.0005, z),
                (-0.07 + k * 0.004, sgn * 0.0142 + 0.0005, z + 0.003), METAL, bevel=0.0)
    box(c, "base_plate", (-0.112, -0.016, -0.037), (-0.062, 0.016, -0.03), BRASS, bevel=0.001)
    trigger(c, -0.048, 0.07, size=1.0)
    return 0.11


def shotgun(c):
    side(c, "stock", [(0.0, -0.048), (0.06, -0.035), (0.13, -0.012), (0.17, -0.002), (0.17, 0.05), (0.12, 0.046),
                      (0.04, 0.04), (0.0, 0.04)], 0.018, BODY)
    box(c, "butt_pad", (-0.012, -0.019, -0.05), (0.0, 0.019, 0.042), METAL, bevel=0.003)
    side(c, "grip", [(0.12, -0.002), (0.168, 0.0), (0.155, -0.05), (0.13, -0.06), (0.115, -0.05)], 0.016, BODY)
    side(c, "receiver", [(0.16, 0.0), (0.31, 0.0), (0.31, 0.052), (0.3, 0.058), (0.17, 0.058), (0.16, 0.05)], 0.02,
         METAL)
    box(c, "port", (0.22, 0.0195, 0.024), (0.275, 0.021, 0.046), BODY, bevel=0.0)
    box(c, "loading_port", (0.2, -0.012, -0.002), (0.29, 0.012, 0.0005), BODY, bevel=0.0)
    trigger(c, 0.175, 0.0, size=1.0)
    rod(c, "barrel", 0.012, 0.31, 0.64, 0.04, METAL)
    box(c, "rib", (0.31, -0.004, 0.052), (0.635, 0.004, 0.056), METAL, bevel=0.0)
    rod(c, "tube", 0.011, 0.31, 0.57, 0.015, METAL)
    rod(c, "tube_cap", 0.012, 0.57, 0.585, 0.015, BRASS)
    box(c, "clamp", (0.555, -0.008, 0.012), (0.57, 0.008, 0.045), METAL, bevel=0.0)
    side(c, "pump", [(0.36, -0.006), (0.49, -0.006), (0.495, 0.0), (0.495, 0.03), (0.49, 0.036), (0.36, 0.036),
                     (0.355, 0.03), (0.355, 0.0)], 0.02, BODY)
    for k in range(5):  # pump grooves
        x = 0.375 + k * 0.022
        box(c, f"pump_groove_{k}", (x, -0.0205, -0.004), (x + 0.005, 0.0205, 0.034), METAL, bevel=0.0)
    rod(c, "band", 0.0135, 0.6, 0.61, 0.04, BRASS)
    box(c, "bead", (0.627, -0.003, 0.056), (0.633, 0.003, 0.062), BRASS, bevel=0.0)
    box(c, "swivel", (0.04, -0.003, -0.05), (0.05, 0.003, -0.04), METAL, bevel=0.0)
    return 0.04


def smg(c):
    side(c, "upper", [(0.06, 0.028), (0.24, 0.028), (0.24, 0.056), (0.232, 0.062), (0.07, 0.062), (0.06, 0.054)],
         0.02, BODY)
    side(c, "lower", [(0.07, 0.0), (0.235, 0.0), (0.24, 0.006), (0.24, 0.028), (0.06, 0.028), (0.06, 0.01)], 0.019,
         METAL)
    box(c, "port", (0.15, 0.0195, 0.034), (0.19, 0.021, 0.052), METAL, bevel=0.0)
    box(c, "slot", (0.09, 0.0195, 0.048), (0.15, 0.0205, 0.052), METAL, bevel=0.0)
    rod(c, "knob", 0.005, 0.0, 0.012, 0.05, BRASS, y=0.026)
    c.objects[-1].location = (0.1, 0, 0)
    rod(c, "shroud", 0.015, 0.24, 0.31, 0.04, BODY)
    for k in range(3):
        x = 0.25 + k * 0.02
        box(c, f"vent_{k}", (x, 0.0135, 0.034), (x + 0.01, 0.0158, 0.046), METAL, bevel=0.0)
        box(c, f"vent_l_{k}", (x, -0.0158, 0.034), (x + 0.01, -0.0135, 0.046), METAL, bevel=0.0)
    rod(c, "muzzle", 0.01, 0.31, 0.33, 0.04, METAL)
    rod(c, "muzzle_tip", 0.012, 0.33, 0.345, 0.04, METAL, r1=0.009)
    rod(c, "band", 0.0165, 0.24, 0.246, 0.04, BRASS)
    box(c, "hand_stop", (0.215, -0.01, -0.02), (0.232, 0.01, 0.0), METAL, bevel=0.002)
    side(c, "grip", [(0.085, 0.0), (0.122, 0.0), (0.118, -0.02), (0.112, -0.03), (0.114, -0.045), (0.106, -0.072),
                     (0.07, -0.072), (0.08, -0.02)], 0.015, BODY)
    trigger(c, 0.118, 0.0, size=0.9)
    side(c, "magazine", [(0.15, 0.0), (0.18, 0.0), (0.178, -0.115), (0.152, -0.115)], 0.012, METAL)
    box(c, "mag_plate", (0.148, -0.014, -0.122), (0.182, 0.014, -0.115), BRASS, bevel=0.001)
    box(c, "hinge", (0.05, -0.012, 0.0), (0.062, 0.012, 0.05), METAL, bevel=0.002)
    box(c, "stock_top", (0.0, -0.005, 0.042), (0.05, 0.005, 0.05), METAL, bevel=0.0)
    side(c, "stock_bottom", [(0.0, -0.002), (0.05, 0.002), (0.05, 0.01), (0.0, 0.006)], 0.005, METAL)
    box(c, "butt", (-0.01, -0.017, -0.012), (0.004, 0.017, 0.058), METAL, bevel=0.003)
    side(c, "rear_sight", [(0.07, 0.062), (0.09, 0.062), (0.088, 0.074), (0.074, 0.074)], 0.009, METAL)
    side(c, "front_sight", [(0.215, 0.062), (0.232, 0.062), (0.227, 0.075), (0.22, 0.075)], 0.007, METAL)
    return 0.04


def assault_rifle(c):
    side(c, "stock", [(0.0, -0.03), (0.15, 0.0), (0.15, 0.05), (0.08, 0.05), (0.06, 0.062), (0.0, 0.062)], 0.019,
         BODY)
    box(c, "butt_pad", (-0.01, -0.02, -0.032), (0.0, 0.02, 0.064), METAL, bevel=0.003)
    box(c, "sling_loop", (0.03, -0.003, -0.026), (0.042, 0.003, -0.016), METAL, bevel=0.0)
    side(c, "upper", [(0.14, 0.03), (0.35, 0.03), (0.35, 0.065), (0.15, 0.065), (0.14, 0.058)], 0.021, BODY)
    side(c, "lower", [(0.15, 0.0), (0.33, 0.0), (0.345, 0.012), (0.35, 0.03), (0.14, 0.03), (0.14, 0.01)], 0.02,
         METAL)
    box(c, "port", (0.22, 0.0205, 0.036), (0.27, 0.022, 0.056), METAL, bevel=0.0)
    rod(c, "assist", 0.006, 0.0, 0.014, 0.0, METAL, y=0.0)
    c.objects[-1].location = (0.29, 0.024, 0.05)
    c.objects[-1].rotation_euler = (0, 0, 1.5708)
    box(c, "charging", (0.135, -0.012, 0.058), (0.15, 0.012, 0.066), BRASS, bevel=0.0)
    rail(c, 0.16, 0.34, 0.065, 0.011, 9)
    side(c, "rear_sight", [(0.165, 0.077), (0.19, 0.077), (0.186, 0.094), (0.17, 0.094)], 0.01, METAL)
    side(c, "handguard", [(0.35, 0.008), (0.47, 0.008), (0.48, 0.014), (0.48, 0.056), (0.35, 0.06)], 0.02, BODY)
    for k in range(4):  # handguard vents
        x = 0.365 + k * 0.026
        for sgn in (-1, 1):
            box(c, f"hg_vent_{k}_{sgn}", (x, sgn * 0.0201 - 0.0008, 0.024), (x + 0.014, sgn * 0.0201 + 0.0008, 0.044),
                METAL, bevel=0.0)
    side(c, "front_sight", [(0.455, 0.056), (0.48, 0.056), (0.476, 0.066), (0.47, 0.094), (0.464, 0.094),
                            (0.46, 0.066)], 0.005, METAL)
    rod(c, "band", 0.024, 0.48, 0.488, 0.034, BRASS)
    rod(c, "barrel", 0.008, 0.488, 0.545, 0.034, METAL)
    rod(c, "brake", 0.011, 0.545, 0.575, 0.034, METAL)
    for k in range(2):
        rod(c, f"brake_ring_{k}", 0.012, 0.551 + k * 0.012, 0.555 + k * 0.012, 0.034, METAL)
    side(c, "grip", [(0.17, 0.0), (0.205, 0.0), (0.2, -0.02), (0.194, -0.03), (0.196, -0.045), (0.19, -0.075),
                     (0.158, -0.075), (0.163, -0.02)], 0.016, METAL)
    trigger(c, 0.205, 0.0, size=0.9)
    side(c, "magazine", [(0.25, 0.0), (0.287, 0.0), (0.293, -0.05), (0.305, -0.105), (0.27, -0.112), (0.26, -0.055)],
         0.013, METAL)
    side(c, "mag_plate", [(0.268, -0.112), (0.306, -0.104), (0.308, -0.111), (0.27, -0.119)], 0.015, BRASS)
    return 0.034


def heavy(c):
    side(c, "stock", [(0.0, -0.035), (0.07, -0.025), (0.17, 0.0), (0.17, 0.065), (0.09, 0.06), (0.0, 0.05)], 0.022,
         BODY)
    box(c, "butt_pad", (-0.012, -0.023, -0.038), (0.0, 0.023, 0.052), METAL, bevel=0.003)
    side(c, "monopod", [(0.06, -0.026), (0.075, -0.024), (0.07, -0.06), (0.058, -0.06)], 0.006, METAL)
    side(c, "grip", [(0.17, 0.0), (0.205, 0.0), (0.2, -0.02), (0.194, -0.03), (0.196, -0.045), (0.19, -0.075),
                     (0.158, -0.075), (0.163, -0.02)], 0.017, BODY)
    trigger(c, 0.205, 0.0, size=1.0)
    side(c, "receiver", [(0.16, 0.0), (0.39, 0.0), (0.4, 0.01), (0.4, 0.075), (0.17, 0.075), (0.16, 0.065)], 0.025,
         BODY)
    for sgn in (-1, 1):  # side plates
        box(c, f"plate_{sgn}", (0.2, sgn * 0.0255 - 0.002, 0.012), (0.37, sgn * 0.0255 + 0.002, 0.06), METAL,
            bevel=0.0)
    box(c, "port", (0.27, -0.012, -0.002), (0.31, 0.012, 0.0005), METAL, bevel=0.0)
    side(c, "magazine", [(0.25, 0.07), (0.3, 0.07), (0.315, 0.12), (0.34, 0.165), (0.3, 0.178), (0.275, 0.13)],
         0.014, METAL)
    side(c, "mag_cap", [(0.297, 0.177), (0.341, 0.164), (0.345, 0.171), (0.3, 0.185)], 0.016, BRASS)
    for x0, x1 in ((0.33, 0.338), (0.37, 0.378)):  # carry handle posts
        box(c, f"handle_post_{x0}", (x0, -0.005, 0.075), (x1, 0.005, 0.1), METAL, bevel=0.0)
    box(c, "handle", (0.33, -0.006, 0.1), (0.378, 0.006, 0.108), METAL, bevel=0.002)
    side(c, "rear_sight", [(0.19, 0.075), (0.215, 0.075), (0.212, 0.09), (0.195, 0.09)], 0.012, METAL)
    rod(c, "barrel", 0.013, 0.4, 0.7, 0.04, METAL)
    for k in range(5):  # cooling fins
        x = 0.42 + k * 0.03
        rod(c, f"fin_{k}", 0.02, x, x + 0.014, 0.04, METAL)
    rod(c, "gas_tube", 0.007, 0.4, 0.6, 0.012, METAL)
    box(c, "gas_block", (0.59, -0.01, 0.004), (0.61, 0.01, 0.05), METAL, bevel=0.002)
    side(c, "front_sight", [(0.66, 0.05), (0.675, 0.05), (0.672, 0.072), (0.664, 0.072)], 0.004, METAL)
    rod(c, "band", 0.016, 0.69, 0.7, 0.04, BRASS)
    rod(c, "flash_hider", 0.014, 0.7, 0.735, 0.04, METAL, r1=0.018)
    box(c, "bipod_hinge", (0.6, -0.018, 0.0), (0.615, 0.018, 0.012), METAL, bevel=0.0)
    for sgn in (-1, 1):  # folded bipod legs with feet
        box(c, f"bipod_{sgn}", (0.615, sgn * 0.014 - 0.004, 0.002), (0.69, sgn * 0.014 + 0.004, 0.01), METAL, bevel=0.0)
        box(c, f"foot_{sgn}", (0.685, sgn * 0.014 - 0.006, -0.004), (0.695, sgn * 0.014 + 0.006, 0.01), METAL,
            bevel=0.0)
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
