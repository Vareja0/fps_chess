// Three.js scene: board, lighting, and one mesh per networked entity.
// Board and pieces use the glTF chess set (`public/models/chess-set.glb`,
// generated from `assets-src/` by `npm run optimize:models`);
// until it loads they show as flat tiles and cylinders. Players are capsules.
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Board, Color, EntityState, NetId, PieceKind, Square } from "../net/protocol";
import type { PieceMove } from "../game/boardDiff";
import { squareKey } from "../game/board";
import { SQUARE_SIZE } from "../net/protocol";
import { loadModel } from "../assets/loader";

const EYE_HEIGHT = 1.7;

const PIECE_HEIGHT: Record<PieceKind, number> = {
  pawn: 1.5, knight: 2.2, bishop: 2.5, rook: 2.2, queen: 3, king: 3.3,
};

/** Square size in the chess-set model (metres), used to scale board and pieces to the arena. */
const MODEL_SQUARE_SIZE = 0.0578880906;
const PIECE_SCALE = SQUARE_SIZE / MODEL_SQUARE_SIZE;

type PieceKey = `${PieceKind}_${Color}`;

/** How long a moved piece slides (plan D6). */
const SLIDE_MS = 200;


/** World position of a square's centre on the board surface. */
function squareCenter(s: Square): THREE.Vector3 {
  const half = 4 * SQUARE_SIZE;
  return new THREE.Vector3(s.file * SQUARE_SIZE - half + SQUARE_SIZE / 2, 0, s.rank * SQUARE_SIZE - half + SQUARE_SIZE / 2);
}

/** Squares to mark on the board (plan D17). */
export interface Highlights {
  check: Square | null;
  selected: Square | null;
  lastMove: [Square, Square] | null;
  targets: Square[];
}

const HIGHLIGHT_COLOR = { check: 0xdd3333, selected: 0x3399ff, lastMove: 0xffcc33, target: 0x33cc66 };

// Shared by every highlight, so redrawing allocates nothing on the GPU.
const TILE_GEOMETRY = new THREE.PlaneGeometry(SQUARE_SIZE * 0.95, SQUARE_SIZE * 0.95);
const DISC_GEOMETRY = new THREE.CircleGeometry(0.6, 24);
const tileMaterial = new Map<number, THREE.Material>();
function tintMaterial(color: number): THREE.Material {
  let m = tileMaterial.get(color);
  if (!m) {
    m = new THREE.MeshBasicMaterial({ color, transparent: true, opacity: 0.45, depthWrite: false });
    tileMaterial.set(color, m);
  }
  return m;
}
const DISC_MATERIAL = new THREE.MeshBasicMaterial({
  color: HIGHLIGHT_COLOR.target,
  transparent: true,
  opacity: 0.85,
  depthWrite: false,
});

interface Slide {
  obj: THREE.Object3D;
  from: THREE.Vector3;
  to: THREE.Vector3;
  start: number;
}

export class GameScene {
  readonly renderer = new THREE.WebGLRenderer({ antialias: true });
  readonly camera = new THREE.PerspectiveCamera(75, 1, 0.1, 500);
  private scene = new THREE.Scene();
  private meshes = new Map<NetId, THREE.Object3D>();
  /** Piece meshes, one per occupied square, kept across states. */
  private pieces = new THREE.Group();
  private pieceAt = new Map<string, THREE.Object3D>();
  private slides: Slide[] = [];
  private highlights = new THREE.Group();
  private raycaster = new THREE.Raycaster();
  private boardPlane = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
  private pieceTemplates: Map<PieceKey, THREE.Object3D> | null = null;
  /** Flat tiles until the chess set's board replaces them. */
  private board: THREE.Object3D = buildBoard();
  /** Board-view camera (plan D2); disabled in first person. */
  private orbit: OrbitControls;
  /** Orbit camera position saved when a duel starts. */
  private savedOrbit: THREE.Vector3 | null = null;

