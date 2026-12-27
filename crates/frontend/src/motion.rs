//! Browser motion preferences.

use std::time::Duration;

/// Returns whether the browser asks for reduced motion.
///
/// The preference is read once and cached; the app does not currently listen
/// for live changes to the OS setting.
#[cfg(target_family = "wasm")]
pub(crate) fn reduced_motion() -> bool {
    use std::sync::OnceLock;

    static REDUCED: OnceLock<bool> = OnceLock::new();
    *REDUCED.get_or_init(|| {
        web_sys::window()
            .and_then(|window| {
                window
                    .match_media("(prefers-reduced-motion: reduce)")
                    .ok()
                    .flatten()
            })
            .is_some_and(|query| query.matches())
    })
}

/// Returns whether the browser asks for reduced motion.
#[cfg(not(target_family = "wasm"))]
pub(crate) const fn reduced_motion() -> bool {
    false
}

/// Returns `standard`, or a near-instant duration under reduced motion.
///
/// A one-frame duration keeps transition state machines valid while removing
/// the perceptible animation.
pub(crate) fn duration(standard: Duration) -> Duration {
    if reduced_motion() {
        Duration::from_millis(1)
    } else {
        standard
    }
}

/// Returns `standard`, or no delay under reduced motion.
pub(crate) fn delay(standard: Duration) -> Duration {
    if reduced_motion() {
        Duration::ZERO
    } else {
        standard
    }
}
