# 3D IFC Viewer

| Done | Task                                                         |
| :--: | ------------------------------------------------------------ |
| [x]  | Add `three-d` and required `web-sys` features                |
| [x]  | Spike a WebGL2 canvas overlay over GPUI                      |
| [x]  | Port renderer, scene, environment, upload, and state modules |
| [x]  | Adapt orbit controls to raw DOM listeners                    |
| [x]  | Add GLB URL and byte-fetch helpers                           |
| [x]  | Add the `ModelViewer` GPUI host entity                       |
| [x]  | Render the newest version in the Model tile                  |
| [x]  | Add loading, empty, error, and no-geometry states            |
| [ ]  | Sync overlay bounds, opacity, and visibility each frame      |
| [ ]  | Hide overlay for nested modals and tile drags                |
| [ ]  | Persist camera state per project                             |
| [ ]  | Add reset view                                               |
| [ ]  | Remove canvas and listeners when the modal closes            |
| [ ]  | Update `GUIDE.md`, `README.md`, and `AGENTS.md`              |
| [ ]  | Run `just validate` and a manual browser smoke test          |

## Follow-ups

| Done | Task                                                           |
| :--: | -------------------------------------------------------------- |
| [ ]  | Select the rendered version from the Versions card             |
| [ ]  | Object info panel and metadata picking                         |
| [ ]  | Viewer settings (sky mode, FOV, highlight colors)              |
| [ ]  | Offscreen render to a GPUI `RenderImage` if overlays demand it |
