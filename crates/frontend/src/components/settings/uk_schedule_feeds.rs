use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct StreamingAvailabilityUiState {
    pub is_configured: bool,
    pub use_rapidapi: bool,
    pub last_synced_at: Option<String>,
    pub item_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct EpgUiConfigState {
    pub xmltv_epg_url: Option<String>,
    pub default_url: Option<String>,
    pub default_urls: Option<Vec<String>>,
    pub last_synced_at: Option<String>,
    pub programme_count: Option<u64>,
}

/// Settings card for configuring Movie of the Night Streaming Availability API (BYO free key)
/// and the multi-feed UK XMLTV EPG (Open-EPG + 7-day Freeview EPG).
#[component]
pub fn UkScheduleFeedsSection(
    #[prop(optional)] initial_sa: Option<StreamingAvailabilityUiState>,
    #[prop(optional)] initial_epg: Option<EpgUiConfigState>,
    #[prop(optional)] initial_feedback: Option<String>,
    #[prop(optional)] initial_error: Option<String>,
) -> impl IntoView {
    let sa_state = RwSignal::new(initial_sa.unwrap_or_default());
    let sa_key_input = RwSignal::new(String::new());
    let sa_use_rapidapi = RwSignal::new(sa_state.get_untracked().use_rapidapi);
    let sa_busy = RwSignal::new(false);

    let epg_init = initial_epg.unwrap_or_default();
    let epg_url_input = RwSignal::new(epg_init.xmltv_epg_url.clone().unwrap_or_default());
    let epg_default_hint = RwSignal::new(
        epg_init
            .default_urls
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(|v| v.join(", "))
            .or(epg_init.default_url.clone())
            .unwrap_or_else(|| {
                "https://www.open-epg.com/files/unitedkingdom.xml.gz, https://raw.githubusercontent.com/dp247/Freeview-EPG/master/epg.xml".to_string()
            }),
    );
    let epg_last_synced = RwSignal::new(epg_init.last_synced_at.clone());
    let epg_count = RwSignal::new(epg_init.programme_count.unwrap_or(0));
    let epg_busy = RwSignal::new(false);

    let feedback = RwSignal::new(initial_feedback);
    let error_msg = RwSignal::new(initial_error);

    #[cfg(target_arch = "wasm32")]
    {
        leptos::task::spawn_local(async move {
            if let Ok(resp) = gloo_net::http::Request::get("/api/v1/config/streaming-availability")
                .send()
                .await
            {
                if resp.ok() {
                    if let Ok(cfg) = resp.json::<StreamingAvailabilityUiState>().await {
                        sa_use_rapidapi.set(cfg.use_rapidapi);
                        sa_state.set(cfg);
                    }
                }
            }
            if let Ok(resp) = gloo_net::http::Request::get("/api/v1/config/epg")
                .send()
                .await
            {
                if resp.ok() {
                    if let Ok(cfg) = resp.json::<EpgUiConfigState>().await {
                        epg_url_input.set(cfg.xmltv_epg_url.unwrap_or_default());
                        if let Some(urls) = cfg.default_urls.filter(|v| !v.is_empty()) {
                            epg_default_hint.set(urls.join(", "));
                        } else if let Some(u) = cfg.default_url {
                            epg_default_hint.set(u);
                        }
                        epg_last_synced.set(cfg.last_synced_at);
                        if let Some(c) = cfg.programme_count {
                            epg_count.set(c);
                        }
                    }
                }
            }
        });
    }

    let on_save_sa = move |_| {
        let key = sa_key_input.get_untracked().trim().to_string();
        let rapid = sa_use_rapidapi.get_untracked();
        sa_busy.set(true);
        feedback.set(None);
        error_msg.set(None);

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            let payload = serde_json::json!({
                "api_key": if key.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(key) },
                "use_rapidapi": rapid,
            });
            match gloo_net::http::Request::post("/api/v1/config/streaming-availability")
                .json(&payload)
            {
                Ok(req) => match req.send().await {
                    Ok(resp) if resp.ok() => {
                        if let Ok(cfg) = resp.json::<StreamingAvailabilityUiState>().await {
                            sa_use_rapidapi.set(cfg.use_rapidapi);
                            sa_state.set(cfg);
                        }
                        sa_key_input.set(String::new());
                        feedback.set(Some("Streaming Availability settings saved.".to_string()));
                    }
                    Ok(resp) => {
                        error_msg.set(Some(format!(
                            "Failed to save Streaming Availability settings (HTTP {}).",
                            resp.status()
                        )));
                    }
                    Err(e) => {
                        error_msg.set(Some(format!("Failed to save settings: {e}")));
                    }
                },
                Err(e) => error_msg.set(Some(format!("Request error: {e}"))),
            }
            sa_busy.set(false);
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (key, rapid);
            sa_busy.set(false);
        }
    };

    let on_clear_sa = move |_| {
        sa_busy.set(true);
        feedback.set(None);
        error_msg.set(None);

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            let payload = serde_json::json!({ "clear_key": true });
            if let Ok(req) = gloo_net::http::Request::post("/api/v1/config/streaming-availability")
                .json(&payload)
            {
                match req.send().await {
                    Ok(resp) if resp.ok() => {
                        if let Ok(cfg) = resp.json::<StreamingAvailabilityUiState>().await {
                            sa_state.set(cfg);
                        }
                        sa_key_input.set(String::new());
                        feedback.set(Some("Streaming Availability API key cleared.".to_string()));
                    }
                    Ok(resp) => {
                        error_msg.set(Some(format!(
                            "Failed to clear key (HTTP {}).",
                            resp.status()
                        )));
                    }
                    Err(e) => error_msg.set(Some(format!("Failed to clear key: {e}"))),
                }
            }
            sa_busy.set(false);
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            sa_busy.set(false);
        }
    };

    let on_sync_sa = move |_| {
        sa_busy.set(true);
        feedback.set(None);
        error_msg.set(None);

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            match gloo_net::http::Request::post("/api/v1/schedule/streaming-availability/sync")
                .send()
                .await
            {
                Ok(resp) if resp.ok() => {
                    if let Ok(body) = resp.json::<serde_json::Value>().await {
                        let count = body["synced_items"].as_u64().unwrap_or(0);
                        feedback.set(Some(format!(
                            "Synced {count} upcoming UK streaming releases."
                        )));
                    }
                    if let Ok(cfg_resp) =
                        gloo_net::http::Request::get("/api/v1/config/streaming-availability")
                            .send()
                            .await
                    {
                        if cfg_resp.ok() {
                            if let Ok(cfg) = cfg_resp.json::<StreamingAvailabilityUiState>().await {
                                sa_state.set(cfg);
                            }
                        }
                    }
                }
                Ok(resp) => {
                    error_msg.set(Some(format!(
                        "Streaming Availability sync failed (HTTP {}).",
                        resp.status()
                    )));
                }
                Err(e) => error_msg.set(Some(format!("Streaming Availability sync failed: {e}"))),
            }
            sa_busy.set(false);
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            sa_busy.set(false);
        }
    };

    let on_save_epg = move |_| {
        let url_val = epg_url_input.get_untracked().trim().to_string();
        epg_busy.set(true);
        feedback.set(None);
        error_msg.set(None);

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            let payload = serde_json::json!({
                "xmltv_epg_url": if url_val.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(url_val) }
            });
            if let Ok(req) = gloo_net::http::Request::post("/api/v1/config/epg").json(&payload) {
                match req.send().await {
                    Ok(resp) if resp.ok() => {
                        feedback.set(Some("UK XMLTV EPG feed URLs saved.".to_string()));
                    }
                    Ok(resp) => {
                        error_msg.set(Some(format!(
                            "Failed to save EPG configuration (HTTP {}).",
                            resp.status()
                        )));
                    }
                    Err(e) => error_msg.set(Some(format!("Failed to save EPG config: {e}"))),
                }
            }
            epg_busy.set(false);
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = url_val;
            epg_busy.set(false);
        }
    };

    let on_sync_epg = move |_| {
        let url_val = epg_url_input.get_untracked().trim().to_string();
        epg_busy.set(true);
        feedback.set(None);
        error_msg.set(None);

        #[cfg(target_arch = "wasm32")]
        leptos::task::spawn_local(async move {
            let payload = serde_json::json!({
                "url": if url_val.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(url_val) }
            });
            if let Ok(req) =
                gloo_net::http::Request::post("/api/v1/schedule/epg/sync").json(&payload)
            {
                match req.send().await {
                    Ok(resp) if resp.ok() => {
                        if let Ok(body) = resp.json::<serde_json::Value>().await {
                            let count = body["synced_programmes"].as_u64().unwrap_or(0);
                            epg_count.set(count);
                            feedback.set(Some(format!("Synced {count} UK EPG programmes.")));
                        }
                    }
                    Ok(resp) => {
                        error_msg.set(Some(format!(
                            "UK EPG sync failed (HTTP {}).",
                            resp.status()
                        )));
                    }
                    Err(e) => error_msg.set(Some(format!("UK EPG sync failed: {e}"))),
                }
            }
            epg_busy.set(false);
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = url_val;
            epg_busy.set(false);
        }
    };

    let has_custom_epg = epg_init
        .xmltv_epg_url
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    view! {
        <div class="uk-schedule-feeds-section" aria-label="UK Schedule Feeds">
            <section class="settings-api-card" aria-label="Streaming Availability API">
                <div class="settings-card-header-row">
                    <div class="settings-section-header">
                        <h3 class="settings-section-title">"Streaming Availability API"</h3>
                        <p class="settings-section-subtitle">
                            "Optional Movie of the Night key for upcoming Disney+ UK, NOW & Netflix drops (free: 1,000 req/mo, 24h cached)."
                        </p>
                    </div>
                    {move || {
                        let st = sa_state.get();
                        if st.is_configured {
                            let meta = match st.last_synced_at {
                                Some(ts) => format!("Connected ({} items • {})", st.item_count, ts),
                                None => format!("Connected ({} items)", st.item_count),
                            };
                            view! { <span class="integration-status-badge status-connected">{meta}</span> }.into_any()
                        } else {
                            view! { <span class="integration-status-badge status-missing">"Optional — Not configured"</span> }.into_any()
                        }
                    }}
                </div>

                <div class="settings-inline-input-row">
                    <input
                        id="motn-api-key-input"
                        type="password"
                        class="form-input cloud-backup-input"
                        aria-label="Movie of the Night API Key"
                        placeholder="Enter Streaming Availability API Key (leave blank to keep existing)..."
                        autocomplete="off"
                        disabled=move || sa_busy.get()
                        prop:value=move || sa_key_input.get()
                        on:input=move |ev| sa_key_input.set(event_target_value(&ev))
                    />
                    <button
                        type="button"
                        class="cloud-backup-btn cloud-backup-btn-secondary"
                        disabled=move || sa_busy.get()
                        on:click=on_save_sa
                    >
                        "Save Key"
                    </button>
                    {move || sa_state.get().is_configured.then(|| view! {
                        <>
                            <button
                                type="button"
                                class="cloud-backup-btn cloud-backup-btn-primary"
                                disabled=move || sa_busy.get()
                                on:click=on_sync_sa
                            >
                                "Sync Now"
                            </button>
                            <button
                                type="button"
                                class="cloud-backup-btn cloud-backup-btn-danger"
                                disabled=move || sa_busy.get()
                                on:click=on_clear_sa
                            >
                                "Clear Key"
                            </button>
                        </>
                    })}
                </div>

                <div class="settings-card-inline-meta">
                    <label class="cloud-backup-checkbox-label">
                        <input
                            type="checkbox"
                            prop:checked=move || sa_use_rapidapi.get()
                            disabled=move || sa_busy.get()
                            on:change=move |_| sa_use_rapidapi.set(!sa_use_rapidapi.get_untracked())
                        />
                        <span>"Use RapidAPI endpoint"</span>
                    </label>
                    <span class="form-hint">
                        "Free key (no card) at "
                        <a
                            href="https://www.movieofthenight.com/about/api"
                            target="_blank"
                            rel="noopener noreferrer"
                            class="form-link"
                        >
                            "movieofthenight.com/about/api"
                        </a>
                    </span>
                </div>
            </section>

            <section class="settings-api-card" aria-label="UK TV Guide (XMLTV EPG)">
                <div class="settings-card-header-row">
                    <div class="settings-section-header">
                        <h3 class="settings-section-title">"UK TV Guide (XMLTV EPG)"</h3>
                        <p class="settings-section-subtitle">
                            {move || {
                                let cnt = epg_count.get();
                                match epg_last_synced.get() {
                                    Some(ts) if !ts.is_empty() => format!("Open-EPG + 7-day Freeview EPG • {cnt} programmes cached • Last synced: {ts}"),
                                    _ => format!("Open-EPG + 7-day Freeview EPG • {cnt} programmes cached"),
                                }
                            }}
                        </p>
                    </div>
                    <button
                        type="button"
                        class="cloud-backup-btn cloud-backup-btn-primary"
                        disabled=move || epg_busy.get()
                        on:click=on_sync_epg
                    >
                        "Sync EPG Now"
                    </button>
                </div>

                <details class="settings-disclosure" open=has_custom_epg>
                    <summary class="settings-disclosure-summary">
                        <span>"Custom feed URLs (optional)"</span>
                    </summary>
                    <div class="settings-disclosure-body">
                        <div class="settings-inline-input-row">
                            <input
                                id="xmltv-epg-url-input"
                                type="text"
                                class="form-input cloud-backup-input"
                                aria-label="UK Linear XMLTV EPG Feeds"
                                placeholder=move || epg_default_hint.get()
                                disabled=move || epg_busy.get()
                                prop:value=move || epg_url_input.get()
                                on:input=move |ev| epg_url_input.set(event_target_value(&ev))
                            />
                            <button
                                type="button"
                                class="cloud-backup-btn cloud-backup-btn-secondary"
                                disabled=move || epg_busy.get()
                                on:click=on_save_epg
                            >
                                "Save EPG URLs"
                            </button>
                        </div>
                    </div>
                </details>
            </section>

            {move || feedback.get().map(|msg| view! {
                <div class="cloud-backup-feedback" role="status">{msg}</div>
            })}

            {move || error_msg.get().map(|err| view! {
                <div class="cloud-backup-error" role="alert">{err}</div>
            })}
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renders_uk_schedule_feeds_section_states() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let html_connected = UkScheduleFeedsSection(UkScheduleFeedsSectionProps {
                    initial_sa: Some(StreamingAvailabilityUiState {
                        is_configured: true,
                        use_rapidapi: false,
                        last_synced_at: Some("2026-12-27T12:00:00Z".to_string()),
                        item_count: 18,
                    }),
                    initial_epg: Some(EpgUiConfigState {
                        xmltv_epg_url: None,
                        default_url: None,
                        default_urls: Some(vec![
                            "https://www.open-epg.com/files/unitedkingdom.xml.gz".to_string(),
                            "https://raw.githubusercontent.com/dp247/Freeview-EPG/master/epg.xml"
                                .to_string(),
                        ]),
                        last_synced_at: Some("2026-12-27T12:00:00Z".to_string()),
                        programme_count: Some(4500),
                    }),
                    initial_feedback: Some("Synced 18 upcoming UK streaming releases.".to_string()),
                    initial_error: None,
                })
                .into_view()
                .to_html();

                assert!(html_connected.contains("Streaming Availability API"));
                assert!(html_connected.contains("UK TV Guide (XMLTV EPG)"));
                assert!(html_connected.contains("Connected (18 items • 2026-12-27T12:00:00Z)"));
                assert!(html_connected.contains("4500 programmes"));
                assert!(html_connected.contains("Synced 18 upcoming UK streaming releases."));

                let html_unconfigured = UkScheduleFeedsSection(UkScheduleFeedsSectionProps {
                    initial_sa: Some(StreamingAvailabilityUiState::default()),
                    initial_epg: None,
                    initial_feedback: None,
                    initial_error: Some("API key invalid".to_string()),
                })
                .into_view()
                .to_html();

                assert!(html_unconfigured.contains("Optional — Not configured"));
                assert!(html_unconfigured.contains("API key invalid"));
            })
            .await;
    }
}
