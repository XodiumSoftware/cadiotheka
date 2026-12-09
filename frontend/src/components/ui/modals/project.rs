//! Project detail modal: a project's viewer, versions, and metadata.
//!
//! Mirrors the Leptos layout: a box split into a tiled left pane for the
//! model, cross sections, and parameters, and a right column with the title,
//! the action row, the tags, the versions, and collaborators.
//!
//! The heavy parts are stubbed for now — the 3D viewer (4.4), the version
//! table, and uploads have no real behaviour yet.

use super::author_picker::author_picker;
use super::profile::text_action;
use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, CursorStyle, Div, ElementId, Entity, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, SharedString, Size, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, px, relative,
};
use gpui_base::input::InputState;

use crate::{
    app::App as RootView,
    components::ui::{
        icons::{
            action::{download_arrow, heart, heart_filled, minus, pencil, plus},
            detail::clock,
            navigation::{chevron_left, chevron_right},
        },
        kbd::Kbd,
        modal::{CloseHandler, Modal},
        overflow_row::{OverflowItem, overflow_row},
        switch::Switch,
        tooltip::{Position, tooltip_metric, with_tooltip},
    },
    data::account_api::PublicAccount,
    data::project::{Project, ProjectMode},
    hover::{Hover, eased_hover_color},
    theme,
    utils::{format_number, format_number_full, format_time_full, preview_favorite_count},
};

/// Gap kept between the project box and the window edges, in pixels.
///
/// The box fills the rest of the window, so the gap is all that separates it
/// from the page.
const EDGE_GAP: f32 = 24.0;

/// Width of the right column (title, actions, authors, tags), in pixels.
const RIGHT_COLUMN_WIDTH: f32 = 400.0;

/// Font size of the title.
const TITLE_SIZE: f32 = 18.0;

/// Height of the title input while editing, in pixels.
const TITLE_INPUT_HEIGHT: f32 = 28.0;

/// Opacity the title text fades to while its row is hovered.
const HOVER_VEIL: f32 = 0.6;

/// Font size of body copy.
const BODY_SIZE: f32 = 13.0;

/// Gap kept between a tile and the pane's border, and between two tiles, in
/// pixels.
const TILE_GAP: f32 = 10.0;

/// Padding inside the outlined viewer pane.
///
/// Half of [`TILE_GAP`]: each tile insets itself by the other half, so the
/// pane padding and the tile inset add up to the space tiles keep from one
/// another.
const PANE_PADDING: f32 = TILE_GAP / 2.0;

/// Distance a tile's surface retreats inside its layout cell.
///
/// Neighbouring cells share an edge, so backing off by half of [`TILE_GAP`]
/// leaves a full gap between the two tile surfaces.
const TILE_INSET: f32 = TILE_GAP / 2.0;

/// Height of a tile's header bar, in pixels.
const TILE_HEADER_HEIGHT: f32 = 28.0;

/// Thickness of an edge resize grab, in pixels.
const TILE_EDGE_GRAB: f32 = 6.0;

/// Size of a corner resize grab, in pixels.
const TILE_CORNER_GRAB: f32 = 16.0;

/// Smallest width a tile may be resized to, in pixels.
const MIN_TILE_WIDTH: f32 = 140.0;

/// Smallest height a tile may be resized to, in pixels.
const MIN_TILE_HEIGHT: f32 = 90.0;

/// Largest edge difference that still counts as the same shared line, as a
/// fraction of the pane.
const SAME_LINE_EPSILON: f32 = 0.001;

/// Size of an author avatar in the authors card, in pixels.
const AUTHOR_AVATAR_SIZE: f32 = 36.0;

/// Width of the divider column between the panes, in pixels.
const DIVIDER_WIDTH: f32 = 24.0;

/// Padding inside a bordered card.
const CARD_PADDING: f32 = 14.0;

/// Vertical gap between the cards in the right column.
const CARD_GAP: f32 = 12.0;

/// How the authors card behaves for the project being shown.
#[derive(Clone, Copy)]
pub(crate) struct AuthorsEditor<'a> {
    /// Whether the viewer may change the credited authors.
    pub(crate) editable: bool,
    /// Whether the row is showing its remove and add controls.
    pub(crate) editing: bool,
    /// Whether the people picker is open over the modal.
    pub(crate) picker_open: bool,
    /// The picker's search field, created when it first opens.
    pub(crate) search: Option<&'a Entity<InputState>>,
    /// Text typed into the picker, used to filter the account list.
    pub(crate) query: &'a str,
    /// Public accounts the picker can offer.
    pub(crate) candidates: &'a [PublicAccount],
}

/// Builds the project detail modal, calling `on_close` on a backdrop click.
///
/// `tag_labels` maps a project's tag wire ids to their badge label and colour,
/// shared with the grid so the badges read the same in both places.
#[allow(clippy::too_many_arguments)]
pub(crate) fn project(
    project: &Project,
    tag_labels: &[(&str, String, Hsla)],
    collaborators: &[(String, String, Option<String>)],
    owner_avatar: Option<&str>,
    image_cache: &Entity<gpui::RetainAllImageCache>,
    viewer: Option<&str>,
    title_edit: Option<&Entity<InputState>>,
    authors: AuthorsEditor<'_>,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut gpui::App,
) -> impl IntoElement {
    Modal::new("project-modal")
        .fill(EDGE_GAP)
        .dashed(project.is_draft())
        .on_close(on_close)
        .content({
            let tiles = window.use_keyed_state(ElementId::from("project-tiles"), cx, |_, _| {
                TileLayout::default()
            });
            let details =
                window.use_keyed_state(ElementId::from("project-details-collapsed"), cx, |_, _| {
                    false
                });
            let is_collapsed = *details.read(cx);
            let editable = project.is_draft() && viewer.is_some_and(|id| id == project.author_id);
            div()
                .flex()
                .flex_row()
                .w_full()
                .h_full()
                .child(viewer_pane(&tiles, cx))
                .child(pane_divider(details, is_collapsed, window, cx))
                .children((!is_collapsed).then(|| {
                    div()
                        .flex()
                        .flex_col()
                        .w(px(RIGHT_COLUMN_WIDTH))
                        .flex_shrink_0()
                        .gap(px(CARD_GAP))
                        .child(title_card(project, editable, title_edit, window, cx))
                        .child(action_card(project, viewer, window, cx))
                        .child(authors_card(
                            project,
                            collaborators,
                            owner_avatar,
                            image_cache,
                            authors,
                            window,
                            cx,
                        ))
                        .children(tags_card(tag_labels, project, window, cx))
                        .child(versions_card(project))
                }))
                .children(
                    authors
                        .search
                        .filter(|_| authors.picker_open)
                        .map(|search| {
                            let on_close: CloseHandler = Box::new(|_, window, cx| {
                                let Some(Some(root)) = window.root::<RootView>() else {
                                    return;
                                };
                                root.update(cx, RootView::close_authors_picker);
                            });
                            author_picker(
                                project,
                                authors.query,
                                authors.candidates,
                                search,
                                image_cache,
                                on_close,
                                window,
                                cx,
                            )
                        }),
                )
        })
}

