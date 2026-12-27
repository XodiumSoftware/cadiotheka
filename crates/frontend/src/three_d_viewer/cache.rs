//! A one-slot cache for converted GLB downloads shared by both viewers.
//!
//! Only one project modal is open at a time, so at most two viewers ever ask
//! for one `(project, version)` target at once. A single slot is enough to make
//! the second viewer's load free, and a bounded cache cannot grow with the
//! number of projects a session visits.
//!
//! The slot also records a load that is still in flight, so the second viewer
//! waits on the first viewer's download instead of starting its own.

#![allow(dead_code)]

use std::cell::RefCell;

use crate::data::project_api::GlbError;

/// The model a viewer asked the backend for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ViewerTarget {
    /// Project whose model is shown.
    pub(crate) project_id: String,
    /// Version to render, or the newest one when `None`.
    pub(crate) version_id: Option<String>,
}

impl ViewerTarget {
    /// Builds a target from the ids a tile asked for.
    #[must_use]
    pub(crate) fn new(project_id: &str, version_id: Option<&str>) -> Self {
        Self {
            project_id: project_id.to_owned(),
            version_id: version_id.map(str::to_owned),
        }
    }

    /// The project id, for callers that only need to report it.
    #[must_use]
    pub(crate) fn project_id(&self) -> &str {
        &self.project_id
    }

    /// The version id, or `None` for the newest version.
    #[must_use]
    pub(crate) fn version_id(&self) -> Option<&str> {
        self.version_id.as_deref()
    }
}

/// A finished or in-flight load for the slot's target.
pub(crate) enum CacheEntry {
    /// A download in progress. Waiters poll [`is_pending`] and re-run once the
    /// owner finishes, so they wait on the same download instead of starting one.
    Loading,
    /// A finished load, replayed to every later waiter.
    Ready(Result<Vec<u8>, GlbError>),
}

thread_local! {
    /// The single cached target and its outcome.
    static SHARED: RefCell<Option<(ViewerTarget, CacheEntry)>> = const { RefCell::new(None) };
}

/// Returns the cached outcome for `target` when it has already finished.
///
/// A viewer that misses calls [`in_flight`] to tell a pending download from a
/// fresh target, starting one with [`begin`] and waiting for [`publish`].
#[must_use]
pub(crate) fn ready(target: &ViewerTarget) -> Option<Result<Vec<u8>, GlbError>> {
    SHARED.with(|slot| {
        let slot = slot.borrow();
        match slot.as_ref() {
            Some((cached, CacheEntry::Ready(outcome))) if cached == target => Some(outcome.clone()),
            _ => None,
        }
    })
}

/// Whether `target` is the one currently being downloaded.
#[must_use]
pub(crate) fn in_flight(target: &ViewerTarget) -> bool {
    SHARED.with(|slot| {
        matches!(
            slot.borrow().as_ref(),
            Some((cached, CacheEntry::Loading)) if cached == target
        )
    })
}

/// Replaces the cache with `target` and marks it in flight.
///
/// The entry stays [`CacheEntry::Loading`] until [`publish`] is called, so
/// further requests for the same target see it in flight rather than
/// downloading again.
pub(crate) fn begin(target: ViewerTarget) {
    SHARED.with(|slot| {
        *slot.borrow_mut() = Some((target, CacheEntry::Loading));
    });
}

/// Records the outcome of the in-flight download and marks the slot ready.
///
/// The result then outlives the request that produced it, so a second viewer
/// for the same target replays it instead of downloading again.
pub(crate) fn publish(outcome: Result<Vec<u8>, GlbError>) {
    SHARED.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, entry)) = cache.as_mut()
            && matches!(entry, CacheEntry::Loading)
        {
            *entry = CacheEntry::Ready(outcome);
        }
    });
}

/// Drops the cached target, used by tests and by viewer teardown.
pub(crate) fn clear() {
    SHARED.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A target for tests.
    fn target(project: &str, version: Option<&str>) -> ViewerTarget {
        ViewerTarget::new(project, version)
    }

    #[test]
    fn a_target_compares_by_project_and_version() {
        assert_eq!(target("p1", Some("v1")), target("p1", Some("v1")));
        assert_ne!(target("p1", Some("v1")), target("p1", Some("v2")));
        assert_ne!(target("p1", None), target("p2", None));
        assert_ne!(target("p1", None), target("p1", Some("v1")));
    }

    #[test]
    fn accessors_return_the_ids_the_target_was_built_from() {
        let pinned = target("p1", Some("v2"));
        assert_eq!(pinned.project_id(), "p1");
        assert_eq!(pinned.version_id(), Some("v2"));

        let newest = target("p1", None);
        assert_eq!(newest.project_id(), "p1");
        assert_eq!(newest.version_id(), None);
    }

    #[test]
    fn an_empty_cache_has_no_ready_or_in_flight_entry() {
        clear();
        assert!(ready(&target("p1", None)).is_none());
        assert!(!in_flight(&target("p1", None)));
    }

    #[test]
    fn a_finished_load_is_replayed_to_later_waiters() {
        clear();
        let key = target("p1", Some("v1"));
        begin(key.clone());
        publish(Ok(vec![1, 2, 3]));

        assert!(!in_flight(&key));
        assert_eq!(ready(&key), Some(Ok(vec![1, 2, 3])));
    }

    #[test]
    fn a_load_in_flight_reports_as_pending_and_not_ready() {
        clear();
        let key = target("p1", None);
        begin(key.clone());

        assert!(in_flight(&key));
        assert!(ready(&key).is_none());

        publish(Ok(vec![9]));
        assert!(!in_flight(&key));
        assert_eq!(ready(&key), Some(Ok(vec![9])));
    }

    #[test]
    fn an_error_is_cached_so_a_second_viewer_does_not_retry() {
        clear();
        let key = target("p1", Some("v1"));
        begin(key.clone());
        publish(Err(GlbError::NoGeometry));
        assert_eq!(ready(&key), Some(Err(GlbError::NoGeometry)));
    }

    #[test]
    fn a_different_target_misses_the_cache() {
        clear();
        begin(target("p1", Some("v1")));
        publish(Ok(vec![1]));

        assert!(ready(&target("p2", Some("v1"))).is_none());
        assert!(ready(&target("p1", Some("v2"))).is_none());
    }

    #[test]
    fn a_new_load_replaces_the_previous_slot() {
        clear();
        begin(target("p1", None));
        publish(Ok(vec![1]));
        begin(target("p2", None));
        publish(Ok(vec![2]));

        assert!(ready(&target("p1", None)).is_none());
        assert_eq!(ready(&target("p2", None)), Some(Ok(vec![2])));
    }
}
