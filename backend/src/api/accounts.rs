use serde::{Deserialize, Serialize};
use shared::accounts::Role;
use worker::{Request, Response, Result, RouteContext};

use crate::api::auth::Provider;
use crate::guards::{GuardOutcome, require_auth};
use crate::utils::{
    bad_request, db, forbidden, js_option, kv, list_window, not_found, now_utc, required_param,
};

/// Column list for the full account record.
///
/// The provider columns come from a single left join onto the account's earliest
/// linked provider, rather than a correlated subquery per column: the original
/// form ran the same lookup twice for every row, which D1 bills as rows read.
/// Both columns come from the same joined row, so `provider` and `provider_id`
/// always describe one provider instead of two independently chosen ones.
const SELECT_ACCOUNT_COLUMNS: &str = "SELECT a.id, a.username, a.display_name, a.email, a.role, a.bio, a.avatar_url, a.created_at, a.verified, a.viewer_preferences, first_provider.provider as provider, first_provider.provider_id as provider_id FROM accounts a LEFT JOIN account_providers first_provider ON first_provider.account_id = a.id AND first_provider.created_at = (SELECT MIN(created_at) FROM account_providers WHERE account_id = a.id)";

/// Column list for the public account record, which omits private fields.
const SELECT_PUBLIC_ACCOUNT_COLUMNS: &str = "SELECT a.id, a.username, a.display_name, a.role, a.bio, a.avatar_url, a.created_at, a.verified, first_provider.provider as provider, first_provider.provider_id as provider_id FROM accounts a LEFT JOIN account_providers first_provider ON first_provider.account_id = a.id AND first_provider.created_at = (SELECT MIN(created_at) FROM account_providers WHERE account_id = a.id)";

/// Most ids `?ids=` resolves in one request, matching the listing's own limit.
const MAX_LOOKUP_IDS: usize = 100;

/// Full account record including private fields.
///
/// This shape is only serialized to the account owner (`/auth/me`) or used
/// internally. Public endpoints serialize [`PublicAccount`] instead so that
/// `email` and `viewer_preferences` are never exposed to other users.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct Account {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub role: Role,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub created_at: String,
    /// D1 stores booleans as integers, so this field is an `i32` instead of a `bool`.
    pub verified: i32,
    /// JSON blob storing account-scoped viewer preferences.
    #[serde(default)]
    pub viewer_preferences: String,
    /// OAuth provider used to create this account, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    /// Provider-scoped unique identifier for this account, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
}

/// Public representation of an account returned by unauthenticated endpoints.
///
/// Mirrors [`Account`] without the private `email` and `viewer_preferences`
/// fields.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub(crate) struct PublicAccount {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub created_at: String,
    /// D1 stores booleans as integers, so this field is an `i32` instead of a `bool`.
    pub verified: i32,
    /// OAuth provider used to create this account, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    /// Provider-scoped unique identifier for this account, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
}

/// Payload used to create or update an account.
#[derive(Deserialize, Debug)]
pub(crate) struct AccountPayload {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub role: Role,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub created_at: String,
    pub verified: i32,
    pub viewer_preferences: String,
}

/// Row shape used when reading a linked OAuth provider back from D1.
#[derive(Deserialize)]
struct ProviderRow {
    provider: Provider,
}

/// Fetches a single account by id, returning `None` when no row matches.
pub(crate) async fn fetch_account(ctx: &RouteContext<()>, id: &str) -> Result<Option<Account>> {
    let result = db(ctx)?
        .prepare(format!("{SELECT_ACCOUNT_COLUMNS} WHERE a.id = ?1"))
        .bind(&[id.into()])?
        .all()
        .await?;
    let mut accounts: Vec<Account> = result.results::<Account>()?;
    Ok(accounts.pop())
}

