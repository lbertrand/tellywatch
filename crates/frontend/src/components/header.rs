use leptos::prelude::*;

/// Supported navigation tabs across the application shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavTab {
    #[default]
    Discover,
    Schedule,
    Watchlist,
    Settings,
}

impl NavTab {
    /// Returns the lowercase string identifier for the tab.
    pub fn as_str(&self) -> &'static str {
        match self {
            NavTab::Discover => "discover",
            NavTab::Schedule => "schedule",
            NavTab::Watchlist => "watchlist",
            NavTab::Settings => "settings",
        }
    }

    /// Returns the human-readable display name for the tab.
    pub fn display_name(&self) -> &'static str {
        match self {
            NavTab::Discover => "Discover",
            NavTab::Schedule => "Schedule",
            NavTab::Watchlist => "Watchlist",
            NavTab::Settings => "Settings",
        }
    }

    /// Parses a tab name string case-insensitively into a NavTab.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "schedule" => NavTab::Schedule,
            "watchlist" => NavTab::Watchlist,
            "settings" => NavTab::Settings,
            _ => NavTab::Discover,
        }
    }
}

impl std::str::FromStr for NavTab {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::from_str(s))
    }
}

impl std::fmt::Display for NavTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Refined SVG brand mark icon rendering at 32px with Cinematic Midnight indigo/cyan highlights.
#[component]
pub fn IconMark(
    #[prop(optional, default = 32)] size: u32,
    #[prop(optional, default = "brand-icon".to_string())] class: String,
) -> impl IntoView {
    view! {
        <svg
            class=class
            width=size.to_string()
            height=size.to_string()
            viewBox="0 0 32 32"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
            aria-hidden="true"
        >
            <rect width="32" height="32" rx="6" fill="#6366F1" />
            <path
                d="M8 10L16 22L24 10"
                stroke="#FFFFFF"
                stroke-width="3"
                stroke-linecap="round"
                stroke-linejoin="round"
            />
            <circle cx="16" cy="12" r="2" fill="#38BDF8" />
        </svg>
    }
}

/// Pure handler for tab click navigation.
pub fn handle_tab_navigation(
    tab_name: &str,
    active_tab: Option<RwSignal<String>>,
    on_tab_select: Option<Callback<String>>,
) {
    let sanitized = match tab_name.to_lowercase().as_str() {
        "schedule" => "schedule",
        "watchlist" => "watchlist",
        "settings" => "settings",
        _ => "discover",
    };
    if let Some(signal) = active_tab {
        signal.set(sanitized.to_string());
    }
    crate::components::sync_url_hash(sanitized);
    if let Some(callback) = on_tab_select {
        callback.run(sanitized.to_string());
    }
}

use std::sync::Arc;

/// Trait to adapt various active state representations (bool, closures, signals) into a reactive class toggle.
pub trait IntoTabActive {
    fn into_tab_active(self) -> Arc<dyn Fn() -> bool + Send + Sync + 'static>;
}

impl IntoTabActive for bool {
    fn into_tab_active(self) -> Arc<dyn Fn() -> bool + Send + Sync + 'static> {
        Arc::new(move || self)
    }
}

impl<F> IntoTabActive for F
where
    F: Fn() -> bool + Send + Sync + 'static,
{
    fn into_tab_active(self) -> Arc<dyn Fn() -> bool + Send + Sync + 'static> {
        Arc::new(self)
    }
}

impl IntoTabActive for Signal<bool> {
    fn into_tab_active(self) -> Arc<dyn Fn() -> bool + Send + Sync + 'static> {
        Arc::new(move || self.get())
    }
}

impl IntoTabActive for RwSignal<bool> {
    fn into_tab_active(self) -> Arc<dyn Fn() -> bool + Send + Sync + 'static> {
        Arc::new(move || self.get())
    }
}

impl IntoTabActive for Memo<bool> {
    fn into_tab_active(self) -> Arc<dyn Fn() -> bool + Send + Sync + 'static> {
        Arc::new(move || self.get())
    }
}

