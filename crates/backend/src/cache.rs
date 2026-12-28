//! Edge caching for public anonymous JSON reads and derived assets.
//!
//! Anonymous project listings and public account listings can be served straight
//! from the Cloudflare cache instead of reading D1 on every request. Signed-in
//! project listings bypass the shared cache so their visible drafts stay private.
//!
//! Cache keys carry a per-listing generation stored in KV, and every write
//! advances it. A single KV write therefore retires every cached page of a
//! listing at once, including the `?limit=`/`?offset=` variants the frontend
//! actually requests. Purging page keys one by one was both incomplete, since
//! only the unpaged key was ever deleted, and unbounded, since a client can ask
//! for any page size.
//!
//! Listing bodies and project total counts are cached, but CORS headers are not.
//! The Cache API matches a plain fetch of the request URL as readily as a Worker
//! lookup, and Cloudflare's own cache sits in front of this Worker, so a stored
//! response carrying CORS is either replayed to a different origin or returned as
//! a cache hit whose headers the fetch handler never gets to rewrite.
//!
//! Invalidation is best-effort, so entries carry a short `max-age` to bound
//! how long a body can outlive the write that should have purged it.
//!
//! Binary assets (converted GLBs, IFC models) are cached under their full
//! request URL, which is already versioned — an IFC download URL carries the
//! version id, and any write that changes a project's GLB deletes the R2
//! object. Those entries can therefore be stored for a year with `immutable`,
//! which keeps megabyte-sized model bodies out of the Worker on repeat views.

use worker::{Cache, Headers, Response, Result, console_log};

/// Cache instance name. Cloudflare only honors the `default` cache for
/// Worker-originated `put`/`get` calls.
const CACHE_NAME: &str = "default";

/// Path of the public project listing.
pub(crate) const PROJECTS_LIST_PATH: &str = "/data/projects";
/// Path of the public account listing.
pub(crate) const ACCOUNTS_LIST_PATH: &str = "/data/accounts";

/// Seconds a cached listing stays fresh in the edge cache.
///
/// Bounds staleness when a purge fails, at the cost of one D1 read per page
/// per minute. The Worker `put`s without a TTL, so this header is what makes
/// the edge treat the entry as expired.
pub(crate) const LIST_CACHE_MAX_AGE_SECONDS: u32 = 60;

/// Cache key for a listing page served to a specific origin.
///
/// Page size and offset live in the query string, so each page gets its own
/// entry rather than every `?limit=`/`?offset=` combination sharing one
/// response. The origin scopes the entry to the visitor's public origin, which
/// keeps local development from colliding with production.
///
/// `generation` namespaces every page of a listing. It is bumped on writes, so
/// invalidating a listing is a single write rather than an attempt to
/// enumerate every page size and offset a client might have requested.
pub(crate) fn list_cache_key(
    origin: &str,
    path: &str,
    generation: u64,
    query: Option<&str>,
) -> String {
    match query {
        Some(query) if !query.is_empty() => {
            format!("{origin}{path}?gen={generation}&{query}")
        }
        _ => format!("{origin}{path}?gen={generation}"),
    }
}

/// Header carrying the number of rows matching a listing's filters.
///
/// The client cannot derive it from a page, so every listing response states
/// it. Cross-origin reads require it in `Access-Control-Expose-Headers`.
pub(crate) const TOTAL_COUNT_HEADER: &str = "X-Total-Count";

/// Returns the cached body for `key`, if present.
///
/// Only the body is restored; callers that need headers must not rely on the
/// cached copy carrying them.
pub(crate) async fn get(key: &str) -> Option<String> {
    get_with_total(key).await.map(|(body, _)| body)
}

/// Returns the cached body and total count for `key`, if present.
///
/// The total is stored as a response header so a cache hit can answer with the
/// same headers a fresh query would have produced.
pub(crate) async fn get_with_total(key: &str) -> Option<(String, Option<u64>)> {
    let cache = Cache::open(CACHE_NAME.to_string()).await;
    match cache.get(key.to_string(), true).await {
        Ok(Some(mut response)) => {
            let total = response
                .headers()
                .get(TOTAL_COUNT_HEADER)
                .ok()
                .flatten()
                .and_then(|value| value.parse().ok());
            let body = response.text().await.ok()?;
            Some((body, total))
        }
        Ok(None) => None,
        Err(err) => {
            console_log!("cache: get failed for {key}: {err:?}");
            None
        }
    }
}

