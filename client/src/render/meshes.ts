// Meshes the scene builds itself: board tiles, placeholder pieces, duel
// player bodies and highlight materials, in the cartoon look
// (plan: docs/plans/cartoon-look.md, D1, D4, D5, D11).
import * as THREE from "three";
import type { BodyPose } from "../game/bodyFeel";
import type { Arena, Color, PieceKind, Square, WeaponKind } from "../net/protocol";
import { SQUARE_SIZE } from "../net/protocol";
import { HIGHLIGHT, TARGET_OPACITY, TILE_OPACITY } from "./palette";
import { toonify, toonMaterial } from "./toon";
import { kitColor, type BoardTheme } from "./theme";
import { HITBOX_HEIGHT } from "../game/aim";

/** Tile tops sit this far above the model board's surface (y = 0). */
export const TILE_TOP = 0.01;
const TILE_DEPTH = 0.2;

const PIECE_HEIGHT: Record<PieceKind, number> = {
  pawn: 1.5, knight: 2.2, bishop: 2.5, rook: 2.2, queen: 3, king: 3.3,
};

const HALF_BOARD = 4 * SQUARE_SIZE;

/**
 * World position of a square's centre on the board surface. White sits on
 * -z looking towards +z, so the a-file is on +x (White's left). Mirrors
 * `Square::world_center` in `shared/src/chess.rs`.
 */
export function squareCenter(s: Square): THREE.Vector3 {
  return new THREE.Vector3(
    HALF_BOARD - s.file * SQUARE_SIZE - SQUARE_SIZE / 2,
    TILE_TOP, // pieces rest on the tiles, not sunk into them (#21)
    s.rank * SQUARE_SIZE - HALF_BOARD + SQUARE_SIZE / 2,
  );
}

/** The square at world `x`, `z` on the board, or null off it. */
export function squareAt(x: number, z: number): Square | null {
  const file = Math.floor((HALF_BOARD - x) / SQUARE_SIZE);
  const rank = Math.floor((z + HALF_BOARD) / SQUARE_SIZE);
  return file >= 0 && file < 8 && rank >= 0 && rank < 8 ? { file, rank } : null;
}

/** A material `OutlineEffect` leaves alone. Only for materials the render modules own. */
export function noOutline<M extends THREE.Material>(m: M): M {
  m.userData.outlineParameters = { visible: false };
  return m;
}

/**
 * Draw `root`'s outlined meshes in `white` (`on`) or put their own materials
 * back (`!on`): the opponent's body flash on a hit (plan bullet-effects D8).
 * Meshes tagged `noOutline` (glows, discs) are left alone; the original is kept
 * in `userData` and never overwritten by the white.
 */
export function flashMeshes(root: THREE.Object3D, on: boolean, white: THREE.Material): void {
  root.traverse((o) => {
    if (!(o instanceof THREE.Mesh)) return;
    if (on) {
      if (o.material === white) return;
      const m = o.material as THREE.Material;
      if (Array.isArray(o.material) || m.userData.outlineParameters?.visible === false) return;
      o.userData.flashOriginal = m;
      o.material = white;
    } else if (o.userData.flashOriginal) {
      o.material = o.userData.flashOriginal;
      delete o.userData.flashOriginal;
    }
  });
}

/** A side's piece colour in the **Board theme** (plan board-themes D7). */
export function pieceColor(side: Color, theme: BoardTheme): number {
  return side === "white" ? theme.whitePiece : theme.blackPiece;
}

/**
 * Push a board material slightly back in depth. Outlines are drawn as an
 * enlarged shell behind each mesh; near a piece's base that shell would
 * otherwise lose the depth test to the board just in front of it (#21).
 */
function behindInDepth<M extends THREE.Material>(m: M): M {
  m.polygonOffset = true;
  m.polygonOffsetFactor = 2;
  m.polygonOffsetUnits = 2;
  return m;
}

