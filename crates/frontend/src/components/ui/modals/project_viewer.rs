//! Tiled viewer pane inside the project modal.
//!
//! The pane's tiles can be docked to a half of the pane or resized, and each
//! keeps its rectangle as fractions of the pane so the layout survives a
//! window resize. The divider beside the pane collapses the details column.
//!
//! The Model and Cross section tiles each host a WebGL2 overlay on their own
//! canvas; the cross-section tile still shares the Model tile's target until
//! its camera and clipping plane are wired up. The parameters tile reads the
//! open project and the version the Model tile renders into a two-column table.

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, BorderStyle, Bounds, Canvas, CursorStyle, Div, ElementId, Entity, FocusHandle,
    Focusable, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    Point, Size, Stateful, StatefulInteractiveElement, Styled, Window, canvas, div, point, px,
    quad, relative, size,
};
use gpui_base::input::{Input, InputState};
use std::cell::RefCell;
use std::rc::Rc;

use crate::app::App as RootView;

use crate::components::ui::icons::action::reset_view;
use crate::components::ui::icons::navigation::{
    chevron_down, chevron_left, chevron_right, chevron_up,
};
use crate::components::ui::tooltip::{Position, with_tooltip};
use crate::data::project::{Project, ProjectVersion, version_label};
use crate::hover::eased_hover_color;
use crate::theme;
use crate::three_d_viewer::host::{ModelViewer, ViewerState};
use crate::three_d_viewer::renderer::ModelStats;
use crate::three_d_viewer::section::{SectionAxis, SectionPlane};
use crate::three_d_viewer::state::ViewState;
use crate::utils::{
    format_file_size, format_number, format_number_full, format_time_full, parse_rfc3339,
};

/// The focus handles of the inline parameter editors that may be open.
///
/// An editor is a keyed element, so its handle must outlive its render; the
/// pane reads these cells to tell a press inside an editor from one that should
/// commit it. Each editor records its own, so either can be open alone.
struct Editors<'a> {
    /// The filename editor, while it is on screen.
    file_focus: &'a RefCell<Option<FocusHandle>>,
    /// The version-number editor, while it is on screen.
    label_focus: &'a RefCell<Option<FocusHandle>>,
}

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
///
/// The band hugs the inside of the visible border so the cursor lines up with
/// the edge the user actually aims at. It is wider than it used to be because a
/// thin strip on a moving reference is hard to hit.
const TILE_EDGE_GRAB: f32 = 8.0;

/// Size of a corner resize grab, in pixels.
const TILE_CORNER_GRAB: f32 = 16.0;

/// Smallest width a tile may be resized to, in pixels.
const MIN_TILE_WIDTH: f32 = 140.0;

/// Smallest height a tile may be resized to, in pixels.
const MIN_TILE_HEIGHT: f32 = 90.0;

/// Largest edge difference that still counts as the same shared line, as a
/// fraction of the pane.
const SAME_LINE_EPSILON: f32 = 0.001;

/// Distance from a pane edge, as a fraction, within which a drag docks there.
const DOCK_EDGE: f32 = 0.2;

/// Width of the divider column between the panes, in pixels.
pub(crate) const DIVIDER_WIDTH: f32 = 24.0;

/// Height of the parameters table's header row, in pixels.
const PARAMETER_HEADER_HEIGHT: f32 = 22.0;

/// Height of one parameters table body row, in pixels.
const PARAMETER_ROW_HEIGHT: f32 = 24.0;

/// Font size of the parameters table's header labels, in pixels.
const PARAMETER_HEADER_TEXT_SIZE: f32 = 10.0;

/// Font size of the parameters table's cells, in pixels.
const PARAMETER_TEXT_SIZE: f32 = 11.0;

/// The parameters row holding the model's filename, which opens a name editor.
const FILE_PARAMETER: &str = "File";

/// The parameters row holding the version's number, which opens an editor.
const VERSION_PARAMETER: &str = "Version";

/// Width of the parameters table's draggable column divider, in pixels.
const PARAMETER_DIVIDER_GRAB: f32 = 7.0;

/// Smallest width either parameters table column may shrink to, in pixels.
const MIN_PARAMETER_COLUMN: f32 = 64.0;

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
///
/// The parameter table's column split lives in window state so it survives
/// the pane's re-renders while the modal is open. `version_id` pins the Model
/// tile to the selected version and is `None` only while no version is known;
/// `versions_loading` holds the first load until the list resolves so the
/// viewer never has to fetch twice. `dialog_open` mirrors a nested dialog
/// (author picker, tag picker, or delete confirmation), letting the Model
/// tile's DOM overlay hide while it is covered. `version_rename` is the
/// filename field while a version is being renamed, paired with its row;
/// `version_label_edit` is the version-number field while one is being
/// relabeled, paired the same way.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::fn_params_excessive_bools)]
pub(crate) fn viewer_pane(
    tiles: &Entity<TileLayout>,
    project: &Project,
    versions: &[ProjectVersion],
    version_id: Option<&str>,
    version_rename: Option<(&str, &Entity<InputState>)>,
    version_label_edit: Option<(&str, &Entity<InputState>)>,
    versions_loading: bool,
    dialog_open: bool,
    model_viewer: &Entity<ModelViewer>,
    cross_viewer: &Entity<ModelViewer>,
    saved_view: Option<ViewState>,
    opacity: f32,
    exiting: bool,
    editable: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let table = window.use_keyed_state(ElementId::from("project-parameter-table"), cx, |_, _| {
        ParameterTable::default()
    });
    // The open parameter editors record their focus handles here and the
    // mouse-down handler below reads them; both live as long as this render.
    let file_focus = Rc::new(RefCell::new(None));
    let label_focus = Rc::new(RefCell::new(None));
    let editors = Editors {
        file_focus: &file_focus,
        label_focus: &label_focus,
    };
    let project_id = project.id.clone();
    let selected_version = version_id
        .and_then(|id| versions.iter().find(|version| version.id == id))
        .or_else(|| versions.first());
    // Hold the first load until the version list resolves, so the newest
    // version's concrete id is known and the viewer does not fetch twice. An
    // exiting modal keeps the camera it already has, so it neither reloads the
    // selected version nor recreates the viewer during the closing fade.
    let versions_pending = versions_loading && version_id.is_none();
    if !exiting && !versions_pending && model_viewer.read(cx).needs_load(&project_id, version_id) {
        let load_viewer = model_viewer.clone();
        let viewer_project = project_id.clone();
        let version_id = version_id.map(str::to_owned);
        window.defer(cx, move |_, cx| {
            load_viewer.update(cx, |viewer, cx| {
                viewer.show(&viewer_project, version_id.as_deref(), saved_view, cx);
            });
        });
    }
    // The cross-section tile loads the same target but keeps its own camera, so
    // it never restores the Model tile's saved view.
    if !exiting && !versions_pending && cross_viewer.read(cx).needs_load(&project_id, version_id) {
        let load_cross = cross_viewer.clone();
        let version_id = version_id.map(str::to_owned);
        window.defer(cx, move |_, cx| {
            load_cross.update(cx, |viewer, cx| {
                viewer.enable_cross_section();
                viewer.show(&project_id, version_id.as_deref(), None, cx);
            });
        });
    }
    let bodies = TileBodies {
        project,
        version: selected_version,
        version_rename,
        version_label_edit,
        editors: &editors,
        editable,
        table: &table,
        viewer: model_viewer,
        cross_viewer,
        dialog_open,
        opacity,
        exiting,
    };

    // A press outside an open parameter editor commits it, matching the usual
    // "click away saves" rule for inline edits. A press inside the editor, or
    // on an element that takes focus, is left alone, so placing the caret never
    // commits. Enter and Escape are handled by the input and the app's
    // keystroke observer respectively.
    div()
        .id("project-viewer-pane")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .p(px(PANE_PADDING))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .on_mouse_down(MouseButton::Left, {
            let file_focus = Rc::clone(&file_focus);
            let label_focus = Rc::clone(&label_focus);
            move |_, window, cx| {
                let Some(Some(root)) = window.root::<RootView>() else {
                    return;
                };
                if let Some(handle) = file_focus.borrow().as_ref().cloned()
                    && !handle.within_focused(window, cx)
                {
                    root.update(cx, RootView::save_version_rename);
                }
                if let Some(handle) = label_focus.borrow().as_ref().cloned()
                    && !handle.within_focused(window, cx)
                {
                    root.update(cx, RootView::save_version_label_edit);
                }
            }
        })
        .child(tile_area(tiles, bodies, window, cx))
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
    /// What the tile shows below its header.
    kind: TileKind,
    /// Where the tile sits in the pane.
    rect: TileRect,
}

