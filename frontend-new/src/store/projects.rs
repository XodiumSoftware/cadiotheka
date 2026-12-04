//! Slice of app state for the loaded projects.
//!
//! Mirrors the Leptos `ProjectsContext`: the list, a loading flag, and the last
//! failure. Fetchers land in 2.6; this slice only holds the state.

use crate::data::project::Project;

/// The projects shown in the grid.
#[derive(Debug, Default)]
pub(crate) struct Projects {
    /// Projects currently loaded; empty until the first fetch settles.
    items: Vec<Project>,
    /// Whether a fetch of the project list is in flight.
    loading: bool,
    /// The last fetch failure, or `None` when the list loaded successfully.
    error: Option<String>,
}

impl Projects {
    /// The loaded projects, in backend order.
    #[must_use]
    pub(crate) fn all(&self) -> &[Project] {
        &self.items
    }

    /// Whether a fetch is in flight.
    #[must_use]
    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    /// The last fetch failure, if any.
    #[must_use]
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Replaces the list after a successful fetch.
    pub(crate) fn set(&mut self, projects: Vec<Project>) {
        self.items = projects;
        self.error = None;
    }

    /// Starts a fetch, clearing the previous failure.
    pub(crate) fn begin_loading(&mut self) {
        self.loading = true;
        self.error = None;
    }

    /// Records the outcome of a fetch.
    pub(crate) fn finish(&mut self, error: Option<String>) {
        self.loading = false;
        self.error = error;
    }

    /// Replaces one project in place, keeping its position in the list.
    ///
    /// Used when a row changes without a refetch, such as a favourite toggle.
    pub(crate) fn replace(&mut self, project: &Project) {
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|existing| existing.id == project.id)
        {
            existing.clone_from(project);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(id: &str) -> Project {
        Project {
            id: id.to_owned(),
            title: format!("Project {id}"),
            author: String::new(),
            author_id: String::new(),
            author_username: String::new(),
            collaborator_ids: Vec::new(),
            description: String::new(),
            tags: Vec::new(),
            downloads: 0,
            favorites: Vec::new(),
            timestamp: "2024-01-15T12:00:00Z".to_owned(),
            versions: Vec::new(),
        }
    }

    #[test]
    fn starts_empty_and_idle() {
        let projects = Projects::default();
        assert_eq!(projects.all().len(), 0);
        assert!(!projects.is_loading());
        assert_eq!(projects.error(), None);
    }

    #[test]
    fn loading_clears_previous_errors() {
        let mut projects = Projects::default();
        projects.finish(Some("boom".to_owned()));
        assert_eq!(projects.error(), Some("boom"));

        projects.begin_loading();
        assert!(projects.is_loading());
        assert_eq!(projects.error(), None);
    }

    #[test]
    fn setting_a_list_clears_the_error() {
        let mut projects = Projects::default();
        projects.finish(Some("boom".to_owned()));
        projects.set(vec![project("a")]);
        assert_eq!(projects.error(), None);
        assert_eq!(projects.all().len(), 1);
    }

    #[test]
    fn replace_keeps_position_and_ignores_unknown_ids() {
        let mut projects = Projects::default();
        projects.set(vec![project("a"), project("b")]);

        let mut updated = project("b");
        updated.downloads = 5;
        projects.replace(&updated);

        assert_eq!(projects.all()[1].downloads, 5);
        assert_eq!(projects.all()[0].id, "a");

        projects.replace(&project("missing"));
        assert_eq!(projects.all().len(), 2);
    }
}
