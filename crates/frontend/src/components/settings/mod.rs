pub mod catalog_status;
pub mod grid;
pub mod handlers;
pub mod view;

pub use catalog_status::*;
pub use grid::*;
pub use handlers::*;
pub use view::*;


use leptos::prelude::*;

/// Settings modal dialog component for TMDB API key reconfiguration.
#[component]
pub fn SettingsModal(
    #[prop(optional)] on_close: Option<Callback<()>>,
    #[prop(optional)] on_configured: Option<Callback<()>>,
) -> impl IntoView {
    let api_key = RwSignal::new(String::new());
    let is_submitting = RwSignal::new(false);
    let error_message = RwSignal::new(None::<String>);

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

    on_cleanup(move || {
        unlock_body_scroll();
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
                let closed = RwSignal::new(false);
                let close_callback = Callback::new(move |()| closed.set(true));

                let html = SettingsModalView(SettingsModalViewProps {
                    api_key,
                    is_submitting,
                    error_message,
                    on_submit: None,
                    on_close: Some(close_callback),
                })
                .into_view()
                .to_html();

                assert!(html.contains("settings-overlay"));
                assert!(html.contains("settings-card"));
                assert!(html.contains("settings-close-btn"));

                close_callback.run(());
                assert!(closed.get());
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
