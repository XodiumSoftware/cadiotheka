//! Tiled viewer pane inside the project modal.
//!
//! The pane's tiles can be moved and resized, and each keeps its rectangle as
//! fractions of the pane so the layout survives a window resize. The divider
//! beside the pane collapses the details column.
//!
//! The heavy parts are stubbed for now: the 3D viewer (4.4) and uploads have no
//! real behaviour yet.

use gpui::{
    AppContext, CursorStyle, Div, ElementId, Entity, FontWeight, InteractiveElement, ParentElement,
    Pixels, Point, Size, Stateful, StatefulInteractiveElement, Styled, Window, div, px, relative,
};

use crate::components::ui::icons::navigation::{chevron_left, chevron_right};
use crate::hover::eased_hover_color;
use crate::theme;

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

/// Width of the divider column between the panes, in pixels.
const DIVIDER_WIDTH: f32 = 24.0;

/// The divider column between the panes.
///
/// Clicking it collapses or restores the details column. The divider itself
/// stays fixed so the control remains reachable while the column is hidden,
/// its hairline lights up while hovered, and the centred chevron points the way
/// the column will move.
pub(crate) fn pane_divider(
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
pub(crate) fn viewer_pane(tiles: &Entity<TileLayout>, cx: &mut gpui::App) -> Div {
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
pub(crate) struct TileLayout {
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
