import { describe, expect, test } from "vitest";
import * as THREE from "three";
import {
  arenaModelPath,
  boardFrameMaterial,
  buildArena,
  buildArenaModel,
  disposeBlockout,
  buildBoard,
  applyBodyPose,
  duelBody,
  flashMeshes,
  noOutline,
  kickOffset,
  pieceColor,
  recolorBoard,
  recolorPiece,
  reloadPose,
  drawOffset,
  DRAW_MS,
  weaponMesh,
  weaponModelSize,
  highlightMaterial,
  placeholderPiece,
  paintSky,
  skyDome,
  scaleToHeight,
  squareAt,
  squareCenter,
  TARGET_DISC_MATERIAL,
  TILE_TOP,
} from "./meshes";
import { HITBOX_HEIGHT } from "../game/aim";
import type { Arena } from "../net/protocol";
import { HIGHLIGHT } from "./palette";
import { toonify, toonMaterial } from "./toon";
import { kitColor, themeById } from "./theme";

const CRYPT = themeById("crypt");

describe("buildBoard", () => {
  const board = buildBoard(CRYPT);
  board.updateMatrixWorld(true);
  const tiles = board.children as THREE.Mesh[];
  const at = (file: number, rank: number) => {
    const c = squareCenter({ file, rank });
    return tiles.find((t) => t.position.x === c.x && t.position.z === c.z)!;
  };

  const colorOf = (t: THREE.Mesh) => {
    const m = t.material as THREE.MeshToonMaterial;
    expect(m).toBeInstanceOf(THREE.MeshToonMaterial);
    return m.color.getHex();
  };

  test("64 toon tiles, a1 dark, its neighbours light", () => {
    expect(tiles).toHaveLength(64);
    expect(colorOf(at(0, 0))).toBe(CRYPT.darkSquare);
    expect(colorOf(at(1, 0))).toBe(CRYPT.lightSquare);
    expect(colorOf(at(0, 1))).toBe(CRYPT.lightSquare);
  });

  test("tile materials are their own, so opting them out of outlines touches nothing else", () => {
    expect(at(0, 0).material).not.toBe(toonMaterial(CRYPT.darkSquare));
    expect(toonMaterial(CRYPT.darkSquare).userData.outlineParameters).toBeUndefined();
  });

  test("tiles sit just above the board surface and are not outlined", () => {
    for (const t of tiles) {
      expect(new THREE.Box3().setFromObject(t).max.y).toBeCloseTo(0.01, 5);
      expect((t.material as THREE.Material).userData.outlineParameters.visible).toBe(false);
    }
  });
});

describe("placeholderPiece", () => {
  test("toon, in its side's colour", () => {
    const white = placeholderPiece("rook", "white", CRYPT) as THREE.Mesh;
    const black = placeholderPiece("queen", "black", CRYPT) as THREE.Mesh;
    expect(white.material).toBe(toonMaterial(CRYPT.whitePiece));
    expect(black.material).toBe(toonMaterial(CRYPT.blackPiece));
  });
});

describe("highlight materials", () => {
  test("unlit, see-through, never outlined", () => {
    const tint = highlightMaterial(HIGHLIGHT.check) as THREE.MeshBasicMaterial;
    expect(tint).toBeInstanceOf(THREE.MeshBasicMaterial);
    expect(tint.transparent).toBe(true);
    expect(tint.opacity).toBe(0.55);
    expect(tint.userData.outlineParameters.visible).toBe(false);
    expect(highlightMaterial(HIGHLIGHT.check)).toBe(tint);
    expect(highlightMaterial(HIGHLIGHT.selected)).not.toBe(tint);

    expect(TARGET_DISC_MATERIAL).toBeInstanceOf(THREE.MeshBasicMaterial);
    expect(TARGET_DISC_MATERIAL.opacity).toBe(0.85);
    expect(TARGET_DISC_MATERIAL.userData.outlineParameters.visible).toBe(false);
  });
});

