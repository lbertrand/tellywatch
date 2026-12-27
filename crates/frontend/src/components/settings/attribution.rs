use leptos::prelude::*;

/// Official legal attribution footer rendering TMDB logo, TVmaze attribution link, and mandatory disclaimer.
#[component]
pub fn AttributionFooter() -> impl IntoView {
    view! {
        <footer class="settings-modal-footer attribution-footer" aria-label="Legal Attribution & Credits">
            <div class="attribution-tmdb-brand">
                <svg
                    class="tmdb-logo"
                    viewBox="0 0 185 20"
                    width="120"
                    height="16"
                    fill="none"
                    xmlns="http://www.w3.org/2000/svg"
                    aria-label="TMDB Logo"
                    role="img"
                >
                    <title>"The Movie Database (TMDB) Logo"</title>
                    <rect width="185" height="20" rx="4" fill="#01B4E4" />
                    <text x="12" y="14" fill="#0D253F" font-family="system-ui, -apple-system, sans-serif" font-weight="900" font-size="12" letter-spacing="1">"THE MOVIE DB"</text>
                </svg>
                <p class="tmdb-disclaimer">
                    "This product uses the TMDB API but is not endorsed or certified by TMDB."
                </p>
            </div>
            <div class="attribution-sources">
                <span class="attribution-tvmaze">
                    "Schedule metadata provided by "
                    <a
                        href="https://www.tvmaze.com"
                        target="_blank"
                        rel="noopener noreferrer"
                        class="attribution-link tvmaze-attribution"
                    >
                        "TVmaze"
                    </a>
                    " under "
                    <a
                        href="https://creativecommons.org/licenses/by-sa/4.0/"
                        target="_blank"
                        rel="noopener noreferrer"
                        class="attribution-link tvmaze-license"
                    >
                        "CC BY-SA 4.0"
                    </a>
                    "."
                </span>
                <span class="attribution-justwatch">
                    "Streaming availability data powered by JustWatch."
                </span>
                <span class="attribution-motn">
                    "Upcoming streaming releases provided by "
                    <a
                        href="https://www.movieofthenight.com/about/api"
                        target="_blank"
                        rel="noopener noreferrer"
                        class="attribution-link motn-attribution"
                    >
                        "Movie of the Night Streaming Availability API"
                    </a>
                    "."
                </span>
            </div>
        </footer>
    }
}
