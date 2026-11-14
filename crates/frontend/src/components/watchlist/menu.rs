//! Floating 3-dot secondary action menu rendered on the card.

use leptos::prelude::*;
use shared::models::ShowProgress;

use super::api::handle_reset_progress;
#[cfg(target_arch = "wasm32")]
use super::api::{request_mark_season_watched, request_reset_progress};

/// Dispatches reset progress and isolates event propagation from triggering card navigation.
pub fn handle_menu_reset_click(
    show_id: &str,
    on_reset_progress: Option<&Callback<String>>,
    on_card_click: Option<&Callback<String>>,
    stop_propagation: bool,
) -> bool {
    let handled = handle_reset_progress(show_id, on_reset_progress);
    if !stop_propagation {
        if let Some(callback) = on_card_click {
            callback.run(show_id.to_string());
        }
    }
    handled
}

/// Resets progress metrics in local signal (watched_episodes = 0, percentage = 0.0, is_completed = false).
pub fn reset_local_show_progress(progress_signal: RwSignal<ShowProgress>) {
    progress_signal.update(|progress| {
        progress.watched_episodes = 0;
        progress.percentage = 0.0;
        progress.is_completed = false;
    });
}

/// Floating 3-dot secondary action menu rendered on the card.
#[component]
pub fn WatchlistCardMenu(
    #[prop(into)] show_id: String,
    #[prop(into)] show_title: String,
    progress_signal: RwSignal<ShowProgress>,
    #[prop(optional)] on_reset_progress: Option<Callback<String>>,
    #[prop(optional)] initial_open: Option<bool>,
) -> impl IntoView {
    let is_open = RwSignal::new(initial_open.unwrap_or(false));
    let id_reset = show_id.clone();
    let title_aria = show_title.clone();

    let toggle_menu = move |event: leptos::web_sys::MouseEvent| {
        event.stop_propagation();
        is_open.update(|open| *open = !*open);
    };

    let on_mouse_leave = move |_| {
        is_open.set(false);
    };

    let handle_reset = move |event: leptos::web_sys::MouseEvent| {
        event.stop_propagation();
        is_open.set(false);
        handle_reset_progress(&id_reset, on_reset_progress.as_ref());
        reset_local_show_progress(progress_signal);
        #[cfg(target_arch = "wasm32")]
        {
            let id_clone = id_reset.clone();
            leptos::task::spawn_local(async move {
                if let Ok(updated) = request_reset_progress(&id_clone).await {
                    progress_signal.set(updated);
                }
            });
        }
    };

    #[cfg(target_arch = "wasm32")]
    let show_id_season = show_id.clone();

    view! {
        <div
            class="watchlist-card-menu"
            role="menu"
            on:mouseleave=on_mouse_leave
        >
            <button
                type="button"
                class="watchlist-card-menu-trigger menu-3dot-btn"
                aria-label=format!("Options for {}", title_aria)
                aria-expanded=move || if is_open.get() { "true" } else { "false" }
                on:click=toggle_menu
            >
                "⋮"
            </button>
            <div
                class=move || {
                    if is_open.get() {
                        "watchlist-menu-dropdown is-open"
                    } else {
                        "watchlist-menu-dropdown is-hidden"
                    }
                }
            >
                <button
                    type="button"
                    class="watchlist-menu-item watchlist-reset-btn btn-reset-progress"
                    aria-label=format!("Reset progress for {}", show_title)
                    on:click=handle_reset
                >
                    "Reset Progress"
                </button>
                {
                    #[cfg(target_arch = "wasm32")]
                    let season_show_id = show_id_season.clone();
                    let season_title = show_title.clone();
                    move || {
                        let progress = progress_signal.get();
                        if progress.watched_episodes == 0 {
                            #[cfg(target_arch = "wasm32")]
                            let season_show_id_clone = season_show_id.clone();
                            let handle_season_click = move |event: leptos::web_sys::MouseEvent| {
                                event.stop_propagation();
                                is_open.set(false);
                                #[cfg(target_arch = "wasm32")]
                                {
                                    let id_clone = season_show_id_clone.clone();
                                    leptos::task::spawn_local(async move {
                                        if let Ok(updated) = request_mark_season_watched(&id_clone, 1).await {
                                            progress_signal.set(updated);
                                        }
                                    });
                                }
                            };
                            view! {
                                <button
                                    type="button"
                                    class="watchlist-menu-item watchlist-season-btn btn-mark-season-watched"
                                    aria-label=format!("Mark Season 1 Watched for {}", season_title)
                                    on:click=handle_season_click
                                >
                                    "Mark S1 Watched"
                                </button>
                            }.into_any()
                        } else {
                            view! { <span class="season-already-watched" /> }.into_any()
                        }
                    }
                }
            </div>
        </div>
    }
}
