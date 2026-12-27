//! Tag catalog: the public listing and authenticated creation.
//!
//! Tags are global: any signed-in user can create one, and every project can
//! attach it. Creation is idempotent, so typing a name that already exists
//! returns the stored tag instead of producing a near-duplicate id.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use shared::{
    tags::{MAX_TAG_NAME_LENGTH, Tag, palette_color, slug_from_label},
    validation::{ValidationErrorResponse, exceeds, tag_name_message, unknown_tag_message},
};
use worker::{Request, Response, Result, RouteContext, wasm_bindgen};

use crate::guards::{GuardOutcome, require_auth_with_rate_limit};
use crate::utils::{RateLimitNamespace, db, now_timestamp};

/// Maximum number of tags returned by the catalog listing.
///
/// The frontend fetches the catalog once per session and filters it locally,
/// so the cap keeps the response bounded without paging the picker.
const LISTING_LIMIT: u32 = 500;

/// Body accepted by the tag creation endpoint.
#[derive(Deserialize)]
pub(crate) struct TagPayload {
    /// User-facing label; the wire id is derived from it.
    pub label: String,
}

/// Row shape used when checking which requested ids exist.
#[derive(Deserialize)]
struct TagIdRow {
    id: String,
}

/// Responds with the tag catalog, ordered by label.
pub(crate) async fn list_tags(_req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let result = db(&ctx)?
        .prepare(
            "SELECT id, label, color FROM tags ORDER BY label COLLATE NOCASE ASC, id ASC LIMIT ?1",
        )
        .bind(&[f64::from(LISTING_LIMIT).into()])?
        .all()
        .await?;
    let tags: Vec<Tag> = result.results::<Tag>()?;
    Response::from_json(&tags)
}

/// Creates a tag, or returns the existing tag with the same normalized id.
pub(crate) async fn create_tag(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account =
        match require_auth_with_rate_limit(&req, &ctx, RateLimitNamespace::TagCreate).await? {
            GuardOutcome::Account(account) => account,
            GuardOutcome::Response(resp) => return Ok(*resp),
        };
    let payload: TagPayload = req.json().await?;
    let label = payload.label.trim();

    if exceeds(label, MAX_TAG_NAME_LENGTH) {
        return validation_response("label", &tag_name_message());
    }
    let Some(id) = slug_from_label(label) else {
        return validation_response("label", &tag_name_message());
    };

    let database = db(&ctx)?;
    database
        .prepare(
            "INSERT OR IGNORE INTO tags (id, label, color, created_by, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(&[
            id.clone().into(),
            label.into(),
            f64::from(palette_color(&id)).into(),
            account.id.into(),
            now_timestamp().into(),
        ])?
        .run()
        .await?;

    let tag = database
        .prepare("SELECT id, label, color FROM tags WHERE id = ?1")
        .bind(&[id.into()])?
        .first::<Tag>(None)
        .await?
        .ok_or_else(|| worker::Error::RustError("created tag not found".into()))?;

    Response::from_json(&tag)
}

/// Returns the tag ids in `ids` that have no row in the catalog.
///
/// The placeholder list is generated from the id count, never from user text,
/// so no value is interpolated into the statement.
pub(crate) async fn missing_tag_ids(ctx: &RouteContext<()>, ids: &[String]) -> Result<Vec<String>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders = (1..=ids.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let values = ids
        .iter()
        .cloned()
        .map(wasm_bindgen::JsValue::from)
        .collect::<Vec<_>>();
    let result = db(ctx)?
        .prepare(format!("SELECT id FROM tags WHERE id IN ({placeholders})"))
        .bind(&values)?
        .all()
        .await?;
    let known: HashSet<String> = result
        .results::<TagIdRow>()?
        .into_iter()
        .map(|row| row.id)
        .collect();

    Ok(ids
        .iter()
        .filter(|id| !known.contains(*id))
        .cloned()
        .collect())
}

/// Removes duplicate tag ids, preserving the first occurrence's order.
pub(crate) fn unique_tags(tags: &[String]) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::with_capacity(tags.len());
    tags.iter()
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect()
}

/// Builds the field-error response for a project carrying unknown tag ids.
pub(crate) fn unknown_tags_response() -> Result<Response> {
    validation_response("tags", unknown_tag_message())
}

/// Builds a one-field validation error response.
fn validation_response(field: &str, message: &str) -> Result<Response> {
    let mut errors = HashMap::new();
    errors.insert(field.to_owned(), message.to_owned());
    Ok(Response::from_json(&ValidationErrorResponse::new(errors))?.with_status(400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_are_dropped_and_order_is_kept() {
        let tags = vec![
            "vehicle".to_owned(),
            "3d_model".to_owned(),
            "vehicle".to_owned(),
        ];
        assert_eq!(
            unique_tags(&tags),
            vec!["vehicle".to_owned(), "3d_model".to_owned()]
        );
    }

    #[test]
    fn empty_lists_stay_empty() {
        assert_eq!(unique_tags(&[]), Vec::<String>::new());
    }
}