/// The divider column between the panes.
///
/// Clicking it collapses or restores the details column. The divider itself
/// stays fixed so the control remains reachable while the column is hidden,
/// its hairline lights up while hovered, and the centred chevron points the way
/// the column will move.
fn pane_divider(
    details: Entity<bool>,
    is_collapsed: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let id = ElementId::from("project-pane-divider");
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let color = eased_hover_color(
        ElementId::NamedChild(id.clone().into(), "tint".into()),
        is_hovered,
        theme::RULE.opacity(0.4).into(),
        theme::PRIMARY.into(),
        window,
        cx,
    );
    let arrow = if is_collapsed {
        chevron_left().size(px(14.0)).text_color(color)
    } else {
        chevron_right().size(px(14.0)).text_color(color)
    };

    div()
        .id(id)
        .relative()
        .flex_shrink_0()
        .w(px(DIVIDER_WIDTH))
        .h_full()
        .cursor(CursorStyle::PointingHand)
        .on_hover(move |state, _, cx| {
            hovered.update(cx, |flag, cx| {
                *flag = *state;
                cx.notify();
            });
        })
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            details.update(cx, |collapsed, cx| {
                *collapsed = !*collapsed;
                cx.notify();
            });
        })
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(div().w(px(1.0)).h_full().bg(color)),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right_0()
                .flex()
                .items_center()
                .justify_center()
                .child(div().flex().bg(theme::BASE).child(arrow)),
        )
}

/// The left pane: the tile canvas filling the space beside the details.
fn viewer_pane(tiles: &Entity<TileLayout>, cx: &mut gpui::App) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .p(px(PANE_PADDING))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .child(tile_area(tiles, cx))
}

/// A tile's rectangle inside the pane, in fractions of the pane's size.
///
/// Fractions keep the layout proportional when the window resizes.
#[derive(Clone, Copy)]
struct TileRect {
    /// Distance from the pane's left edge.
    left: f32,
    /// Distance from the pane's top edge.
    top: f32,
    /// Fraction of the pane's width.
    width: f32,
    /// Fraction of the pane's height.
    height: f32,
}

/// One tile in the pane.
#[derive(Clone, Copy)]
struct Tile {
    /// Label shown in the tile's header bar.
    title: &'static str,
    /// Where the tile sits in the pane.
    rect: TileRect,
}

/// How a tile drag changes the tile's rectangle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    /// The tile follows the pointer.
    Move,
    /// The grabbed edges follow the pointer.
    Resize(ResizeEdges),
}

/// The horizontal side a resize grab moves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HorizontalEdge {
    /// No horizontal movement.
    None,
    /// Moves the left edge.
    Left,
    /// Moves the right edge.
    Right,
}

/// The vertical side a resize grab moves.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VerticalEdge {
    /// No vertical movement.
    None,
    /// Moves the top edge.
    Top,
    /// Moves the bottom edge.
    Bottom,
}

/// The edges a resize grab moves.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ResizeEdges {
    /// The horizontal side, if any.
    horizontal: HorizontalEdge,
    /// The vertical side, if any.
    vertical: VerticalEdge,
}

impl ResizeEdges {
    /// The top edge.
    const TOP: Self = Self::new(HorizontalEdge::None, VerticalEdge::Top);
    /// The right edge.
    const RIGHT: Self = Self::new(HorizontalEdge::Right, VerticalEdge::None);
    /// The bottom edge.
    const BOTTOM: Self = Self::new(HorizontalEdge::None, VerticalEdge::Bottom);
    /// The left edge.
    const LEFT: Self = Self::new(HorizontalEdge::Left, VerticalEdge::None);
    /// The top-left corner.
    const TOP_LEFT: Self = Self::new(HorizontalEdge::Left, VerticalEdge::Top);
    /// The top-right corner.
    const TOP_RIGHT: Self = Self::new(HorizontalEdge::Right, VerticalEdge::Top);
    /// The bottom-right corner.
    const BOTTOM_RIGHT: Self = Self::new(HorizontalEdge::Right, VerticalEdge::Bottom);
    /// The bottom-left corner.
    const BOTTOM_LEFT: Self = Self::new(HorizontalEdge::Left, VerticalEdge::Bottom);

    /// Builds a set from its horizontal and vertical sides.
    const fn new(horizontal: HorizontalEdge, vertical: VerticalEdge) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
}

/// The value carried while dragging a tile.
#[derive(Clone, Copy)]
struct TileDrag {
    /// Index of the dragged tile in [`TileLayout::tiles`].
    index: usize,
    /// Whether the drag moves or resizes the tile.
    mode: DragMode,
}

/// One in-flight tile drag, tracked in window pointer coordinates.
struct ActiveDrag {
    /// Index of the dragged tile.
    index: usize,
    /// Whether the drag moves or resizes the tile.
    mode: DragMode,
    /// Pointer position of the previous move event.
    last_pointer: Point<Pixels>,
}

/// The pane's tile layout, kept in window state while the modal renders.
struct TileLayout {
    /// The tiles, in painting order.
    tiles: [Tile; 3],
    /// The drag in flight, if any.
    drag: Option<ActiveDrag>,
}

impl Default for TileLayout {
    fn default() -> Self {
        Self {
            tiles: [
                Tile {
                    title: "Model",
                    rect: TileRect {
                        left: 0.0,
                        top: 0.0,
                        width: 0.62,
                        height: 1.0,
                    },
                },
                Tile {
                    title: "Cross section",
                    rect: TileRect {
                        left: 0.62,
                        top: 0.0,
                        width: 0.38,
                        height: 0.5,
                    },
                },
                Tile {
                    title: "Parameters",
                    rect: TileRect {
                        left: 0.62,
                        top: 0.5,
                        width: 0.38,
                        height: 0.5,
                    },
                },
            ],
            drag: None,
        }
    }
}

