//! Universal PureShowCard component rendering 2:3 artwork, subtle provider micro-badge,
//! hover watchlist action, dynamic subtitle, and ultra-thin progress bar.

use leptos::prelude::*;
use shared::models::UpNextEpisode;

/// Action dispatched when toggling a show's watchlist state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchlistAction {
    Add(String),
    Remove(String),
}

impl WatchlistAction {
    pub fn add(show_id: impl Into<String>) -> Self {
        Self::Add(show_id.into())
    }

    pub fn remove(show_id: impl Into<String>) -> Self {
        Self::Remove(show_id.into())
    }

    pub fn show_id(&self) -> &str {
        match self {
            Self::Add(id) | Self::Remove(id) => id,
        }
    }

    pub fn is_add(&self) -> bool {
        matches!(self, Self::Add(_))
    }

    pub fn is_remove(&self) -> bool {
        matches!(self, Self::Remove(_))
    }
}

/// Formats an upcoming drop date into a human-friendly drop string (e.g. "Drops Fri, 20 Nov").
pub fn format_upcoming_drop(air_date: &str) -> String {
    crate::utils::date::format_upcoming_drop(air_date)
}

/// Formats the dynamic context subtitle for a show.
/// When up_next is present, always formats the episode: "S{s}:E{e} • {title}"
/// When unstarted with seasons: "1 Season" or "{n} Seasons"
/// When no up_next and no seasons, falls back to upcoming drop: "Drops {date}"
pub fn format_card_subtitle_with_drop(
    up_next: Option<&UpNextEpisode>,
    season_count: Option<u32>,
    upcoming_drop: Option<&str>,
) -> Option<String> {
    if let Some(ep) = up_next {
        if ep.title.trim().is_empty() {
            Some(format!("S{}:E{}", ep.season_number, ep.episode_number))
        } else {
            Some(format!(
                "S{}:E{} • {}",
                ep.season_number, ep.episode_number, ep.title
            ))
        }
    } else if let Some(drop) = upcoming_drop.map(str::trim).filter(|s| !s.is_empty()) {
        let formatted = format_upcoming_drop(drop);
        if !formatted.is_empty() {
            Some(formatted)
        } else {
            None
        }
    } else if let Some(count) = season_count {
        if count == 1 {
            Some("1 Season".to_string())
        } else {
            Some(format!("{count} Seasons"))
        }
    } else {
        None
    }
}

/// Formats the dynamic context subtitle for a show.
/// In-progress: "S{s}:E{e} • {title}"
/// Unstarted with seasons: "1 Season" or "{n} Seasons"
pub fn format_card_subtitle(
    up_next: Option<&UpNextEpisode>,
    season_count: Option<u32>,
) -> Option<String> {
    format_card_subtitle_with_drop(up_next, season_count, None)
}

/// Optimistically toggles the local watchlist state and dispatches the corresponding action.
pub fn handle_watchlist_toggle(
    in_watchlist_signal: RwSignal<bool>,
    show_id: &str,
    on_watchlist_toggle: Option<&Callback<WatchlistAction>>,
) -> WatchlistAction {
    in_watchlist_signal.update(|w| *w = !*w);
    let current = in_watchlist_signal.get();
    let action = if current {
        WatchlistAction::Add(show_id.to_string())
    } else {
        WatchlistAction::Remove(show_id.to_string())
    };
    if let Some(cb) = on_watchlist_toggle {
        cb.run(action.clone());
    }
    action
}

/// Dispatches the card click callback with the show ID when the card is clicked.
/// Returns true if a callback was present and invoked, false otherwise.
pub fn handle_card_click(show_id: &str, on_click: Option<&Callback<String>>) -> bool {
    if let Some(cb) = on_click {
        cb.run(show_id.to_string());
        true
    } else {
        false
    }
}

/// Dispatches the watchlist toggle action and isolates click propagation from triggering the card click callback.
/// When `stop_propagation` is true (as executed by `on:click=handle_toggle` on the button),
/// the card's `on_click` callback is NOT invoked.
pub fn handle_watchlist_toggle_click(
    in_watchlist_signal: RwSignal<bool>,
    show_id: &str,
    on_watchlist_toggle: Option<&Callback<WatchlistAction>>,
    on_card_click: Option<&Callback<String>>,
    stop_propagation: bool,
) -> WatchlistAction {
    let action = handle_watchlist_toggle(in_watchlist_signal, show_id, on_watchlist_toggle);
    if !stop_propagation {
        handle_card_click(show_id, on_card_click);
    }
    action
}