/// Stores a listing body under `key`.
///
/// The body is stored without headers so a later visitor cannot receive
/// headers built for someone else; [`list_response`] decorates whatever is
/// served.
pub(crate) async fn put(key: &str, body: &str) -> Result<()> {
    put_with_total(key, body, None).await
}

/// Stores a listing body along with the total row count.
///
/// The total rides in a response header so [`get_with_total`] can answer a
/// cache hit with the same headers a fresh query would produce.
pub(crate) async fn put_with_total(key: &str, body: &str, total: Option<u64>) -> Result<()> {
    let cache = Cache::open(CACHE_NAME.to_string()).await;
    let response = Response::ok(body)?;
    if let Some(total) = total {
        response
            .headers()
            .set(TOTAL_COUNT_HEADER, &total.to_string())?;
    }
    cache.put(key.to_string(), response).await
}

/// KV key holding the current generation of a listing.
fn generation_key(path: &str) -> String {
    format!("list_generation:{path}")
}

/// Returns the current generation of a listing, or `0` when it was never
/// bumped.
///
/// A missing value is not an error: it simply means no write has invalidated
/// the listing yet, so every page shares generation zero.
pub(crate) async fn generation(kv: &worker::KvStore, path: &str) -> u64 {
    match kv.get(&generation_key(path)).text().await {
        Ok(Some(value)) => value.trim().parse().unwrap_or(0),
        Ok(None) => 0,
        Err(err) => {
            console_log!("cache: generation read failed for {path}: {err:?}");
            0
        }
    }
}

/// Advances the generation of a listing, invalidating every cached page of it.
///
/// This replaces deleting pages one by one: a single KV write retires every
/// `?limit=`/`?offset=` variant at once, including pages that were never
/// purged before. The old entries are left to expire under their `max-age`
/// rather than being enumerated.
pub(crate) async fn invalidate_list(kv: &worker::KvStore, path: &str) {
    let next = generation(kv, path).await.saturating_add(1);
    match kv.put(&generation_key(path), next.to_string()) {
        Ok(builder) => {
            if let Err(err) = builder.execute().await {
                console_log!("cache: generation bump failed for {path}: {err:?}");
            }
        }
        Err(err) => console_log!("cache: generation bump failed for {path}: {err:?}"),
    }
}

/// Advances a listing generation, logging and swallowing a missing KV binding.
///
/// Invalidation runs after the write that changed the listing, so a missing
/// binding must not turn a successful mutation into an error. The stale pages
/// simply expire under their `max-age`.
pub(crate) async fn invalidate_list_best_effort(ctx: &worker::RouteContext<()>, path: &str) {
    match crate::utils::kv(ctx) {
        Ok(kv) => invalidate_list(&kv, path).await,
        Err(err) => console_log!("cache: cannot invalidate {path}: no KV binding: {err:?}"),
    }
}

/// Seconds a binary asset stays fresh once it reaches a browser or the edge.
///
/// IFC download URLs carry the version id, and a project's GLB and metadata URLs
/// are purged by the writes that replace their R2 bodies, so a long TTL is safe
/// as long as every write path remembers to purge.
pub(crate) const ASSET_MAX_AGE_SECONDS: u32 = 31_536_000;

/// Returns the full URL a cached asset is keyed by.
///
/// Assets are keyed by their absolute request URL rather than by origin plus
/// path: the Cache API normalizes URL keys differently from the listing keys
/// above, and a real URL also lets a stored entry be looked up later.
pub(crate) fn asset_cache_key(req: &worker::Request) -> Option<String> {
    req.url().ok().map(|url| url.to_string())
}

