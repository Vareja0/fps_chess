// The hitbox table (plan tighter-hitboxes): each chess piece's silhouette as
// the duel draws it, measured per 0.1 m band and merged into elliptical
// segments for `shared/hitboxes.json` (and its client copy). Pure; the CLI is
// `measure-hitboxes.mjs`.

/** Body height the duel scales pieces to (`shared::arena::BODY_HEIGHT`). */
export const HEIGHT = 1.8;
/** Bands per body, feet first (0.1 m each). */
export const BANDS = 18;
/** Largest spread of radii inside one segment, per axis (D4). */
export const MERGE_SPREAD = 0.02;

const bandTop = (k) => Number(((k * HEIGHT) / BANDS).toFixed(2));

/**
 * Merge bands (feet first, `{ rx, rz }` each, 0.1 m tall) into segments: a
 * band joins the current run while the run's radii stay within
 * `MERGE_SPREAD` on each axis; a segment takes the largest radii it covers.
 */
export function mergeBands(bands) {
  const segs = [];
  let run = null;
  bands.forEach((b, k) => {
    const fits =
      run &&
      Math.max(run.maxX, b.rx) - Math.min(run.minX, b.rx) <= MERGE_SPREAD + 1e-9 &&
      Math.max(run.maxZ, b.rz) - Math.min(run.minZ, b.rz) <= MERGE_SPREAD + 1e-9;
    if (fits) {
      run.end = k + 1;
      run.maxX = Math.max(run.maxX, b.rx);
      run.minX = Math.min(run.minX, b.rx);
      run.maxZ = Math.max(run.maxZ, b.rz);
      run.minZ = Math.min(run.minZ, b.rz);
    } else {
      run = { start: k, end: k + 1, maxX: b.rx, minX: b.rx, maxZ: b.rz, minZ: b.rz };
      segs.push(run);
    }
  });
  return segs.map((r) => ({ bottom: bandTop(r.start), top: bandTop(r.end), rx: r.maxX, rz: r.maxZ }));
}

/** Model-board square size in the chess set (`MODEL_SQUARE_SIZE`, scene.ts). */
const MODEL_SQUARE_SIZE = 0.0578880906;
const squareCenter = (v) => (Math.floor(v / MODEL_SQUARE_SIZE) + 0.5) * MODEL_SQUARE_SIZE;
/** Radii round up to the centimetre (never under the model). */
export const roundUp = (v) => Math.ceil(v * 100 - 1e-6) / 100;

const apply = (m, p) => [0, 1, 2].map((i) => m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i]);

/** The part of polygon `poly` (points `[x, y, z]`) on the `keep` side of height `y`. */
function clipY(poly, y, keep) {
  const out = [];
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const ina = keep(a[1] - y);
    const inb = keep(b[1] - y);
    if (ina) out.push(a);
    if (ina !== inb) {
      const t = (y - a[1]) / (b[1] - a[1]);
      out.push([a[0] + t * (b[0] - a[0]), y, a[2] + t * (b[2] - a[2])]);
    }
  }
  return out;
}

/**
 * Each piece kind's silhouette in `color` (the first `piece_<kind>_<color>`
 * node), as the duel draws it: centred on its model-board square, feet at 0,
 * scaled to `HEIGHT`. Per 0.1 m band (feet first): `rx`/`rz`, the largest
 * half-width along x (the body's right) and z (its facing axis), rounded up
 * to 0.01 m, and the signed extents `minX`/`maxX`/`minZ`/`maxZ`. Triangles
 * are clipped to each band, so a band crossed by a long triangle is measured
 * too.
 */
