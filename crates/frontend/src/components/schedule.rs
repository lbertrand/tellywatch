use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::ScheduleItem;

/// Show card component for a single schedule drop, enforcing a strict 2:3 aspect ratio.
#[component]
pub fn ScheduleCard(item: ScheduleItem) -> impl IntoView {
    let has_poster = item.poster_url.is_some();
    let poster_url = item.poster_url.clone().unwrap_or_default();
    let show_title = item.show_title.clone();
    let episode_info = format!(
        "S{} E{} • {}",
        item.season_number, item.episode_number, item.episode_title
    );
    let deep_link = item.deep_link.clone();
    let provider_name = item.provider_name.clone();
    let provider_id = item.provider_id.clone();
    let is_free_to_air = item.is_free_to_air;
    let air_time = item.air_time.clone();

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
                        <span class=format!("provider-badge badge-{}", provider_id)>
                            {provider_name.clone()}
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

/// Shimmering skeleton placeholder enforcing 2:3 aspect ratio to prevent layout shift.
#[component]
pub fn ScheduleSkeleton() -> impl IntoView {
    view! {
        <div class="skeleton-card aspect-[2/3]" aria-hidden="true">
            <div class="skeleton-shimmer" />
        </div>
    }
}

/// Electronic Programme Guide schedule view for UK broadcast & streaming releases.
#[component]
pub fn ScheduleView(
    #[prop(optional)] initial_items: Option<Vec<ScheduleItem>>,
) -> impl IntoView {
    if let Some(items) = initial_items {
        return view! {
            <main class="midnight-main schedule-container">
                <section class="schedule-hero">
                    <div class="schedule-hero-content">
                        <h1 class="hero-title">"UK TV Broadcast & Streaming Schedule"</h1>
                        <p class="hero-subtitle">
                            "Live electronic programme guide and daily release tracking across UK free-to-air networks and streaming platforms."
                        </p>
                    </div>
                    <div class="schedule-content">
                        {if items.is_empty() {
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
                                    {items.into_iter().map(|item| {
                                        view! { <ScheduleCard item=item /> }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }}
                    </div>
                </section>
            </main>
        }.into_any();
    }

    let schedule_resource = LocalResource::new(move || async move {
        match Request::get("/api/v1/schedule").send().await {
            Ok(res) if res.ok() => res.json::<Vec<ScheduleItem>>().await.ok(),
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
                <div class="schedule-content">
                    <Suspense fallback=move || view! {
                        <div class="schedule-grid" aria-label="UK TV Schedule Loading" aria-busy="true">
                            <ScheduleSkeleton />
                            <ScheduleSkeleton />
                            <ScheduleSkeleton />
                            <ScheduleSkeleton />
                            <ScheduleSkeleton />
                            <ScheduleSkeleton />
                        </div>
                    }>
                        {move || {
                            match schedule_resource.get().flatten() {
                                None => view! {
                                    <div class="schedule-grid" aria-label="UK TV Schedule Loading" aria-busy="true">
                                        <ScheduleSkeleton />
                                        <ScheduleSkeleton />
                                        <ScheduleSkeleton />
                                        <ScheduleSkeleton />
                                        <ScheduleSkeleton />
                                        <ScheduleSkeleton />
                                    </div>
                                }.into_any(),
                                Some(items) if items.is_empty() => view! {
                                    <div class="schedule-empty-state">
                                        <p class="empty-title">"No Scheduled Drops Found"</p>
                                        <p class="empty-desc">
                                            "No upcoming releases match your current UK provider subscriptions. Check Settings to enable more channels."
                                        </p>
                                    </div>
                                }.into_any(),
                                Some(items) => view! {
                                    <div class="schedule-grid" aria-label="UK TV Schedule Grid">
                                        {items.into_iter().map(|item| {
                                            view! { <ScheduleCard item=item /> }
                                        }).collect_view()}
                                    </div>
                                }.into_any(),
                            }
                        }}
                    </Suspense>
                </div>
            </section>
        </main>
    }.into_any()
}
