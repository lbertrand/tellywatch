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
            Ok(resp) if resp.ok() => {
                let conf = resp
                    .json::<ConfigResponse>()
                    .await
                    .unwrap_or(ConfigResponse {
                        is_configured: false,
                    });
                conf.is_configured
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

    mod when_rendering_component_views {
        use super::*;

        #[test]
        fn renders_header_view_with_brand_and_tagline() {
            let html = header::Header(header::HeaderProps {
                active_tab: None,
                on_tab_select: None,
            })
            .into_view()
            .to_html();
            assert!(
                html.contains("midnight-header"),
                "Header must render midnight-header class"
            );
            assert!(
                html.contains("warpstream-logo.png"),
                "Header must render brand logo image"
            );
            assert!(
                html.contains("UK TV Tracker") || html.contains("UK TV"),
                "Header must render UK TV tracker tagline"
            );
            assert!(
                html.contains("Discover"),
                "Header must render Discover navigation tab"
            );
            assert!(
                html.contains("Schedule"),
                "Header must render Schedule navigation tab"
            );
            assert!(
                html.contains("Watchlist"),
                "Header must render Watchlist navigation tab"
            );
            assert!(
                html.contains("Settings"),
                "Header must render Settings navigation tab"
            );
            assert!(
                html.contains("search") || html.contains("Search"),
                "Header must render search input placeholder"
            );
        }

        #[test]
        fn renders_main_container_view_with_dashboard_hero() {
            let html = main_container::MainContainer().into_view().to_html();
            assert!(
                html.contains("midnight-main"),
                "MainContainer must render midnight-main class"
            );
            assert!(
                html.contains("welcome-hero") || html.contains("dashboard-hero"),
                "MainContainer must render welcome hero container"
            );
            assert!(
                html.contains("UK TV") || html.contains("WarpStream"),
                "MainContainer must render welcome hero heading"
            );
            assert!(
                html.contains("local-first") || html.contains("Local-first"),
                "MainContainer must render description describing local-first UK TV tracking"
            );
        }

        #[tokio::test]
        async fn renders_health_indicator_fallback_view() {
            let _ = any_spawner::Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let html = health_indicator::HealthIndicator().into_view().to_html();
            assert!(
                html.contains("health-indicator"),
                "HealthIndicator must render container div"
            );
            assert!(
                html.contains("badge-loading"),
                "HealthIndicator initial fallback must render loading badge"
            );
            assert!(
                html.contains("Checking health status..."),
                "HealthIndicator initial fallback must render loading text"
            );
        }

        #[tokio::test]
        async fn renders_sync_footer_view_with_health_indicator() {
            let _ = any_spawner::Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let html = sync_footer::SyncFooter().into_view().to_html();
            assert!(
                html.contains("midnight-footer"),
                "SyncFooter must render footer element"
            );
            assert!(
                html.contains("Sync Status:"),
                "SyncFooter must render label"
            );
            assert!(
                html.contains("health-indicator"),
                "SyncFooter must contain embedded HealthIndicator"
            );
        }

        #[tokio::test]
        async fn renders_app_view_with_all_subcomponents() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();
                    let html = App(AppProps {
                        initial_configured: None,
                        initial_show_settings: None,
                        initial_active_tab: None,
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                    })
                    .into_view()
                    .to_html();
                    assert!(
                        html.contains("app-shell"),
                        "App view must render app-shell wrapper"
                    );
                    assert!(
                        html.contains("midnight-header"),
                        "App view must render Header component"
                    );
                    assert!(
                        html.contains("midnight-main"),
                        "App view must render MainContainer component"
                    );
                    assert!(
                        html.contains("midnight-footer"),
                        "App view must render SyncFooter component"
                    );
                    assert!(
                        html.contains("onboarding-overlay"),
                        "App view must render OnboardingModal overlay when unconfigured"
                    );
                    assert!(
                        html.contains("onboarding-card"),
                        "App view must render OnboardingModal card when unconfigured"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn modal_blocks_dashboard_when_not_configured() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = App(AppProps {
                        initial_configured: Some(false),
                        initial_show_settings: None,
                        initial_active_tab: None,
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("onboarding-overlay"),
                        "Modal overlay must be present blocking dashboard"
                    );
                    assert!(
                        html.contains("onboarding-card"),
                        "Modal card must be present blocking dashboard"
                    );
                    assert!(
                        html.contains("FIRST-RUN SETUP"),
                        "Setup badge must be visible in modal"
                    );
                    assert!(
                        !html.contains("onboarding-completed"),
                        "Completed marker must not be present when unconfigured"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn modal_dismisses_and_displays_dashboard_when_configured() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = App(AppProps {
                        initial_configured: Some(true),
                        initial_show_settings: None,
                        initial_active_tab: None,
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        !html.contains("onboarding-overlay"),
                        "Modal overlay must be dismissed when configured"
                    );
                    assert!(
                        !html.contains("onboarding-card"),
                        "Modal card must not be present when configured"
                    );
                    assert!(
                        html.contains("onboarding-completed"),
                        "Completed marker must be rendered when configured"
                    );
                    assert!(
                        html.contains("midnight-main"),
                        "Dashboard container must be rendered"
                    );
                    assert!(
                        html.contains("welcome-hero") || html.contains("dashboard-hero"),
                        "Dashboard hero must be accessible"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn app_reactively_dismisses_modal_and_unlocks_dashboard_when_key_is_configured() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let is_configured = RwSignal::new(false);
                    let on_configured_cb = Callback::new(move |()| {
                        is_configured.set(true);
                    });

                    let render_shell = move || {
                        view! {
                            <div class="app-shell">
                                <Header />
                                <MainContainer />
                                <SyncFooter />
                                {move || {
                                    if !is_configured.get() {
                                        view! {
                                            <OnboardingModal on_configured=on_configured_cb />
                                        }.into_any()
                                    } else {
                                        view! { <span class="onboarding-completed" /> }.into_any()
                                    }
                                }}
                            </div>
                        }
                        .to_html()
                    };

                    let html_before = render_shell();
                    assert!(
                        html_before.contains("onboarding-overlay"),
                        "Modal overlay must be visible and blocking before configuration"
                    );
                    assert!(
                        html_before.contains("onboarding-card"),
                        "Modal card must be visible before configuration"
                    );
                    assert!(
                        !html_before.contains("onboarding-completed"),
                        "Onboarding must not be marked completed before configuration"
                    );

                    // Trigger configuration completion callback
                    on_configured_cb.run(());

                    assert!(is_configured.get(), "is_configured signal must become true");

                    let html_after = render_shell();
                    assert!(
                        !html_after.contains("onboarding-overlay"),
                        "Modal overlay must be dismissed after valid key configuration"
                    );
                    assert!(
                        !html_after.contains("onboarding-card"),
                        "Modal card must not be present after valid key configuration"
                    );
                    assert!(
                        html_after.contains("onboarding-completed"),
                        "Completed marker must be rendered after configuration"
                    );
                    assert!(
                        html_after.contains("midnight-main"),
                        "Main dashboard container must be accessible"
                    );
                    assert!(
                        html_after.contains("welcome-hero")
                            || html_after.contains("dashboard-hero"),
                        "Dashboard hero must be accessible to the user"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn app_modal_remains_open_when_not_configured() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = App(AppProps {
                        initial_configured: Some(false),
                        initial_show_settings: None,
                        initial_active_tab: None,
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("onboarding-overlay"),
                        "Modal overlay must remain visible when unconfigured"
                    );
                    assert!(
                        !html.contains("onboarding-completed"),
                        "Onboarding must not be completed when unconfigured"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn app_mounts_schedule_view_container_when_active_tab_is_schedule() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = App(AppProps {
                        initial_configured: Some(true),
                        initial_show_settings: Some(false),
                        initial_active_tab: Some("schedule".to_string()),
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("schedule-container"),
                        "App must mount schedule-container when active_tab is schedule"
                    );
                    assert!(
                        html.contains("Schedule"),
                        "App must display Schedule view content"
                    );
                    assert!(
                        !html.contains("welcome-hero"),
                        "Welcome hero must not be rendered when on schedule tab"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn app_mounts_watchlist_view_container_when_active_tab_is_watchlist() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = App(AppProps {
                        initial_configured: Some(true),
                        initial_show_settings: Some(false),
                        initial_active_tab: Some("watchlist".to_string()),
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("watchlist-container"),
                        "App must mount watchlist-container when active_tab is watchlist"
                    );
                    assert!(
                        html.contains("Watchlist"),
                        "App must display Watchlist view content"
                    );
                    assert!(
                        !html.contains("welcome-hero"),
                        "Welcome hero must not be rendered when on watchlist tab"
                    );
                })
                .await;
        }

        #[test]
        fn test_render_app_tab_content_all_variants() {
            let html_schedule = render_app_tab_content("schedule").into_view().to_html();
            assert!(html_schedule.contains("schedule-container"));

            let html_watchlist = render_app_tab_content("watchlist").into_view().to_html();
            assert!(html_watchlist.contains("watchlist-container"));

            let html_discover = render_app_tab_content("discover").into_view().to_html();
            assert!(html_discover.contains("welcome-hero"));

            let html_unknown = render_app_tab_content("unknown").into_view().to_html();
            assert!(html_unknown.contains("welcome-hero"));
        }

        #[tokio::test]
        async fn test_render_app_modal_all_variants() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let on_configured = Callback::new(|()| ());
                    let on_close = Callback::new(|()| ());
                    let on_settings_configured = Callback::new(|()| ());

                    let html_unconfigured = render_app_modal(
                        false,
                        false,
                        on_configured,
                        on_close,
                        on_settings_configured,
                    )
                    .into_view()
                    .to_html();
                    assert!(html_unconfigured.contains("onboarding-overlay"));

                    let html_settings = render_app_modal(
                        true,
                        true,
                        on_configured,
                        on_close,
                        on_settings_configured,
                    )
                    .into_view()
                    .to_html();
                    assert!(html_settings.contains("settings-overlay"));

                    let html_completed = render_app_modal(
                        true,
                        false,
                        on_configured,
                        on_close,
                        on_settings_configured,
                    )
                    .into_view()
                    .to_html();
                    assert!(html_completed.contains("onboarding-completed"));
                })
                .await;
        }

        #[tokio::test]
        async fn test_create_app_callbacks_all_invocations() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let is_configured = RwSignal::new(false);
                    let active_tab = RwSignal::new("discover".to_string());
                    let show_settings = RwSignal::new(false);

                    let cbs = create_app_callbacks(is_configured, active_tab, show_settings);
                    cbs.on_configured.run(());
                    assert!(is_configured.get());

                    cbs.on_tab_select.run("schedule".to_string());
                    assert_eq!(active_tab.get(), "schedule");

                    cbs.on_settings_close.run(());
                    assert!(!show_settings.get());

                    cbs.on_settings_configured.run(());
                    assert!(is_configured.get());
                })
                .await;
        }
    }
}
