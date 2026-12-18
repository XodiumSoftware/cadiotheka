//! Network access to the project endpoints.
//!
//! Requests are built here and awaited with `wasm-bindgen-futures`; the caller
//! decides how to schedule them, so this module holds no GPUI types.

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{FormData, Request, RequestCredentials, RequestInit, RequestMode, Response};

use shared::{
    projects::{ProjectMode, ProjectVersion},
    routes::{
        IFCS, PROJECT, PROJECT_DOWNLOADS, PROJECT_FAVORITES, PROJECT_GLBS, PROJECT_IFC,
        PROJECT_VERSION, PROJECT_VERSIONS, PROJECTS,
    },
    search::{AUTHOR, FAVORITED_BY, ORDER, QUERY, SORT, TAG},
    validation::ValidationErrorResponse,
};

use crate::data::project::Project;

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
    /// Tag wire ids that must all be present (AND semantics).
    pub(crate) tags: Vec<String>,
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

        let push = |parts: &mut Vec<String>, key: &str, value: Option<&str>| {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                parts.push(format!("{key}={}", encode(value)));
            }
        };

        push(&mut parts, QUERY, self.text.as_deref());
        for tag in &self.tags {
            if !tag.is_empty() {
                parts.push(format!("{TAG}={}", encode(tag)));
            }
        }
        push(&mut parts, AUTHOR, self.author.as_deref());
        push(&mut parts, FAVORITED_BY, self.favorited_by.as_deref());
        push(&mut parts, SORT, self.sort.as_deref());
        push(&mut parts, ORDER, self.order.as_deref());
        parts.push(format!("limit={}", self.limit));
        parts.push(format!("offset={}", self.offset));

        parts.join("&")
    }
}

/// Creates an empty draft project owned by the signed-in account.
///
/// The backend assigns the id, so the client sends nothing: a new project is
/// just an id plus an owner until the author makes it theirs.
pub(crate) async fn create_draft() -> CreateOutcome {
    let url = format!("{}{PROJECTS}", api_origin());
    let body = r#"{"title":"","collaborator_ids":[],"tags":[]}"#;

    let response = match request_with_body("POST", &url, body, true).await {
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

    if status == 400
        && let Ok(parsed) = serde_json::from_str::<ValidationErrorResponse>(&text)
        && !parsed.errors.is_empty()
    {
        return CreateOutcome::Invalid(parsed.errors);
    }
    if !(200..300).contains(&status) {
        return CreateOutcome::Failed(format!("HTTP {status}: {text}"));
    }

    match serde_json::from_str(&text) {
        Ok(project) => CreateOutcome::Created(Box::new(project)),
        Err(error) => CreateOutcome::Failed(format!("malformed response: {error}")),
    }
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
/// The request carries the session cookie so the backend can include the
/// viewer's own drafts, which stay hidden from anonymous visitors.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the backend
/// rejects it, or the body cannot be parsed.
pub(crate) async fn fetch_projects(query: &ProjectQuery) -> Result<ProjectPage, String> {
    let url = format!("{}{PROJECTS}?{}", api_origin(), query.to_query_string());
    let response = request("GET", &url, true).await?;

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

/// Fetches a single project by id.
///
/// The session cookie rides along so the owner can open their own drafts; the
/// backend answers `404` for projects that do not exist or that the visitor may
/// not see.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the project is not
/// visible, or the body cannot be parsed.
pub(crate) async fn fetch_project(id: &str) -> Result<Project, String> {
    let url = format!("{}{}", api_origin(), PROJECT.replace(":id", &encode(id)));
    let response = request("GET", &url, true).await?;
    let text = body_of(response).await?;

    serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))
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
    let url = format!(
        "{}{}",
        api_origin(),
        PROJECT_FAVORITES.replace(":id", &encode(id))
    );
    let response = request("POST", &url, true).await?;
    let text = body_of(response).await?;

    serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))
}

