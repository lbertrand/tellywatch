use leptos::prelude::*;

#[component]
pub fn Header() -> impl IntoView {
    view! {
        <header class="midnight-header">
            <div class="brand-container">
                <span class="brand-accent">"WARP"</span>
                <span class="brand-title">"STREAM"</span>
            </div>
            <p class="brand-tagline">"High-Performance Stream Analytics Engine"</p>
        </header>
    }
}
