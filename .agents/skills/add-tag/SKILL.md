---
name: add-tag
description: Add a new content Tag to Cadiotheka by adding an enum variant to shared/src/tags.rs. No database changes are needed.
---

# Add a Tag to Cadiotheka

Tags are hardcoded as the `Tag` enum in `shared/src/tags.rs`, which both the
backend and the GPUI frontend consume. Project rows store tag wire ids as JSON
arrays, and the frontend resolves labels and colours by iterating `Tag::all()`.

## Steps

1. Open `shared/src/tags.rs`.

2. Add a new variant to the `Tag` enum. Use `snake_case` for the variant name;
   for ids that start with a digit or contain special characters, add a
   `#[serde(rename = "...")]` attribute:

    ```rust
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Tag {
        ...
        /// Description of the new tag.
        NewTag,
    }
    ```

3. Update the three match arms in `impl Tag`:
    - `id()` returns the stable wire id (`"new_tag"`).
    - `label()` returns the user-facing label (`"New Tag"`).
    - `color_rgb()` returns the badge colour as `0x00RRGGBB`.

4. Run `cargo fmt --all`.

5. Run `just validate`.

6. Summarize the change. Existing project rows with the new wire id will render
   correctly once the enum recognises it; old ids that are removed from the
   enum will no longer resolve to a label or colour.

## Conventions

- Wire ids are stable, lowercase, and use `snake_case`.
- Labels are user-facing and may differ from the id (e.g. `WIP` vs `wip`).
- Colours are Tailwind 700-level swatches so white badge text stays legible.