/// Saves a project's title.
///
/// Only the title is patched, so the other fields the backend stores are left
/// untouched. The request carries the session cookie, which identifies the
/// account the backend checks against the project's editors.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the account may
/// not edit the project, or the server rejects the title.
pub(crate) async fn update_title(id: &str, title: &str) -> Result<(), String> {
    let url = format!("{}{}", api_origin(), PROJECT.replace(":id", &encode(id)));
    let body = serde_json::json!({ "title": title }).to_string();
    let response = request_with_body("PATCH", &url, &body, true).await?;

    body_of(response).await?;
    Ok(())
}

/// Saves the accounts credited as a project's collaborators.
///
/// The patch replaces the whole list, so callers send the complete set they
/// want stored.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the account may
/// not edit collaborators, or the server rejects the list.
pub(crate) async fn update_collaborators(id: &str, collaborators: &[String]) -> Result<(), String> {
    let url = format!("{}{}", api_origin(), PROJECT.replace(":id", &encode(id)));
    let body = serde_json::json!({ "collaborator_ids": collaborators }).to_string();
    let response = request_with_body("PATCH", &url, &body, true).await?;

    body_of(response).await?;
    Ok(())
}

/// Saves a project's tags.
///
/// The patch replaces the whole list, so callers send the complete set they
/// want stored. Tag ids must already exist in the catalog.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the account may
/// not edit the project, or the server rejects the tags.
pub(crate) async fn update_tags(id: &str, tags: &[String]) -> Result<(), String> {
    let url = format!("{}{}", api_origin(), PROJECT.replace(":id", &encode(id)));
    let body = serde_json::json!({ "tags": tags }).to_string();
    let response = request_with_body("PATCH", &url, &body, true).await?;

    body_of(response).await?;
    Ok(())
}

/// Changes a project's publication state.
///
/// Publishing clears the draft flag so the row joins the public listing;
/// returning to draft hides it again.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the account may
/// not edit the project, or the server rejects the change.
pub(crate) async fn set_mode(id: &str, mode: ProjectMode) -> Result<(), String> {
    let url = format!("{}{}", api_origin(), PROJECT.replace(":id", &encode(id)));
    let body = serde_json::json!({ "draft": mode.draft_flag() }).to_string();
    let response = request_with_body("PATCH", &url, &body, true).await?;

    body_of(response).await?;
    Ok(())
}

/// Downloads the newest IFC version of a project.
///
/// Listing rows do not carry versions, so the version list is fetched first.
/// A project without versions does nothing at all. With a version in hand, the
/// download counter is bumped and the browsing context is sent to the public
/// download endpoint, which redirects to the stored file with an attachment
/// disposition.
///
/// # Errors
///
/// Returns a human-readable message when the version list request fails or its
/// body cannot be parsed. A failed counter update only skips the returned row.
pub(crate) async fn download_latest_version(id: &str) -> Result<Option<Project>, String> {
    let versions = fetch_versions(id).await?;
    let Some(latest) = versions.first() else {
        return Ok(None);
    };

    let counter_url = format!(
        "{}{}",
        api_origin(),
        PROJECT_DOWNLOADS.replace(":id", &encode(id))
    );
    let updated = match request("POST", &counter_url, false).await {
        Ok(response) => body_of(response)
            .await
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok()),
        Err(_) => None,
    };

    download_version(latest);

    Ok(updated)
}

/// Sends the browser to the public download URL for one version.
pub(crate) fn download_version(version: &ProjectVersion) {
    if let Some(window) = web_sys::window() {
        let _ = window
            .location()
            .set_href(&format!("{}{}", api_origin(), download_path(version)));
    }
}

/// The public URL of a project's converted GLB.
///
/// Without a `version_id` the backend serves the newest visible version's
/// model; passing one pins the URL to that version.
#[must_use]
pub(crate) fn glb_url(id: &str, version_id: Option<&str>) -> String {
    let mut url = format!(
        "{}{}",
        api_origin(),
        PROJECT_GLBS.replace(":id", &encode(id))
    );
    if let Some(version_id) = version_id {
        url.push_str("?version_id=");
        url.push_str(&encode(version_id));
    }
    url
}

/// Why downloading a project's GLB failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GlbError {
    /// The project has no IFC version to convert.
    Empty,
    /// The IFC model produced no renderable geometry.
    NoGeometry,
    /// Anything else: network, unexpected status, or an unreadable body.
    Failed(String),
}

