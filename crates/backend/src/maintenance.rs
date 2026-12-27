//! Scheduled maintenance sweeps for data whose expiry is not event-driven.
//!
//! Most KV entries carry a TTL, but TTL expiry alone leaves a residue the cron
//! job cleans up: expired keys linger as tombstones that still appear in
//! `list()` results until they are deleted, so listing costs drift upward over
//! time. A daily sweep deletes those tombstones and any key whose owner account
//! no longer exists.
//!
//! The same sweep reconciles the project assets bucket against D1. Deletes are
//! best-effort and a queued conversion can outlive the version that enqueued
//! it, so IFC objects and the GLB and metadata caches derived from them are
//! removed once no `project_versions` row references them and they are too old
//! to be an in-flight upload.

use worker::{Date, Env, Result, console_log};

use crate::utils::{assets_bucket_env, db_env, kv_env};

/// KV prefix for OAuth state, written by the login initiation handler.
const OAUTH_STATE_PREFIX: &str = "oauth_state:";
/// KV prefix for WebAuthn registration challenges, keyed by account id.
const PASSKEY_REGISTER_PREFIX: &str = "passkey_register:";
/// KV prefix for WebAuthn login challenges, keyed by a random state token.
const PASSKEY_LOGIN_PREFIX: &str = "passkey_login:";
/// R2 prefix every project asset object is stored under.
const ASSET_PREFIX: &str = "ifcs/";

/// Objects younger than this are left alone by the asset sweep.
///
/// An upload writes its R2 object before its `project_versions` row, so a
/// sweep that ran between the two writes would see a live object as orphaned.
/// The grace window makes that ordering invisible.
const ASSET_SWEEP_GRACE_MS: u64 = 60 * 60 * 1_000;

/// Summary of a completed sweep, logged for observability.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct SweepSummary {
    /// KV keys deleted because they had expired.
    pub(crate) expired_deleted: usize,
    /// Entries deleted because nothing references them any more.
    pub(crate) orphaned_deleted: usize,
    /// Entries whose deletion failed; these are retried on the next run.
    pub(crate) failures: usize,
}

/// Runs the daily maintenance sweep.
///
/// Failures are counted rather than returned so a single bad key or object
/// does not abort the remaining work; the next scheduled run retries what was
/// left.
pub(crate) async fn run_sweep(env: &Env) -> Result<SweepSummary> {
    let kv = kv_env(env)?;
    let mut summary = SweepSummary::default();
    let account_ids = fetch_existing_account_ids(env).await?;

    for prefix in [
        OAUTH_STATE_PREFIX,
        PASSKEY_REGISTER_PREFIX,
        PASSKEY_LOGIN_PREFIX,
    ] {
        let result = sweep_prefix(&kv, prefix, &account_ids).await;
        summary.expired_deleted += result.expired_deleted;
        summary.orphaned_deleted += result.orphaned_deleted;
        summary.failures += result.failures;
    }

    let assets = sweep_orphaned_assets(env).await;
    summary.orphaned_deleted += assets.orphaned_deleted;
    summary.failures += assets.failures;

    Ok(summary)
}

/// Returns the set of account ids that still exist in D1.
///
/// Pages through the table because D1 bounds a single result set; truncating
/// this set would make the sweep delete live entries.
async fn fetch_existing_account_ids(env: &Env) -> Result<std::collections::HashSet<String>> {
    const PAGE_SIZE: u32 = 500;
    let db = db_env(env)?;
    let mut ids = std::collections::HashSet::new();
    let mut offset: u32 = 0;

    loop {
        let rows = db
            .prepare("SELECT id FROM accounts ORDER BY id LIMIT ?1 OFFSET ?2")
            .bind(&[PAGE_SIZE.into(), offset.into()])?
            .all()
            .await?
            .results::<IdRow>()?;
        let fetched = rows.len();
        ids.extend(rows.into_iter().map(|row| row.id));
        if fetched < PAGE_SIZE as usize {
            break;
        }
        offset += PAGE_SIZE;
    }

    Ok(ids)
}

/// Minimal account row returned by the existence check.
#[derive(serde::Deserialize)]
struct IdRow {
    id: String,
}

