//! Day-grouped calendar agenda section for UK TV premieres and upcoming drops.

use std::collections::BTreeMap;

use leptos::prelude::*;
use shared::models::UpcomingDropCard;

use crate::components::card::{PureShowCard, PureShowCardProps, WatchlistAction};
use crate::pages::home::state::{IgnoreAction, IgnoreShowCallbackContext};
use crate::utils::date::{calendar_date_badge, CalendarDateBadge};

/// A single calendar day's grouped drops and formatted date tile metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarDayGroup {
    pub badge: CalendarDateBadge,
    pub drops: Vec<UpcomingDropCard>,
}

/// Active selection state for a calendar agenda section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarSelection {
    Day(String),
    All,
}

/// Groups upcoming drop cards chronologically by `air_date`, skipping empty days.
/// Within each day, watchlist-prioritized items appear first, followed by `air_time` and `show_title`.
pub fn group_drops_by_date(drops: &[UpcomingDropCard]) -> Vec<CalendarDayGroup> {
    let mut grouped: BTreeMap<String, Vec<UpcomingDropCard>> = BTreeMap::new();
    for drop in drops {
        let key = drop.air_date.trim();
        let date_key = if key.is_empty() {
            "TBA".to_string()
        } else {
            key.to_string()
        };
        grouped.entry(date_key).or_default().push(drop.clone());
    }

    grouped
        .into_iter()
        .map(|(iso_date, mut day_drops)| {
            day_drops.sort_by(|a, b| {
                b.is_prioritized()
                    .cmp(&a.is_prioritized())
                    .then_with(|| a.air_time.as_deref().cmp(&b.air_time.as_deref()))
                    .then_with(|| {
                        a.show_title
                            .to_ascii_lowercase()
                            .cmp(&b.show_title.to_ascii_lowercase())
                    })
            });
            CalendarDayGroup {
                badge: calendar_date_badge(&iso_date),
                drops: day_drops,
            }
        })
        .collect()
}

/// Formats a human-readable heading for the currently selected day panel.
fn format_selected_day_heading(badge: &CalendarDateBadge) -> String {
    if badge.iso_date == "TBA" || badge.month.is_empty() {
        return "TBA".to_string();
    }
    let date_part = format!("{}, {} {}", badge.weekday, badge.day, badge.month);
    match badge.relative_label.as_deref() {
        Some(rel) => format!("{rel} • {date_part}"),
        None => date_part,
    }
}

/// Renders a single upcoming-drop card inside `.calendar-card-wrapper`.
fn render_drop_card(
    drop: &UpcomingDropCard,
    on_card_click: Callback<String>,
    on_watchlist_toggle: Callback<WatchlistAction>,
) -> impl IntoView {
    let show_id = drop
        .show_id
        .clone()
        .unwrap_or_else(|| drop.show_title.clone());
    let id_clone = show_id.clone();
    let drop_subtitle = if drop.drop_subtitle.trim().is_empty() {
        drop.air_date.clone()
    } else {
        drop.drop_subtitle.clone()
    };
    let click_cb = Callback::new(move |clicked_id: String| {
        let target = if clicked_id.trim().is_empty() {
            id_clone.clone()
        } else {
            clicked_id
        };
        on_card_click.run(target);
    });
    let card_view = PureShowCard(PureShowCardProps {
        id: show_id.clone(),
        title: drop.show_title.clone(),
        poster_url: drop.poster_url.clone(),
        provider_name: Some(drop.provider_name.clone()),
        provider_id: Some(drop.provider_id.clone()),
        provider_ids: None,
        season_count: None,
        up_next: None,
        upcoming_drop: Some(drop_subtitle),
        progress_percentage: None,
        in_watchlist: Some(drop.in_watchlist),
        is_ended: None,
        availability_badge: None,
        on_watchlist_toggle: Some(on_watchlist_toggle),
        on_click: Some(click_cb),
    });

    let ignore_ctx = use_context::<IgnoreShowCallbackContext>();
    let ignore_show_id = drop.show_id.clone();
    let ignore_title = drop.show_title.clone();
    let ignore_poster = drop.poster_url.clone();

    view! {
        <div class="calendar-card-wrapper" data-show-id=show_id>
            {card_view}
            {ignore_ctx.map(|ctx| {
                let aria = format!("Ignore {}", ignore_title);
                view! {
                    <button
                        type="button"
                        class="ignore-show-btn"
                        aria-label=aria
                        title="Ignore show (hide from Home & Schedule)"
                        on:click=move |ev: leptos::web_sys::MouseEvent| {
                            ev.stop_propagation();
                            ctx.0.run(IgnoreAction {
                                show_id: ignore_show_id.clone(),
                                title: ignore_title.clone(),
                                poster_url: ignore_poster.clone(),
                            });
                        }
                    >
                        "⊘"
                    </button>
                }
            })}
        </div>
    }
}

