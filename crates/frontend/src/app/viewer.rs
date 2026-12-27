//! Project-modal viewer lifecycle.
//!
//! Saving and tearing down the Model tile's WebGL2 overlay as the project modal
//! closes. Camera state is account-scoped: each save merges the live view into
//! the signed-in account's viewer preferences and flushes it to the server.

use gpui::Context;

use crate::motion;
use crate::store::modals::Modal;

use super::{App, MODAL_FADE_DURATION};

impl App {
    /// Saves the camera and tears the overlay down when the project modal ends.
    ///
    /// `fade` keeps the canvas through the closing fade; a modal swap has no
    /// fade, so it shuts down immediately.
    pub(super) fn detach_project_viewer(&mut self, cx: &mut Context<Self>, fade: bool) {
        let Modal::Project { project_id } = self.store.modals.read(cx).active().clone() else {
            return;
        };
        self.save_viewer_state(&project_id, cx);
        if fade {
            Self::schedule_viewer_shutdown(cx);
        } else {
            self.model_viewer.update(cx, |viewer, _| viewer.shutdown());
            self.cross_viewer.update(cx, |viewer, _| viewer.shutdown());
        }
    }

    /// Saves the open project's camera into the account's viewer preferences.
    ///
    /// Writes are serialized and coalesced: at most one PUT is in flight, and a
    /// save that arrives during it only updates the pending blob the running
    /// save picks up next. The pending blob is cleared once a PUT succeeds, so a
    /// failed save stays pending and an unchanged close retries it instead of
    /// treating the local blob as already saved.
    fn save_viewer_state(&mut self, project_id: &str, cx: &mut Context<Self>) {
        let Some(state) = self.model_viewer.read(cx).view_state() else {
            return;
        };
        let Some(account) = self.store.current_user.read(cx).account() else {
            return;
        };
        let preferences = crate::three_d_viewer::state::with_saved_view(
            &account.viewer_preferences,
            project_id,
            &state,
        );
        if self.viewer_save_pending.is_none()
            && self.viewer_save_acknowledged.as_deref() == Some(preferences.as_str())
        {
            return;
        }

        self.store.current_user.update(cx, |user, cx| {
            user.set_viewer_preferences(preferences.clone());
            cx.notify();
        });
        self.viewer_save_pending = Some(preferences);
        self.flush_viewer_preferences(cx);
    }

    /// Sends the pending viewer preferences unless a PUT is already in flight.
    ///
    /// On success the acknowledged blob advances to what was sent and, if the
    /// pending blob changed meanwhile, the newest pending blob is sent next. On
    /// failure the pending blob is kept so a later save can retry it.
    fn flush_viewer_preferences(&mut self, cx: &mut Context<Self>) {
        if self.viewer_save_in_flight {
            return;
        }
        let Some(preferences) = self.viewer_save_pending.clone() else {
            return;
        };
        self.viewer_save_in_flight = true;
        cx.spawn(async move |this, cx| {
            let outcome = crate::data::auth_api::update_viewer_preferences(&preferences).await;
            if let Err(error) = &outcome {
                web_sys::console::error_1(
                    &format!("viewer preference save failed: {error}").into(),
                );
            }
            let _ = this.update(cx, |this, cx| {
                this.viewer_save_in_flight = false;
                if outcome.is_ok() {
                    this.viewer_save_acknowledged = Some(preferences.clone());
                    if this.viewer_save_pending.as_deref() == Some(preferences.as_str()) {
                        this.viewer_save_pending = None;
                    }
                    this.flush_viewer_preferences(cx);
                }
            });
        })
        .detach();
    }

    /// Tears the overlay down once the project modal's fade-out has finished.
    fn schedule_viewer_shutdown(cx: &mut Context<Self>) {
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(motion::duration(MODAL_FADE_DURATION))
                .await;
            cx.update(move |cx| {
                handle.update(cx, |this, cx| {
                    if !matches!(this.store.modals.read(cx).active(), Modal::Project { .. }) {
                        this.model_viewer.update(cx, |viewer, _| viewer.shutdown());
                        this.cross_viewer.update(cx, |viewer, _| viewer.shutdown());
                    }
                });
            });
        })
        .detach();
    }
}