impl TileLayout {
    /// Applies one step of the in-flight drag.
    ///
    /// The pointer moves in window pixels while the rectangles are stored as
    /// fractions of the pane, so each step is normalized by the pane's size and
    /// clamped to keep the tiles inside it.
    fn drag_to(&mut self, drag: TileDrag, pointer: Point<Pixels>, pane: Size<Pixels>) {
        let Some(active) = self.drag.as_mut() else {
            return;
        };
        if active.index != drag.index || active.mode != drag.mode {
            return;
        }
        if pane.width <= px(0.0) || pane.height <= px(0.0) {
            return;
        }

        let delta = pointer - active.last_pointer;
        active.last_pointer = pointer;

        let pane_width = f32::from(pane.width);
        let pane_height = f32::from(pane.height);
        let dx = f32::from(delta.x) / pane_width;
        let dy = f32::from(delta.y) / pane_height;
        let min_width = (MIN_TILE_WIDTH / pane_width).min(1.0);
        let min_height = (MIN_TILE_HEIGHT / pane_height).min(1.0);

        match drag.mode {
            DragMode::Move => {
                let Some(tile) = self.tiles.get_mut(drag.index) else {
                    return;
                };
                tile.rect.left = (tile.rect.left + dx).clamp(0.0, (1.0 - tile.rect.width).max(0.0));
                tile.rect.top = (tile.rect.top + dy).clamp(0.0, (1.0 - tile.rect.height).max(0.0));
            }
            DragMode::Resize(edges) => {
                match edges.horizontal {
                    HorizontalEdge::None => {}
                    HorizontalEdge::Left => self.resize_left(drag.index, dx, min_width),
                    HorizontalEdge::Right => self.resize_right(drag.index, dx, min_width),
                }
                match edges.vertical {
                    VerticalEdge::None => {}
                    VerticalEdge::Top => self.resize_top(drag.index, dy, min_height),
                    VerticalEdge::Bottom => self.resize_bottom(drag.index, dy, min_height),
                }
            }
        }
    }

    /// Moves the vertical line at the tile's right edge.
    ///
    /// Every tile whose left or right edge sits on the same line follows, so
    /// the tiles stay edge to edge instead of overlapping. The line stops
    /// before any tile it shrinks would fall below the minimum width.
    fn resize_right(&mut self, index: usize, dx: f32, min_width: f32) {
        let Some(rect) = self.tiles.get(index).map(|tile| tile.rect) else {
            return;
        };
        let line = rect.left + rect.width;
        let lower = (rect.left + min_width).min(1.0);
        let mut next = (line + dx).clamp(lower, 1.0);

        if next < line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.left + other.rect.width, line) {
                    continue;
                }
                next = next.max((other.rect.left + min_width).min(line));
            }
        } else if next > line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.left, line) {
                    continue;
                }
                next = next.min((other.rect.left + other.rect.width - min_width).max(line));
            }
        }

        self.tiles[index].rect.width = next - rect.left;
        for (other_index, other) in self.tiles.iter_mut().enumerate() {
            if other_index == index {
                continue;
            }
            if same_line(other.rect.left, line) {
                let right = other.rect.left + other.rect.width;
                other.rect.left = next;
                other.rect.width = right - next;
            } else if same_line(other.rect.left + other.rect.width, line) {
                other.rect.width = next - other.rect.left;
            }
        }
    }

    /// Moves the vertical line at the tile's left edge.
    ///
    /// Mirrors [`resize_right`](Self::resize_right): every tile on the line
    /// follows, and the line stops before a follower would fall below the
    /// minimum width.
    fn resize_left(&mut self, index: usize, dx: f32, min_width: f32) {
        let Some(rect) = self.tiles.get(index).map(|tile| tile.rect) else {
            return;
        };
        let line = rect.left;
        let right = rect.left + rect.width;
        let upper = (right - min_width).max(0.0);
        let mut next = (line + dx).clamp(0.0, upper);

        if next < line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.left + other.rect.width, line) {
                    continue;
                }
                next = next.max((other.rect.left + min_width).min(line));
            }
        } else if next > line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.left, line) {
                    continue;
                }
                next = next.min((other.rect.left + other.rect.width - min_width).max(line));
            }
        }

        self.tiles[index].rect.left = next;
        self.tiles[index].rect.width = right - next;
        for (other_index, other) in self.tiles.iter_mut().enumerate() {
            if other_index == index {
                continue;
            }
            if same_line(other.rect.left + other.rect.width, line) {
                other.rect.width = next - other.rect.left;
            } else if same_line(other.rect.left, line) {
                let other_right = other.rect.left + other.rect.width;
                other.rect.left = next;
                other.rect.width = other_right - next;
            }
        }
    }

    /// Moves the horizontal line at the tile's bottom edge.
    ///
    /// Every tile whose top or bottom edge sits on the same line follows, so
    /// the tiles stay edge to edge instead of overlapping. The line stops
    /// before any tile it shrinks would fall below the minimum height.
    fn resize_bottom(&mut self, index: usize, dy: f32, min_height: f32) {
        let Some(rect) = self.tiles.get(index).map(|tile| tile.rect) else {
            return;
        };
        let line = rect.top + rect.height;
        let lower = (rect.top + min_height).min(1.0);
        let mut next = (line + dy).clamp(lower, 1.0);

        if next < line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.top + other.rect.height, line) {
                    continue;
                }
                next = next.max((other.rect.top + min_height).min(line));
            }
        } else if next > line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.top, line) {
                    continue;
                }
                next = next.min((other.rect.top + other.rect.height - min_height).max(line));
            }
        }

        self.tiles[index].rect.height = next - rect.top;
        for (other_index, other) in self.tiles.iter_mut().enumerate() {
            if other_index == index {
                continue;
            }
            if same_line(other.rect.top, line) {
                let bottom = other.rect.top + other.rect.height;
                other.rect.top = next;
                other.rect.height = bottom - next;
            } else if same_line(other.rect.top + other.rect.height, line) {
                other.rect.height = next - other.rect.top;
            }
        }
    }

    /// Moves the horizontal line at the tile's top edge.
    ///
    /// Mirrors [`resize_bottom`](Self::resize_bottom): every tile on the line
    /// follows, and the line stops before a follower would fall below the
    /// minimum height.
    fn resize_top(&mut self, index: usize, dy: f32, min_height: f32) {
        let Some(rect) = self.tiles.get(index).map(|tile| tile.rect) else {
            return;
        };
        let line = rect.top;
        let bottom = rect.top + rect.height;
        let upper = (bottom - min_height).max(0.0);
        let mut next = (line + dy).clamp(0.0, upper);

        if next < line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.top + other.rect.height, line) {
                    continue;
                }
                next = next.max((other.rect.top + min_height).min(line));
            }
        } else if next > line {
            for (other_index, other) in self.tiles.iter().enumerate() {
                if other_index == index || !same_line(other.rect.top, line) {
                    continue;
                }
                next = next.min((other.rect.top + other.rect.height - min_height).max(line));
            }
        }

        self.tiles[index].rect.top = next;
        self.tiles[index].rect.height = bottom - next;
        for (other_index, other) in self.tiles.iter_mut().enumerate() {
            if other_index == index {
                continue;
            }
            if same_line(other.rect.top + other.rect.height, line) {
                other.rect.height = next - other.rect.top;
            } else if same_line(other.rect.top, line) {
                let other_bottom = other.rect.top + other.rect.height;
                other.rect.top = next;
                other.rect.height = other_bottom - next;
            }
        }
    }
}

