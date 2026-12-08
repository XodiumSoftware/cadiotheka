//! Network access to the project endpoints.
//!
//! Requests are built here and awaited with `wasm-bindgen-futures`; the caller
//! decides how to schedule them, so this module holds no GPUI types.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCredentials, RequestInit, RequestMode, Response};

use crate::data::project::{Project, ProjectPayload};

/// Query parameter names, mirroring [`shared::search`].
///
/// Duplicated rather than imported for the same reason as the wire types:
/// depending on `shared` would pull the `worker` crate into the wasm build.
const QUERY: &str = "q";
const TAG: &str = "tag";
const AUTHOR: &str = "author";
const FAVORITED_BY: &str = "favorited_by";
const SORT: &str = "sort";
const ORDER: &str = "order";

/// Header carrying the number of rows matching the request's filters.
const TOTAL_COUNT_HEADER: &str = "X-Total-Count";

/// Origin serving the API.
///
/// Debug builds go through Trunk's proxy, so the origin stays empty and the
/// request is relative; release builds talk to the API directly.
const fn api_origin() -> &'static str {
    if cfg!(debug_assertions) {
        ""
    } else {
        "https://api.cadiotheka.com"
    }
}

/// Filters and paging for one request to the project listing.
#[derive(Debug, Clone, Default)]
pub(crate) struct ProjectQuery {
    /// Free-text term matched against title and author.
    pub(crate) text: Option<String>,
    /// Tag wire id that must be present.
    pub(crate) tag: Option<String>,
    /// Author username prefix.
    pub(crate) author: Option<String>,
    /// Account id that must appear in a project's favorites list.
    pub(crate) favorited_by: Option<String>,
    /// Field to order by, when the caller has an explicit preference.
    pub(crate) sort: Option<String>,
    /// Order direction, when the caller has an explicit preference.
    pub(crate) order: Option<String>,
    /// Page size.
    pub(crate) limit: u32,
    /// Rows to skip.
    pub(crate) offset: u32,
}

impl ProjectQuery {
    /// Renders the query string, without a leading `?`.
    #[must_use]
    pub(crate) fn to_query_string(&self) -> String {
        let mut parts: Vec<String> = Vec::new();

        let mut push = |key: &str, value: Option<&str>| {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                parts.push(format!("{key}={}", encode(value)));
            }
        };

        push(QUERY, self.text.as_deref());
        push(TAG, self.tag.as_deref());
        push(AUTHOR, self.author.as_deref());
        push(FAVORITED_BY, self.favorited_by.as_deref());
        push(SORT, self.sort.as_deref());
        push(ORDER, self.order.as_deref());
        parts.push(format!("limit={}", self.limit));
        parts.push(format!("offset={}", self.offset));

        parts.join("&")
    }
}

/// Body returned by the backend when field validation fails.
///
/// Mirrors the `{ "errors": { field: message } }` shape served by
/// [`shared::validation::ValidationErrorResponse`].
#[derive(Debug, serde::Deserialize)]
struct ValidationErrorResponse {
    /// One message per invalid field, keyed by field name.
    errors: std::collections::HashMap<String, String>,
}

/// One page of the project listing.
#[derive(Debug, Clone, Default)]
pub(crate) struct ProjectPage {
    /// The rows on this page.
    pub(crate) projects: Vec<Project>,
    /// Number of rows matching the filters across every page, when reported.
    pub(crate) total: Option<u64>,
}

/// Fetches one page of the project listing.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the backend
/// rejects it, or the body cannot be parsed.
pub(crate) async fn fetch_projects(query: &ProjectQuery) -> Result<ProjectPage, String> {
    let url = format!("{}/data/projects?{}", api_origin(), query.to_query_string());
    let response = request("GET", &url, false).await?;

    let total = response
        .headers()
        .get(TOTAL_COUNT_HEADER)
        .ok()
        .flatten()
        .and_then(|value| value.parse().ok());

    let text = body_of(response).await?;
    let projects: Vec<Project> =
        serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))?;

    Ok(ProjectPage { projects, total })
}

/// Toggles the signed-in user's favorite on a project.
///
/// The backend answers with the updated row, so the caller can refresh the card
/// without refetching the listing.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the visitor is not
/// signed in, or the body cannot be parsed.
pub(crate) async fn toggle_favorite(id: &str) -> Result<Project, String> {
    let url = format!("{}/data/projects/{}/favorites", api_origin(), encode(id));
    let response = request("POST", &url, true).await?;
    let text = body_of(response).await?;

    serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))
}

/// Outcome of a create request.
#[derive(Debug)]
pub(crate) enum CreateOutcome {
    /// The backend created the project and answered with the stored row.
    Created(Project),
    /// The backend rejected one or more fields; keys are field names.
    Invalid(std::collections::HashMap<String, String>),
    /// Anything else: network, unexpected status, or an unreadable body.
    Failed(String),
}

