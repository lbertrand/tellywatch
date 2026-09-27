use leptos::prelude::*;

/// Refined SVG brand mark icon rendering at 32px with faithful bold vector TV and antenna icon.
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
            <defs>
                <linearGradient id="tvGlowB" x1="0%" y1="100%" x2="100%" y2="0%">
                    <stop offset="0%" stop-color="#818CF8" />
                    <stop offset="70%" stop-color="#38BDF8" />
                </linearGradient>
                <linearGradient id="wGlowB" x1="0%" y1="0%" x2="100%" y2="100%">
                    <stop offset="0%" stop-color="#E0F2FE" />
                    <stop offset="60%" stop-color="#38BDF8" />
                </linearGradient>
                <filter id="neonBlurB" x="-20%" y="-20%" width="140%" height="140%">
                    <feDropShadow dx="0" dy="0" stdDeviation="0.6" flood-color="#38BDF8" flood-opacity="0.6" />
                </filter>
            </defs>

            <rect width="32" height="32" rx="7.5" fill="#0B0F19" />
            <rect x="0.5" y="0.5" width="31" height="31" rx="7" stroke="#1E293B" stroke-width="0.8" />

            <rect x="4" y="11.5" width="24" height="16" rx="4.5" stroke="url(#tvGlowB)" stroke-width="2.2" filter="url(#neonBlurB)" />

            <path d="M 13 8.5 L 16 11.5 L 19 8.5" stroke="#7DD3FC" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />

            <path
                d="M 8 7 L 11.2 22.5 L 16 15.5 L 20.8 22.5 L 24 7"
                stroke="url(#wGlowB)"
                stroke-width="2.2"
                stroke-linecap="round"
                stroke-linejoin="round"
                filter="url(#neonBlurB)"
            />
        </svg>
    }
}

/// Renders the brand logo, icon, and title section of the Header.
pub fn render_header_brand_section() -> impl IntoView {
    view! {
        <div class="brand-container">
            <IconMark size=32 class="brand-icon".to_string() />
            <img src="/tellywatch-logo.png" alt="TellyWatch Logo" class="brand-logo" />
            <div class="brand-text">
                <div class="brand-title-wrap">
                    <span class="brand-accent">"TELLY"</span>
                    <span class="brand-title">"WATCH"</span>
                </div>
                <span class="brand-tagline">"Local-First TV Series Tracker"</span>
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
            html.contains("#818CF8") || html.contains("#818cf8"),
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
        assert!(html_brand.contains("TELLY"));
        assert!(html_brand.contains("WATCH"));
        assert!(html_brand.contains("Local-First TV Series Tracker"));
        assert!(html_brand.contains("tellywatch-logo.png"));

        let html_search = render_header_search_section().into_view().to_html();
        assert!(html_search.contains("search-container"));
        assert!(html_search.contains("Search UK TV shows"));
    }
}
