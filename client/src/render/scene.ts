// Three.js scene: board, lighting, and one mesh per networked entity.
// Board and pieces use the glTF chess set (`public/models/chess-set.glb`,
// generated from `assets-src/` by `npm run optimize:models`);
// until it loads they show as flat tiles and cylinders. Players are capsules.
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { OutlineEffect } from "three/examples/jsm/effects/OutlineEffect.js";
import type { Arena, Board, Color, EntityState, NetId, Piece, PieceKind, Square, Vec3, WeaponKind } from "../net/protocol";
import type { PieceMove } from "../game/boardDiff";
import { squareKey } from "../game/board";
import { SQUARE_SIZE } from "../net/protocol";
import { EYE_HEIGHT } from "../game/aim";
import { BodyFeel } from "../game/bodyFeel";
import { bodyPose } from "../game/pose";
import { loadModel } from "../assets/loader";
import {
  buildArena,
  disposeBlockout,
  paintSky,
  skyDome,
  buildBoard,
  highlightMaterial,
  pieceColor,
  placeholderPiece,
  boardFrameMaterial,
  recolorBoard,
  recolorPiece,
  applyBodyPose,
  duelBody,
  flashMeshes,
  kickOffset,
  reloadPose,
  drawOffset,
  weaponMesh,
  squareAt,
  squareCenter,
  TARGET_DISC_MATERIAL,
} from "./meshes";
import { HIGHLIGHT, PALETTE } from "./palette";
import { fitGun, GUN_MODEL, gunMuzzle, rigReload, toonifyGun } from "./guns";
import { DEFAULT_THEME_ID, themeById, type BoardTheme } from "./theme";
import { toonify } from "./toon";
import { loadArenaModel } from "./arenaModel";
import { loadArena } from "../assets/arenas";
import { Effects, type ImpactOn, type ImpactOptions } from "./effects";
import { hitboxFor, hitboxOutline } from "./hitboxOutline";
import { renderQuality } from "./quality";
import { fadeIn, INTRO_MS, introFrame, OUTRO_MS, outroFrame } from "./elimination";
import { checkRock, LAND_MS, landSquash, liftArc, topple } from "./boardAnim";

/** `?hitboxes` in the page URL draws the opponent's hitbox (plan tighter-hitboxes D9). */
const SHOW_HITBOXES = typeof location !== "undefined" && new URLSearchParams(location.search).has("hitboxes");

/** The opponent's body is drawn in this while it flashes on a hit (plan bullet-effects D8); outlined like the body. */
const BODY_FLASH_WHITE = new THREE.MeshBasicMaterial({ color: 0xffffff });
/** `casing()`'s scratch (no allocation per shot, plan bullet-effects D10). */
const CASING_TMP = { at: new THREE.Vector3(), vel: new THREE.Vector3(), turn: new THREE.Quaternion() };

/** Square size in the chess-set model (metres), used to scale board and pieces to the arena. */
const MODEL_SQUARE_SIZE = 0.0578880906;
/** Camera field of view in the board view, degrees. */
const BASE_FOV = 75;
const PIECE_SCALE = SQUARE_SIZE / MODEL_SQUARE_SIZE;

type PieceKey = `${PieceKind}_${Color}`;

/** Where the weapon model sits in front of the eye (camera space, plan D3). */
const WEAPON_POS = { x: 0.25, y: -0.22, z: -0.6 };

/** How long a moved piece slides (plan D6). */
const SLIDE_MS = 200;

/** Squares to mark on the board (plan D17). */
export interface Highlights {
  check: Square | null;
  selected: Square | null;
  lastMove: [Square, Square] | null;
  targets: Square[];
}

// Shared by every highlight, so redrawing allocates nothing on the GPU.
const TILE_GEOMETRY = new THREE.PlaneGeometry(SQUARE_SIZE * 0.95, SQUARE_SIZE * 0.95);
const DISC_GEOMETRY = new THREE.CircleGeometry(0.6, 24);
/** Highlight heights, above the tile tops (D1). */
const TINT_Y = 0.03;
const DISC_Y = 0.04;

interface Slide {
  obj: THREE.Object3D;
  from: THREE.Vector3;
  to: THREE.Vector3;
  start: number;
  /** A knight jumps higher (plan duel-board-animations D10). */
  knight: boolean;
}

/** How long a checkmated king takes to fall over, ms (plan duel-board-animations D10). */
const MATE_TOPPLE_MS = 600;

