use leptos::prelude::*;

#[component]
pub fn MainContainer() -> impl IntoView {
    view! {
        <main class="midnight-main">
            <section class="dashboard-hero">
                <h2>"Workspace Dashboard"</h2>
                <p class="hero-description">"Standalone Execution Shell initialized."</p>
            </section>
        </main>
    }
}