/// The body a tile renders below its header bar.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TileKind {
    /// The 3D model canvas, currently the overlay spike.
    Model,
    /// A cross-section cutting plane, still a stub.
    CrossSection,
    /// The model's parameters, shown as a two-column table.
    Parameters,
}

/// The data the tile bodies render from.
#[derive(Clone, Copy)]
struct TileBodies<'a> {
    /// The open project, described by the parameter table.
    project: &'a Project,
    /// The version the Model tile renders, whose parameters the table shows.
    version: Option<&'a ProjectVersion>,
    /// The filename field while a version is being renamed, paired with the
    /// row it edits.
    version_rename: Option<(&'a str, &'a Entity<InputState>)>,
    /// The version-number field while a version is being relabeled, paired with
    /// the row it edits.
    version_label_edit: Option<(&'a str, &'a Entity<InputState>)>,
    /// Where the open editors record their focus handles, so a click elsewhere
    /// can save them.
    editors: &'a Editors<'a>,
    /// Whether the viewer may rename the version's file and number, which makes
    /// the File and Version rows editable.
    editable: bool,
    /// The parameter table's column split.
    table: &'a Entity<ParameterTable>,
    /// The Model tile's WebGL2 viewer.
    viewer: &'a Entity<ModelViewer>,
    /// The Cross section tile's WebGL2 viewer.
    cross_viewer: &'a Entity<ModelViewer>,
    /// Whether a nested dialog covers the viewer, hiding the DOM canvas.
    dialog_open: bool,
    /// Opacity of the modal surface, mirrored onto the DOM canvas.
    opacity: f32,
    /// Whether the project modal is fading out, so the viewer must not paint
    /// and recreate its canvas after the shutdown runs.
    exiting: bool,
}

/// How a tile drag changes the tile's rectangle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DragMode {
    /// The tile docks to the pane edge nearest the pointer.
    Move,
    /// The grabbed edges follow the pointer.
    Resize(ResizeEdges),
}

/// The pane edge a dragged tile docks to when released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DockZone {
    /// The pane's left half.
    Left,
    /// The pane's right half.
    Right,
    /// The pane's top half.
    Top,
    /// The pane's bottom half.
    Bottom,
    /// The pane's top-left quarter.
    TopLeft,
    /// The pane's top-right quarter.
    TopRight,
    /// The pane's bottom-left quarter.
    BottomLeft,
    /// The pane's bottom-right quarter.
    BottomRight,
}

impl DockZone {
    /// The part of the pane the docked tile takes.
    const fn rect(self) -> TileRect {
        match self {
            Self::Left => TileRect {
                left: 0.0,
                top: 0.0,
                width: 0.5,
                height: 1.0,
            },
            Self::Right => TileRect {
                left: 0.5,
                top: 0.0,
                width: 0.5,
                height: 1.0,
            },
            Self::Top => TileRect {
                left: 0.0,
                top: 0.0,
                width: 1.0,
                height: 0.5,
            },
            Self::Bottom => TileRect {
                left: 0.0,
                top: 0.5,
                width: 1.0,
                height: 0.5,
            },
            Self::TopLeft => TileRect {
                left: 0.0,
                top: 0.0,
                width: 0.5,
                height: 0.5,
            },
            Self::TopRight => TileRect {
                left: 0.5,
                top: 0.0,
                width: 0.5,
                height: 0.5,
            },
            Self::BottomLeft => TileRect {
                left: 0.0,
                top: 0.5,
                width: 0.5,
                height: 0.5,
            },
            Self::BottomRight => TileRect {
                left: 0.5,
                top: 0.5,
                width: 0.5,
                height: 0.5,
            },
        }
    }

    /// The two rectangles that fill the pane after a corner dock, in reading
    /// order.
    const fn corner_complement(self) -> Option<[TileRect; 2]> {
        match self {
            Self::TopLeft => Some([
                TileRect {
                    left: 0.5,
                    top: 0.0,
                    width: 0.5,
                    height: 0.5,
                },
                TileRect {
                    left: 0.0,
                    top: 0.5,
                    width: 1.0,
                    height: 0.5,
                },
            ]),
            Self::TopRight => Some([
                TileRect {
                    left: 0.0,
                    top: 0.0,
                    width: 0.5,
                    height: 0.5,
                },
                TileRect {
                    left: 0.0,
                    top: 0.5,
                    width: 1.0,
                    height: 0.5,
                },
            ]),
            Self::BottomLeft => Some([
                TileRect {
                    left: 0.0,
                    top: 0.0,
                    width: 1.0,
                    height: 0.5,
                },
                TileRect {
                    left: 0.5,
                    top: 0.5,
                    width: 0.5,
                    height: 0.5,
                },
            ]),
            Self::BottomRight => Some([
                TileRect {
                    left: 0.0,
                    top: 0.0,
                    width: 1.0,
                    height: 0.5,
                },
                TileRect {
                    left: 0.0,
                    top: 0.5,
                    width: 0.5,
                    height: 0.5,
                },
            ]),
            Self::Left | Self::Right | Self::Top | Self::Bottom => None,
        }
    }
}

/// Where a dragged tile lands when released.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropTarget {
    /// Snap the tile to a pane edge or corner.
    Dock(DockZone),
    /// Trade places with another tile.
    Swap(u8),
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

/// The cursor that matches the direction a resize grab moves the tile.
const fn resize_cursor(edges: ResizeEdges) -> CursorStyle {
    match (edges.horizontal, edges.vertical) {
        (HorizontalEdge::None, VerticalEdge::None) => CursorStyle::Arrow,
        (_, VerticalEdge::None) => CursorStyle::ResizeLeftRight,
        (HorizontalEdge::None, _) => CursorStyle::ResizeUpDown,
        (HorizontalEdge::Left, VerticalEdge::Top)
        | (HorizontalEdge::Right, VerticalEdge::Bottom) => CursorStyle::ResizeUpLeftDownRight,
        (HorizontalEdge::Right, VerticalEdge::Top)
        | (HorizontalEdge::Left, VerticalEdge::Bottom) => CursorStyle::ResizeUpRightDownLeft,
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
    /// Where the tile would land if released now.
    target: Option<DropTarget>,
}

/// The pane's tile layout, kept in window state while the modal renders.
pub(crate) struct TileLayout {
    /// The tiles, in painting order.
    tiles: [Tile; 3],
    /// The drag in flight, if any.
    drag: Option<ActiveDrag>,
}

/// The parameters table's column layout, kept in window state alongside the
/// tile layout.
struct ParameterTable {
    /// Width of the name column, as a fraction of the table's width.
    split: f32,
    /// Which column the rows are sorted by, or `None` for the natural order.
    sort: Option<ParameterSort>,
}

impl Default for ParameterTable {
    fn default() -> Self {
        Self {
            split: 0.42,
            sort: None,
        }
    }
}

impl ParameterTable {
    /// Moves the divider to `pointer_x`, keeping both columns at least
    /// [`MIN_PARAMETER_COLUMN`] pixels wide.
    fn drag_to(&mut self, pointer_x: f32, width: f32) {
        if width <= 0.0 {
            return;
        }
        let min = (MIN_PARAMETER_COLUMN / width).min(0.5);
        self.split = (pointer_x / width).clamp(min, 1.0 - min);
    }

    /// Sorts by `column`, flipping the direction when it is already the sort.
    ///
    /// Clicking the active column reverses it, which is what the header's
    /// chevron points at; clicking another column starts it ascending.
    fn toggle_sort(&mut self, column: SortColumn) {
        self.sort = Some(match self.sort {
            Some(current) if current.column == column => ParameterSort {
                column,
                ascending: !current.ascending,
            },
            _ => ParameterSort {
                column,
                ascending: true,
            },
        });
    }
}

/// The value carried while dragging the parameters table's column divider.
#[derive(Clone, Copy)]
struct ColumnDrag;

/// A sortable parameters table column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortColumn {
    /// The name column, sorting rows by their label.
    Key,
    /// The value column, sorting rows by their text.
    Value,
}

