//! Inline editing of the signed-in bio and project titles.

use gpui::{AppContext, Context, Window};

use super::App;

impl App {
    /// Starts inline editing of the signed-in account's bio.
    ///
    /// The textarea is seeded with the current bio and focused, so typing
    /// starts immediately. Enter submits; Escape cancels.
    pub(crate) fn start_bio_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bio_edit.is_some() {
            return;
        }
        let Some(account) = self.store.current_user.read(cx).account() else {
            return;
        };
        let bio = account.bio.clone();

        let input = cx.new(|cx| gpui_base::input::TextareaState::new(window, cx).auto_grow(1, 4));
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.set_value(bio, window, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.save_bio(cx);
                }
            },
        )
        .detach();
        cx.observe_in(&input, window, |_, input, window, cx| {
            let value = input.read(cx).value();
            if value.chars().count() > shared::validation::MAX_BIO_LENGTH {
                let clamped: String = value
                    .chars()
                    .take(shared::validation::MAX_BIO_LENGTH)
                    .collect();
                let cursor =
                    bio_cursor_position(&clamped, input.read(cx).cursor().min(clamped.len()));
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| {
                        input.set_value(clamped, window, cx);
                        input.set_cursor_position(cursor, window, cx);
                    });
                });
            }
            cx.notify();
        })
        .detach();
        self.bio_edit = Some(input);
        cx.notify();
    }

    /// Saves the bio being edited, closing the inline editor first.
    ///
    /// A bio over the shared limit is rejected locally, with a toast, so the
    /// textarea stays open instead of sending a doomed request.
    pub(crate) fn save_bio(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.bio_edit.take() else {
            return;
        };
        let bio = input.read(cx).value().to_string();
        if shared::validation::exceeds(&bio, shared::validation::MAX_BIO_LENGTH) {
            self.bio_edit = Some(input);
            self.show_toast(shared::validation::bio_too_long_message(), cx);
            return;
        }

        let handle = cx.entity();
        let current_user = self.store.current_user.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::auth_api::update_bio(&bio).await;
            cx.update(move |cx| {
                handle.update(cx, |this, cx| match result {
                    Ok(()) => {
                        current_user.update(cx, |user, cx| {
                            user.set_bio(bio);
                            cx.notify();
                        });
                        cx.notify();
                    }
                    Err(error) => {
                        web_sys::console::error_1(&format!("save bio failed: {error}").into());
                        this.show_toast("Could not save your bio", cx);
                    }
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// Abandons the bio edit without saving.
    pub(crate) fn cancel_bio_edit(&mut self, cx: &mut Context<Self>) {
        if self.bio_edit.take().is_some() {
            cx.notify();
        }
    }

    /// Starts inline editing of a project title.
    ///
    /// The input is seeded with the current title and focused, so typing starts
    /// immediately. Enter submits; Escape cancels.
    pub(crate) fn start_title_edit(
        &mut self,
        project_id: String,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.title_edit.is_some() {
            return;
        }
        self.end_authors_edit(cx);

        let input = cx.new(|cx| gpui_base::input::InputState::new(window, cx));
        input.update(cx, |input, cx| {
            input.set_submit_on_enter(true, cx);
            input.set_value(title, window, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(
                    event,
                    gpui_base::input::InputEvent::PressEnter { shift: false, .. }
                ) {
                    this.save_title(cx);
                }
            },
        )
        .detach();
        cx.observe_in(&input, window, |_, input, window, cx| {
            let value = input.read(cx).value();
            if shared::validation::exceeds(&value, shared::validation::MAX_TITLE_LENGTH) {
                let clamped: String = value
                    .chars()
                    .take(shared::validation::MAX_TITLE_LENGTH)
                    .collect();
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| input.set_value(clamped, window, cx));
                });
            }
            cx.notify();
        })
        .detach();

        self.title_edit = Some(input);
        self.title_edit_project = Some(project_id);
        cx.notify();
    }

    /// Saves the project title being edited, closing the inline editor first.
    ///
    /// A title over the shared limit is rejected locally, with a toast, so the
    /// input stays open instead of sending a doomed request.
    pub(crate) fn save_title(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.title_edit.take() else {
            return;
        };
        let Some(project_id) = self.title_edit_project.take() else {
            return;
        };
        let title = input.read(cx).value().to_string();
        if shared::validation::exceeds(&title, shared::validation::MAX_TITLE_LENGTH) {
            self.title_edit = Some(input);
            self.title_edit_project = Some(project_id);
            self.show_toast(shared::validation::title_too_long_message(), cx);
            return;
        }

        let handle = cx.entity();
        let projects = self.store.projects.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::update_title(&project_id, &title).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => {
                        projects.update(cx, |projects, cx| {
                            projects.set_title(&project_id, title.clone());
                            cx.notify();
                        });
                        if let Some(viewed) = this.viewed.as_mut()
                            && viewed.id == project_id
                        {
                            viewed.title = title;
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        web_sys::console::error_1(&format!("save title failed: {error}").into());
                        this.show_toast("Could not save the project title", cx);
                    }
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// Abandons the title edit without saving.
    pub(crate) fn cancel_title_edit(&mut self, cx: &mut Context<Self>) {
        self.title_edit_project = None;
        if self.title_edit.take().is_some() {
            cx.notify();
        }
    }
}

/// Maps a byte offset in `text` to its zero-based LSP position.
///
/// Used to restore the caret after the bio editor trims text past the limit.
fn bio_cursor_position(text: &str, byte_offset: usize) -> gpui_base::input::Position {
    let mut line = 0u32;
    let mut character = 0u32;
    for (index, ch) in text.char_indices() {
        if index >= byte_offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            character = 0;
        } else {
            character += u32::try_from(ch.len_utf16()).unwrap_or_default();
        }
    }
    gpui_base::input::Position::new(line, character)
}
