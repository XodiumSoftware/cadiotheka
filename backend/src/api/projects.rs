//! Project endpoints: listings, CRUD, favorites, and downloads.
//!
//! Version and GLB handlers live in [`versions`] and [`glb`]; their entry points
//! are re-exported here so route wiring can keep naming `api::projects::*`.

pub(crate) mod glb;
pub(crate) mod search;
pub(crate) mod versions;

use serde::{Deserialize, Serialize};
use shared::{
    accounts::ProjectPermission,
    projects::{Project, ProjectPatch, ProjectPayload, ProjectVersion},
    validation::{ProjectFields, ValidationErrorResponse, validate_project_fields},
};
use worker::{Request, Response, Result, RouteContext, console_log, wasm_bindgen};

use crate::api::accounts::{Account, fetch_account};
use crate::api::tags::{missing_tag_ids, unique_tags, unknown_tags_response};
use crate::guards::{GuardOutcome, require_auth, require_auth_with_rate_limit};
use crate::utils::{
    RateLimitNamespace, assets_bucket_env, bad_request, check_rate_limit, db, forbidden, kv,
    list_window, not_found, now_timestamp, random_id, required_param,
};

pub(crate) use glb::{
    GLB_CONVERSION_DLQ_QUEUE, convert_project_glb, enqueue_glb_conversion,
    handle_glb_conversion_queue, handle_glb_dead_letter_queue, serve_ifc, serve_project_glb,
    serve_project_glb_metadata,
};
pub(crate) use versions::{
    delete_project_ifc, delete_project_version, list_project_versions, upload_project_ifc,
};

const SELECT_PROJECT_COLUMNS: &str = "SELECT id, title, author, author_id, author_username, collaborator_ids, tags, draft, downloads, favorites, timestamp FROM projects";

/// Removes one account id from the `favorites` JSON array atomically.
///
/// A read-modify-write would lose a concurrent toggle; rebuilding the array in
/// SQL removes every matching entry without touching other accounts.
const REMOVE_FAVORITE: &str = "UPDATE projects SET favorites = COALESCE((SELECT json_group_array(value) FROM json_each(projects.favorites) WHERE value <> ?1), '[]') WHERE id = ?2";

/// Appends one account id to `favorites` if it is not already present.
///
/// The `NOT EXISTS` guard makes concurrent additions idempotent.
const ADD_FAVORITE: &str = "UPDATE projects SET favorites = json_insert(favorites, '$[#]', ?1) WHERE id = ?2 AND NOT EXISTS (SELECT 1 FROM json_each(projects.favorites) WHERE value = ?1)";

/// Message body queued to convert a newly uploaded IFC version into a cached
/// GLB.
///
/// The conversion is CPU-heavy, so it runs in a queue consumer instead of the
/// upload request, giving it a larger CPU budget and independent retries.
#[derive(Serialize, Deserialize, Debug)]
pub(crate) struct GlbConversionJob {
    /// Project whose IFC model should be converted.
    pub project_id: String,
    /// R2 key of the specific IFC version to convert.
    pub ifc_key: String,
}

/// Row shape used when looking up an IFC key by version id.
#[derive(Deserialize)]
pub(crate) struct VersionKey {
    pub(crate) ifc_key: String,
}

/// Row shape of a `SELECT COUNT(*)` statement.
///
/// D1 returns the count as a named object (`{"COUNT(*)": n}`), not a bare
/// scalar, so [`First`](worker::d1::PreparedStatement::first) needs a struct
/// with the matching column rather than `first::<i64>`.
#[derive(Deserialize)]
struct CountRow {
    #[serde(rename = "COUNT(*)")]
    count: i64,
}

/// Validates the project payload, returning one message per invalid field.
///
/// `tags` is the de-duplicated list the handler will store, so a payload with
/// repeated ids is measured by its distinct tag count.
fn validate_project_payload(payload: &ProjectPayload, tags: &[String]) -> ValidationErrorResponse {
    validate_project_fields(ProjectFields::new(
        &payload.title,
        &payload.collaborator_ids,
        tags,
    ))
}

