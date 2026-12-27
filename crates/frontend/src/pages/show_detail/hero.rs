//! Show Detail Hero Media Hub components rendering backdrop image,
//! remote TMDB CDN fallback, official BBFC badge, UK streaming links,
//! and interactive watchlist toggle.

use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{ProviderDeepLink, RichShowDetail};
use std::sync::Arc;

use crate::components::card::WatchlistAction;
use crate::components::watchlist::types::is_show_ended;
use crate::utils::browser::{BrowserLauncher, SystemBrowserLauncher};
pub use crate::views::show_detail::{ShowDetailPoster, ShowDetailPosterProps};

/// Resolves a backdrop URL or filename into a fully-qualified local or remote endpoint path.
/// When given an uncached relative path or TMDB image path, falls back to the remote TMDB CDN.
pub fn resolve_backdrop_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed == "none" {
        String::new()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with('/') {
        format!("https://image.tmdb.org/t/p/w1280{trimmed}")
    } else {
        format!("https://image.tmdb.org/t/p/w1280/{trimmed}")
    }
}

/// Dispatches an HTTP request to add a show to the user's watchlist.
pub async fn request_add_to_watchlist(show_id: &str) -> Result<(), String> {
    let url = format!("/api/v1/watchlist/{show_id}");
    let response = Request::post(&url)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!(
            "Add to watchlist failed with status {}",
            response.status()
        ))
    }
}

/// Dispatches an HTTP request to remove a show from the user's watchlist.
pub async fn request_remove_from_watchlist(show_id: &str) -> Result<(), String> {
    let url = format!("/api/v1/watchlist/{show_id}");
    let response = Request::delete(&url)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!(
            "Remove from watchlist failed with status {}",
            response.status()
        ))
    }
}

/// Dispatches an HTTP request to query whether a show is in the user's watchlist.
pub async fn request_check_in_watchlist(show_id: &str) -> bool {
    request_check_in_watchlist_with_title(show_id, "").await
}