/// Renders a compact horizontal date-tile strip for `New Series Premieres` or `Upcoming Drops`,
/// with the first day selected by default and an `All` toggle to expand every day.
#[component]
pub fn CalendarAgendaSection(
    title: String,
    section_id: String,
    drops: Vec<UpcomingDropCard>,
    on_card_click: Callback<String>,
    on_watchlist_toggle: Callback<WatchlistAction>,
    #[prop(optional)] initial_selection: Option<CalendarSelection>,
) -> impl IntoView {
    let total_drops = drops.len();
    let groups = group_drops_by_date(&drops);
    let day_count = groups.len();
    let first_date = groups.first().map(|g| g.badge.iso_date.clone());
    let default_selection = initial_selection.unwrap_or_else(|| {
        first_date
            .clone()
            .map(CalendarSelection::Day)
            .unwrap_or(CalendarSelection::All)
    });
    let selection = RwSignal::new(default_selection);
    let groups_stored = StoredValue::new(groups.clone());

    let count_label = format!(
        "{total_drops} {} across {day_count} {}",
        if total_drops == 1 { "show" } else { "shows" },
        if day_count == 1 { "day" } else { "days" }
    );
    let title_aria = title.clone();
    let toggle_first_date = first_date.clone();

    view! {
        <section class="calendar-agenda-section" id=section_id aria-label=title_aria>
            <div class="calendar-section-header row-header">
                <h2 class="row-title">{title}</h2>
                <div class="calendar-section-controls">
                    <span class="calendar-section-meta">{count_label}</span>
                    {(day_count > 1).then(|| {
                        let fallback_date = toggle_first_date.clone();
                        view! {
                            <button
                                type="button"
                                data-action="toggle-all"
                                class=move || {
                                    if selection.get() == CalendarSelection::All {
                                        "calendar-all-toggle calendar-all-toggle--active"
                                    } else {
                                        "calendar-all-toggle"
                                    }
                                }
                                aria-pressed=move || {
                                    if selection.get() == CalendarSelection::All {
                                        "true"
                                    } else {
                                        "false"
                                    }
                                }
                                on:click=move |_| {
                                    if selection.get() == CalendarSelection::All {
                                        if let Some(ref first) = fallback_date {
                                            selection.set(CalendarSelection::Day(first.clone()));
                                        }
                                    } else {
                                        selection.set(CalendarSelection::All);
                                    }
                                }
                            >
                                "All"
                            </button>
                        }
                    })}
                </div>
            </div>

            <div class="calendar-date-strip" role="tablist">
                {groups.into_iter().map(|group| {
                    let iso_date = group.badge.iso_date.clone();
                    let is_today = group.badge.relative_label.as_deref() == Some("Today");
                    let month = group.badge.month.clone();
                    let day = group.badge.day.clone();
                    let weekday = group.badge.weekday.clone();
                    let relative_pill = group.badge.relative_label.clone();
                    let drop_count = group.drops.len();
                    let count_aria = format!(
                        "{drop_count} {}",
                        if drop_count == 1 { "show" } else { "shows" }
                    );

                    let class_iso = iso_date.clone();
                    let aria_iso = iso_date.clone();
                    let click_iso = iso_date.clone();

                    view! {
                        <button
                            type="button"
                            role="tab"
                            data-date=iso_date
                            class=move || {
                                let is_active =
                                    matches!(selection.get(), CalendarSelection::Day(ref d) if d == &class_iso);
                                match (is_today, is_active) {
                                    (true, true) => "calendar-date-tile calendar-date-tile--today calendar-date-tile--active",
                                    (true, false) => "calendar-date-tile calendar-date-tile--today",
                                    (false, true) => "calendar-date-tile calendar-date-tile--active",
                                    (false, false) => "calendar-date-tile",
                                }
                            }
                            aria-selected=move || {
                                if matches!(selection.get(), CalendarSelection::Day(ref d) if d == &aria_iso) {
                                    "true"
                                } else {
                                    "false"
                                }
                            }
                            on:click=move |_| {
                                selection.set(CalendarSelection::Day(click_iso.clone()));
                            }
                        >
                            <span class="calendar-date-month">{month}</span>
                            <span class="calendar-date-day">{day}</span>
                            <span class="calendar-date-weekday">{weekday}</span>
                            <span class="calendar-date-count" aria-label=count_aria>{drop_count}</span>
                            {relative_pill.map(|label| view! {
                                <span class="calendar-relative-pill">{label}</span>
                            })}
                        </button>
                    }
                }).collect_view()}
            </div>

            {move || {
                let all_groups = groups_stored.get_value();
                match selection.get() {
                    CalendarSelection::Day(ref selected_iso) => {
                        let active_group = all_groups
                            .iter()
                            .find(|g| &g.badge.iso_date == selected_iso)
                            .or_else(|| all_groups.first())
                            .cloned();

                        active_group.map(|group| {
                            let selected_date = group.badge.iso_date.clone();
                            let heading = format_selected_day_heading(&group.badge);
                            let day_show_count = group.drops.len();
                            let day_count_text = format!(
                                "{day_show_count} {}",
                                if day_show_count == 1 { "show" } else { "shows" }
                            );
                            view! {
                                <div
                                    class="calendar-selected-day-panel"
                                    role="tabpanel"
                                    data-selected-date=selected_date
                                >
                                    <div class="calendar-selected-day-header">
                                        <span class="calendar-selected-day-title">{heading}</span>
                                        <span class="calendar-selected-day-count">{day_count_text}</span>
                                    </div>
                                    <div class="calendar-day-cards">
                                        {group.drops.iter().map(|drop| {
                                            render_drop_card(drop, on_card_click, on_watchlist_toggle)
                                        }).collect_view()}
                                    </div>
                                </div>
                            }
                        }).into_any()
                    }
                    CalendarSelection::All => {
                        view! {
                            <div class="calendar-agenda-list">
                                {all_groups.into_iter().map(|group| {
                                    let is_today = group.badge.relative_label.as_deref() == Some("Today");
                                    let tile_class = if is_today {
                                        "calendar-date-tile calendar-date-tile--static calendar-date-tile--today"
                                    } else {
                                        "calendar-date-tile calendar-date-tile--static"
                                    };
                                    let iso_date = group.badge.iso_date.clone();
                                    let month = group.badge.month.clone();
                                    let day = group.badge.day.clone();
                                    let weekday = group.badge.weekday.clone();
                                    let relative_pill = group.badge.relative_label.clone();

                                    view! {
                                        <div class="calendar-day-row" data-date=iso_date>
                                            <div class=tile_class>
                                                <span class="calendar-date-month">{month}</span>
                                                <span class="calendar-date-day">{day}</span>
                                                <span class="calendar-date-weekday">{weekday}</span>
                                                {relative_pill.map(|label| view! {
                                                    <span class="calendar-relative-pill">{label}</span>
                                                })}
                                            </div>
                                            <div class="calendar-day-cards">
                                                {group.drops.iter().map(|drop| {
                                                    render_drop_card(drop, on_card_click, on_watchlist_toggle)
                                                }).collect_view()}
                                            </div>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }
                }
            }}
        </section>
    }
}