/// Whether two edge fractions sit on the same line.
fn same_line(a: f32, b: f32) -> bool {
    (a - b).abs() <= SAME_LINE_EPSILON
}

/// Builds the drag-start handler shared by every tile drag.
fn start_drag(
    tiles: Entity<TileLayout>,
) -> impl Fn(&TileDrag, Point<Pixels>, &mut Window, &mut gpui::App) -> Entity<gpui::EmptyView> + 'static
{
    move |drag, _, window, cx| {
        let index = drag.index;
        let mode = drag.mode;
        let last_pointer = window.mouse_position();
        tiles.update(cx, |layout, _| {
            layout.drag = Some(ActiveDrag {
                index,
                mode,
                last_pointer,
            });
        });
        cx.new(|_| gpui::EmptyView)
    }
}

/// The tile canvas filling the pane body.
///
/// Drag moves are handled here rather than on each tile: these bounds are the
/// pane, so every move can be normalized by the space the tiles live in.
fn tile_area(tiles: &Entity<TileLayout>, cx: &mut gpui::App) -> Stateful<Div> {
    let layout = tiles.read(cx).tiles;
    let drag_tiles = (*tiles).clone();

    div()
        .id("project-tile-area")
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .on_drag_move::<TileDrag>(move |event, _, cx| {
            let drag = *event.drag(cx);
            drag_tiles.update(cx, |layout, cx| {
                layout.drag_to(drag, event.event.position, event.bounds.size);
                cx.notify();
            });
        })
        .children(
            layout
                .iter()
                .enumerate()
                .map(|(index, tile)| tile_view(index, *tile, tiles)),
        )
}

/// The box one resize grab covers inside a tile's surface, in pixels.
///
/// An offset left as `None` does not pin that side, so the grab stretches
/// between the opposite edges unless a fixed size is given.
#[derive(Clone, Copy, Default)]
struct GrabRect {
    /// Distance from the surface's top edge.
    top: Option<f32>,
    /// Distance from the surface's right edge.
    right: Option<f32>,
    /// Distance from the surface's bottom edge.
    bottom: Option<f32>,
    /// Distance from the surface's left edge.
    left: Option<f32>,
    /// Fixed width, when the grab does not span two opposite edges.
    width: Option<f32>,
    /// Fixed height, when the grab does not span two opposite edges.
    height: Option<f32>,
}

/// Builds one resize grab over a tile edge or corner.
fn resize_grab(
    index: usize,
    name: &'static str,
    edges: ResizeEdges,
    cursor: CursorStyle,
    rect: GrabRect,
    tiles: &Entity<TileLayout>,
) -> Stateful<Div> {
    let mut grab = div().id((name, index)).absolute().cursor(cursor).on_drag(
        TileDrag {
            index,
            mode: DragMode::Resize(edges),
        },
        start_drag((*tiles).clone()),
    );
    if let Some(top) = rect.top {
        grab = grab.top(px(top));
    }
    if let Some(right) = rect.right {
        grab = grab.right(px(right));
    }
    if let Some(bottom) = rect.bottom {
        grab = grab.bottom(px(bottom));
    }
    if let Some(left) = rect.left {
        grab = grab.left(px(left));
    }
    if let Some(width) = rect.width {
        grab = grab.w(px(width));
    }
    if let Some(height) = rect.height {
        grab = grab.h(px(height));
    }
    grab
}