/// How the parameters table is currently sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParameterSort {
    /// The column the rows are ordered by.
    column: SortColumn,
    /// Whether the order runs A to Z; false for Z to A.
    ascending: bool,
}

impl Default for TileLayout {
    fn default() -> Self {
        Self {
            tiles: [
                Tile {
                    title: "Model",
                    kind: TileKind::Model,
                    rect: TileRect {
                        left: 0.0,
                        top: 0.0,
                        width: 0.62,
                        height: 1.0,
                    },
                },
                Tile {
                    title: "Cross section",
                    kind: TileKind::CrossSection,
                    rect: TileRect {
                        left: 0.62,
                        top: 0.0,
                        width: 0.38,
                        height: 0.5,
                    },
                },
                Tile {
                    title: "Parameters",
                    kind: TileKind::Parameters,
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
    /// fractions of the pane. A moving tile does not leave its cell: it only
    /// records the edge it would dock to, so released tiles never overlap.
    fn drag_to(&mut self, drag: TileDrag, pointer: Point<Pixels>, pane: Bounds<Pixels>) {
        let Some(active) = self.drag.as_mut() else {
            return;
        };
        if active.index != drag.index || active.mode != drag.mode {
            return;
        }
        if pane.size.width <= px(0.0) || pane.size.height <= px(0.0) {
            return;
        }

        let delta = pointer - active.last_pointer;
        active.last_pointer = pointer;

        let pane_width = f32::from(pane.size.width);
        let pane_height = f32::from(pane.size.height);
        let dx = f32::from(delta.x) / pane_width;
        let dy = f32::from(delta.y) / pane_height;
        let min_width = (MIN_TILE_WIDTH / pane_width).min(1.0);
        let min_height = (MIN_TILE_HEIGHT / pane_height).min(1.0);

        match drag.mode {
            DragMode::Move => {
                let local = point(pointer.x - pane.origin.x, pointer.y - pane.origin.y);
                active.target = drop_target(local, pane.size, &self.tiles, drag.index);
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

    /// Docks a tile to an edge or corner of the pane and lays the other tiles
    /// out in the space left over.
    #[allow(clippy::cast_precision_loss)]
    fn dock(&mut self, index: usize, zone: DockZone) {
        if index >= self.tiles.len() {
            return;
        }

        self.tiles[index].rect = zone.rect();
        let others: Vec<usize> = (0..self.tiles.len())
            .filter(|other| *other != index)
            .collect();

        if let Some(pieces) = zone.corner_complement() {
            for (other, piece) in others.iter().zip(pieces) {
                self.tiles[*other].rect = piece;
            }
            return;
        }

        let share = 1.0 / others.len() as f32;
        for (position, other) in others.iter().enumerate() {
            let offset = position as f32 * share;
            self.tiles[*other].rect = match zone {
                DockZone::Left => TileRect {
                    left: 0.5,
                    top: offset,
                    width: 0.5,
                    height: share,
                },
                DockZone::Right => TileRect {
                    left: 0.0,
                    top: offset,
                    width: 0.5,
                    height: share,
                },
                DockZone::Top => TileRect {
                    left: offset,
                    top: 0.5,
                    width: share,
                    height: 0.5,
                },
                DockZone::Bottom => TileRect {
                    left: offset,
                    top: 0.0,
                    width: share,
                    height: 0.5,
                },
                DockZone::TopLeft
                | DockZone::TopRight
                | DockZone::BottomLeft
                | DockZone::BottomRight => unreachable!(),
            };
        }
    }

    /// Trades places with another tile, keeping both rectangles intact.
    fn swap(&mut self, index: usize, other: usize) {
        if index >= self.tiles.len() || other >= self.tiles.len() || index == other {
            return;
        }

        let rect = self.tiles[index].rect;
        self.tiles[index].rect = self.tiles[other].rect;
        self.tiles[other].rect = rect;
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

/// The drop target a pointer would pick: a pane edge, a corner, or another
/// tile to trade places with.
fn drop_target(
    local: Point<Pixels>,
    pane: Size<Pixels>,
    tiles: &[Tile; 3],
    dragged: usize,
) -> Option<DropTarget> {
    let width = f32::from(pane.width);
    let height = f32::from(pane.height);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    let x = f32::from(local.x) / width;
    let y = f32::from(local.y) / height;
    let near_left = x <= DOCK_EDGE;
    let near_right = x >= 1.0 - DOCK_EDGE;
    let near_top = y <= DOCK_EDGE;
    let near_bottom = y >= 1.0 - DOCK_EDGE;

    let zone = if near_left && near_top {
        Some(DockZone::TopLeft)
    } else if near_left && near_bottom {
        Some(DockZone::BottomLeft)
    } else if near_right && near_top {
        Some(DockZone::TopRight)
    } else if near_right && near_bottom {
        Some(DockZone::BottomRight)
    } else if near_left {
        Some(DockZone::Left)
    } else if near_right {
        Some(DockZone::Right)
    } else if near_top {
        Some(DockZone::Top)
    } else if near_bottom {
        Some(DockZone::Bottom)
    } else {
        None
    };
    if let Some(zone) = zone {
        return Some(DropTarget::Dock(zone));
    }

    tiles
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != dragged)
        .find(|(_, tile)| {
            x >= tile.rect.left
                && x <= tile.rect.left + tile.rect.width
                && y >= tile.rect.top
                && y <= tile.rect.top + tile.rect.height
        })
        .map(|(index, _)| DropTarget::Swap(u8::try_from(index).unwrap_or_default()))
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
        tiles.update(cx, |layout, cx| {
            layout.drag = Some(ActiveDrag {
                index,
                mode,
                last_pointer,
                target: None,
            });
            cx.notify();
        });
        cx.new(|_| gpui::EmptyView)
    }
}

/// The tile canvas filling the pane body.
///
/// Drag moves are handled here rather than on each tile: these bounds are the
/// pane, so every move can be normalized by the space the tiles live in.
fn tile_area(
    tiles: &Entity<TileLayout>,
    bodies: TileBodies<'_>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let (layout, target, dragging, resize_cursor) = {
        let state = tiles.read(cx);
        let active_drag = if cx.has_active_drag() {
            state.drag.as_ref()
        } else {
            None
        };
        let target = active_drag.and_then(|drag| drag.target);
        // While a resize is in flight, hold the matching cursor across the whole
        // pane so it never drops to the arrow when the pointer slips off the thin
        // grab that started the drag.
        let resize_cursor = active_drag
            .map(|drag| drag.mode)
            .and_then(|mode| match mode {
                DragMode::Resize(edges) => Some(resize_cursor(edges)),
                DragMode::Move => None,
            });
        (state.tiles, target, active_drag.is_some(), resize_cursor)
    };
    let drag_tiles = (*tiles).clone();
    let drop_tiles = (*tiles).clone();

    let mut area = div()
        .id("project-tile-area")
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .when_some(resize_cursor, Styled::cursor)
        .on_drag_move::<TileDrag>(move |event, _, cx| {
            let drag = *event.drag(cx);
            drag_tiles.update(cx, |layout, cx| {
                layout.drag_to(drag, event.event.position, event.bounds);
                cx.notify();
            });
        })
        .on_drop::<TileDrag>(move |drag, _, cx| {
            let drag = *drag;
            drop_tiles.update(cx, |layout, cx| {
                let matched = layout
                    .drag
                    .as_ref()
                    .is_some_and(|active| active.index == drag.index && active.mode == drag.mode);
                if matched {
                    let target = layout.drag.as_ref().and_then(|active| active.target);
                    if let (DragMode::Move, Some(target)) = (drag.mode, target) {
                        match target {
                            DropTarget::Dock(zone) => layout.dock(drag.index, zone),
                            DropTarget::Swap(other) => layout.swap(drag.index, usize::from(other)),
                        }
                    }
                    layout.drag = None;
                }
                cx.notify();
            });
        })
        .children(
            layout
                .iter()
                .enumerate()
                .map(|(index, tile)| tile_view(index, *tile, tiles, bodies, dragging, window, cx)),
        );

    if let Some(rect) = target.and_then(|target| match target {
        DropTarget::Dock(zone) => Some(zone.rect()),
        DropTarget::Swap(index) => layout.get(usize::from(index)).map(|tile| tile.rect),
    }) {
        area = area.child(drop_preview(rect));
    }
    area
}

/// The translucent cell a dragged tile would land in.
fn drop_preview(rect: TileRect) -> Div {
    div()
        .absolute()
        .left(relative(rect.left))
        .top(relative(rect.top))
        .w(relative(rect.width))
        .h(relative(rect.height))
        .p(px(TILE_INSET))
        .child(
            div()
                .size_full()
                .border_1()
                .border_color(theme::PRIMARY)
                .bg(theme::PRIMARY.opacity(0.08)),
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

/// One resize grab: the edges it moves, its cursor, and the box it covers.
#[derive(Clone, Copy)]
struct ResizeGrab {
    /// Stable name, unique within the tile.
    name: &'static str,
    /// The edges this grab moves.
    edges: ResizeEdges,
    /// The cursor shown while hovering.
    cursor: CursorStyle,
    /// The box it covers inside the surface.
    rect: GrabRect,
}

/// Builds one resize grab over a tile edge or corner.
fn resize_grab(index: usize, grab: ResizeGrab, tiles: &Entity<TileLayout>) -> Stateful<Div> {
    let ResizeGrab {
        name,
        edges,
        cursor,
        rect,
    } = grab;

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

/// Builds the resize overlay: the eight grabs, anchored to the tile's visible
/// surface so the cursor and the highlight line up with the border the user
/// aims at.
///
/// The overlay copies the surface's inset, so each grab's offsets are measured
/// from the surface's edges rather than the outer cell's. It paints above the
/// tile body so its cursor wins wherever it overlaps the header.
fn resize_overlay(index: usize, tiles: &Entity<TileLayout>) -> Div {
    let edge = TILE_EDGE_GRAB;
    let corner = TILE_CORNER_GRAB;

    let grabs = vec![
        ResizeGrab {
            name: "project-tile-grab-n",
            edges: ResizeEdges::TOP,
            cursor: CursorStyle::ResizeUpDown,
            rect: GrabRect {
                top: Some(0.0),
                left: Some(corner),
                right: Some(corner),
                height: Some(edge),
                ..Default::default()
            },
        },
        ResizeGrab {
            name: "project-tile-grab-e",
            edges: ResizeEdges::RIGHT,
            cursor: CursorStyle::ResizeLeftRight,
            rect: GrabRect {
                top: Some(corner),
                right: Some(0.0),
                bottom: Some(corner),
                width: Some(edge),
                ..Default::default()
            },
        },
        ResizeGrab {
            name: "project-tile-grab-s",
            edges: ResizeEdges::BOTTOM,
            cursor: CursorStyle::ResizeUpDown,
            rect: GrabRect {
                right: Some(corner),
                bottom: Some(0.0),
                left: Some(corner),
                height: Some(edge),
                ..Default::default()
            },
        },
        ResizeGrab {
            name: "project-tile-grab-w",
            edges: ResizeEdges::LEFT,
            cursor: CursorStyle::ResizeLeftRight,
            rect: GrabRect {
                top: Some(corner),
                bottom: Some(corner),
                left: Some(0.0),
                width: Some(edge),
                ..Default::default()
            },
        },
        ResizeGrab {
            name: "project-tile-grab-nw",
            edges: ResizeEdges::TOP_LEFT,
            cursor: CursorStyle::ResizeUpLeftDownRight,
            rect: GrabRect {
                top: Some(0.0),
                left: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        },
        ResizeGrab {
            name: "project-tile-grab-ne",
            edges: ResizeEdges::TOP_RIGHT,
            cursor: CursorStyle::ResizeUpRightDownLeft,
            rect: GrabRect {
                top: Some(0.0),
                right: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        },
        ResizeGrab {
            name: "project-tile-grab-sw",
            edges: ResizeEdges::BOTTOM_LEFT,
            cursor: CursorStyle::ResizeUpRightDownLeft,
            rect: GrabRect {
                bottom: Some(0.0),
                left: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        },
        ResizeGrab {
            name: "project-tile-grab-se",
            edges: ResizeEdges::BOTTOM_RIGHT,
            cursor: CursorStyle::ResizeUpLeftDownRight,
            rect: GrabRect {
                right: Some(0.0),
                bottom: Some(0.0),
                width: Some(corner),
                height: Some(corner),
                ..Default::default()
            },
        },
    ];

    let children = grabs
        .into_iter()
        .map(|grab| resize_grab(index, grab, tiles));

    div()
        .absolute()
        .top(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .left(px(0.0))
        .children(children)
}

/// Builds one tile: a draggable header and resize grabs on every edge and
/// corner.
///
/// The outer box is the tile's layout cell, which neighbours share edges with.
/// The visible surface backs off by [`TILE_INSET`] on every side, so tiles keep
/// the same space from each other as they do from the pane's border.
fn tile_view(
    index: usize,
    tile: Tile,
    tiles: &Entity<TileLayout>,
    bodies: TileBodies<'_>,
    dragging: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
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
                .border_1()
                .border_color(theme::RULE.opacity(0.35))
                .child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .left(px(0.0))
                        .flex()
                        .flex_col()
                        .bg(theme::RULE.opacity(0.06))
                        .child(
                            div()
                                .id(("project-tile-header", index))
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_between()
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
                                )
                                .children(model_reset_action(index, tile.kind, bodies, window, cx))
                                .children(cross_section_actions(index, tile.kind, bodies, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_h(px(0.0))
                                .w_full()
                                .overflow_hidden()
                                .child(match tile.kind {
                                    TileKind::Parameters => {
                                        parameters_table(bodies, bodies.editable, cx)
                                    }
                                    TileKind::Model => tile_viewer_body(
                                        index,
                                        "model",
                                        bodies.viewer,
                                        bodies,
                                        dragging,
                                        cx,
                                    ),
                                    TileKind::CrossSection => tile_viewer_body(
                                        index,
                                        "cross",
                                        bodies.cross_viewer,
                                        bodies,
                                        dragging,
                                        cx,
                                    ),
                                }),
                        ),
                )
                .child(resize_overlay(index, tiles)),
        )
}

/// Builds the Model tile header's reset-view action.
///
/// The action sits in the header because the DOM canvas covers the tile body;
/// a control drawn below it would be hidden and unclickable.
fn model_reset_action(
    index: usize,
    kind: TileKind,
    bodies: TileBodies<'_>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Option<Stateful<Div>> {
    if kind != TileKind::Model || bodies.viewer.read(cx).state() != &ViewerState::Ready {
        return None;
    }
    let viewer = (*bodies.viewer).clone();
    let id = ElementId::Name(format!("project-model-reset-{index}").into());
    let hovered = window.use_keyed_state(
        ElementId::NamedChild(id.clone().into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let color = eased_hover_color(
        ElementId::NamedChild(id.clone().into(), "color".into()),
        is_hovered,
        theme::TERTIARY.into(),
        theme::PRIMARY.into(),
        window,
        cx,
    );

    let button = div()
        .id(id)
        .flex()
        .items_center()
        .p(px(4.0))
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            viewer.update(cx, |viewer, _| viewer.reset_view());
        })
        .child(reset_view().size(px(14.0)).text_color(color));

    Some(with_tooltip(
        button,
        "Reset view",
        Position::Top,
        Some(hovered),
        cx,
    ))
}

/// Builds the Cross section tile header's axis controls.
///
/// They sit in the header because the DOM canvas covers the tile body. Nothing
/// is shown until the model is ready, since a cut cannot be applied before the
/// bounds that define its offset exist. Changing the axis reframes the camera
/// along the new normal.
fn cross_section_actions(
    index: usize,
    kind: TileKind,
    bodies: TileBodies<'_>,
    cx: &mut gpui::App,
) -> Option<Stateful<Div>> {
    if kind != TileKind::CrossSection || bodies.cross_viewer.read(cx).state() != &ViewerState::Ready
    {
        return None;
    }
    let viewer = (*bodies.cross_viewer).clone();
    let plane = viewer.read(cx).section_plane()?;

    let axis_row = SectionAxis::ALL.into_iter().map(|axis| {
        let selected = axis == plane.axis;
        let pick = viewer.clone();
        div()
            .id(ElementId::Name(
                format!("project-cross-axis-{index}-{}", axis.label()).into(),
            ))
            .px(px(5.0))
            .cursor(CursorStyle::PointingHand)
            .text_size(px(10.0))
            .text_color(if selected {
                theme::PRIMARY
            } else {
                theme::TERTIARY
            })
            .child(axis.label())
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                let next = SectionPlane { axis, ..plane };
                pick.update(cx, |viewer, cx| {
                    viewer.set_section_plane(next, true, cx);
                });
            })
    });

    Some(
        div()
            .id(ElementId::Name(
                format!("project-cross-controls-{index}").into(),
            ))
            .flex()
            .items_center()
            .gap(px(2.0))
            .children(axis_row),
    )
}

/// Builds a viewer tile's body: a transparent surface whose bounds drive the
/// DOM canvas overlay, plus the status message while no model is rendered.
///
/// `slug` distinguishes the Model and Cross section tiles' element ids, since
/// both tiles host a canvas. The canvas yields to nested dialogs and to an
/// active tile drag, since a fixed DOM element would otherwise sit above the
/// drag preview and swallow the pointer.
fn tile_viewer_body(
    index: usize,
    slug: &'static str,
    viewer: &Entity<ModelViewer>,
    bodies: TileBodies<'_>,
    dragging: bool,
    cx: &gpui::App,
) -> Stateful<Div> {
    let viewer = viewer.clone();
    let dialog_open = bodies.dialog_open;
    let opacity = bodies.opacity;
    let exiting = bodies.exiting;
    let state = viewer.read(cx).state().clone();
    let visible = state == ViewerState::Ready && !dialog_open && !dragging;
    let status_viewer = viewer.clone();

    div()
        .id(ElementId::Name(
            format!("project-{slug}-body-{index}").into(),
        ))
        .relative()
        .size_full()
        .child(
            canvas(
                move |bounds, _, cx| {
                    if exiting {
                        return;
                    }
                    viewer.update(cx, |viewer, cx| {
                        viewer.set_visible(visible);
                        viewer.set_opacity(opacity);
                        viewer.sync(bounds, cx);
                    });
                },
                |_, (), _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h_full(),
        )
        .children(tile_viewer_status(&state, &status_viewer, dragging, slug))
}

/// Builds the message shown over a viewer tile while no model is rendering.
///
/// `dragging` hides the DOM canvas during a tile drag or resize, so a ready
/// model shows a placeholder instead of a blank tile until the drag ends.
fn tile_viewer_status(
    state: &ViewerState,
    viewer: &Entity<ModelViewer>,
    dragging: bool,
    slug: &'static str,
) -> Option<Div> {
    let (title, detail) = match state {
        ViewerState::Idle | ViewerState::Loading => ("Loading model", None),
        ViewerState::Empty => (
            "No IFC model yet",
            Some("Upload a version to preview it here."),
        ),
        ViewerState::NoGeometry => (
            "No renderable geometry",
            Some("This IFC model has nothing to draw."),
        ),
        ViewerState::Error(message) => ("Could not load the model", Some(message.as_str())),
        ViewerState::Ready if dragging => ("Viewer paused while dragging", None),
        ViewerState::Ready => return None,
    };

    let retry = matches!(state, ViewerState::Error(_)).then(|| {
        let viewer = viewer.clone();
        div()
            .id(ElementId::Name(format!("project-{slug}-retry").into()))
            .mt(px(8.0))
            .px(px(10.0))
            .py(px(4.0))
            .border_1()
            .border_color(theme::RULE.opacity(0.5))
            .cursor(CursorStyle::PointingHand)
            .text_size(px(11.0))
            .text_color(theme::PRIMARY)
            .on_click(move |_, _, cx| {
                viewer.update(cx, ModelViewer::retry);
            })
            .child("Retry")
    });

    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .px(px(16.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::SECONDARY)
                    .child(title),
            )
            .children(detail.map(|detail| {
                div()
                    .text_size(px(11.0))
                    .text_color(theme::TERTIARY)
                    .child(detail.to_owned())
            }))
            .children(retry),
    )
}

/// Builds the parameters tile's body: a two-column table whose rows alternate
/// a tint, with a draggable divider between the columns.
///
/// The File and Version rows are editable while a version is selected;
/// `editable` is false for readers and for published projects.
#[allow(clippy::too_many_lines)]
fn parameters_table(bodies: TileBodies<'_>, editable: bool, cx: &mut gpui::App) -> Stateful<Div> {
    let (split, sort) = {
        let table = bodies.table.read(cx);
        (table.split, table.sort)
    };
    let stats = bodies.viewer.read(cx).stats();
    let rows = sort_rows(
        parameter_rows(bodies.project, bodies.version, stats.as_ref()),
        sort,
    );
    let table = bodies.table.clone();
    let project_id = bodies.project.id.clone();
    let renamable = editable && bodies.version.is_some();
    let editing_file = bodies.version.filter(|version| {
        bodies
            .version_rename
            .is_some_and(|(id, _)| id == version.id.as_str())
    });
    let editing_label = bodies.version.filter(|version| {
        bodies
            .version_label_edit
            .is_some_and(|(id, _)| id == version.id.as_str())
    });
    let editors = bodies.editors;

    div()
        .id("project-parameter-table")
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .min_h(px(0.0))
        .on_drag_move::<ColumnDrag>({
            let table = table.clone();
            move |event, _, cx| {
                let width = f32::from(event.bounds.size.width);
                let x = f32::from(event.event.position.x - event.bounds.origin.x);
                table.update(cx, |table, cx| {
                    table.drag_to(x, width);
                    cx.notify();
                });
            }
        })
        .child(parameters_header(split, sort, &table))
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .overflow_hidden()
                .child(parameter_filler(rows.len()))
                .child(
                    div()
                        .id("project-parameter-rows")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .children(rows.iter().enumerate().map(|(index, (name, value))| {
                            match bodies.version {
                                Some(version) if renamable && *name == FILE_PARAMETER => {
                                    let file = match (editing_file, bodies.version_rename) {
                                        (Some(editing), Some((_, input))) => {
                                            let (_, extension) =
                                                shared::validation::split_ifc_filename(
                                                    &editing.filename,
                                                );
                                            FileValue::Editing { input, extension }
                                        }
                                        _ => FileValue::Stored(value),
                                    };
                                    parameter_file_row(
                                        cx,
                                        index,
                                        split,
                                        &project_id,
                                        &version.id,
                                        file,
                                        editors.file_focus,
                                    )
                                }
                                Some(version) if renamable && *name == VERSION_PARAMETER => {
                                    let label = match (editing_label, bodies.version_label_edit) {
                                        (Some(editing), Some((_, input))) => LabelValue::Editing {
                                            input,
                                            version: &editing.version,
                                        },
                                        _ => LabelValue::Stored {
                                            label: value,
                                            version: &version.version,
                                        },
                                    };
                                    parameter_label_row(
                                        cx,
                                        index,
                                        split,
                                        &project_id,
                                        &version.id,
                                        label,
                                        editors.label_focus,
                                    )
                                }
                                _ => parameter_row(index, name, value, split),
                            }
                        })),
                ),
        )
        .child(parameters_divider(split))
}

/// Builds the parameters table's header row.
///
/// Each column header is a button: clicking it sorts by that column, and
/// clicking the active one reverses the order. A chevron shows which column is
/// sorted and in which direction.
fn parameters_header(
    split: f32,
    sort: Option<ParameterSort>,
    table: &Entity<ParameterTable>,
) -> Div {
    let header = |column: SortColumn, text: &'static str| {
        let id = ElementId::Name(format!("project-parameter-head-{text}").into());
        let active = sort.filter(|sort| sort.column == column);
        let table = table.clone();
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(4.0))
            .min_w(px(0.0))
            .px(px(8.0))
            .cursor(CursorStyle::PointingHand)
            .text_size(px(PARAMETER_HEADER_TEXT_SIZE))
            .font_weight(FontWeight::BOLD)
            .text_color(if active.is_some() {
                theme::PRIMARY
            } else {
                theme::TERTIARY
            })
            .child(text)
            .children(active.map(|sort| {
                let arrow = if sort.ascending {
                    chevron_up()
                } else {
                    chevron_down()
                };
                arrow.size(px(12.0)).text_color(theme::PRIMARY)
            }))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                table.update(cx, |table, cx| {
                    table.toggle_sort(column);
                    cx.notify();
                });
            })
    };

    div()
        .flex()
        .flex_shrink_0()
        .h(px(PARAMETER_HEADER_HEIGHT))
        .bg(theme::RULE.opacity(0.16))
        .border_b_1()
        .border_color(theme::RULE.opacity(0.3))
        .child(
            header(SortColumn::Key, "Key")
                .w(relative(split))
                .flex_shrink_0(),
        )
        .child(header(SortColumn::Value, "Value").flex_1())
}

/// Builds one parameters table row; odd rows carry a tint so the rows read as
/// alternating bands.
fn parameter_row(index: usize, name: &str, value: &str, split: f32) -> Div {
    let background = if index % 2 == 0 {
        gpui::transparent_black()
    } else {
        theme::RULE.opacity(0.10).into()
    };
    let cell = |text: String| {
        div()
            .flex()
            .items_center()
            .min_w(px(0.0))
            .px(px(8.0))
            .truncate()
            .text_size(px(PARAMETER_TEXT_SIZE))
            .child(text)
    };

    div()
        .flex()
        .flex_shrink_0()
        .h(px(PARAMETER_ROW_HEIGHT))
        .bg(background)
        .child(
            cell(name.to_owned())
                .w(relative(split))
                .flex_shrink_0()
                .text_color(theme::TERTIARY),
        )
        .child(cell(value.to_owned()).flex_1().text_color(theme::SECONDARY))
}

/// What the File row shows: the stored name, or the name being edited.
#[derive(Clone, Copy)]
enum FileValue<'a> {
    /// The stored filename, which a click offers to rename.
    Stored(&'a str),
    /// The inline editor, beside the extension kept out of it.
    Editing {
        /// The filename input, already holding the stem.
        input: &'a Entity<InputState>,
        /// The extension shown after the input, which the user cannot edit.
        extension: &'a str,
    },
}

/// Builds the File row, whose value opens a filename editor when clicked.
///
/// The editor sits beside a non-editable extension, so the extension is never
/// retyped and cannot drift from the one the viewer loads.
fn parameter_file_row(
    cx: &mut gpui::App,
    index: usize,
    split: f32,
    project_id: &str,
    version_id: &str,
    value: FileValue<'_>,
    file_focus: &RefCell<Option<FocusHandle>>,
) -> Div {
    let background = if index % 2 == 0 {
        gpui::transparent_black()
    } else {
        theme::RULE.opacity(0.10).into()
    };
    let key = div()
        .flex()
        .items_center()
        .min_w(px(0.0))
        .px(px(8.0))
        .truncate()
        .text_size(px(PARAMETER_TEXT_SIZE))
        .text_color(theme::TERTIARY)
        .child(FILE_PARAMETER)
        .w(relative(split))
        .flex_shrink_0();

    div()
        .flex()
        .flex_shrink_0()
        .h(px(PARAMETER_ROW_HEIGHT))
        .bg(background)
        .child(key)
        .child(match value {
            FileValue::Stored(filename) => {
                file_value_cell(cx, index, project_id, version_id, filename).into_any_element()
            }
            FileValue::Editing { input, extension } => {
                file_edit_cell(cx, version_id, input, extension, file_focus).into_any_element()
            }
        })
}

/// Builds the File row's value while it is not being edited.
fn file_value_cell(
    cx: &mut gpui::App,
    index: usize,
    project_id: &str,
    version_id: &str,
    filename: &str,
) -> Stateful<Div> {
    let project_id = project_id.to_owned();
    let version_id = version_id.to_owned();
    let filename = filename.to_owned();
    let cell = div()
        .id(ElementId::Name(
            format!("project-parameter-file-{index}").into(),
        ))
        .flex()
        .items_center()
        .min_w(px(0.0))
        .px(px(8.0))
        .truncate()
        .cursor(CursorStyle::PointingHand)
        .text_size(px(PARAMETER_TEXT_SIZE))
        .text_color(theme::SECONDARY)
        .child(filename.clone())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let (project_id, version_id, filename) =
                (project_id.clone(), version_id.clone(), filename.clone());
            root.update(cx, move |root, cx| {
                root.start_version_rename(project_id, version_id, &filename, window, cx);
            });
        });
    with_tooltip(cell, "Rename this file", Position::Top, None, cx)
}

/// Builds the File row's value while it is being edited.
///
/// The editor carries no buttons: Enter or a press elsewhere saves it, and
/// Escape cancels, so the row shows only the field and the fixed extension.
fn file_edit_cell(
    cx: &gpui::App,
    version_id: &str,
    input: &Entity<InputState>,
    extension: &str,
    file_focus: &RefCell<Option<FocusHandle>>,
) -> Div {
    *file_focus.borrow_mut() = Some(input.focus_handle(cx));
    div()
        .flex()
        .items_center()
        .min_w(px(0.0))
        .flex_1()
        .h(px(PARAMETER_ROW_HEIGHT))
        .px(px(8.0))
        .gap(px(2.0))
        .text_size(px(PARAMETER_TEXT_SIZE))
        .text_color(theme::SECONDARY)
        .child(
            div()
                .id(ElementId::Name(
                    format!("project-parameter-file-edit-{version_id}").into(),
                ))
                .flex_1()
                .min_w(px(0.0))
                .child(Input::new(input)),
        )
        .child(div().flex_shrink_0().child(extension.to_owned()))
}

/// What the Version row shows: the stored number, or the one being edited.
#[derive(Clone, Copy)]
enum LabelValue<'a> {
    /// The stored label to display, plus the raw number a click offers to edit.
    Stored { label: &'a str, version: &'a str },
    /// The inline editor.
    Editing {
        /// The version-number input, already holding the number.
        input: &'a Entity<InputState>,
        /// The stored number, shown nowhere but kept for reference.
        version: &'a str,
    },
}

/// Builds the Version row, whose value opens a number editor when clicked.
fn parameter_label_row(
    cx: &mut gpui::App,
    index: usize,
    split: f32,
    project_id: &str,
    version_id: &str,
    value: LabelValue<'_>,
    label_focus: &RefCell<Option<FocusHandle>>,
) -> Div {
    let background = if index % 2 == 0 {
        gpui::transparent_black()
    } else {
        theme::RULE.opacity(0.10).into()
    };
    let key = div()
        .flex()
        .items_center()
        .min_w(px(0.0))
        .px(px(8.0))
        .truncate()
        .text_size(px(PARAMETER_TEXT_SIZE))
        .text_color(theme::TERTIARY)
        .child(VERSION_PARAMETER)
        .w(relative(split))
        .flex_shrink_0();

    div()
        .flex()
        .flex_shrink_0()
        .h(px(PARAMETER_ROW_HEIGHT))
        .bg(background)
        .child(key)
        .child(match value {
            LabelValue::Stored { label, version } => {
                label_value_cell(cx, index, project_id, version_id, label, version)
                    .into_any_element()
            }
            LabelValue::Editing { input, version } => {
                label_edit_cell(cx, version_id, input, version, label_focus).into_any_element()
            }
        })
}

/// Builds the Version row's value while it is not being edited.
fn label_value_cell(
    cx: &mut gpui::App,
    index: usize,
    project_id: &str,
    version_id: &str,
    label: &str,
    raw_version: &str,
) -> Stateful<Div> {
    let project_id = project_id.to_owned();
    let version_id = version_id.to_owned();
    let raw_version = raw_version.to_owned();
    let cell = div()
        .id(ElementId::Name(
            format!("project-parameter-version-{index}").into(),
        ))
        .flex()
        .items_center()
        .min_w(px(0.0))
        .px(px(8.0))
        .truncate()
        .cursor(CursorStyle::PointingHand)
        .text_size(px(PARAMETER_TEXT_SIZE))
        .text_color(theme::SECONDARY)
        .child(label.to_owned())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let (project_id, version_id, version) =
                (project_id.clone(), version_id.clone(), raw_version.clone());
            root.update(cx, move |root, cx| {
                root.start_version_label_edit(project_id, version_id, &version, window, cx);
            });
        });
    with_tooltip(cell, "Rename this version", Position::Top, None, cx)
}

