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


def side(c, name, outline, half, mat):
    """A side profile [(x, z)...] extruded `half` either side of the centre plane."""
    return prism(c, name, outline, -half, half, mat, axis="y")


def pistol(c):
    box(c, "slide", (-0.10, -0.013, 0.09), (0.10, 0.013, 0.13), METAL, bevel=0.004)
    box(c, "frame", (-0.09, -0.012, 0.07), (0.075, 0.012, 0.09), BODY, bevel=0.003)
    side(c, "grip", [(-0.092, 0.072), (-0.05, 0.072), (-0.066, -0.03), (-0.108, -0.03)], 0.014, BODY)
    box(c, "grip_plate", (-0.11, -0.015, -0.036), (-0.064, 0.015, -0.03), BRASS, bevel=0.0)
    box(c, "guard", (-0.05, -0.004, 0.045), (0.0, 0.004, 0.052), METAL, bevel=0.0)
    box(c, "guard_front", (-0.006, -0.004, 0.045), (0.0, 0.004, 0.072), METAL, bevel=0.0)
    box(c, "sight", (0.085, -0.003, 0.13), (0.095, 0.003, 0.137), BRASS, bevel=0.0)
    rod(c, "muzzle", 0.008, 0.10, 0.106, 0.11, METAL)
    return 0.11


def shotgun(c):
    side(c, "stock", [(0.0, -0.05), (0.17, 0.0), (0.17, 0.05), (0.0, 0.035)], 0.018, BODY)
    side(c, "grip", [(0.12, 0.0), (0.165, 0.0), (0.15, -0.055), (0.115, -0.055)], 0.016, BODY)
    box(c, "receiver", (0.16, -0.02, 0.0), (0.31, 0.02, 0.056), METAL, bevel=0.004)
    rod(c, "barrel", 0.012, 0.31, 0.64, 0.04, METAL)
    rod(c, "tube", 0.011, 0.31, 0.56, 0.015, METAL)
    box(c, "pump", (0.36, -0.019, -0.004), (0.49, 0.019, 0.034), BODY, bevel=0.005)
    rod(c, "band", 0.0135, 0.595, 0.605, 0.04, BRASS)
    box(c, "bead", (0.625, -0.003, 0.052), (0.632, 0.003, 0.058), BRASS, bevel=0.0)
    return 0.04


def smg(c):
    box(c, "receiver", (0.06, -0.02, 0.0), (0.24, 0.02, 0.06), BODY, bevel=0.005)
    rod(c, "shroud", 0.014, 0.24, 0.31, 0.04, METAL)
    rod(c, "muzzle", 0.009, 0.31, 0.335, 0.04, METAL)
    rod(c, "band", 0.0155, 0.24, 0.247, 0.04, BRASS)
    side(c, "grip", [(0.085, 0.0), (0.12, 0.0), (0.105, -0.07), (0.07, -0.07)], 0.015, BODY)
    box(c, "magazine", (0.15, -0.012, -0.12), (0.18, 0.012, 0.0), METAL, bevel=0.003)
    box(c, "stock_top", (0.0, -0.005, 0.042), (0.06, 0.005, 0.05), METAL, bevel=0.0)
    box(c, "stock_bottom", (0.0, -0.005, 0.0), (0.06, 0.005, 0.008), METAL, bevel=0.0)
    box(c, "butt", (-0.008, -0.016, -0.01), (0.004, 0.016, 0.056), METAL, bevel=0.002)
    box(c, "sight", (0.2, -0.004, 0.06), (0.215, 0.004, 0.07), METAL, bevel=0.0)
    return 0.04


def assault_rifle(c):
    side(c, "stock", [(0.0, -0.025), (0.15, 0.0), (0.15, 0.055), (0.0, 0.05)], 0.019, BODY)
    box(c, "receiver", (0.14, -0.021, 0.0), (0.35, 0.021, 0.065), BODY, bevel=0.005)
    box(c, "rail", (0.17, -0.012, 0.065), (0.32, 0.012, 0.08), METAL, bevel=0.003)
    box(c, "handguard", (0.35, -0.019, 0.01), (0.48, 0.019, 0.058), METAL, bevel=0.005)
    rod(c, "band", 0.026, 0.473, 0.48, 0.034, BRASS, segments=8)
    rod(c, "barrel", 0.008, 0.48, 0.56, 0.034, METAL)
    side(c, "grip", [(0.17, 0.0), (0.205, 0.0), (0.19, -0.075), (0.155, -0.075)], 0.016, METAL)
    side(c, "magazine", [(0.25, 0.0), (0.285, 0.0), (0.3, -0.11), (0.265, -0.115)], 0.013, METAL)
    return 0.034


def heavy(c):
    side(c, "stock", [(0.0, -0.035), (0.17, 0.0), (0.17, 0.065), (0.0, 0.05)], 0.022, BODY)
    side(c, "grip", [(0.17, 0.0), (0.205, 0.0), (0.19, -0.075), (0.155, -0.075)], 0.017, BODY)
    box(c, "receiver", (0.16, -0.025, 0.0), (0.4, 0.025, 0.075), BODY, bevel=0.006)
    side(c, "magazine", [(0.25, 0.07), (0.3, 0.07), (0.33, 0.17), (0.285, 0.175)], 0.014, METAL)  # top-fed
    rod(c, "barrel", 0.013, 0.4, 0.72, 0.04, METAL)
    for k, x in enumerate((0.43, 0.47, 0.51)):  # cooling fins
        rod(c, f"fin_{k}", 0.019, x, x + 0.018, 0.04, METAL)
    rod(c, "band", 0.016, 0.69, 0.7, 0.04, BRASS)
    box(c, "handle", (0.33, -0.006, 0.075), (0.37, 0.006, 0.105), METAL, bevel=0.0)
    box(c, "bipod_l", (0.5, -0.016, 0.006), (0.66, -0.008, 0.014), METAL, bevel=0.0)
    box(c, "bipod_r", (0.5, 0.008, 0.006), (0.66, 0.016, 0.014), METAL, bevel=0.0)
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
