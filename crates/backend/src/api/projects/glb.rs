//! GLB serving, conversion, and the IFC download redirect.

use serde::{Deserialize, Serialize};
use worker::{Env, Headers, HttpMetadata, Request, Response, Result, RouteContext, console_log};

use super::{
    GlbConversionJob, VersionKey, can_edit_project, delete_asset_env, latest_ifc_key,
    latest_visible_ifc_key, require_project, visible_version_ifc_key,
};
use crate::guards::{GuardOutcome, require_auth_with_rate_limit};
use crate::utils::{
    PROJECT_ASSETS_R2_BINDING, RateLimitNamespace, assets_bucket, db, db_env, error_response,
    forbidden, glb_conversion_queue, not_found, required_param,
};
use ifc_lite_export::{ExportError, GltfOptions, try_export_glb};

/// Builds the response headers for a binary project asset.
///
/// `Vary: Origin` keeps Cloudflare from replaying a cached body carrying one
/// frontend's CORS headers to a different origin. Without it a cross-origin
/// visitor could be handed an entry whose `Access-Control-Allow-Origin` does
/// not match, and the browser would reject the model.
pub(crate) fn asset_headers(content_type: &str) -> Result<Headers> {
    let headers = Headers::new();
    headers.set("Content-Type", content_type)?;
    headers.set("Vary", "Origin")?;
    headers.set(
        "Cache-Control",
        &format!(
            "public, max-age={}, immutable",
            crate::cache::ASSET_MAX_AGE_SECONDS
        ),
    )?;
    Ok(headers)
}

/// Rebuilds the headers of a cached asset body.
///
/// Stored entries carry the headers they were written with, but CORS has not
/// been applied yet at this point, so they are replayed as-is.
fn cached_asset_headers(cached: &Response) -> Result<Headers> {
    let headers = Headers::new();
    let source = cached.headers();
    for name in ["Content-Type", "Cache-Control", "Content-Disposition"] {
        if let Ok(Some(value)) = source.get(name) {
            headers.set(name, &value)?;
        }
    }
    headers.set("Vary", "Origin")?;
    Ok(headers)
}

/// Redirects a legacy IFC download link to the public R2 object.
///
/// This is the URL the frontend uses to download a version, so the version's
/// `downloads` counter is bumped here before redirecting. The project-level
/// counter is still updated separately by the `PROJECT_DOWNLOADS` call.
pub(crate) async fn serve_ifc(_req: Request, ctx: RouteContext<()>) -> Result<Response> {
    // The router captures the raw path segment, so a filename with spaces or
    // non-ASCII characters arrives percent-encoded and would never match the
    // decoded value stored in the database.
    let version_id = percent_decode(&required_param(&ctx, "version_id")?);
    let filename = percent_decode(&required_param(&ctx, "filename")?);

    let result = db(&ctx)?
        .prepare("SELECT ifc_key FROM project_versions WHERE id = ?1 AND filename = ?2")
        .bind(&[version_id.clone().into(), filename.into()])?
        .all()
        .await?;
    let keys: Vec<VersionKey> = result.results::<VersionKey>()?;
    let Some(key) = keys.into_iter().next() else {
        return not_found("Not found");
    };

    if let Err(err) = db(&ctx)?
        .prepare("UPDATE project_versions SET downloads = downloads + 1 WHERE id = ?1")
        .bind(&[version_id.into()])?
        .run()
        .await
    {
        console_log!("serve_ifc: failed to count the download: {err:?}");
    }

    let origin = ctx.env.var("ASSET_ORIGIN").map(|var| var.to_string())?;
    let location = format!("{}/{}", origin.trim_end_matches('/'), key.ifc_key);

    let headers = Headers::new();
    headers.set("Location", &location)?;
    Ok(Response::empty()?.with_status(302).with_headers(headers))
}

