use crate::components::onboarding::{
    execute_key_submission, format_onboarding_error, send_config_request,
};
use leptos::prelude::*;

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
        if let Some(callback) = on_close {
            callback.run(());
        }
        true
    } else {
        false
    }
}

/// Handles close / cancel button click actions.
pub fn handle_close_click(on_close: Option<Callback<()>>) {
    if let Some(callback) = on_close {
        callback.run(());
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
        if let Some(callback) = on_close {
            callback.run(());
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
        if let Some(callback) = on_close {
            callback.run(());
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn escape_key_triggers_on_close_callback() {
        let closed = RwSignal::new(false);
        let close_callback = Callback::new(move |()| closed.set(true));

        let next_index = handle_settings_keydown("Escape", false, 0, 4, Some(close_callback));
        assert_eq!(next_index, None);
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
        let close_callback = Callback::new(move |()| closed.set(true));

        let next_enter = handle_settings_keydown("Enter", false, 1, 4, Some(close_callback));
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
            format_settings_error(Some(502), None),
            "TMDB validation service error, please try again later"
        );
        assert_eq!(
            format_settings_error(Some(403), None),
            "Failed to validate TMDB API key (HTTP 403)"
        );
        assert_eq!(
            format_settings_error(Some(500), None),
            "Failed to validate TMDB API key (HTTP 500)"
        );
        assert_eq!(
            format_settings_error(Some(400), Some("Custom message")),
            "Custom message"
        );
        assert_eq!(
            format_settings_error(None, Some("Custom network error")),
            "Custom network error"
        );
        assert_eq!(
            format_settings_error(Some(400), Some("   ")),
            "Invalid TMDB API key, please verify"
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
        let close_callback = Callback::new(move |()| closed.set(true));

        // Overlay click dismisses
        assert!(handle_backdrop_click_target(
            true,
            false,
            Some(close_callback)
        ));
        assert!(closed.get());

        closed.set(false);
        // Card click does not dismiss
        assert!(!handle_backdrop_click_target(
            true,
            true,
            Some(close_callback)
        ));
        assert!(!closed.get());

        // Close button click dismisses
        handle_close_click(Some(close_callback));
        assert!(closed.get());

        // No-op without callback
        assert!(!handle_backdrop_click_target(false, false, None));
        handle_close_click(None);
    }

    #[tokio::test]
    async fn handles_settings_submit_empty_or_whitespace_key() {
        let is_submitting = RwSignal::new(false);
        let error_message = RwSignal::new(None::<String>);
        let configured = RwSignal::new(false);
        let closed = RwSignal::new(false);
        let configured_callback = Callback::new(move |()| configured.set(true));
        let close_callback = Callback::new(move |()| closed.set(true));

        let empty_result = handle_settings_submit(
            "",
            is_submitting,
            error_message,
            Some(configured_callback),
            Some(close_callback),
        )
        .await;
        assert!(!empty_result);
        assert_eq!(
            error_message.get(),
            Some("Invalid TMDB API key, please verify".to_string())
        );
        assert!(!configured.get());
        assert!(!closed.get());

        let whitespace_result =
            handle_settings_submit("   \t  ", is_submitting, error_message, None, None).await;
        assert!(!whitespace_result);
    }

    #[test]
    fn test_scroll_lock_utilities() {
        lock_body_scroll();
        unlock_body_scroll();
    }
}
