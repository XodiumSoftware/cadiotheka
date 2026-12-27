//! Slice of app state for the open project's IFC versions.
//!
//! The project listing and detail payloads omit versions, so the project modal
//! fetches the version list when it opens. Only one project modal exists at a
//! time, so the slice records which project the rows belong to and ignores
//! replies for a project that is no longer open.

use crate::data::project::ProjectVersion;

/// The versions of the project on screen.
#[derive(Debug, Default)]
pub(crate) struct Versions {
    /// Project the rows and loading state belong to.
    project_id: Option<String>,
    /// Versions, newest first.
    items: Vec<ProjectVersion>,
    /// Whether a fetch of the list is in flight.
    loading: bool,
    /// The last fetch failure, or `None` when the list loaded successfully.
    error: Option<String>,
}

impl Versions {
    /// Whether the slice belongs to `project_id`.
    #[must_use]
    pub(crate) fn belongs_to(&self, project_id: &str) -> bool {
        self.project_id.as_deref() == Some(project_id)
    }

    /// The loaded versions, newest first.
    #[must_use]
    pub(crate) fn all(&self) -> &[ProjectVersion] {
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

    /// Starts a fetch for `project_id`, clearing rows from another project.
    pub(crate) fn begin(&mut self, project_id: &str) {
        if !self.belongs_to(project_id) {
            self.project_id = Some(project_id.to_owned());
            self.items.clear();
        }
        self.loading = true;
        self.error = None;
    }

    /// Stores a loaded list, ignoring a reply for another project.
    pub(crate) fn set(&mut self, project_id: &str, versions: Vec<ProjectVersion>) {
        if !self.belongs_to(project_id) {
            return;
        }
        self.items = versions;
        self.loading = false;
        self.error = None;
    }

    /// Records a failed fetch, ignoring a reply for another project.
    pub(crate) fn finish(&mut self, project_id: &str, error: Option<String>) {
        if !self.belongs_to(project_id) {
            return;
        }
        self.loading = false;
        self.error = error;
    }

    /// Renames one version in place, ignoring a reply for another project.
    ///
    /// The rename leaves the list's order and selection alone, so the row keeps
    /// its place instead of jumping to the top as a refetch would make it.
    pub(crate) fn set_filename(&mut self, project_id: &str, version_id: &str, filename: &str) {
        if !self.belongs_to(project_id) {
            return;
        }
        if let Some(version) = self
            .items
            .iter_mut()
            .find(|version| version.id == version_id)
        {
            filename.clone_into(&mut version.filename);
        }
    }

    /// Replaces one version's number in place, ignoring a reply for another
    /// project.
    ///
    /// Like [`Self::set_filename`], this keeps the row's place and selection.
    pub(crate) fn set_version_label(&mut self, project_id: &str, version_id: &str, version: &str) {
        if !self.belongs_to(project_id) {
            return;
        }
        if let Some(row) = self.items.iter_mut().find(|row| row.id == version_id) {
            version.clone_into(&mut row.version);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(id: &str) -> ProjectVersion {
        ProjectVersion {
            id: id.to_owned(),
            project_id: "p1".to_owned(),
            filename: format!("{id}.ifc"),
            ifc_key: format!("ifcs/{id}/{id}.ifc"),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            file_size: 1024,
            version: "1.0.0".to_owned(),
            downloads: 0,
        }
    }

    #[test]
    fn switching_projects_clears_the_previous_rows() {
        let mut versions = Versions::default();
        versions.begin("p1");
        versions.set("p1", vec![version("v1")]);

        versions.begin("p2");

        assert!(versions.belongs_to("p2"));
        assert_eq!(versions.all().len(), 0);
        assert!(versions.is_loading());
    }

    #[test]
    fn a_stale_reply_is_ignored() {
        let mut versions = Versions::default();
        versions.begin("p1");
        versions.begin("p2");

        versions.set("p1", vec![version("v1")]);
        versions.finish("p1", Some("boom".to_owned()));

        assert_eq!(versions.all().len(), 0);
        assert!(versions.is_loading());
        assert_eq!(versions.error(), None);
    }

    #[test]
    fn setting_a_list_ends_loading_and_clears_the_error() {
        let mut versions = Versions::default();
        versions.begin("p1");
        versions.finish("p1", Some("boom".to_owned()));

        versions.set("p1", vec![version("v1")]);

        assert_eq!(versions.all().len(), 1);
        assert!(!versions.is_loading());
        assert_eq!(versions.error(), None);
    }

    #[test]
    fn finish_records_the_failure() {
        let mut versions = Versions::default();
        versions.begin("p1");
        versions.finish("p1", Some("boom".to_owned()));

        assert!(!versions.is_loading());
        assert_eq!(versions.error(), Some("boom"));
    }

    #[test]
    fn renaming_updates_the_row_in_place() {
        let mut versions = Versions::default();
        versions.begin("p1");
        versions.set("p1", vec![version("v1"), version("v2")]);

        versions.set_filename("p1", "v1", "tower.ifc");

        assert_eq!(versions.all()[0].filename, "tower.ifc");
        assert_eq!(versions.all()[1].filename, "v2.ifc");
    }

    #[test]
    fn a_rename_for_another_project_is_ignored() {
        let mut versions = Versions::default();
        versions.begin("p2");
        versions.set("p2", vec![version("v1")]);

        versions.set_filename("p1", "v1", "tower.ifc");

        assert_eq!(versions.all()[0].filename, "v1.ifc");
    }

    #[test]
    fn relabeling_updates_the_version_in_place() {
        let mut versions = Versions::default();
        versions.begin("p1");
        versions.set("p1", vec![version("v1"), version("v2")]);

        versions.set_version_label("p1", "v2", "2.3.0");

        assert_eq!(versions.all()[0].version, "1.0.0");
        assert_eq!(versions.all()[1].version, "2.3.0");
    }
}
