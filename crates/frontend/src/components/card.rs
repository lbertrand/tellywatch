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
    let trimmed = air_date.trim();
    if trimmed.starts_with("Drops ") {
        return trimmed.to_string();
    }
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() == 3 {
        if let (Ok(y), Ok(m), Ok(d)) = (
            parts[0].parse::<i32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<u32>(),
        ) {
            let mut yr = y as i64;
            let m_val = m as i64;
            let d_val = d as i64;
            if m <= 2 {
                yr -= 1;
            }
            let era = yr / 400;
            let yoe = yr - era * 400;
            let doy = (153 * (if m > 2 { m_val - 3 } else { m_val + 9 }) + 2) / 5 + d_val - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            let days = era * 146097 + doe - 719468;
            let dow = ((days + 4) % 7 + 7) % 7;
            let weekday = match dow {
                0 => "Sun",
                1 => "Mon",
                2 => "Tue",
                3 => "Wed",
                4 => "Thu",
                5 => "Fri",
                _ => "Sat",
            };
            let month = match m {
                1 => "Jan",
                2 => "Feb",
                3 => "Mar",
                4 => "Apr",
                5 => "May",
                6 => "Jun",
                7 => "Jul",
                8 => "Aug",
                9 => "Sep",
                10 => "Oct",
                11 => "Nov",
                _ => "Dec",
            };
            return format!("Drops {weekday}, {d} {month}");
        }
    }
    format!("Drops {trimmed}")
}

/// Formats the dynamic context subtitle for a show, supporting upcoming drop subtitles for returning series.
/// Returning series with upcoming drop: "Drops {date}"
/// In-progress: "S{s}:E{e} • {title}"
/// Unstarted with seasons: "1 Season" or "{n} Seasons"
pub fn format_card_subtitle_with_drop(
    up_next: Option<&UpNextEpisode>,
    season_count: Option<u32>,
    upcoming_drop: Option<&str>,
) -> Option<String> {
    if let Some(drop) = upcoming_drop.filter(|s| !s.trim().is_empty()) {
        Some(format_upcoming_drop(drop))
    } else if let Some(ep) = up_next {
        Some(format!(
            "S{}:E{} • {}",
            ep.season_number, ep.episode_number, ep.title
        ))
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
    #[prop(optional)] season_count: Option<u32>,
    #[prop(optional)] up_next: Option<UpNextEpisode>,
    #[prop(into, optional)] upcoming_drop: Option<String>,
    #[prop(optional)] progress_percentage: Option<f32>,
    #[prop(optional)] in_watchlist: Option<bool>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    #[prop(optional)] on_click: Option<Callback<String>>,
) -> impl IntoView {
    let has_poster = poster_url
        .as_ref()
        .map(|u| !u.trim().is_empty() && u.trim() != "none")
        .unwrap_or(false);
    let poster_src = poster_url.unwrap_or_default();

    let in_watchlist_signal = RwSignal::new(in_watchlist.unwrap_or(false));
    let show_id = id.clone();
    let show_id_click = id.clone();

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

    let clean_provider = provider_name
        .as_ref()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string());

    let provider_slug = provider_id.unwrap_or_else(|| "default".to_string());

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
                        />
                    }.into_any()
                } else {
                    view! {
                        <div class="poster-fallback">
                            <span class="fallback-title">{title_fallback}</span>
                        </div>
                    }.into_any()
                }}

                {if let Some(provider) = clean_provider {
                    view! {
                        <div class="provider-micro-badge">
                            <span class="badge-label">{provider}</span>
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
                    {move || if in_watchlist_signal.get() { "✓" } else { "+" }}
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
                <h3 class="card-title">{title}</h3>
                {if let Some(sub) = subtitle {
                    view! {
                        <p class="card-subtitle">{sub}</p>
                    }.into_any()
                } else {
                    view! { <span class="no-subtitle" /> }.into_any()
                }}
                {if let Some(ep) = up_next.as_ref() {
                    view! {
                        <span class="card-up-next-badge" aria-label="Up next episode">
                            {format!("S{} E{} Next", ep.season_number, ep.episode_number)}
                        </span>
                    }.into_any()
                } else {
                    view! { <span class="no-up-next" /> }.into_any()
                }}
            </div>
        </article>
    }
}
