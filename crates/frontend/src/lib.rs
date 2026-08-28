pub mod app;
pub mod components;

pub use app::App;
use leptos::prelude::*;

/// Mounts the Leptos WASM application shell.
pub fn mount_app() {
    console_error_panic_hook::set_once();
    mount_to_body(|| view! { <App /> });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::fs;

    mod when_verifying_frontend_assets {
        use super::*;

        #[test]
        fn css_contains_mandated_midnight_theme_colors() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            assert!(
                css_content.contains("#0B0F19") || css_content.contains("#0b0f19"),
                "main.css must contain mandated #0B0F19 background color"
            );
            assert!(
                css_content.contains("#111827"),
                "main.css must contain mandated #111827 surface dark color"
            );
            assert!(
                css_content.contains("#6366F1") || css_content.contains("#6366f1"),
                "main.css must contain mandated #6366F1 Indigo accent color"
            );
            assert!(
                css_content.contains("#38BDF8") || css_content.contains("#38bdf8"),
                "main.css must contain mandated #38BDF8 Cyan accent color"
            );
            assert!(
                css_content.contains("#F9FAFB") || css_content.contains("#f9fafb"),
                "main.css must contain mandated #F9FAFB primary text color"
            );
            assert!(
                css_content.contains("#9CA3AF") || css_content.contains("#9ca3af"),
                "main.css must contain mandated #9CA3AF secondary text color"
            );
            assert!(
                css_content.contains(".app-shell"),
                "main.css must contain .app-shell class rule"
            );
            assert!(
                css_content.contains(".midnight-header"),
                "main.css must contain .midnight-header class rule"
            );
            assert!(
                css_content.contains(".midnight-footer"),
                "main.css must contain .midnight-footer class rule"
            );
            assert!(
                css_content.contains(".schedule-container"),
                "main.css must contain .schedule-container class rule"
            );
            assert!(
                css_content.contains(".brand-icon"),
                "main.css must contain .brand-icon class rule"
            );
        }

        #[test]
        fn css_contains_onboarding_modal_styling_rules() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            assert!(
                css_content.contains(".onboarding-overlay"),
                "main.css must contain .onboarding-overlay"
            );
            assert!(
                css_content.contains(".onboarding-card"),
                "main.css must contain .onboarding-card"
            );
            assert!(
                css_content.contains(".onboarding-badge"),
                "main.css must contain .onboarding-badge"
            );
            assert!(
                css_content.contains(".onboarding-title"),
                "main.css must contain .onboarding-title"
            );
            assert!(
                css_content.contains(".onboarding-subtitle"),
                "main.css must contain .onboarding-subtitle"
            );
            assert!(
                css_content.contains(".onboarding-form"),
                "main.css must contain .onboarding-form"
            );
            assert!(
                css_content.contains(".onboarding-input"),
                "main.css must contain .onboarding-input"
            );
            assert!(
                css_content.contains(".onboarding-error"),
                "main.css must contain .onboarding-error"
            );
            assert!(
                css_content.contains(".onboarding-btn"),
                "main.css must contain .onboarding-btn"
            );
            assert!(
                css_content.contains(".onboarding-btn-primary"),
                "main.css must contain .onboarding-btn-primary"
            );
            assert!(
                css_content.contains(".spinner"),
                "main.css must contain .spinner"
            );
            assert!(
                css_content.contains(".hidden"),
                "main.css must contain .hidden"
            );
        }

        #[test]
        fn css_contains_settings_modal_styling_rules() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            assert!(
                css_content.contains(".settings-overlay"),
                "main.css must contain .settings-overlay"
            );
            assert!(
                css_content.contains(".settings-card"),
                "main.css must contain .settings-card"
            );
            assert!(
                css_content.contains(".settings-badge"),
                "main.css must contain .settings-badge"
            );
            assert!(
                css_content.contains(".settings-title"),
                "main.css must contain .settings-title"
            );
            assert!(
                css_content.contains(".settings-subtitle"),
                "main.css must contain .settings-subtitle"
            );
            assert!(
                css_content.contains(".settings-form"),
                "main.css must contain .settings-form"
            );
            assert!(
                css_content.contains(".settings-input"),
                "main.css must contain .settings-input"
            );
            assert!(
                css_content.contains(".settings-error"),
                "main.css must contain .settings-error"
            );
            assert!(
                css_content.contains(".settings-btn"),
                "main.css must contain .settings-btn"
            );
            assert!(
                css_content.contains(".settings-btn-primary"),
                "main.css must contain .settings-btn-primary"
            );
            assert!(
                css_content.contains(".settings-btn-secondary"),
                "main.css must contain .settings-btn-secondary"
            );
            assert!(
                css_content.contains(".settings-close-btn"),
                "main.css must contain .settings-close-btn"
            );
        }

        #[test]
        fn index_html_structure_is_valid() {
            let html_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../index.html");
            let html_content =
                fs::read_to_string(html_path).expect("Failed to read index.html file");

            assert!(
                html_content.contains("WarpStream"),
                "index.html title must contain WarpStream"
            );
            assert!(
                html_content.contains("crates/frontend/style/main.css"),
                "index.html must link to crates/frontend/style/main.css"
            );
            assert!(
                html_content.contains("docs/assets/warpstream-icon.png"),
                "index.html must link to favicon warpstream-icon.png via Trunk"
            );
            assert!(
                html_content.contains("docs/assets/warpstream-logo.png"),
                "index.html must copy warpstream-logo.png via Trunk"
            );
        }
    }
}
