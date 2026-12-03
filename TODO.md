- [ ] Phase 0 — Spike (must pass before any real work)
Verify GPUI web (gpui-pre 0.3.15) can: (a) do async fetch/gloo-net-equivalent network calls, (b) read/write localStorage, (c) host or layer a WebGL2 <canvas> for the viewer, (d) register fonts. If the viewer can’t work, stop and decide.
Scaffold a throwaway GPUI binary in the workspace targeting wasm32 with Trunk, matching xodium’s Cargo.toml/Trunk.toml/index.html pattern.

- [ ] Phase 1 — Skeleton
Port the module tree into GPUI conventions (no mod.rs; declare in main.rs, mirroring xodium).
App root view: header, projects band, footer, modal host. Static rendering only, no data.
Build a theme.rs colour/shape token table lifted from the Tailwind config + DaisyUI theme; port the 24 icons from view! SVG widgets to Svg::data functions (mostly mechanical — xodium pattern).

- [ ] Phase 2 — Data + reactivity replacement
Replace contexts/ (Signals/Effects) with GPUI entity state (App model + Context<Self> notifications, or a single Global store). Map each context: accounts, projects, search, modals, current user, toast, metadata.
Port data/ (API models + fetchers) with GPUI’s async runtime instead of wasm-bindgen-futures.
Wire the project grid: pagination, search/sort (engines/) — these are pure logic and port cleanly.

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
