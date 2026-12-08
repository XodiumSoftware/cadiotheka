---
name: add-tag
description: Add a new content Tag to Cadiotheka by adding an enum variant to shared/src/tags.rs. No database changes are needed.
---

# Add a Tag to Cadiotheka

Tags are hardcoded as the `Tag` enum in `shared/src/tags.rs`, which the backend
consumes. Project rows store tag wire ids as JSON arrays, so the frontend
resolves labels and colors through its own `SAMPLE_TAGS` table in
`frontend/src/components/layout/hero.rs`, which currently covers only the subset
the grid renders.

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
    - `color()` returns the inline CSS color string, `background-color:#rrggbb;color:#ffffff`.

4. If the tag should show up in the grid and project modal, add a matching entry
   to `SAMPLE_TAGS` in `frontend/src/components/layout/hero.rs` (wire id, label, and
   a `0x00rrggbb` color).

5. Run `cargo fmt --all`.

6. Run `just validate`.

7. Summarize the change. Existing project rows with the new wire id will render
   correctly once the enum recognizes it; old ids that are removed from the
   enum will no longer resolve to a label or color.

## Conventions

- Wire ids are stable, lowercase, and use `snake_case`.
- Labels are user-facing and may differ from the id (e.g. `WIP` vs `wip`).
- Color strings are inline CSS, usually a `background-color` for badge rendering.
