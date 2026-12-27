use leptos::prelude::*;
use shared::models::ShowSearchResult;

#[cfg(not(target_arch = "wasm32"))]
std::thread_local! {
    static SIMULATED_URL_HASH: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static SIMULATED_DOCUMENT_TITLE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Normalizes and parses a tab name or route identifier from a URL hash string.
/// Defaults to "home" if absent, empty, or unknown, and normalizes legacy "discover" to "home".
pub fn parse_tab_from_hash(hash: &str) -> String {
    let clean = hash.trim_start_matches(['#', '/']).trim().to_lowercase();
    if clean.starts_with("show/") || clean.starts_with("shows/") || clean.starts_with("settings/") {
        return clean;
    }
    match clean.as_str() {
        "schedule" => "schedule".to_string(),
        "watchlist" => "watchlist".to_string(),
        "ignored" => "ignored".to_string(),
        "settings" => "settings".to_string(),
        "home" | "discover" | "" => "home".to_string(),
        _ => "home".to_string(),
    }
}

/// Synchronizes the browser URL location hash to `#{tab_name}`.
pub fn sync_url_hash(tab_name: &str) {
    let clean = tab_name
        .trim_start_matches(['#', '/'])
        .trim()
        .to_lowercase();
    let target = if clean.is_empty() || clean == "discover" {
        "home".to_string()
    } else {
        clean
    };
    let new_hash = format!("#{target}");

    #[cfg(target_arch = "wasm32")]
    if let Some(window) = leptos::web_sys::window() {
        let _ = window.location().set_hash(&new_hash);
    }

    #[cfg(not(target_arch = "wasm32"))]
    SIMULATED_URL_HASH.with(|cell| *cell.borrow_mut() = new_hash);
}

/// Synchronizes the browser document title (or simulated state).
pub fn sync_document_title(title: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = leptos::web_sys::window() {
        if let Some(document) = window.document() {
            document.set_title(title);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    SIMULATED_DOCUMENT_TITLE.with(|cell| *cell.borrow_mut() = title.to_string());
}

/// Retrieves the current document title (or simulated state).
pub fn get_document_title() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::web_sys::window()
            .and_then(|w| w.document())
            .map(|d| d.title())
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        SIMULATED_DOCUMENT_TITLE.with(|cell| {
            let val = cell.borrow().clone();
            if val.is_empty() {
                None
            } else {
                Some(val)
            }
        })
    }
}

/// Retrieves the current URL hash from the browser window (or simulated state).
pub fn get_current_url_hash() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::web_sys::window()
            .and_then(|w| w.location().hash().ok())
            .map(|h| {
                h.trim_start_matches('#')
                    .trim_start_matches('/')
                    .trim()
                    .to_string()
            })
            .filter(|h| !h.is_empty())
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        SIMULATED_URL_HASH.with(|cell| {
            let val = cell.borrow().clone();
            let clean = val
                .trim_start_matches('#')
                .trim_start_matches('/')
                .trim()
                .to_string();
            if clean.is_empty() {
                None
            } else {
                Some(clean)
            }
        })
    }
}

/// Sets the simulated URL hash for native unit and integration testing.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_simulated_url_hash(hash: &str) {
    SIMULATED_URL_HASH.with(|cell| {
        let clean = hash
            .trim_start_matches('#')
            .trim_start_matches('/')
            .trim()
            .to_string();
        if clean.is_empty() {
            cell.borrow_mut().clear();
        } else {
            *cell.borrow_mut() = format!("#{clean}");
        }
    });
}

#[cfg(target_arch = "wasm32")]
pub fn set_simulated_url_hash(hash: &str) {
    sync_url_hash(hash);
}

/// Pure handler for browser hashchange events, updating active tab and modal state.
pub fn handle_app_hash_change(
    hash: &str,
    active_tab: RwSignal<String>,
    _show_settings: RwSignal<bool>,
) {
    let tab = parse_tab_from_hash(hash);
    active_tab.set(tab.clone());
    sync_url_hash(&tab);
}

/// Handles tab selection inside the main App shell.
pub fn handle_app_tab_select(
    tab: String,
    active_tab: RwSignal<String>,
    _show_settings: RwSignal<bool>,
) {
    let clean = tab.trim_start_matches(['#', '/']).trim().to_string();
    let normalized = if clean.eq_ignore_ascii_case("discover") || clean.is_empty() {
        "home".to_string()
    } else {
        clean
    };
    active_tab.set(normalized.clone());
    sync_url_hash(&normalized);
}

/// Handles closing the settings modal and resetting active tab if currently on settings.
pub fn handle_app_settings_close(_active_tab: RwSignal<String>, show_settings: RwSignal<bool>) {
    show_settings.set(false);
}

/// Handles configuration completion inside the App shell.
pub fn handle_app_configured(is_configured: RwSignal<bool>) {
    is_configured.set(true);
}

/// Handles search query updates inside the App shell.
pub fn handle_app_search(
    query: String,
    search_query: RwSignal<String>,
    on_search: Option<Callback<String>>,
) {
    search_query.set(query.clone());
    if let Some(callback) = on_search {
        callback.run(query);
    }
}

/// Handles selecting a show from the search dropdown, updating navigation to `#show/{id}`.
pub fn handle_app_select_show(
    show: ShowSearchResult,
    active_tab: RwSignal<String>,
    is_dropdown_open: RwSignal<bool>,
    selected_show: Option<RwSignal<Option<ShowSearchResult>>>,
    _search_query: Option<RwSignal<String>>,
) {
    if let Some(sig) = selected_show {
        sig.set(Some(show.clone()));
    }
    is_dropdown_open.set(false);
    let nav_target = format!("show/{}", show.id);
    active_tab.set(nav_target.clone());
    sync_url_hash(&nav_target);
}
