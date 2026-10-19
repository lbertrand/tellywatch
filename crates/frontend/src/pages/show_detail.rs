//! Show Detail page component mounting HeroBanner Media Hub,
//! poster art, BBFC badge, UK streaming links, synopsis, and season accordions.

pub mod hero;
pub mod seasons;
pub mod trailer;

use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{RichShowDetail, SeasonDetail};

pub use hero::{
    compute_watchlist_toggle_action, execute_watchlist_toggle, handle_internal_watchlist_toggle,
    handle_provider_click, request_add_to_watchlist, request_remove_from_watchlist,
    resolve_backdrop_url, BbfcBadge, HeroBanner, ProviderLauncher, WatchlistToggle,
};
pub use seasons::{
    compute_episode_toggle_action, execute_episode_toggle, request_toggle_episode_watch,
    EpisodeRow, SeasonAccordion, SeasonAccordionItem,
};
pub use trailer::{format_youtube_nocookie_embed_url, TrailerModal};

/// Renders the show detail page content given detail and optional seasons.
pub fn render_show_detail_content(
    fallback_id: &str,
    show_id: &str,
    detail_opt: Option<RichShowDetail>,
    seasons_opt: Option<Vec<SeasonDetail>>,
) -> impl IntoView {
    match detail_opt {
        Some(detail) => {
            let seasons = seasons_opt.unwrap_or_default();
            view! {
                <HeroBanner detail=detail />
                <SeasonAccordion show_id=show_id.to_string() seasons=seasons />
            }
            .into_any()
        }
        None => view! {
            <section class="show-hero show-detail-empty">
                <h1 class="show-title">"Show Details"</h1>
                <span class="show-id-badge">{fallback_id.to_string()}</span>
                <p class="show-empty-message">"Loading show metadata or title not found in local catalog."</p>
                <a href="#discover" class="btn-primary-return">"Return to Catalog"</a>
            </section>
        }
        .into_any(),
    }
}

