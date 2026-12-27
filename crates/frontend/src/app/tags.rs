//! Editing the tag catalog and a project's attached tags.

use gpui::{AppContext, Context, Window};

use crate::store::modals::Modal;

use super::App;

impl App {
    /// Fetches the tag catalog once, for the badges and the picker.
    pub(crate) fn load_tags(&self, cx: &mut Context<Self>) {
        {
            let tags = self.store.tags.read(cx);
            if tags.is_loading() || tags.is_loaded() {
                return;
            }
        }
        self.store.tags.update(cx, |tags, _| tags.begin_loading());

        let tags = self.store.tags.clone();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::tag_api::fetch_tags().await;
            cx.update(move |cx| {
                tags.update(cx, |tags, cx| {
                    match outcome {
                        Ok(found) => tags.set(found),
                        Err(error) => {
                            web_sys::console::error_1(
                                &format!("tag listing failed: {error}").into(),
                            );
                            tags.finish();
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Reads the tags attached to the project with `project_id`.
    fn project_tags(&self, project_id: &str, cx: &Context<Self>) -> Vec<String> {
        self.store
            .projects
            .read(cx)
            .all()
            .iter()
            .find(|project| project.id == project_id)
            .map(|project| project.tags.clone())
            .or_else(|| {
                self.viewed
                    .as_ref()
                    .filter(|project| project.id == project_id)
                    .map(|project| project.tags.clone())
            })
            .unwrap_or_default()
    }

    /// Saves a complete tag list and updates the open modal at once.
    ///
    /// The store changes before the request so a second pick builds on the
    /// first instead of replacing it; a failure restores the previous list.
    fn set_tags(&mut self, id: String, tags: Vec<String>, cx: &mut Context<Self>) {
        let previous = self.project_tags(&id, cx);
        self.store.projects.update(cx, |projects, cx| {
            projects.set_tags(&id, tags.clone());
            cx.notify();
        });
        if let Some(viewed) = self.viewed.as_mut()
            && viewed.id == id
        {
            viewed.tags.clone_from(&tags);
        }
        cx.notify();

        let handle = cx.entity();
        let projects = self.store.projects.clone();
        cx.spawn(async move |_, cx| {
            let result = crate::data::project_api::update_tags(&id, &tags).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match result {
                    Ok(()) => cx.notify(),
                    Err(error) => {
                        web_sys::console::error_1(&format!("tag update failed: {error}").into());
                        projects.update(cx, |projects, cx| {
                            projects.set_tags(&id, previous.clone());
                            cx.notify();
                        });
                        if let Some(viewed) = this.viewed.as_mut()
                            && viewed.id == id
                        {
                            viewed.tags = previous;
                        }
                        this.show_toast("Could not update the tags", cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Attaches `tag_id` to the project, unless it is already attached.
    pub(crate) fn add_tag(&mut self, project_id: String, tag_id: String, cx: &mut Context<Self>) {
        let mut tags = self.project_tags(&project_id, cx);
        if tags.iter().any(|id| id == &tag_id) {
            return;
        }
        if tags.len() >= shared::tags::MAX_TAGS_PER_PROJECT {
            self.show_toast(
                format!(
                    "A project can have at most {} tags",
                    shared::tags::MAX_TAGS_PER_PROJECT
                ),
                cx,
            );
            return;
        }
        tags.push(tag_id);
        self.set_tags(project_id, tags, cx);
    }

    /// Detaches `tag_id` from the project.
    pub(crate) fn remove_tag(&mut self, project_id: String, tag_id: &str, cx: &mut Context<Self>) {
        let mut tags = self.project_tags(&project_id, cx);
        tags.retain(|id| id != tag_id);
        self.set_tags(project_id, tags, cx);
    }

    /// Creates a tag from `label` and attaches it to the project.
    ///
    /// Creation is idempotent, so a name that already exists resolves to the
    /// stored tag and is attached instead.
    pub(crate) fn create_and_add_tag(project_id: String, label: String, cx: &mut Context<Self>) {
        let handle = cx.entity();
        cx.spawn(async move |_, cx| {
            let outcome = crate::data::tag_api::create_tag(&label).await;
            cx.update(move |cx| {
                handle.update(cx, move |this, cx| match outcome {
                    Ok(tag) => {
                        let tag_id = tag.id.clone();
                        this.store.tags.update(cx, |tags, cx| {
                            tags.insert(tag);
                            cx.notify();
                        });
                        this.add_tag(project_id, tag_id, cx);
                    }
                    Err(message) => {
                        web_sys::console::error_1(&format!("tag create failed: {message}").into());
                        this.show_toast(message, cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Opens the tag picker over the project modal and focuses its search.
    pub(crate) fn open_tag_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tag_picker_open {
            return;
        }
        if !matches!(self.store.modals.read(cx).active(), Modal::Project { .. }) {
            return;
        }
        self.end_authors_edit(cx);
        self.tag_picker_open = true;
        self.tag_query.clear();
        self.load_tags(cx);

        let input = if let Some(input) = &self.tag_search {
            input.clone()
        } else {
            let input = cx.new(|cx| {
                gpui_base::input::InputState::new(window, cx)
                    .placeholder("Search tags or type a new name...")
            });
            cx.subscribe(
                &input,
                |this, input, event: &gpui_base::input::InputEvent, cx| {
                    if matches!(event, gpui_base::input::InputEvent::Change) {
                        this.tag_query = input.read(cx).value().to_string();
                        cx.notify();
                    }
                },
            )
            .detach();
            self.tag_search = Some(input.clone());
            input
        };
        input.update(cx, |input, cx| {
            input.set_value(String::new(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Hides the tag picker, keeping the tags already attached.
    pub(crate) fn close_tag_picker(&mut self, cx: &mut Context<Self>) {
        if !self.tag_picker_open {
            return;
        }
        self.tag_picker_open = false;
        self.tag_query.clear();
        cx.notify();
    }
}
