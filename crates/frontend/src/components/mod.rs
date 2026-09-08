pub mod header;
pub mod health_indicator;
pub mod main_container;
pub mod onboarding;
pub mod schedule;
pub mod settings;
pub mod skeleton;
pub mod sync_footer;

use gloo_net::http::Request;
use header::Header;
use leptos::prelude::*;
use main_container::MainContainer;
use onboarding::OnboardingModal;
use settings::SettingsModal;
use shared::models::ConfigResponse;
use sync_footer::SyncFooter;

#[cfg(not(target_arch = "wasm32"))]
std::thread_local! {
    static SIMULATED_URL_HASH: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Normalizes and parses a tab name identifier from a URL hash string.
/// Defaults to "discover" if absent, empty, or unknown.
pub fn parse_tab_from_hash(hash: &str) -> String {
    let cleaned = hash
        .trim_start_matches('#')
        .trim_start_matches('/')
        .trim()
        .to_lowercase();
    match cleaned.as_str() {
        "schedule" => "schedule".to_string(),
        "watchlist" => "watchlist".to_string(),
        "settings" => "settings".to_string(),
        "discover" => "discover".to_string(),
        _ => "discover".to_string(),
    }
}

/// Synchronizes the browser URL location hash to `#{tab_name}`.
pub fn sync_url_hash(tab_name: &str) {
    let clean = tab_name
        .trim_start_matches('#')
        .trim_start_matches('/')
        .trim()
        .to_lowercase();
    let target = if clean.is_empty() {
        "discover".to_string()
    } else {
        clean
    };
    let new_hash = format!("#{target}");

    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = leptos::web_sys::window() {
            let location = window.location();
            let _ = location.set_hash(&new_hash);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        SIMULATED_URL_HASH.with(|cell| {
            *cell.borrow_mut() = new_hash;
        });
    }
}

/// Retrieves the current URL hash from the browser window (or simulated state).
pub fn get_current_url_hash() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::web_sys::window()
            .and_then(|w| w.location().hash().ok())
            .map(|h| {
                h.trim_start_matches('#')
                    .trim_start_matches('/')
                    .trim()
                    .to_string()
            })
            .filter(|h| !h.is_empty())
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        SIMULATED_URL_HASH.with(|cell| {
            let val = cell.borrow().clone();
            let clean = val
                .trim_start_matches('#')
                .trim_start_matches('/')
                .trim()
                .to_string();
            if clean.is_empty() {
                None
            } else {
                Some(clean)
            }
        })
    }
}

/// Sets the simulated URL hash for native unit and integration testing.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_simulated_url_hash(hash: &str) {
    SIMULATED_URL_HASH.with(|cell| {
        let clean = hash
            .trim_start_matches('#')
            .trim_start_matches('/')
            .trim()
            .to_string();
        if clean.is_empty() {
            cell.borrow_mut().clear();
        } else {
            *cell.borrow_mut() = format!("#{clean}");
        }
    });
}

/// Pure handler for browser hashchange events, updating active tab and modal state.
pub fn handle_app_hash_change(
    hash: &str,
    active_tab: RwSignal<String>,
    _show_settings: RwSignal<bool>,
) {
    let tab = parse_tab_from_hash(hash);
    active_tab.set(tab);
}

/// Handles tab selection inside the main App shell.
pub fn handle_app_tab_select(
    tab: String,
    active_tab: RwSignal<String>,
    _show_settings: RwSignal<bool>,
) {
    let clean = tab
        .trim_start_matches('#')
        .trim_start_matches('/')
        .trim()
        .to_string();
    active_tab.set(clean.clone());
    sync_url_hash(&clean);
}

/// Handles closing the settings modal and resetting active tab if currently on settings.
pub fn handle_app_settings_close(_active_tab: RwSignal<String>, show_settings: RwSignal<bool>) {
    show_settings.set(false);
}

/// Handles configuration completion inside the App shell.
pub fn handle_app_configured(is_configured: RwSignal<bool>) {
    is_configured.set(true);
}

