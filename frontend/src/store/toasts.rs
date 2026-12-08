//! Slice of app state for the transient toast.

use std::time::Duration;

/// How long a toast stays on screen.
pub(crate) const TOAST_DURATION: Duration = Duration::from_millis(1_500);

/// The single global toast.
#[derive(Debug, Default)]
pub(crate) struct Toasts {
    /// Text shown in the toast, kept after it hides so it can fade out.
    message: String,
    /// Whether the toast is currently visible.
    visible: bool,
}

impl Toasts {
    /// Text shown in the toast.
    #[must_use]
    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    /// Whether the toast is currently visible.
    #[must_use]
    pub(crate) fn is_visible(&self) -> bool {
        self.visible
    }

    /// Shows a toast with `message`, replacing any that is already visible.
    ///
    /// Hiding is the caller's job, since the delay belongs to whoever can
    /// schedule a task against the window.
    pub(crate) fn show(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.visible = true;
    }

    /// Hides the toast, keeping its text for the fade-out.
    pub(crate) fn hide(&mut self) {
        self.visible = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_hidden() {
        let toasts = Toasts::default();
        assert!(!toasts.is_visible());
        assert_eq!(toasts.message(), "");
    }

    #[test]
    fn show_then_hide_keeps_the_message() {
        let mut toasts = Toasts::default();
        toasts.show("Copied");
        assert!(toasts.is_visible());
        assert_eq!(toasts.message(), "Copied");

        toasts.hide();
        assert!(!toasts.is_visible());
        assert_eq!(toasts.message(), "Copied");
    }

    #[test]
    fn showing_again_replaces_the_message() {
        let mut toasts = Toasts::default();
        toasts.show("First");
        toasts.show("Second");
        assert_eq!(toasts.message(), "Second");
    }
}