/// Builds the Version row's value while it is being edited.
///
/// The editor carries no buttons: Enter or a press elsewhere saves it, and
/// Escape cancels, so the row shows only the field.
fn label_edit_cell(
    cx: &gpui::App,
    version_id: &str,
    input: &Entity<InputState>,
    _version: &str,
    label_focus: &RefCell<Option<FocusHandle>>,
) -> Div {
    *label_focus.borrow_mut() = Some(input.focus_handle(cx));
    div()
        .flex()
        .items_center()
        .min_w(px(0.0))
        .flex_1()
        .h(px(PARAMETER_ROW_HEIGHT))
        .px(px(8.0))
        .text_size(px(PARAMETER_TEXT_SIZE))
        .text_color(theme::SECONDARY)
        .child(
            div()
                .id(ElementId::Name(
                    format!("project-parameter-version-edit-{version_id}").into(),
                ))
                .flex_1()
                .min_w(px(0.0))
                .child(Input::new(input)),
        )
}

/// Builds the empty bands that continue the table's striping below its last
/// row, filling whatever height the tile has left.
fn parameter_filler(first_row: usize) -> Canvas<Bounds<Pixels>> {
    canvas(
        |bounds, _, _| bounds,
        move |_, bounds, window, _| paint_filler_rows(bounds, first_row, window),
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left_0()
    .right_0()
}

/// Paints the alternating bands below the table's last row.
///
/// The bands start on the grid line where the rows end, so the parity carries
/// on from `first_row` and the pattern lines up with the rows above. Rows that
/// overflow their tile paint over the whole body, leaving nothing to fill.
fn paint_filler_rows(bounds: Bounds<Pixels>, first_row: usize, window: &mut Window) {
    let bottom = bounds.origin.y + bounds.size.height;
    let mut top = bounds.origin.y + px(PARAMETER_ROW_HEIGHT) * first_row;
    let mut index = first_row;
    while top < bottom {
        if index % 2 == 1 {
            let stripe_bottom = (top + px(PARAMETER_ROW_HEIGHT)).min(bottom);
            window.paint_quad(quad(
                Bounds::new(
                    point(bounds.origin.x, top),
                    size(bounds.size.width, stripe_bottom - top),
                ),
                px(0.0),
                theme::RULE.opacity(0.10),
                px(0.0),
                gpui::transparent_black(),
                BorderStyle::default(),
            ));
        }
        top += px(PARAMETER_ROW_HEIGHT);
        index += 1;
    }
}

/// Builds the draggable divider between the parameters table's columns.
///
/// The grab is wider than the hairline it draws so the 1px seam is still easy
/// to catch with the pointer.
fn parameters_divider(split: f32) -> Stateful<Div> {
    div()
        .id("project-parameter-divider")
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(split))
        .ml(px(-PARAMETER_DIVIDER_GRAB / 2.0))
        .flex()
        .justify_center()
        .w(px(PARAMETER_DIVIDER_GRAB))
        .cursor(CursorStyle::ResizeLeftRight)
        .on_drag(ColumnDrag, |_, _, _, cx| cx.new(|_| gpui::EmptyView))
        .child(div().w(px(1.0)).h_full().bg(theme::RULE.opacity(0.5)))
}

