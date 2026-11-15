import { describe, expect, test } from "vitest";
import * as THREE from "three";
import { buildBoard, highlightMaterial, placeholderPiece, playerMesh, squareCenter, TARGET_DISC_MATERIAL } from "./meshes";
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

  test("64 toon tiles, a1 dark, its neighbours light", () => {
    expect(tiles).toHaveLength(64);
    expect(at(0, 0).material).toBe(toonMaterial(PALETTE.darkSquare));
    expect(at(1, 0).material).toBe(toonMaterial(PALETTE.lightSquare));
    expect(at(0, 1).material).toBe(toonMaterial(PALETTE.lightSquare));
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

    expect(TARGET_DISC_MATERIAL).toBeInstanceOf(THREE.MeshBasicMaterial);
    expect(TARGET_DISC_MATERIAL.opacity).toBe(0.85);
    expect(TARGET_DISC_MATERIAL.userData.outlineParameters.visible).toBe(false);
  });
});

describe("playerMesh", () => {
  test("toon body in its side's colour", () => {
    expect((playerMesh("white") as THREE.Mesh).material).toBe(toonMaterial(PALETTE.whitePiece));
    expect((playerMesh("black") as THREE.Mesh).material).toBe(toonMaterial(PALETTE.blackPiece));
  });
});
