//! Saved viewer camera and theme state.
//!
//! Persistence and settings entry points gain callers as the GPUI host is wired
//! up, so dead-code analysis stays quiet until then.

#![allow(dead_code)]

/// Serializable camera/theme snapshot used to persist the viewer state.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct ViewState {
    /// World-space camera position, in scene units.
    pub(crate) eye: [f32; 3],
    /// World-space point the camera looks at, in scene units.
    pub(crate) target: [f32; 3],
    /// World-space up vector that fixes the camera roll; typically `[0, 1, 0]`.
    pub(crate) up: [f32; 3],
    /// Background/lighting theme the scene was captured with.
    pub(crate) theme: ViewerTheme,
}

impl ViewState {
    /// Serializes the state to a JSON object suitable for storage.
    ///
    /// Returns an empty string if serialization fails, which cannot happen for
    /// this fixed-shape struct.
    pub(crate) fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Parses a state previously produced by [`Self::to_json`].
    ///
    /// Returns `None` when the input is not valid JSON or does not match the
    /// expected shape, for example after a storage schema change.
    pub(crate) fn from_json(json: &str) -> Option<Self> {
        serde_json::from_str(json).ok()
    }
}

/// Viewer background/lighting theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ViewerTheme {
    /// Dark background and lighting, the default viewer look.
    #[default]
    Dark,
    /// Light background and lighting, suited to printing-style previews.
    Light,
}

/// How the viewer's background is painted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SkyboxMode {
    /// A generated sky with a warm sun highlight, the default look.
    #[default]
    Sky,
    /// A plain, bright background suited to printing-style previews.
    Light,
    /// A plain, dim background that keeps dark models readable.
    Dark,
}

impl SkyboxMode {
    /// Every mode, in the order the settings dropdown lists them.
    pub(crate) const ALL: [Self; 3] = [Self::Sky, Self::Light, Self::Dark];

    /// Stable slug stored in the `viewer_preferences` JSON blob.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Sky => "sky",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Resolves a stored slug back to a mode.
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

    /// Human-readable label shown in the settings dropdown.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Sky => "Sky",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    /// Whether the mode paints a generated sky instead of a flat colour.
    pub(crate) const fn draws_sky(self) -> bool {
        matches!(self, Self::Sky)
    }

    /// The flat background colour used when no sky is drawn, as an
    /// `[r, g, b]` triple of channels in `[0, 1]`.
    ///
    /// [`Self::Sky`] returns the sky map's tint, which is only used if the sky
    /// fails to build.
    pub(crate) fn tint(self) -> [f32; 3] {
        match self {
            Self::Sky => [1.0, 1.0, 1.0],
            Self::Light => [0.92, 0.94, 0.97],
            Self::Dark => [0.14, 0.16, 0.20],
        }
    }
}

/// Direction from which the camera should look at the scene center.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewDirection {
    /// Looking along `-Z` toward the scene center.
    Front,
    /// Looking along `+Z` toward the scene center.
    Back,
    /// Looking along `+X` toward the scene center.
    Left,
    /// Looking along `-X` toward the scene center.
    Right,
    /// Looking down the `-Y` axis from above the scene.
    Top,
    /// Looking up the `+Y` axis from below the scene.
    Bottom,
    /// Diagonal between [`Self::Front`] and [`Self::Right`].
    FrontRight,
    /// Diagonal between [`Self::Back`] and [`Self::Right`].
    BackRight,
    /// Diagonal between [`Self::Back`] and [`Self::Left`].
    BackLeft,
    /// Diagonal between [`Self::Front`] and [`Self::Left`].
    FrontLeft,
}

impl ViewDirection {
    /// Human-readable label shown in the gizmo tooltip.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Front => "Front",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::FrontRight => "Front-Right",
            Self::BackRight => "Back-Right",
            Self::BackLeft => "Back-Left",
            Self::FrontLeft => "Front-Left",
        }
    }

    /// Computes the world-space eye offset and up vector for this direction.
    ///
    /// `distance` is the distance from the scene center to the camera eye.
    pub(crate) fn eye_and_up(self, distance: f32) -> (three_d_asset::Vec3, three_d_asset::Vec3) {
        use three_d_asset::vec3;
        let sqrt2_inv = 1.0 / 2.0_f32.sqrt();
        match self {
            Self::Front => (vec3(0.0, 0.0, distance), vec3(0.0, 1.0, 0.0)),
            Self::Back => (vec3(0.0, 0.0, -distance), vec3(0.0, 1.0, 0.0)),
            Self::Left => (vec3(-distance, 0.0, 0.0), vec3(0.0, 1.0, 0.0)),
            Self::Right => (vec3(distance, 0.0, 0.0), vec3(0.0, 1.0, 0.0)),
            Self::Top => (vec3(0.0, distance, 0.0), vec3(0.0, 0.0, -1.0)),
            Self::Bottom => (vec3(0.0, -distance, 0.0), vec3(0.0, 0.0, 1.0)),
            Self::FrontRight => (
                vec3(distance * sqrt2_inv, 0.0, distance * sqrt2_inv),
                vec3(0.0, 1.0, 0.0),
            ),
            Self::BackRight => (
                vec3(distance * sqrt2_inv, 0.0, -distance * sqrt2_inv),
                vec3(0.0, 1.0, 0.0),
            ),
            Self::BackLeft => (
                vec3(-distance * sqrt2_inv, 0.0, -distance * sqrt2_inv),
                vec3(0.0, 1.0, 0.0),
            ),
            Self::FrontLeft => (
                vec3(-distance * sqrt2_inv, 0.0, distance * sqrt2_inv),
                vec3(0.0, 1.0, 0.0),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skybox_mode_round_trips_through_its_id() {
        for mode in SkyboxMode::ALL {
            assert_eq!(SkyboxMode::from_id(mode.id()), Some(mode));
        }
        assert_eq!(SkyboxMode::from_id("retired_mode"), None);
        assert_eq!(SkyboxMode::default(), SkyboxMode::Sky);
    }

    #[test]
    fn skybox_mode_tints_get_progressively_darker() {
        let luma = |mode: SkyboxMode| mode.tint().iter().sum::<f32>();
        assert!(luma(SkyboxMode::Dark) < luma(SkyboxMode::Light));
        assert!(luma(SkyboxMode::Light) <= luma(SkyboxMode::Sky));
        assert!(SkyboxMode::ALL.iter().all(|mode| {
            mode.tint()
                .iter()
                .all(|channel| (0.0..=1.0).contains(channel))
        }));
    }

    #[test]
    fn only_the_sky_mode_draws_a_sky() {
        assert!(SkyboxMode::Sky.draws_sky());
        assert!(!SkyboxMode::Light.draws_sky());
        assert!(!SkyboxMode::Dark.draws_sky());
    }
}
