//! The projects band: a grid of project cards.
//!
//! The data is a hardcoded sample until the fetcher lands in Phase 2, so this
//! band exercises layout only.

use gpui::{App, Div, Hsla, ParentElement, Styled, Window, div, px};

use crate::components::ui::project_card::project_card;
use crate::data::project::Project;

/// Horizontal gap between cards.
const GRID_GAP: f32 = 16.0;

/// Minimum width a card may shrink to before the grid drops a column.
const CARD_MIN_WIDTH: f32 = 280.0;

/// Vertical padding around the grid.
const BAND_PADDING: f32 = 32.0;

/// A tag's wire id, display label, and colour.
struct TagStyle {
    /// Wire id, as stored on a project row.
    wire_id: &'static str,
    /// Label shown in the badge.
    label: &'static str,
    /// Badge background.
    color: u32,
}

/// Tags used by the sample rows, mirroring `shared::tags`.
const SAMPLE_TAGS: &[TagStyle] = &[
    TagStyle {
        wire_id: "3d_model",
        label: "3D Model",
        color: 0x001d_4ed8,
    },
    TagStyle {
        wire_id: "parametric",
        label: "Parametric",
        color: 0x007e_22ce,
    },
    TagStyle {
        wire_id: "furniture",
        label: "Furniture",
        color: 0x000f_766e,
    },
    TagStyle {
        wire_id: "fabrication",
        label: "Fabrication",
        color: 0x00c2_410c,
    },
    TagStyle {
        wire_id: "electronics",
        label: "Electronics",
        color: 0x00b9_1c1c,
    },
];

/// Renders the projects band.
pub(crate) fn projects(window: &mut Window, cx: &mut App) -> Div {
    let tags: Vec<(&str, String, Hsla)> = SAMPLE_TAGS
        .iter()
        .map(|tag| {
            (
                tag.wire_id,
                tag.label.to_owned(),
                gpui::rgb(tag.color).into(),
            )
        })
        .collect();

    let grid = div().flex().flex_wrap().gap(px(GRID_GAP)).children(
        placeholder_projects()
            .iter()
            .enumerate()
            .map(|(index, project)| {
                div()
                    .flex_grow(1.0)
                    .flex_basis(px(CARD_MIN_WIDTH))
                    .min_w(px(0.0))
                    .child(project_card(
                        ("project-card", index),
                        project,
                        &tags,
                        window,
                        cx,
                    ))
            }),
    );

    div().w_full().py(px(BAND_PADDING)).child(grid)
}

/// The sample rows shown until Phase 2 supplies real data.
fn placeholder_projects() -> Vec<Project> {
    [
        (
            "Parametric Screw",
            "ZenFlow",
            "zenflow",
            "A fully parametric screw with adjustable pitch.",
            &["parametric", "3d_model"][..],
            1_200_u64,
            80_usize,
            "2024-01-15T12:00:00Z",
        ),
        (
            "Workshop Bench",
            "MakerJoe",
            "makerjoe",
            "A heavy workbench sized for a small shop.",
            &["furniture", "fabrication"][..],
            3_400,
            250,
            "2024-03-02T08:30:00Z",
        ),
        (
            "PCB Holder",
            "ZenFlow",
            "zenflow",
            "A stackable stand for prototyping boards.",
            &["electronics", "3d_model", "fabrication"][..],
            900,
            45,
            "2024-04-19T16:45:00Z",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(index, (title, author, username, description, tags, downloads, favorites, timestamp))| {
            Project {
                id: format!("sample-{index}"),
                title: title.to_owned(),
                author: author.to_owned(),
                author_id: format!("account-{index}"),
                author_username: username.to_owned(),
                collaborator_ids: Vec::new(),
                description: description.to_owned(),
                tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
                downloads,
                favorites: vec!["favorite-user".to_owned(); favorites],
                timestamp: timestamp.to_owned(),
                versions: Vec::new(),
            }
        },
    )
    .collect()
}
