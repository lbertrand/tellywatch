//! Electronic Programme Guide schedule view with reactive loading skeletons and on-demand fallback toasts.

use crate::components::skeleton::ScheduleSkeletonGrid;
use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::ScheduleItem;

/// Default warning message for TMDB partial rate limit fallbacks.
pub const DEFAULT_PARTIAL_SCHEDULE_WARNING: &str =
    "Partial Schedule: Streaming data temporarily unavailable";

/// Show card component for a single schedule drop, enforcing a strict 2:3 aspect ratio.
#[component]
pub fn ScheduleCard(item: ScheduleItem) -> impl IntoView {
    let has_poster = item.poster_url.is_some();
    let poster_url = item.poster_url.clone().unwrap_or_default();
    let show_title = item.show_title.clone();
    let episode_info = if item.season_number == 0 || item.episode_number == 0 {
        format!("Special • {}", item.episode_title)
    } else {
        format!(
            "S{} E{} • {}",
            item.season_number, item.episode_number, item.episode_title
        )
    };
    let deep_link = item.deep_link.clone();
    let provider_name = item.provider_name.clone();
    let provider_id = item.provider_id.clone();
    let is_free_to_air = item.is_free_to_air;
    let air_time = item.air_time.clone();

    let is_linear_channel = item.is_linear_channel();
    let badge_text = item.display_badge_name().to_string();
    let badge_class = if is_linear_channel {
        format!("channel-badge badge-{}", provider_id)
    } else {
        format!("provider-badge badge-{}", provider_id)
    };

    view! {
        <article
            class="schedule-card aspect-[2/3]"
            data-id=item.id.clone()
            data-provider=provider_id.clone()
        >
            <div class="poster-wrapper">
                {if has_poster {
                    view! {
                        <img
                            class="poster-image"
                            src=poster_url
                            alt=show_title.clone()
                            loading="lazy"
                            decoding="async"
                        />
                    }.into_any()
                } else {
                    view! {
                        <div class="poster-fallback">
                            <span class="fallback-title">{show_title.clone()}</span>
                        </div>
                    }.into_any()
                }}
                <div class="card-overlay">
                    <div class="card-badges">
                        <span class=badge_class>
                            {badge_text}
                        </span>
                        {if is_free_to_air {
                            view! {
                                <span class="free-to-air-badge">"Free-to-Air"</span>
                            }.into_any()
                        } else {
                            view! {
                                <span class="subscription-badge">"Subscription"</span>
                            }.into_any()
                        }}
                    </div>
                </div>
            </div>
            <div class="card-info">
                <div class="air-meta">
                    <span class="air-time">{air_time}</span>
                    <span class="air-date">{item.air_date.clone()}</span>
                </div>
                <h3 class="card-show-title">{show_title}</h3>
                <p class="card-episode-title">{episode_info}</p>
                {if let Some(link) = deep_link {
                    let link_label = if is_free_to_air {
                        format!("Watch on {provider_name}")
                    } else {
                        format!("Stream on {provider_name}")
                    };
                    view! {
                        <a
                            href=link
                            target="_blank"
                            rel="noopener noreferrer"
                            class="card-deep-link"
                        >
                            {link_label}
                        </a>
                    }.into_any()
                } else {
                    view! { <span class="no-link" /> }.into_any()
                }}
            </div>
        </article>
    }
}

/// Dismisses the schedule toast by setting its reactive visibility signal to false.
pub fn handle_toast_dismiss(is_visible: RwSignal<bool>) {
    is_visible.set(false);
}

/// Auto-dismissing toast notification alerting the user to partial schedule data.
#[component]
#[allow(unused_variables)]
pub fn ScheduleToast(
    is_visible: RwSignal<bool>,
    #[prop(optional)] message: Option<&'static str>,
    #[prop(optional)] auto_dismiss_ms: Option<u64>,
) -> impl IntoView {
    let msg = message.unwrap_or(DEFAULT_PARTIAL_SCHEDULE_WARNING);

    #[cfg(target_arch = "wasm32")]
    {
        let ms = auto_dismiss_ms.unwrap_or(5000);
        leptos::prelude::set_timeout(
            move || {
                handle_toast_dismiss(is_visible);
            },
            std::time::Duration::from_millis(ms),
        );
    }

    view! {
        {move || {
            if is_visible.get() {
                view! {
                    <div
                        class="schedule-toast warning-toast"
                        role="alert"
                        aria-live="polite"
                    >
                        <div class="toast-content">
                            <span class="toast-icon" aria-hidden="true">"⚠️"</span>
                            <span class="toast-message">{msg}</span>
                        </div>
                        <button
                            type="button"
                            class="toast-dismiss-btn"
                            aria-label="Dismiss notification"
                            on:click=move |_| handle_toast_dismiss(is_visible)
                        >
                            "✕"
                        </button>
                    </div>
                }.into_any()
            } else {
                view! { <span class="toast-hidden" /> }.into_any()
            }
        }}
    }
}

