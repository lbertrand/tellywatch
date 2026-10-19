//! Privacy YouTube trailer modal embedding videos exclusively via youtube-nocookie.com.

use leptos::prelude::*;
use shared::models::TrailerMetadata;

#[cfg(target_arch = "wasm32")]
use leptos::web_sys::wasm_bindgen::JsCast;

/// Formats a trailer video key into a privacy-respecting YouTube embed URL with autoplay enabled.
pub fn format_youtube_nocookie_embed_url(key: &str) -> String {
    format!("https://www.youtube-nocookie.com/embed/{key}?autoplay=1")
}

/// Accessible modal dialog component displaying a privacy-respecting YouTube trailer embed.
#[component]
pub fn TrailerModal(
    trailer: TrailerMetadata,
    #[prop(into)] is_open: Signal<bool>,
    on_close: Callback<()>,
) -> impl IntoView {
    let embed_url = format_youtube_nocookie_embed_url(&trailer.key);
    let title = trailer.name.clone();
    let aria_label = format!("Trailer: {}", trailer.name);

    #[cfg(target_arch = "wasm32")]
    {
        let handle = window_event_listener(
            leptos::ev::keydown,
            move |ev: leptos::web_sys::KeyboardEvent| {
                if ev.key() == "Escape" && is_open.get() {
                    on_close.run(());
                }
            },
        );
        on_cleanup(move || drop(handle));
    }

    view! {
        {move || {
            if is_open.get() {
                let on_close_click = on_close;
                let on_close_backdrop = on_close;
                let modal_title = title.clone();
                let modal_aria = aria_label.clone();
                let src_url = embed_url.clone();

                view! {
                    <div
                        class="trailer-modal-overlay"
                        role="dialog"
                        aria-modal="true"
                        aria-label=modal_aria
                        on:click=move |_ev: leptos::web_sys::MouseEvent| {
                            #[cfg(target_arch = "wasm32")]
                            if let Some(target) = _ev.target() {
                                if let Ok(elem) = target.dyn_into::<leptos::web_sys::Element>() {
                                    if elem.class_list().contains("trailer-modal-overlay") {
                                        on_close_backdrop.run(());
                                    }
                                }
                            }
                            #[cfg(not(target_arch = "wasm32"))]
                            let _ = &on_close_backdrop;
                        }
                    >
                        <div class="trailer-modal-content">
                            <div class="trailer-modal-header">
                                <h3 class="trailer-modal-title">{modal_title.clone()}</h3>
                                <button
                                    type="button"
                                    class="trailer-modal-close-btn trailer-modal-close"
                                    aria-label="Close trailer"
                                    on:click=move |_| on_close_click.run(())
                                >
                                    "✕"
                                </button>
                            </div>
                            <div class="trailer-modal-video-wrapper aspect-video">
                                <iframe
                                    class="trailer-iframe"
                                    src=src_url
                                    title=modal_title
                                    allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
                                    allowfullscreen=true
                                />
                            </div>
                        </div>
                    </div>
                }.into_any()
            } else {
                view! {
                    <span class="trailer-modal-closed" style="display: none;" />
                }.into_any()
            }
        }}
    }
}
