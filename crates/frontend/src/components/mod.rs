pub mod header;
pub mod health_indicator;
pub mod main_container;
pub mod onboarding;
pub mod settings;
pub mod sync_footer;

use gloo_net::http::Request;
use header::Header;
use leptos::prelude::*;
use main_container::MainContainer;
use onboarding::OnboardingModal;
use settings::SettingsModal;
use shared::models::ConfigResponse;
use sync_footer::SyncFooter;

/// Handles tab selection inside the main App shell.
pub fn handle_app_tab_select(
    tab: String,
    active_tab: RwSignal<String>,
    show_settings: RwSignal<bool>,
) {
    active_tab.set(tab.clone());
    if tab.to_lowercase() == "settings" {
        show_settings.set(true);
    }
}

/// Handles closing the settings modal and resetting active tab if currently on settings.
pub fn handle_app_settings_close(active_tab: RwSignal<String>, show_settings: RwSignal<bool>) {
    show_settings.set(false);
    if active_tab.get().to_lowercase() == "settings" {
        active_tab.set("discover".to_string());
    }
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

        Self {
            is_configured,
            active_tab,
            show_settings,
            on_tab_select,
            on_settings_close,
            on_configured,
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

    /// Dispatches a close modal event from settings.
    pub fn dispatch_settings_close(&self) {
        self.on_settings_close.run(());
    }

    /// Dispatches a configuration complete event.
    pub fn dispatch_configured(&self) {
        self.on_configured.run(());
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

/// Renders the active tab's view container.
pub fn render_app_tab_content(tab: &str) -> impl IntoView {
    match tab.to_lowercase().as_str() {
        "schedule" => view! {
            <main class="midnight-main schedule-container">
                <section class="schedule-hero">
                    <div class="schedule-hero-content">
                        <h1 class="hero-title">"UK TV Broadcast & Streaming Schedule"</h1>
                        <p class="hero-subtitle">
                            "Live electronic programme guide and daily release tracking across UK free-to-air networks and streaming platforms."
                        </p>
                    </div>
                    <div class="schedule-content">
                        <div class="schedule-grid" aria-label="UK TV Schedule Grid">
                            <div class="schedule-empty-state">
                                <p class="empty-title">"Schedule Aggregation Active"</p>
                                <p class="empty-desc">"Aggregating UK broadcast schedules..."</p>
                            </div>
                        </div>
                    </div>
                </section>
            </main>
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
        "settings" => view! {
            <settings::SettingsView />
        }.into_any(),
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

    AppCallbacks {
        on_configured,
        on_tab_select,
        on_settings_close,
        on_settings_configured,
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
    let active_tab = active_tab.unwrap_or_else(|| {
        RwSignal::new(initial_active_tab.unwrap_or_else(|| "discover".to_string()))
    });
    let show_settings =
        show_settings.unwrap_or_else(|| RwSignal::new(initial_show_settings.unwrap_or(false)));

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
            {move || render_app_tab_content(&active_tab.get())}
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
        assert!(show_settings.get());

        handle_app_settings_close(active_tab, show_settings);
        assert!(!show_settings.get());
        assert_eq!(active_tab.get(), "discover");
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
                assert!(driver.show_settings.get());

                driver.dispatch_settings_close();
                assert!(!driver.show_settings.get());
                assert_eq!(driver.active_tab.get(), "discover");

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
        assert!(html_schedule.contains("Schedule Aggregation Active"));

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

                callbacks.on_settings_close.run(());
                assert!(!show_settings.get());

                callbacks.on_settings_configured.run(());
                assert!(is_configured.get());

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
}