/// Renders a schedule card wrapped with a compact hover Ignore button.
fn render_schedule_card_with_ignore(
    item: ScheduleItem,
    ignored_keys: RwSignal<std::collections::HashSet<String>>,
) -> impl IntoView {
    let show_id = item.show_id.clone();
    let title = item.show_title.clone();
    let poster_url = item.poster_url.clone();
    let norm = shared::models::normalize_ignored_title(&title);
    let aria = format!("Ignore {}", title);

    view! {
        <div class="schedule-card-wrapper">
            <ScheduleCard item=item />
            <button
                type="button"
                class="schedule-ignore-btn"
                aria-label=aria
                title="Ignore show (hide from Home & Schedule)"
                on:click=move |ev: leptos::web_sys::MouseEvent| {
                    ev.stop_propagation();
                    let sid = show_id.clone();
                    let t = title.clone();
                    let p = poster_url.clone();
                    let n = norm.clone();
                    ignored_keys.update(|set| {
                        if let Some(ref s) = sid {
                            if !s.trim().is_empty() {
                                set.insert(s.trim().to_string());
                            }
                        }
                        if !n.is_empty() {
                            set.insert(n);
                        }
                    });
                    #[cfg(target_arch = "wasm32")]
                    leptos::task::spawn_local(async move {
                        let req_payload = shared::models::IgnoreShowRequest {
                            show_id: sid,
                            title: t,
                            poster_url: p,
                        };
                        if let Ok(req) = Request::post("/api/v1/ignored").json(&req_payload) {
                            let _ = req.send().await;
                        }
                    });
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let _ = (t, p);
                    }
                }
            >
                "⊘"
            </button>
        </div>
    }
}

fn is_schedule_item_ignored(
    item: &ScheduleItem,
    ignored_keys: &std::collections::HashSet<String>,
) -> bool {
    if ignored_keys.is_empty() {
        return false;
    }
    if let Some(ref sid) = item.show_id {
        if !sid.trim().is_empty() && ignored_keys.contains(sid.trim()) {
            return true;
        }
    }
    let norm = shared::models::normalize_ignored_title(&item.show_title);
    !norm.is_empty() && ignored_keys.contains(&norm)
}