/// Interactive test driver for simulating UI actions and DOM events on the App shell.
pub struct AppInteractiveDriver {
    pub is_configured: RwSignal<bool>,
    pub active_tab: RwSignal<String>,
    pub show_settings: RwSignal<bool>,
    pub on_tab_select: Callback<String>,
    pub on_settings_close: Callback<()>,
    pub on_configured: Callback<()>,
    pub on_open_settings: Callback<()>,
}

impl AppInteractiveDriver {
    pub fn new(initial_configured: bool, initial_show_settings: bool, initial_tab: &str) -> Self {
        let is_configured = RwSignal::new(initial_configured);
        let active_tab = RwSignal::new(initial_tab.to_string());
        let show_settings = RwSignal::new(initial_show_settings);

        let on_tab_select = Callback::new(move |tab: String| {
            handle_app_tab_select(tab, active_tab, show_settings);
        });

        let on_settings_close = Callback::new(move |()| {
            handle_app_settings_close(active_tab, show_settings);
        });

        let on_configured = Callback::new(move |()| {
            handle_app_configured(is_configured);
        });

        let on_open_settings = Callback::new(move |()| {
            show_settings.set(true);
        });

        Self {
            is_configured,
            active_tab,
            show_settings,
            on_tab_select,
            on_settings_close,
            on_configured,
            on_open_settings,
        }
    }

    /// Dispatches a tab selection event.
    pub fn select_tab(&self, tab_name: &str) {
        let tab = match tab_name.to_lowercase().as_str() {
            "schedule" | "a[href=\"#schedule\"]" | "#schedule" => "schedule",
            "watchlist" | "a[href=\"#watchlist\"]" | "#watchlist" => "watchlist",
            "settings" | "a[href=\"#settings\"]" | "#settings" => "settings",
            _ => "discover",
        };
        self.on_tab_select.run(tab.to_string());
    }

    /// Dispatches a trigger to open the TMDB settings modal.
    pub fn trigger_update_tmdb_key(&self) {
        self.on_open_settings.run(());
    }

    /// Dispatches a close modal event from settings.
    pub fn dispatch_settings_close(&self) {
        self.on_settings_close.run(());
    }

    /// Dispatches a configuration complete event.
    pub fn dispatch_configured(&self) {
        self.on_configured.run(());
    }

    /// Dispatches a simulated hashchange event to the driver.
    pub fn dispatch_hash_change(&self, hash: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        set_simulated_url_hash(hash);
        handle_app_hash_change(hash, self.active_tab, self.show_settings);
    }

    /// Gets the current URL hash.
    pub fn current_url_hash(&self) -> Option<String> {
        get_current_url_hash()
    }

    /// Renders the App component view to HTML bound to the driver's reactive signals.
    pub fn render(&self) -> String {
        App(AppProps {
            initial_configured: None,
            initial_show_settings: None,
            initial_active_tab: None,
            active_tab: Some(self.active_tab),
            show_settings: Some(self.show_settings),
            is_configured: Some(self.is_configured),
        })
        .into_view()
        .to_html()
    }
}

/// Renders the active tab's view container with default actions.
pub fn render_app_tab_content(tab: &str) -> impl IntoView {
    render_app_tab_content_with_actions(tab, None, None)
}

/// Renders the active tab's view container with explicit reactive signals and callback actions.
pub fn render_app_tab_content_with_actions(
    tab: &str,
    is_configured: Option<Signal<bool>>,
    on_open_settings: Option<Callback<()>>,
) -> impl IntoView {
    match tab.to_lowercase().as_str() {
        "schedule" => view! {
            <schedule::ScheduleView />
        }.into_any(),
        "watchlist" => view! {
            <main class="midnight-main watchlist-container">
                <section class="watchlist-hero">
                    <div class="watchlist-hero-content">
                        <h1 class="hero-title">"Your Watchlist"</h1>
                        <p class="hero-subtitle">
                            "Tracked shows, upcoming season premieres, and customized broadcast alerts."
                        </p>
                    </div>
                    <div class="watchlist-content">
                        <div class="watchlist-empty-state">
                            <p class="empty-title">"No Shows in Watchlist"</p>
                            <p class="empty-desc">"Discover UK shows and add them to your watchlist to track upcoming episodes."</p>
                        </div>
                    </div>
                </section>
            </main>
        }.into_any(),
        "settings" => settings::SettingsView(settings::SettingsViewProps {
            initial_providers: None,
            initial_tmdb_configured: None,
            is_configured,
            on_update_tmdb_key: on_open_settings,
        })
        .into_any(),
        _ => view! {
            <MainContainer />
        }.into_any(),
    }
}

