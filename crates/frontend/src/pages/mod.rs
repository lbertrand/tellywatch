//! Application page views.

pub mod home;
pub mod show_detail;

pub use home::{
    calculate_drag_scroll_position, calculate_scroll_step, compute_row_dom_id,
    compute_scroll_container_aria_label, consume_drag_click_suppression, dispatch_card_navigation,
    dispatch_watchlist_action, fetch_dashboard_data, get_container_scroll_left, handle_home_retry,
    handle_scroll_keydown, handle_scroll_next, handle_scroll_pointer_down,
    handle_scroll_pointer_leave, handle_scroll_pointer_move, handle_scroll_pointer_up,
    handle_scroll_prev, is_drag_threshold_exceeded, key_to_scroll_delta, make_card_click_handler,
    make_watchlist_toggle_handler, scroll_container_by, scroll_container_to, DashboardState,
    DragClickSuppression, DragScrollState, HomeInteractiveDriver, HomeView, HomeViewProps,
    HorizontalRow, HorizontalRowDriver, HorizontalRowProps, ScrollDirection, DEFAULT_SCROLL_STEP,
    DRAG_THRESHOLD,
};
pub use show_detail::{BbfcBadge, HeroBanner, ProviderLauncher, ShowDetailPage, WatchlistToggle};
