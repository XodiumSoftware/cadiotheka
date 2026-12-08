# Cadiotheka — GPUI frontend port

Porting `frontend/` (Leptos) to GPUI in `frontend-new/`. Subphases are sized so each one
is a single sitting of work with an obvious "done" check. A subphase is ticked only when
its check passes.

## Phase 0 — Spike

- [x] **0.1 Proven platform** — the app renders, scrolls, animates tooltips, and registers
      fonts under gpui-web in the browser. The throwaway spike binary was deleted once its
      findings were folded into `frontend-new`.
- [ ] **0.2 WebGL2 viewer** — the one open risk. `three-d` owns a canvas and a frame loop,
      while gpui-web owns the surface, so the viewer probably has to live in a DOM canvas
      layered beneath GPUI rather than be painted by it. **Check:** a spinning GLB renders
      inside a GPUI window. Decide before 5.1 — this may change the project modal's shape.
- [ ] **0.3 Fetch + storage** — `web_sys::fetch` and `localStorage` from inside a GPUI
      entity, without assuming the xodium precedent holds. **Check:** a hardcoded request
      fills a `Vec` and repaints.

> Rule learned in 0.1: **render must be pure.** Any `cx.new`, `cx.set_global`, or
> `Entity::update` reachable from `render` re-borrows the `App` that `run_embedded` holds
> for the whole launch callback, and panics. Do setup in constructors or event handlers.

## Phase 1 — Skeleton

- [x] **1.1 Module tree** — `main.rs` declares the whole tree inline, no `mod.rs`.
- [x] **1.2 Root view** — self-scrolling page column and tooltip overlay in `app.rs`.
- [x] **1.3 Chrome bands** — `header` and `footer` render; `hero` is still an empty `div`.
- [x] **1.4 Theme colours** — `BASE`/`RULE`/`PRIMARY`/`SECONDARY`/`TERTIARY`/`BLACK`.
- [x] **1.5 Icons** — 42 functions across 6 files. `mail` and `passkey` are unported
      (needed by 3.8); `google_mark` and `cadiotheka` are accepted as-is.
- [x] **1.6 `data/project.rs`** — serde type standing in for `shared::projects::Project`.
      Including the JSON-string column encoding the backend uses for `tags`,
      `favorites`, and `collaborator_ids`. Tests cover decoding a real row and
      round-tripping it back to the same wire shape. Importing `shared` directly
      would drag `worker` into wasm, hence the local copy.
- [x] **1.7 `format/`** — `format_number`, `format_number_full`, `format_time_ago`,
      `format_time_full`, plus `parse_rfc3339` used by `Project::timestamp_parsed`.
      `thousands` and `human_format` were not ported: both wrap a few lines of
      arithmetic. `timeago` and `time` were kept. Tests cover compact numbers,
      thousands separation, every age unit, and timestamp parsing.
- [x] **1.8 `pagination_pages`** — the pure page-list function with its eight existing tests,
      ported into `ui/pagination.rs`. The rendering half lands in 3.3.
- [x] **1.9 `engines/{query,filter,suggestions}`** — copied with their tests. `filter` and
      `suggestions` were adjusted only for crate paths and visibility; `query` is verbatim.
      The `suggestions` engine was later removed in 3.5 (autocomplete dropped).
- [x] **1.10 `ui/overflow_row`** — badge row collapsing into a `+N` label with the hidden
      names in a tooltip. Badge text colour follows the tag background via
      `theme::contrasting`.
- [x] **1.11 Static project grid** — `hero` renders a wrapping flex grid of
      `project_card`s built on `corner_frame`, from a hardcoded sample slice.
      Columns follow from `CARD_MIN_WIDTH`, so no separate breakpoint logic is needed.
- [x] **1.12 Gate** — clippy reports dead code only (kept on purpose), `cargo fmt` is clean,
      `cargo machete` lists only the four Phase 0 leftovers, and all 51 tests pass:
      35 engines and wire types, 8 formatting, 8 pagination. Seen in the browser at
      1264px wide, three cards across. **Phase 1 is complete.**

      The card was refined by eye after first render: transparent surface, `SECONDARY`
      border that turns `PRIMARY` on hover, inset corner glyphs, and 24px body padding.

## Phase 2 — Data + reactivity

Replaces `contexts/` (ten files) and `data/` with GPUI entity state and real fetches.

- [x] **2.1 Store shape** — settled on **one entity per slice**, held by `Store` in `store.rs`.
      A single store would put every concern behind one notification edge, so a
      keystroke in search would repaint the whole grid; GPUI offers no finer-grained
      subscription than the entity itself.

      Slices: `Projects`, `CurrentUser`, `Search`, `Modals`, `Toasts`. Two deliberate
      exceptions: tags get **no** entity (hardcoded enum, no setter, stays a plain
      function), and the four Leptos modal flags collapse into one `Modal` enum so
      "at most one open" is a type invariant rather than convention.

      Slices do not reference each other; a caller needing two takes both.