/// Downloads the converted GLB for a project.
///
/// The backend converts on demand when the model has not been cached, so the
/// first request for a version can take noticeably longer than later ones.
///
/// # Errors
///
/// Returns [`GlbError::Empty`] when the project has no visible IFC version,
/// [`GlbError::NoGeometry`] when the model produces nothing to draw, and
/// [`GlbError::Failed`] for transport or decoding problems.
pub(crate) async fn fetch_glb(id: &str, version_id: Option<&str>) -> Result<Vec<u8>, GlbError> {
    let response = request("GET", &glb_url(id, version_id), false)
        .await
        .map_err(GlbError::Failed)?;
    let status = response.status();
    let ok = response.ok();

    if !ok {
        let promise = response
            .text()
            .map_err(|_| GlbError::Failed("could not read the response body".to_owned()))?;
        let text = JsFuture::from(promise)
            .await
            .map_err(|error| GlbError::Failed(describe(&error)))?
            .as_string()
            .unwrap_or_default();
        return Err(glb_error(status, &text));
    }

    let promise = response
        .array_buffer()
        .map_err(|_| GlbError::Failed("could not read the GLB response".to_owned()))?;
    let buffer = JsFuture::from(promise)
        .await
        .map_err(|error| GlbError::Failed(describe(&error)))?
        .dyn_into::<js_sys::ArrayBuffer>()
        .map_err(|_| GlbError::Failed("the GLB response was not an ArrayBuffer".to_owned()))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// Classifies a GLB response status into the state the viewer can show.
fn glb_error(status: u16, text: &str) -> GlbError {
    match status {
        404 => GlbError::Empty,
        422 => GlbError::NoGeometry,
        _ => GlbError::Failed(format!("HTTP {status}: {text}")),
    }
}

/// Fetches all IFC versions of a project, newest first.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the backend
/// rejects it, or the body cannot be parsed.
pub(crate) async fn fetch_versions(id: &str) -> Result<Vec<ProjectVersion>, String> {
    let url = format!(
        "{}{}",
        api_origin(),
        PROJECT_VERSIONS.replace(":id", &encode(id))
    );
    let response = request("GET", &url, false).await?;
    let text = body_of(response).await?;

    serde_json::from_str(&text).map_err(|error| format!("malformed response: {error}"))
}

/// Deletes one IFC version and its stored model.
///
/// # Errors
///
/// Returns a human-readable message when the request fails, the account may
/// not edit the project, or the version no longer exists.
pub(crate) async fn delete_version(id: &str, version_id: &str) -> Result<(), String> {
    let url = format!(
        "{}{}",
        api_origin(),
        PROJECT_VERSION
            .replace(":id", &encode(id))
            .replace(":version_id", &encode(version_id))
    );
    let response = request("DELETE", &url, true).await?;

    body_of(response).await?;
    Ok(())
}

/// Deletes a project and everything attached to it.
///
/// # Errors
///
/// Returns a human-readable message when the request fails or the account may
/// not edit the project.
pub(crate) async fn delete_project(id: &str) -> Result<(), String> {
    let url = format!("{}{}", api_origin(), PROJECT.replace(":id", &encode(id)));
    let response = request("DELETE", &url, true).await?;

    body_of(response).await?;
    Ok(())
}

/// Uploads an IFC model as a new published version of the project.
///
/// The file is sent as multipart form data, since the backend stores it in R2.
/// An empty `version` leaves the server's `1.0.0` default in place. The response
/// body is not needed; callers refetch the version list.
///
/// # Errors
///
/// Returns a human-readable message when the form data cannot be built, the
/// request fails, or the backend rejects the upload.
pub(crate) async fn upload_version(
    id: &str,
    version: &str,
    file: &web_sys::File,
) -> Result<(), String> {
    let url = format!(
        "{}{}",
        api_origin(),
        PROJECT_IFC.replace(":id", &encode(id))
    );

    let form = FormData::new().map_err(|_| "could not build the upload form data".to_owned())?;
    form.append_with_blob_and_filename("ifc", file, &file.name())
        .map_err(|_| "could not attach the IFC file".to_owned())?;
    if !version.is_empty() {
        form.append_with_str("version", version)
            .map_err(|_| "could not attach the version number".to_owned())?;
    }

    let options = RequestInit::new();
    options.set_method("POST");
    options.set_mode(RequestMode::Cors);
    options.set_credentials(RequestCredentials::Include);
    options.set_body(form.as_ref());

    let request = Request::new_with_str_and_init(&url, &options)
        .map_err(|_| format!("could not build the request for {url}"))?;
    let promise = web_sys::window()
        .ok_or_else(|| "no window available".to_owned())?
        .fetch_with_request(&request);
    let response = JsFuture::from(promise)
        .await
        .map_err(|error| describe(&error))?
        .dyn_into::<Response>()
        .map_err(|_| "the response was not a Response".to_owned())?;

    body_of(response).await?;
    Ok(())
}

/// The public download path for one version.
fn download_path(version: &ProjectVersion) -> String {
    IFCS.replace(":version_id", &encode(&version.id))
        .replace(":filename", &encode(&version.filename))
}

/// Outcome of a create request.
///
/// The failure payloads are carried for diagnostics even though the toast
/// currently reports a fixed message.
#[allow(dead_code)]
#[derive(Debug)]
pub(crate) enum CreateOutcome {
    /// The backend created the project and answered with the stored row.
    Created(Box<Project>),
    /// The backend rejected one or more fields; keys are field names.
    Invalid(std::collections::HashMap<String, String>),
    /// Anything else: network, unexpected status, or an unreadable body.
    Failed(String),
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
        Err(failed_response(status, &text))
    }
}