  constructor(container: HTMLElement) {
    this.loadChessSet();
    this.renderer.setPixelRatio(devicePixelRatio);
    container.appendChild(this.renderer.domElement);
    this.camera.rotation.order = "YXZ";

    this.scene.background = new THREE.Color(0x1a1d24);
    this.scene.fog = new THREE.Fog(0x1a1d24, 40, 120);
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x334455, 1.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.5);
    sun.position.set(10, 30, 10);
    this.scene.add(sun);
    this.scene.add(this.board);
    this.scene.add(this.pieces);
    this.scene.add(this.highlights);

    this.orbit = new OrbitControls(this.camera, this.renderer.domElement);
    this.orbit.target.set(0, 0, 0);
    this.orbit.enablePan = false;
    this.orbit.minDistance = 20;
    this.orbit.maxDistance = 70;
    this.orbit.minPolarAngle = THREE.MathUtils.degToRad(10);
    this.orbit.maxPolarAngle = THREE.MathUtils.degToRad(80);
    this.camera.position.set(0, 25, -30);
    this.orbit.update();

    const resize = () => {
      this.renderer.setSize(innerWidth, innerHeight);
      this.camera.aspect = innerWidth / innerHeight;
      this.camera.updateProjectionMatrix();
    };
    addEventListener("resize", resize);
    resize();
  }

  /** First-person camera at the local player's predicted position. */
  setView(pos: [number, number, number], yaw: number, pitch: number): void {
    this.camera.position.set(pos[0], pos[1] + EYE_HEIGHT, pos[2]);
    this.camera.rotation.set(pitch, yaw, 0);
  }

  /** Board view from behind `side` (match start). */
  startBoardView(side: Color): void {
    this.camera.position.set(0, 25, side === "white" ? -30 : 30);
    this.orbit.update();
  }

  /**
   * Duel starts: freeze the orbit camera and remember where it was. The
   * position is enough: the orbit target is always the board centre.
   */
  enterFirstPerson(): void {
    if (this.savedOrbit) return;
    this.savedOrbit = this.camera.position.clone();
    this.orbit.enabled = false;
  }

  /** Duel over: back to the orbit view the player had before. */
  leaveFirstPerson(): void {
    if (!this.savedOrbit) return;
    this.camera.position.copy(this.savedOrbit);
    this.savedOrbit = null;
    this.orbit.enabled = true;
    this.orbit.update();
  }

  /**
   * Show exactly the pieces of `board`. `moves` (from `diffMoves`) slide;
   * everything else snaps. A running slide jumps to its end first.
   */
  setBoard(board: Board, moves: PieceMove[] = []): void {
    this.finishSlides();
    const now = performance.now();
    for (const m of moves) {
      const obj = this.pieceAt.get(squareKey(m.from));
      if (!obj) continue;
      this.pieceAt.delete(squareKey(m.from));
      const victim = this.pieceAt.get(squareKey(m.to));
      if (victim) this.pieces.remove(victim);
      this.pieceAt.set(squareKey(m.to), obj);
      obj.userData.square = m.to;
      this.slides.push({ obj, from: obj.position.clone(), to: squareCenter(m.to), start: now });
    }
    board.forEach((rank, r) =>
      rank.forEach((piece, f) => {
        const square = { file: f, rank: r };
        const key = squareKey(square);
        const have = this.pieceAt.get(key);
        const want: PieceKey | null = piece ? `${piece.kind}_${piece.color}` : null;
        if (have && have.userData.pieceKey === want) return;
        if (have) {
          this.pieces.remove(have);
          this.pieceAt.delete(key);
        }
        if (!piece || !want) return;
        const holder = new THREE.Group();
        holder.userData.pieceKey = want;
        holder.userData.square = square;
        const tpl = this.pieceTemplates?.get(want);
        holder.add(tpl ? tpl.clone() : placeholderPiece(piece.kind, piece.color));
        holder.position.copy(squareCenter(square));
        this.pieces.add(holder);
        this.pieceAt.set(key, holder);
      }),
    );
  }

  /** Mark squares; priority check > selected > last move, targets on top. */
  setHighlights(h: Highlights): void {
    this.highlights.clear();
    const tint = new Map<string, { square: Square; color: number }>();
    const mark = (s: Square | null, color: number) => {
      if (s && !tint.has(squareKey(s))) tint.set(squareKey(s), { square: s, color });
    };
    mark(h.check, HIGHLIGHT_COLOR.check);
    mark(h.selected, HIGHLIGHT_COLOR.selected);
    for (const s of h.lastMove ?? []) mark(s, HIGHLIGHT_COLOR.lastMove);
    for (const { square, color } of tint.values()) {
      const tile = new THREE.Mesh(TILE_GEOMETRY, tintMaterial(color));
      tile.rotation.x = -Math.PI / 2;
      tile.position.copy(squareCenter(square)).setY(0.02);
      this.highlights.add(tile);
    }
    for (const s of h.targets) {
      const disc = new THREE.Mesh(DISC_GEOMETRY, DISC_MATERIAL);
      disc.rotation.x = -Math.PI / 2;
      disc.position.copy(squareCenter(s)).setY(0.03);
      this.highlights.add(disc);
    }
  }

  /**
   * Square under a canvas point (client pixels), or null off the board.
   * Pieces first, so a tall piece selects its own square (plan D16).
   */
  pick(clientX: number, clientY: number): Square | null {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const ndc = new THREE.Vector2(
      ((clientX - rect.left) / rect.width) * 2 - 1,
      -((clientY - rect.top) / rect.height) * 2 + 1,
    );
    this.raycaster.setFromCamera(ndc, this.camera);
    for (const hit of this.raycaster.intersectObjects(this.pieces.children, true)) {
      let obj: THREE.Object3D | null = hit.object;
      while (obj && obj.parent !== this.pieces) obj = obj.parent;
      if (obj?.userData.square) return obj.userData.square as Square;
    }
    const point = new THREE.Vector3();
    if (!this.raycaster.ray.intersectPlane(this.boardPlane, point)) return null;
    const half = 4 * SQUARE_SIZE;
    const file = Math.floor((point.x + half) / SQUARE_SIZE);
    const rank = Math.floor((point.z + half) / SQUARE_SIZE);
    return file >= 0 && file < 8 && rank >= 0 && rank < 8 ? { file, rank } : null;
  }

  /** Remove every piece (Play again). */
  clearBoard(): void {
    this.slides = [];
    this.highlights.clear();
    this.pieces.clear();
    this.pieceAt.clear();
  }

  private finishSlides(): void {
    for (const s of this.slides) s.obj.position.copy(s.to);
    this.slides = [];
  }

  private updateSlides(now: number): void {
    this.slides = this.slides.filter((s) => {
      const t = Math.min(1, (now - s.start) / SLIDE_MS);
      s.obj.position.lerpVectors(s.from, s.to, t);
      return t < 1;
    });
  }

  /** Sync meshes to entity states. `skip` hides the local player's body. */
  sync(entities: EntityState[], skip?: NetId): void {
    const seen = new Set<NetId>();
    for (const e of entities) {
      if (e.id === skip) continue;
      seen.add(e.id);
      let mesh = this.meshes.get(e.id);
      if (!mesh) {
        mesh = this.meshFor(e);
        this.meshes.set(e.id, mesh);
        this.scene.add(mesh);
      }
      mesh.position.set(e.pos[0], e.pos[1], e.pos[2]);
      mesh.rotation.y = e.yaw;
    }
    for (const [id, mesh] of this.meshes) {
      if (!seen.has(id)) {
        this.scene.remove(mesh);
        this.meshes.delete(id);
      }
    }
  }

  render(now = performance.now()): void {
    this.updateSlides(now);
    this.renderer.render(this.scene, this.camera);
  }

  /** Use the chess set's board and one piece template per type/color. */
  private async loadChessSet(): Promise<void> {
    try {
      const gltf = await loadModel("chess-set.glb");

      const boardNode = gltf.scene.getObjectByName("board");
      if (boardNode) {
        // Same orientation as the arena (white on -z, a-file on -x) and
        // centred on the origin; scale it and sink it so its playing surface
        // sits at y = 0.
        const board = new THREE.Group().add(boardNode.clone());
        board.scale.setScalar(PIECE_SCALE);
        board.updateMatrixWorld(true);
        board.position.y = -new THREE.Box3().setFromObject(board).max.y;
        this.scene.remove(this.board);
        this.scene.add(board);
        this.board = board;
      }

      const templates = new Map<PieceKey, THREE.Object3D>();
      gltf.scene.traverse((node) => {
        // Node names look like `piece_knight_white_01` / `piece_king_black`.
        const m = /^piece_([a-z]+)_(white|black)/.exec(node.name);
        if (!m) return;
        const key = `${m[1]}_${m[2]}` as PieceKey;
        if (templates.has(key)) return;
        templates.set(key, pieceTemplate(node));
      });
      this.pieceTemplates = templates;
      // Swap placeholders of pieces that spawned before the model loaded.
      for (const obj of this.pieces.children) {
        const key = obj.userData.pieceKey as PieceKey | undefined;
        const tpl = key && templates.get(key);
        if (tpl) obj.clear().add(tpl.clone());
      }
    } catch (err) {
      console.warn("chess set failed to load, keeping placeholders", err);
    }
  }

  private meshFor(_e: EntityState): THREE.Object3D {
    return playerMesh();
  }
}