/// Main Show Detail page component.
#[component]
pub fn ShowDetailPage(
    show_id: String,
    #[prop(optional)] initial_detail: Option<RichShowDetail>,
    #[prop(optional)] initial_seasons: Option<Vec<SeasonDetail>>,
) -> impl IntoView {
    let show_id_badge = show_id.clone();
    let show_id_nav = show_id.clone();
    let show_id_acc = show_id.clone();

    if let Some(detail) = initial_detail.as_ref() {
        if detail.id.is_empty() && detail.title.is_empty() {
            let fallback_id = show_id.clone();
            return view! {
                <main class="midnight-main show-detail-container" data-show-id=show_id>
                    <div class="show-detail-nav">
                        <a href="#discover" class="detail-back-link">
                            <span class="back-arrow" aria-hidden="true">"←"</span>
                            <span class="back-label">"Back to Catalog"</span>
                        </a>
                        <div class="detail-breadcrumbs">
                            <span class="detail-eyebrow">"Show Details"</span>
                            <span class="show-id-badge">{fallback_id.clone()}</span>
                        </div>
                    </div>
                    <section class="show-hero show-detail-empty">
                        <h1 class="show-title">"Show Details"</h1>
                        <span class="show-id-badge">{fallback_id}</span>
                        <p class="show-empty-message">"Loading show metadata or title not found in local catalog."</p>
                        <a href="#discover" class="btn-primary-return">"Return to Catalog"</a>
                    </section>
                </main>
            }
            .into_any();
        }
    }

    if let (Some(detail), Some(seasons)) = (initial_detail.clone(), initial_seasons.clone()) {
        return view! {
            <main class="midnight-main show-detail-container" data-show-id=show_id.clone()>
                <div class="show-detail-nav">
                    <a href="#discover" class="detail-back-link">
                        <span class="back-arrow" aria-hidden="true">"←"</span>
                        <span class="back-label">"Back to Catalog"</span>
                    </a>
                    <div class="detail-breadcrumbs">
                        <span class="detail-eyebrow">"Show Details"</span>
                        <span class="show-id-badge">{show_id_nav.clone()}</span>
                    </div>
                </div>
                {render_show_detail_content(&show_id_nav, &show_id_acc, Some(detail), Some(seasons))}
            </main>
        }
        .into_any();
    }

    let show_id_for_seasons = show_id.clone();
    let seasons_resource = LocalResource::new(move || {
        let id = show_id_for_seasons.clone();
        let init = initial_seasons.clone();
        async move {
            if let Some(s) = init {
                return Some(s);
            }
            let url = format!("/api/v1/shows/{id}/seasons");
            match Request::get(&url).send().await {
                Ok(res) if res.ok() => res.json::<Vec<SeasonDetail>>().await.ok(),
                _ => None,
            }
        }
    });

    if let Some(detail) = initial_detail {
        let show_id_inner = show_id.clone();
        return view! {
            <main class="midnight-main show-detail-container" data-show-id=show_id>
                <div class="show-detail-nav">
                    <a href="#discover" class="detail-back-link">
                        <span class="back-arrow" aria-hidden="true">"←"</span>
                        <span class="back-label">"Back to Catalog"</span>
                    </a>
                    <div class="detail-breadcrumbs">
                        <span class="detail-eyebrow">"Show Details"</span>
                        <span class="show-id-badge">{show_id_nav}</span>
                    </div>
                </div>
                <HeroBanner detail=detail />
                <Suspense fallback=move || view! { <div class="seasons-loading" /> }>
                    {move || {
                        let seasons = seasons_resource.get().flatten().unwrap_or_default();
                        view! {
                            <SeasonAccordion show_id=show_id_inner.clone() seasons=seasons />
                        }
                    }}
                </Suspense>
            </main>
        }
        .into_any();
    }

    let show_id_for_fetch = show_id.clone();
    let fallback_id_1 = show_id.clone();
    let fallback_id_2 = show_id.clone();

    let detail_resource = LocalResource::new(move || {
        let id = show_id_for_fetch.clone();
        async move {
            let url = format!("/api/v1/shows/{id}");
            match Request::get(&url).send().await {
                Ok(res) if res.ok() => res.json::<RichShowDetail>().await.ok(),
                _ => None,
            }
        }
    });

    // Reactive polling effect for unhydrated shows
    #[cfg(target_arch = "wasm32")]
    {
        let detail_res = detail_resource;
        let seasons_res = seasons_resource;
        Effect::new(move |_| {
            if let Some(Some(detail)) = detail_res.get() {
                let is_unhydrated = detail.status.is_none()
                    && detail.backdrop_url.is_none()
                    && detail.trailer.is_none();
                if is_unhydrated {
                    leptos::prelude::set_timeout(
                        move || {
                            detail_res.refetch();
                            seasons_res.refetch();
                        },
                        std::time::Duration::from_millis(300),
                    );
                }
            }
        });
    }

    view! {
        <main class="midnight-main show-detail-container" data-show-id=show_id>
            <div class="show-detail-nav">
                <a href="#discover" class="detail-back-link">
                    <span class="back-arrow" aria-hidden="true">"←"</span>
                    <span class="back-label">"Back to Catalog"</span>
                </a>
                <div class="detail-breadcrumbs">
                    <span class="detail-eyebrow">"Show Details"</span>
                    <span class="show-id-badge">{show_id_badge}</span>
                </div>
            </div>

            <Suspense fallback=move || {
                let fallback_id = fallback_id_1.clone();
                view! {
                    <section class="show-hero show-detail-skeleton">
                        <div class="show-detail-grid">
                            <div class="show-detail-poster-col">
                                <div class="show-detail-poster-skeleton aspect-[2/3]" />
                            </div>
                            <div class="show-detail-info-col">
                                <h1 class="show-title">"Show Details"</h1>
                                <span class="show-id-badge">{fallback_id}</span>
                            </div>
                        </div>
                    </section>
                }
            }>
                {move || {
                    let fallback_id = fallback_id_2.clone();
                    let show_id_for_acc = show_id_acc.clone();
                    render_show_detail_content(
                        &fallback_id,
                        &show_id_for_acc,
                        detail_resource.get().flatten(),
                        seasons_resource.get().flatten(),
                    )
                }}
            </Suspense>
        </main>
    }
    .into_any()
}