/// Formats a failed response, preferring the backend's user-facing message.
fn failed_response(status: u16, text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|error| error.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| format!("HTTP {status}: {text}"))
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
        q.tags = vec!["parametric".to_owned()];
        q.author = Some("zen".to_owned());
        q.sort = Some("downloads".to_owned());
        q.order = Some("asc".to_owned());

        assert_eq!(
            q.to_query_string(),
            "q=screw&tag=parametric&author=zen&sort=downloads&order=asc&limit=24&offset=0"
        );
    }

    #[test]
    fn every_tag_renders_as_its_own_parameter() {
        let mut q = query();
        q.tags = vec!["parametric".to_owned(), "3d_model".to_owned()];

        assert_eq!(
            q.to_query_string(),
            "tag=parametric&tag=3d_model&limit=24&offset=0"
        );
    }

    #[test]
    fn failed_responses_use_the_backend_error_message() {
        assert_eq!(
            failed_response(
                422,
                r#"{"error":"IFC model must contain a single object, not a building or assembly"}"#
            ),
            "IFC model must contain a single object, not a building or assembly"
        );
    }

    #[test]
    fn failed_responses_without_json_keep_the_status() {
        assert_eq!(failed_response(500, "boom"), "HTTP 500: boom");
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
        q.tags = vec![String::new()];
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

    #[test]
    fn download_path_encodes_the_version_and_filename() {
        let version = ProjectVersion {
            id: "v 1".to_owned(),
            project_id: "p1".to_owned(),
            filename: "a b.ifc".to_owned(),
            ifc_key: "ifcs/v 1/a b.ifc".to_owned(),
            created_at: String::new(),
            file_size: 0,
            version: String::new(),
            downloads: 0,
        };

        assert_eq!(download_path(&version), "/data/ifcs/v%201/a%20b.ifc");
    }

    #[test]
    fn glb_url_encodes_the_project_and_defaults_to_the_latest_version() {
        assert_eq!(
            glb_url("a b/c", None),
            format!("{}/data/projects/a%20b%2Fc/glb", api_origin())
        );
    }

    #[test]
    fn glb_url_pins_a_version_when_given_one() {
        assert_eq!(
            glb_url("p1", Some("v 1/x")),
            format!("{}/data/projects/p1/glb?version_id=v%201%2Fx", api_origin())
        );
    }

    #[test]
    fn glb_statuses_map_to_viewer_states() {
        assert_eq!(glb_error(404, "missing"), GlbError::Empty);
        assert_eq!(glb_error(422, "no geometry"), GlbError::NoGeometry);
        assert_eq!(
            glb_error(500, "boom"),
            GlbError::Failed("HTTP 500: boom".to_owned())
        );
    }
}
