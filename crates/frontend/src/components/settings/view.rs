use super::handlers::{handle_backdrop_click_target, handle_close_click};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

/// Presentational view for the Settings modal that binds reactive signals to DOM elements.
#[component]
pub fn SettingsModalView(
    api_key: RwSignal<String>,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    #[prop(optional)] on_submit: Option<Callback<leptos::web_sys::SubmitEvent>>,
    #[prop(optional)] on_close: Option<Callback<()>>,
) -> impl IntoView {
    let on_backdrop_click = move |event: leptos::web_sys::MouseEvent| {
        // If the user clicked directly on the overlay backdrop
        if let Some(target) = event.target() {
            if let Ok(element) = target.dyn_into::<leptos::web_sys::HtmlElement>() {
                let has_overlay = element.class_list().contains("settings-overlay");
                let in_card = element.closest(".settings-card").ok().flatten().is_some();
                handle_backdrop_click_target(has_overlay, in_card, on_close);
            }
        }
    };

    view! {
        <div
            class="settings-overlay"
            role="dialog"
            aria-modal="true"
            aria-labelledby="settings-title"
            on:click=on_backdrop_click
        >
            <div
                class="settings-card"
                on:click=move |event: leptos::web_sys::MouseEvent| {
                    event.stop_propagation();
                }
            >
                <div class="settings-header">
                    <div class="settings-header-top">
                        <div class="settings-badge">"SETTINGS"</div>
                        <button
                            type="button"
                            class="settings-close-btn"
                            aria-label="Close Settings"
                            on:click=move |_| handle_close_click(on_close)
                        >
                            "✕"
                        </button>
                    </div>
                    <h2 id="settings-title" class="settings-title">"TMDB Configuration"</h2>
                    <p class="settings-subtitle">
                        "Update your TMDB API Key used for metadata search, cast info, and UK TV schedule tracking."
                    </p>
                </div>

                <form
                    class="settings-form"
                    on:submit=move |event| {
                        if let Some(handler) = on_submit {
                            handler.run(event);
                        }
                    }
                >
                    <div class="form-group">
                        <label for="tmdb-settings-key-input" class="form-label">
                            "TMDB API Key"
                        </label>
                        <input
                            id="tmdb-settings-key-input"
                            type="text"
                            class="form-input settings-input"
                            placeholder="Enter your new TMDB API Key (v3 auth)..."
                            autocomplete="off"
                            disabled=move || is_submitting.get()
                            prop:value=move || api_key.get()
                            on:input=move |event| api_key.set(event_target_value(&event))
                        />
                        <span class="form-hint">
                            "Need to generate or find your key? "
                            <a
                                href="https://www.themoviedb.org/settings/api"
                                target="_blank"
                                rel="noopener noreferrer"
                                class="form-link"
                            >
                                "TMDB API Settings"
                            </a>
                            " (persisted to ~/.warpstream/warpstream.toml)."
                        </span>
                    </div>

                    <div
                        class="settings-error"
                        class:hidden=move || error_message.get().is_none()
                        role="alert"
                    >
                        <span class="error-icon">"⚠️"</span>
                        <span class="error-text">
                            {move || error_message.get().unwrap_or_default()}
                        </span>
                    </div>

                    <div class="form-actions settings-actions">
                        <button
                            type="button"
                            class="settings-btn settings-btn-secondary"
                            disabled=move || is_submitting.get()
                            on:click=move |_| handle_close_click(on_close)
                        >
                            "Cancel"
                        </button>
                        <button
                            type="submit"
                            class="settings-btn settings-btn-primary"
                            disabled=move || is_submitting.get()
                        >
                            <span class="btn-text" class:hidden=move || is_submitting.get()>
                                "Save Changes"
                            </span>
                            <span class="btn-loading-content" class:hidden=move || !is_submitting.get()>
                                <span class="spinner"></span>
                                "Validating & Saving..."
                            </span>
                        </button>
                    </div>
                </form>
            </div>
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renders_settings_modal_view_all_states() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new("test_key".to_string());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);
                let closed = RwSignal::new(false);
                let close_callback = Callback::new(move |()| closed.set(true));

                let html_normal = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: Some(close_callback),
                })
                .into_view()
                .to_html();

                assert!(html_normal.contains("settings-overlay"));
                assert!(html_normal.contains("settings-card"));
                assert!(html_normal.contains("TMDB Configuration"));
                assert!(html_normal.contains("settings-error hidden"));
                assert!(html_normal.contains("Save Changes"));
                assert!(!html_normal.contains("disabled"));

                // Error state
                error_message.set(Some("Invalid API key entered".to_string()));
                let html_error = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: None,
                })
                .into_view()
                .to_html();

                assert!(html_error.contains("Invalid API key entered"));
                assert!(!html_error.contains("settings-error hidden"));

                // Submitting / loading state
                is_submitting.set(true);
                let html_submitting = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: None,
                })
                .into_view()
                .to_html();

                assert!(html_submitting.contains("disabled"));
                assert!(
                    html_submitting.contains("Validating &amp; Saving...")
                        || html_submitting.contains("Validating & Saving...")
                );

                // Form with on_submit handler
                let submitted = RwSignal::new(false);
                let submit_callback = Callback::new(move |_| submitted.set(true));
                let html_with_submit = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: Some(submit_callback),
                    on_close: Some(close_callback),
                })
                .into_view()
                .to_html();
                assert!(html_with_submit.contains("settings-form"));
            })
            .await;
    }

    #[tokio::test]
    async fn renders_settings_modal_view_empty_signals() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new(String::new());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);

                let html = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-overlay"));
                assert!(html.contains("settings-card"));
                assert!(html.contains("TMDB Configuration"));
                assert!(html.contains("SETTINGS"));
                assert!(html.contains("Save Changes"));
                assert!(html.contains("Cancel"));
                assert!(html.contains("settings-close-btn"));
                assert!(html.contains("tmdb-settings-key-input"));
                assert!(html.contains("form-hint"));
            })
            .await;
    }
}
