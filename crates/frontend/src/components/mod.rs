pub mod driver;
pub mod header;
pub mod health_indicator;
pub mod main_container;
pub mod onboarding;
pub mod router;
pub mod schedule;
pub mod settings;
pub mod skeleton;
pub mod sync_footer;

pub use driver::*;
pub use router::*;

use gloo_net::http::Request;
use header::Header;
use leptos::prelude::*;
use main_container::MainContainer;
use onboarding::OnboardingModal;
use settings::SettingsModal;
use shared::models::ConfigResponse;
use sync_footer::SyncFooter;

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
    if tab.starts_with("show/") || tab.starts_with("shows/") {
        let show_id = tab
            .trim_start_matches("shows/")
            .trim_start_matches("show/")
            .to_string();
        let show_id_badge = show_id.clone();
        return view! {
            <main class="midnight-main show-detail-container" data-show-id=show_id>
                <section class="show-hero">
                    <h1 class="show-title">"Show Details"</h1>
                    <span class="show-id-badge">{show_id_badge}</span>
                </section>
            </main>
        }
        .into_any();
    }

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

    sync_document_title("TellyWatch - Local-First TV Series Tracker");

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