/** The model board frame's material: toon, frame colour, behind in depth. */
export function boardFrameMaterial(theme: BoardTheme): THREE.MeshToonMaterial {
  return behindInDepth(toonMaterial(theme.frame));
}

/** The 64 squares as flat toon tiles; a1 is dark. Not outlined (D11). */
export function buildBoard(theme: BoardTheme): THREE.Object3D {
  const group = new THREE.Group();
  const geo = new THREE.BoxGeometry(SQUARE_SIZE, TILE_DEPTH, SQUARE_SIZE);
  // Own copies: the shared cached toon materials must keep their outlines.
  const light = behindInDepth(noOutline(toonMaterial(theme.lightSquare).clone()));
  const dark = behindInDepth(noOutline(toonMaterial(theme.darkSquare).clone()));
  // Kept for recolouring (plan board-themes D7).
  group.userData.tileMaterials = { light, dark };
  for (let rank = 0; rank < 8; rank++) {
    for (let file = 0; file < 8; file++) {
      const tile = new THREE.Mesh(geo, (file + rank) % 2 === 0 ? dark : light);
      tile.position.copy(squareCenter({ file, rank })).setY(TILE_TOP - TILE_DEPTH / 2);
      group.add(tile);
    }
  }
  return group;
}

// Shared geometries: bodies and placeholders are created and dropped often.
const placeholderGeometry = new Map<PieceKind, THREE.BufferGeometry>();

/**
 * Recolour a board built by `buildBoard` to `theme`'s squares, in place: its
 * two tile materials keep their no-outline and depth settings (plan
 * board-themes D7).
 */
export function recolorBoard(board: THREE.Object3D, theme: BoardTheme): void {
  const { light, dark } = board.userData.tileMaterials as { light: THREE.MeshToonMaterial; dark: THREE.MeshToonMaterial };
  light.color.setHex(theme.lightSquare);
  dark.color.setHex(theme.darkSquare);
}

/**
 * Recolour a piece (a template, or a holder with a model or placeholder) in
 * `theme`, its side read from its `<kind>_<color>` key (plan board-themes D7).
 */
export function recolorPiece(obj: THREE.Object3D, key: `${PieceKind}_${Color}`, theme: BoardTheme): void {
  toonify(obj, pieceColor(key.split("_")[1] as Color, theme));
}

/** Shown while the chess set loads, or if it fails to. */
export function placeholderPiece(kind: PieceKind, color: Color, theme: BoardTheme): THREE.Object3D {
  let geo = placeholderGeometry.get(kind);
  if (!geo) {
    const h = PIECE_HEIGHT[kind];
    geo = new THREE.CylinderGeometry(0.6, 0.9, h, 16).translate(0, h / 2, 0);
    placeholderGeometry.set(kind, geo);
  }
  return new THREE.Mesh(geo, toonMaterial(pieceColor(color, theme)));
}

/**
 * `obj` scaled uniformly to `height` with its lowest point on y = 0, in a
 * holder (the model's own transform is kept, see `assets/loader.ts`).
 */
export function scaleToHeight(obj: THREE.Object3D, height: number): THREE.Object3D {
  const holder = new THREE.Group().add(obj);
  holder.updateMatrixWorld(true);
  const box = new THREE.Box3().setFromObject(holder);
  const s = height / Math.max(1e-6, box.max.y - box.min.y);
  holder.scale.setScalar(s);
  holder.position.y = -box.min.y * s;
  return new THREE.Group().add(holder);
}

/**
 * The opponent's body in a duel: its piece model (or the placeholder shape
 * before the chess set loads) in its side's toon colour, as tall as the
 * hitbox (plan: duel-view.md, D1).
 */