/// Builds the eight resize grabs around a tile's surface.
fn resize_grabs(index: usize, tiles: &Entity<TileLayout>) -> [Stateful<Div>; 8] {
    let grab = |name: &'static str, edges: ResizeEdges, cursor: CursorStyle, rect: GrabRect| {
        resize_grab(index, name, edges, cursor, rect, tiles)
    };
    let edge = TILE_EDGE_GRAB;
    let corner = TILE_CORNER_GRAB;

    [
        grab(
            "project-tile-grab-n",
            ResizeEdges::TOP,
            CursorStyle::ResizeUpDown,
            GrabRect {
                top: Some(0.0),
                left: Some(corner),
                right: Some(corner),
                height: Some(edge),
                ..Default::default()
            },
        ),
        grab(
            "project-tile-grab-e",
            ResizeEdges::RIGHT,
            CursorStyle::ResizeLeftRight,
            GrabRect {
                top: Some(corner),
                right: Some(0.0),
                bottom: Some(corner),
                width: Some(edge),
                ..Default::default()
            },
        ),
        grab(
            "project-tile-grab-s",
            ResizeEdges::BOTTOM,
            CursorStyle::ResizeUpDown,
            GrabRect {
                right: Some(corner),
                bottom: Some(0.0),
                left: Some(corner),
                height: Some(edge),
                ..Default::default()
            },
        ),
        grab(
            "project-tile-grab-w",
            ResizeEdges::LEFT,
            CursorStyle::ResizeLeftRight,
            GrabRect {
                top: Some(corner),
                bottom: Some(corner),
                left: Some(0.0),
                width: Some(edge),
                ..Default::default()
            },
        ),
        grab(
            "project-tile-grab-nw",
            ResizeEdges::TOP_LEFT,
            CursorStyle::ResizeUpLeftDownRight,
            GrabRect {
                top: Some(0.0),
                left: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        ),
        grab(
            "project-tile-grab-ne",
            ResizeEdges::TOP_RIGHT,
            CursorStyle::ResizeUpRightDownLeft,
            GrabRect {
                top: Some(0.0),
                right: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        ),
        grab(
            "project-tile-grab-sw",
            ResizeEdges::BOTTOM_LEFT,
            CursorStyle::ResizeUpRightDownLeft,
            GrabRect {
                bottom: Some(0.0),
                left: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        ),
        grab(
            "project-tile-grab-se",
            ResizeEdges::BOTTOM_RIGHT,
            CursorStyle::ResizeUpLeftDownRight,
            GrabRect {
                right: Some(0.0),
                bottom: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        ),
    ]
}

/// Builds one tile: a draggable header and resize grabs on every edge and
/// corner.
///
/// The outer box is the tile's layout cell, which neighbours share edges with.
/// The visible surface backs off by [`TILE_INSET`] on every side, so tiles keep
/// the same space from each other as they do from the pane's border.
fn tile_view(index: usize, tile: Tile, tiles: &Entity<TileLayout>) -> Div {
    let header_drag = TileDrag {
        index,
        mode: DragMode::Move,
    };

    div()
        .absolute()
        .left(relative(tile.rect.left))
        .top(relative(tile.rect.top))
        .w(relative(tile.rect.width))
        .h(relative(tile.rect.height))
        .child(
            div()
                .absolute()
                .top(px(TILE_INSET))
                .right(px(TILE_INSET))
                .bottom(px(TILE_INSET))
                .left(px(TILE_INSET))
                .flex()
                .flex_col()
                .bg(theme::RULE.opacity(0.06))
                .border_1()
                .border_color(theme::RULE.opacity(0.35))
                .child(
                    div()
                        .id(("project-tile-header", index))
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .h(px(TILE_HEADER_HEIGHT))
                        .px(px(8.0))
                        .bg(theme::RULE.opacity(0.12))
                        .border_b_1()
                        .border_color(theme::RULE.opacity(0.3))
                        .cursor(CursorStyle::OpenHand)
                        .on_drag(header_drag, start_drag((*tiles).clone()))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::TERTIARY)
                                .child(tile.title),
                        ),
                )
                .children(resize_grabs(index, tiles)),
        )
}

/// The title row at the top of the right column.
///
/// Mirrors the profile BIO row: owners get a hover-tinted, click-to-edit box,
/// and editing swaps in a focused input with a counter and Save/Cancel. The
/// affordance only exists while the project is a draft, so a published project
/// is as inert as one viewed by somebody else. A draft with no title keeps its
/// resting border in the error colour, flagging the missing title before it is
/// published.
fn title_card(
    project: &Project,
    editable: bool,
    title_edit: Option<&Entity<InputState>>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let needs_title = project.is_draft() && project.title.is_empty();
    let rest_border = if needs_title {
        theme::ERROR
    } else {
        theme::RULE.opacity(0.3)
    };

    if let Some(input) = title_edit {
        let count = input.read(cx).value().chars().count();
        let out_of_range = count == 0 || count >= shared::validation::MAX_TITLE_LENGTH;
        let border = if out_of_range {
            theme::ERROR
        } else {
            theme::RULE.opacity(0.3)
        };
        return card()
            .id(ElementId::Name("project-title-box-edit".into()))
            .border_color(border)
            .child(title_edit_content(input, window, cx));
    }

    let group: SharedString = "project-title-row".into();
    let box_id = ElementId::Name("project-title-box".into());
    let mut box_ = card()
        .id(box_id.clone())
        .border_color(rest_border)
        .group(group.clone())
        .child(title_text(project, group, editable));

    if editable {
        let project_id = project.id.clone();
        let title = project.title.clone();
        box_ = box_
            .cursor(CursorStyle::PointingHand)
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let Some(Some(root)) = window.root::<RootView>() else {
                    return;
                };
                root.update(cx, |root, cx| {
                    root.start_title_edit(project_id.clone(), title.clone(), window, cx);
                });
            });
        box_ = Hover::new(box_id)
            .border(rest_border, theme::PRIMARY)
            .apply(box_, window, cx);
    }

    box_
}

/// The read-only title, with the hover veil and pencil the profile bio uses.
fn title_text(project: &Project, group: SharedString, editable: bool) -> Div {
    div()
        .relative()
        .w_full()
        .min_w(px(0.0))
        .text_size(px(TITLE_SIZE))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::PRIMARY)
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .truncate()
                .when(editable, |text| {
                    text.group_hover(group.clone(), |style| style.opacity(HOVER_VEIL))
                })
                .child(project.title.clone()),
        )
        .when(editable, |content| {
            content.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.0)
                    .group_hover(group, |style| style.opacity(1.0))
                    .child(pencil().size(px(20.0)).text_color(theme::PRIMARY)),
            )
        })
}

/// The inline title editor: a single-line input, a character counter, and plain
/// Save/Cancel actions.
fn title_edit_content(input: &Entity<InputState>, window: &mut Window, cx: &mut gpui::App) -> Div {
    let count = input.read(cx).value().chars().count();
    let counter_color = if count >= shared::validation::MAX_TITLE_LENGTH {
        theme::ERROR
    } else {
        theme::TERTIARY
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .text_size(px(TITLE_SIZE))
        .text_color(theme::PRIMARY)
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .h(px(TITLE_INPUT_HEIGHT))
                .font_weight(FontWeight::BOLD)
                .child(gpui_base::Input::new(input)),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(11.0))
                .child(div().text_color(counter_color).child(format!(
                    "({count}/{})",
                    shared::validation::MAX_TITLE_LENGTH
                )))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(text_action(
                            "project-title-cancel",
                            "Cancel",
                            theme::TERTIARY,
                            theme::ERROR,
                            RootView::cancel_title_edit,
                            window,
                            cx,
                        ))
                        .child(text_action(
                            "project-title-save",
                            "Save",
                            theme::PRIMARY,
                            theme::SUCCESS,
                            RootView::save_title,
                            window,
                            cx,
                        )),
                ),
        )
}