/// Decodes a percent-encoded path segment into UTF-8.
///
/// Invalid escape sequences and bytes that do not form valid UTF-8 are left
/// as-is, matching the lenient decoding browsers apply so a malformed link can
/// still resolve to a stored key rather than failing the whole lookup.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let high = (bytes[i + 1] as char).to_digit(16);
            let low = (bytes[i + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                #[allow(clippy::cast_possible_truncation)]
                out.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Builds a `Content-Disposition: attachment` value for a user-controlled
/// filename.
///
/// Needed because IFC downloads are served from the public asset origin, and
/// browsers ignore the `download` attribute on cross-origin links: without this
/// header a click would navigate the page to the raw file instead of saving it.
///
/// The quoted `filename` fallback is restricted to printable ASCII with `"` and
/// `\` replaced, so the name cannot break out of the quoted string or inject
/// extra header content. When sanitization changed the name, an RFC 5987
/// `filename*` parameter carries the full percent-encoded UTF-8 name.
pub(crate) fn attachment_content_disposition(filename: &str) -> String {
    let ascii_filename: String = filename
        .chars()
        .map(|c| match c {
            '"' | '\\' => '_',
            c if c.is_ascii() && !c.is_ascii_control() => c,
            _ => '_',
        })
        .collect();
    if ascii_filename == filename {
        format!("attachment; filename=\"{ascii_filename}\"")
    } else {
        format!(
            "attachment; filename=\"{ascii_filename}\"; filename*=UTF-8''{}",
            rfc5987_encode(filename)
        )
    }
}

/// Percent-encodes a value for an RFC 5987 `filename*` parameter, keeping the
/// `attr-char` set unencoded as required by the grammar.
fn rfc5987_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'0'..=b'9'
            | b'a'..=b'z'
            | b'A'..=b'Z'
            | b'!'
            | b'#'
            | b'$'
            | b'&'
            | b'+'
            | b'-'
            | b'.'
            | b'^'
            | b'_'
            | b'`'
            | b'|'
            | b'~' => out.push(char::from(byte)),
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

/// Returns the R2 key used to cache a project's converted GLB.
///
/// The key is keyed by IFC object, so every selectable version converts into
/// its own cache entry and swapping versions never needs a purge.
fn glb_key_for_ifc(ifc_key: &str) -> String {
    format!("{ifc_key}.glb")
}

/// Returns the R2 key used to cache per-primitive metadata for the GLB.
///
/// The key is versioned so deployments pick up metadata format additions
/// (such as material names) without waiting for a new IFC upload.
fn glb_metadata_key_for_ifc(ifc_key: &str) -> String {
    format!("{ifc_key}.metadata-v2.json")
}

/// Deletes an IFC object and the GLB and metadata caches derived from it.
///
/// Every deletion is best-effort, matching [`delete_asset_env`], so a transient
/// R2 failure cannot keep the database row from being removed.
pub(crate) async fn delete_version_assets(env: &Env, ifc_key: &str) {
    delete_asset_env(env, ifc_key).await;
    delete_asset_env(env, &glb_key_for_ifc(ifc_key)).await;
    delete_asset_env(env, &glb_metadata_key_for_ifc(ifc_key)).await;
}

/// Metadata for a single primitive in the converted GLB.
#[derive(Debug, Serialize, Deserialize)]
struct GltfPrimitiveMetadata {
    express_id: Option<u32>,
    global_id: Option<String>,
    name: Option<String>,
    ifc_type: Option<String>,
    /// IFC material names associated with the primitive's source entity.
    #[serde(default)]
    materials: Vec<String>,
}

/// Extracts per-primitive metadata from a binary GLB.
///
/// The exporter stores IFC information in each node's `extras`: `expressId`,
/// `ifcType`, and optionally `GlobalId`. This function walks the default scene in
/// the same depth-first order that `three-d-asset` uses when flattening nodes to
/// primitives, so the returned array index matches the primitive index used by
/// the viewer's raycaster.
fn extract_glb_metadata(glb_bytes: &[u8]) -> Vec<GltfPrimitiveMetadata> {
    if glb_bytes.len() <= 12 {
        return Vec::new();
    }

    let json_chunk_len = match glb_bytes.get(12..16).and_then(|s| s.try_into().ok()) {
        Some(bytes) => u32::from_le_bytes(bytes) as usize,
        None => return Vec::new(),
    };
    let json_chunk_type = match glb_bytes.get(16..20).and_then(|s| s.try_into().ok()) {
        Some(bytes) => u32::from_le_bytes(bytes),
        None => return Vec::new(),
    };
    if json_chunk_type != 0x4E4F_534A {
        return Vec::new();
    }

    let json_start: usize = 20;
    let json_end = json_start.saturating_add(json_chunk_len);
    if json_end > glb_bytes.len() {
        return Vec::new();
    }
    let json: serde_json::Value = match serde_json::from_slice(&glb_bytes[json_start..json_end]) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };

    let nodes = json
        .get("nodes")
        .and_then(serde_json::Value::as_array)
        .cloned();
    let meshes = json
        .get("meshes")
        .and_then(serde_json::Value::as_array)
        .cloned();
    let Some(nodes) = nodes else {
        return Vec::new();
    };

    let default_scene = json
        .get("scene")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0)
        .try_into()
        .unwrap_or(0usize);
    let scenes = json
        .get("scenes")
        .and_then(serde_json::Value::as_array)
        .cloned();
    let root_indices: Vec<usize> = scenes
        .as_ref()
        .and_then(|s| s.get(default_scene))
        .and_then(|s| s.get("nodes"))
        .and_then(serde_json::Value::as_array)
        .map_or_else(
            || (0..nodes.len()).collect(),
            |arr| {
                arr.iter()
                    .filter_map(|v| v.as_u64().and_then(|n| n.try_into().ok()))
                    .collect()
            },
        );

    let mut result = Vec::new();
    for index in root_indices {
        visit_gltf_node(index, &nodes, meshes.as_deref(), &mut result);
    }
    result
}