export function duelBody(
  template: THREE.Object3D | null,
  kind: PieceKind,
  color: Color,
  theme: BoardTheme,
): THREE.Object3D {
  const model = template ? toonify(template.clone(), pieceColor(color, theme)) : placeholderPiece(kind, color, theme);
  // Body animation moves the pose group, origin at the feet; the body itself
  // stays where the duelist is (plan body-animation D9).
  const pose = new THREE.Group().add(scaleToHeight(model, HITBOX_HEIGHT));
  const body = new THREE.Group().add(pose);
  body.userData.pose = pose;
  body.position.y = TILE_TOP; // feet on the board surface (#21)
  return body;
}

/**
 * Pose a duel body (plan body-animation D9): its pose group is lifted, its
 * top tipped forward (towards −z, the facing at yaw 0) and right (+x), and
 * scaled, about the feet. A body without a pose group is left alone.
 */
export function applyBodyPose(body: THREE.Object3D, p: BodyPose): void {
  const pose = body.userData.pose as THREE.Object3D | undefined;
  if (!pose) return;
  pose.position.y = p.offsetY;
  pose.rotation.set(-p.forward, 0, -p.right);
  pose.scale.set(p.scaleXZ, p.scaleY, p.scaleXZ);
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

// ---- duel arena (plan: docs/plans/arena.md, D1, D7) ----

/**
 * The duel's floor and boxes: a 40 × 56 dark stone floor at y = 0, perimeter
 * walls in the wall colour, lighter inner cover; toon materials, outlined
 * like everything else (dark look, #32).
 */
/**
 * Is this box a perimeter wall (it spans the room) rather than cover (D1)?
 * `kind` in `client/scripts/build-arena.mjs` repeats this test by hand.
 */
export function isWallBox(b: { min: number[]; max: number[] }): boolean {
  return b.max[0] - b.min[0] > 40 || b.max[2] - b.min[2] > 50;
}

/** The box blockout of `arena` in `theme`'s arena colours (plan board-themes D18). */
export function buildArena(arena: Arena, theme: BoardTheme): THREE.Object3D {
  const { floor: floorColor, wall, cover } = theme.world;
  const group = new THREE.Group();
  group.userData.blockout = true; // its geometry is its own (`disposeBlockout`)
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(40, 56), toonMaterial(floorColor));
  floor.rotation.x = -Math.PI / 2;
  group.add(floor);
  for (const b of arena.boxes) {
    const size: [number, number, number] = [b.max[0] - b.min[0], b.max[1] - b.min[1], b.max[2] - b.min[2]];
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(...size), toonMaterial(isWallBox(b) ? wall : cover));
    mesh.position.set((b.min[0] + b.max[0]) / 2, (b.min[1] + b.max[1]) / 2, (b.min[2] + b.max[2]) / 2);
    group.add(mesh);
  }
  return group;
}

/**
 * Free the geometry of a `buildArena` blockout. Anything else (a loaded arena
 * model shares its geometry with the loader cache) is left alone.
 */
export function disposeBlockout(root: THREE.Object3D): void {
  if (!root.userData.blockout) return;
  root.traverse((n) => n instanceof THREE.Mesh && n.geometry.dispose());
}

// ---- modelled arena (plan: docs/plans/arena-model.md, D7, D9, D10) ----

/** Where an arena's model lives under the asset base, or null for a name unsafe in a path. */
export function arenaModelPath(name: string): string | null {
  return /^[a-z0-9_-]+$/.test(name) ? `arenas/${name}.glb` : null;
}

/** Floor tile seams: never outlined (noise), pulled forward so they never z-fight the slab; one per colour. */
const seamMaterials = new Map<number, THREE.MeshToonMaterial>();
function arenaSeamMaterial(color: number): THREE.MeshToonMaterial {
  let m = seamMaterials.get(color);
  if (!m) {
    m = noOutline(toonMaterial(color).clone());
    m.polygonOffset = true;
    m.polygonOffsetFactor = -1;
    m.polygonOffsetUnits = -1;
    seamMaterials.set(color, m);
  }
  return m;
}

