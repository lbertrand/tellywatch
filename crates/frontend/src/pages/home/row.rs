//! Horizontal scroll row component for dashboard feeds with smooth navigation.

use crate::components::skeleton::ScheduleSkeleton;
use leptos::prelude::*;

/// Horizontal scroll row component displaying pure cards or skeleton placeholders.
#[component]
pub fn HorizontalRow(
    #[prop(into)] title: String,
    #[prop(into, optional)] row_id: Option<String>,
    #[prop(optional)] is_loading: bool,
    #[prop(default = 5)] skeleton_count: usize,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let row_dom_id = row_id
        .clone()
        .unwrap_or_else(|| title.to_lowercase().replace(' ', "-"));

    let row_title = title.clone();
    let scroll_label = format!("{title} scroll container");

    view! {
        <section
            class="horizontal-row"
            id=row_dom_id.clone()
            aria-label=row_title.clone()
        >
            <div class="row-header">
                <h2 class="row-title">{row_title.clone()}</h2>
                <div class="row-controls" aria-hidden="true">
                    <button
                        type="button"
                        class="scroll-btn scroll-prev"
                        aria-label=format!("Scroll {title} left")
                        tabindex="-1"
                    >
                        "‹"
                    </button>
                    <button
                        type="button"
                        class="scroll-btn scroll-next"
                        aria-label=format!("Scroll {title} right")
                        tabindex="-1"
                    >
                        "›"
                    </button>
                </div>
            </div>

            <div
                class="scroll-container"
                tabindex="0"
                role="region"
                aria-label=scroll_label
            >
                {if is_loading {
                    view! {
                        <div class="row-skeletons" style="display: flex; gap: 1rem; width: 100%;">
                            {(0..skeleton_count).map(|_| {
                                view! {
                                    <div class="scroll-card-wrapper">
                                        <ScheduleSkeleton />
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                } else if let Some(ch) = children {
                    ch().into_any()
                } else {
                    view! { <div class="empty-row" /> }.into_any()
                }}
            </div>
        </section>
    }
}
