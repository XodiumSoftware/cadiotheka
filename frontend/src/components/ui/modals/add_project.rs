use crate::components::ui::markdown_editor::MarkdownEditor;
use crate::components::ui::modals::base::BaseModal;
use crate::contexts::{
    AddProjectModalContext, CurrentUserContext, LoginModalContext, MetadataContext, ProjectsContext,
};
use crate::data::{ProjectCreationResult, create_project, new_project_payload};
use crate::utils::window_event_listener;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;
use shared::validation::{
    MAX_DESCRIPTION_LENGTH, MAX_TITLE_LENGTH, description_too_long_message, exceeds, input_len,
    title_too_long_message,
};

/// Client-side validation result for the add-project form.
#[derive(Debug, Default, Clone)]
struct FormErrors {
    title: Option<String>,
    description: Option<String>,
    tags: Option<String>,
}

impl FormErrors {
    fn is_empty(&self) -> bool {
        self.title.is_none() && self.description.is_none() && self.tags.is_none()
    }
}

/// Modal dialog for adding a new project.
#[component]
pub fn AddProjectModal() -> impl IntoView {
    let modal = AddProjectModalContext::use_context();
    let current_user = CurrentUserContext::use_context();
    let login_modal = LoginModalContext::use_context();
    let projects_ctx = ProjectsContext::use_context();
    let metadata = MetadataContext::use_context();
    let on_close = move |()| modal.close();

    let title_input_ref: NodeRef<leptos::html::Input> = NodeRef::new();
    let form_ref: NodeRef<leptos::html::Form> = NodeRef::new();
    let (title, set_title) = signal(String::new());
    let (description, set_description) = signal(String::new());
    let (selected_tags, set_selected_tags) = signal(Vec::<String>::new());
    let (errors, set_errors) = signal(FormErrors::default());
    let (is_submitting, set_is_submitting) = signal(false);
    let (submit_error, set_submit_error) = signal(Option::<String>::None);

    let reset_form = move || {
        set_title.set(String::new());
        set_description.set(String::new());
        set_selected_tags.set(Vec::new());
        set_errors.set(FormErrors::default());
        set_submit_error.set(None);
        if let Some(input) = title_input_ref.get() {
            input.set_value("");
        }
    };

    Effect::new(move |_| {
        if modal.open.get() {
            reset_form();
        }
    });

    let validate = move || {
        let mut e = FormErrors::default();
        let t = title.get();
        if t.trim().is_empty() {
            e.title = Some("A project title is required.".to_string());
        } else if exceeds(t.trim(), MAX_TITLE_LENGTH) {
            e.title = Some(title_too_long_message());
        }

        let d = description.get();
        if d.trim().is_empty() {
            e.description = Some("A project description is required.".to_string());
        } else if exceeds(d.trim(), MAX_DESCRIPTION_LENGTH) {
            e.description = Some(description_too_long_message());
        }

        set_errors.set(e.clone());
        e.is_empty()
    };

    let toggle_tag = move |tag_id: String| {
        set_selected_tags.update(|tags| {
            if let Some(pos) = tags.iter().position(|t| *t == tag_id) {
                tags.remove(pos);
            } else {
                tags.push(tag_id);
            }
        });
        set_errors.update(|errs| errs.tags = None);
    };

    let can_submit = move || !title.get().trim().is_empty() && !description.get().trim().is_empty();

    let on_submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        set_submit_error.set(None);

        if !validate() {
            return;
        }

        let payload = new_project_payload(
            title.get_untracked(),
            description.get_untracked(),
            selected_tags.get_untracked(),
        );

        set_is_submitting.set(true);

        leptos::task::spawn_local(async move {
            let result = create_project(&payload).await;

            match result {
                ProjectCreationResult::Created(_) => {
                    match crate::data::fetch_projects().await {
                        Ok(refreshed) => projects_ctx.set_projects.set(refreshed),
                        Err(err) => {
                            web_sys::console::error_1(
                                &format!("Failed to refresh projects: {}", err.message()).into(),
                            );
                        }
                    }
                    modal.close();
                    reset_form();
                }
                ProjectCreationResult::ValidationErrors(field_errors) => {
                    set_is_submitting.set(false);
                    let mut form_errors = FormErrors::default();
                    if let Some(msg) = field_errors.get("title").cloned() {
                        form_errors.title = Some(msg);
                    }
                    set_errors.set(form_errors);
                    if !field_errors.contains_key("title") {
                        set_submit_error.set(Some(
                            "The project could not be created. Please check your input and try again.".to_string(),
                        ));
                    }
                }
                ProjectCreationResult::Failed(msg) => {
                    set_is_submitting.set(false);
                    set_submit_error.set(Some(msg));
                }
            }
        });
    };

    Effect::new(move |_| {
        window_event_listener::<web_sys::KeyboardEvent, _>("keydown", move |ev| {
            if !modal.open.get_untracked()
                || !(ev.ctrl_key() || ev.meta_key())
                || ev.key() != "Enter"
                || is_submitting.get_untracked()
            {
                return;
            }
            ev.prevent_default();
            ev.stop_propagation();
            if can_submit()
                && let Some(form) = form_ref.get()
                && let Err(err) = form.request_submit()
            {
                leptos::logging::warn!("failed to submit add-project form: {err:?}");
            }
        });
    });

    view! {
        <BaseModal
            open=modal.open
            on_close=on_close
        >
            <div class="space-y-4 flex flex-col min-h-0 max-h-[70vh]">
                <div class="flex items-center justify-between flex-shrink-0">
                    <h2 class="text-xl font-bold text-primary">"Add Project"</h2>
                    <div class="hidden sm:flex items-center gap-1.5 text-xs text-base-content/50">
                        <kbd class="px-1.5 py-0.5 text-xs font-sans font-semibold text-white bg-black/10 border border-black/30 rounded shadow-kbd">
                            "esc"
                        </kbd>
                        <span>"to dismiss"</span>
                    </div>
                </div>

                {move || {
                    if current_user.is_loading.get() {
                        return view! {
                            <div class="flex items-center justify-center py-8">
                                <span class="loading loading-spinner loading-md text-primary" aria-hidden="true"></span>
                            </div>
                        }.into_any();
                    }

                    if current_user.account.get().is_none() {
                        return view! {
                            <div class="space-y-4 flex flex-col">
                                <p class="text-sm text-base-content/80">
                                    "Sign in to publish a new project."
                                </p>
                                <button
                                    type="button"
                                    class="btn btn-primary btn-lift"
                                    on:click=move |_| {
                                        modal.close();
                                        login_modal.open();
                                    }
                                >
                                    "Log in"
                                </button>
                            </div>
                        }.into_any();
                    }

                    view! {
                        <form node_ref=form_ref class="space-y-4 flex flex-col min-h-0 overflow-hidden" on:submit=on_submit>
                            <div class="overflow-y-auto flex-1 min-h-0 space-y-4 p-2 pr-3">
                                <div class="flex items-start gap-4">
                                    <div class="flex-1 min-w-0">
                                        <label
                                            class=move || {
                                                if errors.get().title.is_some() {
                                                    "block text-sm font-medium text-error mb-1"
                                                } else if input_len(&title.get()) >= MAX_TITLE_LENGTH {
                                                    "block text-sm font-medium text-warning mb-1"
                                                } else {
                                                    "block text-sm font-medium text-base-content mb-1"
                                                }
                                            }
                                            for="add-project-title"
                                        >
                                                <span class="text-error mr-1">"*"</span>
                                                {move || {
                                                    let count = input_len(&title.get());
                                                    format!("Title ({count}/{MAX_TITLE_LENGTH})")
                                                }}
                                        </label>
                                            <input
                                                node_ref=title_input_ref
                                                id="add-project-title"
                                                type="text"
                                                class="input w-full rounded-none bg-transparent border-base-content/20 focus:border-primary focus:outline-none validator"
                                                required
                                                maxlength=MAX_TITLE_LENGTH.to_string()
                                                placeholder="Project title"
                                                on:input=move |ev| {
                                                    set_title.set(event_target_value(&ev));
                                                    set_errors.update(|errs| errs.title = None);
                                                }
                                                disabled=move || is_submitting.get()
                                            />
                                            {move || {
                                                let errs = errors.get();
                                                let base = "validator-hint text-error text-xs mt-1";
                                                if let Some(msg) = errs.title {
                                                    Some(view! {
                                                        <p class=base>{msg}</p>
                                                    })
                                                } else if input_len(&title.get()) >= MAX_TITLE_LENGTH {
                                                    Some(view! {
                                                        <p class=base>{title_too_long_message()}</p>
                                                    })
                                                } else {
                                                    None
                                                }
                                            }}

                                    </div>
                                </div>

                                <div>
                                    <label class=move || {
                                        if errors.get().description.is_some() {
                                            "block text-sm font-medium text-error mb-1"
                                        } else if input_len(&description.get()) >= MAX_DESCRIPTION_LENGTH {
                                            "block text-sm font-medium text-warning mb-1"
                                        } else {
                                            "block text-sm font-medium text-base-content mb-1"
                                        }
                                    }>
                                        <span class="text-error mr-1">"*"</span>
                                        {move || {
                                            let count = input_len(&description.get());
                                            format!("Description ({count}/{MAX_DESCRIPTION_LENGTH})")
                                        }}
                                    </label>
                                    <MarkdownEditor
                                        value=description
                                        on_input=Callback::new(move |value| {
                                            set_description.set(value);
                                            set_errors.update(|errs| errs.description = None);
                                        })
                                        maxlength=MAX_DESCRIPTION_LENGTH
                                        editor_class="min-h-[12rem] font-mono text-sm"
                                    />
                                    {move || {
                                        let errs = errors.get();
                                        let base = "validator-hint text-error text-xs mt-1";
                                        if let Some(msg) = errs.description {
                                            Some(view! {
                                                <p class=base>{msg}</p>
                                            })
                                        } else if input_len(&description.get()) >= MAX_DESCRIPTION_LENGTH {
                                            Some(view! {
                                                <p class=base>{description_too_long_message()}</p>
                                            })
                                        } else {
                                            None
                                        }
                                    }}
                                </div>

                                <div>
                                    <span class="block text-sm font-medium text-base-content mb-2">
                                        "Tags"
                                    </span>
                                    <div class="flex flex-wrap gap-2" role="group" aria-label="Tags">
                                        {metadata.tags.get().into_iter().map(|tag| {
                                            let id = tag.id().to_string();
                                            let label = tag.label().to_string();
                                            let id_for_class = id.clone();
                                            let id_for_aria = id.clone();
                                            view! {
                                                <button
                                                    type="button"
                                                    class=move || {
                                                        let selected = selected_tags.get().contains(&id_for_class);
                                                        format!(
                                                            "badge badge-sm badge-outline rounded-none cursor-pointer transition-colors {}",
                                                            if selected {
                                                                "bg-primary/20 border-primary text-primary"
                                                            } else {
                                                                "border-base-content/20 text-base-content/70 hover:border-primary/50"
                                                            }
                                                        )
                                                    }
                                                    on:click=move |_| toggle_tag(id.clone())
                                                    disabled=move || is_submitting.get()
                                                    aria-pressed=move || selected_tags.get().contains(&id_for_aria).to_string()
                                                >
                                                    {label}
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                    {move || errors.get().tags.map(|msg| view! {
                                        <p class="text-error text-xs mt-1">{msg}</p>
                                    })}
                                </div>

                                {move || submit_error.get().map(|msg| view! {
                                    <p class="text-error text-sm">{msg}</p>
                                })}
                            </div>

                            <div class="flex items-center justify-end gap-2 flex-shrink-0 pt-2 border-t border-base-content/10">
                                <button
                                    type="button"
                                    class="btn btn-ghost btn-xs"
                                    on:click=move |_| modal.close()
                                    disabled=move || is_submitting.get()
                                >
                                    "Cancel"
                                </button>
                                <button
                                    type="submit"
                                    class=move || {
                                        if is_submitting.get() || !can_submit() {
                                            "btn btn-primary btn-xs opacity-50 cursor-not-allowed"
                                        } else {
                                            "btn btn-primary btn-xs"
                                        }
                                    }
                                    disabled=move || is_submitting.get() || !can_submit()
                                    aria-keyshortcuts="Control+Enter"
                                >
                                    {move || {
                                        let label = if is_submitting.get() {
                                            "Adding..."
                                        } else {
                                            "Add project"
                                        };
                                        view! {
                                            <span class="flex items-center gap-2">
                                                {move || if is_submitting.get() {
                                                    Some(view! {
                                                        <span class="loading loading-spinner loading-xs" aria-hidden="true"></span>
                                                    })
                                                } else {
                                                    None
                                                }}
                                                <span>{label}</span>
                                            </span>
                                        }
                                    }}
                                </button>
                                <kbd
                                    class="hidden sm:inline-flex items-center justify-center px-1.5 py-0.5 min-w-[1.25rem] rounded border border-base-content/20 bg-base-200/60 text-base-content/60 shadow-kbd text-xs font-sans"
                                    aria-hidden="true"
                                >
                                    "Ctrl + Enter"
                                </kbd>
                            </div>
                        </form>
                    }.into_any()
                }}
            </div>
        </BaseModal>
    }
}

/// Reads the value from an input/textarea event target.
fn event_target_value(ev: &web_sys::Event) -> String {
    ev.target()
        .and_then(|t| {
            t.dyn_into::<web_sys::HtmlTextAreaElement>()
                .ok()
                .map(|textarea| textarea.value())
        })
        .or_else(|| {
            ev.target()
                .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
                .map(|input| input.value())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_errors_empty_by_default() {
        let errors = FormErrors::default();
        assert!(errors.is_empty());
    }

    #[test]
    fn form_errors_not_empty_when_any_field_set() {
        let errors = FormErrors {
            title: Some("required".to_string()),
            description: None,
            tags: None,
        };
        assert!(!errors.is_empty());
    }

    #[test]
    fn form_errors_empty_after_closing_all_errors() {
        let errors = FormErrors {
            title: None,
            description: None,
            tags: None,
        };
        assert!(errors.is_empty());
    }
}
