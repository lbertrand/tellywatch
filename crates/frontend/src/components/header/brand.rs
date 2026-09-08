use leptos::prelude::*;

/// Refined SVG brand mark icon rendering at 32px with Cinematic Midnight indigo/cyan highlights.
#[component]
pub fn IconMark(
    #[prop(optional, default = 32)] size: u32,
    #[prop(optional, default = "brand-icon".to_string())] class: String,
) -> impl IntoView {
    view! {
        <svg
            class=class
            width=size.to_string()
            height=size.to_string()
            viewBox="0 0 32 32"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
            aria-hidden="true"
        >
            <rect width="32" height="32" rx="6" fill="#6366F1" />
            <path
                d="M8 10L16 22L24 10"
                stroke="#FFFFFF"
                stroke-width="3"
                stroke-linecap="round"
                stroke-linejoin="round"
            />
            <circle cx="16" cy="12" r="2" fill="#38BDF8" />
        </svg>
    }
}

/// Renders the brand logo, icon, and title section of the Header.
pub fn render_header_brand_section() -> impl IntoView {
    view! {
        <div class="brand-container">
            <IconMark size=32 class="brand-icon".to_string() />
            <img src="/warpstream-logo.png" alt="WarpStream Logo" class="brand-logo" />
            <div class="brand-text">
                <div class="brand-title-wrap">
                    <span class="brand-accent">"WARP"</span>
                    <span class="brand-title">"STREAM"</span>
                </div>
                <span class="brand-tagline">"Local-first UK TV Tracker"</span>
            </div>
        </div>
    }
}

/// Renders the search container section of the Header.
pub fn render_header_search_section() -> impl IntoView {
    view! {
        <div class="header-right">
            <div class="search-container">
                <input
                    type="search"
                    class="search-input"
                    placeholder="Search UK TV shows, channels..."
                    aria-label="Search shows"
                />
            </div>
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn icon_mark_renders_32px_svg_with_brand_colors() {
        let html = IconMark(IconMarkProps {
            size: 32,
            class: "brand-icon".to_string(),
        })
        .into_view()
        .to_html();

        assert!(html.contains("<svg"), "IconMark must render SVG element");
        assert!(
            html.contains("width=\"32\""),
            "IconMark must have 32px width"
        );
        assert!(
            html.contains("height=\"32\""),
            "IconMark must have 32px height"
        );
        assert!(
            html.contains("#6366F1") || html.contains("#6366f1"),
            "IconMark must contain Indigo accent"
        );
        assert!(
            html.contains("#38BDF8") || html.contains("#38bdf8"),
            "IconMark must contain Cyan accent"
        );
        assert!(
            html.contains("brand-icon"),
            "IconMark must contain brand-icon class"
        );

        // Custom size & class
        let html_custom = IconMark(IconMarkProps {
            size: 48,
            class: "custom-icon".to_string(),
        })
        .into_view()
        .to_html();
        assert!(html_custom.contains("width=\"48\""));
        assert!(html_custom.contains("custom-icon"));
    }

    #[test]
    fn test_render_header_brand_and_search_sections() {
        let html_brand = render_header_brand_section().into_view().to_html();
        assert!(html_brand.contains("brand-container"));
        assert!(html_brand.contains("WARP"));
        assert!(html_brand.contains("STREAM"));
        assert!(html_brand.contains("Local-first UK TV Tracker"));

        let html_search = render_header_search_section().into_view().to_html();
        assert!(html_search.contains("search-container"));
        assert!(html_search.contains("Search UK TV shows"));
    }
}