describe("duel bodies", () => {
  const height = (o: THREE.Object3D) => {
    o.updateMatrixWorld(true);
    const box = new THREE.Box3().setFromObject(o);
    return { h: box.max.y - box.min.y, min: box.min.y };
  };
  const tall = (h: number) => new THREE.Group().add(new THREE.Mesh(new THREE.BoxGeometry(1, h, 1)));

  test("scaleToHeight fits any model to the hitbox height, feet on the ground", () => {
    for (const h of [3.3, 1.5]) {
      const r = height(scaleToHeight(tall(h), HITBOX_HEIGHT));
      expect(r.h).toBeCloseTo(1.8, 5);
      expect(r.min).toBeCloseTo(0, 5);
    }
  });

  test("a body from the chess-set template, in its side's colour; the template is untouched", () => {
    const template = tall(3.3);
    const original = (template.children[0] as THREE.Mesh).material;
    const body = duelBody(template, "king", "black", CRYPT);
    expect((template.children[0] as THREE.Mesh).material).toBe(original);
    expect(height(template).h).toBeCloseTo(3.3, 5);
    expect(height(body).h).toBeCloseTo(1.8, 5);
    const meshes: THREE.Mesh[] = [];
    body.traverse((n) => n instanceof THREE.Mesh && meshes.push(n));
    expect(meshes.every((m) => m.material === toonMaterial(CRYPT.blackPiece))).toBe(true);
  });

  test("B13: the body has a pose group at its feet; squashing it lowers the body (plan body-animation D9)", () => {
    const body = duelBody(tall(3.3), "king", "black", CRYPT);
    const pose = body.userData.pose as THREE.Object3D;
    expect(pose).toBeInstanceOf(THREE.Object3D);
    expect(pose.parent).toBe(body);
    pose.scale.set(1, 0.88, 1);
    expect(height(body).h).toBeCloseTo(1.8 * 0.88, 5);
    expect(height(body).min).toBeCloseTo(TILE_TOP, 5); // squashed towards the feet
  });

  test("B13: a pose lifts the body, tips its top forward (−z at yaw 0) and right (+x), and scales it", () => {
    const top = (pose: Parameters<typeof applyBodyPose>[1]) => {
      const body = duelBody(tall(3.3), "king", "black", CRYPT);
      applyBodyPose(body, pose);
      body.updateMatrixWorld(true);
      return new THREE.Box3().setFromObject(body);
    };
    const still = { offsetY: 0, forward: 0, right: 0, scaleY: 1, scaleXZ: 1 };
    const base = top(still);
    expect(top({ ...still, offsetY: 0.1 }).min.y).toBeCloseTo(base.min.y + 0.1, 5);
    const fwd = top({ ...still, forward: 0.2 });
    expect(fwd.min.z).toBeLessThan(base.min.z - 0.1); // the top swings towards −z
    const right = top({ ...still, right: 0.2 });
    expect(right.max.x).toBeGreaterThan(base.max.x + 0.1); // the top swings towards +x
    const squashed = top({ ...still, scaleY: 0.88, scaleXZ: 1 / Math.sqrt(0.88) });
    expect(squashed.max.y - squashed.min.y).toBeCloseTo(1.8 * 0.88, 5);
    expect(squashed.max.x - squashed.min.x).toBeGreaterThan(base.max.x - base.min.x);
  });

  test("applyBodyPose leaves an object without a pose group alone", () => {
    const obj = tall(1);
    applyBodyPose(obj, { offsetY: 0.1, forward: 0.2, right: 0.2, scaleY: 0.88, scaleXZ: 1.07 });
    expect(obj.position.toArray()).toEqual([0, 0, 0]);
    expect(obj.rotation.toArray().slice(0, 3)).toEqual([0, 0, 0]);
    expect(obj.scale.toArray()).toEqual([1, 1, 1]);
  });

  test("without the chess set, the placeholder shape stands in", () => {
    const body = duelBody(null, "pawn", "white", CRYPT);
    expect(height(body).h).toBeCloseTo(1.8, 5);
  });
});