/// Fetches a single account by its OAuth provider and provider id.
pub(crate) async fn fetch_account_by_provider(
    ctx: &RouteContext<()>,
    provider: Provider,
    provider_id: &str,
) -> Result<Option<Account>> {
    let result = db(ctx)?
        .prepare(format!(
            "{SELECT_ACCOUNT_COLUMNS} WHERE EXISTS (SELECT 1 FROM account_providers WHERE account_id = a.id AND provider = ?1 AND provider_id = ?2)"
        ))
        .bind(&[provider.to_string().into(), provider_id.into()])?
        .all()
        .await?;
    let mut accounts: Vec<Account> = result.results::<Account>()?;
    Ok(accounts.pop())
}

/// Returns the list of provider names linked to the given account.
pub(crate) async fn fetch_linked_providers(
    ctx: &RouteContext<()>,
    account_id: &str,
) -> Result<Vec<Provider>> {
    let result = db(ctx)?
        .prepare("SELECT provider FROM account_providers WHERE account_id = ?1 ORDER BY created_at")
        .bind(&[account_id.into()])?
        .all()
        .await?;
    let rows: Vec<ProviderRow> = result.results::<ProviderRow>()?;
    Ok(rows.into_iter().map(|r| r.provider).collect())
}

/// Links an OAuth provider identity to an existing account.
///
/// Returns an error if the provider identity is already linked to a different
/// account.
pub(crate) async fn link_oauth_account(
    ctx: &RouteContext<()>,
    account_id: &str,
    provider: Provider,
    provider_id: &str,
) -> Result<()> {
    let existing = fetch_account_by_provider(ctx, provider, provider_id).await?;
    if let Some(account) = existing {
        if account.id != account_id {
            return Err(worker::Error::RustError(
                "provider already linked to another account".into(),
            ));
        }
        return Ok(());
    }

    let created_at = now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| worker::Error::RustError(format!("failed to format timestamp: {e}")))?;

    db(ctx)?
        .prepare(
            "INSERT INTO account_providers (account_id, provider, provider_id, created_at) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(&[
            account_id.into(),
            provider.to_string().into(),
            provider_id.into(),
            created_at.into(),
        ])?
        .run()
        .await?;

    Ok(())
}

/// Unlinks an OAuth provider from the given account.
///
/// The provider that was used to create the account cannot be unlinked if it is
/// the only remaining provider, otherwise the account would become unaccessible.
/// Returns an error when the provider is not linked or is the sole provider.
pub(crate) async fn unlink_oauth_account(
    ctx: &RouteContext<()>,
    account_id: &str,
    provider: Provider,
) -> Result<()> {
    let linked = fetch_linked_providers(ctx, account_id).await?;
    let position = linked.iter().position(|p| p == &provider);

    let Some(_position) = position else {
        return Err(worker::Error::RustError("provider not linked".into()));
    };

    if linked.len() == 1 {
        return Err(worker::Error::RustError(
            "cannot unlink the only sign-in provider".into(),
        ));
    }

    db(ctx)?
        .prepare("DELETE FROM account_providers WHERE account_id = ?1 AND provider = ?2")
        .bind(&[account_id.into(), provider.to_string().into()])?
        .run()
        .await?;

    Ok(())
}

/// Fetches a single account by username, returning `None` when no row matches.
async fn fetch_account_by_username(
    ctx: &RouteContext<()>,
    username: &str,
) -> Result<Option<Account>> {
    let result = db(ctx)?
        .prepare(format!("{SELECT_ACCOUNT_COLUMNS} WHERE a.username = ?1"))
        .bind(&[username.into()])?
        .all()
        .await?;
    let mut accounts: Vec<Account> = result.results::<Account>()?;
    Ok(accounts.pop())
}

/// Profile information collected from an OAuth provider when creating a new
/// account.
pub(crate) struct OAuthProfile {
    pub preferred_username: String,
    pub display_name: String,
    pub email: String,
    pub avatar_url: Option<String>,
    pub bio: String,
}