/// Renders either the onboarding modal, settings modal, or completed state marker.
pub fn render_app_modal(
    is_configured: bool,
    show_settings: bool,
    on_configured: Callback<()>,
    on_settings_close: Callback<()>,
    on_settings_configured: Callback<()>,
) -> impl IntoView {
    if !is_configured {
        view! {
            <OnboardingModal on_configured=on_configured />
        }
        .into_any()
    } else if show_settings {
        view! {
            <SettingsModal
                on_close=on_settings_close
                on_configured=on_settings_configured
            />
        }
        .into_any()
    } else {
        view! { <span class="onboarding-completed" /> }.into_any()
    }
}

/// Encapsulates event callback closures passed to child components in the App shell.
pub struct AppCallbacks {
    pub on_configured: Callback<()>,
    pub on_tab_select: Callback<String>,
    pub on_settings_close: Callback<()>,
    pub on_settings_configured: Callback<()>,
    pub on_open_settings: Callback<()>,
}

/// Constructs the reactive event callbacks used across the App shell.
pub fn create_app_callbacks(
    is_configured: RwSignal<bool>,
    active_tab: RwSignal<String>,
    show_settings: RwSignal<bool>,
) -> AppCallbacks {
    let on_configured = Callback::new(move |()| {
        handle_app_configured(is_configured);
    });

    let on_tab_select = Callback::new(move |tab: String| {
        handle_app_tab_select(tab, active_tab, show_settings);
    });

    let on_settings_close = Callback::new(move |()| {
        handle_app_settings_close(active_tab, show_settings);
    });

    let on_settings_configured = Callback::new(move |()| {
        handle_app_configured(is_configured);
    });

    let on_open_settings = Callback::new(move |()| {
        show_settings.set(true);
    });

    AppCallbacks {
        on_configured,
        on_tab_select,
        on_settings_close,
        on_settings_configured,
        on_open_settings,
    }
}