describe("buildArena (plan arena D7)", () => {
  // A north wall and one cover block, as the placeholder arena has them.
  const arena: Arena = {
    name: "test",
    spawns: [[0, 0, -20], [0, 0, 20]],
    boxes: [
      { min: [-21, 0, 28], max: [21, 4, 29] },
      { min: [11, 0, 15], max: [13, 1.2, 17] },
    ],
    ramps: [],
  };
  const built = buildArena(arena, CRYPT);
  built.updateMatrixWorld(true);
  const meshes: THREE.Mesh[] = [];
  built.traverse((n) => n instanceof THREE.Mesh && meshes.push(n));
  // Geometry vertices are f32: 1.2 stores as 1.2000000476…, so not exact.
  const withSize = (x: number, y: number, z: number) =>
    meshes.find((m) => {
      m.geometry.computeBoundingBox();
      const s = m.geometry.boundingBox!.getSize(new THREE.Vector3());
      return Math.abs(s.x - x) < 1e-6 && Math.abs(s.y - y) < 1e-6 && Math.abs(s.z - z) < 1e-6;
    })!;

  test("a 40 × 56 toon floor at y = 0, lying flat", () => {
    expect(meshes).toHaveLength(3);
    const floor = withSize(40, 56, 0)!;
    expect(floor.material).toBe(toonMaterial(CRYPT.world.floor));
    expect(floor.position.y).toBe(0);
    expect(floor.rotation.x).toBeCloseTo(-Math.PI / 2, 6);
  });

  test("walls in the wall colour, inner cover lighter, outlined toon boxes", () => {
    const wall = withSize(42, 4, 1)!;
    expect(wall.material).toBe(toonMaterial(CRYPT.world.wall));
    expect(wall.position.z).toBeCloseTo(28.5, 6);
    const cover = withSize(2, 1.2, 2)!;
    expect(cover.material).toBe(toonMaterial(CRYPT.world.cover));
    expect(cover.position.x).toBeCloseTo(12, 6);
    // Outlined = the shared toon material, no opt-out flag (as the weapon box).
    for (const m of meshes) expect((m.material as THREE.Material).userData.outlineParameters).toBeUndefined();
  });
});

