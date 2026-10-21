//! Interactive driver simulating poll updates and hover events for header status tests.

use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, HealthResponse};

use super::status::*;

/// Interactive test driver for simulating poll updates and asserting UI outcomes.
pub struct HeaderStatusInteractiveDriver {
    pub catalog: RwSignal<Option<CatalogStatusResponse>>,
    pub card_open: RwSignal<bool>,
    pub latch: RwSignal<StatusHysteresisLatch>,
    pub dot_class: RwSignal<String>,
    pub ratio_text: RwSignal<String>,
    pub tooltip_text: RwSignal<String>,
    pub pending_updates: RwSignal<u64>,
}

impl HeaderStatusInteractiveDriver {
    pub fn new(initially_connected: bool) -> Self {
        let initial_dot = if initially_connected {
            "dot-connected"
        } else {
            "dot-loading"
        };
        let initial_ratio = if initially_connected {
            "Ready"
        } else {
            "Connecting..."
        };
        Self {
            catalog: RwSignal::new(None),
            card_open: RwSignal::new(false),
            latch: RwSignal::new(StatusHysteresisLatch::with_initial(3, initially_connected)),
            dot_class: RwSignal::new(initial_dot.to_string()),
            ratio_text: RwSignal::new(initial_ratio.to_string()),
            tooltip_text: RwSignal::new("SQLite WAL Connected".to_string()),
            pending_updates: RwSignal::new(0),
        }
    }

    pub fn dispatch_poll(
        &self,
        health: Option<&HealthResponse>,
        catalog: Option<&CatalogStatusResponse>,
    ) {
        update_header_status_from_poll(
            health,
            catalog,
            self.catalog,
            self.latch,
            self.dot_class,
            self.ratio_text,
            self.tooltip_text,
            self.pending_updates,
        );
    }

    /// Simulates the pointer entering the indicator.
    pub fn hover(&self) {
        set_card_open(self.card_open, true);
    }

    /// Simulates the pointer leaving the indicator.
    pub fn unhover(&self) {
        set_card_open(self.card_open, false);
    }

    pub fn render(&self) -> String {
        HeaderStatusIndicator(HeaderStatusIndicatorProps {
            initial_health: None,
            initial_catalog: None,
            catalog: Some(self.catalog),
            card_open: Some(self.card_open),
            latch: Some(self.latch),
            dot_class: Some(self.dot_class),
            ratio_text: Some(self.ratio_text),
            tooltip_text: Some(self.tooltip_text),
            pending_updates: Some(self.pending_updates),
        })
        .into_view()
        .to_html()
    }
}