/// Inserts a new account from an OAuth login.
///
/// The username is made unique by appending a short random suffix if the
/// provider's preferred login is already taken. The account row and its
/// provider link are written in a single D1 batch so they are created
/// atomically: a failure never leaves an account without a sign-in provider.
pub(crate) async fn create_oauth_account(
    ctx: &RouteContext<()>,
    provider: Provider,
    provider_id: &str,
    profile: OAuthProfile,
) -> Result<Account> {
    let id = uuid::Uuid::new_v4().to_string();
    let created_at = now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| worker::Error::RustError(format!("failed to format timestamp: {e}")))?;
    let username = unique_username(ctx, &profile.preferred_username).await?;

    let account = Account {
        id: id.clone(),
        username: username.clone(),
        display_name: profile.display_name,
        email: profile.email,
        role: Role::Creator,
        bio: profile.bio,
        avatar_url: profile.avatar_url,
        created_at: created_at.clone(),
        verified: 1,
        viewer_preferences: "{}".to_string(),
        provider: Some(provider),
        provider_id: Some(provider_id.to_string()),
    };

    let database = db(ctx)?;
    let insert_account = database
        .prepare(
            "INSERT INTO accounts (id, username, display_name, email, role, bio, avatar_url, created_at, verified, viewer_preferences) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(&[
            id.clone().into(),
            username.into(),
            account.display_name.clone().into(),
            account.email.clone().into(),
            account.role.to_string().into(),
            account.bio.clone().into(),
            js_option(account.avatar_url.clone()),
            account.created_at.clone().into(),
            account.verified.into(),
            account.viewer_preferences.clone().into(),
        ])?;
    let insert_provider = database
        .prepare(
            "INSERT INTO account_providers (account_id, provider, provider_id, created_at) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(&[
            id.into(),
            provider.to_string().into(),
            provider_id.into(),
            created_at.into(),
        ])?;

    database
        .batch(vec![insert_account, insert_provider])
        .await?;

    Ok(account)
}

/// Returns a unique username based on `preferred`, appending a random suffix if
/// the base username is already taken.
async fn unique_username(ctx: &RouteContext<()>, preferred: &str) -> Result<String> {
    let base = sanitize_username_local(preferred);
    if fetch_account_by_username(ctx, &base).await?.is_none() {
        return Ok(base);
    }

    let suffix: u32 = rand::random();
    let candidate = format!("{}_{suffix:08x}", &base[..base.len().min(24)]);
    if fetch_account_by_username(ctx, &candidate).await?.is_none() {
        return Ok(candidate);
    }

    let suffix: u32 = rand::random();
    Ok(format!("{}_{suffix:08x}", &base[..base.len().min(24)]))
}

/// Normalizes a raw provider login into a valid username.
fn sanitize_username_local(login: &str) -> String {
    shared::accounts::sanitize_username(login)
}

/// Returns the public list of accounts, oldest first.
///
/// Accepts `?limit=` and `?offset=` query parameters; the limit defaults to
/// 100 and is capped at 500 so each D1 query stays bounded.
///
/// Passing `?ids=a,b,c` instead resolves that exact set, in one round trip, for
/// callers that hold references but not the accounts — a project's authors, for
/// instance. Unknown ids are simply absent from the reply.
pub(crate) async fn list_accounts(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let url = req.url()?;
    let generation = crate::cache::generation(&kv(&ctx)?, crate::cache::ACCOUNTS_LIST_PATH).await;
    let cache_key = crate::cache::list_cache_key(
        &crate::utils::public_origin(&req),
        crate::cache::ACCOUNTS_LIST_PATH,
        generation,
        url.query(),
    );
    if let Some(body) = crate::cache::get(&cache_key).await {
        return crate::cache::list_response(&body);
    }

    let ids = requested_ids(&url);
    let (statement, bound) = if ids.is_empty() {
        let (limit, offset) = list_window(&url);
        (
            format!(
                "{SELECT_PUBLIC_ACCOUNT_COLUMNS} ORDER BY a.created_at ASC, a.id ASC LIMIT ?1 OFFSET ?2"
            ),
            vec![f64::from(limit).into(), f64::from(offset).into()],
        )
    } else {
        let placeholders = (1..=ids.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        (
            format!(
                "{SELECT_PUBLIC_ACCOUNT_COLUMNS} WHERE a.id IN ({placeholders}) ORDER BY a.created_at ASC, a.id ASC"
            ),
            ids.into_iter().map(wasm_bindgen::JsValue::from).collect(),
        )
    };

    let result = db(&ctx)?.prepare(statement).bind(&bound)?.all().await?;
    let accounts: Vec<PublicAccount> = result.results::<PublicAccount>()?;
    let body = serde_json::to_string(&accounts)?;
    crate::cache::put(&cache_key, &body).await?;
    crate::cache::list_response(&body)
}

/// Reads the `ids` query parameter as a de-duplicated, bounded id list.
///
/// Ids are opaque, so they are only trimmed and capped; a repeated id would
/// widen the statement for nothing. The cap keeps the placeholder list and the
/// bound values a sane size, matching the listing's own limit.
fn requested_ids(url: &url::Url) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for (_, value) in url.query_pairs().filter(|(key, _)| key == "ids") {
        for id in value.split(',').map(str::trim).filter(|id| !id.is_empty()) {
            if !ids.iter().any(|seen| seen == id) {
                ids.push(id.to_owned());
            }
            if ids.len() >= MAX_LOOKUP_IDS {
                return ids;
            }
        }
    }
    ids
}