export class GameScene {
  /** Sized for the screen at startup (plan render-performance D3). */
  private readonly quality = renderQuality(devicePixelRatio);
  readonly renderer = new THREE.WebGLRenderer({ antialias: this.quality.antialias });
  /** Draws dark outlines around every mesh whose material allows it (D7). */
  private outline = new OutlineEffect(this.renderer, {
    defaultThickness: 0.005,
    defaultColor: new THREE.Color(PALETTE.outline).toArray(),
    defaultAlpha: 1,
  });
  readonly camera = new THREE.PerspectiveCamera(BASE_FOV, 1, 0.1, 500);
  /** First-person field of view from the settings (plan interface D5). */
  private baseFov = BASE_FOV;
  private scene = new THREE.Scene();
  private meshes = new Map<NetId, THREE.Object3D>();
  /** Each drawn body's animation, made and dropped with its mesh (plan body-animation D9). */
  private feels = new Map<NetId, BodyFeel>();
  /** Piece meshes, one per occupied square, kept across states. */
  private pieces = new THREE.Group();
  private pieceAt = new Map<string, THREE.Object3D>();
  private slides: Slide[] = [];
  /** Board animations (plan duel-board-animations D10): landings springing back, toppling pieces, the checked king. */
  private landings: { obj: THREE.Object3D; at: number }[] = [];
  private topples: { obj: THREE.Object3D; start: number; ms: number }[] = [];
  private check: { color: Color; since: number } | null = null;
  private highlights = new THREE.Group();
  private raycaster = new THREE.Raycaster();
  private boardPlane = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
  private pieceTemplates: Map<PieceKey, THREE.Object3D> | null = null;
  /** The **Board theme** in use (plan board-themes D7); set before the tiles are built. */
  private theme: BoardTheme = themeById(DEFAULT_THEME_ID);
  /** The world's sky dome, haze and lights, recoloured with the theme (plan board-themes D18). */
  private sky = skyDome(this.theme);
  private fog = new THREE.Fog(0, 35, 130);
  private fill = new THREE.HemisphereLight(0, 0, 0.7);
  private keyLight = new THREE.DirectionalLight(0, 2.2);
  private rimLight = new THREE.DirectionalLight(0, 1.4);
  /** The squares: flat toon tiles; hidden while in first person (arena D6). */
  private tiles: THREE.Object3D = buildBoard(this.theme);
  /** The model board's slab and frame; hidden while in first person. */
  private frame: THREE.Object3D | null = null;
  /** The duel's arena, built by `setArena`; shown only in first person. */
  private arenaGroup = new THREE.Group();
  /** The arena layout currently built, by name (`setArena` is idempotent). */
  private arenaName: string | null = null;
  /** Board-view camera (plan D2); disabled in first person. */
  private orbit: OrbitControls;
  /** Orbit camera position saved when a duel starts. */
  private savedOrbit: THREE.Vector3 | null = null;
  /** The own trait's gun swing, 0..1 (plan duel-board-animations D8), and when the gun draw began (D9). */
  private swing = 0;
  private drawStart: number | null = null;
  /** The **Duel outro** running (plan duel-board-animations D6): who won, when it began, and where things stood. */
  private outro: {
    won: boolean;
    start: number;
    body: { obj: THREE.Object3D; pos: THREE.Vector3; yaw: number; axis: THREE.Vector3 } | null;
    camY: number;
    camRoll: number;
  } | null = null;
  /** The **Duel intro** running (plan duel-board-animations D7): the board camera's swoop, and the first-person
   * entry and view that wait for its end. */
  private intro: {
    start: number;
    from: THREE.Vector3;
    to: THREE.Vector3;
    look: THREE.Vector3;
    enter: boolean;
    view: { pos: [number, number, number]; yaw: number; pitch: number; feel: { offsetY: number; roll: number; fovDelta: number; swing?: number } } | null;
  } | null = null;
  /** When the board began fading in after an outro (or the arena after an intro). */
  private fadeInStart: number | null = null;
  private pickCamera = new THREE.PerspectiveCamera();
  /** Muzzle flashes, tracers, sparks and puffs, with the muzzle light (plan gunfire-effects D16). */
  private effects = new Effects();
  /** First-person weapon model, a child of the camera (plan: duel-view.md, D3). */
  private weapon = new THREE.Group();
  private lastKick = -Infinity;
  /** The weapon currently shown, so a model that loads late only replaces its own box. */
  private weaponKind: WeaponKind | null = null;
  /** Barrel-end point in weapon-group space (plan muzzle D1), set with every weapon change. */
  private muzzleLocal: Vec3 = [0, 0, -0.1];
  /** Fitted, toon-coloured gun models by weapon, loaded once. */
  private guns = new Map<WeaponKind, Promise<{ gun: THREE.Object3D; reload: ((p: number | null) => void) | null } | null>>();
  /** The shown gun's reload clip (plan reload-clips); null for the placeholder box or a model without one. */
  private gunReload: ((progress: number | null) => void) | null = null;
  /** The piece the opponent duels as; its body is drawn as that piece. */
  private opponent: Piece = { color: "white", kind: "pawn" };