/** The placeholder model's role-named materials; each takes the theme's colour of that name. */
type ArenaRole = "floor" | "wall" | "cover" | "trim";
const ARENA_ROLES = new Set<string>(["floor", "wall", "cover", "trim"]);
const isArenaRole = (name: string): name is ArenaRole => ARENA_ROLES.has(name);

const glows = new Map<number, THREE.MeshBasicMaterial>();

/** An emissive kit material (the spectral flame): unlit in its glow colour, never outlined. */
function glowMaterial(color: number): THREE.MeshBasicMaterial {
  let m = glows.get(color);
  if (!m) {
    m = noOutline(new THREE.MeshBasicMaterial({ color }));
    glows.set(color, m);
  }
  return m;
}

/**
 * The toon material a loaded arena material becomes in `theme` (arena-model D7, crypt-arena D6, plan
 * board-themes D15b): roles take the theme's colours, kit colours lean toward its tint, emissive
 * ones glow as authored.
 */
function arenaMaterial(loaded: THREE.Material, theme: BoardTheme): THREE.Material {
  const role = loaded.name;
  if (role === "seam") return arenaSeamMaterial(theme.world.seam);
  if (isArenaRole(role)) return toonMaterial(theme.world[role]);
  const std = loaded as THREE.MeshStandardMaterial;
  if (std.emissive && std.emissive.getHex() !== 0) return glowMaterial(std.emissive.getHex());
  return toonMaterial(std.color ? kitColor(std.color.getHex(), theme) : theme.world.cover);
}

/**
 * A clone of a loaded arena model with each mesh in a toon material: the
 * generated placeholder's role names (`floor`, `wall`, `cover`, `trim`,
 * `seam`) take the role palette; kit materials keep their authored colour,
 * emissive ones glow unlit. Node transforms and geometry are kept (meshopt
 * dequantisation; geometry stays shared with the loader cache).
 */
export function buildArenaModel(root: THREE.Object3D, theme: BoardTheme): THREE.Object3D {
  const model = root.clone();
  model.traverse((node) => {
    if (!(node instanceof THREE.Mesh)) return;
    // One material per mesh: neither generator emits material arrays.
    node.material = arenaMaterial(node.material as THREE.Material, theme);
  });
  return model;
}

// ---- sky (dark look, issue #32) ----

/**
 * A dome around everything, fading from `skyTop` overhead to `skyHorizon` at
 * and below the horizon. Unlit, unfogged, never outlined, drawn first without
 * writing depth, so it is only ever behind the scene.
 */
export function skyDome(theme: BoardTheme, radius = 400): THREE.Mesh {
  const geometry = new THREE.SphereGeometry(radius, 32, 16);
  const material = noOutline(
    new THREE.MeshBasicMaterial({ vertexColors: true, side: THREE.BackSide, fog: false, depthWrite: false }),
  );
  const sky = new THREE.Mesh(geometry, material);
  sky.renderOrder = -1;
  paintSky(sky, theme);
  return sky;
}

/** Colour a sky dome's vertices from `theme`'s horizon (and below) to its zenith, in place (D18). */
export function paintSky(sky: THREE.Mesh, theme: BoardTheme): void {
  const geometry = sky.geometry as THREE.SphereGeometry;
  const radius = geometry.parameters.radius;
  const pos = geometry.getAttribute("position");
  const top = new THREE.Color(theme.world.skyTop);
  const horizon = new THREE.Color(theme.world.skyHorizon);
  const colors: number[] = [];
  const c = new THREE.Color();
  for (let i = 0; i < pos.count; i++) {
    const up = Math.max(0, pos.getY(i) / radius);
    c.copy(horizon).lerp(top, up);
    colors.push(c.r, c.g, c.b);
  }
  geometry.setAttribute("color", new THREE.Float32BufferAttribute(colors, 3));
}

// ---- first-person weapon model (plan: duel-view.md, D3) ----

