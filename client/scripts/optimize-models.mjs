// Build the shipped models in public/models/ from assets-src/: strip textures
// (the game draws flat toon colours), then compress with meshopt.
// Usage: npm run optimize:models
import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync } from "node:fs";
import { dirname } from "node:path";

/** source in assets-src/ -> shipped path in public/models/ */
const MODELS = {
  "chess-set.glb": "chess-set.glb",
  "Pistola_Limpo.glb": "guns/pistol.glb",
  "Escopeta_Limpo.glb": "guns/shotgun.glb",
  "Submetralhadora_Limpo.glb": "guns/smg.glb",
  "Fuzil_Limpo.glb": "guns/assault_rifle.glb",
  "Metralhadora_Limpo.glb": "guns/heavy.glb",
  "arena-placeholder.glb": "arenas/placeholder.glb",
};

// Kit arenas (plan crypt-arena D4): compose each layout into an ignored temp
// source (and its collision boxes into shared/arenas/: every layout, the
// server's tests use the retired ones too), then ship only the arena pool's
// models below (plan render-performance D5).
const POOL = JSON.parse(readFileSync("assets-src/arenas/pool.json", "utf8"));
for (const file of readdirSync("assets-src/arenas").filter((f) => f.endsWith(".layout.json"))) {
  const name = file.replace(".layout.json", "");
  execFileSync(
    "node",
    ["scripts/compose-arena.mjs", `assets-src/arenas/${file}`, `assets-src/.arena-${name}.glb`, `../shared/arenas/${name}.json`],
    { stdio: "inherit" },
  );
  if (POOL.includes(name)) MODELS[`.arena-${name}.glb`] = `arenas/${name}.glb`;
}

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