/// The name-value rows the parameter table shows for `project`.
///
/// A version, when one has loaded, supplies the model's file, size, and upload
/// time; the project itself supplies the remaining rows.
fn parameter_rows(
    project: &Project,
    version: Option<&ProjectVersion>,
    stats: Option<&ModelStats>,
) -> Vec<(&'static str, String)> {
    let file = version.map_or_else(|| "—".to_owned(), |version| version.filename.clone());
    let label = version.map_or_else(|| "—".to_owned(), version_label);
    let size = version.map_or_else(
        || "—".to_owned(),
        |version| format_file_size(version.file_size),
    );
    let uploaded = version.map_or_else(
        || "—".to_owned(),
        |version| format_time_full(parse_rfc3339(&version.created_at)),
    );
    // The geometry rows come from what the viewer draws, so they stay unknown
    // until a model is loaded rather than showing a misleading zero.
    let count = |value: Option<usize>| {
        value.map_or_else(|| "—".to_owned(), |n| format_number_full(n as u64))
    };
    let extent = stats.map_or_else(
        || "—".to_owned(),
        |stats| {
            stats
                .size
                .iter()
                .map(|axis| format!("{axis:.2}"))
                .collect::<Vec<_>>()
                .join(" × ")
        },
    );

    vec![
        ("File", file),
        ("Version", label),
        ("Size", size),
        ("Uploaded", uploaded),
        ("Objects", count(stats.map(|stats| stats.objects))),
        ("Vertices", count(stats.map(|stats| stats.vertices))),
        ("Triangles", count(stats.map(|stats| stats.triangles))),
        ("Dimensions", extent),
        ("Downloads", format_number(project.downloads)),
        ("Author", project.author.clone()),
        ("Status", project.mode().display_name().to_owned()),
        (
            "Updated",
            format_time_full(parse_rfc3339(&project.timestamp)),
        ),
    ]
}