function buildBoard(): THREE.Object3D {
  const group = new THREE.Group();
  const geo = new THREE.BoxGeometry(SQUARE_SIZE, 0.2, SQUARE_SIZE);
  const light = new THREE.MeshStandardMaterial({ color: 0xe8dcc0 });
  const dark = new THREE.MeshStandardMaterial({ color: 0x6b4f36 });
  const half = 4 * SQUARE_SIZE;
  for (let rank = 0; rank < 8; rank++) {
    for (let file = 0; file < 8; file++) {
      const tile = new THREE.Mesh(geo, (file + rank) % 2 === 0 ? dark : light);
      tile.position.set(file * SQUARE_SIZE - half + SQUARE_SIZE / 2, -0.1, rank * SQUARE_SIZE - half + SQUARE_SIZE / 2);
      group.add(tile);
    }
  }
  return group;
}

/**
 * Arena-scale piece with its base at the origin. The node is placed on some
 * square of the model board; shift it back by that square's centre and rest
 * it on y = 0. The node's own transform is kept (meshopt dequantisation).
 */
function pieceTemplate(node: THREE.Object3D): THREE.Object3D {
  const inner = node.clone();
  const squareCenter = (v: number) => (Math.floor(v / MODEL_SQUARE_SIZE) + 0.5) * MODEL_SQUARE_SIZE;
  inner.position.x -= squareCenter(node.position.x);
  inner.position.z -= squareCenter(node.position.z);
  inner.updateMatrixWorld(true);
  inner.position.y -= new THREE.Box3().setFromObject(inner).min.y;

  const holder = new THREE.Group().add(inner);
  holder.scale.setScalar(PIECE_SCALE);
  return holder;
}

function playerMesh(): THREE.Object3D {
  const mesh = new THREE.Mesh(
    new THREE.CapsuleGeometry(0.4, 1.0, 4, 8),
    new THREE.MeshStandardMaterial({ color: 0x3fa7ff }),
  );
  mesh.geometry.translate(0, 0.9, 0);
  return mesh;
}

/** Shown while the chess set loads, or if it fails to. */
function placeholderPiece(kind: PieceKind, color: Color): THREE.Object3D {
  const h = PIECE_HEIGHT[kind];
  const mesh = new THREE.Mesh(
    new THREE.CylinderGeometry(0.6, 0.9, h, 16),
    new THREE.MeshStandardMaterial({ color: color === "white" ? 0xf2f2f2 : 0x222222 }),
  );
  mesh.geometry.translate(0, h / 2, 0);
  return mesh;
}
