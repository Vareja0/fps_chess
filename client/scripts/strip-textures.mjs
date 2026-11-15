// Copy the chess set without any texture (plan: docs/plans/cartoon-look.md, D8).
// The client draws it in flat toon colours, so textures would only cost bytes.
// Usage: node scripts/strip-textures.mjs <in.glb> <out.glb>
import { NodeIO } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";

const [input, output] = process.argv.slice(2);
if (!input || !output) {
  console.error("usage: strip-textures.mjs <in.glb> <out.glb>");
  process.exit(1);
}
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS);
const doc = await io.read(input);
const textures = doc.getRoot().listTextures();
// dispose() also detaches each texture from every material slot.
for (const texture of textures) texture.dispose();
await io.write(output, doc);
console.log(`stripped ${textures.length} textures: ${input} -> ${output}`);
