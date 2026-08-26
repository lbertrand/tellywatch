use leptos::prelude::*;

/// Pure handler for tab click navigation.
pub fn handle_tab_navigation(
    tab_name: &str,
    active_tab: Option<RwSignal<String>>,
    on_tab_select: Option<Callback<String>>,
) {
    if let Some(sig) = active_tab {
        sig.set(tab_name.to_string());
    }
    if let Some(cb) = on_tab_select {
        cb.run(tab_name.to_string());
    }
}

#[component]
pub fn Header(
    #[prop(optional)] active_tab: Option<RwSignal<String>>,
    #[prop(optional)] on_tab_select: Option<Callback<String>>,
) -> impl IntoView {
    let current_tab = move || {
        active_tab
            .map(|sig| sig.get().to_lowercase())
            .unwrap_or_else(|| "discover".to_string())
    };

    let make_tab_handler = move |tab_name: &'static str| {
        move |ev: leptos::web_sys::MouseEvent| {
            ev.prevent_default();
            handle_tab_navigation(tab_name, active_tab, on_tab_select);
        }
    };

    view! {
        <header class="midnight-header">
            <div class="header-left">
                <div class="brand-container">
                    <img src="/warpstream-logo.png" alt="WarpStream Logo" class="brand-logo" />
                    <div class="brand-text">
                        <div class="brand-title-wrap">
                            <span class="brand-accent">"WARP"</span>
                            <span class="brand-title">"STREAM"</span>
                        </div>
                        <span class="brand-tagline">"Local-first UK TV Tracker"</span>
                    </div>
                </div>
                <nav class="nav-tabs" aria-label="Main Navigation">
                    <a
                        href="#discover"
                        class="nav-tab"
                        class:active=move || current_tab() == "discover"
                        on:click=make_tab_handler("discover")
                    >
                        "Discover"
                    </a>
                    <a
                        href="#schedule"
                        class="nav-tab"
                        class:active=move || current_tab() == "schedule"
                        on:click=make_tab_handler("schedule")
                    >
                        "Schedule"
                    </a>
                    <a
                        href="#watchlist"
                        class="nav-tab"
                        class:active=move || current_tab() == "watchlist"
                        on:click=make_tab_handler("watchlist")
                    >
                        "Watchlist"
                    </a>
                    <a
                        href="#settings"
                        class="nav-tab"
                        class:active=move || current_tab() == "settings"
                        on:click=make_tab_handler("settings")
                    >
                        "Settings"
                    </a>
                </nav>
            </div>
            <div class="header-right">
                <div class="search-container">
                    <input
                        type="search"
                        class="search-input"
                        placeholder="Search UK TV shows, channels..."
                        aria-label="Search shows"
                    />
                </div>
            </div>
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
        fn handle_tab_navigation_updates_signal_and_invokes_callback() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let tab_sig = RwSignal::new("discover".to_string());
            let emitted = RwSignal::new(String::new());
            let cb = Callback::new(move |t: String| emitted.set(t));

            handle_tab_navigation("settings", Some(tab_sig), Some(cb));
            assert_eq!(tab_sig.get(), "settings");
            assert_eq!(emitted.get(), "settings");

            // Safe without optional params
            handle_tab_navigation("schedule", None, None);
        }
    }
}