describe("arena model (plan arena-model D7, D9, D10)", () => {
  test("the model path is arenas/<name>.glb for safe names, null otherwise", () => {
    expect(arenaModelPath("placeholder")).toBe("arenas/placeholder.glb");
    expect(arenaModelPath("map_2-b")).toBe("arenas/map_2-b.glb");
    for (const bad of ["../x", "", "A b", "a/b", "x.glb"]) expect(arenaModelPath(bad)).toBeNull();
  });

  /** A loaded-model stand-in: one mesh per role name, as the generator names materials. */
  function loaded() {
    const root = new THREE.Group();
    const geometry = new THREE.BoxGeometry(1, 1, 1);
    for (const [i, name] of ["floor", "wall", "cover", "trim", "seam", "mystery", "flame"].entries()) {
      const material = new THREE.MeshStandardMaterial({ name, color: 0x6f5f7c });
      if (name === "flame") material.emissive.setHex(0x3ffbff);
      const mesh = new THREE.Mesh(geometry, material);
      mesh.name = name;
      mesh.position.set(i, 2 * i, 3);
      mesh.scale.setScalar(0.5 + i);
      root.add(mesh);
    }
    return root;
  }
  const byName = (root: THREE.Object3D, name: string) => root.getObjectByName(name) as THREE.Mesh;

  test("each role gets its toon colour, outlined", () => {
    const model = buildArenaModel(loaded(), CRYPT);
    expect(byName(model, "floor").material).toBe(toonMaterial(CRYPT.world.floor));
    expect(byName(model, "wall").material).toBe(toonMaterial(CRYPT.world.wall));
    expect(byName(model, "cover").material).toBe(toonMaterial(CRYPT.world.cover));
    expect(byName(model, "trim").material).toBe(toonMaterial(CRYPT.world.trim));
    expect(byName(model, "mystery").material).toBe(toonMaterial(0x6f5f7c));
    for (const n of ["floor", "wall", "cover", "trim", "mystery"]) {
      expect((byName(model, n).material as THREE.Material).userData.outlineParameters).toBeUndefined();
    }
  });

  test("kit materials keep their authored colour; emissive ones glow unlit, not outlined (crypt D6)", () => {
    const model = buildArenaModel(loaded(), CRYPT);
    expect(byName(model, "mystery").material).toBe(toonMaterial(0x6f5f7c));
    const flame = byName(model, "flame").material as THREE.MeshBasicMaterial;
    expect(flame).toBeInstanceOf(THREE.MeshBasicMaterial);
    expect(flame.color.getHex()).toBe(0x3ffbff);
    expect(flame.userData.outlineParameters).toEqual({ visible: false });
  });

  test("floor seams are the seam colour, not outlined, pulled forward in depth", () => {
    const seam = byName(buildArenaModel(loaded(), CRYPT), "seam").material as THREE.MeshToonMaterial;
    expect(seam.color.getHex()).toBe(CRYPT.world.seam);
    expect(seam.userData.outlineParameters).toEqual({ visible: false });
    expect(seam.polygonOffset).toBe(true);
    expect(seam.polygonOffsetFactor).toBe(-1);
    expect(seam.polygonOffsetUnits).toBe(-1);
    // The shared toon material of that colour keeps its outline.
    expect(toonMaterial(CRYPT.world.seam).userData.outlineParameters).toBeUndefined();
  });

  test("a clone: the loaded model keeps its materials, transforms and shared geometry", () => {
    const source = loaded();
    const model = buildArenaModel(source, CRYPT);
    expect(model).not.toBe(source);
    expect((byName(source, "wall").material as THREE.Material).name).toBe("wall");
    expect(byName(source, "wall").material).toBeInstanceOf(THREE.MeshStandardMaterial);
    const w = byName(model, "trim");
    expect(w.position.toArray()).toEqual([3, 6, 3]);
    expect(w.scale.x).toBe(3.5);
    expect(w.geometry).toBe(byName(source, "trim").geometry);
  });

  test("disposeBlockout frees the blockout's geometry and never a model's", () => {
    const disposed = (root: THREE.Object3D) => {
      let count = 0;
      root.traverse((n) => n instanceof THREE.Mesh && n.geometry.addEventListener("dispose", () => count++));
      disposeBlockout(root);
      return count;
    };
    expect(disposed(buildArena({ name: "t", spawns: [[0, 0, -20], [0, 0, 20]], boxes: [{ min: [0, 0, 0], max: [1, 1, 1] }], ramps: [] }, CRYPT))).toBeGreaterThanOrEqual(2);
    expect(disposed(buildArenaModel(loaded(), CRYPT))).toBe(0);
  });
});

describe("weapon model", () => {
  test("one box size per weapon, LMG longest, pistol shortest", () => {
    expect(weaponModelSize("pistol")).toEqual([0.06, 0.1, 0.2]);
    expect(weaponModelSize("shotgun")).toEqual([0.09, 0.1, 0.55]);
    expect(weaponModelSize("smg")).toEqual([0.07, 0.11, 0.32]);
    expect(weaponModelSize("assault_rifle")).toEqual([0.07, 0.1, 0.5]);
    expect(weaponModelSize("heavy")).toEqual([0.1, 0.14, 0.65]);
  });

  test("a toon box in the weapon's colour, outlined", () => {
    const m = weaponMesh("shotgun") as THREE.Mesh;
    m.geometry.computeBoundingBox();
    const size = m.geometry.boundingBox!.getSize(new THREE.Vector3());
    expect([size.x, size.y, size.z].map((v) => +v.toFixed(3))).toEqual([0.09, 0.1, 0.55]);
    expect(m.material).toBe(toonMaterial(0x8a5a3c));
    expect((m.material as THREE.Material).userData.outlineParameters).toBeUndefined();
  });

  test("the kick pulls back 5 cm and settles over 60 ms", () => {
    expect(kickOffset(0)).toBeCloseTo(0.05, 6);
    expect(kickOffset(30)).toBeCloseTo(0.025, 6);
    expect(kickOffset(60)).toBe(0);
    expect(kickOffset(500)).toBe(0);
    expect(kickOffset(-1)).toBe(0);
  });
});