#[component]
pub fn App(
    #[prop(optional)] initial_configured: Option<bool>,
    #[prop(optional)] initial_show_settings: Option<bool>,
    #[prop(optional)] initial_active_tab: Option<String>,
    #[prop(optional)] active_tab: Option<RwSignal<String>>,
    #[prop(optional)] show_settings: Option<RwSignal<bool>>,
    #[prop(optional)] is_configured: Option<RwSignal<bool>>,
) -> impl IntoView {
    let is_configured =
        is_configured.unwrap_or_else(|| RwSignal::new(initial_configured.unwrap_or(false)));
    let resolved_initial_tab = initial_active_tab
        .or_else(get_current_url_hash)
        .map(|h| parse_tab_from_hash(&h))
        .unwrap_or_else(|| "discover".to_string());

    let active_tab = active_tab.unwrap_or_else(|| RwSignal::new(resolved_initial_tab));
    let show_settings =
        show_settings.unwrap_or_else(|| RwSignal::new(initial_show_settings.unwrap_or(false)));

    #[cfg(target_arch = "wasm32")]
    {
        let handle = window_event_listener(
            leptos::ev::hashchange,
            move |_event: leptos::web_sys::HashChangeEvent| {
                let current = get_current_url_hash().unwrap_or_default();
                handle_app_hash_change(&current, active_tab, show_settings);
            },
        );
        on_cleanup(move || drop(handle));
    }

    let config_resource = LocalResource::new(move || async move {
        match Request::get("/api/v1/config").send().await {
            Ok(response) if response.ok() => {
                let config_response =
                    response
                        .json::<ConfigResponse>()
                        .await
                        .unwrap_or(ConfigResponse {
                            is_configured: false,
                        });
                config_response.is_configured
            }
            _ => false,
        }
    });

    Effect::new(move |_| {
        if let Some(configured) = config_resource.get() {
            is_configured.set(configured);
        }
    });

    let callbacks = create_app_callbacks(is_configured, active_tab, show_settings);

    view! {
        <div class="app-shell">
            <Header
                active_tab=active_tab
                on_tab_select=callbacks.on_tab_select
            />
            {move || {
                render_app_tab_content_with_actions(
                    &active_tab.get(),
                    Some(is_configured.into()),
                    Some(callbacks.on_open_settings),
                )
            }}
            <SyncFooter />
            {move || {
                render_app_modal(
                    is_configured.get(),
                    show_settings.get(),
                    callbacks.on_configured,
                    callbacks.on_settings_close,
                    callbacks.on_settings_configured,
                )
            }}
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn test_handle_app_tab_select_and_settings() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let show_settings = RwSignal::new(false);

        handle_app_tab_select("schedule".to_string(), active_tab, show_settings);
        assert_eq!(active_tab.get(), "schedule");
        assert!(!show_settings.get());

        handle_app_tab_select("settings".to_string(), active_tab, show_settings);
        assert_eq!(active_tab.get(), "settings");
        assert!(!show_settings.get());

        show_settings.set(true);
        handle_app_settings_close(active_tab, show_settings);
        assert!(!show_settings.get());
        assert_eq!(active_tab.get(), "settings");
    }

    #[test]
    fn test_handle_app_configured_state() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let is_configured = RwSignal::new(false);
        handle_app_configured(is_configured);
        assert!(is_configured.get());
    }

    #[tokio::test]
    async fn test_app_interactive_driver_lifecycle() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver = AppInteractiveDriver::new(false, false, "discover");
                assert_eq!(driver.active_tab.get(), "discover");
                assert!(!driver.is_configured.get());

                driver.select_tab("schedule");
                assert_eq!(driver.active_tab.get(), "schedule");

                driver.select_tab("watchlist");
                assert_eq!(driver.active_tab.get(), "watchlist");

                driver.select_tab("settings");
                assert_eq!(driver.active_tab.get(), "settings");
                assert!(!driver.show_settings.get());

                driver.trigger_update_tmdb_key();
                assert!(driver.show_settings.get());

                driver.dispatch_settings_close();
                assert!(!driver.show_settings.get());
                assert_eq!(driver.active_tab.get(), "settings");

                driver.dispatch_configured();
                assert!(driver.is_configured.get());

                let rendered_html = driver.render();
                assert!(rendered_html.contains("app-shell"));
            })
            .await;
    }

    #[test]
    fn test_render_tab_content_and_modals() {
        let html_schedule = render_app_tab_content("schedule").into_view().to_html();
        assert!(html_schedule.contains("schedule-container"));
        assert!(
            html_schedule.contains("UK TV Broadcast &amp; Streaming Schedule")
                || html_schedule.contains("UK TV Broadcast & Streaming Schedule")
        );
        assert!(html_schedule.contains("schedule-content"));

        let html_watchlist = render_app_tab_content("watchlist").into_view().to_html();
        assert!(html_watchlist.contains("watchlist-container"));
        assert!(html_watchlist.contains("Your Watchlist"));
        assert!(html_watchlist.contains("No Shows in Watchlist"));

        let html_discover = render_app_tab_content("discover").into_view().to_html();
        assert!(html_discover.contains("welcome-hero"));

        let callback = Callback::new(|()| ());
        let html_unconfigured = render_app_modal(false, false, callback, callback, callback)
            .into_view()
            .to_html();
        assert!(html_unconfigured.contains("onboarding-overlay"));

        let html_settings = render_app_modal(true, true, callback, callback, callback)
            .into_view()
            .to_html();
        assert!(html_settings.contains("settings-overlay"));

        let html_done = render_app_modal(true, false, callback, callback, callback)
            .into_view()
            .to_html();
        assert!(html_done.contains("onboarding-completed"));
    }

    #[tokio::test]
    async fn test_app_component_renders_and_wires_callbacks() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_configured = RwSignal::new(true);
                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);

                let callbacks = create_app_callbacks(is_configured, active_tab, show_settings);
                callbacks.on_tab_select.run("schedule".to_string());
                assert_eq!(active_tab.get(), "schedule");

                callbacks.on_tab_select.run("settings".to_string());
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());

                callbacks.on_open_settings.run(());
                assert!(show_settings.get());

                callbacks.on_tab_select.run("schedule".to_string());
                assert_eq!(active_tab.get(), "schedule");

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("schedule".to_string()),
                    active_tab: Some(active_tab),
                    show_settings: Some(show_settings),
                    is_configured: Some(is_configured),
                })
                .into_view()
                .to_html();

                assert!(html.contains("schedule-container"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_app_component_renders_modal_and_tab_states() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html_unconfigured = App(AppProps {
                    initial_configured: None,
                    initial_show_settings: None,
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();
                assert!(html_unconfigured.contains("onboarding-overlay"));

                let html_settings = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(true),
                    initial_active_tab: Some("settings".to_string()),
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();
                assert!(html_settings.contains("settings-overlay"));

                let html_watchlist = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("watchlist".to_string()),
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();
                assert!(html_watchlist.contains("watchlist-container"));

                let html_schedule = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: Some("schedule".to_string()),
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();
                assert!(html_schedule.contains("schedule-container"));
            })
            .await;
    }

    #[tokio::test]
    async fn test_url_hash_synchronization_and_direct_navigation() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                // 1. Parsing variations
                assert_eq!(parse_tab_from_hash("#schedule"), "schedule");
                assert_eq!(parse_tab_from_hash("#/schedule"), "schedule");
                assert_eq!(parse_tab_from_hash("watchlist"), "watchlist");
                assert_eq!(parse_tab_from_hash("#settings"), "settings");
                assert_eq!(parse_tab_from_hash("#"), "discover");
                assert_eq!(parse_tab_from_hash(""), "discover");
                assert_eq!(parse_tab_from_hash("#unknown"), "discover");

                // 2. Synchronization on tab selection
                let active_tab = RwSignal::new("discover".to_string());
                let show_settings = RwSignal::new(false);

                handle_app_tab_select("schedule".to_string(), active_tab, show_settings);
                assert_eq!(active_tab.get(), "schedule");
                assert_eq!(get_current_url_hash(), Some("schedule".to_string()));

                handle_app_tab_select("watchlist".to_string(), active_tab, show_settings);
                assert_eq!(active_tab.get(), "watchlist");
                assert_eq!(get_current_url_hash(), Some("watchlist".to_string()));

                // 3. Settings tab selection does not open modal
                handle_app_tab_select("settings".to_string(), active_tab, show_settings);
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());
                assert_eq!(get_current_url_hash(), Some("settings".to_string()));

                show_settings.set(true);
                handle_app_settings_close(active_tab, show_settings);
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());

                // 4. hashchange event handling
                handle_app_hash_change("#schedule", active_tab, show_settings);
                assert_eq!(active_tab.get(), "schedule");
                assert!(!show_settings.get());

                handle_app_hash_change("#settings", active_tab, show_settings);
                assert_eq!(active_tab.get(), "settings");
                assert!(!show_settings.get());

                handle_app_hash_change("#discover", active_tab, show_settings);
                assert_eq!(active_tab.get(), "discover");
                assert!(!show_settings.get());

                // 5. Direct navigation on App mount
                set_simulated_url_hash("#schedule");
                let html_direct = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                })
                .into_view()
                .to_html();
                assert!(
                    html_direct.contains("schedule-container"),
                    "Direct navigation to #schedule must mount schedule-container"
                );
            })
            .await;
    }
}