/// The action row: downloads, favorites, and the last update, mirroring the
/// metrics strip on a project card.
///
/// Each metric carries the same hover tooltip as its card counterpart, the
/// favorite chip toggles the same way, and the download chip saves the newest
/// IFC version when the project has one. Authors also get the draft/published
/// switch beside the escape keycap.
fn action_card(
    project: &Project,
    viewer: Option<&str>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let favorites = u64::try_from(project.favorites.len()).unwrap_or(0);
    let timestamp = crate::data::project::timestamp_parsed(project);
    let id = ElementId::from("project-modal-metrics");

    let download_id = ElementId::NamedChild(id.clone().into(), "downloads".into());
    let download_hovered = window.use_keyed_state(
        ElementId::NamedChild(download_id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_download_hovered = *download_hovered.read(cx);
    let download_color = eased_hover_color(
        ElementId::NamedChild(download_id.clone().into(), "tint".into()),
        is_download_hovered,
        theme::TERTIARY.into(),
        theme::PRIMARY.into(),
        window,
        cx,
    );
    let download_project_id = project.id.clone();

    let downloads = tooltip_metric(
        download_id,
        format!("{} download(s)", format_number_full(project.downloads)),
        Some(download_hovered),
        cx,
    )
    .child(download_arrow().size(px(14.0)).text_color(download_color))
    .child(
        div()
            .text_color(download_color)
            .child(format_number(project.downloads)),
    )
    .cursor(CursorStyle::PointingHand)
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        let Some(Some(root)) = window.root::<RootView>() else {
            return;
        };
        let project_id = download_project_id.clone();
        root.update(cx, |root, cx| root.download_latest_version(project_id, cx));
    });

    let favorite_id = ElementId::NamedChild(id.clone().into(), "favorites".into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(favorite_id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let is_favorited =
        viewer.is_some_and(|account_id| project.favorites.iter().any(|id| id == account_id));

    let heart_color = if is_favorited {
        if is_hovered {
            theme::TERTIARY
        } else {
            theme::HEART
        }
    } else if is_hovered {
        theme::HEART
    } else {
        theme::TERTIARY
    };
    let heart_icon = if is_favorited && !is_hovered {
        heart_filled().size(px(14.0)).text_color(heart_color)
    } else {
        heart().size(px(14.0)).text_color(heart_color)
    };

    let shown_favorites = preview_favorite_count(favorites, is_favorited, is_hovered);
    let project_id = project.id.clone();
    let favorite = tooltip_metric(
        favorite_id,
        format!("{shown_favorites} favorite(s)"),
        Some(hovered),
        cx,
    )
    .child(heart_icon)
    .child(
        div()
            .text_color(heart_color)
            .child(format_number(shown_favorites)),
    )
    .cursor(CursorStyle::PointingHand)
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        let Some(Some(root)) = window.root::<RootView>() else {
            return;
        };
        let project_id = project_id.clone();
        root.update(cx, |root, cx| root.toggle_favorite(project_id, cx));
    });

    let updated = tooltip_metric(
        ElementId::NamedChild(id.into(), "updated".into()),
        format!("Updated {}", format_time_full(timestamp)),
        None,
        cx,
    )
    .child(clock().size(px(14.0)).text_color(theme::TERTIARY))
    .child(format_time_full(timestamp));

    let editable = viewer.is_some_and(|id| id == project.author_id);
    let missing_required = project.is_draft() && project.title.is_empty();

    card()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .text_size(px(BODY_SIZE))
        .text_color(theme::TERTIARY)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(downloads)
                .child(favorite)
                .child(updated),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .children(editable.then(|| status_switch(project, !missing_required, window, cx)))
                .child(Kbd::new("project-esc", "esc")),
        )
}

/// The draft/published switch in the action row.
///
/// Checked means published. The label lives in the hover tooltip. While a
/// required field is flagged the switch dims, but stays clickable so pressing
/// it can explain why.
fn status_switch(
    project: &Project,
    valid: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let mode = project.mode();
    let project_id = project.id.clone();
    let tooltip = mode.display_name();

    let switch = Switch::new("project-status-switch")
        .checked(!mode.is_draft())
        .tooltip(tooltip, Position::Top)
        .on_change(move |published, window, cx| {
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            if !valid {
                root.update(cx, |root, cx| {
                    root.show_toast("Complete the required fields marked in red", cx);
                });
                return;
            }
            let target = if published {
                ProjectMode::Published
            } else {
                ProjectMode::Draft
            };
            let project_id = project_id.clone();
            root.update(cx, |root, cx| {
                root.set_project_mode(project_id, target, cx);
            });
        });
    let icon_color = if mode.is_draft() {
        theme::BASE
    } else {
        theme::SECONDARY
    };
    let switch = switch.icon(pencil().size(px(10.0)).text_color(icon_color));
    let switch = switch.build(window, cx);

    if valid { switch } else { switch.opacity(0.5) }
}

/// The authors card: the owner's avatar, then one per collaborator.
///
/// The owner is always known from the row; collaborators arrive as an account
/// id, a display name, and an optional avatar, so each falls back to a letter
/// placeholder taken from its id until accounts load. Owners can hover the card
/// to reveal a pencil and click it to enter edit mode, where collaborators gain
/// a remove overlay and a dashed add tile opens the people picker.
fn authors_card(
    project: &Project,
    collaborators: &[(String, String, Option<String>)],
    owner_avatar: Option<&str>,
    image_cache: &Entity<gpui::RetainAllImageCache>,
    authors: AuthorsEditor<'_>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let group: SharedString = "project-authors-row".into();
    let editing = authors.editable && authors.editing;
    let can_edit = authors.editable && !authors.editing;

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(section_label("Authors"))
        .children(editing.then(|| {
            text_action(
                "project-authors-done",
                "Done",
                theme::PRIMARY,
                theme::SUCCESS,
                RootView::end_authors_edit,
                window,
                cx,
            )
        }));

    let owner = if editing {
        author_avatar(
            &project.author,
            owner_avatar,
            true,
            AUTHOR_AVATAR_SIZE,
            image_cache,
        )
    } else {
        author_link(
            &project.author_username,
            &project.author,
            &project.author_id,
            owner_avatar,
            ElementId::Name("project-author-owner".into()),
            true,
            image_cache,
            window,
            cx,
        )
        .into_any_element()
    };

    let avatars = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .when(can_edit, |row| {
            row.group_hover(group.clone(), |style| style.opacity(HOVER_VEIL))
        })
        .child(owner)
        .children(
            collaborators
                .iter()
                .enumerate()
                .map(|(index, (account_id, name, url))| {
                    if editing {
                        collaborator_remove_tile(
                            index,
                            &project.id,
                            account_id,
                            name,
                            url.as_deref(),
                            image_cache,
                            cx,
                        )
                        .into_any_element()
                    } else {
                        author_link(
                            name,
                            name,
                            account_id,
                            url.as_deref(),
                            ElementId::Name(format!("project-author-collaborator-{index}").into()),
                            false,
                            image_cache,
                            window,
                            cx,
                        )
                        .into_any_element()
                    }
                }),
        )
        .children(editing.then(|| add_author_tile(window, cx)));

    let mut row = div().relative().w_full().child(avatars);
    if can_edit {
        row = row.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover(group.clone(), |style| style.opacity(1.0))
                .child(pencil().size(px(20.0)).text_color(theme::PRIMARY)),
        );
    }

    let card_id = ElementId::Name("project-authors-card".into());
    let card = card()
        .id(card_id.clone())
        .flex()
        .flex_col()
        .gap(px(10.0))
        .group(group)
        .when(can_edit, |card| {
            card.cursor(CursorStyle::PointingHand)
                .on_click(|_, window, cx| {
                    cx.stop_propagation();
                    let Some(Some(root)) = window.root::<RootView>() else {
                        return;
                    };
                    root.update(cx, RootView::begin_authors_edit);
                })
        })
        .child(header)
        .child(row);

    if can_edit {
        Hover::new(card_id)
            .border(theme::RULE.opacity(0.3), theme::PRIMARY)
            .apply(card, window, cx)
    } else {
        card
    }
}

