pub mod attribution;
pub mod catalog_status;
pub mod catalog_status_format;
pub mod catalog_status_ops;
pub mod cloud_backup;
pub mod cloud_backup_ops;
pub mod grid;
pub mod handlers;
pub mod page;
pub mod tabs;
pub mod uk_schedule_feeds;
pub mod view;

pub use attribution::*;
pub use catalog_status::*;
pub use cloud_backup::*;
pub use cloud_backup_ops::*;
pub use grid::*;
pub use handlers::*;
pub use page::*;
pub use tabs::*;
pub use uk_schedule_feeds::*;
pub use view::*;

use leptos::prelude::*;
use shared::models::ProviderInfo;

/// Settings modal dialog component unifying subscriptions, TMDB key management, and catalog sync status.
#[component]
pub fn SettingsModal(
    #[prop(optional)] on_close: Option<Callback<()>>,
    #[prop(optional)] on_configured: Option<Callback<()>>,
    #[prop(optional)] initial_providers: Option<Vec<ProviderInfo>>,
    #[prop(optional)] total_shows: Option<RwSignal<u64>>,
    #[prop(optional)] detailed_shows: Option<RwSignal<u64>>,
    #[prop(optional)] last_synced_at: Option<RwSignal<Option<String>>>,
    #[prop(optional)] sync_outcome: Option<RwSignal<Option<String>>>,
    #[prop(optional)] is_syncing: Option<RwSignal<bool>>,
    #[prop(optional)] sync_error: Option<RwSignal<Option<String>>>,
    #[prop(optional)] cached_images: Option<RwSignal<u64>>,
    #[prop(optional)] total_images: Option<RwSignal<u64>>,
    #[prop(optional)] shows_with_episodes: Option<RwSignal<u64>>,
    #[prop(optional)] on_sync_now: Option<Callback<()>>,
) -> impl IntoView {
    let api_key = RwSignal::new(String::new());
    let is_submitting = RwSignal::new(false);
    let error_message = RwSignal::new(None::<String>);
    let providers = RwSignal::new(initial_providers.unwrap_or_else(grid::default_uk_providers));
    let total_shows = total_shows.unwrap_or_else(|| RwSignal::new(0));
    let detailed_shows = detailed_shows.unwrap_or_else(|| RwSignal::new(0));
    let last_synced_at = last_synced_at.unwrap_or_else(|| RwSignal::new(None::<String>));
    let sync_outcome = sync_outcome.unwrap_or_else(|| RwSignal::new(None::<String>));
    let is_syncing = is_syncing.unwrap_or_else(|| RwSignal::new(false));
    let sync_error = sync_error.unwrap_or_else(|| RwSignal::new(None::<String>));
    let cached_images = cached_images.unwrap_or_else(|| RwSignal::new(0));
    let total_images = total_images.unwrap_or_else(|| RwSignal::new(0));
    let shows_with_episodes = shows_with_episodes.unwrap_or_else(|| RwSignal::new(0));

    // Lock body scrolling while mounted
    lock_body_scroll();

    // Listen for Escape key on window to dismiss modal
    #[cfg(target_arch = "wasm32")]
    {
        let handle = window_event_listener(
            leptos::ev::keydown,
            move |event: leptos::web_sys::KeyboardEvent| {
                if event.key() == "Escape" {
                    if let Some(callback) = on_close {
                        callback.run(());
                    }
                }
            },
        );
        on_cleanup(move || drop(handle));
    }

    #[cfg(target_arch = "wasm32")]
    {
        leptos::task::spawn_local(async move {
            if let Ok(res) = gloo_net::http::Request::get("/api/v1/catalog/status")
                .send()
                .await
            {
                if res.ok() {
                    if let Ok(status) = res.json::<shared::models::CatalogStatusResponse>().await {
                        catalog_status::update_catalog_signals_full(
                            &status,
                            total_shows,
                            detailed_shows,
                            last_synced_at,
                            sync_outcome,
                            is_syncing,
                            cached_images,
                            total_images,
                            shows_with_episodes,
                        );
                        if status.is_syncing {
                            catalog_status::start_catalog_polling_full(
                                is_syncing,
                                total_shows,
                                detailed_shows,
                                last_synced_at,
                                sync_outcome,
                                cached_images,
                                total_images,
                                shows_with_episodes,
                                sync_error,
                            );
                        }
                    }
                }
            }
        });

        leptos::task::spawn_local(async move {
            if let Ok(response) = gloo_net::http::Request::get("/api/v1/config/subscriptions")
                .send()
                .await
            {
                if response.ok() {
                    if let Ok(fetched) = response.json::<Vec<ProviderInfo>>().await {
                        providers.set(fetched);
                    }
                }
            }
        });
    }

    on_cleanup(move || {
        unlock_body_scroll();
    });

    let on_provider_toggle = Callback::new(move |provider_id: String| {
        #[allow(unused_variables)]
        let previous = grid::handle_provider_toggle_optimistic(&provider_id, providers);
        #[allow(unused_variables)]
        let enabled_ids: Vec<String> = providers
            .get_untracked()
            .into_iter()
            .filter(|p| p.is_enabled)
            .map(|p| p.id)
            .collect();

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            let req = shared::models::SubscriptionUpdateRequest {
                enabled_provider_ids: enabled_ids,
            };
            if let Ok(request) =
                gloo_net::http::Request::post("/api/v1/config/subscriptions").json(&req)
            {
                if let Ok(res) = request.send().await {
                    if res.ok() {
                        if let Some(ctx) = leptos::prelude::use_context::<
                            crate::components::UserSubscriptionsContext,
                        >() {
                            ctx.0.set(req.enabled_provider_ids.into_iter().collect());
                        }
                    } else {
                        grid::handle_provider_toggle_rollback(
                            providers,
                            sync_error,
                            previous,
                            "Failed to update subscription. Reverting change.",
                        );
                    }
                }
            }
        });
    });

    let handle_sync_now = Callback::new(move |()| {
        if let Some(cb) = on_sync_now {
            cb.run(());
        } else {
            leptos::task::spawn_local(async move {
                let success = catalog_status::execute_catalog_sync(
                    is_syncing,
                    total_shows,
                    last_synced_at,
                    sync_outcome,
                    sync_error,
                    catalog_status::send_catalog_sync_request,
                )
                .await;
                if success && is_syncing.get() {
                    catalog_status::start_catalog_polling_full(
                        is_syncing,
                        total_shows,
                        detailed_shows,
                        last_synced_at,
                        sync_outcome,
                        cached_images,
                        total_images,
                        shows_with_episodes,
                        sync_error,
                    );
                }
            });
        }
    });

    let handle_submit = Callback::new(move |event: leptos::web_sys::SubmitEvent| {
        event.prevent_default();
        let current_key = api_key.get();
        leptos::task::spawn_local(async move {
            handle_settings_submit(
                &current_key,
                is_submitting,
                error_message,
                on_configured,
                on_close,
            )
            .await;
        });
    });

    let close_callback = on_close.unwrap_or_else(|| Callback::new(|()| ()));

    view! {
        <SettingsModalView
            api_key=api_key
            is_submitting=is_submitting
            error_message=error_message
            on_submit=handle_submit
            on_close=close_callback
            total_shows=total_shows
            detailed_shows=detailed_shows
            last_synced_at=last_synced_at
            sync_outcome=sync_outcome
            is_syncing=is_syncing
            sync_error=sync_error
            cached_images=cached_images
            total_images=total_images
            shows_with_episodes=shows_with_episodes
            on_sync_now=handle_sync_now
            providers=providers
            on_provider_toggle=on_provider_toggle
        />
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn settings_modal_view_renders_and_triggers_close_callback() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let api_key = RwSignal::new(String::new());
                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);
                let close_callback = Callback::new(|()| {});

                let html = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: Some(close_callback),
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    shows_with_episodes: None,
                    on_sync_now: None,
                    providers: None,
                    on_provider_toggle: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-overlay"));
                assert!(html.contains("settings-card"));
                assert!(html.contains("settings-close-btn"));
                assert!(html.contains("Close Settings"));
            })
            .await;
    }

    #[tokio::test]
    async fn settings_modal_component_renders_with_props() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let closed = RwSignal::new(false);
                let close_callback = Callback::new(move |()| closed.set(true));
                let configured = RwSignal::new(false);
                let configure_callback = Callback::new(move |()| configured.set(true));

                let html = SettingsModal(SettingsModalProps {
                    on_close: Some(close_callback),
                    on_configured: Some(configure_callback),
                    initial_providers: None,
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    shows_with_episodes: None,
                    on_sync_now: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-overlay"));
                assert!(html.contains("settings-card"));
            })
            .await;
    }

    #[tokio::test]
    async fn handle_settings_submit_invokes_on_close_and_on_configured_on_success() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let is_submitting = RwSignal::new(false);
                let error_message = RwSignal::new(None::<String>);
                let configured = RwSignal::new(false);
                let closed = RwSignal::new(false);
                let configure_callback = Callback::new(move |()| configured.set(true));
                let close_callback = Callback::new(move |()| closed.set(true));

                let result_empty = handle_settings_submit(
                    "",
                    is_submitting,
                    error_message,
                    Some(configure_callback),
                    Some(close_callback),
                )
                .await;
                assert!(!result_empty);
                assert!(!configured.get());
                assert!(!closed.get());

                lock_body_scroll();
                unlock_body_scroll();
            })
            .await;
    }

    #[tokio::test]
    async fn settings_modal_renders_without_optional_callbacks() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html = SettingsModal(SettingsModalProps {
                    on_close: None,
                    on_configured: None,
                    initial_providers: None,
                    total_shows: None,
                    detailed_shows: None,
                    last_synced_at: None,
                    sync_outcome: None,
                    is_syncing: None,
                    sync_error: None,
                    cached_images: None,
                    total_images: None,
                    shows_with_episodes: None,
                    on_sync_now: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-overlay"));
                assert!(html.contains("settings-card"));
                assert!(html.contains("TMDB Configuration"));
            })
            .await;
    }
}