/// Responds with a JSON array of projects, newest first.
///
/// Accepts `?limit=` and `?offset=` query parameters; the limit defaults to
/// 100 and is capped at 500 so each D1 query stays bounded.
///
/// The listing is identical for every visitor, so it is served from the edge
/// cache when available. Each page is cached under its own URL.
pub(crate) async fn list_projects(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let url = req.url()?;

    let viewer = match crate::api::session::read_session(&req, &ctx).await? {
        Some(account) => Some(account.id),
        None => None,
    };

    let kv_store = kv(&ctx)?;
    let generation = crate::cache::generation(&kv_store, crate::cache::PROJECTS_LIST_PATH).await;
    let cache_key = viewer.is_none().then(|| {
        crate::cache::list_cache_key(
            &crate::utils::public_origin(&req),
            crate::cache::PROJECTS_LIST_PATH,
            generation,
            url.query(),
        )
    });
    if let Some(cache_key) = &cache_key
        && let Some((body, total)) = crate::cache::get_with_total(cache_key).await
    {
        return crate::cache::list_response_with_total(&body, total);
    }

    let (limit, offset) = list_window(&url);

    let query = search::ProjectQuery::from_url(&url).with_viewer(viewer.as_deref());
    let mut statement = SELECT_PROJECT_COLUMNS.to_owned();
    let mut values = Vec::new();
    query.apply(&mut statement, &mut values);
    statement.push_str(" LIMIT ? OFFSET ?");

    let mut bound: Vec<wasm_bindgen::JsValue> =
        values.into_iter().map(search::BindValue::into_js).collect();
    bound.push(f64::from(limit).into());
    bound.push(f64::from(offset).into());

    let database = db(&ctx)?;
    let result = database.prepare(statement).bind(&bound)?.all().await?;
    let projects: Vec<Project> = result.results::<Project>()?;

    let (count_statement, count_values) = query.count_statement();
    let count_bound: Vec<wasm_bindgen::JsValue> = count_values
        .into_iter()
        .map(search::BindValue::into_js)
        .collect();
    let total = database
        .prepare(count_statement)
        .bind(&count_bound)?
        .first::<CountRow>(None)
        .await?
        .and_then(|row| u64::try_from(row.count).ok());

    let body = serde_json::to_string(&projects)?;
    if viewer.is_some() {
        return crate::cache::private_list_response_with_total(&body, total);
    }
    if let Some(cache_key) = &cache_key {
        crate::cache::put_with_total(cache_key, &body, total).await?;
    }
    crate::cache::list_response_with_total(&body, total)
}

/// Removes an object from the project assets bucket, ignoring failures.
///
/// Asset deletion is best-effort: a missing or already-deleted object is not an
/// error, and a transient R2 failure must not fail a database write that has
/// already succeeded. Failures are logged so they stay diagnosable instead of
/// being discarded silently.
pub(crate) async fn delete_asset_env(env: &worker::Env, key: &str) {
    let Ok(bucket) = assets_bucket_env(env) else {
        console_log!("delete_asset: no bucket binding for {key}");
        return;
    };
    if let Err(err) = bucket.delete(key).await {
        console_log!("delete_asset: failed to delete {key}: {err:?}");
    }
}

/// Drops a project's derived assets from the edge cache, so the next viewer
/// gets a fresh conversion of the version it asks for.
///
/// GLB and metadata responses are keyed by the project's stable `glb` and
/// `glb-metadata` URLs rather than by version, so they must be purged by name
/// whenever the bytes behind them change. Missing this would leave viewers
/// rendering a stale model for up to a year.
///
/// The R2 objects themselves need no purge: they are keyed by IFC object
/// (`{ifc_key}.glb`), so a new upload simply lands under its own key.
pub(crate) async fn invalidate_project_assets(req: &Request, project_id: &str) {
    crate::cache::purge_asset(&crate::cache::project_asset_url(req, project_id, "glb")).await;
    crate::cache::purge_asset(&crate::cache::project_asset_url(
        req,
        project_id,
        "glb-metadata",
    ))
    .await;
}

