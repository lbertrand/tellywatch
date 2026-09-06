pub mod client;
pub mod mock;

pub use client::{map_network_to_uk_provider, TvMazeClient};
pub use mock::MockScheduleProvider;
