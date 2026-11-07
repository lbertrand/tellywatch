use leptos::prelude::*;

#[component]
pub fn MainContainer() -> impl IntoView {
    view! {
        <main class="midnight-main">
            <section class="welcome-hero">
                <div class="welcome-hero-content">
                    <h1 class="hero-title">"Track UK TV Without Compromise"</h1>
                    <p class="hero-subtitle">
                        "TellyWatch is a high-performance, local-first UK TV tracker. Discover live TV guides, build your personalized watchlists, and manage broadcast schedules across UK channels with private, on-device SQLite storage."
                    </p>
                    <div class="hero-actions">
                        <a href="#discover" class="hero-btn hero-btn-primary">"Discover Shows"</a>
                        <a href="#schedule" class="hero-btn hero-btn-secondary">"View TV Schedule"</a>
                    </div>
                </div>
                <div class="hero-features-grid">
                    <div class="feature-card">
                        <div class="feature-icon">"📺"</div>
                        <h3 class="feature-title">"UK Channels & EPG"</h3>
                        <p class="feature-desc">"Comprehensive electronic programme guides for Freeview, Freesat, and UK linear networks."</p>
                    </div>
                    <div class="feature-card">
                        <div class="feature-icon">"🔒"</div>
                        <h3 class="feature-title">"Local-First Privacy"</h3>
                        <p class="feature-desc">"Zero telemetry, no required cloud accounts. All your data stays in your local SQLite engine."</p>
                    </div>
                    <div class="feature-card">
                        <div class="feature-icon">"⚡"</div>
                        <h3 class="feature-title">"Instant Search"</h3>
                        <p class="feature-desc">"Blazing fast local indexing and sub-millisecond query responses powered by Rust and WASM."</p>
                    </div>
                </div>
            </section>
            <crate::pages::HomeView />
        </main>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn renders_main_container_elements() {
        let html = MainContainer().into_view().to_html();
        assert!(html.contains("midnight-main"));
        assert!(html.contains("welcome-hero"));
        assert!(html.contains("Track UK TV Without Compromise"));
        assert!(html.contains("Freeview, Freesat"));
        assert!(html.contains("Local-First Privacy"));
        assert!(html.contains("Instant Search"));
    }

    #[test]
    fn renders_hero_buttons_and_feature_cards() {
        let html = MainContainer().into_view().to_html();
        assert!(html.contains("href=\"#discover\""));
        assert!(html.contains("hero-btn hero-btn-primary"));
        assert!(html.contains("Discover Shows"));
        assert!(html.contains("href=\"#schedule\""));
        assert!(html.contains("hero-btn hero-btn-secondary"));
        assert!(html.contains("View TV Schedule"));
        assert!(html.contains("hero-features-grid"));
        assert!(html.contains("feature-card"));
        assert!(html.contains("feature-icon"));
        assert!(html.contains("feature-title"));
        assert!(html.contains("feature-desc"));
        assert!(html.contains("Zero telemetry"));
        assert!(html.contains("sub-millisecond"));
    }

    #[test]
    fn renders_main_container_structure_and_semantic_tags() {
        let html = MainContainer().into_view().to_html();
        assert!(html.contains("<main"));
        assert!(html.contains("</main>"));
        assert!(html.contains("<section"));
        assert!(html.contains("</section>"));
        assert!(html.contains("<h1"));
        assert!(html.contains("</h1>"));
        assert!(html.contains("<h3"));
        assert!(html.contains("</h3>"));
        assert!(html.contains("welcome-hero-content"));
    }

    #[test]
    fn main_container_props_instantiation() {
        let html = MainContainer().into_view().to_html();
        assert!(html.contains("Track UK TV Without Compromise"));
        assert!(html.contains("welcome-hero"));
    }
}