/// Stores a binary asset body under its request URL.
///
/// `headers` must carry `Content-Type` and `Cache-Control`; the body is stored
/// with them so a cache hit inside a Worker can be replayed byte for byte. The
/// entry is only ever read back by a request for the same URL.
pub(crate) async fn put_asset(key: &str, body: Vec<u8>, headers: &Headers) -> Result<()> {
    let cache = Cache::open(CACHE_NAME.to_string()).await;
    let mut response = Response::from_bytes(body)?;
    for (name, value) in headers.entries() {
        response.headers_mut().set(&name, &value)?;
    }
    cache.put(key.to_string(), response).await
}

/// Returns the cached asset stored under `key`, if present.
pub(crate) async fn get_asset(key: &str) -> Option<Response> {
    let cache = Cache::open(CACHE_NAME.to_string()).await;
    match cache.get(key.to_string(), false).await {
        Ok(response) => response,
        Err(err) => {
            console_log!("cache: asset get failed for {key}: {err:?}");
            None
        }
    }
}

/// Removes the cached entry for a single asset URL.
///
/// Asset entries are keyed by the full request URL a visitor used, and a Worker
/// cannot enumerate the origins it was reached from, so callers pass the URL of
/// the request that triggered the write. Cloudflare partitions entries by the
/// `Vary: Origin` header, and a purge drops every partition of the URL.
pub(crate) async fn purge_asset(url: &str) {
    let cache = Cache::open(CACHE_NAME.to_string()).await;
    if let Err(err) = cache.delete(url.to_string(), false).await {
        console_log!("cache: asset purge failed for {url}: {err:?}");
    }
}

/// Returns the URL of a project's derived asset as seen on the API host.
///
/// Derived from `req` rather than from `public_origin` so the key matches the
/// URL the browser actually requested: that is the URL a cache hit is looked up
/// under, and purging anything else would leave the entry behind.
pub(crate) fn project_asset_url(req: &worker::Request, project_id: &str, suffix: &str) -> String {
    match req.url() {
        Ok(url) => project_asset_url_for(&url, project_id, suffix),
        Err(_) => format!("/data/projects/{project_id}/{suffix}"),
    }
}