/// One collaborator tile in edit mode: the avatar, with a red minus overlay on
/// hover that removes the credit when clicked.
#[allow(clippy::too_many_arguments)]
fn collaborator_remove_tile(
    index: usize,
    project_id: &str,
    account_id: &str,
    label: &str,
    avatar_url: Option<&str>,
    image_cache: &Entity<gpui::RetainAllImageCache>,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let group: SharedString = format!("project-collaborator-remove-{index}").into();
    let id = ElementId::Name(format!("project-collaborator-tile-{index}").into());
    let project_id = project_id.to_owned();
    let account_id = account_id.to_owned();
    let label = label.to_owned();

    let tile = div()
        .id(id)
        .group(group.clone())
        .relative()
        .cursor(CursorStyle::PointingHand)
        .child(author_avatar(
            label.as_str(),
            avatar_url,
            false,
            AUTHOR_AVATAR_SIZE,
            image_cache,
        ))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::ERROR)
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(minus().size(px(20.0)).text_color(theme::BLACK)),
        )
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let project_id = project_id.clone();
            let account_id = account_id.clone();
            root.update(cx, |root, cx| {
                root.remove_collaborator(project_id, &account_id, cx);
            });
        });

    with_tooltip(tile, label, Position::Bottom, None, cx)
}

/// The dashed add tile at the end of the authors row in edit mode.
///
/// Hovering fills it green and tints the border and plus with the primary
/// colour, mirroring the provider tiles in the profile modal.
fn add_author_tile(window: &mut Window, cx: &mut gpui::App) -> Stateful<Div> {
    let group: SharedString = "project-author-add".into();
    let id = ElementId::Name("project-author-add".into());

    let tile = div()
        .id(id.clone())
        .group(group.clone())
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(AUTHOR_AVATAR_SIZE))
        .border_1()
        .border_dashed()
        .border_color(theme::RULE.opacity(0.3))
        .cursor(CursorStyle::PointingHand)
        .child(plus().size(px(18.0)).text_color(theme::TERTIARY))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::SUCCESS)
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(plus().size(px(18.0)).text_color(theme::PRIMARY)),
        )
        .on_click(|_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            root.update(cx, |root, cx| root.open_authors_picker(window, cx));
        });

    Hover::new(id)
        .border(theme::RULE.opacity(0.3), theme::PRIMARY)
        .apply(tile, window, cx)
}

/// One clickable author avatar, with a tooltip naming the account.
///
/// Routes through [`App::open_author`](crate::app::App::open_author), which
/// swaps the project modal for the profile. `label` is drawn in the avatar
/// placeholder, `tooltip` is shown while hovered, and `account_id` is the id
/// that opens the profile.
#[allow(clippy::too_many_arguments)]
fn author_link(
    label: &str,
    tooltip: &str,
    account_id: &str,
    avatar_url: Option<&str>,
    id: ElementId,
    owner: bool,
    image_cache: &Entity<gpui::RetainAllImageCache>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let border = eased_hover_color(
        ElementId::NamedChild(id.clone().into(), "border".into()),
        is_hovered,
        gpui::transparent_black(),
        theme::PRIMARY.into(),
        window,
        cx,
    );

    let account_id = account_id.to_owned();
    let link = div()
        .id(id)
        .cursor(CursorStyle::PointingHand)
        .border_1()
        .border_color(border)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let account_id = account_id.clone();
            root.update(cx, |root, cx| root.open_author(&account_id, cx));
        })
        .child(author_avatar(
            label,
            avatar_url,
            owner,
            AUTHOR_AVATAR_SIZE,
            image_cache,
        ));

    with_tooltip(
        link,
        tooltip.to_owned(),
        Position::Bottom,
        Some(hovered),
        cx,
    )
}

/// One square author avatar, with a placeholder letter for an unknown account.
///
/// The owner gets the same username-derived colour the account menu uses for
/// them, so the two read as one identity. Collaborators only arrive as account
/// ids, so they keep the neutral background until accounts load.
pub(crate) fn author_avatar(
    label: &str,
    avatar_url: Option<&str>,
    owner: bool,
    size: f32,
    image_cache: &Entity<gpui::RetainAllImageCache>,
) -> gpui::AnyElement {
    let shadow = size / 9.0;

    if let Some(url) = avatar_url {
        return gpui::img(url.to_owned())
            .image_cache(image_cache)
            .w(px(size))
            .h(px(size))
            .object_fit(gpui::ObjectFit::Cover)
            .shadow(vec![gpui::BoxShadow::new(
                px(shadow),
                px(shadow),
                gpui::hsla(0.0, 0.0, 0.0, 0.8),
            )])
            .into_any_element();
    }

    let background = if owner {
        crate::components::ui::account_menu::placeholder_color(label)
    } else {
        theme::RULE.opacity(0.15).into()
    };

    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(size))
        .h(px(size))
        .border_1()
        .border_color(gpui::transparent_black())
        .bg(background)
        .shadow(vec![gpui::BoxShadow::new(
            px(shadow),
            px(shadow),
            gpui::hsla(0.0, 0.0, 0.0, 0.8),
        )])
        .text_size(px(size * 0.44))
        .font_weight(FontWeight::BOLD)
        .text_color(if owner {
            theme::BLACK
        } else {
            theme::SECONDARY
        })
        .child(crate::utils::placeholder_letter(label))
        .into_any_element()
}