/// Purges the cached public account listings after a write.
async fn invalidate_account_list(ctx: &RouteContext<()>) {
    match kv(ctx) {
        Ok(kv) => crate::cache::invalidate_list(&kv, crate::cache::ACCOUNTS_LIST_PATH).await,
        Err(err) => worker::console_log!("invalidate_account_list: no KV binding: {err:?}"),
    }
}

/// Responds with the public account matching the `:id` path parameter, or 404
/// if not found.
pub(crate) async fn read_account(_req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let id = required_param(&ctx, "id")?;
    let result = db(&ctx)?
        .prepare(format!("{SELECT_PUBLIC_ACCOUNT_COLUMNS} WHERE a.id = ?1"))
        .bind(&[id.into()])?
        .all()
        .await?;
    let mut accounts: Vec<PublicAccount> = result.results::<PublicAccount>()?;
    match accounts.pop() {
        Some(account) => Response::from_json(&account),
        None => not_found("Not found"),
    }
}

/// Responds with the OAuth providers linked to the currently authenticated
/// account as a JSON array of provider names.
pub(crate) async fn list_linked_providers(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    let providers = fetch_linked_providers(&ctx, &account.id).await?;
    let provider_names: Vec<String> = providers.into_iter().map(|p| p.to_string()).collect();
    Response::from_json(&serde_json::json!({ "providers": provider_names }))
}

/// Unlinks an OAuth provider from the currently authenticated account.
pub(crate) async fn unlink_provider(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    let Some(provider) = ctx
        .param("provider")
        .and_then(|p| p.parse::<Provider>().ok())
    else {
        return bad_request("Invalid provider");
    };
    unlink_oauth_account(&ctx, &account.id, provider).await?;
    invalidate_account_list(&ctx).await;
    Response::empty()
}

/// Creates a new account from the request body. Restricted to admins.
pub(crate) async fn create_account(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    if account.role != Role::Admin {
        return forbidden("Forbidden");
    }

    let payload: AccountPayload = req.json().await?;
    db(&ctx)?
        .prepare(
            "INSERT INTO accounts (id, username, display_name, email, role, bio, avatar_url, created_at, verified, viewer_preferences) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .bind(&[
            payload.id.into(),
            payload.username.into(),
            payload.display_name.into(),
            payload.email.into(),
            payload.role.to_string().into(),
            payload.bio.into(),
            js_option(payload.avatar_url),
            payload.created_at.into(),
            payload.verified.into(),
            payload.viewer_preferences.into(),
        ])?
        .run()
        .await?;
    invalidate_account_list(&ctx).await;
    Response::empty()
}

