pub mod logic;
pub mod view;

pub use logic::*;
pub use view::*;

use leptos::prelude::*;
use shared::models::ProviderInfo;

/// 2-Step Onboarding modal component prompting user for active UK providers then TMDB API key.
#[component]
pub fn OnboardingModal(
    #[prop(optional)] on_configured: Option<Callback<()>>,
    #[prop(optional)] initial_step: Option<OnboardingStep>,
    #[prop(optional)] initial_providers: Option<Vec<ProviderInfo>>,
) -> impl IntoView {
    let step = RwSignal::new(initial_step.unwrap_or(OnboardingStep::Providers));
    let providers = RwSignal::new(
        initial_providers.unwrap_or_else(crate::components::settings::default_uk_providers),
    );
    let api_key = RwSignal::new(String::new());
    let is_submitting = RwSignal::new(false);
    let error_message = RwSignal::new(None::<String>);

    let on_next_step = Callback::new(move |()| {
        step.set(OnboardingStep::TmdbKey);
    });

    let on_prev_step = Callback::new(move |()| {
        step.set(OnboardingStep::Providers);
    });

    let on_provider_toggle = Callback::new(move |provider_id: String| {
        crate::components::settings::handle_provider_toggle_optimistic(&provider_id, providers);
    });

    let on_skip = Callback::new(move |()| {
        let current_providers = providers.get();
        let enabled_ids: Vec<String> = current_providers
            .into_iter()
            .filter(|p| p.is_enabled)
            .map(|p| p.id)
            .collect();

        leptos::task::spawn_local(async move {
            execute_skip_onboarding(
                is_submitting,
                error_message,
                enabled_ids,
                on_configured,
                send_subscriptions_request,
            )
            .await;
        });
    });

    let handle_submit = Callback::new(move |event: leptos::web_sys::SubmitEvent| {
        event.prevent_default();
        let current_key = api_key.get();
        let current_providers = providers.get();
        let enabled_ids: Vec<String> = current_providers
            .into_iter()
            .filter(|p| p.is_enabled)
            .map(|p| p.id)
            .collect();

        leptos::task::spawn_local(async move {
            execute_two_step_submission(
                &current_key,
                enabled_ids,
                is_submitting,
                error_message,
                on_configured,
                send_subscriptions_request,
                send_config_request,
            )
            .await;
        });
    });

    view! {
        <OnboardingModalView
            api_key=api_key
            is_submitting=is_submitting
            error_message=error_message
            step=step
            providers=providers
            on_submit=handle_submit
            on_next_step=on_next_step
            on_prev_step=on_prev_step
            on_skip=on_skip
            on_provider_toggle=on_provider_toggle
        />
    }
}