/// Dispatches an HTTP request to query whether a show is in the user's watchlist by ID or title.
pub async fn request_check_in_watchlist_with_title(show_id: &str, title: &str) -> bool {
    let url = "/api/v1/watchlist";
    let trimmed_title = title.trim();
    match Request::get(url).send().await {
        Ok(response) if response.ok() => {
            if let Ok(entries) = response.json::<Vec<shared::models::WatchlistEntry>>().await {
                entries.iter().any(|entry| {
                    entry.show_id == show_id
                        || (!trimmed_title.is_empty()
                            && entry.title.trim().eq_ignore_ascii_case(trimmed_title))
                })
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Official BBFC rating badge component.
/// Displays the certificate when present, or a muted "Unrated" badge without shifting layout.
#[component]
pub fn BbfcBadge(#[prop(optional, into)] rating: Option<String>) -> impl IntoView {
    let clean_rating = rating
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty());

    view! {
        {if let Some(rating_text) = clean_rating {
            let class_name = format!("bbfc-badge bbfc-{}", rating_text.to_ascii_lowercase());
            let title_attr = format!("BBFC Certificate: {rating_text}");
            let display_rating = rating_text.clone();
            view! {
                <span class=class_name data-bbfc=rating_text title=title_attr>
                    {display_rating}
                </span>
            }.into_any()
        } else {
            view! {
                <span class="bbfc-badge bbfc-unrated" title="BBFC Certificate: Unrated">
                    "Unrated"
                </span>
            }.into_any()
        }}
    }
}

/// Dispatches launcher URL opening and returns whether it succeeded.
pub fn handle_provider_click(launcher: &dyn BrowserLauncher, url: &str) -> bool {
    launcher.open_url(url).is_ok()
}

/// Provider direct streaming links launcher component.
#[component]
pub fn ProviderLauncher(
    links: Vec<ProviderDeepLink>,
    #[prop(optional)] launcher: Option<Arc<dyn BrowserLauncher>>,
) -> impl IntoView {
    let active_launcher = launcher.unwrap_or_else(|| Arc::new(SystemBrowserLauncher));
    let user_subs_ctx = use_context::<crate::components::UserSubscriptionsContext>();

    let sorted_links = move || {
        let mut sl = links.clone();
        if let Some(ref ctx) = user_subs_ctx {
            let subs = ctx.0.get();
            sl.sort_by(|a, b| {
                let a_sub = shared::models::matches_subscription(&a.provider_id, &subs);
                let b_sub = shared::models::matches_subscription(&b.provider_id, &subs);
                match (a_sub, b_sub) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => shared::models::canonical_display_priority(&a.provider_id)
                        .cmp(&shared::models::canonical_display_priority(&b.provider_id)),
                }
            });
        }
        sl
    };

    view! {
        <div class="provider-launcher" aria-label="Available UK Streaming Providers">
            <h3 class="provider-launcher-heading">"UK Streaming & Broadcast"</h3>
            <div class="provider-launcher-list">
                {move || {
                    let subs_opt = user_subs_ctx.as_ref().map(|ctx| ctx.0.get());
                    sorted_links().into_iter().map(|link| {
                        let launcher_clone = active_launcher.clone();
                        let url = link.url.clone();
                        let name = link.provider_name.clone();
                        let provider_id = link.provider_id.clone();
                        let is_subscribed = subs_opt
                            .as_ref()
                            .filter(|subs| !subs.is_empty())
                            .map(|subs| shared::models::matches_subscription(&provider_id, subs))
                            .unwrap_or(true);
                        let class_name = if is_subscribed {
                            format!("provider-direct-link provider-badge badge-{provider_id}")
                        } else {
                            format!("provider-direct-link provider-badge badge-{provider_id} provider-badge-unsubscribed")
                        };
                        let subscribed_attr = if is_subscribed { "true" } else { "false" };
                        let link_title = if is_subscribed {
                            format!("Watch on {name}")
                        } else {
                            format!("{name} (not in your enabled services)")
                        };

                        view! {
                            <a
                                href=url.clone()
                                class=class_name
                                data-subscribed=subscribed_attr
                                title=link_title
                                target="_blank"
                                rel="noopener noreferrer"
                                on:click=move |ev: leptos::web_sys::MouseEvent| {
                                    ev.prevent_default();
                                    let _ = handle_provider_click(launcher_clone.as_ref(), &url);
                                }
                            >
                                <span class="provider-name">{name}</span>
                            </a>
                        }
                    }).collect_view()
                }}
            </div>
        </div>
    }
}

/// Computes the next watchlist action and state when toggling.
pub fn compute_watchlist_toggle_action(
    show_id: &str,
    current_state: bool,
    on_toggle: Option<&Callback<WatchlistAction>>,
) -> (WatchlistAction, bool) {
    let next_state = !current_state;
    let action = if next_state {
        WatchlistAction::Add(show_id.to_string())
    } else {
        WatchlistAction::Remove(show_id.to_string())
    };
    if let Some(callback) = on_toggle {
        callback.run(action.clone());
    }
    (action, next_state)
}

/// Dispatches watchlist toggle state update and triggers local async HTTP request.
pub fn execute_watchlist_toggle(
    show_id: &str,
    is_in_watchlist: bool,
    on_toggle: Option<&Callback<WatchlistAction>>,
) -> (WatchlistAction, bool) {
    let (action, next) = compute_watchlist_toggle_action(show_id, is_in_watchlist, on_toggle);

    #[cfg(target_arch = "wasm32")]
    {
        let action_clone = action.clone();
        leptos::task::spawn_local(async move {
            match action_clone {
                WatchlistAction::Add(id) => {
                    let _ = request_add_to_watchlist(&id).await;
                }
                WatchlistAction::Remove(id) => {
                    let _ = request_remove_from_watchlist(&id).await;
                }
            }
        });
    }

    (action, next)
}

/// Interactive Watchlist toggle button.
#[component]
pub fn WatchlistToggle(
    #[prop(into)] show_id: String,
    #[prop(into)] is_in_watchlist: Signal<bool>,
    #[prop(optional)] on_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    let show_id_click = show_id.clone();

    let handle_click = move |ev: leptos::web_sys::MouseEvent| {
        ev.stop_propagation();
        execute_watchlist_toggle(&show_id_click, is_in_watchlist.get(), on_toggle.as_ref());
    };

    view! {
        <button
            type="button"
            class=move || {
                if is_in_watchlist.get() {
                    "watchlist-toggle-btn in-watchlist"
                } else {
                    "watchlist-toggle-btn"
                }
            }
            aria-label=move || {
                if is_in_watchlist.get() {
                    "Remove from Watchlist"
                } else {
                    "Add to Watchlist"
                }
            }
            on:click=handle_click
        >
            {move || {
                if is_in_watchlist.get() {
                    "✓ In Watchlist"
                } else {
                    "✓ Add to Watchlist"
                }
            }}
        </button>
    }
}

/// Interactive Ignore/Unignore toggle button for Show Detail.
#[component]
pub fn IgnoreShowToggle(
    #[prop(into)] show_id: String,
    #[prop(into)] show_title: String,
    #[prop(optional)] poster_url: Option<String>,
) -> impl IntoView {
    let is_ignored = RwSignal::new(false);
    let sid = show_id.clone();
    let title_check = show_title.clone();

    #[cfg(target_arch = "wasm32")]
    {
        let sid_fetch = sid.clone();
        let title_fetch = title_check.clone();
        leptos::task::spawn_local(async move {
            if let Ok(resp) = Request::get("/api/v1/ignored").send().await {
                if resp.ok() {
                    if let Ok(items) = resp.json::<Vec<shared::models::IgnoredShowEntry>>().await {
                        let norm = shared::models::normalize_ignored_title(&title_fetch);
                        let matched = items.iter().any(|e| {
                            e.show_id.as_deref() == Some(sid_fetch.as_str())
                                || (!norm.is_empty() && e.normalized_title == norm)
                        });
                        is_ignored.set(matched);
                    }
                }
            }
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = title_check;

    let sid_click = sid;
    let title_click = show_title;
    let poster_click = poster_url;

    view! {
        <button
            type="button"
            class=move || {
                if is_ignored.get() {
                    "hero-ignore-btn is-ignored"
                } else {
                    "hero-ignore-btn"
                }
            }
            aria-label=move || {
                if is_ignored.get() {
                    "Ignored (click to unignore)"
                } else {
                    "Ignore Show"
                }
            }
            title=move || {
                if is_ignored.get() {
                    "Show is hidden from Home & Schedule (click to unignore)"
                } else {
                    "Hide show from Home & Schedule"
                }
            }
            on:click=move |ev: leptos::web_sys::MouseEvent| {
                ev.stop_propagation();
                let next = !is_ignored.get_untracked();
                is_ignored.set(next);
                #[cfg(target_arch = "wasm32")]
                {
                    let req_payload = shared::models::IgnoreShowRequest {
                        show_id: Some(sid_click.clone()),
                        title: title_click.clone(),
                        poster_url: poster_click.clone(),
                    };
                    leptos::task::spawn_local(async move {
                        let url = if next {
                            "/api/v1/ignored"
                        } else {
                            "/api/v1/ignored/remove"
                        };
                        if let Ok(req) = Request::post(url).json(&req_payload) {
                            let _ = req.send().await;
                        }
                    });
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let _ = (&sid_click, &title_click, &poster_click);
                }
            }
        >
            <span class="ignore-icon" aria-hidden="true">"⊘"</span>
            " "
            <span class="ignore-btn-text">
                {move || if is_ignored.get() { "Ignored" } else { "Ignore" }}
            </span>
        </button>
    }
}

/// Updates the internal watchlist state signal and forwards to optional parent callback.
pub fn handle_internal_watchlist_toggle(
    internal_watchlist: RwSignal<bool>,
    action: WatchlistAction,
    on_toggle: Option<&Callback<WatchlistAction>>,
) {
    internal_watchlist.update(|w| *w = !*w);
    if let Some(callback) = on_toggle {
        callback.run(action);
    }
}

/// Formats the countdown / air date string for an upcoming next episode.
pub fn format_next_episode_countdown(air_date: &str) -> String {
    crate::utils::date::format_next_episode_countdown(air_date)
}

/// Determines if a show is an international series originating outside the UK.
pub fn is_non_uk_show(origin_country: Option<&str>) -> bool {
    if let Some(country) = origin_country.map(str::trim).filter(|c| !c.is_empty()) {
        !country.eq_ignore_ascii_case("GB") && !country.eq_ignore_ascii_case("UK")
    } else {
        false
    }
}

/// Evaluates whether a rich show detail lacks confirmed UK schedule / provider metadata.
pub fn lacks_confirmed_uk_schedule(detail: &RichShowDetail) -> bool {
    if let Some(ref avail) = detail.availability {
        return avail.lacks_confirmed_uk_schedule;
    }

    if detail
        .original_network
        .as_deref()
        .is_some_and(shared::models::is_uk_domestic_network)
    {
        return false;
    }

    let mut has_providers = !detail.provider_links.is_empty() || !detail.provider_ids.is_empty();
    if !has_providers {
        if let Some(net) = detail.original_network.as_deref() {
            has_providers = shared::models::infer_uk_provider_from_network(
                net,
                detail.origin_country.as_deref(),
            )
            .is_some();
        }
    }
    if !has_providers {
        return true;
    }

    if is_non_uk_show(detail.origin_country.as_deref()) {
        let is_global_svod = detail
            .original_network
            .as_deref()
            .map(shared::models::is_global_svod_network)
            .unwrap_or(false)
            || detail
                .provider_ids
                .iter()
                .any(|p| shared::models::is_global_svod_provider(p));

        if !is_global_svod && detail.next_episode_to_air.is_none() {
            return true;
        }
    }

    false
}

/// Hero Banner component for Show Detail view.
/// Renders full-width backdrop, title, BBFC classification badge, UK streaming links,
/// interactive watchlist toggle, and synopsis overview.
#[component]
pub fn HeroBanner(
    detail: RichShowDetail,
    #[prop(optional)] in_watchlist: Option<Signal<bool>>,
    #[prop(optional)] is_caught_up: Option<bool>,
    #[prop(optional)] is_series_watched: Option<Signal<bool>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    #[prop(optional)] on_mark_series_watched: Option<Callback<String>>,
    #[prop(optional)] on_reset_progress: Option<Callback<String>>,
    #[prop(optional)] browser_launcher: Option<Arc<dyn BrowserLauncher>>,
) -> impl IntoView {
    let title = detail.title.clone();
    let overview = detail.overview.clone().unwrap_or_else(|| {
        "No synopsis available for this title in the local catalog.".to_string()
    });
    let backdrop_src = detail
        .backdrop_url
        .as_deref()
        .map(resolve_backdrop_url)
        .filter(|s| !s.is_empty());

    let watchlist_ctx = use_context::<crate::components::WatchlistContext>();
    let initial_in_wl = if let Some(ctx) = watchlist_ctx {
        let set = ctx.0.get_untracked();
        set.contains(&detail.id) || set.contains(&detail.title.trim().to_lowercase())
    } else {
        false
    };
    let internal_watchlist = RwSignal::new(initial_in_wl);
    let resolved_watchlist: Signal<bool> =
        in_watchlist.unwrap_or_else(|| internal_watchlist.read_only().into());

    let show_id = detail.id.clone();
    let on_toggle_prop = on_watchlist_toggle;

    #[cfg(target_arch = "wasm32")]
    if in_watchlist.is_none() && watchlist_ctx.is_none() {
        let show_id_check = show_id.clone();
        leptos::task::spawn_local(async move {
            let is_in = request_check_in_watchlist(&show_id_check).await;
            internal_watchlist.set(is_in);
        });
    }

    // Handle internal toggle state sync
    let show_id_for_toggle = show_id.clone();
    let title_for_toggle = title.clone();
    let internal_toggle_cb = Callback::new(move |action: WatchlistAction| {
        if let Some(ctx) = watchlist_ctx {
            let id = show_id_for_toggle.clone();
            let norm_title = title_for_toggle.trim().to_lowercase();
            ctx.0.update(|s| match &action {
                WatchlistAction::Add(_) => {
                    s.insert(id);
                    if !norm_title.is_empty() {
                        s.insert(norm_title);
                    }
                }
                WatchlistAction::Remove(_) => {
                    s.remove(&id);
                    s.remove(&norm_title);
                }
            });
        }
        handle_internal_watchlist_toggle(internal_watchlist, action, on_toggle_prop.as_ref());
    });

    let show_trailer_modal = RwSignal::new(false);
    let on_close_trailer = Callback::new(move |()| show_trailer_modal.set(false));
    let trailer_opt = detail.trailer.clone();
    let poster_url_val = detail.poster_url.clone();
    let poster_url_ignore = poster_url_val.clone();

    view! {
        <section class="hero-banner" data-show-id=show_id.clone()>
            {if let Some(src) = backdrop_src {
                view! {
                    <div class="hero-backdrop-wrapper">
                        <img
                            class="hero-backdrop-img"
                            src=src
                            alt=format!("{title} Backdrop")
                            loading="eager"
                            decoding="async"
                        />
                        <div class="hero-backdrop-overlay" />
                    </div>
                }.into_any()
            } else {
                view! {
                    <div class="hero-backdrop-wrapper hero-backdrop-placeholder">
                        <div class="hero-backdrop-overlay" />
                    </div>
                }.into_any()
            }}

            <div class="hero-content">
                <div class="show-detail-grid">
                    <div class="show-detail-poster-col">
                        {ShowDetailPoster(ShowDetailPosterProps {
                            poster_url: poster_url_val,
                            title: title.clone(),
                        })}
                    </div>
                    <div class="show-detail-info-col hero-info-col">
                        <div class="hero-header-line">
                            <h1 class="hero-title">{title.clone()}</h1>
                            {BbfcBadge(BbfcBadgeProps {
                                rating: detail.bbfc_rating.clone(),
                            })}
                            {if is_show_ended(detail.status.as_deref()) {
                                let label = if detail.status.as_deref().map(|s| s.to_lowercase()).unwrap_or_default().contains("cancel") {
                                    "Canceled"
                                } else {
                                    "Ended"
                                };
                                view! {
                                    <span class="detail-ended-icon hero-status-badge badge-ended" title=format!("Series {label}")>
                                        <svg
                                            class="ended-flag-icon"
                                            width="14"
                                            height="14"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2.2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true"
                                        >
                                            <path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1z" fill="currentColor" fill-opacity="0.3" />
                                            <line x1="4" y1="22" x2="4" y2="15" />
                                        </svg>
                                        <span>{label}</span>
                                    </span>
                                }.into_any()
                            } else {
                                view! { <span class="no-ended-icon" /> }.into_any()
                            }}
                            {if let Some(country) = detail.origin_country.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                                if is_non_uk_show(Some(country)) {
                                    let country_upper = country.to_uppercase();
                                    let country_display = country_upper.clone();
                                    view! {
                                        <span class="origin-country-badge" data-origin=country_upper>
                                            {country_display}
                                        </span>
                                    }.into_any()
                                } else {
                                    view! { <span class="no-origin-badge" style="display: none;" /> }.into_any()
                                }
                            } else {
                                view! { <span class="no-origin-badge" style="display: none;" /> }.into_any()
                            }}
                            {if is_caught_up.unwrap_or(false) {
                                view! {
                                    <span class="hero-caught-up-badge series-caught-up-badge badge-caught-up" data-status="caught-up">
                                        "Caught Up"
                                    </span>
                                }.into_any()
                            } else {
                                view! { <span class="no-caught-up-badge" /> }.into_any()
                            }}
                        </div>

                        {
                            let tiered_badge = detail.availability.as_ref().map(|a| &a.badge);
                            match tiered_badge {
                                Some(badge @ shared::models::AvailabilityBadge::LinearBroadcast { .. }) => {
                                    if detail.next_episode_to_air.is_none() {
                                        let label = badge.display_label().unwrap_or_default();
                                        view! {
                                            <div class="uk-linear-status" data-status="linear-uk">
                                                <span class="status-text">{label}</span>
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! { <span class="no-disclaimer" style="display: none;" /> }.into_any()
                                    }
                                }
                                Some(badge @ shared::models::AvailabilityBadge::StreamingOnUk(_)) => {
                                    let label = badge.display_label().unwrap_or_default();
                                    view! {
                                        <div class="uk-streaming-status" data-status="streaming-uk">
                                            <span class="status-text">{label}</span>
                                        </div>
                                    }.into_any()
                                }
                                Some(badge @ shared::models::AvailabilityBadge::OriginDateFallback { .. }) => {
                                    let label = badge.display_label().unwrap_or_default();
                                    view! {
                                        <div class="uk-air-date-disclaimer" data-disclaimer="origin-date-fallback">
                                            <span class="disclaimer-icon" aria-hidden="true">"ℹ"</span>
                                            <span class="disclaimer-text">{label}</span>
                                        </div>
                                    }.into_any()
                                }
                                _ => {
                                    let show_unconfirmed = detail
                                        .availability
                                        .as_ref()
                                        .map(|a| a.lacks_confirmed_uk_schedule)
                                        .unwrap_or_else(|| {
                                            is_non_uk_show(detail.origin_country.as_deref())
                                                && lacks_confirmed_uk_schedule(&detail)
                                        });
                                    if show_unconfirmed {
                                        view! {
                                            <div class="uk-air-date-disclaimer" data-disclaimer="unconfirmed">
                                                <span class="disclaimer-icon" aria-hidden="true">"ℹ"</span>
                                                <span class="disclaimer-text">"UK air date unconfirmed"</span>
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! { <span class="no-disclaimer" style="display: none;" /> }.into_any()
                                    }
                                }
                            }
                        }

                        {if let Some(next_episode) = detail.next_episode_to_air.as_ref() {
                            let episode_label = format!("S{}:E{}", next_episode.season_number, next_episode.episode_number);
                            let episode_name = next_episode.name.clone();
                            let base_countdown = format_next_episode_countdown(&next_episode.air_date);
                            let countdown_text = if let Some(ref time) = next_episode.air_time.as_deref().filter(|t| !t.trim().is_empty()) {
                                format!("{base_countdown} at {time}")
                            } else {
                                base_countdown
                            };
                            let channel_or_provider = next_episode
                                .network_name
                                .clone()
                                .filter(|n| !n.trim().is_empty())
                                .or_else(|| detail.availability.as_ref().and_then(|a| a.watch_on.first().cloned()))
                                .or_else(|| detail.provider_links.first().map(|p| p.provider_name.clone()));
                            view! {
                                <div class="hero-next-episode-banner next-episode-countdown" aria-label="Next Episode to Air">
                                    <span class="next-episode-tag">"Upcoming Episode"</span>
                                    <span class="next-episode-badge">{episode_label}</span>
                                    <span class="next-episode-title">{episode_name}</span>
                                    <span class="next-episode-air-date">{countdown_text}</span>
                                    {if let Some(p_name) = channel_or_provider {
                                        let p_display = p_name.clone();
                                        view! {
                                            <span class="next-episode-provider" data-provider=p_name>{p_display}</span>
                                        }.into_any()
                                    } else {
                                        view! { <span class="no-provider" style="display: none;" /> }.into_any()
                                    }}
                                </div>
                            }.into_any()
                        } else {
                            view! { <span class="no-next-episode" /> }.into_any()
                        }}

                        {if let Some(tagline) = detail.tagline.filter(|t| !t.trim().is_empty()) {
                            view! {
                                <p class="hero-tagline">{tagline}</p>
                            }.into_any()
                        } else {
                            view! { <span class="no-tagline" /> }.into_any()
                        }}

                        <div class="hero-actions-row">
                            {WatchlistToggle(WatchlistToggleProps {
                                show_id: show_id.clone(),
                                is_in_watchlist: resolved_watchlist,
                                on_toggle: Some(internal_toggle_cb),
                            })}
                            {IgnoreShowToggle(IgnoreShowToggleProps {
                                show_id: show_id.clone(),
                                show_title: title.clone(),
                                poster_url: poster_url_ignore,
                            })}
                            {if let Some(mark_series_cb) = on_mark_series_watched {
                                let show_id_for_series = show_id.clone();
                                let is_watched = is_series_watched.unwrap_or_else(|| Signal::derive(|| false));
                                view! {
                                    <button
                                        type="button"
                                        class=move || {
                                            if is_watched.get() {
                                                "hero-mark-series-btn btn-mark-series-watched in-watched"
                                            } else {
                                                "hero-mark-series-btn btn-mark-series-watched"
                                            }
                                        }
                                        aria-label=move || {
                                            if is_watched.get() {
                                                "Series Watched (click to unmark)"
                                            } else {
                                                "Mark Series Watched"
                                            }
                                        }
                                        on:click=move |_| mark_series_cb.run(show_id_for_series.clone())
                                    >
                                        <span class="mark-series-tick" aria-hidden="true">"✓"</span>
                                        " "
                                        <span class="mark-series-btn-text">
                                            {move || if is_watched.get() { "Series Watched" } else { "Mark Series Watched" }}
                                        </span>
                                    </button>
                                }.into_any()
                            } else {
                                view! { <span class="no-mark-series-btn" style="display: none;" /> }.into_any()
                            }}
                            {if let Some(reset_cb) = on_reset_progress {
                                let show_id_for_reset = show_id.clone();
                                view! {
                                    <button
                                        type="button"
                                        class="hero-reset-progress-btn btn-reset-progress"
                                        aria-label="Reset Watch Progress"
                                        on:click=move |_| reset_cb.run(show_id_for_reset.clone())
                                    >
                                        <span class="reset-icon" aria-hidden="true">"↺"</span>
                                        " "
                                        <span class="reset-btn-text">"Reset Progress"</span>
                                    </button>
                                }.into_any()
                            } else {
                                view! { <span class="no-reset-btn" style="display: none;" /> }.into_any()
                            }}
                            {if let Some(trailer) = trailer_opt {
                                view! {
                                    <button
                                        type="button"
                                        class="watch-trailer-btn"
                                        aria-label="Watch Trailer"
                                        on:click=move |_| show_trailer_modal.set(true)
                                    >
                                        <span class="trailer-play-icon" aria-hidden="true">"▶"</span>
                                        " "
                                        <span class="trailer-btn-text">"Watch Trailer"</span>
                                    </button>
                                    {super::trailer::TrailerModal(super::trailer::TrailerModalProps {
                                        trailer,
                                        is_open: Signal::from(show_trailer_modal),
                                        on_close: on_close_trailer,
                                    })}
                                }.into_any()
                            } else {
                                view! {
                                    <span class="trailer-btn-placeholder" style="display: none;" />
                                }.into_any()
                            }}
                        </div>

                        {if !detail.provider_links.is_empty() {
                            view! {
                                {ProviderLauncher(ProviderLauncherProps {
                                    links: detail.provider_links.clone(),
                                    launcher: browser_launcher.clone(),
                                })}
                            }.into_any()
                        } else if !detail.provider_ids.is_empty() {
                            // Fall back to minimal deep links from provider_ids
                            let fallback_links = detail.provider_ids.into_iter().map(|provider_id| {
                                let name = crate::views::show_detail::format_provider_name(&provider_id);
                                let url = format!("https://www.google.co.uk/search?q={}+watch+online", title);
                                ProviderDeepLink {
                                    provider_id,
                                    provider_name: name,
                                    icon_slug: None,
                                    url,
                                }
                            }).collect();
                            view! {
                                {ProviderLauncher(ProviderLauncherProps {
                                    links: fallback_links,
                                    launcher: browser_launcher.clone(),
                                })}
                            }.into_any()
                        } else {
                            view! { <div class="no-providers" /> }.into_any()
                        }}

                        <div class="hero-synopsis-section">
                            <h2 class="hero-synopsis-heading">"Overview"</h2>
                            <p class="hero-synopsis">{overview}</p>
                        </div>
                    </div>
                </div>
            </div>
        </section>
    }
}