/// The tag badges card, folded into an overflow row.
///
/// Returns `None` when the project has no tags to show, so the card and its
/// heading are left out entirely rather than drawn empty.
fn tags_card(
    tag_labels: &[(&str, String, Hsla)],
    project: &Project,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Option<Div> {
    let items: Vec<OverflowItem> = project
        .tags
        .iter()
        .filter_map(|wire_id| {
            tag_labels
                .iter()
                .find(|(known, _, _)| known == wire_id)
                .map(|(_, label, color)| OverflowItem::new(label.clone(), *color))
        })
        .collect();

    if items.is_empty() {
        return None;
    }

    let row = overflow_row(ElementId::from("project-tags"), &items, window, cx);
    Some(
        card()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(section_label("Tags"))
            .child(row),
    )
}

/// A bordered card in the right column.
fn card() -> Div {
    div()
        .w_full()
        .p(px(CARD_PADDING))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
}

/// The versions card: the stub row for the project's uploaded versions.
///
/// A project with no versions yet gets a muted line under the heading saying
/// so, on its own row.
fn versions_card(project: &Project) -> Div {
    card()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(section_label("Versions"))
        .when(project.versions.is_empty(), |card| {
            card.child(
                div()
                    .text_size(px(BODY_SIZE))
                    .text_color(theme::TERTIARY)
                    .child("No versions uploaded yet."),
            )
        })
}

/// A small uppercase section heading.
fn section_label(text: &str) -> Div {
    div()
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::TERTIARY)
        .child(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    /// The pane size the drag tests operate in, in pixels.
    fn pane() -> Size<Pixels> {
        size(px(800.0), px(600.0))
    }

    /// Builds the default layout with a drag on one tile starting at the
    /// pane's top-left corner.
    fn dragging(index: usize, mode: DragMode) -> TileLayout {
        TileLayout {
            drag: Some(ActiveDrag {
                index,
                mode,
                last_pointer: point(px(0.0), px(0.0)),
            }),
            ..TileLayout::default()
        }
    }

    /// Asserts two fractions match within floating-point noise.
    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn move_follows_the_pointer_in_pane_fractions() {
        let mut layout = dragging(1, DragMode::Move);
        let drag = TileDrag {
            index: 1,
            mode: DragMode::Move,
        };

        layout.drag_to(drag, point(px(-80.0), px(60.0)), pane());

        assert_close(layout.tiles[1].rect.left, 0.52);
        assert_close(layout.tiles[1].rect.top, 0.1);
    }

    #[test]
    fn move_clamps_the_tile_inside_the_pane() {
        let mut layout = dragging(0, DragMode::Move);
        let drag = TileDrag {
            index: 0,
            mode: DragMode::Move,
        };

        layout.drag_to(drag, point(px(10_000.0), px(-10_000.0)), pane());

        assert_close(layout.tiles[0].rect.left, 1.0 - 0.62);
        assert_close(layout.tiles[0].rect.top, 0.0);
    }

    #[test]
    fn resize_stops_at_the_minimum_size() {
        let mode = DragMode::Resize(ResizeEdges::BOTTOM_RIGHT);
        let mut layout = dragging(1, mode);
        let drag = TileDrag { index: 1, mode };

        layout.drag_to(drag, point(px(-10_000.0), px(-10_000.0)), pane());

        assert_close(layout.tiles[1].rect.width, MIN_TILE_WIDTH / 800.0);
        assert_close(layout.tiles[1].rect.height, MIN_TILE_HEIGHT / 600.0);
    }

    #[test]
    fn resize_stops_at_the_neighbour_minimum() {
        let mode = DragMode::Resize(ResizeEdges::BOTTOM_RIGHT);
        let mut layout = dragging(1, mode);
        let drag = TileDrag { index: 1, mode };

        layout.drag_to(drag, point(px(10_000.0), px(10_000.0)), pane());

        assert_close(layout.tiles[1].rect.width, 1.0 - 0.62);
        assert_close(layout.tiles[1].rect.height, 1.0 - MIN_TILE_HEIGHT / 600.0);
        assert_close(layout.tiles[2].rect.top, 1.0 - MIN_TILE_HEIGHT / 600.0);
        assert_close(layout.tiles[2].rect.height, MIN_TILE_HEIGHT / 600.0);
    }

    #[test]
    fn resize_right_edge_carries_the_right_column() {
        let mode = DragMode::Resize(ResizeEdges::RIGHT);
        let mut layout = dragging(0, mode);
        let drag = TileDrag { index: 0, mode };

        layout.drag_to(drag, point(px(80.0), px(0.0)), pane());

        assert_close(layout.tiles[0].rect.width, 0.72);
        assert_close(layout.tiles[1].rect.left, 0.72);
        assert_close(layout.tiles[1].rect.width, 0.28);
        assert_close(layout.tiles[2].rect.left, 0.72);
        assert_close(layout.tiles[2].rect.width, 0.28);
    }

    #[test]
    fn resize_left_edge_carries_the_right_column() {
        let mode = DragMode::Resize(ResizeEdges::LEFT);
        let mut layout = dragging(1, mode);
        let drag = TileDrag { index: 1, mode };

        layout.drag_to(drag, point(px(-80.0), px(0.0)), pane());

        assert_close(layout.tiles[0].rect.width, 0.52);
        assert_close(layout.tiles[1].rect.left, 0.52);
        assert_close(layout.tiles[1].rect.width, 0.48);
        assert_close(layout.tiles[2].rect.left, 0.52);
        assert_close(layout.tiles[2].rect.width, 0.48);
    }

    #[test]
    fn resize_bottom_edge_carries_the_tile_below() {
        let mode = DragMode::Resize(ResizeEdges::BOTTOM);
        let mut layout = dragging(1, mode);
        let drag = TileDrag { index: 1, mode };

        layout.drag_to(drag, point(px(0.0), px(60.0)), pane());

        assert_close(layout.tiles[1].rect.height, 0.6);
        assert_close(layout.tiles[2].rect.top, 0.6);
        assert_close(layout.tiles[2].rect.height, 0.4);
    }

    #[test]
    fn resize_left_edge_keeps_the_right_edge_fixed() {
        let mode = DragMode::Resize(ResizeEdges::LEFT);
        let mut layout = dragging(1, mode);
        let drag = TileDrag { index: 1, mode };
        let right = layout.tiles[1].rect.left + layout.tiles[1].rect.width;

        layout.drag_to(drag, point(px(80.0), px(0.0)), pane());

        assert_close(layout.tiles[1].rect.left, 0.72);
        assert_close(
            layout.tiles[1].rect.left + layout.tiles[1].rect.width,
            right,
        );
    }

    #[test]
    fn resize_left_edge_stops_at_the_minimum_width() {
        let mode = DragMode::Resize(ResizeEdges::LEFT);
        let mut layout = dragging(1, mode);
        let drag = TileDrag { index: 1, mode };

        layout.drag_to(drag, point(px(10_000.0), px(0.0)), pane());

        assert_close(layout.tiles[1].rect.width, MIN_TILE_WIDTH / 800.0);
    }

    #[test]
    fn resize_top_edge_keeps_the_bottom_edge_fixed() {
        let mode = DragMode::Resize(ResizeEdges::TOP);
        let mut layout = dragging(1, mode);
        let drag = TileDrag { index: 1, mode };
        let bottom = layout.tiles[1].rect.top + layout.tiles[1].rect.height;

        layout.drag_to(drag, point(px(0.0), px(90.0)), pane());

        assert_close(layout.tiles[1].rect.top, 0.15);
        assert_close(
            layout.tiles[1].rect.top + layout.tiles[1].rect.height,
            bottom,
        );
    }

    #[test]
    fn drag_ignores_a_different_tile() {
        let mut layout = dragging(0, DragMode::Move);
        let before = layout.tiles[1].rect;

        layout.drag_to(
            TileDrag {
                index: 1,
                mode: DragMode::Move,
            },
            point(px(80.0), px(60.0)),
            pane(),
        );

        assert_close(layout.tiles[1].rect.left, before.left);
        assert_close(layout.tiles[1].rect.top, before.top);
    }
}
