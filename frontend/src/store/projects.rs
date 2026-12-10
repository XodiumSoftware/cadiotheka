//! Slice of app state for the loaded projects.
//!
//! Holds the current page of the listing, how many rows match the active
//! filters, and the fetch status.

use crate::data::project::{Project, ProjectMode};

/// The projects shown in the grid.
#[derive(Debug, Default)]
pub(crate) struct Projects {
    /// Projects on the current page, in the order the backend returned them.
    items: Vec<Project>,
    /// Rows matching the active filters across every page, when reported.
    total: Option<u64>,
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

    /// Rows matching the active filters across every page.
    #[must_use]
    pub(crate) fn total(&self) -> Option<u64> {
        self.total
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

    /// Replaces the page after a successful fetch.
    pub(crate) fn set(&mut self, projects: Vec<Project>, total: Option<u64>) {
        self.items = projects;
        self.total = total;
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

    /// Retitles one project in place, keeping its position in the list.
    ///
    /// Used after a successful title save, which returns no row to replace.
    pub(crate) fn set_title(&mut self, id: &str, title: String) {
        if let Some(existing) = self.items.iter_mut().find(|existing| existing.id == id) {
            existing.title = title;
        }
    }

    /// Flips one project's publication state in place, keeping its position.
    pub(crate) fn set_mode(&mut self, id: &str, mode: ProjectMode) {
        if let Some(existing) = self.items.iter_mut().find(|existing| existing.id == id) {
            existing.draft = mode.draft_flag();
        }
    }

    /// Replaces one project's credited collaborators in place.
    pub(crate) fn set_collaborators(&mut self, id: &str, collaborators: Vec<String>) {
        if let Some(existing) = self.items.iter_mut().find(|existing| existing.id == id) {
            existing.collaborator_ids = collaborators;
        }
    }

    /// Replaces one project's tag ids in place.
    pub(crate) fn set_tags(&mut self, id: &str, tags: Vec<String>) {
        if let Some(existing) = self.items.iter_mut().find(|existing| existing.id == id) {
            existing.tags = tags;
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
            tags: Vec::new(),
            downloads: 0,
            favorites: Vec::new(),
            draft: 0,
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
    fn total_is_recorded_with_the_page() {
        let mut projects = Projects::default();
        assert_eq!(projects.total(), None);

        projects.set(vec![project("a")], Some(57));
        assert_eq!(projects.total(), Some(57));
        assert_eq!(
            projects.all().len(),
            1,
            "a page may be smaller than the total"
        );
    }

    #[test]
    fn setting_a_list_clears_the_error() {
        let mut projects = Projects::default();
        projects.finish(Some("boom".to_owned()));
        projects.set(vec![project("a")], Some(1));
        assert_eq!(projects.error(), None);
        assert_eq!(projects.all().len(), 1);
    }

    #[test]
    fn replace_keeps_position_and_ignores_unknown_ids() {
        let mut projects = Projects::default();
        projects.set(vec![project("a"), project("b")], Some(2));

        let mut updated = project("b");
        updated.downloads = 5;
        projects.replace(&updated);

        assert_eq!(projects.all()[1].downloads, 5);
        assert_eq!(projects.all()[0].id, "a");

        projects.replace(&project("missing"));
        assert_eq!(projects.all().len(), 2);
    }

    #[test]
    fn set_title_keeps_position() {
        let mut projects = Projects::default();
        projects.set(vec![project("a"), project("b")], Some(2));

        projects.set_title("b", "Renamed".to_owned());

        assert_eq!(projects.all()[1].title, "Renamed");
        assert_eq!(projects.all()[0].id, "a");
    }

    #[test]
    fn set_mode_flips_the_flag() {
        let mut projects = Projects::default();
        projects.set(vec![project("a")], Some(1));

        projects.set_mode("a", ProjectMode::Draft);
        assert!(projects.all()[0].is_draft());

        projects.set_mode("a", ProjectMode::Published);
        assert!(!projects.all()[0].is_draft());
    }

    #[test]
    fn set_collaborators_replaces_the_list_in_place() {
        let mut projects = Projects::default();
        projects.set(vec![project("a"), project("b")], Some(2));

        projects.set_collaborators("b", vec!["acc-1".to_owned()]);

        assert_eq!(projects.all()[1].collaborator_ids, vec!["acc-1".to_owned()]);
        assert_eq!(projects.all()[0].id, "a");
    }

    #[test]
    fn set_tags_replaces_the_list_in_place() {
        let mut projects = Projects::default();
        projects.set(vec![project("a"), project("b")], Some(2));

        projects.set_tags("b", vec!["parametric".to_owned()]);

        assert_eq!(projects.all()[1].tags, vec!["parametric".to_owned()]);
        assert_eq!(projects.all()[0].id, "a");
    }
}