describe("reload animation (plan reload-animation D2, D3)", () => {
  const close = (p: number | null, y: number, roll: number, pitch: number) => {
    const pose = reloadPose(p);
    expect(pose.y).toBeCloseTo(y, 9);
    expect(pose.roll).toBeCloseTo(roll, 9);
    expect(pose.pitch).toBeCloseTo(pitch, 9);
  };

  test("no reload is the rest pose", () => {
    expect(reloadPose(null)).toEqual({ y: 0, roll: 0, pitch: 0 });
  });

  test("the reload starts and ends at rest", () => {
    close(0, 0, 0, 0);
    close(1, 0, 0, 0);
  });

  test("held a little down and tilted mid-reload, so the gun's own parts stay in view (plan reload-clips D4)", () => {
    close(0.3, -0.05, 0.15, 0.1);
  });

  test("half way down at 10% and half way up at 90%", () => {
    close(0.1, -0.025, 0.075, 0.05);
    close(0.9, -0.025, 0.075, 0.05);
  });

  test("held flat through the whole hold: the magazine's seating is the clip's, not a bump", () => {
    for (const p of [0.2, 0.3, 0.45, 0.55, 0.65, 0.7, 0.8]) close(p, -0.05, 0.15, 0.1);
  });

  test("progress out of range is clamped to rest", () => {
    close(-0.5, 0, 0, 0);
    close(1.5, 0, 0, 0);
  });

  test("goes down steadily and comes up steadily", () => {
    for (let i = 0; i < 20; i++) expect(reloadPose((i + 1) / 100).y).toBeLessThanOrEqual(reloadPose(i / 100).y);
    for (let i = 80; i < 100; i++) expect(reloadPose((i + 1) / 100).y).toBeGreaterThanOrEqual(reloadPose(i / 100).y);
  });
});

describe("gun draw (plan duel-board-animations D9)", () => {
  test("G1: the gun rises from 0.25 m below over 0.5 s, eased, then stays", () => {
    expect(DRAW_MS).toBe(500);
    expect(drawOffset(0)).toBeCloseTo(-0.25, 9);
    expect(drawOffset(250)).toBeCloseTo(-0.125, 9);
    expect(drawOffset(500)).toBe(0);
    expect(drawOffset(5000)).toBe(0);
    for (let ms = 0; ms < 500; ms += 25) expect(drawOffset(ms + 25)).toBeGreaterThanOrEqual(drawOffset(ms));
  });
});

describe("board orientation", () => {
  test("a1 is on White's left and h1 on its right, seen from White's seat", () => {
    const cam = new THREE.PerspectiveCamera(75, 1, 0.1, 500);
    cam.position.set(0, 25, -30); // White's board-view seat
    cam.lookAt(0, 0, 0);
    cam.updateMatrixWorld();
    const screenX = (s: { file: number; rank: number }) => squareCenter(s).project(cam).x;
    expect(screenX({ file: 0, rank: 0 })).toBeLessThan(0);
    expect(screenX({ file: 7, rank: 0 })).toBeGreaterThan(0);
  });

  test("squareAt is the inverse of squareCenter, null off the board", () => {
    for (let file = 0; file < 8; file++)
      for (let rank = 0; rank < 8; rank++) {
        const c = squareCenter({ file, rank });
        expect(squareAt(c.x, c.z)).toEqual({ file, rank });
      }
    expect(squareAt(100, 0)).toBeNull();
    expect(squareAt(0, -100)).toBeNull();
  });
});

