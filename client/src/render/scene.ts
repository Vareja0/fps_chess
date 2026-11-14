// Three.js scene: board, lighting, and one mesh per networked entity.
// Pieces and players are placeholder primitives until glTF models exist
// (see `assets/loader.ts`).
import * as THREE from "three";
import type { EntityState, NetId, PieceKind } from "../net/protocol";
import { SQUARE_SIZE } from "../net/protocol";

const EYE_HEIGHT = 1.7;

const PIECE_HEIGHT: Record<PieceKind, number> = {
  pawn: 1.5, knight: 2.2, bishop: 2.5, rook: 2.2, queen: 3, king: 3.3,
};

export class GameScene {
  readonly renderer = new THREE.WebGLRenderer({ antialias: true });
  readonly camera = new THREE.PerspectiveCamera(75, 1, 0.1, 500);
  private scene = new THREE.Scene();
  private meshes = new Map<NetId, THREE.Object3D>();

  constructor(container: HTMLElement) {
    this.renderer.setPixelRatio(devicePixelRatio);
    container.appendChild(this.renderer.domElement);
    this.camera.rotation.order = "YXZ";

    this.scene.background = new THREE.Color(0x1a1d24);
    this.scene.fog = new THREE.Fog(0x1a1d24, 40, 120);
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x334455, 1.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.5);
    sun.position.set(10, 30, 10);
    this.scene.add(sun);
    this.scene.add(buildBoard());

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

  /** Sync meshes to entity states. `skip` hides the local player's body. */
  sync(entities: EntityState[], skip?: NetId): void {
    const seen = new Set<NetId>();
    for (const e of entities) {
      if (e.id === skip) continue;
      seen.add(e.id);
      let mesh = this.meshes.get(e.id);
      if (!mesh) {
        mesh = meshFor(e);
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

  render(): void {
    this.renderer.render(this.scene, this.camera);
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

function meshFor(e: EntityState): THREE.Object3D {
  if (e.kind.type === "player") {
    const mesh = new THREE.Mesh(
      new THREE.CapsuleGeometry(0.4, 1.0, 4, 8),
      new THREE.MeshStandardMaterial({ color: 0x3fa7ff }),
    );
    mesh.geometry.translate(0, 0.9, 0);
    return mesh;
  }
  const h = PIECE_HEIGHT[e.kind.piece];
  const mesh = new THREE.Mesh(
    new THREE.CylinderGeometry(0.6, 0.9, h, 16),
    new THREE.MeshStandardMaterial({ color: e.kind.color === "white" ? 0xf2f2f2 : 0x222222 }),
  );
  mesh.geometry.translate(0, h / 2, 0);
  return mesh;
}
