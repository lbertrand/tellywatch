//! Rich show detail view rendering local catalog metadata, 2:3 poster art, and UK streaming availability.

use crate::components::header::dropdown::resolve_poster_url;
use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::ShowSearchResult;

/// Poster component rendering a 2:3 aspect ratio high-res image or clean fallback silhouette.
#[component]
pub fn ShowDetailPoster(poster_url: Option<String>, #[prop(into)] title: String) -> impl IntoView {
    let resolved = poster_url
        .filter(|u| !u.trim().is_empty() && u.trim() != "none")
        .map(|u| resolve_poster_url(&u))
        .filter(|u| !u.is_empty());

    view! {
        <div class="show-detail-poster-wrapper aspect-[2/3]">
            {if let Some(src) = resolved {
                view! {
                    <img
                        class="show-detail-poster-img"
                        src=src
                        alt=title.clone()
                        loading="eager"
                        decoding="async"
                    />
                }.into_any()
            } else {
                view! {
                    <div class="show-detail-poster-fallback">
                        <svg
                            class="show-detail-fallback-icon"
                            viewBox="0 0 24 24"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="1.5"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            aria-hidden="true"
                        >
                            <rect x="2" y="7" width="20" height="15" rx="2" ry="2" />
                            <polyline points="17 2 12 7 7 2" />
                        </svg>
                        <span class="show-detail-fallback-title">{title}</span>
                    </div>
                }.into_any()
            }}
        </div>
    }
}

