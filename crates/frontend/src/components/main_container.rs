use leptos::prelude::*;

#[component]
pub fn MainContainer() -> impl IntoView {
    view! {
        <main class="midnight-main">
            <section class="welcome-hero">
                <div class="welcome-hero-content">
                    <h1 class="hero-title">"Track UK TV Without Compromise"</h1>
                    <p class="hero-subtitle">
                        "WarpStream is a high-performance, local-first UK TV tracker. Discover live TV guides, build your personalized watchlists, and manage broadcast schedules across UK channels with private, on-device SQLite storage."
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
}