describe("pieces rest on the board surface (#21)", () => {
  test("square centres are at the tile top", () => {
    expect(squareCenter({ file: 3, rank: 4 }).y).toBe(TILE_TOP);
  });

  test("duel bodies stand on the tile top", () => {
    const body = duelBody(null, "rook", "white", CRYPT);
    body.updateMatrixWorld(true);
    expect(new THREE.Box3().setFromObject(body).min.y).toBeCloseTo(TILE_TOP, 6);
  });

  test("the board draws a little behind in depth, so outlines at a piece's base win", () => {
    for (const t of buildBoard(CRYPT).children as THREE.Mesh[]) {
      const m = t.material as THREE.Material;
      expect(m.polygonOffset).toBe(true);
      expect(m.polygonOffsetFactor).toBeGreaterThan(0);
      expect(m.polygonOffsetUnits).toBeGreaterThan(0);
    }
    const frame = boardFrameMaterial(CRYPT);
    expect(frame.polygonOffset).toBe(true);
    expect(frame.polygonOffsetUnits).toBeGreaterThan(0);
  });
});

describe("sky dome (issue #32)", () => {
  const sky = skyDome(CRYPT);
  const colors = sky.geometry.getAttribute("color");
  const pos = sky.geometry.getAttribute("position");
  /** The vertex colour at the highest and lowest vertex. */
  const at = (pick: (a: number, b: number) => boolean) => {
    let best = 0;
    for (let i = 1; i < pos.count; i++) if (pick(pos.getY(i), pos.getY(best))) best = i;
    return new THREE.Color(colors.getX(best), colors.getY(best), colors.getZ(best)).getHex();
  };

  test("fades from the sky colour overhead to the horizon colour below", () => {
    expect(at((a, b) => a > b)).toBe(CRYPT.world.skyTop);
    expect(at((a, b) => a < b)).toBe(CRYPT.world.skyHorizon);
  });

  test("is seen from inside, unlit, unfogged, never outlined and never in front of anything", () => {
    const m = sky.material as THREE.MeshBasicMaterial;
    expect(m.side).toBe(THREE.BackSide);
    expect(m.vertexColors).toBe(true);
    expect(m.fog).toBe(false);
    expect(m.depthWrite).toBe(false);
    expect(m.userData.outlineParameters).toEqual({ visible: false });
    expect(sky.renderOrder).toBeLessThan(0);
  });
});

describe("board themes in the meshes (plan board-themes T6, T7)", () => {
  test("T6 piece colours come from the theme", () => {
    expect(pieceColor("white", themeById("classic"))).toBe(0xf2ead8);
    expect(pieceColor("black", themeById("classic"))).toBe(0x1e1712);
  });

  test("T7 the board's squares come from the theme; its two tile materials are kept", () => {
    const board = buildBoard(themeById("green"));
    const tile = (i: number) => (board.children[i] as THREE.Mesh).material as THREE.MeshToonMaterial;
    expect(tile(0).color.getHex()).toBe(0x739552); // a1, dark
    expect(tile(1).color.getHex()).toBe(0xebecd0); // b1, light
    expect(board.userData.tileMaterials).toEqual({ light: tile(1), dark: tile(0) });
  });
});

