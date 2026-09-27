use leptos::prelude::*;
use shared::models::ProviderInfo;

use super::logic::OnboardingStep;

/// Presentational view for the onboarding modal supporting 2-step setup sequence.
#[component]
pub fn OnboardingModalView(
    api_key: RwSignal<String>,
    is_submitting: RwSignal<bool>,
    error_message: RwSignal<Option<String>>,
    #[prop(optional)] step: Option<RwSignal<OnboardingStep>>,
    #[prop(optional)] providers: Option<RwSignal<Vec<ProviderInfo>>>,
    #[prop(optional)] on_submit: Option<Callback<leptos::web_sys::SubmitEvent>>,
    #[prop(optional)] on_next_step: Option<Callback<()>>,
    #[prop(optional)] on_prev_step: Option<Callback<()>>,
    #[prop(optional)] on_skip: Option<Callback<()>>,
    #[prop(optional)] on_provider_toggle: Option<Callback<String>>,
) -> impl IntoView {
    let current_step = move || step.map(|s| s.get()).unwrap_or(OnboardingStep::TmdbKey);

    view! {
        <div class="onboarding-overlay" role="dialog" aria-modal="true" aria-labelledby="onboarding-title">
            <div class="onboarding-card">
                {move || {
                    match current_step() {
                        OnboardingStep::Providers => {
                            let provider_list = providers
                                .map(|p| p.get())
                                .unwrap_or_else(crate::components::settings::default_uk_providers);

                            view! {
                                <div class="onboarding-step-providers">
                                    <div class="onboarding-header">
                                        <div class="onboarding-badge">"FIRST-RUN SETUP (STEP 1 OF 2)"</div>
                                        <h2 id="onboarding-title" class="onboarding-title">"Welcome to TellyWatch"</h2>
                                        <p class="onboarding-subtitle">
                                            "Select your active UK streaming and broadcast services to tailor your schedule."
                                        </p>
                                    </div>

                                    <div class="onboarding-providers-list provider-toggle-grid" aria-label="UK Streaming Providers">
                                        {provider_list.into_iter().map(|provider| {
                                            let id = provider.id.clone();
                                            let name = provider.name.clone();
                                            let is_free_to_air = provider.provider_type == "free_to_air";
                                            let is_enabled = provider.is_enabled;
                                            let toggle_id = id.clone();

                                            view! {
                                                <div class="provider-card" class:enabled=is_enabled>
                                                    <div class="provider-info-wrap">
                                                        <span class="provider-name">{name.clone()}</span>
                                                        <span
                                                            class="provider-badge"
                                                            class:badge-free=is_free_to_air
                                                            class:badge-sub=!is_free_to_air
                                                        >
                                                            {if is_free_to_air { "Free-to-Air" } else { "Subscription" }}
                                                        </span>
                                                    </div>
                                                    <div class="provider-toggle-wrap">
                                                        <button
                                                            type="button"
                                                            role="switch"
                                                            aria-checked=is_enabled.to_string()
                                                            aria-label=format!("Toggle {}", name)
                                                            class="provider-switch"
                                                            class:active=is_enabled
                                                            on:click=move |_| {
                                                                if let Some(cb) = on_provider_toggle {
                                                                    cb.run(toggle_id.clone());
                                                                }
                                                            }
                                                        >
                                                            <span class="switch-handle" />
                                                        </button>
                                                    </div>
                                                </div>
                                            }
                                        }).collect::<Vec<_>>() }
                                    </div>

                                    <div class="form-actions onboarding-step-actions">
                                        <button
                                            type="button"
                                            class="onboarding-btn onboarding-btn-primary btn-next-step"
                                            on:click=move |_| {
                                                if let Some(cb) = on_next_step {
                                                    cb.run(());
                                                }
                                            }
                                        >
                                            "Continue to TMDB Setup"
                                        </button>
                                    </div>
                                </div>
                            }.into_any()
                        }
                        OnboardingStep::TmdbKey => {
                            view! {
                                <div class="onboarding-step-tmdb">
                                    <div class="onboarding-header">
                                        <div class="onboarding-badge">"FIRST-RUN SETUP (STEP 2 OF 2)"</div>
                                        <h2 id="onboarding-title" class="onboarding-title">"Welcome to TellyWatch"</h2>
                                        <p class="onboarding-subtitle">
                                            "TellyWatch requires a free TMDB API key to search UK programmes, fetch cast details, and track broadcast schedules with rich metadata."
                                        </p>
                                    </div>

                                    <form
                                        class="onboarding-form"
                                        on:submit=move |event| {
                                            if let Some(handler) = on_submit {
                                                handler.run(event);
                                            }
                                        }
                                    >
                                        <div class="form-group">
                                            <label for="tmdb-api-key-input" class="form-label">
                                                "TMDB API Key"
                                            </label>
                                            <input
                                                id="tmdb-api-key-input"
                                                type="text"
                                                class="form-input onboarding-input"
                                                placeholder="Enter your TMDB API Key (v3 auth)..."
                                                autocomplete="off"
                                                disabled=move || is_submitting.get()
                                                prop:value=move || api_key.get()
                                                on:input=move |event| api_key.set(event_target_value(&event))
                                            />
                                            <span class="form-hint">
                                                "Don't have a key? "
                                                <a
                                                    href="https://www.themoviedb.org/settings/api"
                                                    target="_blank"
                                                    rel="noopener noreferrer"
                                                    class="form-link"
                                                >
                                                    "Get a free TMDB API key"
                                                </a>
                                                " (stored locally in ~/.tellywatch/tellywatch.toml)."
                                            </span>
                                        </div>

                                        <div
                                            class="onboarding-error"
                                            class:hidden=move || error_message.get().is_none()
                                            role="alert"
                                        >
                                            <span class="error-icon">"⚠️"</span>
                                            <span class="error-text">
                                                {move || error_message.get().unwrap_or_default()}
                                            </span>
                                        </div>

                                        <div class="form-actions onboarding-step-actions">
                                            {if step.is_some() {
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="onboarding-btn onboarding-btn-secondary btn-back-step"
                                                        disabled=move || is_submitting.get()
                                                        on:click=move |_| {
                                                            if let Some(cb) = on_prev_step {
                                                                cb.run(());
                                                            }
                                                        }
                                                    >
                                                        "Back to Providers"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="onboarding-btn onboarding-btn-secondary btn-skip-tmdb"
                                                        disabled=move || is_submitting.get()
                                                        on:click=move |_| {
                                                            if let Some(cb) = on_skip {
                                                                cb.run(());
                                                            }
                                                        }
                                                    >
                                                        "Skip for now"
                                                    </button>
                                                }.into_any()
                                            } else {
                                                view! { <span class="no-step-buttons" /> }.into_any()
                                            }}

                                            <button
                                                type="submit"
                                                class="onboarding-btn onboarding-btn-primary"
                                                disabled=move || is_submitting.get()
                                            >
                                                <span class="btn-text" class:hidden=move || is_submitting.get()>
                                                    "Save & Continue"
                                                </span>
                                                <span class="btn-loading-content" class:hidden=move || !is_submitting.get()>
                                                    <span class="spinner"></span>
                                                    "Validating & Saving..."
                                                </span>
                                            </button>
                                        </div>
                                    </form>
                                </div>
                            }.into_any()
                        }
                    }
                }}
            </div>
        </div>
    }
}