/** Width x height x length (metres) and colour of each weapon's placeholder box. */
const WEAPON_MODEL: Record<WeaponKind, { size: [number, number, number]; color: number }> = {
  pistol: { size: [0.06, 0.1, 0.2], color: 0x6b6f78 },
  shotgun: { size: [0.09, 0.1, 0.55], color: 0x8a5a3c },
  smg: { size: [0.07, 0.11, 0.32], color: 0x4c5a6b },
  assault_rifle: { size: [0.07, 0.1, 0.5], color: 0x3f4a3a },
  heavy: { size: [0.1, 0.14, 0.65], color: 0x2e2e33 },
};

export function weaponModelSize(kind: WeaponKind): [number, number, number] {
  return WEAPON_MODEL[kind].size;
}

/** The flat body colour of each weapon (placeholder box and gun model). */
export function weaponModelColor(kind: WeaponKind): number {
  return WEAPON_MODEL[kind].color;
}

const weaponGeometry = new Map<WeaponKind, THREE.BufferGeometry>();

/** The weapon's box, pointing down -z (forward in camera space), outlined. Geometry shared per kind. */
export function weaponMesh(kind: WeaponKind): THREE.Object3D {
  let geo = weaponGeometry.get(kind);
  if (!geo) {
    geo = new THREE.BoxGeometry(...WEAPON_MODEL[kind].size);
    weaponGeometry.set(kind, geo);
  }
  return new THREE.Mesh(geo, toonMaterial(WEAPON_MODEL[kind].color));
}

const KICK_M = 0.05;
const KICK_MS = 60;

/**
 * Reload animation (plan reload-animation D2): ease down over the first and up over the last 20%. A light dip and
 * tilt, so the gun's own reload clip (magazine, slide, pump: plan reload-clips D4) stays in view.
 */
const RELOAD_EASE = 0.2;
const RELOAD_DIP_M = 0.05;
const RELOAD_ROLL = 0.15;
const RELOAD_PITCH = 0.1;

export interface ReloadPose {
  /** Metres added to the weapon's height, camera space. */
  y: number;
  /** Radians about z: the gun's side turns toward the player. */
  roll: number;
  /** Radians about x: the weapon points down −z, so positive raises the nose. */
  pitch: number;
}

const smoothstep = (t: number) => {
  const c = Math.min(1, Math.max(0, t));
  return c * c * (3 - 2 * c);
};

/** How far into the dip (0 rest .. 1 fully down): eases down, holds, eases up. */
function reloadWeight(p: number): number {
  if (p < RELOAD_EASE) return smoothstep(p / RELOAD_EASE);
  if (p > 1 - RELOAD_EASE) return smoothstep((1 - p) / RELOAD_EASE);
  return 1;
}

/**
 * The first-person weapon's offset while a reload runs, from its progress
 * (0..1; null when not reloading, D3: the rest pose at once). One curve for
 * every weapon, stretched to its reload time (D1); 0 and 1 are the rest pose.
 */
export function reloadPose(progress: number | null): ReloadPose {
  if (progress === null) return { y: 0, roll: 0, pitch: 0 };
  const p = Math.min(1, Math.max(0, progress));
  const w = reloadWeight(p);
  return { y: -RELOAD_DIP_M * w, roll: RELOAD_ROLL * w, pitch: RELOAD_PITCH * w };
}

/** The gun draw at a duel's start (plan duel-board-animations D9): this long, ms, from this far below, m. */
export const DRAW_MS = 500;
const DRAW_FROM_M = 0.25;

/** The weapon's height offset `ms` into its draw (0 once drawn). */
export function drawOffset(ms: number): number {
  return -DRAW_FROM_M * (1 - smoothstep(ms / DRAW_MS)) + 0;
}

/** How far the weapon is pushed back `ms` after a shot. */
export function kickOffset(ms: number): number {
  return ms >= 0 && ms < KICK_MS ? KICK_M * (1 - ms / KICK_MS) : 0;
}