export function measureBands(doc, color = "white") {
  const out = {};
  for (const node of doc.getRoot().listNodes()) {
    const kind = new RegExp(`^piece_([a-z]+)_${color}`).exec(node.getName())?.[1];
    if (!kind || out[kind]) continue;
    const world = node.getWorldMatrix();
    const local = node.getTranslation();
    if (Math.abs(world[12] - local[0]) > 1e-9 || Math.abs(world[14] - local[2]) > 1e-9) {
      throw new Error(`${node.getName()}: a transformed parent; the duel draws it from its local position`);
    }
    const [cx, cz] = [squareCenter(local[0]), squareCenter(local[2])];
    const tris = [];
    node.traverse((n) => {
      const mesh = n.getMesh();
      if (!mesh) return;
      const m = n.getWorldMatrix();
      for (const prim of mesh.listPrimitives()) {
        if (prim.getMode() !== 4) throw new Error(`${node.getName()}: not triangles`);
        const pos = prim.getAttribute("POSITION");
        const pts = [];
        for (let i = 0; i < pos.getCount(); i++) pts.push(apply(m, pos.getElement(i, [])));
        const idx = prim.getIndices();
        const at = (i) => (idx ? idx.getScalar(i) : i);
        const count = idx ? idx.getCount() : pos.getCount();
        for (let i = 0; i + 2 < count; i += 3) tris.push([pts[at(i)], pts[at(i + 1)], pts[at(i + 2)]]);
      }
    });
    let lo = Infinity;
    let hi = -Infinity;
    for (const t of tris) for (const p of t) [lo, hi] = [Math.min(lo, p[1]), Math.max(hi, p[1])];
    const scale = HEIGHT / (hi - lo);
    const bands = Array.from({ length: BANDS }, () => ({ minX: 0, maxX: 0, minZ: 0, maxZ: 0, hit: false }));
    for (const t of tris) {
      const scaled = t.map((p) => [(p[0] - cx) * scale, (p[1] - lo) * scale, (p[2] - cz) * scale]);
      const [ylo, yhi] = [Math.min(...scaled.map((p) => p[1])), Math.max(...scaled.map((p) => p[1]))];
      const first = Math.max(0, Math.floor((ylo / HEIGHT) * BANDS));
      const last = Math.min(BANDS - 1, Math.floor((yhi / HEIGHT) * BANDS));
      for (let k = first; k <= last; k++) {
        const [y0, y1] = [(k * HEIGHT) / BANDS, ((k + 1) * HEIGHT) / BANDS];
        const poly = clipY(clipY(scaled, y0, (d) => d >= 0), y1, (d) => d <= 0);
        const b = bands[k];
        for (const [x, , z] of poly) {
          if (!b.hit) Object.assign(b, { minX: x, maxX: x, minZ: z, maxZ: z, hit: true });
          b.minX = Math.min(b.minX, x);
          b.maxX = Math.max(b.maxX, x);
          b.minZ = Math.min(b.minZ, z);
          b.maxZ = Math.max(b.maxZ, z);
        }
      }
    }
    out[kind] = bands.map(({ minX, maxX, minZ, maxZ }) => ({
      rx: roundUp(Math.max(-minX, maxX)),
      rz: roundUp(Math.max(-minZ, maxZ)),
      minX,
      maxX,
      minZ,
      maxZ,
    }));
  }
  return out;
}

/** Piece kinds in `shared::chess::PieceKind` order: the JSON's key order. */
export const KINDS = ["pawn", "knight", "bishop", "rook", "queen", "king"];

/**
 * The hitbox table: per kind, the merged segments of the larger of the two
 * colours' radii in each band (one hitbox fits both sides' models).
 */
export function hitboxTable(white, black) {
  const table = {};
  for (const kind of KINDS) {
    const bands = white[kind].map((w, k) => ({
      rx: Math.max(w.rx, black[kind][k].rx),
      rz: Math.max(w.rz, black[kind][k].rz),
    }));
    table[kind] = mergeBands(bands);
  }
  return table;
}

/** `table` as written to the JSON files: 2-space indent, trailing newline. */
export function hitboxJson(table) {
  return `${JSON.stringify(table, null, 2)}\n`;
}
