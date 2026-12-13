//! Account, passkey, and OAuth-provider loading.
//!
//! These fetch-once handlers populate the store slices the modal and account
//! menu read from. Each skips work already in flight or done, so reopening a
//! view costs nothing.

use gpui::Context;

use crate::data::auth_api::Provider;

use super::App;

impl App {
    /// Resolves the accounts a project credits, so the modal can name them.
    ///
    /// Ids already cached, or already in flight, are skipped, so reopening the
    /// same project costs nothing.
    pub(crate) fn ensure_accounts(&self, ids: &[String], cx: &mut Context<Self>) {
        let accounts = self.store.accounts.clone();
        let missing = accounts.read(cx).missing(ids.iter().map(String::as_str));
        if missing.is_empty() {
            return;
        }
        accounts.update(cx, |accounts, _| accounts.begin_loading(&missing));

        cx.spawn(async move |_, cx| {
            let outcome = crate::data::account_api::fetch_accounts(&missing).await;
            accounts.update(cx, |accounts, cx| {
                match outcome {
                    Ok(found) => accounts.insert_all(found),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("account lookup failed: {error}").into(),
                        );
                        for id in &missing {
                            accounts.abandon(id);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Loads the signed-in account's passkeys, once.
    pub(crate) fn load_passkeys(&mut self, cx: &mut Context<Self>) {
        let slot = self.store.passkeys.clone();
        if slot.read(cx).is_loading() {
            return;
        }
        slot.update(cx, |slot, _| slot.begin_loading());
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::passkey_api::fetch_passkeys().await;
            slot.update(cx, |slot, cx| {
                match outcome {
                    Ok(rows) => slot.finish_loading(rows),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("passkey lookup failed: {error}").into(),
                        );
                        slot.abandon();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Loads the OAuth providers linked to the signed-in account, once.
    pub(crate) fn load_linked_providers(&mut self, cx: &mut Context<Self>) {
        let slot = self.store.linked_providers.clone();
        if slot.read(cx).is_loading() {
            return;
        }
        slot.update(cx, |slot, _| slot.begin_loading());
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::auth_api::fetch_linked_providers().await;
            slot.update(cx, |slot, cx| {
                match outcome {
                    Ok(providers) => slot.finish_loading(providers),
                    Err(error) => {
                        web_sys::console::error_1(
                            &format!("linked provider lookup failed: {error}").into(),
                        );
                        slot.abandon();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Starts linking an OAuth provider to the signed-in account.
    ///
    /// The browser leaves for the provider; the callback links the provider
    /// because the request carried the session cookie.
    pub(crate) fn start_provider_link(provider: Provider, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            if let Err(error) = crate::data::auth_api::start_oauth(provider).await {
                web_sys::console::error_1(&format!("provider link failed: {error}").into());
                cx.update(move |cx| {
                    if let Some(this) = this.upgrade() {
                        this.update(cx, |root, cx| {
                            root.show_toast("Could not start provider linking", cx);
                        });
                    }
                });
            }
        })
        .detach();
    }

    /// Unlinks an OAuth provider from the signed-in account, then refreshes
    /// the list.
    pub(crate) fn unlink_provider(provider: Provider, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            match crate::data::auth_api::unlink_provider(provider).await {
                Ok(()) => {
                    cx.update(move |cx| {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, App::load_linked_providers);
                        }
                    });
                }
                Err(error) => {
                    web_sys::console::error_1(&format!("provider unlink failed: {error}").into());
                    cx.update(move |cx| {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |root, cx| {
                                root.show_toast("Could not unlink the provider", cx);
                            });
                        }
                    });
                }
            }
        })
        .detach();
    }

    /// Fetches the public account listing once, for the author picker.
    pub(crate) fn load_accounts(&mut self, cx: &mut Context<Self>) {
        if self.store.accounts.read(cx).is_listing_requested() {
            return;
        }
        self.store
            .accounts
            .update(cx, |accounts, _| accounts.begin_listing());
        let handle = cx.entity();
        let accounts = self.store.accounts.clone();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::account_api::fetch_all_accounts().await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| {
                    match outcome {
                        Ok(found) => accounts.update(cx, |accounts, cx| {
                            accounts.insert_all(found);
                            cx.notify();
                        }),
                        Err(error) => {
                            web_sys::console::error_1(
                                &format!("account listing failed: {error}").into(),
                            );
                            this.store
                                .accounts
                                .update(cx, |accounts, _| accounts.abandon_listing());
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }
}