fn visit_gltf_node(
    index: usize,
    nodes: &[serde_json::Value],
    meshes: Option<&[serde_json::Value]>,
    out: &mut Vec<GltfPrimitiveMetadata>,
) {
    let Some(node) = nodes.get(index) else {
        return;
    };

    let name = node
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(String::from);
    let express_id = node
        .get("extras")
        .and_then(|e| e.get("expressId"))
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| n.try_into().ok());
    let ifc_type = node
        .get("extras")
        .and_then(|e| e.get("ifcType"))
        .and_then(serde_json::Value::as_str)
        .map(String::from);
    let global_id = node
        .get("extras")
        .and_then(|e| e.get("GlobalId"))
        .and_then(serde_json::Value::as_str)
        .map(String::from);

    if let Some(mesh_index) = node
        .get("mesh")
        .and_then(serde_json::Value::as_u64)
        .and_then(|n| n.try_into().ok())
    {
        let mesh_index: usize = mesh_index;
        let primitive_count = meshes
            .and_then(|list: &[serde_json::Value]| list.get(mesh_index))
            .and_then(|m: &serde_json::Value| m.get("primitives"))
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len);
        for _ in 0..primitive_count {
            out.push(GltfPrimitiveMetadata {
                express_id,
                global_id: global_id.clone(),
                name: name.clone(),
                ifc_type: ifc_type.clone(),
                materials: Vec::new(),
            });
        }
    }

    let children = node
        .get("children")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    for child in children {
        if let Some(child_index) = child.as_u64().and_then(|n| n.try_into().ok()) {
            visit_gltf_node(child_index, nodes, meshes, out);
        }
    }
}

/// Serves a project's IFC model converted to a binary GLB for the 3D viewer.
pub(crate) async fn serve_project_glb(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    serve_glb_asset(&req, &ctx, GlbAsset::Binary).await
}

/// Serves per-primitive metadata for a project's converted GLB.
pub(crate) async fn serve_project_glb_metadata(
    req: Request,
    ctx: RouteContext<()>,
) -> Result<Response> {
    serve_glb_asset(&req, &ctx, GlbAsset::Metadata).await
}

/// Which of the two derived GLB artifacts a request is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlbAsset {
    /// The binary GLB the viewer renders.
    Binary,
    /// The JSON mapping primitives to IFC entities.
    Metadata,
}

impl GlbAsset {
    fn bucket_key(self, ifc_key: &str) -> String {
        match self {
            Self::Binary => glb_key_for_ifc(ifc_key),
            Self::Metadata => glb_metadata_key_for_ifc(ifc_key),
        }
    }

    fn default_content_type(self) -> &'static str {
        match self {
            Self::Binary => "model/gltf-binary",
            Self::Metadata => "application/json",
        }
    }

    fn error_label(self) -> &'static str {
        match self {
            Self::Binary => "GLB cache object has no body",
            Self::Metadata => "GLB metadata cache object has no body",
        }
    }
}

