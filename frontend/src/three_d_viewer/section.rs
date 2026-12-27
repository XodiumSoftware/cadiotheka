//! The Cross section tile's cutting plane.
//!
//! The plane is stored in normalized form: an [`SectionAxis`], an `offset`
//! across that axis of the model's bounds, and whether the side the normal
//! points towards is the one that stays. Keeping it normalized lets the plane
//! survive a model or version change, where only the world-space bounds differ.

#![allow(dead_code)]

/// The world axis a [`SectionPlane`] cuts across.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SectionAxis {
    /// A plane perpendicular to the world X axis.
    X,
    /// A plane perpendicular to the world Y axis, the default.
    #[default]
    Y,
    /// A plane perpendicular to the world Z axis.
    Z,
}

impl SectionAxis {
    /// Every axis, in the order the tile header offers them.
    pub(crate) const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    /// The axis' human-readable label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }

    /// The index of this axis in a `[x, y, z]` triple.
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

/// A movable plane that hides the half of the model on its removed side.
///
/// The kept side is the one the plane's normal points towards. `offset` is
/// measured along [`Self::axis`] as a fraction of the model's bounds on that
/// axis, so `0.0` is the bounds' lower edge and `1.0` its upper edge.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SectionPlane {
    /// The world axis the plane is perpendicular to.
    pub(crate) axis: SectionAxis,
    /// Position along `axis`, as a fraction of the model's extent on it.
    pub(crate) offset: f32,
    /// Whether the kept side is swapped, so the normal points the other way.
    pub(crate) flipped: bool,
}

impl Default for SectionPlane {
    /// A horizontal plane at mid-height, the usual starting cut.
    fn default() -> Self {
        Self {
            axis: SectionAxis::default(),
            offset: 0.5,
            flipped: false,
        }
    }
}

impl SectionPlane {
    /// Returns `offset` clamped into the `0.0..=1.0` range the plane is defined on.
    ///
    /// A `NaN` offset cannot describe a position on the bounds, so it maps to
    /// the lower edge rather than poisoning the plane.
    #[must_use]
    pub(crate) fn clamped(offset: f32) -> f32 {
        if offset.is_nan() {
            return 0.0;
        }
        offset.clamp(0.0, 1.0)
    }

    /// Returns a copy of the plane with its offset clamped.
    #[must_use]
    pub(crate) fn clamp_offset(self) -> Self {
        Self {
            offset: Self::clamped(self.offset),
            ..self
        }
    }

    /// Fits the plane to `bounds` after a model or version change.
    ///
    /// The offset is normalized, so it needs no rescaling; only the clamp is
    /// applied, which repairs a hand-edited or otherwise out-of-range value.
    /// The axis and flip are the user's choice and are kept.
    #[must_use]
    pub(crate) fn fitted_to(self, _bounds: ([f32; 3], [f32; 3])) -> Self {
        self.clamp_offset()
    }

    /// The plane's world-space normal, pointing towards the kept side.
    ///
    /// The normal is a unit vector along the plane's axis, negated when the
    /// plane is flipped.
    #[must_use]
    pub(crate) fn normal(self) -> [f32; 3] {
        let mut normal = [0.0_f32; 3];
        normal[self.axis.index()] = if self.flipped { -1.0 } else { 1.0 };
        normal
    }

    /// The plane's world-space position on its axis, in scene units.
    ///
    /// `bounds` is the model's `(min, max)` box; the offset interpolates from
    /// `min` to `max` on the plane's axis. Degenerate bounds on that axis
    /// collapse the plane onto their single value.
    #[must_use]
    pub(crate) fn world_position(self, bounds: ([f32; 3], [f32; 3])) -> f32 {
        let (min, max) = bounds;
        let index = self.axis.index();
        let lower = min[index];
        let upper = max[index];
        lower + (upper - lower) * Self::clamped(self.offset)
    }

    /// The plane packed as a homogeneous `(normal, d)` where `dot(normal, point) - d`
    /// is positive on the kept side.
    ///
    /// This is the form the clipping shader consumes, so the kept-side test lives
    /// in one place instead of being restated in GLSL.
    #[must_use]
    pub(crate) fn clip_plane(self, bounds: ([f32; 3], [f32; 3])) -> [f32; 4] {
        let normal = self.normal();
        let position = self.world_position(bounds);
        let d = normal[self.axis.index()] * position;
        [normal[0], normal[1], normal[2], d]
    }