- [x] **2.2 `projects`** — list, loading flag, and last error, with `set`,
      `begin_loading`, `finish`, and `replace` (in-place update that keeps position).
- [x] **2.3 `accounts`** — `data/account.rs` mirrors `AccountData`, including the
      `i32` verified column and the RFC 3339 timestamp. Decode and round-trip tests.
      The `accounts` _slice_ waits until a view needs the full list; author names
      already ride on each project row.
- [x] **2.5 `search`** — raw query text with `set`/`clear`/`is_empty`. Parsing stays in
      `engines::query`, so this slice holds no logic.
- [x] **2.6 `project_api` fetch** — `fetch_projects` builds the listing request, reads
      `X-Total-Count`, and parses the page. Runs through `cx.spawn`, so the task dies
      with the view. **Check:** the grid renders live backend data.
- [x] **2.7 Real grid** — search, sort, and paging now drive the request rather than a
      local slice. `App::listing` holds the page and ordering, `query()` builds the
      parameters from that and `Store::search`, and changing the query refetches from
      page 0. `Projects` records `total`, which the band shows beneath the grid.
      `set_search` / `set_sort` / `set_page` are the entry points 3.3 and 3.5 will call.
- [x] **2.8 Favorites** — `toggle_favorite` posts with credentials and replaces the row
      in place. The heart becomes clickable only when `current_user` reports a session;
      otherwise it stays a read-only metric, matching the Leptos card. Failures log to
      the console rather than surfacing a toast (2.10).
- [x] **2.9 `current_user`** — the account plus a loading flag, with session outcomes
      recorded through `begin_loading` and `finish_loading`.

      Also added ahead of their phase: `Modals` and `Toasts` slices, since `Store`
      composes all five. **11 slice and wire-type tests pass.**

- [x] **2.10 Loading + error states** — the band distinguishes four states: a load in
      flight on first visit, an empty catalogue, a populated grid with its total, and a
      failure with a Retry button that refetches through `load_projects`. Failures from
      the favourite toggle still only log to the console; surfacing them needs the toast
      view, which lands with 3.7.

## Phase 3 — Interactions

- [x] **3.1 Card interaction** — split into three slices; each ticked on its own check.
    - [x] **3.1.a Card click** — the card body opens its detail and the author name opens the
          profile, each routed through `App::open_card` / `App::open_author`. The author's
          click stops propagation so it does not also open the project. Both currently call
          `cx.open_url("")` as a placeholder; the modal calls replace them once 3.6 gives a
          host to render into.
    - [x] **3.1.b Keyboard activation** — Enter on a focused card activates it like a click by
          routing through `App::open_card`; Space is deliberately unbound so it falls through
          to a nested control. Handled in `handle_grid_keys` alongside the arrow navigation.
          **Check:** Enter on a focused card opens it; Space does not.
    - [x] **3.1.c Wire it up** — `App::open_card` opens `Modal::Project` and `App::open_author`
          opens `Modal::Profile` (in its loading state) through `store.modals`; a `modal_host`
          in the root view paints the active variant, and Escape closes it first. The modal
          bodies are placeholders — the real detail and profile views land with 3.8/3.9.
          **Check:** clicking a card opens the project modal, an author opens the profile modal,
          and neither navigates away.
- [x] **3.2 Grid keyboard nav** — hovering a card focuses it; arrows move focus along
      and between rows by the live column count, and Home/End jump to the ends. Focus
      clamps to the page and the eased scroll follows it. A centred hint above the grid
      names the arrows. Card _click_ is still 3.1.
- [x] **3.3 Pagination control** — `pagination_bar` in `ui/pagination.rs` draws the
      chevrons and page buttons over the pure page list from 1.8, with ellipsis gaps,
      a filled current page, and dimmed ends. `App::set_page` refetches on click, and
      the bar hides itself below two pages. `PAGE_SIZE` lives in `hero.rs` and is shared
      with the request, so the page count and the `limit` always agree. The eight page
      tests still pass.
- [x] **3.5 Search overlay** — the inline header search field expands from the button, Esc
      or click-away collapses it, the query persists, and typing filters the grid as it is
      typed (BUG-1). Autocomplete **suggestions are intentionally dropped**: the
      `engines/suggestions` module was removed, so there is no dropdown to build.
- [x] **3.6 Modal shell** — `ui/modal.rs` provides the base `Modal` builder: a full-window
      scrim, a centred box with a square `CornerFrame` and a `PRIMARY` border, a backdrop
      click that closes, and content that stops propagation so clicks inside do not dismiss.
      Deferred to the concrete modals: `Esc`-to-close, focus trapping, and scroll locking,
      none of which the native `<dialog>` gave for free here. The host in the root view that
      reads `store.modals` and paints the active one lands with 3.1.c.
- [x] **3.7 Toast** — a top-centre banner that fades in and auto-hides after
      `TOAST_DURATION`. `App::show_toast` shows it and schedules the hide; the overlay sits
      above the modal host, so a notice raised from inside a modal stays visible. Sign-in
      failures surface through it. Click-to-dismiss is not wired, since the banner is
      pointer-transparent like the original.