/// Deletes expired or account-less entries under `prefix`.
async fn sweep_prefix(
    kv: &worker::KvStore,
    prefix: &str,
    account_ids: &std::collections::HashSet<String>,
) -> SweepSummary {
    let mut summary = SweepSummary::default();
    let mut cursor: Option<String> = None;

    loop {
        let mut builder = kv.list();
        if let Some(cursor) = cursor.clone() {
            builder = builder.cursor(cursor);
        }
        let listing = match builder.prefix(prefix.to_string()).execute().await {
            Ok(listing) => listing,
            Err(err) => {
                console_log!("sweep: failed to list KV prefix {prefix:?}: {err:?}");
                summary.failures += 1;
                return summary;
            }
        };

        let now_secs = Date::now().as_millis() / 1_000;
        for key in &listing.keys {
            let expired = key.expiration.is_some_and(|expiry| expiry < now_secs);
            let orphaned = is_orphaned(&key.name, prefix, account_ids);

            if !expired && !orphaned {
                continue;
            }

            match kv.delete(&key.name).await {
                Ok(()) if expired => summary.expired_deleted += 1,
                Ok(()) => summary.orphaned_deleted += 1,
                Err(err) => {
                    console_log!("sweep: failed to delete KV key {}: {err:?}", key.name);
                    summary.failures += 1;
                }
            }
        }

        cursor = listing.cursor.filter(|cursor| !cursor.is_empty());
        if cursor.is_none() {
            break;
        }
    }

    summary
}

/// Returns whether a KV key is keyed by an account that no longer exists.
///
/// Only registration challenges use the account id as their key suffix; OAuth
/// state and login challenges use opaque tokens and cannot be attributed.
fn is_orphaned(key: &str, prefix: &str, account_ids: &std::collections::HashSet<String>) -> bool {
    if prefix != PASSKEY_REGISTER_PREFIX {
        return false;
    }
    match key.strip_prefix(prefix) {
        Some(account_id) if !account_id.is_empty() => !account_ids.contains(account_id),
        _ => false,
    }
}

/// Returns the set of IFC keys that still have a `project_versions` row.
///
/// Pages through the table because D1 bounds a single result set; truncating
/// this set would make the sweep delete live objects.
async fn fetch_live_ifc_keys(env: &Env) -> Result<std::collections::HashSet<String>> {
    const PAGE_SIZE: u32 = 500;
    let db = db_env(env)?;
    let mut keys = std::collections::HashSet::new();
    let mut offset: u32 = 0;

    loop {
        let rows = db
            .prepare("SELECT ifc_key FROM project_versions ORDER BY ifc_key LIMIT ?1 OFFSET ?2")
            .bind(&[PAGE_SIZE.into(), offset.into()])?
            .all()
            .await?
            .results::<IfcKeyRow>()?;
        let fetched = rows.len();
        keys.extend(rows.into_iter().map(|row| row.ifc_key));
        if fetched < PAGE_SIZE as usize {
            break;
        }
        offset += PAGE_SIZE;
    }

    Ok(keys)
}

/// Minimal version row returned by the existence check.
#[derive(serde::Deserialize)]
struct IfcKeyRow {
    ifc_key: String,
}

/// Deletes objects under [`ASSET_PREFIX`] that no version row references.
///
/// Covers IFC uploads and the GLB and metadata caches derived from them: a
/// derived key maps back to its IFC key before the lookup. A listing failure
/// ends this sweep early and is counted, so the next run retries; the KV
/// sweeps have already completed by then.
async fn sweep_orphaned_assets(env: &Env) -> SweepSummary {
    let mut summary = SweepSummary::default();
    let live_keys = match fetch_live_ifc_keys(env).await {
        Ok(keys) => keys,
        Err(err) => {
            console_log!("sweep: failed to load project version keys: {err:?}");
            summary.failures += 1;
            return summary;
        }
    };
    let bucket = match assets_bucket_env(env) {
        Ok(bucket) => bucket,
        Err(err) => {
            console_log!("sweep: no assets bucket binding: {err:?}");
            summary.failures += 1;
            return summary;
        }
    };

    let now_ms = Date::now().as_millis();
    let mut cursor: Option<String> = None;

    loop {
        let mut builder = bucket.list().prefix(ASSET_PREFIX.to_string());
        if let Some(cursor) = cursor.clone() {
            builder = builder.cursor(cursor);
        }
        let listing = match builder.execute().await {
            Ok(listing) => listing,
            Err(err) => {
                console_log!("sweep: failed to list R2 prefix {ASSET_PREFIX:?}: {err:?}");
                summary.failures += 1;
                return summary;
            }
        };

        for object in listing.objects() {
            let key = object.key();
            if live_keys.contains(base_ifc_key(&key)) {
                continue;
            }
            if now_ms.saturating_sub(object.uploaded().as_millis()) < ASSET_SWEEP_GRACE_MS {
                continue;
            }
            match bucket.delete(&key).await {
                Ok(()) => summary.orphaned_deleted += 1,
                Err(err) => {
                    console_log!("sweep: failed to delete R2 object {key}: {err:?}");
                    summary.failures += 1;
                }
            }
        }

        cursor = listing.cursor().filter(|cursor| !cursor.is_empty());
        if cursor.is_none() {
            break;
        }
    }

    summary
}

