//! Show detail sub-components and UK streaming provider formatting helpers.

use crate::components::header::dropdown::resolve_poster_url;
use leptos::prelude::*;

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
        "channel5" | "channel_5" | "5" | "my5" => "Channel 5".to_string(),
        "uktv_play" | "u" => "UKTV Play".to_string(),
        "sky_tv" | "sky" => "Sky TV".to_string(),
        "netflix_uk" | "netflix" => "Netflix UK".to_string(),
        "disney_plus_uk" | "disney_plus" => "Disney+ UK".to_string(),
        "amazon_prime_uk" | "prime_video_uk" | "prime_video" => "Prime Video UK".to_string(),
        "apple_tv_plus" | "apple_tv" => "Apple TV+".to_string(),
        "now_tv" | "now" => "NOW".to_string(),
        "paramount_plus_uk" | "paramount_plus" => "Paramount+ UK".to_string(),
        "hbo_max" | "max" => "HBO Max".to_string(),
        "discovery_plus" | "discovery" => "Discovery+".to_string(),
        "mgm_plus" | "mgm" => "MGM+".to_string(),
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
        assert_eq!(format_provider_name("hbo_max"), "HBO Max");
        assert_eq!(format_provider_name("max"), "HBO Max");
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
            poster_url: Some("https://image.tmdb.org/t/p/w500/test.jpg".into()),
            title: "Doctor Who".into(),
        })
        .into_view()
        .to_html();

        assert!(html.contains("<img"));
        assert!(html.contains("src=\"https://image.tmdb.org/t/p/w500/test.jpg\""));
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
}