  constructor(container: HTMLElement) {
    this.loadChessSet();
    this.renderer.setPixelRatio(this.quality.pixelRatio);
    container.appendChild(this.renderer.domElement);
    this.camera.rotation.order = "YXZ";

    // A hemisphere fill, a key for hard toon bands and a rim from the far side
    // to cut silhouettes out; shadowless. Haze closes in, under a sky dome.
    // Their colours are the theme's world (plan board-themes D16), set by applyWorld.
    this.scene.background = new THREE.Color();
    this.scene.fog = this.fog;
    this.scene.add(this.sky);
    this.scene.add(this.fill);
    this.keyLight.position.set(12, 30, 8);
    this.scene.add(this.keyLight);
    this.rimLight.position.set(-14, 10, -22);
    this.scene.add(this.rimLight);
    this.applyWorld();
    this.scene.add(this.tiles);
    this.scene.add(this.pieces);
    this.scene.add(this.highlights);
    this.scene.add(this.effects.group);
    this.arenaGroup.visible = false;
    this.scene.add(this.arenaGroup);
    // The camera joins the scene so the weapon model (its child) renders.
    // Rest position; render() rewrites y and z every frame (kick, reload animation).
    this.weapon.position.set(WEAPON_POS.x, WEAPON_POS.y, WEAPON_POS.z);
    this.weapon.visible = false;
    this.camera.add(this.weapon);
    this.scene.add(this.camera);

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

  /** First-person camera at the local player's drawn position; `feel` is the cosmetic bob / dip / roll / FOV kick (movement-feel D8). */
  setView(
    pos: [number, number, number],
    yaw: number,
    pitch: number,
    feel: { offsetY: number; roll: number; fovDelta: number; swing?: number } = { offsetY: 0, roll: 0, fovDelta: 0 },
  ): void {
    if (this.intro) {
      // The view waits for the intro's end (D7).
      this.intro.view = { pos, yaw, pitch, feel };
      return;
    }
    this.swing = feel.swing ?? 0;
    this.camera.position.set(pos[0], pos[1] + EYE_HEIGHT + feel.offsetY, pos[2]);
    this.camera.rotation.set(pitch, yaw, feel.roll);
    this.setFov(this.baseFov + feel.fovDelta);
  }

  /** Field of view in degrees; the projection is rebuilt only when it changes. */
  setFov(fov: number): void {
    if (this.camera.fov === fov) return;
    this.camera.fov = fov;
    this.camera.updateProjectionMatrix();
  }

  /**
   * Use `theme`'s colours at once (plan board-themes D3, D7): the squares in
   * place, the frame, the piece templates and every placed piece (model or
   * placeholder); duel bodies are dropped and `sync()` rebuilds them from the
   * recoloured templates. Parts not loaded yet pick the theme up when built.
   */
  setTheme(theme: BoardTheme): void {
    // Every settings change calls this; only a new theme recolours (and drops bodies / the arena name).
    if (theme.id === this.theme.id) return;
    this.theme = theme;
    recolorBoard(this.tiles, theme);
    if (this.frame) {
      boardFrameMaterial(theme); // the frame colour's material sits behind in depth (#21)
      toonify(this.frame, theme.frame);
    }
    for (const [key, tpl] of this.pieceTemplates ?? []) recolorPiece(tpl, key, theme);
    for (const holder of this.pieces.children) {
      const key = holder.userData.pieceKey as PieceKey | undefined;
      if (key) recolorPiece(holder, key, theme);
    }
    this.dropBodies();
    this.applyWorld();
    // A later duel in the same arena rebuilds it in the new colours (D18).
    this.arenaName = null;
  }

  /** Background, haze, sky and lights in the theme's world colours (D16, D18). */
  private applyWorld(): void {
    const w = this.theme.world;
    (this.scene.background as THREE.Color).setHex(w.bg);
    this.fog.color.setHex(w.bg);
    paintSky(this.sky, this.theme);
    this.fill.color.setHex(w.skyFill);
    this.fill.groundColor.setHex(w.groundFill);
    this.keyLight.color.setHex(w.key);
    this.rimLight.color.setHex(w.rim);
  }

  /** The settings' first-person field of view (plan interface D5); the board view keeps BASE_FOV. */
  setBaseFov(fov: number): void {
    this.baseFov = fov;
  }

  /** Board view from behind `side` (every match start, rejoin included). */
  startBoardView(side: Color): void {
    this.standPiecesUp();
    this.camera.position.set(0, 25, side === "white" ? -30 : 30);
    this.orbit.update();
  }

  /**
   * The duel's arena, cached by name (plan arena D6): re-sent duel states
   * (pause, resume, rejoin) rebuild nothing. The box blockout shows at once
   * and gives way to the arena's model when it loads; if it never does, the
   * blockout stays (plan arena-model D9). Visibility is `enterFirstPerson`'s job.
   */
  setArena(arena: Arena): void {
    if (arena.name === this.arenaName) return;
    const name = arena.name;
    this.arenaName = name;
    this.replaceArena(buildArena(arena, this.theme));
    void loadArenaModel(name, this.theme, loadArena, () => this.arenaName === name).then((model) => {
      if (model) this.replaceArena(model);
    });
  }

  /** Swap the arena group's contents; only a blockout's geometry is freed (the model's is cached). */
  private replaceArena(content: THREE.Object3D): void {
    for (const old of this.arenaGroup.children) disposeBlockout(old);
    this.arenaGroup.clear();
    this.arenaGroup.add(content);
  }

  /**
   * Duel starts: freeze the orbit camera and remember where it was. The
   * position is enough: the orbit target is always the board centre.
   * The board (tiles, frame, pieces, highlights) gives way to the arena.
   */
  enterFirstPerson(): void {
    if (this.outro) this.endOutro(performance.now());
    if (this.intro) {
      this.intro.enter = true; // at the intro's end (D7)
      return;
    }
    this.fadeInStart = null;
    this.weapon.visible = true;
    this.tiles.visible = false;
    if (this.frame) this.frame.visible = false;
    this.pieces.visible = false;
    this.highlights.visible = false;
    this.arenaGroup.visible = true;
    if (this.savedOrbit) return;
    this.savedOrbit = this.camera.position.clone();
    this.orbit.enabled = false;
  }

  /**
   * A fresh duel starts (plan duel-board-animations D7): the board camera swoops toward `square` while its piece
   * tips over, then the arena fades in; `enterFirstPerson` and the view wait for it. False when already in first
   * person.
   */
  beginIntro(square: Square, now = performance.now()): boolean {
    if (this.savedOrbit || this.intro) return false;
    const look = squareCenter(square);
    const from = this.camera.position.clone();
    const back = from.clone().sub(look).setY(0);
    if (back.lengthSq() < 1e-6) back.set(0, 0, 1);
    const to = look.clone().add(back.normalize().multiplyScalar(6)).setY(look.y + 5);
    this.orbit.enabled = false;
    this.tipPiece(square, INTRO_MS * 0.8, now);
    this.intro = { start: now, from, to, look, enter: false, view: null };
    return true;
  }

  private updateIntro(now: number): void {
    const i = this.intro;
    if (!i) return;
    const ms = now - i.start;
    if (ms < INTRO_MS) {
      this.camera.position.lerpVectors(i.from, i.to, introFrame(ms).swoop);
      this.camera.lookAt(i.look);
      return;
    }
    // Over: the camera back where the orbit left it (saved for the duel's end), then into the arena.
    this.intro = null;
    this.camera.position.copy(i.from);
    this.camera.lookAt(this.orbit.target);
    this.orbit.enabled = true;
    if (!i.enter) return;
    this.enterFirstPerson();
    if (this.drawStart !== null) this.drawStart = now; // the gun draw shows once the arena does (D9)
    if (i.view) this.setView(i.view.pos, i.view.yaw, i.view.pitch, i.view.feel);
    this.fadeInStart = now;
  }

  /** Duel over: back to the orbit view and the board. */
  leaveFirstPerson(): void {
    this.standPiecesUp(); // the piece the intro tipped over
    this.weapon.visible = false;
    this.effects.clear();
    this.tiles.visible = true;
    if (this.frame) this.frame.visible = true;
    this.pieces.visible = true;
    this.highlights.visible = true;
    this.arenaGroup.visible = false;
    this.camera.rotation.z = 0;
    this.setFov(BASE_FOV);
    if (!this.savedOrbit) return;
    this.camera.position.copy(this.savedOrbit);
    this.savedOrbit = null;
    this.orbit.enabled = true;
    this.orbit.update();
  }

  /**
   * The duel ended (plan duel-board-animations D5, D6): stay in the arena for the **Duel outro** while the
   * **Elimination** plays (`won`: the opponent's piece topples away from you; otherwise your view falls and the
   * opponent hops), then the board fades in. Board clicks already pick through the board camera. False (nothing
   * started) when not in first person.
   */
  beginOutro(won: boolean, now = performance.now()): boolean {
    if (!this.savedOrbit) return false;
    const obj = this.meshes.values().next().value ?? null;
    let body = null;
    if (obj) {
      // Topple away from the viewer: the top goes along viewer -> body.
      const away = new THREE.Vector3(obj.position.x - this.camera.position.x, 0, obj.position.z - this.camera.position.z);
      if (away.lengthSq() < 1e-6) away.set(0, 0, -1);
      away.normalize();
      const axis = new THREE.Vector3(0, 1, 0).cross(away).normalize();
      body = { obj, pos: obj.position.clone(), yaw: obj.rotation.y, axis };
    }
    this.outro = { won, start: now, body, camY: this.camera.position.y, camRoll: this.camera.rotation.z };
    return true;
  }

  /** How dark the screen is this frame (the outro's fade, then the board's fade-in), 0..1. */
  fadeLevel(now = performance.now()): number {
    if (this.intro) return introFrame(now - this.intro.start).fade;
    if (this.outro) return outroFrame(now - this.outro.start, this.outro.won).fade;
    if (this.fadeInStart === null) return 0;
    const v = fadeIn(now - this.fadeInStart);
    if (v === 0) this.fadeInStart = null;
    return v;
  }

  private updateOutro(now: number): void {
    const o = this.outro;
    if (!o) return;
    const ms = now - o.start;
    if (ms >= OUTRO_MS) {
      this.endOutro(now);
      return;
    }
    const f = outroFrame(ms, o.won);
    if (o.body) {
      const { obj, pos, yaw, axis } = o.body;
      obj.position.set(pos.x, pos.y - f.sink + f.hop, pos.z);
      obj.quaternion
        .setFromAxisAngle(axis, f.topple)
        .multiply(new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), yaw));
    }
    this.camera.position.y = o.camY - f.camDrop;
    this.camera.rotation.z = o.camRoll + f.camRoll;
  }

  /** The outro is over: drop the bodies, back to the board, which fades in. */
  private endOutro(now: number): void {
    this.outro = null;
    this.dropBodies();
    this.leaveFirstPerson();
    this.fadeInStart = now;
  }

  /** The camera the board is seen (and picked) through: the orbit view, even while an outro still shows the arena. */
  private boardCamera(): THREE.PerspectiveCamera {
    if (!this.outro || !this.savedOrbit) return this.camera;
    const c = this.pickCamera;
    c.fov = BASE_FOV;
    c.aspect = this.camera.aspect;
    c.near = this.camera.near;
    c.far = this.camera.far;
    c.position.copy(this.savedOrbit);
    c.up.set(0, 1, 0);
    c.lookAt(this.orbit.target);
    c.updateProjectionMatrix();
    c.updateMatrixWorld();
    return c;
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
      const knight = String(obj.userData.pieceKey ?? "").startsWith("knight");
      this.slides.push({ obj, from: obj.position.clone(), to: squareCenter(m.to), start: now, knight });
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
        holder.add(tpl ? tpl.clone() : placeholderPiece(piece.kind, piece.color, this.theme));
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
    mark(h.check, HIGHLIGHT.check);
    mark(h.selected, HIGHLIGHT.selected);
    for (const s of h.lastMove ?? []) mark(s, HIGHLIGHT.lastMove);
    for (const { square, color } of tint.values()) {
      const tile = new THREE.Mesh(TILE_GEOMETRY, highlightMaterial(color));
      tile.rotation.x = -Math.PI / 2;
      tile.position.copy(squareCenter(square)).setY(TINT_Y);
      this.highlights.add(tile);
    }
    for (const s of h.targets) {
      const disc = new THREE.Mesh(DISC_GEOMETRY, TARGET_DISC_MATERIAL);
      disc.rotation.x = -Math.PI / 2;
      disc.position.copy(squareCenter(s)).setY(DISC_Y);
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
    this.raycaster.setFromCamera(ndc, this.boardCamera());
    for (const hit of this.raycaster.intersectObjects(this.pieces.children, true)) {
      let obj: THREE.Object3D | null = hit.object;
      while (obj && obj.parent !== this.pieces) obj = obj.parent;
      if (obj?.userData.square) return obj.userData.square as Square;
    }
    const point = new THREE.Vector3();
    if (!this.raycaster.ray.intersectPlane(this.boardPlane, point)) return null;
    return squareAt(point.x, point.z);
  }

  /**
   * Where to click, in page pixels, to pick `square` (the end-to-end test's hook, plan e2e-smoke D1): the square's
   * centre, or else the first of eight points around it that `pick` maps back to it (a nearer piece can hide the
   * centre); null if none does.
   */
  screenPoint(square: Square): { x: number; y: number } | null {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const camera = this.boardCamera();
    const centre = squareCenter(square);
    const offsets = [[0, 0], [0, 1], [0, -1], [1, 0], [-1, 0], [1, 1], [1, -1], [-1, 1], [-1, -1]];
    for (const [dx, dz] of offsets) {
      const p = centre.clone().add(new THREE.Vector3(dx * 0.3 * SQUARE_SIZE, 0, dz * 0.3 * SQUARE_SIZE)).project(camera);
      const x = rect.left + ((p.x + 1) / 2) * rect.width;
      const y = rect.top + ((1 - p.y) / 2) * rect.height;
      const hit = this.pick(x, y);
      if (hit && hit.file === square.file && hit.rank === square.rank) return { x, y };
    }
    return null;
  }

  /** Remove every piece (Play again). */
  clearBoard(): void {
    this.standPiecesUp();
    this.check = null;
    this.slides = [];
    this.highlights.clear();
    this.pieces.clear();
    this.pieceAt.clear();
  }

  private finishSlides(): void {
    for (const s of this.slides) s.obj.position.copy(s.to);
    this.slides = [];
  }

  /** Slides lift in an arc and land with a squash (plan duel-board-animations D10). */
  private updateSlides(now: number): void {
    this.slides = this.slides.filter((s) => {
      const t = Math.min(1, (now - s.start) / SLIDE_MS);
      s.obj.position.lerpVectors(s.from, s.to, t);
      s.obj.position.y += liftArc(t, s.knight);
      if (t >= 1) this.landings.push({ obj: s.obj, at: now });
      return t < 1;
    });
    this.landings = this.landings.filter((l) => {
      const ms = now - l.at;
      l.obj.scale.y = landSquash(ms);
      return ms < LAND_MS;
    });
    for (const t of this.topples) t.obj.rotation.z = topple(now - t.start, t.ms);
    const king = this.check && this.kingOf(this.check.color);
    if (king && this.check && !this.topples.some((t) => t.obj === king)) king.rotation.z = checkRock(now - this.check.since);
  }

  private kingOf(color: Color): THREE.Object3D | null {
    return this.pieces.children.find((h) => h.userData.pieceKey === `king_${color}`) ?? null;
  }

  /** The side in check (its king rocks), or null (plan duel-board-animations D10). */
  setCheck(color: Color | null, now = performance.now()): void {
    if ((this.check?.color ?? null) === color) return;
    const was = this.check && this.kingOf(this.check.color);
    if (was && !this.topples.some((t) => t.obj === was)) was.rotation.z = 0;
    this.check = color ? { color, since: now } : null;
  }

  /** `color`'s king was checkmated: it falls over and stays down (plan duel-board-animations D10). */
  toppleKing(color: Color, now = performance.now()): void {
    const king = this.kingOf(color);
    if (king) this.topples.push({ obj: king, start: now, ms: MATE_TOPPLE_MS });
  }

  /** The piece on `square` falls over in `ms` (a captured piece in the duel intro, D7). */
  tipPiece(square: Square, ms: number, now = performance.now()): void {
    const obj = this.pieceAt.get(squareKey(square));
    if (obj) this.topples.push({ obj, start: now, ms });
  }

  /** Stand every toppled piece back up (a new match or board). */
  private standPiecesUp(): void {
    for (const t of this.topples) t.obj.rotation.z = 0;
    this.topples = [];
    for (const l of this.landings) l.obj.scale.y = 1;
    this.landings = [];
  }

  /**
   * Sync meshes to entity states. `skip` hides the local player's body;
   * `dtMs` steps the bodies' animation (0: frozen; plan body-animation D9);
   * `now` times their dust (plan walk-dust D6).
   */
  sync(entities: EntityState[], skip?: NetId, dtMs = 0, now = performance.now()): void {
    // The outro keeps the last bodies where they were; the elimination moves them (D5).
    if (this.outro) return;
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
      let feel = this.feels.get(e.id);
      if (!feel) this.feels.set(e.id, (feel = new BodyFeel()));
      // The server's body pose, which the hitbox takes too (plan hitbox-pose D7);
      // the feel only finds the dust's footsteps and landings.
      feel.update(e.pos, e.yaw, e.on_ground, dtMs);
      applyBodyPose(mesh, bodyPose(e.pose));
      // Dust at its feet: each hop's touchdown and hard landings (plan walk-dust D6).
      if (feel.lastStep) this.effects.footstep(e.pos, feel.lastStep, now);
      if (feel.lastLanding !== null) this.effects.landing(e.pos, feel.lastLanding, now);
    }
    for (const [id, mesh] of this.meshes) {
      if (!seen.has(id)) {
        this.scene.remove(mesh);
        this.meshes.delete(id);
        this.feels.delete(id);
      }
    }
  }

  /** A ring of dust where the own player landed (plan walk-dust D6). */
  landing(feet: Vec3, fallSpeed: number, now = performance.now()): void {
    this.effects.landing(feet, fallSpeed, now);
  }

  /** A shot's tracer from `origin` along `dir` for `length`, in `weapon`'s look (plans gunfire-effects D8, bullet-effects D1, D2). */
  tracer(origin: Vec3, dir: Vec3, length: number, weapon: WeaponKind, now = performance.now()): void {
    this.effects.tracer(origin, dir, length, weapon, now);
  }

  /** The enemy's muzzle flash at its shot's origin (D5). */
  enemyFlash(origin: Vec3, dir: Vec3, weapon: WeaponKind, now = performance.now()): void {
    this.effects.flash({ type: "world", at: origin, dir }, weapon, now);
  }

  /** What a shot leaves where it ended, once its tracer gets there (plans gunfire-effects D9, bullet-effects D3–D7). */
  impact(at: Vec3, dir: Vec3, on: ImpactOn, weapon: WeaponKind, opts: ImpactOptions = {}, now = performance.now()): void {
    this.effects.impact(at, dir, on, weapon, now, opts);
  }

  /**
   * The weapon model for this duel: the placeholder box at once, replaced by
   * the gun model when it has loaded (#25; the SMG's since #24),
   * and a model that fails to load keeps the box.
   */
  setWeapon(kind: WeaponKind): void {
    this.weaponKind = kind;
    const box = weaponMesh(kind);
    this.muzzleLocal = gunMuzzle(box); // detached: local space is the weapon-group space (D1)
    this.weapon.clear().add(box);
    this.gunReload = null;
    const path = GUN_MODEL[kind];
    if (!path) return;
    let model = this.guns.get(kind);
    if (!model) {
      model = loadModel(path)
        .then((gltf) => ({ gun: fitGun(toonifyGun(gltf.scene, kind), kind), reload: rigReload(gltf.scene, gltf.animations) }))
        .catch((err) => {
          console.warn(`gun model ${path} failed to load, keeping the box`, err);
          return null;
        });
      this.guns.set(kind, model);
    }
    void model.then((loaded) => {
      if (loaded && this.weaponKind === kind) {
        loaded.reload?.(null); // the muzzle is measured at rest
        this.muzzleLocal = gunMuzzle(loaded.gun);
        this.weapon.clear().add(loaded.gun);
        this.gunReload = loaded.reload;
      }
    });
  }

  /**
   * A spent casing out of the own gun (plan bullet-effects D9, N3): from just
   * above and behind the muzzle, thrown right and up in camera space (±20 %),
   * turned into the world with the current camera.
   */
  casing(now = performance.now()): void {
    const m = this.muzzleCameraSpace(now);
    const at = CASING_TMP.at.set(m[0] - 0.05, m[1] + 0.02, m[2] + 0.12);
    this.camera.updateMatrixWorld();
    this.camera.localToWorld(at);
    const jitter = () => 0.8 + 0.4 * Math.random();
    const vel = CASING_TMP.vel.set(2.0 * jitter(), 1.5 * jitter(), 0).applyQuaternion(this.camera.getWorldQuaternion(CASING_TMP.turn));
    this.effects.casing([at.x, at.y, at.z], [vel.x, vel.y, vel.z], now);
  }

  /** The muzzle in camera space: where the weapon sits, plus the barrel end and the kick (plan muzzle D4). */
  muzzleCameraSpace(now = performance.now()): Vec3 {
    const kick = kickOffset(now - this.lastKick);
    return [
      WEAPON_POS.x + this.muzzleLocal[0],
      WEAPON_POS.y + this.muzzleLocal[1],
      WEAPON_POS.z + kick + this.muzzleLocal[2],
    ];
  }

  /** A duel (or practice) starts: the gun rises into view (plan duel-board-animations D9). */
  drawWeapon(now = performance.now()): void {
    this.drawStart = now;
  }

  /** The own weapon fired: kick it back. */
  kick(now = performance.now()): void {
    this.lastKick = now;
  }

  /** The own weapon fired: the cartoon flash rides its barrel end (plan gunfire-effects D5). */
  muzzleFlash(now = performance.now()): void {
    if (!this.weaponKind) return;
    this.effects.flash({ type: "attached", obj: this.weapon, local: this.muzzleLocal }, this.weaponKind, now);
  }

  /** `reloadProgress`: the own reload's progress (0..1), null when not reloading (plan reload-animation). */
  render(now = performance.now(), reloadProgress: number | null = null): void {
    this.updateIntro(now);
    this.updateSlides(now);
    this.updateOutro(now);
    // The kick first, so an attached flash sits on the kicked gun (D16).
    this.weapon.position.z = WEAPON_POS.z + kickOffset(now - this.lastKick);
    // The reload animation adds on top of the kick; written every frame so no
    // stale pose outlives a reload (plan reload-animation D3, D4).
    const pose = reloadPose(reloadProgress);
    // The draw and the own trait's swing add on top (plan duel-board-animations D8, D9).
    const draw = this.drawStart === null ? 0 : drawOffset(now - this.drawStart);
    if (draw === 0) this.drawStart = null;
    const sw = this.swing;
    this.weapon.position.y = WEAPON_POS.y + pose.y + draw - 0.06 * sw;
    this.weapon.position.z += 0.08 * sw;
    this.weapon.rotation.set(pose.pitch - 0.3 * sw, 0, pose.roll);
    // The gun's own parts (magazine, slide, pump, handle) follow its reload clip (plan reload-clips).
    this.gunReload?.(reloadProgress);
    this.effects.update(now, this.camera);
    // The opponent's body flashes white on a hit (plan bullet-effects D8); only on a change, or a body built since.
    const flashing = this.effects.bodyFlashing(now);
    for (const body of this.meshes.values()) {
      // Only bodies whose state differs (a body rebuilt mid-flash starts unflashed).
      if (body.userData.flashed === flashing) continue;
      flashMeshes(body, flashing, BODY_FLASH_WHITE);
      body.userData.flashed = flashing;
    }
    this.outline.render(this.scene, this.camera);
  }

  /** Use the chess set's board and one piece template per type/color. */
  private async loadChessSet(): Promise<void> {
    try {
      const gltf = await loadModel("chess-set.glb");

      const boardNode = gltf.scene.getObjectByName("board");
      if (boardNode) {
        // The model board is a plain slab and frame (squares are our tiles),
        // so its left/right orientation does not matter. It is
        // centred on the origin; scale it and sink it so its playing surface
        // sits at y = 0.
        const board = toonify(new THREE.Group().add(boardNode.clone()), this.theme.frame);
        boardFrameMaterial(this.theme); // the frame colour's material sits behind in depth (#21)
        board.scale.setScalar(PIECE_SCALE);
        board.updateMatrixWorld(true);
        board.position.y = -new THREE.Box3().setFromObject(board).max.y;
        // The model board is the frame under the tiles (D1).
        this.scene.add(board);
        this.frame = board;
      }

      const templates = new Map<PieceKey, THREE.Object3D>();
      gltf.scene.traverse((node) => {
        // Node names look like `piece_knight_white_01` / `piece_king_black`.
        const m = /^piece_([a-z]+)_(white|black)/.exec(node.name);
        if (!m) return;
        const key = `${m[1]}_${m[2]}` as PieceKey;
        if (templates.has(key)) return;
        // Toonified once per template; clones share the material (D10).
        templates.set(key, toonify(pieceTemplate(node), pieceColor(m[2] as Color, this.theme)));
      });
      this.pieceTemplates = templates;
      this.dropBodies(); // a duel body built from the placeholder is redrawn from the set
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

  /**
   * A duel starts (or is rejoined): the only body drawn is the opponent's,
   * as its piece (plan: duel-view.md, D1). Bodies of an earlier duel go.
   */
  setDuelOpponent(piece: Piece): void {
    this.opponent = piece;
    this.dropBodies();
  }

  private dropBodies(): void {
    for (const mesh of this.meshes.values()) this.scene.remove(mesh);
    this.meshes.clear();
    this.feels.clear();
  }

  private meshFor(_e: EntityState): THREE.Object3D {
    const { kind, color } = this.opponent;
    const body = duelBody(this.pieceTemplates?.get(`${kind}_${color}`) ?? null, kind, color, this.theme);
    // In the pose group: the hitbox leans, hops and squashes with the piece
    // (plan hitbox-pose D7).
    if (SHOW_HITBOXES) (body.userData.pose as THREE.Object3D).add(hitboxLines(kind));
    return body;
  }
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

/** The wireframe of `kind`'s hitbox (the `?hitboxes` debug view). */
function hitboxLines(kind: PieceKind): THREE.LineSegments {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(hitboxOutline(hitboxFor(kind)), 3));
  const lines = new THREE.LineSegments(geometry, new THREE.LineBasicMaterial({ color: 0xff00ff, depthTest: false }));
  lines.renderOrder = 999;
  return lines;
}
