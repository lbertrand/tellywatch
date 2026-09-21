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
    match hash
        .trim_start_matches(['#', '/'])
        .trim()
        .to_lowercase()
        .as_str()
    {
        "schedule" => "schedule".to_string(),
        "watchlist" => "watchlist".to_string(),
        "settings" => "settings".to_string(),
        _ => "discover".to_string(),
    }
}

/// Synchronizes the browser URL location hash to `#{tab_name}`.
pub fn sync_url_hash(tab_name: &str) {
    let clean = tab_name
        .trim_start_matches(['#', '/'])
        .trim()
        .to_lowercase();
    let target = if clean.is_empty() {
        "discover".to_string()
    } else {
        clean
    };
    let new_hash = format!("#{target}");

    #[cfg(target_arch = "wasm32")]
    if let Some(window) = leptos::web_sys::window() {
        let _ = window.location().set_hash(&new_hash);
    }

    #[cfg(not(target_arch = "wasm32"))]
    SIMULATED_URL_HASH.with(|cell| *cell.borrow_mut() = new_hash);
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

/// Handles search query updates inside the App shell.
pub fn handle_app_search(
    query: String,
    search_query: RwSignal<String>,
    on_search: Option<Callback<String>>,
) {
    search_query.set(query.clone());
    if let Some(callback) = on_search {
        callback.run(query);
    }
}

/// Interactive test driver for simulating UI actions and DOM events on the App shell.
pub struct AppInteractiveDriver {
    pub is_configured: RwSignal<bool>,
    pub active_tab: RwSignal<String>,
    pub show_settings: RwSignal<bool>,
    pub search_query: RwSignal<String>,
    pub on_tab_select: Callback<String>,
    pub on_settings_close: Callback<()>,
    pub on_configured: Callback<()>,
    pub on_open_settings: Callback<()>,
    pub on_search: Callback<String>,
}

impl AppInteractiveDriver {
    pub fn new(initial_configured: bool, initial_show_settings: bool, initial_tab: &str) -> Self {
        let is_configured = RwSignal::new(initial_configured);
        let active_tab = RwSignal::new(initial_tab.to_string());
        let show_settings = RwSignal::new(initial_show_settings);
        let search_query = RwSignal::new(String::new());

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

        let on_search = Callback::new(move |query: String| {
            handle_app_search(query, search_query, None);
        });

        Self {
            is_configured,
            active_tab,
            show_settings,
            search_query,
            on_tab_select,
            on_settings_close,
            on_configured,
            on_open_settings,
            on_search,
        }
    }

    /// Dispatches a tab selection event or interactive trigger.
    pub fn select_tab(&self, tab_name: &str) {
        if matches!(
            tab_name.to_lowercase().as_str(),
            "gear" | "settings-gear-btn" | ".settings-gear-btn"
        ) {
            self.click_gear_button();
            return;
        }
        let tab = match tab_name.to_lowercase().as_str() {
            "schedule" | "a[href=\"#schedule\"]" | "#schedule" => "schedule",
            "watchlist" | "a[href=\"#watchlist\"]" | "#watchlist" => "watchlist",
            "settings" | "a[href=\"#settings\"]" | "#settings" => "settings",
            _ => "discover",
        };
        self.on_tab_select.run(tab.to_string());
    }

    /// Dispatches clicking the settings gear button to open the settings modal.
    pub fn click_gear_button(&self) {
        self.on_open_settings.run(());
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

    /// Dispatches a simulated search query to the driver.
    pub fn dispatch_search(&self, query: &str) {
        self.on_search.run(query.to_string());
    }

    /// Gets the current search query string.
    pub fn current_search_query(&self) -> String {
        self.search_query.get()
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
            search_query: Some(self.search_query),
            on_search: Some(self.on_search),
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
        view! { <OnboardingModal on_configured=on_configured /> }.into_any()
    } else if show_settings {
        view! { <SettingsModal on_close=on_settings_close on_configured=on_settings_configured /> }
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
    pub on_search: Callback<String>,
}

/// Constructs the reactive event callbacks used across the App shell.
pub fn create_app_callbacks(
    is_configured: RwSignal<bool>,
    active_tab: RwSignal<String>,
    show_settings: RwSignal<bool>,
) -> AppCallbacks {
    let search_query = RwSignal::new(String::new());
    create_app_callbacks_with_search(is_configured, active_tab, show_settings, search_query, None)
}

/// Constructs the reactive event callbacks with search query tracking used across the App shell.
pub fn create_app_callbacks_with_search(
    is_configured: RwSignal<bool>,
    active_tab: RwSignal<String>,
    show_settings: RwSignal<bool>,
    search_query: RwSignal<String>,
    external_on_search: Option<Callback<String>>,
) -> AppCallbacks {
    let on_configured = Callback::new(move |()| handle_app_configured(is_configured));
    let on_tab_select = Callback::new(move |tab: String| {
        handle_app_tab_select(tab, active_tab, show_settings);
    });
    let on_settings_close = Callback::new(move |()| {
        handle_app_settings_close(active_tab, show_settings);
    });
    let on_settings_configured = Callback::new(move |()| handle_app_configured(is_configured));
    let on_open_settings = Callback::new(move |()| show_settings.set(true));
    let on_search = Callback::new(move |query: String| {
        handle_app_search(query, search_query, external_on_search);
    });

    AppCallbacks {
        on_configured,
        on_tab_select,
        on_settings_close,
        on_settings_configured,
        on_open_settings,
        on_search,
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
    #[prop(optional)] search_query: Option<RwSignal<String>>,
    #[prop(optional)] on_search: Option<Callback<String>>,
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
    let search_query = search_query.unwrap_or_else(|| RwSignal::new(String::new()));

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

    let callbacks = create_app_callbacks_with_search(
        is_configured,
        active_tab,
        show_settings,
        search_query,
        on_search,
    );

    view! {
        <div class="app-shell">
            <Header
                active_tab=active_tab
                on_tab_select=callbacks.on_tab_select
                on_open_settings=callbacks.on_open_settings
                search_query=search_query
                on_search=callbacks.on_search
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