/// Stores freshly converted GLB bytes under the requesting URL.
///
/// Called on the conversion path, which already holds the bytes in memory, so
/// warming costs a single cache write instead of a second R2 round trip. A
/// failure is logged away: the response is about to be served regardless.
pub(crate) async fn warm_glb_cache(req: &Request, project_id: &str, asset: GlbAsset, bytes: &[u8]) {
    let suffix = match asset {
        GlbAsset::Binary => "glb",
        GlbAsset::Metadata => "glb-metadata",
    };
    let Ok(headers) = asset_headers(asset.default_content_type()) else {
        return;
    };
    let key = crate::cache::project_asset_url(req, project_id, suffix);
    if let Err(err) = crate::cache::put_asset(&key, bytes.to_vec(), &headers).await {
        console_log!("warm_glb_cache: failed for {key}: {err:?}");
    }
}

/// Serves one of the derived GLB artifacts, from the edge cache when possible.
///
/// Both handlers follow the same sequence: locate the visible IFC version, try
/// the edge cache, then R2, converting on demand if neither holds the artifact.
/// The conversion writes both artifacts to R2, so a miss costs at most one
/// conversion per project rather than one per artifact.
async fn serve_glb_asset(
    req: &Request,
    ctx: &RouteContext<()>,
    asset: GlbAsset,
) -> Result<Response> {
    let id = required_param(ctx, "id")?;

    let version_id = req.url()?.query_pairs().find_map(|(key, value)| {
        if key == "version_id" && !value.is_empty() {
            Some(value.into_owned())
        } else {
            None
        }
    });

    let key = match version_id {
        Some(version_id) => visible_version_ifc_key(ctx, &id, &version_id).await?,
        None => latest_visible_ifc_key(ctx, &id).await?,
    };
    let Some(key) = key else {
        return not_found("No IFC model uploaded for this project");
    };

    if let Some(cache_key) = crate::cache::asset_cache_key(req)
        && let Some(mut cached) = crate::cache::get_asset(&cache_key).await
        && let Ok(bytes) = cached.bytes().await
    {
        return Ok(Response::from_bytes(bytes)?.with_headers(cached_asset_headers(&cached)?));
    }

    let bucket_key = asset.bucket_key(&key);
    let headers = asset_headers(asset.default_content_type())?;

    let Some(cached) = assets_bucket(ctx)?.get(&bucket_key).execute().await? else {
        return match ensure_glb_assets_cached(&ctx.env, &key).await? {
            Some(GlbConversion::Success(bytes)) => {
                warm_glb_cache(req, &id, asset, &bytes).await;
                Response::from_bytes(bytes).map(|resp| resp.with_headers(headers))
            }
            Some(GlbConversion::Rejected(reason)) => reason.response(),
            None => r2_asset_response(ctx, &bucket_key, &headers, asset.error_label()).await,
        };
    };

    let Some(body) = cached.body() else {
        return Err(worker::Error::RustError(asset.error_label().into()));
    };
    Response::from_body(body.response_body()?).map(|resp| resp.with_headers(headers))
}

/// Streams an object out of R2 with the given headers.
async fn r2_asset_response(
    ctx: &RouteContext<()>,
    bucket_key: &str,
    headers: &Headers,
    error_label: &str,
) -> Result<Response> {
    let object = assets_bucket(ctx)?
        .get(bucket_key)
        .execute()
        .await?
        .ok_or_else(|| worker::Error::RustError(error_label.to_string()))?;
    let body = object
        .body()
        .ok_or_else(|| worker::Error::RustError(error_label.to_string()))?;
    Response::from_body(body.response_body()?).map(|resp| resp.with_headers(headers.clone()))
}

/// Eagerly converts a project's IFC model to GLB and caches it, returning the
/// pipeline status so the client can report progress without waiting for the
/// first viewer open.
///
/// The caller must be able to edit the project. Returns a JSON body describing
/// whether the conversion succeeded, failed, or found no renderable geometry.
pub(crate) async fn convert_project_glb(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account =
        match require_auth_with_rate_limit(&req, &ctx, RateLimitNamespace::GlbConvert).await? {
            GuardOutcome::Account(account) => account,
            GuardOutcome::Response(resp) => return Ok(*resp),
        };
    let id = required_param(&ctx, "id")?;
    let project = match require_project(&ctx, &id).await? {
        Ok(project) => project,
        Err(resp) => return Ok(resp),
    };
    if !can_edit_project(&account, &project) {
        return forbidden("Forbidden");
    }

    let Some(key) = latest_ifc_key(&ctx, &id).await? else {
        return not_found("No IFC model uploaded for this project");
    };

    match ensure_glb_assets_cached(&ctx.env, &key).await? {
        Some(GlbConversion::Success(_)) | None => {
            Response::from_json(&serde_json::json!({ "status": "ready" }))
        }
        Some(GlbConversion::Rejected(reason)) => reason.response(),
    }
}