/// Orders `rows` by `sort`, leaving them untouched when no column is chosen.
///
/// Both columns are plain text, so a case-insensitive comparison reads the way
/// the rows look; ties keep their natural order so the sort is stable.
fn sort_rows(
    mut rows: Vec<(&'static str, String)>,
    sort: Option<ParameterSort>,
) -> Vec<(&'static str, String)> {
    let Some(sort) = sort else {
        return rows;
    };
    rows.sort_by(|(left_name, left_value), (right_name, right_value)| {
        let (left, right) = match sort.column {
            SortColumn::Key => (*left_name, *right_name),
            SortColumn::Value => (left_value.as_str(), right_value.as_str()),
        };
        let order = left.to_lowercase().cmp(&right.to_lowercase());
        if sort.ascending {
            order
        } else {
            order.reverse()
        }
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    /// The pane bounds the drag tests operate in, in pixels.
    fn pane() -> Bounds<Pixels> {
        Bounds::new(point(px(0.0), px(0.0)), size(px(800.0), px(600.0)))
    }

    /// Builds the default layout with a drag on one tile starting at the
    /// pane's top-left corner.
    fn dragging(index: usize, mode: DragMode) -> TileLayout {
        TileLayout {
            drag: Some(ActiveDrag {
                index,
                mode,
                last_pointer: point(px(0.0), px(0.0)),
                target: None,
            }),
            ..TileLayout::default()
        }
    }

    /// Asserts four rectangle fractions match within floating-point noise.
    fn assert_rect(rect: TileRect, left: f32, top: f32, width: f32, height: f32) {
        assert_close(rect.left, left);
        assert_close(rect.top, top);
        assert_close(rect.width, width);
        assert_close(rect.height, height);
    }

    /// Asserts two fractions match within floating-point noise.
    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn dragging_into_an_edge_marks_the_dock_zone() {
        let mut layout = dragging(1, DragMode::Move);
        let drag = TileDrag {
            index: 1,
            mode: DragMode::Move,
        };

        layout.drag_to(drag, point(px(40.0), px(300.0)), pane());
        assert_eq!(
            layout.drag.as_ref().and_then(|drag| drag.target),
            Some(DropTarget::Dock(DockZone::Left))
        );

        layout.drag_to(drag, point(px(20.0), px(20.0)), pane());
        assert_eq!(
            layout.drag.as_ref().and_then(|drag| drag.target),
            Some(DropTarget::Dock(DockZone::TopLeft))
        );

        layout.drag_to(drag, point(px(400.0), px(300.0)), pane());
        assert_eq!(
            layout.drag.as_ref().and_then(|drag| drag.target),
            Some(DropTarget::Swap(0))
        );
    }

    #[test]
    fn dragging_over_itself_has_no_drop_target() {
        let mut layout = dragging(0, DragMode::Move);
        let drag = TileDrag {
            index: 0,
            mode: DragMode::Move,
        };

        layout.drag_to(drag, point(px(400.0), px(300.0)), pane());

        assert_eq!(layout.drag.as_ref().and_then(|drag| drag.target), None);
    }

    #[test]
    fn docking_a_corner_fills_the_rest_with_the_other_tiles() {
        let mut layout = TileLayout::default();

        layout.dock(2, DockZone::TopLeft);

        assert_rect(layout.tiles[2].rect, 0.0, 0.0, 0.5, 0.5);
        assert_rect(layout.tiles[0].rect, 0.5, 0.0, 0.5, 0.5);
        assert_rect(layout.tiles[1].rect, 0.0, 0.5, 1.0, 0.5);
    }

    #[test]
    fn swapping_tiles_exchanges_their_rectangles() {
        let mut layout = TileLayout::default();
        let first = layout.tiles[0].rect;
        let last = layout.tiles[2].rect;

        layout.swap(0, 2);

        assert_rect(
            layout.tiles[0].rect,
            last.left,
            last.top,
            last.width,
            last.height,
        );
        assert_rect(
            layout.tiles[2].rect,
            first.left,
            first.top,
            first.width,
            first.height,
        );
    }

    #[test]
    fn docking_left_hands_the_rest_of_the_pane_to_the_other_tiles() {
        let mut layout = TileLayout::default();

        layout.dock(2, DockZone::Left);

        assert_rect(layout.tiles[2].rect, 0.0, 0.0, 0.5, 1.0);
        assert_rect(layout.tiles[0].rect, 0.5, 0.0, 0.5, 0.5);
        assert_rect(layout.tiles[1].rect, 0.5, 0.5, 0.5, 0.5);
    }

    #[test]
    fn docking_top_splits_the_bottom_half_between_the_others() {
        let mut layout = TileLayout::default();

        layout.dock(0, DockZone::Top);

        assert_rect(layout.tiles[0].rect, 0.0, 0.0, 1.0, 0.5);
        assert_rect(layout.tiles[1].rect, 0.0, 0.5, 0.5, 0.5);
        assert_rect(layout.tiles[2].rect, 0.5, 0.5, 0.5, 0.5);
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

    /// A project carrying the fields the parameter table reads.
    fn sample_project() -> Project {
        Project {
            id: "p1".to_owned(),
            title: "Gearbox".to_owned(),
            author: "TrailBlazer".to_owned(),
            author_id: "a1".to_owned(),
            author_username: "trailblazer".to_owned(),
            collaborator_ids: Vec::new(),
            tags: Vec::new(),
            downloads: 1_200,
            favorites: Vec::new(),
            draft: 1,
            timestamp: "2024-01-15T12:00:00Z".to_owned(),
            versions: Vec::new(),
        }
    }

    /// A version carrying the fields the parameter table reads.
    fn sample_version() -> ProjectVersion {
        ProjectVersion {
            id: "v1".to_owned(),
            project_id: "p1".to_owned(),
            filename: "gearbox.ifc".to_owned(),
            ifc_key: "ifcs/v1/gearbox.ifc".to_owned(),
            created_at: "2024-01-15T12:00:00Z".to_owned(),
            file_size: 2_048,
            version: "1.2.0".to_owned(),
            downloads: 0,
        }
    }

    #[test]
    fn parameter_rows_describe_the_selected_version() {
        let rows = parameter_rows(&sample_project(), Some(&sample_version()), None);

        let labels: Vec<&str> = rows.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            labels,
            vec![
                "File",
                "Version",
                "Size",
                "Uploaded",
                "Objects",
                "Vertices",
                "Triangles",
                "Dimensions",
                "Downloads",
                "Author",
                "Status",
                "Updated"
            ]
        );
        assert_eq!(rows[0].1, "gearbox.ifc");
        assert_eq!(rows[1].1, "v1.2.0");
        assert_eq!(rows[2].1, "2.0 KB");
        assert_eq!(rows[8].1, "1.2k");
        assert_eq!(rows[9].1, "TrailBlazer");
        assert_eq!(rows[10].1, "Draft");
    }

    #[test]
    fn geometry_rows_stay_blank_until_a_model_loads() {
        let rows = parameter_rows(&sample_project(), Some(&sample_version()), None);
        for label in ["Objects", "Vertices", "Triangles", "Dimensions"] {
            assert_eq!(
                row_value(&rows, label),
                "—",
                "{label} reads blank with no model"
            );
        }
    }

    #[test]
    fn geometry_rows_report_the_drawn_model() {
        let stats = ModelStats {
            objects: 12,
            vertices: 1_234_567,
            triangles: 605_000,
            size: [42.0, 18.5, 7.25],
        };
        let rows = parameter_rows(&sample_project(), Some(&sample_version()), Some(&stats));

        assert_eq!(row_value(&rows, "Objects"), "12");
        assert_eq!(row_value(&rows, "Vertices"), "1.234.567");
        assert_eq!(row_value(&rows, "Triangles"), "605.000");
        assert_eq!(row_value(&rows, "Dimensions"), "42.00 × 18.50 × 7.25");
    }

    /// Returns a row's value by label, failing the test if the row is missing.
    fn row_value(rows: &[(&'static str, String)], label: &str) -> String {
        rows.iter()
            .find(|(name, _)| *name == label)
            .map_or_else(|| panic!("missing {label} row"), |(_, value)| value.clone())
    }

    #[test]
    fn parameter_rows_fall_back_when_no_version_is_loaded() {
        let rows = parameter_rows(&sample_project(), None, None);

        for row in &rows[..4] {
            assert_eq!(row.1, "—");
        }
    }

    #[test]
    fn sorting_by_key_orders_labels_case_insensitively() {
        let rows = vec![("Version", "v1".to_owned()), ("author", "a".to_owned())];
        let sort = Some(ParameterSort {
            column: SortColumn::Key,
            ascending: true,
        });
        let names: Vec<&str> = sort_rows(rows, sort)
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(names, vec!["author", "Version"]);
    }

    #[test]
    fn sorting_by_value_descends_when_asked() {
        let rows = vec![("A", "alpha".to_owned()), ("B", "zulu".to_owned())];
        let sort = Some(ParameterSort {
            column: SortColumn::Value,
            ascending: false,
        });
        let names: Vec<&str> = sort_rows(rows, sort)
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(names, vec!["B", "A"]);
    }

    #[test]
    fn no_sort_keeps_the_natural_order() {
        let rows = parameter_rows(&sample_project(), Some(&sample_version()), None);
        let sorted = sort_rows(rows.clone(), None);
        assert_eq!(sorted, rows);
    }

    #[test]
    fn toggling_the_same_column_reverses_it() {
        let mut table = ParameterTable::default();
        table.toggle_sort(SortColumn::Key);
        assert_eq!(
            table.sort,
            Some(ParameterSort {
                column: SortColumn::Key,
                ascending: true,
            })
        );
        table.toggle_sort(SortColumn::Key);
        assert_eq!(
            table.sort,
            Some(ParameterSort {
                column: SortColumn::Key,
                ascending: false,
            })
        );
        table.toggle_sort(SortColumn::Value);
        assert_eq!(
            table.sort,
            Some(ParameterSort {
                column: SortColumn::Value,
                ascending: true,
            })
        );
    }

    #[test]
    fn parameter_split_follows_the_pointer() {
        let mut table = ParameterTable::default();

        table.drag_to(320.0, 800.0);

        assert_close(table.split, 0.4);
    }

    #[test]
    fn parameter_split_stops_at_the_column_minimum() {
        let mut table = ParameterTable::default();

        table.drag_to(-100.0, 800.0);
        assert_close(table.split, MIN_PARAMETER_COLUMN / 800.0);

        table.drag_to(900.0, 800.0);
        assert_close(table.split, 1.0 - MIN_PARAMETER_COLUMN / 800.0);

        table.drag_to(100.0, 0.0);
        assert_close(table.split, 1.0 - MIN_PARAMETER_COLUMN / 800.0);
    }
}