/// Creates a project for the signed-in account.
///
/// Transport and status failures come back as [`CreateOutcome::Failed`] rather
/// than an error, so the caller has one shape to handle either way.
pub(crate) async fn create_project(payload: &ProjectPayload) -> CreateOutcome {
    let url = format!("{}/data/projects", api_origin());
    let body = match serde_json::to_string(payload) {
        Ok(body) => body,
        Err(error) => {
            return CreateOutcome::Failed(format!("could not encode the project: {error}"));
        }
    };

    let response = match request_with_body("POST", &url, &body, true).await {
        Ok(response) => response,
        Err(error) => return CreateOutcome::Failed(error),
    };
    let status = response.status();

    let text = match response.text() {
        Ok(promise) => match JsFuture::from(promise).await {
            Ok(value) => value.as_string().unwrap_or_default(),
            Err(error) => return CreateOutcome::Failed(describe(&error)),
        },
        Err(_) => return CreateOutcome::Failed("could not read the response body".to_owned()),
    };

    if status == 400 {
        if let Ok(parsed) = serde_json::from_str::<ValidationErrorResponse>(&text)
            && !parsed.errors.is_empty()
        {
            return CreateOutcome::Invalid(parsed.errors);
        }
        return CreateOutcome::Failed(
            "the project could not be created; check your input and try again".to_owned(),
        );
    }
    if !(200..300).contains(&status) {
        return CreateOutcome::Failed(format!("HTTP {status}: {text}"));
    }

    match serde_json::from_str(&text) {
        Ok(project) => CreateOutcome::Created(project),
        Err(error) => CreateOutcome::Failed(format!("malformed response: {error}")),
    }
}

/// Sends a request with a JSON body and resolves once the response arrives.
async fn request_with_body(
    method: &str,
    url: &str,
    body: &str,
    with_credentials: bool,
) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::Cors);
    options.set_body(&JsValue::from_str(body));
    if with_credentials {
        options.set_credentials(RequestCredentials::Include);
    }

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    request
        .headers()
        .set("Content-Type", "application/json")
        .map_err(|_| "could not set the request headers".to_owned())?;

    let promise = web_sys::window()
        .ok_or_else(|| "no window available".to_owned())?
        .fetch_with_request(&request);

    JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?
        .dyn_into()
        .map_err(|_| "the response was not a Response".to_owned())
}

/// Sends a request and resolves once the response arrives.
///
/// `with_credentials` sends cookies, which the favorite endpoints need to know
/// who is asking.
async fn request(method: &str, url: &str, with_credentials: bool) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method(method);
    options.set_mode(RequestMode::Cors);
    if with_credentials {
        options.set_credentials(RequestCredentials::Include);
    }

    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;

    let promise = web_sys::window()
        .ok_or_else(|| "no window available".to_owned())?
        .fetch_with_request(&request);

    JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?
        .dyn_into()
        .map_err(|_| "the response was not a Response".to_owned())
}

/// Reads a response body, turning a non-success status into an error.
async fn body_of(response: Response) -> Result<String, String> {
    let status = response.status();
    let ok = response.ok();
    let promise = response
        .text()
        .map_err(|_| "could not read the response body".to_owned())?;
    let body = JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?;
    let text = body.as_string().unwrap_or_default();

    if ok {
        Ok(text)
    } else {
        Err(format!("HTTP {status}: {text}"))
    }
}

/// Renders a JS error value as text, falling back to its debug form.
fn describe(value: &JsValue) -> String {
    value
        .as_string()
        .or_else(|| {
            value
                .dyn_ref::<js_sys::Error>()
                .map(|error| String::from(error.message()))
        })
        .unwrap_or_else(|| format!("{value:?}"))
}

/// Percent-encodes a query value, leaving unreserved characters alone.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(char::from(HEX[usize::from(byte >> 4)]));
                out.push(char::from(HEX[usize::from(byte & 0x0F)]));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query() -> ProjectQuery {
        ProjectQuery {
            limit: 24,
            offset: 0,
            ..ProjectQuery::default()
        }
    }

    #[test]
    fn empty_filters_render_only_paging() {
        assert_eq!(query().to_query_string(), "limit=24&offset=0");
    }

    #[test]
    fn filters_render_in_a_stable_order() {
        let mut q = query();
        q.text = Some("screw".to_owned());
        q.tag = Some("parametric".to_owned());
        q.author = Some("zen".to_owned());
        q.sort = Some("downloads".to_owned());
        q.order = Some("asc".to_owned());

        assert_eq!(
            q.to_query_string(),
            "q=screw&tag=parametric&author=zen&sort=downloads&order=asc&limit=24&offset=0"
        );
    }

    #[test]
    fn values_are_percent_encoded() {
        let mut q = query();
        q.text = Some("100% off & more".to_owned());
        assert_eq!(
            q.to_query_string(),
            "q=100%25%20off%20%26%20more&limit=24&offset=0"
        );
    }

    #[test]
    fn blank_filters_are_omitted() {
        let mut q = query();
        q.text = Some(String::new());
        q.tag = Some(String::new());
        assert_eq!(q.to_query_string(), "limit=24&offset=0");
    }

    #[test]
    fn unreserved_characters_survive_encoding() {
        assert_eq!(encode("aZ09-_.~"), "aZ09-_.~");
    }

    #[test]
    fn toggle_url_encodes_the_project_id() {
        let url = format!("/data/projects/{}/favorites", encode("a b/c"));
        assert_eq!(url, "/data/projects/a%20b%2Fc/favorites");
    }
}