describe("recolouring (plan board-themes T8, T9)", () => {
  test("T8 a board is recoloured in place: same materials, still not outlined and behind in depth", () => {
    const board = buildBoard(CRYPT);
    const { light, dark } = board.userData.tileMaterials as { light: THREE.MeshToonMaterial; dark: THREE.MeshToonMaterial };
    recolorBoard(board, themeById("forest"));
    const tile = (i: number) => (board.children[i] as THREE.Mesh).material as THREE.MeshToonMaterial;
    expect(tile(0)).toBe(dark);
    expect(tile(1)).toBe(light);
    expect(dark.color.getHex()).toBe(0x364c3d);
    expect(light.color.getHex()).toBe(0x39734d);
    for (const m of [light, dark]) {
      expect(m.userData.outlineParameters).toEqual({ visible: false });
      expect(m.polygonOffset).toBe(true);
    }
  });

  test("T9 toonify recolours: every mesh under an object gets the toon material of the new colour", () => {
    const group = new THREE.Group().add(
      new THREE.Mesh(new THREE.BoxGeometry(), toonMaterial(0x111111)),
      new THREE.Group().add(new THREE.Mesh(new THREE.BoxGeometry(), toonMaterial(0x222222))),
    );
    toonify(group, 0xabcdef);
    const meshes: THREE.Mesh[] = [];
    group.traverse((o) => {
      if (o instanceof THREE.Mesh) meshes.push(o);
    });
    expect(meshes).toHaveLength(2);
    for (const m of meshes) expect(m.material).toBe(toonMaterial(0xabcdef));
  });
});

describe("recolouring pieces (plan board-themes D7)", () => {
  test("a piece takes its side's colour from its key: a placeholder and a model alike", () => {
    const green = themeById("green");
    const placeholder = new THREE.Group().add(placeholderPiece("rook", "black", CRYPT));
    recolorPiece(placeholder, "rook_black", green);
    const model = new THREE.Group().add(new THREE.Group().add(new THREE.Mesh(new THREE.BoxGeometry(), toonMaterial(CRYPT.whitePiece))));
    recolorPiece(model, "queen_white", green);
    const materials = (o: THREE.Object3D) => {
      const out: THREE.Material[] = [];
      o.traverse((n) => {
        if (n instanceof THREE.Mesh) out.push(n.material as THREE.Material);
      });
      return out;
    };
    expect(materials(placeholder)).toEqual([toonMaterial(green.blackPiece)]);
    expect(materials(model)).toEqual([toonMaterial(green.whitePiece)]);
  });
});