    /// Whether `point` survives the cut.
    ///
    /// This mirrors the shader's test exactly: a fragment is kept when
    /// `dot(normal, point) - d` is non-negative. It exists so the kept-side
    /// rule can be checked on the host, where the GLSL cannot run.
    #[must_use]
    pub(crate) fn keeps(self, bounds: ([f32; 3], [f32; 3]), point: [f32; 3]) -> bool {
        let clip = self.clip_plane(bounds);
        clip[0] * point[0] + clip[1] * point[1] + clip[2] * point[2] - clip[3] >= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `2 × 4 × 6` box whose corners make each axis' extent distinguishable.
    fn bounds() -> ([f32; 3], [f32; 3]) {
        ([-1.0, 0.0, 10.0], [1.0, 4.0, 16.0])
    }

    #[test]
    fn the_default_plane_is_a_mid_height_horizontal_cut() {
        let plane = SectionPlane::default();
        assert_eq!(plane.axis, SectionAxis::Y);
        assert_eq!(plane.offset, 0.5);
        assert!(!plane.flipped);
        assert_eq!(plane.world_position(bounds()), 2.0);
    }

    #[test]
    fn offsets_clamp_to_the_unit_range() {
        assert_eq!(SectionPlane::clamped(-3.0), 0.0);
        assert_eq!(SectionPlane::clamped(0.25), 0.25);
        assert_eq!(SectionPlane::clamped(9.0), 1.0);
    }

    #[test]
    fn a_nan_offset_maps_to_the_lower_edge() {
        assert_eq!(SectionPlane::clamped(f32::NAN), 0.0);
    }

    #[test]
    fn clamping_keeps_the_other_fields() {
        let plane = SectionPlane {
            axis: SectionAxis::Z,
            offset: 2.5,
            flipped: true,
        }
        .clamp_offset();
        assert_eq!(plane.offset, 1.0);
        assert_eq!(plane.axis, SectionAxis::Z);
        assert!(plane.flipped);
    }

    #[test]
    fn fitting_only_repairs_an_out_of_range_offset() {
        let plane = SectionPlane {
            axis: SectionAxis::X,
            offset: -1.0,
            flipped: false,
        };
        let fitted = plane.fitted_to(bounds());
        assert_eq!(fitted.offset, 0.0);
        assert_eq!(fitted.axis, SectionAxis::X);
        assert!(!fitted.flipped);
    }

    #[test]
    fn each_axis_maps_to_its_own_unit_normal() {
        let plane = SectionPlane::default();
        assert_eq!(
            SectionPlane {
                axis: SectionAxis::X,
                ..plane
            }
            .normal(),
            [1.0, 0.0, 0.0]
        );
        assert_eq!(
            SectionPlane {
                axis: SectionAxis::Y,
                ..plane
            }
            .normal(),
            [0.0, 1.0, 0.0]
        );
        assert_eq!(
            SectionPlane {
                axis: SectionAxis::Z,
                ..plane
            }
            .normal(),
            [0.0, 0.0, 1.0]
        );
    }

    #[test]
    fn flipping_points_the_normal_the_other_way() {
        let plane = SectionPlane {
            axis: SectionAxis::Z,
            offset: 0.5,
            flipped: true,
        };
        assert_eq!(plane.normal(), [0.0, 0.0, -1.0]);
    }

    #[test]
    fn world_position_interpolates_each_axis_extent() {
        let cases = [
            (SectionAxis::X, 0.0, -1.0),
            (SectionAxis::X, 1.0, 1.0),
            (SectionAxis::Y, 0.25, 1.0),
            (SectionAxis::Y, 1.0, 4.0),
            (SectionAxis::Z, 0.5, 13.0),
        ];
        for (axis, offset, expected) in cases {
            let plane = SectionPlane {
                axis,
                offset,
                flipped: false,
            };
            assert_eq!(plane.world_position(bounds()), expected, "{axis:?}");
        }
    }

    #[test]
    fn world_position_clamps_an_out_of_range_offset() {
        let plane = SectionPlane {
            axis: SectionAxis::Y,
            offset: 4.0,
            flipped: false,
        };
        assert_eq!(plane.world_position(bounds()), 4.0);
    }

    #[test]
    fn a_degenerate_axis_collapses_the_plane_onto_its_value() {
        let flat = ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
        let plane = SectionPlane {
            axis: SectionAxis::X,
            offset: 0.7,
            flipped: false,
        };
        assert_eq!(plane.world_position(flat), 0.0);
    }

    #[test]
    fn the_clip_plane_signs_the_kept_side_positive() {
        let plane = SectionPlane {
            axis: SectionAxis::Y,
            offset: 0.5,
            flipped: false,
        };
        let clip = plane.clip_plane(bounds());
        assert_eq!(clip, [0.0, 1.0, 0.0, 2.0]);
        assert!(clip[1] * 3.0 - clip[3] > 0.0, "above the cut is kept");
        assert!(clip[1] * 1.0 - clip[3] < 0.0, "below the cut is removed");
    }

    #[test]
    fn flipping_inverts_which_side_the_clip_plane_keeps() {
        let plane = SectionPlane {
            axis: SectionAxis::Y,
            offset: 0.5,
            flipped: true,
        };
        let clip = plane.clip_plane(bounds());
        assert_eq!(clip, [0.0, -1.0, 0.0, -2.0]);
        assert!(clip[1] * 1.0 - clip[3] > 0.0, "below the cut is kept");
        assert!(clip[1] * 3.0 - clip[3] < 0.0, "above the cut is removed");
    }

    #[test]
    fn section_plane_round_trips_through_json() {
        let plane = SectionPlane {
            axis: SectionAxis::X,
            offset: 0.125,
            flipped: true,
        };
        let Ok(json) = serde_json::to_string(&plane) else {
            panic!("the plane should serialize");
        };
        let Ok(restored) = serde_json::from_str::<SectionPlane>(&json) else {
            panic!("the serialized plane should deserialize");
        };
        assert_eq!(restored, plane);
    }

    #[test]
    fn the_axis_serializes_as_its_lowercase_name() {
        let Ok(json) = serde_json::to_string(&SectionAxis::X) else {
            panic!("the axis should serialize");
        };
        assert_eq!(json, "\"x\"");
    }

    #[test]
    fn keeps_agrees_with_the_packed_plane_on_every_axis() {
        for axis in SectionAxis::ALL {
            for flipped in [false, true] {
                let plane = SectionPlane {
                    axis,
                    offset: 0.5,
                    flipped,
                };
                let clip = plane.clip_plane(bounds());
                for point in sample_points() {
                    let dot = clip[0] * point[0] + clip[1] * point[1] + clip[2] * point[2];
                    assert_eq!(
                        plane.keeps(bounds(), point),
                        dot - clip[3] >= 0.0,
                        "{axis:?} flipped={flipped} at {point:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_kept_side_is_the_side_the_normal_points_to() {
        let plane = SectionPlane {
            axis: SectionAxis::Y,
            offset: 0.5,
            flipped: false,
        };
        assert!(
            plane.keeps(bounds(), [0.0, 3.0, 13.0]),
            "above the cut stays"
        );
        assert!(
            !plane.keeps(bounds(), [0.0, 1.0, 13.0]),
            "below is cut away"
        );
    }

    #[test]
    fn flipping_swaps_the_kept_side() {
        let plane = SectionPlane {
            axis: SectionAxis::Y,
            offset: 0.5,
            flipped: true,
        };
        assert!(!plane.keeps(bounds(), [0.0, 3.0, 13.0]));
        assert!(plane.keeps(bounds(), [0.0, 1.0, 13.0]));
    }

    #[test]
    fn each_axis_labels_itself_for_the_header() {
        let labels: Vec<&str> = SectionAxis::ALL.iter().map(|axis| axis.label()).collect();
        assert_eq!(labels, vec!["X", "Y", "Z"]);
    }

    #[test]
    fn a_point_exactly_on_the_plane_is_kept() {
        let plane = SectionPlane::default();
        assert!(plane.keeps(bounds(), [0.0, 2.0, 13.0]));
    }

    #[test]
    fn an_offset_at_the_floor_keeps_the_whole_model() {
        let at_floor = SectionPlane {
            offset: 0.0,
            ..SectionPlane::default()
        };
        assert!(at_floor.keeps(bounds(), [0.0, 4.0, 13.0]));
        assert!(at_floor.keeps(bounds(), [0.0, 3.0, 13.0]));
        assert!(
            !at_floor.keeps(bounds(), [0.0, -0.5, 13.0]),
            "below the floor is cut"
        );
    }

    #[test]
    fn an_offset_at_the_ceiling_discards_the_whole_model() {
        let at_ceiling = SectionPlane {
            offset: 1.0,
            ..SectionPlane::default()
        };
        assert!(!at_ceiling.keeps(bounds(), [0.0, 3.0, 13.0]));
        assert!(
            at_ceiling.keeps(bounds(), [0.0, 4.5, 13.0]),
            "above the ceiling stays"
        );
    }

    /// Points on both sides of, and on, the default cut.
    fn sample_points() -> Vec<[f32; 3]> {
        vec![
            [0.0, 0.0, 13.0],
            [0.0, 2.0, 13.0],
            [0.0, 4.0, 13.0],
            [-1.0, 3.5, 10.0],
            [1.0, 0.5, 16.0],
        ]
    }
}
