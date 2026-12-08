//! Keyboard shortcuts reported by buttons and dispatched from one listener.
//!
//! A [`Button::on_action`](crate::components::ui::button::Button::on_action)
//! both renders its keycap and states the shortcut. Stating it cannot register
//! a global binding, because `build` runs inside render and must stay pure.
//!
//! So the two jobs are split by time:
//!
//! - **Render** reports each visible shortcut here, through a plain
//!   thread-local. That touches no `App`, `Entity`, or global, so it does not
//!   re-borrow anything and render stays pure.
//! - **A single window listener** reads whatever was reported since the last
//!   frame and runs the matching handler on a key press.
//!
//! The registry is rebuilt each frame: the root view clears it at the top of
//! `render`, every button that actually painted fills it back in. A shortcut
//! whose button is not on screen is therefore inert, which is the visibility
//! rule scoping starts from.

use std::{cell::RefCell, rc::Rc};

use gpui::{App, Keystroke, KeystrokeEvent, Window};

use crate::components::ui::kbd::KeyCombo;

/// A shortcut's action.
pub(crate) type ShortcutHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// One reported shortcut: the keys that fire it and what they do.
struct Shortcut {
    /// Keys that trigger the handler.
    combo: KeyCombo,
    /// Action run on a match.
    handler: ShortcutHandler,
}

thread_local! {
    /// Shortcuts reported since the previous frame was cleared.
    static REGISTRY: RefCell<Vec<Shortcut>> = const { RefCell::new(Vec::new()) };
}

/// Empties the registry ahead of a render that repopulates it.
///
/// Called once at the top of the root view's `render`, so the report reflects
/// the tree about to be built rather than the previous one.
pub(crate) fn clear() {
    REGISTRY.with(|registry| registry.borrow_mut().clear());
}

/// Records a shortcut for the frame being built.
///
/// Called from [`Button`](crate::components::ui::button::Button)'s `build`.
/// Touches only the thread-local, never `App`, so it is safe inside render.
pub(crate) fn report(combo: KeyCombo, handler: ShortcutHandler) {
    REGISTRY.with(|registry| registry.borrow_mut().push(Shortcut { combo, handler }));
}

/// Runs the handler for `event`'s keystroke, if a reported shortcut matches.
///
/// When several shortcuts match, the most recently reported wins, so a control
/// built later in the tree takes precedence over one built earlier. Returns
/// whether a handler was scheduled.
///
/// The handler is deferred instead of run inline: keystroke observers fire
/// while the root entity is already being updated, and handlers route back
/// through `window.root()` plus `Entity::update`, which would re-enter it.
/// A deferred action runs once that update has finished.
pub(crate) fn dispatch(event: &KeystrokeEvent, window: &mut Window, cx: &mut App) -> bool {
    match matching(&event.keystroke) {
        Some(handler) => {
            window.defer(cx, move |window, cx| handler(window, cx));
            true
        }
        None => false,
    }
}

/// Finds the handler whose reported combo matches `keystroke`.
fn matching(keystroke: &Keystroke) -> Option<ShortcutHandler> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .iter()
            .rev()
            .find(|shortcut| shortcut.combo.matches(keystroke))
            .map(|shortcut| shortcut.handler.clone())
    })
}
