//! Utility helpers and system integrations.

pub mod browser;
pub mod date;

pub use browser::*;
pub use date::{format_next_episode_countdown, format_upcoming_drop, is_future_or_today};
