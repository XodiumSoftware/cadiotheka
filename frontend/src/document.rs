//! Sizing and backdrop for the host page.

use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::theme;

/// Applies inline declarations to an element, warning on the first failure.
fn set_declarations(element: &HtmlElement, declarations: &[(&str, &str)]) {
    let style = element.style();
    let applied = declarations
        .iter()
        .copied()
        .try_for_each(|(property, value)| style.set_property(property, value));

    if let Err(error) = applied {
        web_sys::console::warn_1(&format!("page style failed: {error:?}").into());
    }
}

/// Sizes the host document and gives it the sheet colour behind the canvas.
pub(crate) fn style() {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };

    if let Some(html) = document
        .document_element()
        .and_then(|element| element.dyn_into::<HtmlElement>().ok())
    {
        set_declarations(&html, &[("height", "100%")]);
    }

    if let Some(body) = document.body() {
        let background = theme::css_hex(theme::BASE);
        set_declarations(
            &body,
            &[
                ("margin", "0"),
                ("height", "100%"),
                ("background", background.as_str()),
            ],
        );
    }
}

/// Sets the browser's document title, if the page is running in one.
pub(crate) fn set_title(title: &str) {
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.set_title(title);
    }
}