/// Maps an asset object key back to the IFC key it was created for.
///
/// IFC uploads must end with `.ifc`, so a key ending in the GLB or metadata
/// suffix is always a derived cache object and its base is recovered by
/// stripping the suffix. Everything else is an upload itself.
fn base_ifc_key(key: &str) -> &str {
    if let Some(base) = key.strip_suffix(".glb") {
        return base;
    }
    if let Some(base) = key
        .strip_suffix(".json")
        .and_then(|rest| rest.rfind(".metadata").map(|index| &rest[..index]))
    {
        return base;
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn ids(values: &[&str]) -> HashSet<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn register_challenge_for_missing_account_is_orphaned() {
        let existing = ids(&["acc-1"]);
        assert!(is_orphaned(
            "passkey_register:acc-2",
            PASSKEY_REGISTER_PREFIX,
            &existing
        ));
    }

    #[test]
    fn register_challenge_for_existing_account_is_kept() {
        let existing = ids(&["acc-1"]);
        assert!(!is_orphaned(
            "passkey_register:acc-1",
            PASSKEY_REGISTER_PREFIX,
            &existing
        ));
    }

    #[test]
    fn login_challenge_is_never_treated_as_orphaned() {
        let existing = ids(&["acc-1"]);
        assert!(!is_orphaned(
            "passkey_login:random-token",
            PASSKEY_LOGIN_PREFIX,
            &existing
        ));
    }

    #[test]
    fn oauth_state_is_never_treated_as_orphaned() {
        let existing = ids(&["acc-1"]);
        assert!(!is_orphaned(
            "oauth_state:abc",
            OAUTH_STATE_PREFIX,
            &existing
        ));
    }

    #[test]
    fn empty_account_suffix_is_not_orphaned() {
        let existing = ids(&["acc-1"]);
        assert!(!is_orphaned(
            "passkey_register:",
            PASSKEY_REGISTER_PREFIX,
            &existing
        ));
    }

    #[test]
    fn key_without_prefix_is_not_orphaned() {
        let existing = ids(&["acc-1"]);
        assert!(!is_orphaned(
            "unrelated",
            PASSKEY_REGISTER_PREFIX,
            &existing
        ));
    }

    #[test]
    fn glb_cache_keys_map_back_to_their_ifc_key() {
        assert_eq!(base_ifc_key("ifcs/v1/model.ifc.glb"), "ifcs/v1/model.ifc");
    }

    #[test]
    fn metadata_cache_keys_map_back_to_their_ifc_key() {
        assert_eq!(
            base_ifc_key("ifcs/v1/model.ifc.metadata-v2.json"),
            "ifcs/v1/model.ifc"
        );
        assert_eq!(
            base_ifc_key("ifcs/v1/model.ifc.metadata.json"),
            "ifcs/v1/model.ifc"
        );
    }

    #[test]
    fn ifc_upload_keys_are_their_own_base() {
        assert_eq!(
            base_ifc_key("ifcs/v1/model.glb.ifc"),
            "ifcs/v1/model.glb.ifc"
        );
    }

    #[test]
    fn derived_key_for_live_version_is_kept() {
        let live = ids(&["ifcs/v1/model.ifc"]);
        assert!(live.contains(base_ifc_key("ifcs/v1/model.ifc.glb")));
    }

    #[test]
    fn derived_key_for_deleted_version_is_orphaned() {
        let live = ids(&["ifcs/v2/other.ifc"]);
        assert!(!live.contains(base_ifc_key("ifcs/v1/model.ifc.metadata-v2.json")));
    }
}