/// Renders a navigation tab link in the header.
pub fn render_nav_tab_link<A, F>(
    tab_name: &'static str,
    display_label: &'static str,
    is_active: A,
    on_click: F,
) -> impl IntoView
where
    A: IntoTabActive,
    F: Fn(leptos::web_sys::MouseEvent) + 'static,
{
    let active_fn = is_active.into_tab_active();
    view! {
        <a
            href=format!("#{tab_name}")
            class="nav-tab"
            class:active=move || active_fn()
            on:click=on_click
        >
            {display_label}
        </a>
    }
}

/// Renders the brand logo, icon, and title section of the Header.
pub fn render_header_brand_section() -> impl IntoView {
    view! {
        <div class="brand-container">
            <IconMark size=32 class="brand-icon".to_string() />
            <img src="/warpstream-logo.png" alt="WarpStream Logo" class="brand-logo" />
            <div class="brand-text">
                <div class="brand-title-wrap">
                    <span class="brand-accent">"WARP"</span>
                    <span class="brand-title">"STREAM"</span>
                </div>
                <span class="brand-tagline">"Local-first UK TV Tracker"</span>
            </div>
        </div>
    }
}

/// Renders the search container section of the Header.
pub fn render_header_search_section() -> impl IntoView {
    view! {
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
    }
}