/// Universal show card component for all views.
#[component]
pub fn PureShowCard(
    #[prop(into)] id: String,
    #[prop(into)] title: String,
    #[prop(into, optional)] poster_url: Option<String>,
    #[prop(into, optional)] provider_name: Option<String>,
    #[prop(into, optional)] provider_id: Option<String>,
    #[prop(into, optional)] provider_ids: Option<Vec<String>>,
    #[prop(optional)] season_count: Option<u32>,
    #[prop(optional)] up_next: Option<UpNextEpisode>,
    #[prop(into, optional)] upcoming_drop: Option<String>,
    #[prop(optional)] progress_percentage: Option<f32>,
    #[prop(optional)] in_watchlist: Option<bool>,
    #[prop(optional)] is_ended: Option<bool>,
    #[prop(optional)] availability_badge: Option<shared::models::AvailabilityBadge>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    #[prop(optional)] on_click: Option<Callback<String>>,
) -> impl IntoView {
    let has_poster = poster_url
        .as_ref()
        .map(|u| !u.trim().is_empty() && u.trim() != "none")
        .unwrap_or(false);
    let poster_src = poster_url
        .as_deref()
        .map(crate::components::header::dropdown::resolve_poster_url)
        .unwrap_or_default();

    let in_watchlist_signal = RwSignal::new(in_watchlist.unwrap_or(false));
    let show_id = id.clone();
    let show_id_click = id.clone();

    let upcoming_drop = upcoming_drop.or_else(|| {
        up_next
            .as_ref()
            .and_then(|ep| ep.air_date.as_deref())
            .filter(|d| crate::utils::date::is_strictly_future(d))
            .map(|d| d.to_string())
    });

    let has_upcoming_drop = upcoming_drop
        .as_ref()
        .map(|d| !d.trim().is_empty())
        .unwrap_or(false);
    let subtitle =
        format_card_subtitle_with_drop(up_next.as_ref(), season_count, upcoming_drop.as_deref());

    let effective_progress = progress_percentage.filter(|&pct| pct > 0.0);
    let progress_width = effective_progress.map(|p| format!("{:.1}%", p.clamp(0.0, 100.0)));

    let handle_toggle = move |ev: leptos::web_sys::MouseEvent| {
        ev.stop_propagation();
        handle_watchlist_toggle(in_watchlist_signal, &show_id, on_watchlist_toggle.as_ref());
    };

    let handle_card_action = move |_| {
        handle_card_click(&show_id_click, on_click.as_ref());
    };

    let mut all_providers: Vec<String> = Vec::new();
    if let Some(ids) = provider_ids {
        for id in ids {
            let trimmed = id.trim();
            if !trimmed.is_empty()
                && !all_providers
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(trimmed))
            {
                all_providers.push(trimmed.to_string());
            }
        }
    }
    if let Some(id) = provider_id.as_deref() {
        let trimmed = id.trim();
        if !trimmed.is_empty()
            && !all_providers
                .iter()
                .any(|p| p.eq_ignore_ascii_case(trimmed))
        {
            all_providers.push(trimmed.to_string());
        }
    }
    if let Some(name) = provider_name.as_deref() {
        let trimmed = name.trim();
        if !trimmed.is_empty() && all_providers.is_empty() {
            all_providers.push(trimmed.to_string());
        }
    }

    let user_subs_ctx = use_context::<crate::components::UserSubscriptionsContext>();
    all_providers.sort_by(|a, b| {
        let clean_a = a.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        let clean_b = b.trim().to_ascii_lowercase().replace(['-', ' '], "_");

        let a_sub = user_subs_ctx
            .as_ref()
            .map(|ctx| shared::models::matches_subscription(&clean_a, &ctx.0.get()))
            .unwrap_or(false);
        let b_sub = user_subs_ctx
            .as_ref()
            .map(|ctx| shared::models::matches_subscription(&clean_b, &ctx.0.get()))
            .unwrap_or(false);

        match (a_sub, b_sub) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => shared::models::canonical_display_priority(&clean_a)
                .cmp(&shared::models::canonical_display_priority(&clean_b)),
        }
    });

    let badge_info = all_providers.first().map(|first| {
        let primary_name = crate::views::show_detail::format_provider_name(first);
        let extra_count = all_providers.len().saturating_sub(1);
        (primary_name, extra_count)
    });

    let provider_slug = all_providers
        .first()
        .cloned()
        .or(provider_id)
        .unwrap_or_else(|| "default".to_string());

    let title_aria = title.clone();
    let title_fallback = title.clone();

    view! {
        <article
            class="pure-show-card aspect-[2/3]"
            data-id=id.clone()
            data-provider=provider_slug
            on:click=handle_card_action
        >
            <div class="poster-wrapper">
                {if has_poster {
                    view! {
                        <img
                            class="poster-image"
                            src=poster_src
                            alt=title.clone()
                            loading="lazy"
                            decoding="async"
                        />
                    }.into_any()
                } else {
                    view! {
                        <div class="poster-fallback">
                            <span class="fallback-title">{title_fallback}</span>
                        </div>
                    }.into_any()
                }}

                {if let Some((primary_name, extra_count)) = badge_info {
                    view! {
                        <div class="provider-micro-badge">
                            <span class="badge-label">{primary_name}</span>
                            {if extra_count > 0 {
                                view! {
                                    <span class="badge-extra" aria-label=format!("{extra_count} more providers")>
                                        {format!("+{extra_count}")}
                                    </span>
                                }.into_any()
                            } else {
                                view! { <span class="badge-extra-none" style="display: none;" /> }.into_any()
                            }}
                        </div>
                    }.into_any()
                } else {
                    view! { <span class="badge-none" /> }.into_any()
                }}

                <button
                    type="button"
                    class=move || {
                        if in_watchlist_signal.get() {
                            "watchlist-toggle-btn in-watchlist"
                        } else {
                            "watchlist-toggle-btn"
                        }
                    }
                    aria-label={
                        let title_for_label = title_aria.clone();
                        move || {
                            if in_watchlist_signal.get() {
                                format!("Remove {} from watchlist", title_for_label)
                            } else {
                                format!("Add {} to watchlist", title_for_label)
                            }
                        }
                    }
                    on:click=handle_toggle
                >
                    "✓"
                </button>

                {if let Some(width_str) = progress_width {
                    view! {
                        <div class="card-progress-bar" role="progressbar" aria-valuenow=effective_progress.unwrap_or(0.0)>
                            <div class="card-progress-bar-fill progress-fill" style=format!("width: {};", width_str) />
                        </div>
                    }.into_any()
                } else {
                    view! { <span class="no-progress" /> }.into_any()
                }}
            </div>

            <div class="card-info">
                <h3 class="card-title">
                    <span class="card-title-text">{title}</span>
                    {if !has_upcoming_drop && is_ended.unwrap_or(false) {
                        view! {
                            <span class="card-ended-icon" title="Series Ended" aria-label="Series Ended">
                                <svg
                                    class="ended-flag-icon"
                                    width="12"
                                    height="12"
                                    viewBox="0 0 24 24"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="2.2"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    aria-hidden="true"
                                >
                                    <path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1z" fill="currentColor" fill-opacity="0.35" />
                                    <line x1="4" y1="22" x2="4" y2="15" />
                                </svg>
                                <span class="card-ended-label">"Ended"</span>
                            </span>
                        }.into_any()
                    } else {
                        view! { <span class="no-ended-icon" /> }.into_any()
                    }}
                </h3>
                {if let Some(sub) = subtitle {
                    view! {
                        <p class="card-subtitle">{sub}</p>
                    }.into_any()
                } else {
                    view! { <span class="no-subtitle" /> }.into_any()
                }}
                {
                    let show_drop_badge = has_upcoming_drop && (up_next.is_some() || season_count.is_some());
                    match availability_badge.as_ref() {
                        Some(badge @ shared::models::AvailabilityBadge::LinearBroadcast { .. }) => {
                            let label = badge.display_label().unwrap_or_default();
                            view! {
                                <span class="card-up-next-badge card-linear-badge" aria-label="UK linear broadcast">
                                    {label}
                                </span>
                            }.into_any()
                        }
                        Some(badge @ shared::models::AvailabilityBadge::StreamingOnUk(_)) => {
                            let label = badge.display_label().unwrap_or_default();
                            view! {
                                <span class="card-up-next-badge card-streaming-badge" aria-label="Streaming in UK">
                                    {label}
                                </span>
                            }.into_any()
                        }
                        Some(badge @ shared::models::AvailabilityBadge::OriginDateFallback { .. }) => {
                            let label = badge.display_label().unwrap_or_default();
                            view! {
                                <span class="card-up-next-badge card-origin-date-badge" aria-label="UK air date TBA">
                                    {label}
                                </span>
                            }.into_any()
                        }
                        _ if show_drop_badge => {
                            let formatted_drop = format_upcoming_drop(upcoming_drop.as_deref().unwrap_or_default());
                            view! {
                                <span class="card-up-next-badge card-drop-badge" aria-label="Upcoming release">
                                    {formatted_drop}
                                </span>
                            }.into_any()
                        }
                        _ if has_upcoming_drop => {
                            view! { <span class="no-up-next" /> }.into_any()
                        }
                        _ => {
                            if let Some(ref next_ep) = up_next {
                                if next_ep.air_date.is_some() {
                                    view! {
                                        <span class="card-up-next-badge card-available-badge" aria-label="Available to watch now">
                                            "Available Now"
                                        </span>
                                    }.into_any()
                                } else {
                                    view! {
                                        <span class="card-up-next-badge card-unconfirmed-badge" aria-label="UK air date unconfirmed">
                                            "UK Date Unconfirmed"
                                        </span>
                                    }.into_any()
                                }
                            } else {
                                view! { <span class="no-up-next" /> }.into_any()
                            }
                        }
                    }
                }
            </div>
        </article>
    }
}
