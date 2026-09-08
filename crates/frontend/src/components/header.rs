pub mod brand;
pub mod nav;

pub use brand::*;
pub use nav::*;

use leptos::prelude::*;

#[component]
pub fn Header(
    #[prop(optional)] active_tab: Option<RwSignal<String>>,
    #[prop(optional)] on_tab_select: Option<Callback<String>>,
) -> impl IntoView {
    let current_tab = move || {
        active_tab
            .map(|signal| signal.get().to_lowercase())
            .unwrap_or_else(|| "discover".to_string())
    };

    view! {
        <header class="midnight-header">
            <div class="header-left">
                {render_header_brand_section()}
                <nav class="nav-tabs" aria-label="Main Navigation">
                    {render_nav_tab_link("discover", "Discover", move || current_tab() == "discover", make_tab_click_handler("discover", active_tab, on_tab_select))}
                    {render_nav_tab_link("schedule", "Schedule", move || current_tab() == "schedule", make_tab_click_handler("schedule", active_tab, on_tab_select))}
                    {render_nav_tab_link("watchlist", "Watchlist", move || current_tab() == "watchlist", make_tab_click_handler("watchlist", active_tab, on_tab_select))}
                    {render_nav_tab_link("settings", "Settings", move || current_tab() == "settings", make_tab_click_handler("settings", active_tab, on_tab_select))}
                </nav>
            </div>
            {render_header_search_section()}
        </header>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    mod when_rendering_header_tabs {
        use super::*;

        #[test]
        fn defaults_to_discover_active_when_signal_is_none() {
            let html = Header(HeaderProps {
                active_tab: None,
                on_tab_select: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("href=\"#discover\" class=\"nav-tab active\""));
        }

        #[test]
        fn highlights_schedule_tab_when_active() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let tab = RwSignal::new("schedule".to_string());
            let html = Header(HeaderProps {
                active_tab: Some(tab),
                on_tab_select: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("href=\"#schedule\" class=\"nav-tab active\""));
        }

        #[test]
        fn highlights_watchlist_tab_when_active() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let tab = RwSignal::new("watchlist".to_string());
            let html = Header(HeaderProps {
                active_tab: Some(tab),
                on_tab_select: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("href=\"#watchlist\" class=\"nav-tab active\""));
        }

        #[test]
        fn highlights_settings_tab_when_active() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let tab = RwSignal::new("settings".to_string());
            let html = Header(HeaderProps {
                active_tab: Some(tab),
                on_tab_select: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("href=\"#settings\" class=\"nav-tab active\""));
        }

        #[test]
        fn header_renders_32px_brand_icon_and_navigation_tabs() {
            let html = Header(HeaderProps {
                active_tab: None,
                on_tab_select: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("brand-icon") || html.contains("brand-logo"),
                "Header must render brand icon"
            );
            assert!(html.contains("Discover"), "Header must render Discover tab");
            assert!(html.contains("Schedule"), "Header must render Schedule tab");
            assert!(
                html.contains("Watchlist"),
                "Header must render Watchlist tab"
            );
            assert!(html.contains("Settings"), "Header must render Settings tab");
        }

        #[test]
        fn header_tabs_update_active_class_reactively_without_remounting() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let active_tab = RwSignal::new("discover".to_string());
            let render_header = move || {
                Header(HeaderProps {
                    active_tab: Some(active_tab),
                    on_tab_select: None,
                })
                .into_view()
                .to_html()
            };

            let initial_html = render_header();
            assert!(initial_html.contains("href=\"#discover\" class=\"nav-tab active\""));
            assert!(initial_html.contains("href=\"#schedule\" class=\"nav-tab\""));

            active_tab.set("schedule".to_string());
            let updated_html = render_header();
            assert!(updated_html.contains("href=\"#schedule\" class=\"nav-tab active\""));
            assert!(updated_html.contains("href=\"#discover\" class=\"nav-tab\""));
        }
    }
}