/// Electronic Programme Guide schedule view for UK broadcast & streaming releases.
#[component]
pub fn ScheduleView(
    #[prop(optional)] initial_items: Option<Vec<ScheduleItem>>,
    #[prop(optional)] is_partial: Option<bool>,
    #[prop(optional)] show_toast: Option<RwSignal<bool>>,
) -> impl IntoView {
    let initial_partial = is_partial.unwrap_or(false);
    let show_toast_signal = show_toast.unwrap_or_else(|| RwSignal::new(initial_partial));
    let ignored_keys = RwSignal::new(std::collections::HashSet::<String>::new());

    if let Some(items) = initial_items {
        let stored_items = StoredValue::new(items);
        return view! {
            <main class="midnight-main schedule-container">
                <section class="schedule-hero">
                    <div class="schedule-hero-content">
                        <h1 class="hero-title">"UK TV Broadcast & Streaming Schedule"</h1>
                        <p class="hero-subtitle">
                            "Live electronic programme guide and daily release tracking across UK free-to-air networks and streaming platforms."
                        </p>
                    </div>
                    <ScheduleToast is_visible=show_toast_signal />
                    <div class="schedule-content">
                        {move || {
                            let keys = ignored_keys.get();
                            let visible: Vec<ScheduleItem> = stored_items
                                .get_value()
                                .into_iter()
                                .filter(|item| !is_schedule_item_ignored(item, &keys))
                                .collect();
                            if visible.is_empty() {
                                view! {
                                    <div class="schedule-empty-state">
                                        <p class="empty-title">"No Scheduled Drops Found"</p>
                                        <p class="empty-desc">
                                            "No upcoming releases match your current UK provider subscriptions. Check Settings to enable more channels."
                                        </p>
                                    </div>
                                }.into_any()
                            } else {
                                view! {
                                    <div class="schedule-grid" aria-label="UK TV Schedule Grid">
                                        {visible.into_iter().map(|item| {
                                            render_schedule_card_with_ignore(item, ignored_keys)
                                        }).collect_view()}
                                    </div>
                                }.into_any()
                            }
                        }}
                    </div>
                </section>
            </main>
        }.into_any();
    }

    let schedule_resource = LocalResource::new(move || async move {
        match Request::get("/api/v1/schedule").send().await {
            Ok(res) => {
                let status = res.status();
                let is_partial_res = status == 206
                    || res.headers().get("x-partial-schedule").is_some()
                    || res.headers().get("x-tmdb-rate-limited").is_some()
                    || res.headers().get("warning").is_some();

                if is_partial_res {
                    show_toast_signal.set(true);
                }

                if res.ok() || status == 206 {
                    res.json::<Vec<ScheduleItem>>().await.ok()
                } else {
                    None
                }
            }
            _ => None,
        }
    });

    view! {
        <main class="midnight-main schedule-container">
            <section class="schedule-hero">
                <div class="schedule-hero-content">
                    <h1 class="hero-title">"UK TV Broadcast & Streaming Schedule"</h1>
                    <p class="hero-subtitle">
                        "Live electronic programme guide and daily release tracking across UK free-to-air networks and streaming platforms."
                    </p>
                </div>
                <ScheduleToast is_visible=show_toast_signal />
                <div class="schedule-content">
                    <Suspense fallback=move || view! {
                        <ScheduleSkeletonGrid count=6 />
                    }>
                        {move || {
                            let keys = ignored_keys.get();
                            match schedule_resource.get().flatten() {
                                None => view! {
                                    <ScheduleSkeletonGrid count=6 />
                                }.into_any(),
                                Some(items) => {
                                    let visible: Vec<ScheduleItem> = items
                                        .into_iter()
                                        .filter(|item| !is_schedule_item_ignored(item, &keys))
                                        .collect();
                                    if visible.is_empty() {
                                        view! {
                                            <div class="schedule-empty-state">
                                                <p class="empty-title">"No Scheduled Drops Found"</p>
                                                <p class="empty-desc">
                                                    "No upcoming releases match your current UK provider subscriptions. Check Settings to enable more channels."
                                                </p>
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div class="schedule-grid" aria-label="UK TV Schedule Grid">
                                                {visible.into_iter().map(|item| {
                                                    render_schedule_card_with_ignore(item, ignored_keys)
                                                }).collect_view()}
                                            </div>
                                        }.into_any()
                                    }
                                }
                            }
                        }}
                    </Suspense>
                </div>
            </section>
        </main>
    }.into_any()
}

/// Interactive test driver for simulating UI actions and DOM events on ScheduleView.
pub struct ScheduleInteractiveDriver {
    pub items: RwSignal<Option<Vec<ScheduleItem>>>,
    pub is_partial: RwSignal<bool>,
    pub show_toast: RwSignal<bool>,
}

impl ScheduleInteractiveDriver {
    pub fn new(initial_items: Option<Vec<ScheduleItem>>, is_partial: bool) -> Self {
        let items = RwSignal::new(initial_items);
        let is_partial_signal = RwSignal::new(is_partial);
        let show_toast = RwSignal::new(is_partial);

        Self {
            items,
            is_partial: is_partial_signal,
            show_toast,
        }
    }

    /// Dispatches a manual toast dismissal event.
    pub fn dismiss_toast(&self) {
        self.show_toast.set(false);
    }

    /// Simulates receiving a partial response from backend.
    pub fn trigger_partial_response(&self, items: Vec<ScheduleItem>) {
        self.items.set(Some(items));
        self.is_partial.set(true);
        self.show_toast.set(true);
    }

    /// Renders the ScheduleView component bound to the reactive driver signals.
    pub fn render(&self) -> String {
        ScheduleView(ScheduleViewProps {
            initial_items: self.items.get(),
            is_partial: Some(self.is_partial.get()),
            show_toast: Some(self.show_toast),
        })
        .into_view()
        .to_html()
    }
}
