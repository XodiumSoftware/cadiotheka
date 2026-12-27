//! IFC version endpoints: upload, listing, renaming, and deletion.

use shared::validation::{MAX_IFC_SIZE_BYTES, ifc_filename_error, version_label_error};
use worker::{FormEntry, HttpMetadata, Request, Response, Result, RouteContext};

use super::glb::attachment_content_disposition;
use super::{
    VersionKey, can_edit_project, enqueue_glb_conversion, fetch_project_versions,
    glb::delete_version_assets, invalidate_project_assets, require_project,
};
use crate::guards::{GuardOutcome, require_auth, require_auth_with_rate_limit};
use crate::ifc_objects::count_objects;
use crate::utils::{
    RateLimitNamespace, assets_bucket, bad_request, db, error_response, forbidden, js_option,
    not_found, now_timestamp, random_id, required_param,
};

/// An upload may describe at most this many objects.
const MAX_IFC_OBJECTS: usize = 1;

/// Allowance for multipart boundaries and headers around the file.
const MULTIPART_OVERHEAD_BYTES: u64 = 64 * 1024;

/// Handles a multipart upload of a project IFC model, stores it in R2,
/// and creates a new published `project_versions` row.
pub(crate) async fn upload_project_ifc(
    mut req: Request,
    ctx: RouteContext<()>,
) -> Result<Response> {
    let account =
        match require_auth_with_rate_limit(&req, &ctx, RateLimitNamespace::IfcUpload).await? {
            GuardOutcome::Account(account) => account,
            GuardOutcome::Response(resp) => return Ok(*resp),
        };
    let project_id = required_param(&ctx, "id")?;
    let project = match require_project(&ctx, &project_id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    if declared_length_exceeds_limit(req.headers().get("Content-Length")?.as_deref()) {
        return error_response("IFC model must be 25 MiB or smaller", 413);
    }

    let form_data = req.form_data().await?;
    let Some(FormEntry::File(file)) = form_data.get("ifc") else {
        return bad_request("missing IFC file");
    };
    let version = match form_data.get("version") {
        Some(FormEntry::Field(value)) if !value.is_empty() => value,
        _ => "1.0.0".to_string(),
    };

    let bytes = file.bytes().await?;
    #[allow(clippy::cast_possible_wrap)]
    let file_size_i64 = bytes.len() as i64;
    #[allow(clippy::cast_precision_loss)]
    let file_size_value = bytes.len() as f64;
    #[allow(clippy::cast_possible_wrap)]
    if file_size_i64 > MAX_IFC_SIZE_BYTES as i64 {
        return error_response("IFC model must be 25 MiB or smaller", 413);
    }

    let filename = file.name();
    if let Some(error) = ifc_filename_error(&filename) {
        return bad_request(&error);
    }
    if count_objects(&bytes) > MAX_IFC_OBJECTS {
        return error_response(
            "IFC model must contain a single object, not a building or assembly",
            422,
        );
    }

    let version_id = random_id()?;
    let key = format!("ifcs/{version_id}/{filename}");
    let http_metadata = HttpMetadata {
        content_type: Some("application/ifc".to_string()),
        content_disposition: Some(attachment_content_disposition(&filename)),
        ..Default::default()
    };

    assets_bucket(&ctx)?
        .put(&key, bytes)
        .http_metadata(http_metadata)
        .execute()
        .await?;

    let created_at = now_timestamp();

    db(&ctx)?
        .prepare(
            "INSERT INTO project_versions (id, project_id, filename, ifc_key, created_at, file_size, version, downloads) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )
        .bind(&[
            version_id.clone().into(),
            project_id.clone().into(),
            filename.into(),
            key.clone().into(),
            created_at.into(),
            file_size_value.into(),
            version.clone().into(),
            0_f64.into(),
        ])?
        .run()
        .await?;

    invalidate_project_assets(&req, &project_id).await;

    enqueue_glb_conversion(&ctx.env, &project_id, &key).await;

    Response::from_json(&serde_json::json!({
        "ifc_key": key,
        "version_id": version_id,
        "content_type": "application/ifc",
        "file_size": file_size_i64,
        "version": version,
        "downloads": 0,
    }))
}

/// Deletes all IFC versions for a project from R2 and the `project_versions`
/// table. Restricted to project editors.
pub(crate) async fn delete_project_ifc(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account =
        match require_auth_with_rate_limit(&req, &ctx, RateLimitNamespace::IfcDelete).await? {
            GuardOutcome::Account(account) => account,
            GuardOutcome::Response(resp) => return Ok(*resp),
        };
    let project_id = required_param(&ctx, "id")?;
    let project = match require_project(&ctx, &project_id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    let versions = fetch_project_versions(&ctx, &project_id).await?;
    for version in versions {
        delete_version_assets(&ctx.env, &version.ifc_key).await;
    }

    db(&ctx)?
        .prepare("DELETE FROM project_versions WHERE project_id = ?1")
        .bind(&[project_id.clone().into()])?
        .run()
        .await?;

    invalidate_project_assets(&req, &project_id).await;
    Response::from_json(&serde_json::json!({ "deleted": true }))
}

/// Responds with the IFC versions for a project, newest first.
pub(crate) async fn list_project_versions(
    _req: Request,
    ctx: RouteContext<()>,
) -> Result<Response> {
    let project_id = required_param(&ctx, "id")?;
    if let Err(resp) = require_project(&ctx, &project_id).await? {
        return Ok(resp);
    }

    let versions = fetch_project_versions(&ctx, &project_id).await?;
    Response::from_json(&versions)
}

/// Deletes a single project version. Restricted to project editors.
pub(crate) async fn delete_project_version(
    req: Request,
    ctx: RouteContext<()>,
) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(*resp),
    };
    let project_id = required_param(&ctx, "id")?;
    let version_id = required_param(&ctx, "version_id")?;
    let project = match require_project(&ctx, &project_id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    let result = db(&ctx)?
        .prepare("SELECT ifc_key FROM project_versions WHERE id = ?1 AND project_id = ?2")
        .bind(&[version_id.clone().into(), project_id.clone().into()])?
        .all()
        .await?;
    let keys: Vec<VersionKey> = result.results::<VersionKey>()?;

    db(&ctx)?
        .prepare("DELETE FROM project_versions WHERE id = ?1 AND project_id = ?2")
        .bind(&[version_id.into(), project_id.clone().into()])?
        .run()
        .await?;

    for key in keys {
        delete_version_assets(&ctx.env, &key.ifc_key).await;
    }

    invalidate_project_assets(&req, &project_id).await;
    Response::empty()
}

/// Returns the filename a rename payload asks for, trimmed, or `None` when the
/// payload carries no name.
pub(crate) fn rename_filename_payload(filename: &str) -> Option<String> {
    let filename = filename.trim();
    (!filename.is_empty()).then(|| filename.to_owned())
}

/// Returns the version number a rename payload asks for, trimmed, or `None`
/// when the payload carries none.
pub(crate) fn rename_version_payload(version: &str) -> Option<String> {
    let version = version.trim();
    (!version.is_empty()).then(|| version.to_owned())
}

/// Renames one project version. Restricted to project editors.
///
/// Only the stored name and number change; the R2 object key keeps the name it
/// was uploaded under, so the viewer's conversion cache stays valid. The
/// payload may carry `filename`, `version`, or both.
pub(crate) async fn rename_project_version(
    mut req: Request,
    ctx: RouteContext<()>,
) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(*resp),
    };
    let project_id = required_param(&ctx, "id")?;
    let version_id = required_param(&ctx, "version_id")?;
    let project = match require_project(&ctx, &project_id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    let body: serde_json::Value = req.json().await?;
    let filename = body
        .get("filename")
        .and_then(serde_json::Value::as_str)
        .and_then(rename_filename_payload);
    let version = body
        .get("version")
        .and_then(serde_json::Value::as_str)
        .and_then(rename_version_payload);
    if filename.is_none() && version.is_none() {
        return bad_request("missing filename or version");
    }
    if let Some(error) = filename.as_deref().and_then(ifc_filename_error) {
        return bad_request(&error);
    }
    if let Some(error) = version.as_deref().and_then(version_label_error) {
        return bad_request(&error);
    }

    let Some(()) = update_version_metadata(
        &ctx,
        &project_id,
        &version_id,
        filename.as_deref(),
        version.as_deref(),
    )
    .await?
    else {
        return not_found("Version not found");
    };

    invalidate_project_assets(&req, &project_id).await;
    Response::from_json(&serde_json::json!({
        "filename": filename,
        "version": version,
    }))
}

/// Writes the given name and number onto one version row.
///
/// Returns `Some(())` when the row was updated and `None` when no version with
/// `version_id` belongs to `project_id`. A field passed as `None` keeps its
/// stored value.
async fn update_version_metadata(
    ctx: &RouteContext<()>,
    project_id: &str,
    version_id: &str,
    filename: Option<&str>,
    version: Option<&str>,
) -> Result<Option<()>> {
    let outcome = db(ctx)?
        .prepare(
            "UPDATE project_versions SET \
             filename = COALESCE(?3, filename), \
             version = COALESCE(?4, version) \
             WHERE id = ?1 AND project_id = ?2",
        )
        .bind(&[
            version_id.into(),
            project_id.into(),
            js_option(filename.map(str::to_owned)),
            js_option(version.map(str::to_owned)),
        ])?
        .run()
        .await?;
    #[allow(clippy::cast_sign_loss)]
    Ok((outcome.meta()?.and_then(|meta| meta.changes) != Some(0)).then_some(()))
}

/// Returns whether the declared request body is too large to be a 25 MiB file
/// plus multipart framing, so it can be rejected before the body is buffered.
fn declared_length_exceeds_limit(value: Option<&str>) -> bool {
    value
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|length| length > MAX_IFC_SIZE_BYTES as u64 + MULTIPART_OVERHEAD_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_small_lengths_pass_the_early_guard() {
        assert!(!declared_length_exceeds_limit(None));
        assert!(!declared_length_exceeds_limit(Some("not a number")));
        assert!(!declared_length_exceeds_limit(Some("0")));
    }

    #[test]
    fn the_limit_plus_overhead_is_still_accepted() {
        let at_limit = (MAX_IFC_SIZE_BYTES as u64 + MULTIPART_OVERHEAD_BYTES).to_string();
        assert!(!declared_length_exceeds_limit(Some(&at_limit)));
    }

    #[test]
    fn bodies_over_the_limit_and_overhead_are_rejected() {
        let over = (MAX_IFC_SIZE_BYTES as u64 + MULTIPART_OVERHEAD_BYTES + 1).to_string();
        assert!(declared_length_exceeds_limit(Some(&over)));
    }
}