/// Formats a provider ID into a human-friendly UK brand name.
pub fn format_provider_name(id: &str) -> String {
    let trimmed = id.trim();
    let lower = trimmed.to_ascii_lowercase().replace(['-', ' '], "_");
    match lower.as_str() {
        "bbc_iplayer" => "BBC iPlayer".to_string(),
        "itvx" => "ITVX".to_string(),
        "channel4" | "channel_4" => "Channel 4".to_string(),
        "sky_tv" | "sky" => "Sky TV".to_string(),
        "netflix_uk" | "netflix" => "Netflix UK".to_string(),
        "disney_plus_uk" | "disney_plus" => "Disney+ UK".to_string(),
        "amazon_prime_uk" | "prime_video_uk" | "prime_video" => "Prime Video UK".to_string(),
        "apple_tv_plus" | "apple_tv" => "Apple TV+".to_string(),
        "now_tv" | "now" => "NOW".to_string(),
        "paramount_plus_uk" | "paramount_plus" => "Paramount+ UK".to_string(),
        _ => trimmed
            .replace(['_', '-'], " ")
            .split_whitespace()
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    None => String::new(),
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Content section for a loaded show displaying poster, title, metadata badges, providers, and overview.
#[component]
pub fn ShowDetailContent(show: ShowSearchResult) -> impl IntoView {
    let title = show.title.clone();
    let overview = show.overview.clone().unwrap_or_else(|| {
        "No synopsis available for this title in the local catalog.".to_string()
    });
    let year_str = show.release_year.map(|y| y.to_string());
    let pop_str = show
        .popularity
        .filter(|p| *p > 0.0)
        .map(|p| format!("{p:.1}"));
    let providers = show.provider_ids.clone();

    view! {
        <article class="show-detail-card">
            <div class="show-detail-grid">
                <div class="show-detail-poster-col">
                    <ShowDetailPoster
                        poster_url=show.poster_url.clone()
                        title=title.clone()
                    />
                </div>
                <div class="show-detail-info-col">
                    <div class="show-header-area">
                        <h1 class="show-title">{title.clone()}</h1>
                        <div class="show-meta-chips">
                            {if let Some(year) = year_str {
                                view! {
                                    <span class="meta-badge year-badge">{year}</span>
                                }.into_any()
                            } else {
                                view! { <span class="badge-none" /> }.into_any()
                            }}
                            {if let Some(pop) = pop_str {
                                view! {
                                    <span class="meta-badge popularity-badge">
                                        <span class="star-icon" aria-hidden="true">"★"</span>
                                        <span class="pop-score">{pop}</span>
                                        <span class="pop-label">"Popularity"</span>
                                    </span>
                                }.into_any()
                            } else {
                                view! { <span class="badge-none" /> }.into_any()
                            }}
                            <span class="show-id-badge" title="Catalog ID">{show.id.clone()}</span>
                        </div>
                    </div>

                    {if !providers.is_empty() {
                        view! {
                            <div class="show-providers-area">
                                <h3 class="meta-section-label">"UK Streaming & Broadcast"</h3>
                                <div class="provider-badges-list">
                                    {providers.into_iter().map(|pid| {
                                        let name = format_provider_name(&pid);
                                        let class_name = format!("provider-badge badge-{pid}");
                                        view! {
                                            <span class=class_name>{name}</span>
                                        }
                                    }).collect_view()}
                                </div>
                            </div>
                        }.into_any()
                    } else {
                        view! { <div class="no-providers" /> }.into_any()
                    }}

                    <div class="show-overview-area">
                        <h2 class="overview-heading">"Overview"</h2>
                        <p class="show-overview">{overview}</p>
                    </div>
                </div>
            </div>
        </article>
    }
}

/// Cinematic show detail view presenting full catalog metadata.
#[component]
pub fn ShowDetailView(
    show_id: String,
    #[prop(optional)] initial_show: Option<ShowSearchResult>,
) -> impl IntoView {
    let show_id_badge = show_id.clone();
    let show_id_nav = show_id.clone();

    if let Some(show) = initial_show {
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
                <ShowDetailContent show=show />
            </main>
        }
        .into_any();
    }

    let show_id_for_fetch = show_id.clone();
    let fallback_id_1 = show_id.clone();
    let fallback_id_2 = show_id.clone();

    let show_resource = LocalResource::new(move || {
        let id = show_id_for_fetch.clone();
        async move {
            let url = format!("/api/v1/shows/{id}");
            match Request::get(&url).send().await {
                Ok(res) if res.ok() => res.json::<ShowSearchResult>().await.ok(),
                _ => None,
            }
        }
    });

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
                    match show_resource.get().flatten() {
                        Some(show) => view! {
                            <ShowDetailContent show=show />
                        }.into_any(),
                        None => view! {
                            <section class="show-hero show-detail-empty">
                                <h1 class="show-title">"Show Details"</h1>
                                <span class="show-id-badge">{fallback_id}</span>
                                <p class="show-empty-message">"Loading show metadata or title not found in local catalog."</p>
                                <a href="#discover" class="btn-primary-return">"Return to Catalog"</a>
                            </section>
                        }.into_any(),
                    }
                }}
            </Suspense>
        </main>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_provider_name_maps_canonical_uk_platforms() {
        assert_eq!(format_provider_name("bbc_iplayer"), "BBC iPlayer");
        assert_eq!(format_provider_name("itvx"), "ITVX");
        assert_eq!(format_provider_name("channel4"), "Channel 4");
        assert_eq!(format_provider_name("sky_tv"), "Sky TV");
        assert_eq!(format_provider_name("netflix_uk"), "Netflix UK");
        assert_eq!(format_provider_name("apple_tv_plus"), "Apple TV+");
        assert_eq!(format_provider_name("amazon_prime_uk"), "Prime Video UK");
        assert_eq!(format_provider_name("now_tv"), "NOW");
    }

    #[test]
    fn format_provider_name_formats_unknown_keys_gracefully() {
        assert_eq!(format_provider_name("britbox_uk"), "Britbox Uk");
        assert_eq!(format_provider_name("channel-5"), "Channel 5");
    }

    #[test]
    fn show_detail_poster_renders_image_when_url_present() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = ShowDetailPoster(ShowDetailPosterProps {
            poster_url: Some("/api/v1/images/posters/test.jpg".into()),
            title: "Doctor Who".into(),
        })
        .into_view()
        .to_html();

        assert!(html.contains("<img"));
        assert!(html.contains("src=\"/api/v1/images/posters/test.jpg\""));
        assert!(html.contains("alt=\"Doctor Who\""));
    }

    #[test]
    fn show_detail_poster_renders_fallback_silhouette_when_missing() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = ShowDetailPoster(ShowDetailPosterProps {
            poster_url: None,
            title: "Doctor Who".into(),
        })
        .into_view()
        .to_html();

        assert!(!html.contains("<img"));
        assert!(html.contains("show-detail-poster-fallback"));
        assert!(html.contains("Doctor Who"));
    }

    #[test]
    fn show_detail_view_renders_all_metadata_points_synchronously() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let show = ShowSearchResult {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            release_year: Some(2022),
            overview: Some("British espionage drama following MI5 rejects.".into()),
            poster_url: Some("/api/v1/images/posters/slow_horses.jpg".into()),
            provider_ids: vec!["apple_tv_plus".into()],
            popularity: Some(145.2),
            imdb_id: None,
            tvdb_id: None,
        };

        let html = ShowDetailView(ShowDetailViewProps {
            show_id: "slow-horses".into(),
            initial_show: Some(show),
        })
        .into_view()
        .to_html();

        assert!(html.contains("show-detail-container"));
        assert!(html.contains("data-show-id=\"slow-horses\""));
        assert!(html.contains("Show Details"));
        assert!(html.contains("Slow Horses"));
        assert!(html.contains("2022"));
        assert!(html.contains("145.2"));
        assert!(html.contains("Popularity"));
        assert!(html.contains("Apple TV+"));
        assert!(html.contains("British espionage drama following MI5 rejects."));
        assert!(html.contains("Back to Catalog"));
    }
}