- [ ] **3.8 Account modals** — split into two slices; each ticked on its own check.
    - [x] **3.8.a Login** — the provider buttons (GitHub, Google, Passkey) with their icons,
          right-aligned `Alt+1`–`Alt+3` keycaps, and hover borders. Each starts its flow on click
          and on its shortcut: GitHub and Google go through the OAuth handoff in `auth_api`, and
          Passkey runs the WebAuthn assertion. **Check:** each provider starts its sign-in flow.
    - [ ] **3.8.b Profile** — avatar (image or letter placeholder), display name, role badge,
          email, joined date, and bio, opened from an author name. Remaining: bio editing and
          linked-provider/passkey management, which need the current-user session. **Check:**
          clicking an author shows their profile.
- [ ] **3.9 Project modals** — split into two slices; each ticked on its own check.
    - [ ] **3.9.a Project detail** — tags, authors, and stats in the modal, opened from a card.
          **Check:** clicking a card shows its detail.
    - [x] **3.9.b Add project** — creating a project no longer asks for a title: the account
          menu's `New project` row makes a draft and opens it, since a draft is just an id the
          backend assigns. **Check:** the row creates a project and opens its detail.

## Phase 4 — The hard parts

- [x] **4.1 Markdown reading** — obsolete: projects carry no description, so there is no
      Markdown to render. Titles are plain strings.
- [x] **4.2 Markdown editor** — obsolete alongside 4.1: no field stores Markdown, so there
      is nothing to edit. Plain inputs cover every remaining form.
- [ ] **4.3 Viewer settings** — `viewer_settings` shell, deferred until 0.2 resolves.
- [ ] **4.4 3D viewer** — mount per 0.2's outcome.
- [ ] **4.5 Auth glue** — OAuth redirects and WebAuthn stay in browser JS; only the UI moves.

## Phase 5 — Cutover

- [x] **5.1 Promote** — the GPUI app now sits in `frontend` as crate `frontend`, and the
      Leptos app is gone.
- [x] **5.2 Build config** — Trunk serves on 8080 like the justfile, `_headers` now lands in
      `dist/` with GitHub avatars allowed, and the justfile drops the frontend's native lint
      (its `.cargo/config.toml` pins wasm) and only compiles the wasm tests. `just validate`
      passes again: the unused API surface it tripped over is allowed, not deleted.
- [x] **5.3 CI** — the frontend workflow lints wasm with the same flags as `just lint`, only
      compiles the wasm tests, pins Trunk to 0.22.2, and fails the build when `_headers` is
      missing from `dist/`. The backend workflow gained the same strict flags and now runs the
      shared crate's tests too.
- [x] **5.4 Docs** — `AGENTS.md` describes the GPUI app (commands, module tree, GPUI hover and
      wrap traps), `README.md` and `GUIDE.md` drop Leptos and the retired viewer, and the
      xodium relationship is documented with its `frame-ancestors` restored.

## Known bugs

- [x] **BUG-1 · SEARCH** — Typing in the inline header search field now filters the project
      cards. Three causes stacked up. (1) `InputState` reports edits by `cx.emit(InputEvent::Change)`,
      and `emit` queues an event without notifying observers, so the old `cx.observe(&input, ..)`
      never fired; fixed with `cx.subscribe` on `InputEvent::Change` in `open_search`. (2)
      `set_search` mutated `store.search` without `cx.notify()`, so the refetch observer never ran;
      fixed by notifying in the update. (3) The dev backend was a stale `worker-build` bundle
      without the search filter, so `q=` was ignored; run `worker-build` before `wrangler dev`.
      Confirmed in the browser: typing `4` refetched and returned only the matching rows.

- [x] **BUG-2 · ZEROSIZE** — `[ERROR] can't render at a zero size` came from an `Svg` laid out
      at 0×0: as a flex child the icon was shrunk to zero for a frame. Every `Icon` now renders
      inside a `flex_shrink_0` wrapper and gets a default `.size(px(16))`, so its box survives
      tight rows and the first layout pass. Confirmed gone in the browser.

## Open questions

- [x] **Q1** — Answered by the 2.7 implementation: search is a backend query. `App::query`
      sends the text as a `q` parameter alongside `limit`/`offset`, so the grid pages through the
      backend and never sweeps every page into memory. The `?limit=500` cap only bounds a page
      (`PAGE_SIZE` is 24), so catalogue size does not affect it. Changing the query resets to
      page 0 and refetches.
- [x] **Q2** — `google_mark` will not keep its multi-colour payload; it uses a dark/light
      single-colour variant like the other button icons, so it tints like the rest. Unblocks 3.8.
- [ ] **Q3** — How should tests run for `frontend-new`? It is a binary-only crate, so
      `cargo test` cannot link them (no lib target), and plain `#[test]` is skipped on the
      wasm target that CI uses for `frontend`. For now they are verified by copying the
      files into a throwaway native crate under `target/`; that is a manual step, not a
      check anyone will run by accident.
