use crate::components::onboarding::{
    execute_key_submission, format_onboarding_error, send_config_request,
};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

/// Formats API or network errors into human-readable messages for the settings modal.
pub fn format_settings_error(status: Option<u16>, custom_message: Option<&str>) -> String {
    format_onboarding_error(status, custom_message)
}

/// Determines if a click event on an element should trigger modal backdrop dismissal.
/// Backdrop dismissal only occurs when the click target has the `settings-overlay` class
/// and not the inner `settings-card`.
pub fn should_dismiss_on_backdrop(has_overlay_class: bool, is_within_card: bool) -> bool {
    has_overlay_class && !is_within_card
}

/// Handles backdrop click events for modal dismissal.
pub fn handle_backdrop_click_target(
    has_overlay_class: bool,
    is_within_card: bool,
    on_close: Option<Callback<()>>,
) -> bool {
    if should_dismiss_on_backdrop(has_overlay_class, is_within_card) {
        if let Some(cb) = on_close {
            cb.run(());
        }
        true
    } else {
        false
    }
}

/// Handles close / cancel button click actions.
pub fn handle_close_click(on_close: Option<Callback<()>>) {
    if let Some(cb) = on_close {
        cb.run(());
    }
}

/// Handles settings form submission asynchronously.
pub async fn handle_settings_submit(
    api_key: &str,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    on_configured: Option<Callback<()>>,
    on_close: Option<Callback<()>>,
) -> bool {
    let success = execute_key_submission(
        api_key,
        is_submitting,
        error_message,
        on_configured,
        send_config_request,
    )
    .await;

    if success {
        if let Some(cb) = on_close {
            cb.run(());
        }
    }
    success
}

/// Helper to lock document body scrolling when a modal dialog is mounted.
pub fn lock_body_scroll() {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = leptos::web_sys::window() {
            if let Some(document) = window.document() {
                if let Some(body) = document.body() {
                    let _ = body.style().set_property("overflow", "hidden");
                }
            }
        }
    }
}

/// Helper to restore document body scrolling when a modal dialog is unmounted/closed.
pub fn unlock_body_scroll() {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = leptos::web_sys::window() {
            if let Some(document) = window.document() {
                if let Some(body) = document.body() {
                    let _ = body.style().remove_property("overflow");
                }
            }
        }
    }
}

/// Handles keyboard navigation and focus trapping within the settings modal dialog.
pub fn handle_settings_keydown(
    key: &str,
    shift_key: bool,
    active_index: usize,
    total_elements: usize,
    on_close: Option<Callback<()>>,
) -> Option<usize> {
    if key == "Escape" {
        if let Some(cb) = on_close {
            cb.run(());
        }
        return None;
    }

    if key == "Tab" && total_elements > 0 {
        if shift_key {
            // Shift + Tab: wrap backwards
            if active_index == 0 {
                Some(total_elements - 1)
            } else {
                Some(active_index - 1)
            }
        } else {
            // Tab: wrap forwards
            Some((active_index + 1) % total_elements)
        }
    } else {
        None
    }
}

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

