# Build (and optionally export) the clean gothic arena kit in Blender's "Kit_clean" scene.
# Each piece keeps the exact bounds of the piece it replaces (the arena's collision box is the piece's bounds).
# Preview inside Blender: p = "<repo>/client/assets-src/kit-clean/build_kit.py"; exec(open(p).read(), {"__file__": p}).
# Export (a clean file, so nothing else leaks into the .glb files):
#   blender -b --factory-startup --python client/assets-src/kit-clean/build_kit.py -- --export
import os

HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE, "kit_lib.py")).read())

ASSETS = os.path.dirname(HERE)
import sys
EXPORT = "--export" in sys.argv

# piece name -> (bounds min, bounds max) it must match (Blender coordinates), and the old piece it replaces.
TARGETS = {
    "Parede_Pedra_Limpo": ("Parede_Tijolo_Game", (-2.045, -0.3625, 0.0), (2.045, 0.34, 2.9)),
    "Pilar_Gotico_Limpo": ("Pilar_Gotico_4m", (-0.475, -0.475, 0.0), (0.475, 0.475, 4.44)),
    "Cobertura_Alta_Limpo": ("Cobertura_Alta_2m", (-0.81, -0.5, 0.0), (0.81, 0.5, 2.38)),
    "Cobertura_Baixa_Limpo": ("Cobertura_Baixa_2m", (-1.05, -0.40725, 0.0), (1.05, 0.40725, 1.06)),
    "Piso_Xadrez_Limpo": ("Piso_Xadrez_4m", (-2.0, -2.0, 0.0), (2.0, 2.0, 0.214)),
    "Plataforma_Elevada_Limpo": ("Plataforma_Elevada_4m", (-2.03, -2.03, 0.0), (2.03, 2.03, 0.9)),
    "Rampa_Pedra_Limpo": ("Rampa_Pedra_4m", (-1.0, -2.0038786, 0.0), (1.0, 2.0038786, 0.8221633)),
    "Estatua_Torre_Limpo": ("Estatua_Torre", (-0.75, -0.75, 0.0), (0.75, 0.75, 2.86)),
}

scene = bpy.data.scenes.get("Kit_clean") or bpy.data.scenes.new("Kit_clean")
if bpy.context.window:
    bpy.context.window.scene = scene
else:  # background export: build in the current (factory) scene
    scene = bpy.context.scene
S, D, B, R = material("stone"), material("stone_dark"), material("basalt"), material("brass")
FL, FD = material("floor_light"), material("floor_dark")


def wall(c):
    X, Y0, Y1 = 2.045, -0.3625, 0.34
    box(c, "plinth", (-X, Y0, 0), (X, Y1, 0.28), B, bevel=0.03)
    joints = [[-0.7], [0.6], [-0.7]]  # staggered vertical joints, one per course
    for i, (z0, z1) in enumerate([(0.28, 1.06), (1.06, 1.84), (1.84, 2.6)]):
        xs = [-2.0] + joints[i] + [2.0]
        for k in range(len(xs) - 1):
            box(c, f"course_{i}_{k}", (xs[k], Y0 + 0.05, z0), (xs[k + 1], Y1 - 0.05, z1), S, bevel=0.035)
    box(c, "band", (-2.0, Y0 + 0.035, 2.6), (2.0, Y1 - 0.035, 2.64), R, bevel=0.0)
    box(c, "coping", (-X, Y0, 2.64), (X, Y1, 2.9), B, bevel=0.06)


def pillar(c):
    h = 0.475
    box(c, "base", (-h, -h, 0), (h, h, 0.36), B, bevel=0.04)
    box(c, "shaft", (-0.36, -0.36, 0.36), (0.36, 0.36, 3.56), S, bevel=0.07)  # a wide chamfer reads as gothic
    box(c, "ring", (-0.38, -0.38, 3.56), (0.38, 0.38, 3.62), R, bevel=0.0)
    box(c, "capital", (-0.44, -0.44, 3.62), (0.44, 0.44, 3.9), B, bevel=0.04)
    pyramid(c, "cap", 0.4, 3.9, 4.44, B)


def cover_high(c):
    X, Y = 0.81, 0.5
    box(c, "base", (-X, -Y, 0), (X, Y, 0.2), B, bevel=0.03)
    box(c, "body", (-0.76, -0.45, 0.2), (0.76, 0.45, 2.18), S, bevel=0.04)
    arch = pointed_arch(0.42, 0.42, 1.45, 1.95)
    prism(c, "arch_front", arch, -0.47, -0.44, D, axis="y")  # blind arch in relief on both broad faces
    prism(c, "arch_back", arch, 0.44, 0.47, D, axis="y")
    box(c, "cap", (-X, -Y, 2.18), (X, Y, 2.38), B, bevel=0.045)


