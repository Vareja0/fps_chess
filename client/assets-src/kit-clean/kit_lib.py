# The clean gothic arena kit (simplified gothic, flat colours): shared helpers.
# Loaded by build_kit.py. Blender coordinates (Z up); glTF export turns Z up into Y up.
import bpy, bmesh
from mathutils import Vector

PALETTE = {
    "stone": (0xC9, 0xBB, 0xA2),   # warm pale stone: walls, covers
    "stone_dark": (0xAE, 0xA0, 0x88),  # reliefs (the high cover's blind arch)
    "floor_light": (0xC2, 0xBC, 0xB0),  # the floor's light squares: cooler than the walls, so cover stands out
    "floor_dark": (0x8A, 0x8E, 0x97),   # the floor's dark squares
    "basalt": (0x3A, 0x3F, 0x4A),  # bases, caps, trims
    "brass": (0xA8, 0x8A, 0x4E),   # thin accents only
    # guns: the game recolours a gun's materials (client/src/render/guns.ts, gunMaterialColor): white is the
    # weapon's own body colour, near black its metal, brass stays brass
    "gun_body": (0xFF, 0xFF, 0xFF),
    "gun_metal": (0x14, 0x15, 0x18),
}


def _linear(c):
    def f(v):
        v /= 255
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
    return tuple(f(x) for x in c) + (1.0,)


def material(name):
    full = "Kit • " + name
    m = bpy.data.materials.get(full)
    if m is None:
        m = bpy.data.materials.new(full)
        m.use_nodes = True
    bsdf = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    bsdf.inputs["Base Color"].default_value = _linear(PALETTE[name])
    bsdf.inputs["Roughness"].default_value = 0.85
    bsdf.inputs["Metallic"].default_value = 0.0
    m.diffuse_color = _linear(PALETTE[name])
    return m


def collection(name, scene):
    """A fresh collection for one kit piece (old contents removed)."""
    old = bpy.data.collections.get(name)
    if old:
        for o in list(old.objects):
            bpy.data.objects.remove(o, do_unlink=True)
        bpy.data.collections.remove(old)
    c = bpy.data.collections.new(name)
    scene.collection.children.link(c)
    return c


def box(coll, name, mn, mx, mat, bevel=0.03, segments=1, top_only=False):
    """An axis-aligned box from `mn` to `mx` with bevelled edges (all edges, or only the top ring)."""
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    for v in bm.verts:
        v.co = Vector([mn[i] if v.co[i] < 0 else mx[i] for i in range(3)])
    if bevel > 0:
        if top_only:
            top = max(v.co.z for v in bm.verts)
            edges = [e for e in bm.edges if all(abs(v.co.z - top) < 1e-6 for v in e.verts)]
        else:
            edges = list(bm.edges)
        bmesh.ops.bevel(bm, geom=edges, offset=bevel, segments=segments, affect="EDGES", profile=0.5)
    return _object(coll, name, bm, mat)


def prism(coll, name, outline, z0, z1, mat, axis="y", at=0.0):
    """Extrude a 2D outline [(u, z)...] through `axis` from at-z0... : outline in (x or y, z), extruded along `axis` over [z0, z1]."""
    bm = bmesh.new()
    front, back = [], []
    for u, w in outline:
        if axis == "y":
            front.append(bm.verts.new((u, z0, w)))
            back.append(bm.verts.new((u, z1, w)))
        else:
            front.append(bm.verts.new((z0, u, w)))
            back.append(bm.verts.new((z1, u, w)))
    bm.faces.new(front)
    bm.faces.new(list(reversed(back)))
    n = len(outline)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new([front[i], front[j], back[j], back[i]])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return _object(coll, name, bm, mat)


def _object(coll, name, bm, mat):
    me = bpy.data.meshes.new(name)
    bm.normal_update()
    bm.to_mesh(me)
    bm.free()
    me.materials.append(mat)
    o = bpy.data.objects.new(name, me)
    coll.objects.link(o)
    for p in me.polygons:
        p.use_smooth = False
    return o


