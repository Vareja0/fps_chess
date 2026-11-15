// Meshes the scene builds itself: board tiles, placeholder pieces, duel
// player bodies and highlight materials, in the cartoon look
// (plan: docs/plans/cartoon-look.md, D1, D4, D5, D11).
import * as THREE from "three";
import type { Color, PieceKind, Square } from "../net/protocol";
import { SQUARE_SIZE } from "../net/protocol";
import { HIGHLIGHT, PALETTE, TARGET_OPACITY, TILE_OPACITY } from "./palette";
import { toonMaterial } from "./toon";

/** Tile tops sit this far above the model board's surface (y = 0). */
export const TILE_TOP = 0.01;
const TILE_DEPTH = 0.2;

const PIECE_HEIGHT: Record<PieceKind, number> = {
  pawn: 1.5, knight: 2.2, bishop: 2.5, rook: 2.2, queen: 3, king: 3.3,
};

/** World position of a square's centre on the board surface. */
export function squareCenter(s: Square): THREE.Vector3 {
  const half = 4 * SQUARE_SIZE;
  return new THREE.Vector3(s.file * SQUARE_SIZE - half + SQUARE_SIZE / 2, 0, s.rank * SQUARE_SIZE - half + SQUARE_SIZE / 2);
}

/** A material `OutlineEffect` leaves alone. */
function noOutline<M extends THREE.Material>(m: M): M {
  m.userData.outlineParameters = { visible: false };
  return m;
}

export function pieceColor(side: Color): number {
  return side === "white" ? PALETTE.whitePiece : PALETTE.blackPiece;
}

/** The 64 squares as flat toon tiles; a1 is dark. Not outlined (D11). */
export function buildBoard(): THREE.Object3D {
  const group = new THREE.Group();
  const geo = new THREE.BoxGeometry(SQUARE_SIZE, TILE_DEPTH, SQUARE_SIZE);
  const light = noOutline(toonMaterial(PALETTE.lightSquare));
  const dark = noOutline(toonMaterial(PALETTE.darkSquare));
  for (let rank = 0; rank < 8; rank++) {
    for (let file = 0; file < 8; file++) {
      const tile = new THREE.Mesh(geo, (file + rank) % 2 === 0 ? dark : light);
      tile.position.copy(squareCenter({ file, rank })).setY(TILE_TOP - TILE_DEPTH / 2);
      group.add(tile);
    }
  }
  return group;
}

/** Shown while the chess set loads, or if it fails to. */
export function placeholderPiece(kind: PieceKind, color: Color): THREE.Object3D {
  const h = PIECE_HEIGHT[kind];
  const mesh = new THREE.Mesh(new THREE.CylinderGeometry(0.6, 0.9, h, 16), toonMaterial(pieceColor(color)));
  mesh.geometry.translate(0, h / 2, 0);
  return mesh;
}

/** A duelist's body, in its side's colour (D4). Feet at the origin. */
export function playerMesh(side: Color): THREE.Object3D {
  const mesh = new THREE.Mesh(new THREE.CapsuleGeometry(0.4, 1.0, 4, 8), toonMaterial(pieceColor(side)));
  mesh.geometry.translate(0, 0.9, 0);
  return mesh;
}

const tints = new Map<number, THREE.MeshBasicMaterial>();

/** Square tint (check, selected, last move): unlit, see-through, never outlined. */
export function highlightMaterial(color: number): THREE.Material {
  let m = tints.get(color);
  if (!m) {
    m = noOutline(new THREE.MeshBasicMaterial({ color, transparent: true, opacity: TILE_OPACITY, depthWrite: false }));
    tints.set(color, m);
  }
  return m;
}

export const TARGET_DISC_MATERIAL = noOutline(
  new THREE.MeshBasicMaterial({ color: HIGHLIGHT.target, transparent: true, opacity: TARGET_OPACITY, depthWrite: false }),
);