/// Responds with the project matching the `:id` path parameter, or 404 if not found.
///
/// Drafts answer `404` to anyone outside the project, matching the listing.
pub(crate) async fn read_project(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let id = required_param(&ctx, "id")?;
    match fetch_project(&ctx, &id).await? {
        Some(project) => {
            let account = crate::api::session::read_session(&req, &ctx).await?;
            if let Some(resp) = ensure_project_visible(&project, account.as_ref())? {
                return Ok(resp);
            }
            Response::from_json(&project)
        }
        None => not_found("Not found"),
    }
}

/// Creates a new project from the request body, attributing it to the
/// authenticated user.
pub(crate) async fn create_project(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if let Some(response) = crate::staging::refuse_write(&ctx, "Project upload")? {
        return Ok(response);
    }
    let account =
        match require_auth_with_rate_limit(&req, &ctx, RateLimitNamespace::ProjectCreate).await? {
            GuardOutcome::Account(account) => account,
            GuardOutcome::Response(resp) => return Ok(resp),
        };
    let payload: ProjectPayload = req.json().await?;
    let tags = unique_tags(&payload.tags);
    let validation_errors = validate_project_payload(&payload, &tags);
    if !validation_errors.errors.is_empty() {
        return Ok(Response::from_json(&validation_errors)?.with_status(400));
    }

    if !missing_tag_ids(&ctx, &tags).await?.is_empty() {
        return unknown_tags_response();
    }

    let project_id = random_id()?;
    let timestamp = now_timestamp();

    let tags = serde_json::to_string(&tags)?;
    let collaborator_ids = serde_json::to_string(&payload.collaborator_ids)?;

    db(&ctx)?
        .prepare(
            "INSERT INTO projects (id, title, author, author_id, author_username, collaborator_ids, tags, draft, downloads, favorites, timestamp) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )
        .bind(
            &[
                project_id.clone().into(),
                payload.title.into(),
                account.display_name.into(),
                account.id.into(),
                account.username.into(),
                collaborator_ids.into(),
                tags.into(),
                1.0_f64.into(),
                0.0_f64.into(),
                "[]".into(),
                timestamp.into(),
            ])?
        .run()
        .await?;

    let created = fetch_project(&ctx, &project_id)
        .await?
        .ok_or_else(|| worker::Error::RustError("created project not found".into()))?;
    crate::cache::invalidate_list_best_effort(&ctx, crate::cache::PROJECTS_LIST_PATH).await;
    Response::from_json(&created)
}

/// Partially updates an existing project, identified by the `:id` path parameter.
/// Only the project owner or an admin may edit it.
///
/// All provided fields are validated before any write and applied in a single
/// D1 batch, so a patch atomically succeeds or fails as a whole.
pub(crate) async fn patch_project(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    let id = required_param(&ctx, "id")?;
    let project = match require_project(&ctx, &id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    let patch: ProjectPatch = req.json().await?;
    let collaborator_update = patch.collaborator_ids.as_deref();
    let tags_update = patch.tags.as_deref().map(unique_tags);
    let validation_errors = validate_project_fields(ProjectFields {
        title: patch.title.as_deref(),
        collaborator_ids: collaborator_update,
        tags: tags_update.as_deref(),
    });
    if !validation_errors.is_empty() {
        return Ok(Response::from_json(&validation_errors)?.with_status(400));
    }
    if collaborator_update.is_some()
        && !project_permission(&account, &project).can_edit_collaborators()
    {
        return forbidden("Only the project owner can change collaborators");
    }
    if let Some(tags) = &tags_update
        && !missing_tag_ids(&ctx, tags).await?.is_empty()
    {
        return unknown_tags_response();
    }
    if project.is_draft() && patch.draft == Some(0) {
        let row = db(&ctx)?
            .prepare("SELECT COUNT(*) FROM project_versions WHERE project_id = ?1")
            .bind(&[id.clone().into()])?
            .first::<CountRow>(None)
            .await?;
        if row.is_none_or(|row| row.count <= 0) {
            return bad_request("Upload an IFC model before publishing the project");
        }
    }

    let database = db(&ctx)?;
    let mut statements = Vec::new();

    if let Some(title) = patch.title {
        statements.push(
            database
                .prepare("UPDATE projects SET title = ?1 WHERE id = ?2")
                .bind(&[title.into(), id.clone().into()])?,
        );
    }

    if let Some(tags) = &tags_update {
        let tags = serde_json::to_string(tags)?;
        statements.push(
            database
                .prepare("UPDATE projects SET tags = ?1 WHERE id = ?2")
                .bind(&[tags.into(), id.clone().into()])?,
        );
    }

    if let Some(draft) = patch.draft {
        let flag = if draft != 0 { 1_f64 } else { 0_f64 };
        statements.push(
            database
                .prepare("UPDATE projects SET draft = ?1 WHERE id = ?2")
                .bind(&[flag.into(), id.clone().into()])?,
        );
    }

    if let Some(collaborator_ids) = patch.collaborator_ids {
        let collaborator_ids = serde_json::to_string(&collaborator_ids)?;
        statements.push(
            database
                .prepare("UPDATE projects SET collaborator_ids = ?1 WHERE id = ?2")
                .bind(&[collaborator_ids.into(), id.clone().into()])?,
        );
    }

    if !statements.is_empty() {
        database.batch(statements).await?;
        crate::cache::invalidate_list_best_effort(&ctx, crate::cache::PROJECTS_LIST_PATH).await;
    }

    Response::empty()
}

/// Replaces an existing project, identified by the `:id` path parameter.
pub(crate) async fn update_project(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    let id = required_param(&ctx, "id")?;
    let project = match require_project(&ctx, &id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    let payload: ProjectPayload = req.json().await?;
    let collaborators_provided = !payload.collaborator_ids.is_empty();
    let tags = unique_tags(&payload.tags);
    let validation_errors = validate_project_payload(&payload, &tags);
    if !validation_errors.is_empty() {
        return Ok(Response::from_json(&validation_errors)?.with_status(400));
    }
    if collaborators_provided && !project_permission(&account, &project).can_edit_collaborators() {
        return forbidden("Only the project owner can change collaborators");
    }

    if !missing_tag_ids(&ctx, &tags).await?.is_empty() {
        return unknown_tags_response();
    }
    let tags = serde_json::to_string(&tags)?;

    // A full replacement leaves fields the payload omits untouched rather than
    // clearing them, so a client that sends an empty collaborator list cannot
    // silently detach everyone credited on the project.
    let collaborator_ids = if collaborators_provided {
        &payload.collaborator_ids
    } else {
        &project.collaborator_ids
    };
    let collaborator_ids = serde_json::to_string(collaborator_ids)?;

    // Attribution is re-derived from the author's current account row, which
    // keeps `author_username` in step with renames. Falling back to the stored
    // values means an account lookup failure cannot rewrite attribution to
    // something that was never true.
    let (author, author_id, author_username) = match fetch_account(&ctx, &project.author_id).await?
    {
        Some(author_account) => (
            author_account.display_name,
            author_account.id,
            author_account.username,
        ),
        None => (
            project.author.clone(),
            project.author_id.clone(),
            project.author_username.clone(),
        ),
    };

    let favorites = serde_json::to_string(&project.favorites)?;

    #[allow(clippy::cast_precision_loss)]
    let downloads_value = project.downloads as f64;
    #[allow(clippy::cast_precision_loss)]
    let draft_value = project.draft as f64;

    db(&ctx)?
        .prepare(
            "UPDATE projects \
             SET title = ?1, author = ?2, author_id = ?3, author_username = ?4, collaborator_ids = ?5, tags = ?6, draft = ?7, downloads = ?8, favorites = ?9, timestamp = ?10 \
             WHERE id = ?11",
        )
        .bind(
            &[
                payload.title.into(),
                author.into(),
                author_id.into(),
                author_username.into(),
                collaborator_ids.into(),
                tags.into(),
                draft_value.into(),
                downloads_value.into(),
                favorites.into(),
                project.timestamp.into(),
                id.into(),
            ])?
        .run()
        .await?;
    crate::cache::invalidate_list_best_effort(&ctx, crate::cache::PROJECTS_LIST_PATH).await;
    Response::empty()
}

/// Deletes the project identified by the `:id` path parameter.
///
/// Its versions are removed from D1 and their IFC, GLB, and metadata objects
/// from R2 first. Deleting a project that no longer exists succeeds: the caller
/// wanted it gone and it is, which makes retries and racing tabs harmless.
pub(crate) async fn delete_project(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    let id = required_param(&ctx, "id")?;
    let Some(project) = fetch_project(&ctx, &id).await? else {
        return Response::empty();
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    let versions = fetch_project_versions(&ctx, &id).await?;
    for version in &versions {
        glb::delete_version_assets(&ctx.env, &version.ifc_key).await;
    }

    let database = db(&ctx)?;
    let delete_versions = database
        .prepare("DELETE FROM project_versions WHERE project_id = ?1")
        .bind(&[id.clone().into()])?;
    let delete_project = database
        .prepare("DELETE FROM projects WHERE id = ?1")
        .bind(&[id.clone().into()])?;
    database
        .batch(vec![delete_versions, delete_project])
        .await?;

    invalidate_project_assets(&req, &id).await;
    crate::cache::invalidate_list_best_effort(&ctx, crate::cache::PROJECTS_LIST_PATH).await;
    Response::empty()
}

pub(crate) async fn toggle_project_favorite(
    req: Request,
    ctx: RouteContext<()>,
) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    let id = required_param(&ctx, "id")?;
    let project = match require_project(&ctx, &id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };

    let removing = project
        .favorites
        .iter()
        .any(|user_id| user_id == &account.id);
    let statement = if removing {
        REMOVE_FAVORITE
    } else {
        ADD_FAVORITE
    };
    db(&ctx)?
        .prepare(statement)
        .bind(&[account.id.clone().into(), project.id.clone().into()])?
        .run()
        .await?;

    let updated = fetch_project(&ctx, &project.id)
        .await?
        .ok_or_else(|| worker::Error::RustError("updated project not found".into()))?;
    crate::cache::invalidate_list_best_effort(&ctx, crate::cache::PROJECTS_LIST_PATH).await;
    Response::from_json(&updated)
}

/// Increments the download counter for a project and returns the updated project.
///
/// This endpoint is rate-limited per client IP to discourage abuse while still
/// allowing legitimate downloads.
pub(crate) async fn increment_project_downloads(
    req: Request,
    ctx: RouteContext<()>,
) -> Result<Response> {
    let id = required_param(&ctx, "id")?;

    if let Some(rate_limited) = check_rate_limit(&req, &ctx, RateLimitNamespace::Downloads).await? {
        console_log!("increment_project_downloads: rate limit exceeded");
        return Ok(rate_limited);
    }

    console_log!("increment_project_downloads: looking up project {id}");

    let project = match require_project(&ctx, &id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };

    console_log!("increment_project_downloads: updating download count for {id}");
    db(&ctx)?
        .prepare("UPDATE projects SET downloads = downloads + 1 WHERE id = ?1")
        .bind(&[project.id.clone().into()])?
        .run()
        .await?;

    let updated = fetch_project(&ctx, &project.id)
        .await?
        .ok_or_else(|| worker::Error::RustError("updated project not found".into()))?;
    console_log!("increment_project_downloads: returning updated project {id}");
    crate::cache::invalidate_list_best_effort(&ctx, crate::cache::PROJECTS_LIST_PATH).await;
    Response::from_json(&updated)
}

/// Whether the given account may edit or delete the project.
pub(crate) fn can_edit_project(account: &Account, project: &Project) -> bool {
    project_permission(account, project).can_edit_content()
}

/// Resolves what the account may change on the project.
///
/// The rule lives in [`shared::accounts::ProjectPermission`] so the frontend
/// can hide editing controls using the exact same decision the backend
/// enforces here.
pub(crate) fn project_permission(account: &Account, project: &Project) -> ProjectPermission {
    ProjectPermission::project(
        account.role,
        &account.id,
        &project.author_id,
        &project.collaborator_ids,
    )
}

/// Fetches all versions for a project, newest first.
pub(crate) async fn fetch_project_versions(
    ctx: &RouteContext<()>,
    project_id: &str,
) -> Result<Vec<ProjectVersion>> {
    let result = db(ctx)?
        .prepare(
            "SELECT id, project_id, filename, ifc_key, created_at, file_size, version, downloads FROM project_versions WHERE project_id = ?1 ORDER BY created_at DESC",
        )
        .bind(&[project_id.into()])?
        .all()
        .await?;
    result.results::<ProjectVersion>()
}

/// Returns the R2 key of the most recent IFC version for a project.
pub(crate) async fn latest_ifc_key(
    ctx: &RouteContext<()>,
    project_id: &str,
) -> Result<Option<String>> {
    let versions = fetch_project_versions(ctx, project_id).await?;
    let key = versions.into_iter().next().map(|version| version.ifc_key);
    Ok(key)
}

/// Returns the R2 key of the most recent IFC version for a project, or `None`
/// when the project has no versions.
pub(crate) async fn latest_visible_ifc_key(
    ctx: &RouteContext<()>,
    project_id: &str,
) -> Result<Option<String>> {
    latest_ifc_key(ctx, project_id).await
}

/// Returns the R2 key of a specific IFC version for a project.
///
/// Returns `None` when the version does not exist.
pub(crate) async fn visible_version_ifc_key(
    ctx: &RouteContext<()>,
    project_id: &str,
    version_id: &str,
) -> Result<Option<String>> {
    let versions = fetch_project_versions(ctx, project_id).await?;
    let key = versions
        .into_iter()
        .find(|version| version.id == version_id)
        .map(|version| version.ifc_key);
    Ok(key)
}

/// Fetches a single project by id, returning `None` when no row matches.
async fn fetch_project(ctx: &RouteContext<()>, id: &str) -> Result<Option<Project>> {
    let result = db(ctx)?
        .prepare(format!("{SELECT_PROJECT_COLUMNS} WHERE id = ?1"))
        .bind(&[id.into()])?
        .all()
        .await?;
    let projects: Vec<Project> = result.results::<Project>()?;
    Ok(projects.into_iter().next())
}

/// Looks up a project, returning a `404` response when it does not exist.
///
/// Returning the response rather than a [`worker::Error`] matters: an error
/// becomes a `500`, which tells the client to retry a request that can never
/// succeed and hides the real cause from logs.
pub(crate) async fn require_project(
    ctx: &RouteContext<()>,
    id: &str,
) -> Result<std::result::Result<Project, Response>> {
    Ok(match fetch_project(ctx, id).await? {
        Some(project) => Ok(project),
        None => Err(not_found("Project not found")?),
    })
}

/// Rejects a draft the visitor may not see, answering `404` so its existence
/// stays hidden.
///
/// Drafts stay visible to their author and credited collaborators, which keeps
/// the owner's just-created project reachable from every detail endpoint.
pub(crate) fn ensure_project_visible(
    project: &Project,
    account: Option<&Account>,
) -> Result<Option<Response>> {
    if !project.is_draft() || account.is_some_and(|account| can_edit_project(account, project)) {
        return Ok(None);
    }
    Ok(Some(not_found("Project not found")?))
}

#[cfg(test)]
mod tests {
    use super::glb::attachment_content_disposition;
    use super::*;
    use shared::accounts::Role;
    use shared::validation::{MAX_TITLE_LENGTH, title_too_long_message};

    fn sample_account(role: Role) -> Account {
        Account {
            id: "acc-1".into(),
            username: "creator".into(),
            display_name: "Creator".into(),
            email: "creator@example.com".into(),
            role,
            bio: String::new(),
            avatar_url: None,
            created_at: "2025-01-01T00:00:00Z".into(),
            verified: 1,
            viewer_preferences: "{}".into(),
            provider: Some(crate::api::auth::Provider::GitHub),
            provider_id: Some(String::new()),
        }
    }

    fn sample_project(author_id: &str) -> Project {
        Project {
            id: "proj-1".into(),
            title: "Sample".into(),
            author: "Author".into(),
            author_id: author_id.into(),
            author_username: "author".into(),
            collaborator_ids: vec![],
            tags: vec![],
            downloads: 0,
            favorites: vec![],
            draft: 0,
            timestamp: "2025-01-01T00:00:00Z".into(),
            versions: vec![],
        }
    }

    fn sample_payload() -> ProjectPayload {
        ProjectPayload {
            title: "Sample".into(),
            collaborator_ids: vec![],
            tags: vec![],
        }
    }

    #[test]
    fn content_disposition_keeps_plain_ascii_filename() {
        assert_eq!(
            attachment_content_disposition("mountain-bike.ifc"),
            "attachment; filename=\"mountain-bike.ifc\""
        );
    }

    #[test]
    fn content_disposition_neutralizes_quotes_and_backslashes() {
        assert_eq!(
            attachment_content_disposition("evil\".ifc \\ x\".ifc"),
            "attachment; filename=\"evil_.ifc _ x_.ifc\"; filename*=UTF-8''evil%22.ifc%20%5C%20x%22.ifc"
        );
    }

    #[test]
    fn content_disposition_adds_rfc5987_parameter_for_utf8_names() {
        assert_eq!(
            attachment_content_disposition("Schéma v2.ifc"),
            "attachment; filename=\"Sch_ma v2.ifc\"; filename*=UTF-8''Sch%C3%A9ma%20v2.ifc"
        );
    }

    #[test]
    fn content_disposition_strips_control_characters() {
        assert_eq!(
            attachment_content_disposition("a\rb\n.ifc"),
            "attachment; filename=\"a_b_.ifc\"; filename*=UTF-8''a%0Db%0A.ifc"
        );
    }

    #[test]
    fn payload_with_valid_title_passes() {
        let payload = sample_payload();
        assert!(validate_project_payload(&payload, &payload.tags).is_empty());
    }

    #[test]
    fn payload_with_long_title_fails() {
        let mut payload = sample_payload();
        payload.title = "a".repeat(MAX_TITLE_LENGTH + 1);
        let errors = validate_project_payload(&payload, &payload.tags);
        assert_eq!(errors.errors.get("title"), Some(&title_too_long_message()));
    }

    /// Titles are limited by characters, so a non-ASCII title whose byte length
    /// exceeds the limit is still accepted.
    #[test]
    fn payload_with_non_ascii_title_at_the_limit_passes() {
        let mut payload = sample_payload();
        payload.title = "ü".repeat(MAX_TITLE_LENGTH);
        assert!(validate_project_payload(&payload, &payload.tags).is_empty());
    }

    #[test]
    fn owner_can_edit_project() {
        let account = sample_account(Role::Creator);
        let project = sample_project(&account.id);
        assert!(can_edit_project(&account, &project));
    }

    #[test]
    fn non_owner_cannot_edit_project() {
        let account = sample_account(Role::Creator);
        let project = sample_project("other");
        assert!(!can_edit_project(&account, &project));
    }

    #[test]
    fn admin_can_edit_any_project() {
        let account = sample_account(Role::Admin);
        let project = sample_project("other");
        assert!(can_edit_project(&account, &project));
    }

    #[test]
    fn collaborator_can_edit_content_but_not_collaborators() {
        let account = sample_account(Role::Creator);
        let mut project = sample_project("other");
        project.collaborator_ids = vec![account.id.clone()];
        assert!(can_edit_project(&account, &project));
        assert!(!project_permission(&account, &project).can_edit_collaborators());
    }

    #[test]
    fn author_can_edit_collaborators() {
        let account = sample_account(Role::Creator);
        let project = sample_project(&account.id);
        assert!(project_permission(&account, &project).can_edit_collaborators());
    }

    #[test]
    fn stranger_can_edit_neither_content_nor_collaborators() {
        let account = sample_account(Role::Creator);
        let project = sample_project("other");
        let permission = project_permission(&account, &project);
        assert!(!permission.can_edit_content());
        assert!(!permission.can_edit_collaborators());
    }
}