describe("the 3D world in a theme (plan board-themes W3–W6)", () => {
  const green = themeById("green");
  const forest = themeById("forest");
  const classic = themeById("classic");

  test("W3 the blockout's floor, walls and cover in the theme's colours", () => {
    const arena: Arena = { name: "t", spawns: [[0, 0, -20], [0, 0, 20]], boxes: [{ min: [-21, 0, 28], max: [21, 4, 29] }, { min: [11, 0, -1], max: [13, 1.2, 1] }], ramps: [] };
    const mats = new Set<THREE.Material>();
    buildArena(arena, green).traverse((n) => n instanceof THREE.Mesh && mats.add(n.material as THREE.Material));
    expect(mats).toEqual(new Set([toonMaterial(0x706c65), toonMaterial(0x7a766f), toonMaterial(0xa5a098)]));
  });

  /** A loaded model with role-named materials and one kit material and one emissive one. */
  function loadedWithKit() {
    const root = new THREE.Group();
    const geometry = new THREE.BoxGeometry(1, 1, 1);
    for (const [name, color] of [["floor", 0], ["wall", 0], ["cover", 0], ["trim", 0], ["seam", 0], ["Brick • fired clay 1", 0x995545], ["flame", 0x30c4c8]] as const) {
      const material = new THREE.MeshStandardMaterial({ name, color: color || 0x808080 });
      if (name === "flame") material.emissive.setHex(color);
      const mesh = new THREE.Mesh(geometry, material);
      mesh.name = name;
      root.add(mesh);
    }
    return root;
  }
  const colorOf = (root: THREE.Object3D, name: string) =>
    ((root.getObjectByName(name) as THREE.Mesh).material as THREE.MeshToonMaterial).color.getHex();

  test("W4 the placeholder's roles take the theme's colours; the seam is still not outlined and pulled forward", () => {
    const model = buildArenaModel(loadedWithKit(), forest);
    expect(["floor", "wall", "cover", "trim", "seam"].map((n) => colorOf(model, n))).toEqual([0x22301f, 0x2b3a2a, 0x4f6a4a, 0x3c5039, 0x0e170f]);
    const seam = (model.getObjectByName("seam") as THREE.Mesh).material as THREE.MeshToonMaterial;
    expect(seam.userData.outlineParameters).toEqual({ visible: false });
    expect(seam.polygonOffsetFactor).toBe(-1);
    // A seam per colour: Crypt's is another material.
    const cryptSeam = (buildArenaModel(loadedWithKit(), CRYPT).getObjectByName("seam") as THREE.Mesh).material;
    expect(cryptSeam).not.toBe(seam);
  });

  test("W6 kit materials lean toward the theme's tint; Crypt keeps them; emissive glows stay", () => {
    const tinted = buildArenaModel(loadedWithKit(), classic);
    expect(colorOf(tinted, "Brick • fired clay 1")).toBe(kitColor(0x995545, classic));
    expect(kitColor(0x995545, classic)).not.toBe(0x995545);
    const crypt = buildArenaModel(loadedWithKit(), CRYPT);
    expect(colorOf(crypt, "Brick • fired clay 1")).toBe(0x995545);
    expect((tinted.getObjectByName("Brick • fired clay 1") as THREE.Mesh).material).not.toBe(
      (crypt.getObjectByName("Brick • fired clay 1") as THREE.Mesh).material,
    );
    const flame = (tinted.getObjectByName("flame") as THREE.Mesh).material as THREE.MeshBasicMaterial;
    expect(flame.color.getHex()).toBe(0x30c4c8);
  });

  test("a kit material without a colour falls back to the theme's cover colour, untinted", () => {
    const root = new THREE.Group().add(new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial({ name: "Kit • odd" })));
    const mesh = root.children[0] as THREE.Mesh;
    (mesh.material as THREE.MeshBasicMaterial & { color?: THREE.Color }).color = undefined as unknown as THREE.Color;
    const model = buildArenaModel(root, classic);
    expect((model.children[0] as THREE.Mesh).material).toBe(toonMaterial(classic.world.cover));
  });

  test("W5 the sky dome in the theme's colours, repainted in place for another theme", () => {
    const sky = skyDome(green);
    const colors = () => sky.geometry.getAttribute("color");
    const pos = sky.geometry.getAttribute("position");
    const at = (pick: (a: number, b: number) => boolean) => {
      let best = 0;
      for (let i = 1; i < pos.count; i++) if (pick(pos.getY(i), pos.getY(best))) best = i;
      const c = colors();
      return new THREE.Color(c.getX(best), c.getY(best), c.getZ(best)).getHex();
    };
    expect([at((a, b) => a > b), at((a, b) => a < b)]).toEqual([green.world.skyTop, green.world.skyHorizon]);
    paintSky(sky, forest);
    expect([at((a, b) => a > b), at((a, b) => a < b)]).toEqual([forest.world.skyTop, forest.world.skyHorizon]);
  });
});

describe("flashMeshes: the body flash (plan bullet-effects D8, E5b)", () => {
  test("swaps outlined meshes to the white material and back; noOutline meshes are left alone", () => {
    const white = new THREE.MeshBasicMaterial({ color: 0xffffff });
    const own = new THREE.MeshToonMaterial({ color: 0x123456 });
    const plain = noOutline(new THREE.MeshBasicMaterial({ color: 0x654321 }));
    const a = new THREE.Mesh(new THREE.BoxGeometry(), own);
    const b = new THREE.Mesh(new THREE.BoxGeometry(), plain);
    const root = new THREE.Group().add(a, b);
    flashMeshes(root, true, white);
    expect(a.material).toBe(white);
    expect(b.material).toBe(plain);
    flashMeshes(root, true, white); // twice: the original is kept, not the white
    flashMeshes(root, false, white);
    expect(a.material).toBe(own);
    expect(b.material).toBe(plain);
    expect(white.userData.outlineParameters).toBeUndefined(); // the flash keeps the outline
  });
});
