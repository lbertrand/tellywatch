use leptos::prelude::*;

#[component]
pub fn Header() -> impl IntoView {
    view! {
        <header class="midnight-header">
            <div class="header-left">
                <div class="brand-container">
                    <img src="/warpstream-logo.png" alt="WarpStream Logo" class="brand-logo" />
                    <div class="brand-text">
                        <div class="brand-title-wrap">
                            <span class="brand-accent">"WARP"</span>
                            <span class="brand-title">"STREAM"</span>
                        </div>
                        <span class="brand-tagline">"Local-first UK TV Tracker"</span>
                    </div>
                </div>
                <nav class="nav-tabs" aria-label="Main Navigation">
                    <a href="#discover" class="nav-tab active">"Discover"</a>
                    <a href="#schedule" class="nav-tab">"Schedule"</a>
                    <a href="#watchlist" class="nav-tab">"Watchlist"</a>
                    <a href="#settings" class="nav-tab">"Settings"</a>
                </nav>
            </div>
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
        </header>
    }
}