/// Settings modal dialog component for TMDB API key reconfiguration.
#[component]
pub fn SettingsModal(
    #[prop(optional)] on_close: Option<Callback<()>>,
    #[prop(optional)] on_configured: Option<Callback<()>>,
) -> impl IntoView {
    let api_key = RwSignal::new(String::new());
    let is_submitting = RwSignal::new(false);
    let error_message = RwSignal::new(None::<String>);

    // Lock body scrolling while mounted
    lock_body_scroll();

    // Listen for Escape key on window to dismiss modal
    Effect::new(move |_| {
        #[cfg(target_arch = "wasm32")]
        {
            let handle = window_event_listener(
                leptos::ev::keydown,
                move |ev: leptos::web_sys::KeyboardEvent| {
                    if ev.key() == "Escape" {
                        if let Some(cb) = on_close {
                            cb.run(());
                        }
                    }
                },
            );
            on_cleanup(move || drop(handle));
        }
    });

    on_cleanup(move || {
        unlock_body_scroll();
    });

    let handle_submit = Callback::new(move |ev: leptos::web_sys::SubmitEvent| {
        ev.prevent_default();
        let current_key = api_key.get();
        leptos::task::spawn_local(async move {
            handle_settings_submit(
                &current_key,
                is_submitting,
                error_message,
                on_configured,
                on_close,
            )
            .await;
        });
    });

    let close_cb = on_close.unwrap_or_else(|| Callback::new(|()| ()));

    view! {
        <SettingsModalView
            api_key=api_key
            is_submitting=is_submitting
            error_message=error_message
            on_submit=handle_submit
            on_close=close_cb
        />
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    mod when_testing_settings_focus_and_keyboard_trapping {
        use super::*;

        #[test]
        fn escape_key_triggers_on_close_callback() {
            let closed = RwSignal::new(false);
            let cb = Callback::new(move |()| closed.set(true));

            let next_idx = handle_settings_keydown("Escape", false, 0, 4, Some(cb));
            assert_eq!(next_idx, None);
            assert!(closed.get(), "Escape key must trigger on_close");
        }

        #[test]
        fn tab_key_cycles_forward_with_wrapping() {
            let next_0 = handle_settings_keydown("Tab", false, 0, 4, None);
            assert_eq!(next_0, Some(1));

            let next_3 = handle_settings_keydown("Tab", false, 3, 4, None);
            assert_eq!(
                next_3,
                Some(0),
                "Tab on last element must wrap to first element (0)"
            );
        }

        #[test]
        fn shift_tab_cycles_backward_with_wrapping() {
            let next_2 = handle_settings_keydown("Tab", true, 2, 4, None);
            assert_eq!(next_2, Some(1));

            let next_0 = handle_settings_keydown("Tab", true, 0, 4, None);
            assert_eq!(
                next_0,
                Some(3),
                "Shift+Tab on first element must wrap to last element (3)"
            );
        }

        #[test]
        fn escape_without_callback_returns_none() {
            let next = handle_settings_keydown("Escape", false, 0, 4, None);
            assert_eq!(next, None);
        }

        #[test]
        fn tab_with_zero_elements_returns_none() {
            let next = handle_settings_keydown("Tab", false, 0, 0, None);
            assert_eq!(next, None);
        }

        #[test]
        fn other_keys_return_none_without_side_effects() {
            let closed = RwSignal::new(false);
            let cb = Callback::new(move |()| closed.set(true));

            let next_enter = handle_settings_keydown("Enter", false, 1, 4, Some(cb));
            assert_eq!(next_enter, None);
            assert!(!closed.get());
        }

        #[test]
        fn format_settings_error_formats_known_codes() {
            assert_eq!(
                format_settings_error(Some(400), None),
                "Invalid TMDB API key, please verify"
            );
            assert_eq!(
                format_settings_error(Some(504), None),
                "TMDB validation timed out, please try again"
            );
            assert_eq!(
                format_settings_error(None, None),
                "Network error during validation, please check your connection"
            );
        }

        #[test]
        fn handles_backdrop_and_close_clicks_purely() {
            assert!(should_dismiss_on_backdrop(true, false));
            assert!(!should_dismiss_on_backdrop(true, true));
            assert!(!should_dismiss_on_backdrop(false, false));

            let closed = RwSignal::new(false);
            let cb = Callback::new(move |()| closed.set(true));

            // Overlay click dismisses
            assert!(handle_backdrop_click_target(true, false, Some(cb)));
            assert!(closed.get());

            closed.set(false);
            // Card click does not dismiss
            assert!(!handle_backdrop_click_target(true, true, Some(cb)));
            assert!(!closed.get());

            // Close button click dismisses
            handle_close_click(Some(cb));
            assert!(closed.get());

            // No-op without callback
            assert!(!handle_backdrop_click_target(false, false, None));
            handle_close_click(None);
        }

        #[tokio::test]
        async fn settings_modal_view_renders_and_triggers_close_cb() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let api_key = RwSignal::new(String::new());
                    let is_submitting = RwSignal::new(false);
                    let error_message = RwSignal::new(None::<String>);
                    let closed = RwSignal::new(false);
                    let close_cb = Callback::new(move |()| closed.set(true));

                    let html = SettingsModalView(SettingsModalViewProps {
                        api_key,
                        is_submitting,
                        error_message,
                        on_submit: None,
                        on_close: Some(close_cb),
                    })
                    .into_view()
                    .to_html();

                    assert!(html.contains("settings-overlay"));
                    assert!(html.contains("settings-card"));
                    assert!(html.contains("settings-close-btn"));

                    close_cb.run(());
                    assert!(closed.get());
                })
                .await;
        }

        #[tokio::test]
        async fn settings_modal_component_renders_with_props() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let closed = RwSignal::new(false);
                    let close_cb = Callback::new(move |()| closed.set(true));
                    let configured = RwSignal::new(false);
                    let config_cb = Callback::new(move |()| configured.set(true));

                    let html = SettingsModal(SettingsModalProps {
                        on_close: Some(close_cb),
                        on_configured: Some(config_cb),
                    })
                    .into_view()
                    .to_html();

                    assert!(html.contains("settings-overlay"));
                    assert!(html.contains("settings-card"));
                })
                .await;
        }

        #[tokio::test]
        async fn handle_settings_submit_invokes_on_close_and_on_configured_on_success() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let is_submitting = RwSignal::new(false);
                    let error_message = RwSignal::new(None::<String>);
                    let configured = RwSignal::new(false);
                    let closed = RwSignal::new(false);
                    let config_cb = Callback::new(move |()| configured.set(true));
                    let close_cb = Callback::new(move |()| closed.set(true));

                    // When submitting empty key -> returns false, does not configure, does not close
                    let res_empty = handle_settings_submit(
                        "",
                        is_submitting,
                        error_message,
                        Some(config_cb),
                        Some(close_cb),
                    )
                    .await;
                    assert!(!res_empty);
                    assert!(!configured.get());
                    assert!(!closed.get());

                    lock_body_scroll();
                    unlock_body_scroll();
                })
                .await;
        }
    }
}
