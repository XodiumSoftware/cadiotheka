//! The browser's native file picker.
//!
//! GPUI's `prompt_for_paths` is unsupported on the web platform, so the picker
//! is a hidden `<input type="file">` clicked from the event handler, where the
//! browser still counts it as user activation.

use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Event, File, HtmlInputElement};

/// Opens the browser's file picker for files matching `accept`.
///
/// `on_pick` receives the first chosen file; dismissing the dialog leaves it
/// uncalled.
pub(crate) fn pick_file(accept: &str, on_pick: impl FnOnce(File) + 'static) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let Ok(element) = document.create_element("input") else {
        return;
    };
    let Ok(input) = element.dyn_into::<HtmlInputElement>() else {
        return;
    };

    let _ = input.set_attribute("type", "file");
    let _ = input.set_attribute("accept", accept);
    let _ = input.set_attribute("style", "display: none");

    let picked = input.clone();
    let on_change = Closure::once_into_js(move |_: Event| {
        let file = picked.files().and_then(|files| files.get(0));
        picked.remove();
        if let Some(file) = file {
            on_pick(file);
        }
    });
    let _ = input.add_event_listener_with_callback("change", on_change.unchecked_ref());

    let dismissed = input.clone();
    let on_cancel = Closure::once_into_js(move |_: Event| {
        dismissed.remove();
    });
    let _ = input.add_event_listener_with_callback("cancel", on_cancel.unchecked_ref());

    let _ = body.append_child(&input);
    input.click();
}