/// Builds the asset URL for `project_id` from any URL on the API host.
///
/// Keeps the request's origin and scheme, then replaces the path so the result
/// is the exact URL a viewer requests for the artifact.
pub(crate) fn project_asset_url_for(base: &worker::Url, project_id: &str, suffix: &str) -> String {
    let mut url = base.clone();
    url.set_path(&format!("/data/projects/{project_id}/{suffix}"));
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

/// Returns the `Cache-Control` value applied to listing responses.
///
/// `s-maxage` mirrors `max-age` so the edge may serve repeat requests without
/// invoking the Worker, which is what keeps the per-request KV read for the
/// listing generation off the hot path.
#[must_use]
pub(crate) fn list_cache_control() -> String {
    format!("public, max-age={LIST_CACHE_MAX_AGE_SECONDS}, s-maxage={LIST_CACHE_MAX_AGE_SECONDS}")
}

/// Builds a listing response with the JSON and caching headers.
pub(crate) fn list_response(body: &str) -> Result<Response> {
    list_response_with_total(body, None)
}

/// Builds a cached listing response, stating how many rows matched.
pub(crate) fn list_response_with_total(body: &str, total: Option<u64>) -> Result<Response> {
    let headers = Headers::new();
    headers.set("Content-Type", "application/json")?;
    headers.set("Cache-Control", &list_cache_control())?;
    headers.set("Vary", LISTING_VARY)?;
    if let Some(total) = total {
        headers.set(TOTAL_COUNT_HEADER, &total.to_string())?;
    }
    Ok(Response::ok(body)?.with_headers(headers))
}

/// `Vary` value for listing responses.
///
/// The origin decides the echoed CORS headers, and the cookie decides whether
/// the response carries the viewer's drafts. A shared cache must key on both so
/// one visitor's listing is never served to another.
pub(crate) const LISTING_VARY: &str = "Origin, Cookie";

/// `Cache-Control` value for listings personalized for the requesting account.
///
/// A signed-in listing includes the viewer's own drafts, so neither the browser
/// nor a shared edge cache may store it under a URL other visitors request.
pub(crate) const PRIVATE_CACHE_CONTROL: &str = "private, no-store";

/// Builds a listing response for a signed-in viewer, excluded from shared
/// caching.
pub(crate) fn private_list_response_with_total(body: &str, total: Option<u64>) -> Result<Response> {
    let headers = Headers::new();
    headers.set("Content-Type", "application/json")?;
    headers.set("Cache-Control", PRIVATE_CACHE_CONTROL)?;
    headers.set("Vary", LISTING_VARY)?;
    if let Some(total) = total {
        headers.set(TOTAL_COUNT_HEADER, &total.to_string())?;
    }
    Ok(Response::ok(body)?.with_headers(headers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_urls_build_canonical_paths() -> Result<(), worker::url::ParseError> {
        let base = worker::Url::parse("https://api.cadiotheka.com/data/projects/proj-1/glb?x=1")?;
        assert_eq!(
            project_asset_url_for(&base, "proj-1", "glb"),
            "https://api.cadiotheka.com/data/projects/proj-1/glb"
        );
        assert_eq!(
            project_asset_url_for(&base, "proj-1", "glb-metadata"),
            "https://api.cadiotheka.com/data/projects/proj-1/glb-metadata"
        );
        Ok(())
    }

    #[test]
    fn project_asset_url_keeps_request_origin() -> Result<(), worker::url::ParseError> {
        let base = worker::Url::parse("http://localhost:8787/data/projects/p/glb")?;
        assert_eq!(
            project_asset_url_for(&base, "other", "glb"),
            "http://localhost:8787/data/projects/other/glb"
        );
        Ok(())
    }

    #[test]
    fn list_cache_key_includes_query_for_paging() {
        let key = list_cache_key(
            "https://api.cadiotheka.com",
            PROJECTS_LIST_PATH,
            0,
            Some("limit=10&offset=20"),
        );
        assert_eq!(
            key,
            "https://api.cadiotheka.com/data/projects?gen=0&limit=10&offset=20"
        );
    }

    #[test]
    fn list_cache_key_omits_empty_query() {
        assert_eq!(
            list_cache_key("https://api.cadiotheka.com", ACCOUNTS_LIST_PATH, 0, None),
            "https://api.cadiotheka.com/data/accounts?gen=0"
        );
        assert_eq!(
            list_cache_key(
                "https://api.cadiotheka.com",
                ACCOUNTS_LIST_PATH,
                0,
                Some("")
            ),
            "https://api.cadiotheka.com/data/accounts?gen=0"
        );
    }

    #[test]
    fn list_cache_key_differs_between_pages() {
        assert_ne!(
            list_cache_key("https://a", PROJECTS_LIST_PATH, 0, None),
            list_cache_key("https://a", PROJECTS_LIST_PATH, 0, Some("offset=100"))
        );
    }

    /// A generation bump must retire every page of a listing at once, which is
    /// what makes a delete visible to a client that asked for a specific page.
    #[test]
    fn generations_never_share_a_key() {
        let page = Some("limit=500&offset=0");
        assert_ne!(
            list_cache_key("https://a", PROJECTS_LIST_PATH, 1, page),
            list_cache_key("https://a", PROJECTS_LIST_PATH, 2, page)
        );
    }

    /// The edge only skips the Worker when a shared-cache TTL is present.
    #[test]
    fn listing_cache_control_allows_shared_caching() {
        assert_eq!(
            list_cache_control(),
            "public, max-age=60, s-maxage=60",
            "the edge needs s-maxage to serve listings without invoking the Worker"
        );
    }

    /// Signed-in listings carry drafts and must never be stored by a shared
    /// cache under an otherwise anonymous URL.
    #[test]
    fn viewer_listings_are_excluded_from_shared_caching() {
        assert_eq!(PRIVATE_CACHE_CONTROL, "private, no-store");
    }

    /// The CORS origin and the session cookie both change a listing response, so
    /// an edge cache must never collapse them.
    #[test]
    fn listing_vary_covers_origin_and_cookie() {
        assert_eq!(LISTING_VARY, "Origin, Cookie");
    }
}
