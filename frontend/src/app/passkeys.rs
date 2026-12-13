//! Adding and removing the signed-in account's passkeys.
//!
//! Registration prefetches its creation options so the click that opens the
//! browser's `WebAuthn` prompt still carries the transient user activation the
//! ceremony needs.

use gpui::{AppContext, Context, Window};

use super::App;

impl App {
    /// Opens the inline name field for a new passkey.
    ///
    /// The field is prefilled with the label derived from the current device,
    /// so the common case is one click away while a custom name stays possible.
    /// The registration options are fetched now, before the click that opens the
    /// prompt, so that click still carries the user activation `WebAuthn` needs.
    pub(crate) fn start_passkey_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.passkey_name_edit.is_some() {
            return;
        }
        let input =
            cx.new(|cx| gpui_base::input::InputState::new(window, cx).placeholder("Passkey name"));
        input.update(cx, |input, cx| {
            input.set_value(crate::data::passkey_api::device_label(), window, cx);
            input.focus(window, cx);
        });
        cx.subscribe(
            &input,
            |this, _, event: &gpui_base::input::InputEvent, cx| {
                if matches!(event, gpui_base::input::InputEvent::PressEnter { .. }) {
                    this.confirm_add_passkey_from_gesture(cx);
                }
            },
        )
        .detach();
        self.passkey_name_edit = Some(input);
        self.fetch_passkey_options(cx);
        cx.notify();
    }

    /// Fetches the creation options in the background and stashes the outcome.
    fn fetch_passkey_options(&mut self, cx: &mut Context<Self>) {
        self.passkey_options = None;
        cx.spawn(async move |this, cx| {
            let options = crate::data::passkey_api::begin_registration().await;
            let _ = this.update(cx, move |app, cx| {
                if app.passkey_name_edit.is_some() {
                    app.passkey_options = Some(options);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Registers a passkey under the name typed into the inline field.
    ///
    /// An empty name falls back to the derived device label rather than sending
    /// a blank row.
    ///
    /// This is the click handler for the Create action, so it dispatches the
    /// ceremony synchronously: awaiting the options fetch here would spend the
    /// transient activation Firefox requires before the prompt can open. If the
    /// fetch has not landed yet the click restarts it, and the follow-up click
    /// that arrives once it has will run the ceremony.
    pub(crate) fn confirm_add_passkey_from_gesture(&mut self, cx: &mut Context<Self>) {
        let Some(options) = self.passkey_options.take() else {
            self.fetch_passkey_options(cx);
            cx.notify();
            return;
        };
        let Some(input) = self.passkey_name_edit.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        let name = if name.is_empty() {
            crate::data::passkey_api::device_label()
        } else {
            name
        };
        cx.notify();
        let begin = match options {
            Ok(begin) => begin,
            Err(error) => {
                web_sys::console::error_1(&format!("passkey registration failed: {error}").into());
                self.show_toast(error, cx);
                self.fetch_passkey_options(cx);
                return;
            }
        };
        Self::run_passkey_ceremony(begin, name, cx);
    }

    /// Runs the ceremony for prefetched options, then reloads the list.
    fn run_passkey_ceremony(
        begin: crate::data::passkey_api::RegisterBegin,
        name: String,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let outcome = crate::data::passkey_api::finish_registration(&begin, &name).await;
            cx.update(move |cx| {
                let Some(this) = this.upgrade() else {
                    return;
                };
                this.update(cx, |root, cx| match outcome {
                    Ok(()) => root.load_passkeys(cx),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("passkey registration failed: {error}").into(),
                        );
                        root.show_toast(error, cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Closes the passkey name field without registering.
    pub(crate) fn cancel_passkey_name(&mut self, cx: &mut Context<Self>) {
        self.passkey_options = None;
        if self.passkey_name_edit.take().is_some() {
            cx.notify();
        }
    }

    /// Removes one passkey and refreshes the list.
    pub(crate) fn remove_passkey(&mut self, id: String, cx: &mut Context<Self>) {
        let slot = self.store.passkeys.clone();
        cx.spawn(
            async move |this, cx| match crate::data::passkey_api::delete_passkey(&id).await {
                Ok(()) => {
                    cx.update(move |cx| {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, App::load_passkeys);
                        }
                    });
                }
                Err(error) => {
                    web_sys::console::error_1(&format!("passkey delete failed: {error}").into());
                    cx.update(move |cx| {
                        slot.update(cx, |_, cx| cx.notify());
                    });
                }
            },
        )
        .detach();
    }
}
