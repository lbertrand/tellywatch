//! Views and page-level routes for the TellyWatch frontend application.

pub mod schedule;
pub mod show_detail;

pub use schedule::{
    handle_toast_dismiss, ScheduleCard, ScheduleInteractiveDriver, ScheduleToast, ScheduleView,
    DEFAULT_PARTIAL_SCHEDULE_WARNING,
};
pub use show_detail::{format_provider_name, ShowDetailPoster, ShowDetailView};