def cover_low(c):
    X, Y = 1.05, 0.40725
    box(c, "base", (-1.02, -0.38, 0), (1.02, 0.38, 0.15), B, bevel=0.03)
    box(c, "body", (-1.0, -0.36, 0.15), (1.0, 0.36, 0.92), S, bevel=0.05)
    box(c, "cap", (-X, -Y, 0.92), (X, Y, 1.06), B, bevel=0.04)


def floor(c):
    # 2 x 2 squares of 2 m (the tile repeats every 4 m, so the chequer continues), on a basalt grout bed
    box(c, "grout", (-2.0, -2.0, 0), (2.0, 2.0, 0.19), B, bevel=0.0)
    g = 0.02
    for i, x0 in enumerate((-2.0, 0.0)):
        for j, y0 in enumerate((-2.0, 0.0)):
            m = FL if (i + j) % 2 == 0 else FD
            box(c, f"square_{i}{j}", (x0 + g, y0 + g, 0.12), (x0 + 2.0 - g, y0 + 2.0 - g, 0.214), m, bevel=0.02,
                top_only=True)


def platform(c):
    X = 2.03
    box(c, "base", (-2.0, -2.0, 0), (2.0, 2.0, 0.14), B, bevel=0.02)
    for i, (z0, z1) in enumerate([(0.14, 0.46), (0.46, 0.78)]):  # two stone courses
        box(c, f"course_{i}", (-1.97, -1.97, z0), (1.97, 1.97, z1), S, bevel=0.03)
    box(c, "top", (-X, -X, 0.78), (X, X, 0.9), B, bevel=0.03)


def ramp(c):
    # a smooth slope rising toward +y (as the old ramp), stone surface between basalt side trims
    Y, Z = 2.0038786, 0.8221633  # the old ramp's exact run and rise (the layouts' ramp tops match it)
    def wedge(name, x0, x1, m, z_top=Z):
        v = [(x0, -Y, 0), (x1, -Y, 0), (x1, Y, 0), (x0, Y, 0), (x0, Y, z_top), (x1, Y, z_top)]
        mesh(c, name, v, [[0, 1, 2, 3], [3, 2, 5, 4], [0, 4, 5, 1], [0, 3, 4], [1, 5, 2]], m)
    wedge("surface", -0.9, 0.9, S, Z - 0.0)
    wedge("trim_left", -1.0, -0.9, B)
    wedge("trim_right", 0.9, 1.0, B)


def rook_statue(c):
    h = 0.75
    box(c, "plinth", (-h, -h, 0), (h, h, 0.5), B, bevel=0.04)
    cylinder(c, "foot", 0.56, 0.5, 0.5, 0.8, S)
    cylinder(c, "body", 0.42, 0.36, 0.8, 2.2, S)
    cylinder(c, "band", 0.44, 0.44, 2.2, 2.28, R)
    cylinder(c, "crown", 0.4, 0.5, 2.28, 2.6, S)
    import math
    for k in range(6):  # six merlons around the crown
        a = 2 * math.pi * k / 6
        cx, cy = 0.4 * math.cos(a), 0.4 * math.sin(a)
        cylinder(c, f"merlon_{k}", 0.13, 0.13, 2.6, 2.86, S, segments=4, x=cx, y=cy)


BUILDERS = {
    "Parede_Pedra_Limpo": wall,
    "Pilar_Gotico_Limpo": pillar,
    "Cobertura_Alta_Limpo": cover_high,
    "Cobertura_Baixa_Limpo": cover_low,
    "Piso_Xadrez_Limpo": floor,
    "Plataforma_Elevada_Limpo": platform,
    "Rampa_Pedra_Limpo": ramp,
    "Estatua_Torre_Limpo": rook_statue,
}

for name, build in BUILDERS.items():
    c = collection(name, scene)
    build(c)
    old, mn, mx = TARGETS[name]
    got = bounds(c)
    ok = all(abs(a - b) < 1e-5 for a, b in zip(got[0] + got[1], list(mn) + list(mx)))
    print(f"{name}: faces {faces(c)}, bounds {'OK' if ok else 'MISMATCH ' + str(got)} (replaces {old})")
    if EXPORT:
        export(c, os.path.join(ASSETS, name + ".glb"))
