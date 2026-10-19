#![recursion_limit = "256"]

pub mod app;
pub mod components;
pub mod pages;
pub mod utils;
pub mod views;

pub use app::App;
use leptos::prelude::*;

/// Mounts the Leptos WASM application shell.
pub fn mount_app() {
    console_error_panic_hook::set_once();
    crate::components::sync_document_title("TellyWatch - Local-First TV Series Tracker");
    mount_to_body(|| view! { <App /> });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use leptos::prelude::*;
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
        fn css_settings_modal_expansion_and_responsive_grid_rules() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            let settings_card_block = css_content
                .split(".settings-card {")
                .nth(1)
                .and_then(|s| s.split('}').next())
                .expect(".settings-card block must exist");

            assert!(
                settings_card_block.contains("max-width: 800px;"),
                ".settings-card must specify max-width: 800px;"
            );
            assert!(
                settings_card_block.contains("max-height: 85vh;"),
                ".settings-card must specify max-height: 85vh;"
            );
            assert!(
                settings_card_block.contains("overflow-y: auto;"),
                ".settings-card must specify overflow-y: auto;"
            );

            let provider_grid_block = css_content
                .split(".provider-toggle-grid {")
                .nth(1)
                .and_then(|s| s.split('}').next())
                .expect(".provider-toggle-grid block must exist");

            assert!(
                provider_grid_block.contains("grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));"),
                ".provider-toggle-grid must specify grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));"
            );
        }

        #[test]
        fn css_onboarding_modal_expansion_and_responsive_grid_rules() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            let onboarding_card_block = css_content
                .split(".onboarding-card {")
                .nth(1)
                .and_then(|s| s.split('}').next())
                .expect(".onboarding-card block must exist");

            assert!(
                onboarding_card_block.contains("max-width: 800px;"),
                ".onboarding-card must specify max-width: 800px;"
            );
            assert!(
                onboarding_card_block.contains("max-height: 85vh;"),
                ".onboarding-card must specify max-height: 85vh;"
            );
            assert!(
                onboarding_card_block.contains("overflow-y: auto;"),
                ".onboarding-card must specify overflow-y: auto;"
            );

            let onboarding_providers_block = css_content
                .split(".onboarding-providers-list {")
                .nth(1)
                .and_then(|s| s.split('}').next())
                .expect(".onboarding-providers-list block must exist");

            assert!(
                onboarding_providers_block
                    .contains("grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));"),
                ".onboarding-providers-list must specify grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));"
            );
        }

        #[test]
        fn css_contains_catalog_status_card_and_badges_styling_rules() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            assert!(
                css_content.contains(".catalog-status-card"),
                "main.css must contain .catalog-status-card"
            );
            assert!(
                css_content.contains(".catalog-status-stats"),
                "main.css must contain .catalog-status-stats"
            );
            assert!(
                css_content.contains(".catalog-stat-item"),
                "main.css must contain .catalog-stat-item"
            );
            assert!(
                css_content.contains(".stat-label"),
                "main.css must contain .stat-label"
            );
            assert!(
                css_content.contains(".stat-value"),
                "main.css must contain .stat-value"
            );
            assert!(
                css_content.contains(".btn-sync-now"),
                "main.css must contain .btn-sync-now"
            );
            assert!(
                css_content.contains(".catalog-sync-badge"),
                "main.css must contain .catalog-sync-badge"
            );
            assert!(
                css_content.contains(".status-success"),
                "main.css must contain .status-success"
            );
            assert!(
                css_content.contains(".status-partial"),
                "main.css must contain .status-partial"
            );
            assert!(
                css_content.contains(".status-failed"),
                "main.css must contain .status-failed"
            );
            assert!(
                css_content.contains(".status-idle"),
                "main.css must contain .status-idle"
            );
            assert!(
                css_content.contains(".settings-subscriptions-section"),
                "main.css must contain .settings-subscriptions-section"
            );

            let stats_grid_block = css_content
                .split(".catalog-status-stats {")
                .nth(1)
                .and_then(|s| s.split('}').next())
                .expect(".catalog-status-stats block must exist");

            assert!(
                stats_grid_block.contains("repeat(5, 1fr)")
                    || stats_grid_block.contains("repeat(4, 1fr)")
                    || stats_grid_block.contains("repeat(3, 1fr)"),
                ".catalog-status-stats must define metric grid"
            );
        }

        #[test]
        fn index_html_structure_is_valid() {
            let html_path = concat!(env!("CARGO_MANIFEST_DIR"), "/index.html");
            let html_content =
                fs::read_to_string(html_path).expect("Failed to read index.html file");

            assert!(
                html_content.contains("TellyWatch - Local-First TV Series Tracker"),
                "index.html title must contain TellyWatch - Local-First TV Series Tracker"
            );
            assert!(
                html_content.contains("style/main.css"),
                "index.html must link to style/main.css"
            );
            assert!(
                html_content.contains("docs/assets/tellywatch-icon.svg"),
                "index.html must link to favicon tellywatch-icon.svg via Trunk"
            );
            assert!(
                html_content.contains("docs/assets/tellywatch-logo.png"),
                "index.html must copy tellywatch-logo.png via Trunk"
            );
        }

        #[tokio::test]
        async fn app_mount_sets_tellywatch_document_title() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    crate::components::sync_document_title("");
                    assert_eq!(
                        crate::components::get_document_title(),
                        None,
                        "Precondition: document title must be empty before App mount"
                    );

                    let html = crate::components::App(crate::components::AppProps {
                        initial_configured: None,
                        initial_show_settings: None,
                        initial_active_tab: None,
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                        search_query: None,
                        on_search: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        !html.is_empty(),
                        "App component rendering must produce HTML markup"
                    );
                    assert_eq!(
                        crate::components::get_document_title(),
                        Some("TellyWatch - Local-First TV Series Tracker".to_string())
                    );
                })
                .await;
        }

        #[test]
        fn css_contains_extended_midnight_theme_rules() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            assert!(css_content.contains(".brand-container"));
            assert!(css_content.contains(".brand-text"));
            assert!(css_content.contains(".brand-title"));
            assert!(css_content.contains(".brand-accent"));
            assert!(css_content.contains(".brand-tagline"));
            assert!(css_content.contains(".nav-tabs"));
            assert!(css_content.contains(".nav-tab"));
            assert!(
                css_content.contains(".nav-tab.active") || css_content.contains(".nav-tab:hover")
            );
            assert!(css_content.contains(".search-container"));
            assert!(css_content.contains(".search-input"));
            assert!(css_content.contains(".settings-gear-btn"));
            assert!(css_content.contains(".welcome-hero"));
            assert!(css_content.contains(".hero-title"));
            assert!(css_content.contains(".hero-subtitle"));
            assert!(css_content.contains(".hero-actions"));
            assert!(css_content.contains(".hero-btn-primary"));
            assert!(css_content.contains(".hero-btn-secondary"));
            assert!(css_content.contains(".hero-features-grid"));
            assert!(css_content.contains(".feature-card"));
            assert!(css_content.contains(".feature-icon"));
            assert!(css_content.contains(".feature-title"));
            assert!(css_content.contains(".feature-desc"));
            assert!(css_content.contains(".schedule-container"));
            assert!(css_content.contains(".schedule-hero"));
            assert!(css_content.contains(".schedule-grid"));
            assert!(css_content.contains(".schedule-empty-state"));
            assert!(css_content.contains(".watchlist-container"));
            assert!(css_content.contains(".watchlist-hero"));
            assert!(css_content.contains(".watchlist-empty-state"));
            assert!(css_content.contains(".empty-title"));
            assert!(css_content.contains(".empty-desc"));
            assert!(css_content.contains(".badge-ok"));
            assert!(css_content.contains(".badge-degraded"));
            assert!(css_content.contains(".badge-error"));
            assert!(css_content.contains(".badge-loading"));
            assert!(css_content.contains(".footer-content"));
            assert!(css_content.contains(".footer-sync-label"));
        }

        #[test]
        fn css_contains_color_variables_and_animations() {
            let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
            let css_content =
                fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

            assert!(css_content.contains("box-sizing") || css_content.contains("border-box"));
            assert!(css_content.contains("@keyframes") || css_content.contains("animation"));
            assert!(css_content.contains("border-radius") || css_content.contains("font-family"));
        }

        #[test]
        fn index_html_contains_required_viewport_and_meta_tags() {
            let html_path = concat!(env!("CARGO_MANIFEST_DIR"), "/index.html");
            let html_content =
                fs::read_to_string(html_path).expect("Failed to read index.html file");

            assert!(
                html_content.contains("<!DOCTYPE html>")
                    || html_content.contains("<!doctype html>")
            );
            assert!(html_content.contains("charset=") || html_content.contains("charset"));
            assert!(html_content.contains("viewport"));
        }
    }
}
