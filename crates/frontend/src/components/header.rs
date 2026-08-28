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
    if let Some(sig) = active_tab {
        sig.set(tab_name.to_string());
    }
    if let Some(cb) = on_tab_select {
        cb.run(tab_name.to_string());
    }
}

/// Simulated DOM click event targeting a navigation element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomTabClickEvent {
    pub selector: &'static str,
    pub tab_name: &'static str,
}

impl DomTabClickEvent {
    pub fn new(tab_name: &'static str) -> Self {
        let selector = match tab_name.to_lowercase().as_str() {
            "schedule" => "a[href=\"#schedule\"]",
            "watchlist" => "a[href=\"#watchlist\"]",
            "settings" => "a[href=\"#settings\"]",
            _ => "a[href=\"#discover\"]",
        };
        Self { selector, tab_name }
    }

    pub fn from_selector(selector: &'static str) -> Self {
        let tab_name = match selector {
            "a[href=\"#schedule\"]" | "#schedule" | "schedule" => "schedule",
            "a[href=\"#watchlist\"]" | "#watchlist" | "watchlist" => "watchlist",
            "a[href=\"#settings\"]" | "#settings" | "settings" => "settings",
            _ => "discover",
        };
        Self { selector, tab_name }
    }

    /// Dispatches this click event to the target element's click handler.
    pub fn dispatch(
        &self,
        active_tab: Option<RwSignal<String>>,
        on_tab_select: Option<Callback<String>>,
    ) {
        handle_tab_navigation(self.tab_name, active_tab, on_tab_select);
    }
}

/// Dispatches a simulated DOM click event on a header navigation tab element by selector or tab name.
pub fn dispatch_header_tab_dom_click(
    selector_or_tab: &'static str,
    active_tab: Option<RwSignal<String>>,
    on_tab_select: Option<Callback<String>>,
) {
    let event = DomTabClickEvent::from_selector(selector_or_tab);
    event.dispatch(active_tab, on_tab_select);
}

/// Dispatches a tab click event for the given tab name, simulating the on:click DOM event.
pub fn dispatch_header_tab_click(
    tab_name: &str,
    active_tab: Option<RwSignal<String>>,
    on_tab_select: Option<Callback<String>>,
) {
    handle_tab_navigation(tab_name, active_tab, on_tab_select);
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
            dispatch_header_tab_dom_click(tab_name, active_tab, on_tab_select);
        }
    };

    view! {
        <header class="midnight-header">
            <div class="header-left">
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

        #[test]
        fn dom_tab_click_event_dispatching_and_selectors() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let tab_sig = RwSignal::new("discover".to_string());
            let emitted = RwSignal::new(String::new());
            let cb = Callback::new(move |t: String| emitted.set(t));

            dispatch_header_tab_dom_click("a[href=\"#schedule\"]", Some(tab_sig), Some(cb));
            assert_eq!(tab_sig.get(), "schedule");
            assert_eq!(emitted.get(), "schedule");

            dispatch_header_tab_dom_click("a[href=\"#watchlist\"]", Some(tab_sig), Some(cb));
            assert_eq!(tab_sig.get(), "watchlist");
            assert_eq!(emitted.get(), "watchlist");

            dispatch_header_tab_dom_click("a[href=\"#settings\"]", Some(tab_sig), Some(cb));
            assert_eq!(tab_sig.get(), "settings");
            assert_eq!(emitted.get(), "settings");

            dispatch_header_tab_dom_click("a[href=\"#discover\"]", Some(tab_sig), Some(cb));
            assert_eq!(tab_sig.get(), "discover");
            assert_eq!(emitted.get(), "discover");

            let ev_sched = DomTabClickEvent::new("schedule");
            assert_eq!(ev_sched.selector, "a[href=\"#schedule\"]");
            assert_eq!(ev_sched.tab_name, "schedule");

            let ev_watch = DomTabClickEvent::from_selector("a[href=\"#watchlist\"]");
            assert_eq!(ev_watch.selector, "a[href=\"#watchlist\"]");
            assert_eq!(ev_watch.tab_name, "watchlist");
        }

        #[test]
        fn nav_tab_enum_variants_and_conversions() {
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

            assert_eq!(format!("{}", NavTab::Schedule), "schedule");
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
    }
}
