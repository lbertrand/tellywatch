use leptos::prelude::*;
use shared::models::ShowSearchResult;

#[cfg(not(target_arch = "wasm32"))]
use super::router::set_simulated_url_hash;
use super::router::{
    get_current_url_hash, handle_app_configured, handle_app_hash_change, handle_app_search,
    handle_app_select_show, handle_app_settings_close, handle_app_tab_select,
};
use super::{App, AppProps};

/// Interactive test driver for simulating UI actions and DOM events on the App shell.
pub struct AppInteractiveDriver {
    pub is_configured: RwSignal<bool>,
    pub active_tab: RwSignal<String>,
    pub show_settings: RwSignal<bool>,
    pub search_query: RwSignal<String>,
    pub search_results: RwSignal<Vec<ShowSearchResult>>,
    pub is_dropdown_open: RwSignal<bool>,
    pub is_searching: RwSignal<bool>,
    pub search_error: RwSignal<Option<String>>,
    pub selected_show: RwSignal<Option<ShowSearchResult>>,
    pub on_tab_select: Callback<String>,
    pub on_settings_close: Callback<()>,
    pub on_configured: Callback<()>,
    pub on_open_settings: Callback<()>,
    pub on_search: Callback<String>,
    pub on_select_show: Callback<ShowSearchResult>,
}

impl AppInteractiveDriver {
    pub fn new(initial_configured: bool, initial_show_settings: bool, initial_tab: &str) -> Self {
        let is_configured = RwSignal::new(initial_configured);
        let active_tab = RwSignal::new(initial_tab.to_string());
        let show_settings = RwSignal::new(initial_show_settings);
        let search_query = RwSignal::new(String::new());
        let search_results = RwSignal::new(Vec::new());
        let is_dropdown_open = RwSignal::new(false);
        let is_searching = RwSignal::new(false);
        let search_error = RwSignal::new(None);
        let selected_show = RwSignal::new(None);

        let on_tab_select = Callback::new(move |tab: String| {
            handle_app_tab_select(tab, active_tab, show_settings);
        });

        let on_settings_close = Callback::new(move |()| {
            handle_app_settings_close(active_tab, show_settings);
        });

        let on_configured = Callback::new(move |()| {
            handle_app_configured(is_configured);
        });

        let on_open_settings = Callback::new(move |()| {
            show_settings.set(true);
        });

        let on_search = Callback::new(move |query: String| {
            handle_app_search(query, search_query, None);
        });

        let on_select_show = Callback::new(move |show: ShowSearchResult| {
            handle_app_select_show(
                show,
                active_tab,
                is_dropdown_open,
                Some(selected_show),
                Some(search_query),
            );
        });

        Self {
            is_configured,
            active_tab,
            show_settings,
            search_query,
            search_results,
            is_dropdown_open,
            is_searching,
            search_error,
            selected_show,
            on_tab_select,
            on_settings_close,
            on_configured,
            on_open_settings,
            on_search,
            on_select_show,
        }
    }

    /// Dispatches a tab selection event or interactive trigger.
    pub fn select_tab(&self, tab_name: &str) {
        if matches!(
            tab_name.to_lowercase().as_str(),
            "gear" | "settings-gear-btn" | ".settings-gear-btn"
        ) {
            self.click_gear_button();
            return;
        }
        let tab = match tab_name.to_lowercase().as_str() {
            "schedule" | "a[href=\"#schedule\"]" | "#schedule" => "schedule",
            "watchlist" | "a[href=\"#watchlist\"]" | "#watchlist" => "watchlist",
            "ignored" | "a[href=\"#ignored\"]" | "#ignored" => "ignored",
            "settings" | "a[href=\"#settings\"]" | "#settings" => "settings",
            _ => "home",
        };
        self.on_tab_select.run(tab.to_string());
    }

    /// Dispatches clicking the settings gear button to open the settings modal.
    pub fn click_gear_button(&self) {
        self.on_open_settings.run(());
    }

    /// Dispatches a trigger to open the TMDB settings modal.
    pub fn trigger_update_tmdb_key(&self) {
        self.on_open_settings.run(());
    }

    /// Dispatches a close modal event from settings.
    pub fn dispatch_settings_close(&self) {
        self.on_settings_close.run(());
    }

    /// Dispatches a configuration complete event.
    pub fn dispatch_configured(&self) {
        self.on_configured.run(());
    }

    /// Dispatches a simulated search query to the driver.
    pub fn dispatch_search(&self, query: &str) {
        self.on_search.run(query.to_string());
    }

    /// Dispatches search results to the driver and opens the dropdown.
    pub fn dispatch_search_results(&self, results: Vec<ShowSearchResult>) {
        self.search_results.set(results);
        self.is_dropdown_open.set(true);
    }

    /// Sets searching / loading state.
    pub fn set_searching(&self, searching: bool) {
        self.is_searching.set(searching);
        if searching {
            self.is_dropdown_open.set(true);
        }
    }

    /// Dispatches a simulated search error to the driver.
    pub fn dispatch_search_error(&self, err: &str) {
        self.search_error.set(Some(err.to_string()));
        self.is_dropdown_open.set(true);
    }

    /// Clears any search error.
    pub fn clear_search_error(&self) {
        self.search_error.set(None);
    }

    /// Selects a show from search results and navigates to it.
    pub fn select_show_result(&self, show: ShowSearchResult) {
        self.on_select_show.run(show);
    }

    /// Checks if search dropdown is visible.
    pub fn is_dropdown_visible(&self) -> bool {
        self.is_dropdown_open.get()
    }

    /// Gets current search results.
    pub fn current_search_results(&self) -> Vec<ShowSearchResult> {
        self.search_results.get()
    }

    /// Gets current selected show.
    pub fn current_selected_show(&self) -> Option<ShowSearchResult> {
        self.selected_show.get()
    }

    /// Gets the current search query string.
    pub fn current_search_query(&self) -> String {
        self.search_query.get()
    }

    /// Dispatches a simulated hashchange event to the driver.
    pub fn dispatch_hash_change(&self, hash: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        set_simulated_url_hash(hash);
        handle_app_hash_change(hash, self.active_tab, self.show_settings);
    }

    /// Gets the current URL hash.
    pub fn current_url_hash(&self) -> Option<String> {
        get_current_url_hash()
    }

    /// Renders the App component view to HTML bound to the driver's reactive signals.
    pub fn render(&self) -> String {
        App(AppProps {
            initial_configured: None,
            initial_show_settings: None,
            initial_active_tab: None,
            active_tab: Some(self.active_tab),
            show_settings: Some(self.show_settings),
            is_configured: Some(self.is_configured),
            search_query: Some(self.search_query),
            on_search: Some(self.on_search),
        })
        .into_view()
        .to_html()
    }
}
