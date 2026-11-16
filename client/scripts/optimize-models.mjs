// Build the shipped models in public/models/ from assets-src/: strip textures
// (the game draws flat toon colours), then compress with meshopt.
// Usage: npm run optimize:models
import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname } from "node:path";

/** source in assets-src/ -> shipped path in public/models/ */
const MODELS = {
  "chess-set.glb": "chess-set.glb",
  "low-poly_g17.glb": "guns/pistol.glb",
  "low-poly_stevens_model_520a.glb": "guns/shotgun.glb",
  "low-poly_famas_f1.glb": "guns/assault_rifle.glb",
  "low-poly_bren_gun.glb": "guns/heavy.glb",
  "arena-placeholder.glb": "arenas/placeholder.glb",
};

const tmp = "assets-src/.untextured.glb";
for (const [source, shipped] of Object.entries(MODELS)) {
  const out = `public/models/${shipped}`;
  mkdirSync(dirname(out), { recursive: true });
  execFileSync("node", ["scripts/strip-textures.mjs", `assets-src/${source}`, tmp], { stdio: "inherit" });
  execFileSync(
    "npx",
    [
      "gltf-transform", "optimize", tmp, out,
      "--compress", "meshopt",
      "--simplify", "false", "--join", "false", "--flatten", "false", "--instance", "false", "--palette", "false",
    ],
    { stdio: "inherit" },
  );
}
