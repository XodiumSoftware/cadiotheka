---
name: add-component
description: Scaffold a new GPUI component in Cadiotheka following project conventions, including module registration, styling, hover wiring, and icon placement.
---

# Add a GPUI Component to Cadiotheka

Use this skill when the user wants to create a new UI component.

## Steps

1. Determine the component's purpose and where it belongs:
    - `src/components/layout/` for page bands (header, hero, footer)
    - `src/components/ui/` for reusable primitives (button, kbd, link, modal, tooltip, toast, corner frame)
    - `src/components/ui/modals/` for concrete modals built on `Modal`
    - `src/components/ui/icons/` for inline SVG glyphs, one file per category

2. Create the file in that directory. Never create a `mod.rs`: every module is declared in `src/main.rs`, which is the crate root.

3. Write the component in the project's style:
    - Builders take an `id`, expose chainable setters, and implement `IntoElement`; render helpers return `div()`/`Div` or `impl IntoElement`.
    - Style with the `Styled` fluent methods; pull colours and sizes from `crate::theme` and module-level consts rather than literals.
    - Give anything hoverable an `.id(..)`: `.hover(..)` silently never fires without one. For an area-wide effect, put `.group(name)` on the container and `.group_hover(name, ..)` on the child that reacts.
    - Text wraps by default (`WhiteSpace::Normal`); reach for `.whitespace_nowrap()` only on labels that must stay on one line.
    - Call `cx.stop_propagation()` in click handlers that sit inside another click target or a modal.
    - Fetch the root view with `window.root::<RootView>()` when the handler must update app state.

4. Declare the module in `src/main.rs` inside the matching `mod` group, with a `///` doc comment; public items need `///` docs too (the workspace denies `missing_docs`).

5. Add a test only for pure logic. Rendering tests would need a browser, so do not force one.

6. Run `just validate`.

7. Summarize the component, its setters, and where it is registered.

## Conventions

- Reuse `Button`, `CornerFrame`, `OverflowRow`, `Modal`, and the other existing primitives instead of rebuilding them.
- Do not add `//` comments; use `///` and `//!` docs.
- Icons live in `src/components/ui/icons/{action,brand,detail,navigation,status}.rs`; add a glyph to the file matching its purpose, and delete an icon once its last caller goes.
- Keep components focused and small.