/// Outcome of converting a project's IFC model to GLB.
enum GlbConversion {
    /// The conversion produced valid geometry.
    Success(Vec<u8>),
    /// The conversion produced no artifact and cannot succeed by retrying.
    Rejected(GlbRejection),
}

/// Why a project's IFC model produced no GLB.
enum GlbRejection {
    /// The IFC model contained no renderable geometry.
    NoGeometry,
    /// A single GLB would exceed the `glTF` 32-bit (4 GiB) container limit.
    TooLarge,
    /// The exporter refused the model for another deterministic reason.
    ExportFailed(String),
}

impl GlbRejection {
    /// Builds the client-facing response for this rejection.
    fn response(&self) -> Result<Response> {
        match self {
            Self::NoGeometry => error_response("IFC model has no renderable geometry", 422),
            Self::TooLarge => error_response("IFC model is too large for a single GLB", 413),
            Self::ExportFailed(detail) => {
                console_log!("glb conversion refused: {detail}");
                error_response("IFC model cannot be converted to GLB", 422)
            }
        }
    }

    /// A one-line description for conversion logs.
    fn description(&self) -> &str {
        match self {
            Self::NoGeometry => "IFC model has no renderable geometry",
            Self::TooLarge => "IFC model is too large for a single GLB",
            Self::ExportFailed(detail) => detail,
        }
    }
}

/// Converts the IFC object at `key` to GLB, caches both the GLB and a
/// per-primitive metadata file, and returns the outcome. Cache hits return
/// `None` so callers can serve the cached body directly.
///
/// Only storage failures return `Err`. A deterministic export failure is
/// reported as [`GlbConversion::Rejected`] so callers and the conversion queue
/// do not retry a conversion that cannot succeed.
async fn ensure_glb_assets_cached(env: &Env, ifc_key: &str) -> Result<Option<GlbConversion>> {
    let bucket = env.bucket(PROJECT_ASSETS_R2_BINDING)?;
    let glb_cache_key = glb_key_for_ifc(ifc_key);
    let metadata_cache_key = glb_metadata_key_for_ifc(ifc_key);
    let glb_cached = bucket.get(&glb_cache_key).execute().await?.is_some();
    let metadata_cached = bucket.get(&metadata_cache_key).execute().await?.is_some();

    if glb_cached && metadata_cached {
        return Ok(None);
    }

    let object = bucket
        .get(ifc_key)
        .execute()
        .await?
        .ok_or_else(|| worker::Error::RustError("IFC model not found".into()))?;
    let body = object
        .body()
        .ok_or_else(|| worker::Error::RustError("IFC object has no body".into()))?;
    let ifc_bytes = body.bytes().await?;

    let glb_bytes = match try_export_glb(
        &ifc_bytes,
        &GltfOptions::default().with_include_metadata(true),
    ) {
        Ok(bytes) => bytes,
        Err(ExportError::NoRenderGeometry) => {
            return Ok(Some(GlbConversion::Rejected(GlbRejection::NoGeometry)));
        }
        Err(ExportError::TooLarge { .. }) => {
            return Ok(Some(GlbConversion::Rejected(GlbRejection::TooLarge)));
        }
        Err(err) => {
            return Ok(Some(GlbConversion::Rejected(GlbRejection::ExportFailed(
                err.to_string(),
            ))));
        }
    };

    let mut metadata = extract_glb_metadata(&glb_bytes);
    let material_names = crate::materials::extract_material_names(&ifc_bytes);
    for primitive in &mut metadata {
        primitive.materials = primitive
            .express_id
            .and_then(|id| material_names.get(&id).cloned())
            .unwrap_or_default();
    }
    let metadata_json = serde_json::to_vec(&serde_json::json!({ "primitives": metadata }))?;

    let glb_http_metadata = HttpMetadata {
        content_type: Some("model/gltf-binary".to_string()),
        ..Default::default()
    };
    let metadata_http_metadata = HttpMetadata {
        content_type: Some("application/json".to_string()),
        ..Default::default()
    };

    bucket
        .put(&glb_cache_key, glb_bytes.clone())
        .http_metadata(glb_http_metadata)
        .execute()
        .await?;
    bucket
        .put(&metadata_cache_key, metadata_json)
        .http_metadata(metadata_http_metadata)
        .execute()
        .await?;

    Ok(Some(GlbConversion::Success(glb_bytes)))
}