def bounds(coll):
    pts = [o.matrix_world @ Vector(c) for o in coll.objects if o.type == "MESH" for c in o.bound_box]
    return [round(min(p[i] for p in pts), 6) for i in range(3)], [round(max(p[i] for p in pts), 6) for i in range(3)]


def faces(coll):
    return sum(len(o.data.polygons) for o in coll.objects if o.type == "MESH")


def export(coll, path, animations=False):
    """Export only this collection's objects as one .glb (Y up), materials as flat factors; with `animations`, the
    scene's frame range as one clip (every animated object in it)."""
    vl = bpy.context.view_layer
    lc = next(l for l in vl.layer_collection.children if l.collection == coll)
    lc.exclude = False
    vl.active_layer_collection = lc
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_active_collection=True,
                              use_active_collection_with_nested=False, export_yup=True, export_apply=True,
                              export_materials="EXPORT", export_animations=animations,
                              export_animation_mode="SCENE", export_anim_scene_split_object=False,
                              export_force_sampling=True, export_optimize_animation_size=False)


def mesh(coll, name, verts, faces_, mat):
    """A mesh from explicit vertices and faces (flat shaded)."""
    bm = bmesh.new()
    vs = [bm.verts.new(v) for v in verts]
    for f in faces_:
        bm.faces.new([vs[i] for i in f])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return _object(coll, name, bm, mat)


def cylinder(coll, name, r0, r1, z0, z1, mat, segments=12, x=0.0, y=0.0):
    """A cylinder or frustum (radius r0 at z0, r1 at z1), its flat sides facing the axes."""
    import math
    ring = lambda r, z: [(x + r * math.cos(2 * math.pi * (i + 0.5) / segments),
                          y + r * math.sin(2 * math.pi * (i + 0.5) / segments), z) for i in range(segments)]
    verts = ring(r0, z0) + ring(r1, z1)
    n = segments
    faces_ = [list(range(n))[::-1], list(range(n, 2 * n))] + [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)]
    return mesh(coll, name, verts, faces_, mat)


def pyramid(coll, name, half, z0, z1, mat):
    h = half
    verts = [(-h, -h, z0), (h, -h, z0), (h, h, z0), (-h, h, z0), (0, 0, z1)]
    return mesh(coll, name, verts, [[3, 2, 1, 0], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]], mat)


def pointed_arch(half, z0, spring, apex, steps=6):
    """A pointed (gothic) arch outline in (u, z): two arcs meeting at the apex, straight jambs below `spring`."""
    import math
    # each arc's centre sits on the spring line at the opposite jamb's side: radius = 2 * half (equilateral arch),
    # scaled vertically to reach `apex`.
    r = 2 * half
    pts = [(-half, z0), (half, z0), (half, spring)]
    top = math.sqrt(r * r - half * half)
    for i in range(1, steps):
        t = i / steps
        u = half - t * half          # from the right jamb to the centre
        z = math.sqrt(max(r * r - (u + half) ** 2, 0.0))
        pts.append((u, spring + z / top * (apex - spring)))
    pts.append((0.0, apex))
    for i in range(steps - 1, 0, -1):
        t = i / steps
        u = -(half - t * half)
        z = math.sqrt(max(r * r - (-u + half) ** 2, 0.0))
        pts.append((u, spring + z / top * (apex - spring)))
    pts.append((-half, spring))
    return pts


def rod(coll, name, r, x0, x1, z, mat, segments=8, y=0.0, r1=None):
    """A cylinder along +x (a barrel), from x0 to x1, its axis at height z; radius r, or r to r1 (a cone)."""
    import math
    verts = []
    for x, r in ((x0, r), (x1, r if r1 is None else r1)):
        for i in range(segments):
            a = 2 * math.pi * (i + 0.5) / segments
            verts.append((x, y + r * math.cos(a), z + r * math.sin(a)))
    n = segments
    faces_ = [list(range(n))[::-1], list(range(n, 2 * n))] + [[i, (i + 1) % n, n + (i + 1) % n, n + i] for i in range(n)]
    return mesh(coll, name, verts, faces_, mat)