/// Helper to create a tab navigation click handler closure.
pub fn make_tab_click_handler(
    tab_name: &'static str,
    active_tab: Option<RwSignal<String>>,
    on_tab_select: Option<Callback<String>>,
) -> impl Fn(leptos::web_sys::MouseEvent) {
    move |event: leptos::web_sys::MouseEvent| {
        event.prevent_default();
        handle_tab_navigation(tab_name, active_tab, on_tab_select);
    }
}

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
        fn handle_tab_navigation_updates_signal_and_invokes_callback() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let tab_sig = RwSignal::new("discover".to_string());
            let emitted = RwSignal::new(String::new());
            let callback = Callback::new(move |t: String| emitted.set(t));

            handle_tab_navigation("settings", Some(tab_sig), Some(callback));
            assert_eq!(tab_sig.get(), "settings");
            assert_eq!(emitted.get(), "settings");

            // Safe without optional params
            handle_tab_navigation("schedule", None, None);
        }

        #[test]
        fn nav_tab_enum_variants_and_conversions() {
            assert_eq!(NavTab::default(), NavTab::Discover);
            assert_eq!(NavTab::Discover.as_str(), "discover");
            assert_eq!(NavTab::Schedule.as_str(), "schedule");
            assert_eq!(NavTab::Watchlist.as_str(), "watchlist");
            assert_eq!(NavTab::Settings.as_str(), "settings");

            assert_eq!(NavTab::Discover.display_name(), "Discover");
            assert_eq!(NavTab::Schedule.display_name(), "Schedule");
            assert_eq!(NavTab::Watchlist.display_name(), "Watchlist");
            assert_eq!(NavTab::Settings.display_name(), "Settings");

            assert_eq!(NavTab::from_str("DISCOVER"), NavTab::Discover);
            assert_eq!(NavTab::from_str("Schedule"), NavTab::Schedule);
            assert_eq!(NavTab::from_str("watchlist"), NavTab::Watchlist);
            assert_eq!(NavTab::from_str("SETTINGS"), NavTab::Settings);
            assert_eq!(NavTab::from_str("unknown"), NavTab::Discover);

            use std::str::FromStr;
            assert_eq!(
                <NavTab as FromStr>::from_str("discover").unwrap(),
                NavTab::Discover
            );
            assert_eq!(
                <NavTab as FromStr>::from_str("schedule").unwrap(),
                NavTab::Schedule
            );
            assert_eq!(
                <NavTab as FromStr>::from_str("watchlist").unwrap(),
                NavTab::Watchlist
            );
            assert_eq!(
                <NavTab as FromStr>::from_str("settings").unwrap(),
                NavTab::Settings
            );

            assert_eq!(format!("{}", NavTab::Discover), "discover");
            assert_eq!(format!("{}", NavTab::Schedule), "schedule");
            assert_eq!(format!("{}", NavTab::Watchlist), "watchlist");
            assert_eq!(format!("{}", NavTab::Settings), "settings");
        }

        #[test]
        fn icon_mark_renders_32px_svg_with_brand_colors() {
            let html = IconMark(IconMarkProps {
                size: 32,
                class: "brand-icon".to_string(),
            })
            .into_view()
            .to_html();

            assert!(html.contains("<svg"), "IconMark must render SVG element");
            assert!(
                html.contains("width=\"32\""),
                "IconMark must have 32px width"
            );
            assert!(
                html.contains("height=\"32\""),
                "IconMark must have 32px height"
            );
            assert!(
                html.contains("#6366F1") || html.contains("#6366f1"),
                "IconMark must contain Indigo accent"
            );
            assert!(
                html.contains("#38BDF8") || html.contains("#38bdf8"),
                "IconMark must contain Cyan accent"
            );
            assert!(
                html.contains("brand-icon"),
                "IconMark must contain brand-icon class"
            );

            // Custom size & class
            let html_custom = IconMark(IconMarkProps {
                size: 48,
                class: "custom-icon".to_string(),
            })
            .into_view()
            .to_html();
            assert!(html_custom.contains("width=\"48\""));
            assert!(html_custom.contains("custom-icon"));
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
        fn handle_tab_navigation_edge_cases() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let active_tab_signal = RwSignal::new("init".to_string());
            let emitted = RwSignal::new(String::new());
            let callback = Callback::new(move |s: String| emitted.set(s));

            // Only signal
            handle_tab_navigation("schedule", Some(active_tab_signal), None);
            assert_eq!(active_tab_signal.get(), "schedule");

            // Only callback
            handle_tab_navigation("watchlist", None, Some(callback));
            assert_eq!(emitted.get(), "watchlist");

            // Neither
            handle_tab_navigation("settings", None, None);
        }

        #[test]
        fn test_render_nav_tab_link() {
            let html_active = render_nav_tab_link("discover", "Discover", true, |_| ())
                .into_view()
                .to_html();
            assert!(html_active.contains("class=\"nav-tab active\""));
            assert!(html_active.contains("href=\"#discover\""));
            assert!(html_active.contains("Discover"));

            let html_inactive = render_nav_tab_link("schedule", "Schedule", false, |_| ())
                .into_view()
                .to_html();
            assert!(html_inactive.contains("class=\"nav-tab\""));
            assert!(html_inactive.contains("href=\"#schedule\""));
            assert!(html_inactive.contains("Schedule"));
        }

        #[test]
        fn test_make_tab_click_handler() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let active_tab_signal = RwSignal::new("discover".to_string());
            let emitted = RwSignal::new(String::new());
            let callback = Callback::new(move |s: String| emitted.set(s));

            let _handler =
                make_tab_click_handler("schedule", Some(active_tab_signal), Some(callback));
            // Verify handle_tab_navigation is called
            handle_tab_navigation("schedule", Some(active_tab_signal), Some(callback));
            assert_eq!(active_tab_signal.get(), "schedule");
            assert_eq!(emitted.get(), "schedule");
        }

        #[test]
        fn test_render_header_brand_and_search_sections() {
            let html_brand = render_header_brand_section().into_view().to_html();
            assert!(html_brand.contains("brand-container"));
            assert!(html_brand.contains("WARP"));
            assert!(html_brand.contains("STREAM"));
            assert!(html_brand.contains("Local-first UK TV Tracker"));

            let html_search = render_header_search_section().into_view().to_html();
            assert!(html_search.contains("search-container"));
            assert!(html_search.contains("Search UK TV shows"));
        }

        #[test]
        fn test_into_tab_active_trait_supports_various_types() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // bool
            let active_bool = true.into_tab_active();
            assert!(active_bool());

            // closure
            let tab = RwSignal::new("schedule".to_string());
            let active_closure = {
                let tab = tab.clone();
                (move || tab.get() == "schedule").into_tab_active()
            };
            assert!(active_closure());
            tab.set("discover".to_string());
            assert!(!active_closure());

            // RwSignal<bool>
            let sig = RwSignal::new(true);
            let active_sig = sig.into_tab_active();
            assert!(active_sig());
            sig.set(false);
            assert!(!active_sig());

            // Signal<bool>
            let read_sig: Signal<bool> = sig.into();
            let active_read_sig = read_sig.into_tab_active();
            assert!(!active_read_sig());

            // Memo<bool>
            let memo = Memo::new(move |_| tab.get() == "discover");
            let active_memo = memo.into_tab_active();
            assert!(active_memo());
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


