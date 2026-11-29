# Plan: reload clips for every gun

Builds on [reload-animation](reload-animation.md) (the whole-gun dip, stretched to the reload time) and the guns
made by `client/assets-src/kit-clean/build_guns.py`.

## Goal

Each gun's own parts move through a believable reload while the whole gun dips: magazines drop out and a fresh one
goes in, slides, pumps and handles rack. First person only; the opponent's gun is not drawn.

## Decisions

| # | Decision |
|---|---|
| D1 | **Authored in Blender, shipped in the gun's .glb**: `build_guns.py` keys the moving parts and exports one clip per gun (scene range, frames 0..100 at 100 fps = one second). |
| D2 | **Progress, not time**: the client samples the clip at the reload's progress (0..1, the same value as the dip), so one clip stretches to every weapon's reload time and stays in step with the server's reload; no mixer clock. |
| D3 | **Rest at both ends**: every clip starts and ends at the rest pose; no reload (null progress) shows the rest pose, so a cancelled or finished reload never leaves a part out. |
| D4 | **On top of a lighter dip**: the whole-gun dip (`reloadPose`) is cut to 5 cm, 0.15 rad of roll and 0.1 rad of pitch (was 12 cm, 0.5 and 0.25) and loses its 2 cm magazine bump, so the tilt no longer hides the clip's parts; the clip moves parts inside the gun. |
| D5 | **Moving parts**: a part that hides (a magazine thrown away, a shell loaded) scales to zero about its own centre; parts that ride on another (a base plate, the slide's sights) are its children. |

Per gun (progress):

- Pistol: magazine out 0.10–0.30, fresh one in 0.40–0.56; slide racked 0.64–0.75.
- Shotgun: four shells up into the loading port and forward into the tube, 0.12–0.72; pump racked 0.78–0.91.
- SMG: cocking handle back and locked 0.05–0.16; magazine swap 0.22–0.66; handle slapped forward 0.74–0.80.
- Assault rifle: magazine swap behind the grip 0.12–0.62; charging handle racked 0.70–0.83.
- LMG: top magazine lifted off 0.10–0.32, fresh one seated 0.45–0.62; cocking handle racked 0.70–0.86.

## Expected behaviours (tests)

- R1 `rigReload`: the clip follows the progress whatever the reload's length (mid-clip pose at 0.5, a quarter at 0.25).
- R2: null progress, 1 and anything past 1 show the rest pose.
- R3: a model without a clip has no rig (only the dip).
- R4 (shipped models): each gun's .glb has exactly one clip, keyed from 0 to 1 s, every channel starting and ending at
  its node's rest value (within meshopt's key quantization, ~0.1 mm).

## Affected files

- `client/assets-src/kit-clean/build_guns.py` (the moving parts and their keys), `kit_lib.py` (export with animations).
- `client/src/render/guns.ts` (`rigReload`), `client/src/render/scene.ts` (rig on load, pose every frame).
- `client/src/render/guns.test.ts` (R1–R3), `client/scripts/models.test.ts` (R4).
