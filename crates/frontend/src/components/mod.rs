pub mod card;
pub mod driver;
pub mod header;
pub mod onboarding;
pub mod router;
pub mod schedule;
pub mod settings;
pub mod skeleton;
pub mod watchlist;

pub use card::*;
pub use driver::*;
pub use router::*;
pub use watchlist::*;

/// Context providing the active tab signal to descendant components throughout the App shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveTabContext(pub RwSignal<String>);

/// Context providing the shared dashboard state signal to descendant components throughout the App shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DashboardStateContext(pub RwSignal<crate::pages::home::DashboardState>);

/// Context providing the set of enabled UK provider subscription IDs throughout the App shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserSubscriptionsContext(pub RwSignal<std::collections::HashSet<String>>);

/// Context providing the set of show IDs and normalized titles in the user's watchlist throughout the App shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchlistContext(pub RwSignal<std::collections::HashSet<String>>);

use gloo_net::http::Request;
use header::Header;
use leptos::prelude::*;
use onboarding::OnboardingModal;
use settings::SettingsModal;
use shared::models::ConfigResponse;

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
    render_app_tab_content_with_nav(tab, is_configured, on_open_settings, None)
}

/// Renders the active tab's view container with navigation tracking signal.
pub fn render_app_tab_content_with_nav(
    tab: &str,
    is_configured: Option<Signal<bool>>,
    on_open_settings: Option<Callback<()>>,
    active_tab: Option<RwSignal<String>>,
) -> impl IntoView {
    if tab.starts_with("show/") || tab.starts_with("shows/") {
        let show_id = tab
            .trim_start_matches("shows/")
            .trim_start_matches("show/")
            .to_string();
        return view! {
            <crate::pages::show_detail::ShowDetailPage show_id=show_id />
        }
        .into_any();
    }

    match tab.to_lowercase().as_str() {
        "home" | "" | "/" => {
            if let Some(tab_sig) = active_tab {
                view! {
                    <crate::pages::HomeView active_tab=tab_sig />
                }
                .into_any()
            } else {
                view! {
                    <crate::pages::HomeView />
                }
                .into_any()
            }
        }
        "watchlist" => view! {
            <watchlist::WatchlistView />
        }
        .into_any(),
        "settings" => settings::SettingsView(settings::SettingsViewProps {
            initial_providers: None,
            initial_tmdb_configured: None,
            is_configured,
            on_update_tmdb_key: on_open_settings,
        })
        .into_any(),
        "schedule" => view! {
            <schedule::ScheduleView />
        }
        .into_any(),
        _ => {
            if let Some(tab_sig) = active_tab {
                view! {
                    <crate::pages::HomeView active_tab=tab_sig />
                }
                .into_any()
            } else {
                view! {
                    <crate::pages::HomeView />
                }
                .into_any()
            }
        }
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
        .unwrap_or_else(|| "home".to_string());

    let active_tab = active_tab.unwrap_or_else(|| RwSignal::new(resolved_initial_tab));
    provide_context(ActiveTabContext(active_tab));
    let dashboard_state = RwSignal::new(crate::pages::home::DashboardState::Loading);
    provide_context(DashboardStateContext(dashboard_state));
    let user_subscriptions = RwSignal::new(std::collections::HashSet::<String>::new());
    provide_context(UserSubscriptionsContext(user_subscriptions));
    let watchlist_set = RwSignal::new(std::collections::HashSet::<String>::new());
    provide_context(WatchlistContext(watchlist_set));
    let show_settings =
        show_settings.unwrap_or_else(|| RwSignal::new(initial_show_settings.unwrap_or(false)));
    let search_query = search_query.unwrap_or_else(|| RwSignal::new(String::new()));

    sync_document_title("TellyWatch - Local-First TV Series Tracker");

    #[cfg(target_arch = "wasm32")]
    {
        leptos::task::spawn_local(async move {
            if let Ok(resp) = Request::get("/api/v1/config/subscriptions").send().await {
                if let Ok(providers) = resp.json::<Vec<shared::models::ProviderInfo>>().await {
                    let enabled: std::collections::HashSet<String> = providers
                        .into_iter()
                        .filter(|p| p.is_enabled)
                        .map(|p| p.id)
                        .collect();
                    user_subscriptions.set(enabled);
                }
            }
        });

        leptos::task::spawn_local(async move {
            if let Ok(resp) = Request::get("/api/v1/watchlist").send().await {
                if let Ok(entries) = resp.json::<Vec<shared::models::WatchlistEntry>>().await {
                    let mut ids = std::collections::HashSet::new();
                    for entry in entries {
                        ids.insert(entry.show_id);
                        let title_trimmed = entry.title.trim().to_lowercase();
                        if !title_trimmed.is_empty() {
                            ids.insert(title_trimmed);
                        }
                    }
                    watchlist_set.set(ids);
                }
            }
        });
    }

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
                render_app_tab_content_with_nav(
                    &active_tab.get(),
                    Some(is_configured.into()),
                    Some(callbacks.on_open_settings),
                    Some(active_tab),
                )
            }}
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