/// Queues a GLB conversion for a newly uploaded IFC version.
///
/// Enqueue failures are logged and swallowed: the conversion also runs lazily
/// the first time the viewer requests the GLB, so a dropped message only costs
/// latency, not correctness.
pub(crate) async fn enqueue_glb_conversion(env: &Env, project_id: &str, ifc_key: &str) {
    let job = GlbConversionJob {
        project_id: project_id.to_string(),
        ifc_key: ifc_key.to_string(),
    };
    if let Err(err) = enqueue_job(env, job).await {
        console_log!("enqueue_glb_conversion: failed for project {project_id}: {err:?}");
    }
}

/// Sends a [`GlbConversionJob`] to the conversion queue.
pub(crate) async fn enqueue_job(env: &Env, job: GlbConversionJob) -> Result<()> {
    glb_conversion_queue(env)?.send(job).await
}

/// Converts a queued IFC version to GLB, retrying the message only when the
/// conversion fails for a transient reason (for example, R2 read errors).
///
/// A deterministic export failure is acknowledged after it is logged: retrying
/// cannot change the model, so it must not consume the batch's retry budget or
/// reach the dead-letter queue.
///
/// A batch is acknowledged once every message has been processed; messages that
/// failed transiently are retried together in the next batch delivery.
///
/// A deleted version is acknowledged without work. The row is checked before
/// conversion so a message for a removed version cannot recreate its caches,
/// and again afterwards so a deletion that raced the conversion still has its
/// fresh caches removed instead of leaving orphaned objects behind.
async fn run_glb_conversion_job(env: &Env, job: &GlbConversionJob) -> Result<()> {
    if !version_row_exists(env, &job.ifc_key).await? {
        return Ok(());
    }
    match ensure_glb_assets_cached(env, &job.ifc_key).await {
        Ok(outcome) => {
            if let Some(GlbConversion::Rejected(reason)) = &outcome {
                console_log!(
                    "run_glb_conversion_job: conversion rejected for project {}: {}",
                    job.project_id,
                    reason.description()
                );
            }
            if !version_row_exists(env, &job.ifc_key).await? {
                delete_version_assets(env, &job.ifc_key).await;
            }
            Ok(())
        }
        Err(err) => {
            console_log!(
                "run_glb_conversion_job: conversion failed for project {}: {err:?}",
                job.project_id
            );
            Err(err)
        }
    }
}

/// Returns whether `ifc_key` is still recorded for some project version.
async fn version_row_exists(env: &Env, ifc_key: &str) -> Result<bool> {
    let rows = db_env(env)?
        .prepare("SELECT ifc_key FROM project_versions WHERE ifc_key = ?1")
        .bind(&[ifc_key.into()])?
        .all()
        .await?
        .results::<VersionKey>()?;
    Ok(!rows.is_empty())
}

/// Name of the dead-letter queue that receives failed conversion jobs.
pub(crate) const GLB_CONVERSION_DLQ_QUEUE: &str = "cadiotheka-glb-conversion-dlq";

/// Queue consumer entry point for GLB conversion jobs.
///
/// Messages that fail are retried via [`MessageBatch::retry_all`]; the rest are
/// acknowledged. Returning `Ok(())` lets the runtime discard the batch only
/// after it has been fully processed.
pub(crate) async fn handle_glb_conversion_queue(
    batch: worker::MessageBatch<GlbConversionJob>,
    env: Env,
    _ctx: worker::Context,
) -> Result<()> {
    let messages = match batch.messages() {
        Ok(messages) => messages,
        Err(err) => {
            console_log!("handle_glb_conversion_queue: failed to decode batch: {err:?}");
            return Err(err);
        }
    };

    let mut saw_failure = false;
    for message in &messages {
        if run_glb_conversion_job(&env, message.body()).await.is_err() {
            saw_failure = true;
        }
    }

    if saw_failure {
        batch.retry_all();
    } else {
        batch.ack_all();
    }
    Ok(())
}