/// Replaces an existing account, identified by the `:id` path parameter.
/// Restricted to admins.
pub(crate) async fn update_account(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    if account.role != Role::Admin {
        return forbidden("Forbidden");
    }

    let id = required_param(&ctx, "id")?;
    let payload: AccountPayload = req.json().await?;
    db(&ctx)?
        .prepare(
            "UPDATE accounts \
             SET username = ?1, display_name = ?2, email = ?3, role = ?4, bio = ?5, avatar_url = ?6, created_at = ?7, verified = ?8, viewer_preferences = ?9 \
             WHERE id = ?10",
        )
        .bind(
            &[
                payload.username.into(),
                payload.display_name.into(),
                payload.email.into(),
                payload.role.to_string().into(),
                payload.bio.into(),
                js_option(payload.avatar_url),
                payload.created_at.into(),
                payload.verified.into(),
                payload.viewer_preferences.into(),
                id.into(),
            ])?
        .run()
        .await?;
    invalidate_account_list(&ctx).await;
    Response::empty()
}

/// Deletes the account identified by the `:id` path parameter.
/// Restricted to admins.
pub(crate) async fn delete_account(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let account = match require_auth(&req, &ctx).await? {
        GuardOutcome::Account(account) => account,
        GuardOutcome::Response(resp) => return Ok(resp),
    };
    if account.role != Role::Admin {
        return forbidden("Forbidden");
    }
    let id = required_param(&ctx, "id")?;
    db(&ctx)?
        .prepare("DELETE FROM accounts WHERE id = ?1")
        .bind(&[id.into()])?
        .run()
        .await?;
    invalidate_account_list(&ctx).await;
    Response::empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids_from(query: &str) -> Vec<String> {
        let url =
            url::Url::parse(&format!("https://a/data/accounts{query}")).unwrap_or_else(|_| {
                url::Url::parse("https://a/data/accounts").expect("static url parses")
            });
        requested_ids(&url)
    }

    #[test]
    fn no_ids_query_yields_the_listing_scope() {
        assert!(ids_from("").is_empty());
        assert!(ids_from("?limit=10").is_empty());
    }

    #[test]
    fn comma_separated_ids_are_split_and_trimmed() {
        assert_eq!(ids_from("?ids=a, b ,c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn repeated_ids_are_collapsed() {
        assert_eq!(ids_from("?ids=a,b,a"), vec!["a", "b"]);
    }

    #[test]
    fn blank_ids_are_skipped() {
        assert_eq!(ids_from("?ids=,,a,"), vec!["a"]);
    }

    #[test]
    fn the_id_list_is_capped() {
        let ids: Vec<String> = (0..MAX_LOOKUP_IDS + 25).map(|n| format!("id{n}")).collect();
        let capped = ids_from(&format!("?ids={}", ids.join(",")));
        assert_eq!(capped.len(), MAX_LOOKUP_IDS);
    }

    #[test]
    fn sanitize_username_keeps_allowed_characters() {
        assert_eq!(
            sanitize_username_local("hello-world_123"),
            "hello-world_123"
        );
    }

    #[test]
    fn sanitize_username_replaces_invalid_characters() {
        assert_eq!(
            sanitize_username_local("hello world@foo"),
            "hello_world_foo"
        );
    }

    #[test]
    fn sanitize_username_falls_back_for_empty() {
        assert_eq!(sanitize_username_local(""), "user");
        assert_eq!(sanitize_username_local("!!!"), "user");
    }

    #[test]
    fn public_account_json_omits_private_fields() -> Result<(), serde_json::Error> {
        let account = PublicAccount {
            id: "acc-1".to_string(),
            username: "creator".to_string(),
            display_name: "Creator".to_string(),
            role: Role::Creator,
            bio: "Bio".to_string(),
            avatar_url: None,
            created_at: "2025-01-01T00:00:00Z".to_string(),
            verified: 1,
            provider: Some(Provider::GitHub),
            provider_id: Some("gh-123".to_string()),
        };

        let json = serde_json::to_string(&account)?;
        assert!(!json.contains("email"));
        assert!(!json.contains("viewer_preferences"));
        assert!(json.contains("\"provider\":\"github\""));
        Ok(())
    }
}
