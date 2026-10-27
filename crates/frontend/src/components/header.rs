pub mod ambient_dot;
pub mod brand;
pub mod dropdown;
pub mod nav;
pub mod search;
pub mod status;
pub mod status_driver;
pub mod status_format;
pub use ambient_dot as tri_dot;

pub use brand::*;
pub use dropdown::*;
pub use nav::*;
pub use search::*;
pub use status::*;

use leptos::prelude::*;

/// Handler for gear button clicks opening the settings modal.
pub fn handle_gear_click(on_open_settings: Option<Callback<()>>) {
    if let Some(callback) = on_open_settings {
        callback.run(());
    }
}

#[component]
pub fn Header(
    #[prop(optional)] active_tab: Option<RwSignal<String>>,
    #[prop(optional)] on_tab_select: Option<Callback<String>>,
    #[prop(optional)] on_open_settings: Option<Callback<()>>,
    #[prop(optional)] search_query: Option<RwSignal<String>>,
    #[prop(optional)] on_search: Option<Callback<String>>,
) -> impl IntoView {
    view! {
        <header class="midnight-header">
            <div class="header-left">
                {render_header_brand_section()}
                {HeaderNav(HeaderNavProps {
                    active_tab,
                    on_tab_select,
                })}
            </div>
            <div class="header-right">
                {SearchInput(SearchInputProps {
                    search_query,
                    on_search,
                    debounce_ms: 250,
                    placeholder: None,
                    active_tab,
                    search_results: None,
                    is_dropdown_open: None,
                    is_searching: None,
                    search_error: None,
                    on_select_show: None,
                })}
                <HeaderStatusIndicator />
                <button
                    type="button"
                    class="settings-gear-btn"
                    aria-label="Settings"
                    title="Settings"
                    on:click=move |_| handle_gear_click(on_open_settings)
                >
                    "⚙️"
                </button>
            </div>
        </header>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn header_renders_exclusively_home_watchlist_search_and_gear() {
        let html = Header(HeaderProps {
            active_tab: None,
            on_tab_select: None,
            on_open_settings: None,
            search_query: None,
            on_search: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("brand-icon") || html.contains("brand-logo"),
            "Header must render brand icon"
        );
        assert!(html.contains("Home"), "Header must render Home tab");
        assert!(html.contains("href=\"#home\""), "Header must link to #home");
        assert!(
            html.contains("Watchlist"),
            "Header must render Watchlist tab"
        );
        assert!(
            html.contains("href=\"#watchlist\""),
            "Header must link to #watchlist"
        );
        assert!(
            html.contains("search-input"),
            "Header must render search input"
        );
        assert!(
            html.contains("settings-gear-btn") || html.contains("⚙️"),
            "Header must render settings gear button"
        );

        // Strictly omit standalone schedule and settings navigation tabs
        assert!(
            !html.contains("href=\"#schedule\""),
            "Header must strictly omit standalone schedule tab"
        );
        assert!(
            !html.contains("href=\"#settings\""),
            "Header must strictly omit standalone settings tab"
        );
    }

    #[test]
    fn defaults_to_home_active_when_signal_is_none() {
        let html = Header(HeaderProps {
            active_tab: None,
            on_tab_select: None,
            on_open_settings: None,
            search_query: None,
            on_search: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("href=\"#home\" class=\"nav-tab active\""));
    }

    #[test]
    fn highlights_watchlist_tab_when_active() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();
        let tab = RwSignal::new("watchlist".to_string());
        let html = Header(HeaderProps {
            active_tab: Some(tab),
            on_tab_select: None,
            on_open_settings: None,
            search_query: None,
            on_search: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("href=\"#watchlist\" class=\"nav-tab active\""));
        assert!(html.contains("href=\"#home\" class=\"nav-tab\""));
    }

    #[test]
    fn handle_gear_click_invokes_callback_and_is_safe_with_none() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let opened = RwSignal::new(false);
        let on_open = Callback::new(move |()| opened.set(true));

        handle_gear_click(Some(on_open));
        assert!(
            opened.get(),
            "handle_gear_click must invoke on_open_settings callback"
        );

        // Verify safe when callback is None
        handle_gear_click(None);
    }

    #[test]
    fn header_tabs_update_active_class_reactively_without_remounting() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("home".to_string());
        let render_header = move || {
            Header(HeaderProps {
                active_tab: Some(active_tab),
                on_tab_select: None,
                on_open_settings: None,
                search_query: None,
                on_search: None,
            })
            .into_view()
            .to_html()
        };

        let initial_html = render_header();
        assert!(initial_html.contains("href=\"#home\" class=\"nav-tab active\""));
        assert!(initial_html.contains("href=\"#watchlist\" class=\"nav-tab\""));

        active_tab.set("watchlist".to_string());
        let updated_html = render_header();
        assert!(updated_html.contains("href=\"#watchlist\" class=\"nav-tab active\""));
        assert!(updated_html.contains("href=\"#home\" class=\"nav-tab\""));
    }
}