/// Handles a batch that exhausted its retries and reached the dead-letter queue.
///
/// The job is recorded with its failure and acknowledged unconditionally: a dead
/// letter is terminal, so returning an error here would only loop the message.
/// Nothing retries automatically afterwards, which is why the log line names the
/// project and its IFC key — that is the only record of what went wrong.
pub(crate) fn handle_glb_dead_letter_queue(
    batch: &worker::MessageBatch<GlbConversionJob>,
) -> Result<()> {
    let messages = match batch.messages() {
        Ok(messages) => messages,
        Err(err) => {
            console_log!("handle_glb_dead_letter_queue: failed to decode batch: {err:?}");
            return Err(err);
        }
    };

    for message in &messages {
        let job = message.body();
        console_log!(
            "glb conversion exhausted retries: project={} ifc_key={}",
            job.project_id,
            job.ifc_key
        );
    }

    batch.ack_all();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{extract_glb_metadata, percent_decode};

    #[test]
    fn percent_decode_matches_encoded_path_segments() {
        assert_eq!(
            percent_decode("4314-PB01%20IFC%20tbv%20HSB%20en%20DAK%20261026.ifc"),
            "4314-PB01 IFC tbv HSB en DAK 261026.ifc"
        );
        assert_eq!(percent_decode("plain-name.ifc"), "plain-name.ifc");
        assert_eq!(percent_decode("caf%C3%A9.ifc"), "caf\u{e9}.ifc");
        assert_eq!(percent_decode("bad%2"), "bad%2");
    }

    #[test]
    fn extract_glb_metadata_maps_primitives_to_express_ids() {
        let glb = build_test_glb(
            r#"{
                "scene": 0,
                "scenes": [{"nodes": [0, 1]}],
                "nodes": [
                    {"name": "Wall-1", "mesh": 0, "extras": {"expressId": 123, "ifcType": "IfcWall", "GlobalId": "ABC"}},
                    {"name": "Door-1", "mesh": 1, "extras": {"expressId": 456, "ifcType": "IfcDoor"}}
                ],
                "meshes": [
                    {"primitives": [{"attributes": {"POSITION": 0}}]},
                    {"primitives": [
                        {"attributes": {"POSITION": 1}},
                        {"attributes": {"POSITION": 2}}
                    ]}
                ]
            }"#,
        );

        let metadata = extract_glb_metadata(&glb);

        assert_eq!(metadata.len(), 3);
        assert_eq!(metadata[0].express_id, Some(123));
        assert_eq!(metadata[0].global_id.as_deref(), Some("ABC"));
        assert_eq!(metadata[0].name.as_deref(), Some("Wall-1"));
        assert_eq!(metadata[0].ifc_type.as_deref(), Some("IfcWall"));
        assert_eq!(metadata[1].express_id, Some(456));
        assert_eq!(metadata[1].global_id.as_deref(), None);
        assert_eq!(metadata[1].name.as_deref(), Some("Door-1"));
        assert_eq!(metadata[1].ifc_type.as_deref(), Some("IfcDoor"));
        assert_eq!(metadata[2].express_id, Some(456));
        assert_eq!(metadata[2].name.as_deref(), Some("Door-1"));
        assert_eq!(metadata[2].ifc_type.as_deref(), Some("IfcDoor"));
    }

    #[test]
    fn extract_glb_metadata_returns_empty_for_short_bytes() {
        assert!(extract_glb_metadata(b"glTF\x02\x00\x00\x00").is_empty());
    }

    fn build_test_glb(json: &str) -> Vec<u8> {
        #![allow(clippy::cast_possible_truncation)]

        let json_bytes = json.as_bytes();
        let chunk_len = json_bytes.len() as u32;
        let total_len = 12 + 8 + chunk_len;
        let mut glb = Vec::with_capacity(total_len as usize);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&total_len.to_le_bytes());
        glb.extend_from_slice(&chunk_len.to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes());
        glb.extend_from_slice(json_bytes);
        glb
    }
}
