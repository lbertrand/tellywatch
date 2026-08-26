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
    let on_backdrop_click = move |ev: leptos::web_sys::MouseEvent| {
        // If the user clicked directly on the overlay backdrop
        if let Some(target) = ev.target() {
            if let Ok(el) = target.dyn_into::<leptos::web_sys::HtmlElement>() {
                let has_overlay = el.class_list().contains("settings-overlay");
                let in_card = el.closest(".settings-card").ok().flatten().is_some();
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
                on:click=move |ev: leptos::web_sys::MouseEvent| {
                    ev.stop_propagation();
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
                    on:submit=move |ev| {
                        if let Some(handler) = on_submit {
                            handler.run(ev);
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
                            on:input=move |ev| api_key.set(event_target_value(&ev))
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
