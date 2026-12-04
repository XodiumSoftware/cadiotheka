- [x] Phase 0 — Spike (must pass before any real work)
      Verify GPUI web (gpui-pre 0.3.15) can: (a) do async fetch/gloo-net-equivalent network calls, (b) read/write localStorage, (c) host or layer a WebGL2 <canvas> for the viewer, (d) register fonts. If the viewer can’t work, stop and decide.
      Scaffold a throwaway GPUI binary in the workspace targeting wasm32 with Trunk, matching xodium’s Cargo.toml/Trunk.toml/index.html pattern.

      Outcome: the app renders and scrolls in the browser with fonts, hover easing, tooltips, and
      the self-scrolling wheel all working. The spike binary was removed once its findings were
      folded into `frontend-new`. (a) and (b) follow the xodium precedent; (d) is proven. (c) is
      still unproven and is the one open risk — `three-d` wants to own its canvas and animation
      loop, while gpui-web also owns the surface, so the viewer will likely have to live in a
      DOM canvas layered beneath GPUI rather than be painted by it. Decide before Phase 5.

      Pitfall worth remembering: render must be pure. Any `cx.new`, `cx.set_global`, or
      `Entity::update` reachable from `render` re-borrows the `App` that `run_embedded` holds for
      the whole launch callback, which panics. Do setup in constructors or event handlers.

- [ ] Phase 1 — Skeleton
      Port the module tree into GPUI conventions (no mod.rs; declare in main.rs, mirroring xodium).
      App root view: header, projects band, footer, modal host. Static rendering only, no data.
      Build a theme.rs colour/shape token table lifted from the Tailwind config + DaisyUI theme; port the 24 icons from view! SVG widgets to Svg::data functions (mostly mechanical — xodium pattern).

      Done: module tree, root view with self-scrolling page, tooltip overlay, header band, footer
      band, theme colours, and 42 icon functions. The projects band is still an empty `div`.
      Remaining: `data/project.rs`, `format/`, `engines/`, `ui/pagination`, `ui/overflow_row`, a real
      `hero` + static project grid, and theme shape/space/type tokens only as the grid consumes them.
      Icons render as-is; `mail` and `passkey` are the two unported icons and belong to Phase 3 UI.

- [ ] Phase 2 — Data + reactivity replacement
      Replace contexts/ (Signals/Effects) with GPUI entity state (App model + Context<Self> notifications, or a single Global store). Map each context: accounts, projects, search, modals, current user, toast, metadata.
      Port data/ (API models + fetchers) with GPUI’s async runtime instead of wasm-bindgen-futures.
      Wire the project grid: pagination, search/sort (engines/) — these are pure logic and port cleanly.

    ### Remaining port order

    | Step | Piece                                  | Status                                                  |
    | ---- | -------------------------------------- | ------------------------------------------------------- |
    | 1    | `corner_frame`                         | done                                                    |
    | 2    | `engines/{query,filter,suggestions}`   | todo — pure Rust, no GPUI coupling                      |
    | 3    | `project_card`                         | todo — needs corner_frame + `shared::projects::Project` |
    | 4    | `layout/projects`                      | todo — pagination + grid + keyboard nav                 |
    | 5    | `project_api` fetch                    | todo — web_sys::fetch → populate the grid               |
    | 6    | `pagination`, `overflow_row`, `toggle` | todo — layout helpers the grid consumes                 |
    | 7    | auth/modals/toast                      | todo — needs state + backend auth                       |

    Note: `hero()` in `frontend-new` is still an empty `div`; the project data types already live in `shared`, so there is no data-model port, only the fetcher.

- [ ] Phase 3 — Interactions
      Project card hover/click, header search overlay with keyboard nav, modals (base shell + login/profile/add-project/project/viewer-settings), toasts, toggles, overflow row.
      Keyboard shortcuts (Alt+N etc.) via GPUI key bindings.

- [ ] Phase 4 — The hard parts
      Markdown view/editor: pulldown-cmark+ammonia produce HTML — you either render plain styled text, or build inline styling in GPUI. The editor’s text input is a substantial rewrite.
      3D viewer per Phase 0 outcome.
      Auth flows (OAuth redirects, WebAuthn) — keep the browser JS glue; only the UI shells move.

- [ ] Phase 5 — Cutover
      Swap frontend/ from Leptos to GPUI, update Trunk.toml, index.html, CI workflows, justfile, and docs (AGENTS.md, README.md, GUIDE.md).
      Update the xodium↔cadiotheka relationship docs so the shared conventions stay accurate.
