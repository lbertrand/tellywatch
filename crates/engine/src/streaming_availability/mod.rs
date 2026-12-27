pub mod client;

pub use client::{
    StreamingAvailabilityClient, DEFAULT_MOTN_BASE_URL, RAPIDAPI_MOTN_BASE_URL,
    STREAMING_AVAILABILITY_COOLDOWN_SECS,
};
