import { afterEach, describe, expect, test, vi } from "vitest";
import * as THREE from "three";
import { loadArenaModel } from "./arenaModel";
import { themeById } from "./theme";

const CRYPT = themeById("crypt");
import { toonMaterial } from "./toon";

/** A loaded glTF stand-in: one wall mesh. */
function gltf() {
  const scene = new THREE.Group();
  scene.add(new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshStandardMaterial({ name: "wall" })));
  return { scene };
}

describe("loadArenaModel (plan arena-model D9)", () => {
  afterEach(() => vi.restoreAllMocks());

  test("loads arenas/<name>.glb and builds the toon model", async () => {
    const load = vi.fn(async () => gltf());
    const model = await loadArenaModel("placeholder", CRYPT, load, () => true);
    expect(load).toHaveBeenCalledWith("arenas/placeholder.glb");
    expect((model!.children[0] as THREE.Mesh).material).toBe(toonMaterial(CRYPT.world.wall));
  });

  test("the model is built in the theme it is given (plan board-themes D18)", async () => {
    const green = themeById("green");
    const model = await loadArenaModel("placeholder", green, async () => gltf(), () => true);
    expect((model!.children[0] as THREE.Mesh).material).toBe(toonMaterial(green.world.wall));
  });

  test("a failed load gives null and one warning (the blockout stays)", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const model = await loadArenaModel("placeholder", CRYPT, () => Promise.reject(new Error("404")), () => true);
    expect(model).toBeNull();
    expect(warn).toHaveBeenCalledTimes(1);
  });

  test("a model that fails to build gives null and a warning, never a rejection", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const broken = { get scene(): THREE.Object3D { throw new Error("bad model"); } };
    expect(await loadArenaModel("placeholder", CRYPT, async () => broken, () => true)).toBeNull();
    expect(warn).toHaveBeenCalledTimes(1);
  });

  test("a model arriving after the arena changed is discarded", async () => {
    let current = true;
    const pending = loadArenaModel("placeholder", CRYPT, async () => gltf(), () => current);
    current = false;
    expect(await pending).toBeNull();
  });

  test("an unsafe name never loads", async () => {
    const load = vi.fn(async () => gltf());
    expect(await loadArenaModel("../x", CRYPT, load, () => true)).toBeNull();
    expect(load).not.toHaveBeenCalled();
  });
});
