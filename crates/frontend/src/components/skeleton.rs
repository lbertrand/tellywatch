//! Shimmering skeleton placeholders enforcing 2:3 aspect ratio for zero layout shift (CLS).

use leptos::prelude::*;

/// Shimmering skeleton placeholder card enforcing strict 2:3 aspect ratio to prevent CLS.
#[component]
pub fn ScheduleSkeleton() -> impl IntoView {
    view! {
        <div class="skeleton-card aspect-[2/3]" aria-hidden="true">
            <div class="skeleton-shimmer" />
        </div>
    }
}

/// Renders a grid of shimmering skeleton cards to prevent layout shift during async loading.
#[component]
pub fn ScheduleSkeletonGrid(#[prop(default = 6)] count: usize) -> impl IntoView {
    view! {
        <div class="schedule-grid" aria-label="UK TV Schedule Loading" aria-busy="true">
            {(0..count).map(|_| {
                view! { <ScheduleSkeleton /> }
            }).collect_view()}
        </div>
    }
}
