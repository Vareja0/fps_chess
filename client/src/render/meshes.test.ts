import { describe, expect, test } from "vitest";
import * as THREE from "three";
import {
  boardFrameMaterial,
  buildArena,
  buildBoard,
  duelBody,
  kickOffset,
  weaponMesh,
  weaponModelSize,
  highlightMaterial,
  placeholderPiece,
  skyDome,
  scaleToHeight,
  squareAt,
  squareCenter,
  TARGET_DISC_MATERIAL,
  TILE_TOP,
} from "./meshes";
import { HITBOX_HEIGHT } from "../game/aim";
import type { Arena } from "../net/protocol";
import { HIGHLIGHT, PALETTE } from "./palette";
import { toonMaterial } from "./toon";

describe("buildBoard", () => {
  const board = buildBoard();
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
    expect(colorOf(at(0, 0))).toBe(PALETTE.darkSquare);
    expect(colorOf(at(1, 0))).toBe(PALETTE.lightSquare);
    expect(colorOf(at(0, 1))).toBe(PALETTE.lightSquare);
  });

  test("tile materials are their own, so opting them out of outlines touches nothing else", () => {
    expect(at(0, 0).material).not.toBe(toonMaterial(PALETTE.darkSquare));
    expect(toonMaterial(PALETTE.darkSquare).userData.outlineParameters).toBeUndefined();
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
    const white = placeholderPiece("rook", "white") as THREE.Mesh;
    const black = placeholderPiece("queen", "black") as THREE.Mesh;
    expect(white.material).toBe(toonMaterial(PALETTE.whitePiece));
    expect(black.material).toBe(toonMaterial(PALETTE.blackPiece));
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
    const body = duelBody(template, "king", "black");
    expect((template.children[0] as THREE.Mesh).material).toBe(original);
    expect(height(template).h).toBeCloseTo(3.3, 5);
    expect(height(body).h).toBeCloseTo(1.8, 5);
    const meshes: THREE.Mesh[] = [];
    body.traverse((n) => n instanceof THREE.Mesh && meshes.push(n));
    expect(meshes.every((m) => m.material === toonMaterial(PALETTE.blackPiece))).toBe(true);
  });

  test("without the chess set, the placeholder shape stands in", () => {
    const body = duelBody(null, "pawn", "white");
    expect(height(body).h).toBeCloseTo(1.8, 5);
  });
});

describe("buildArena (plan arena D7)", () => {
  // A north wall and one cover block, as the placeholder arena has them.
  const arena: Arena = {
    name: "test",
    boxes: [
      { min: [-21, 0, 28], max: [21, 4, 29] },
      { min: [11, 0, 15], max: [13, 1.2, 17] },
    ],
  };
  const built = buildArena(arena);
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
    expect(floor.material).toBe(toonMaterial(PALETTE.arenaFloor));
    expect(floor.position.y).toBe(0);
    expect(floor.rotation.x).toBeCloseTo(-Math.PI / 2, 6);
  });

  test("walls in the wall colour, inner cover lighter, outlined toon boxes", () => {
    const wall = withSize(42, 4, 1)!;
    expect(wall.material).toBe(toonMaterial(PALETTE.arenaWall));
    expect(wall.position.z).toBeCloseTo(28.5, 6);
    const cover = withSize(2, 1.2, 2)!;
    expect(cover.material).toBe(toonMaterial(PALETTE.arenaCover));
    expect(cover.position.x).toBeCloseTo(12, 6);
    // Outlined = the shared toon material, no opt-out flag (as the weapon box).
    for (const m of meshes) expect((m.material as THREE.Material).userData.outlineParameters).toBeUndefined();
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
    const body = duelBody(null, "rook", "white");
    body.updateMatrixWorld(true);
    expect(new THREE.Box3().setFromObject(body).min.y).toBeCloseTo(TILE_TOP, 6);
  });

  test("the board draws a little behind in depth, so outlines at a piece's base win", () => {
    for (const t of buildBoard().children as THREE.Mesh[]) {
      const m = t.material as THREE.Material;
      expect(m.polygonOffset).toBe(true);
      expect(m.polygonOffsetFactor).toBeGreaterThan(0);
      expect(m.polygonOffsetUnits).toBeGreaterThan(0);
    }
    const frame = boardFrameMaterial();
    expect(frame.polygonOffset).toBe(true);
    expect(frame.polygonOffsetUnits).toBeGreaterThan(0);
  });
});

describe("sky dome (issue #32)", () => {
  const sky = skyDome();
  const colors = sky.geometry.getAttribute("color");
  const pos = sky.geometry.getAttribute("position");
  /** The vertex colour at the highest and lowest vertex. */
  const at = (pick: (a: number, b: number) => boolean) => {
    let best = 0;
    for (let i = 1; i < pos.count; i++) if (pick(pos.getY(i), pos.getY(best))) best = i;
    return new THREE.Color(colors.getX(best), colors.getY(best), colors.getZ(best)).getHex();
  };

  test("fades from the sky colour overhead to the horizon colour below", () => {
    expect(at((a, b) => a > b)).toBe(PALETTE.skyTop);
    expect(at((a, b) => a < b)).toBe(PALETTE.skyHorizon);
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
