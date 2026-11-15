-- Migration 0033: Add last_delta_sweep_at column to catalog_sync_metadata
ALTER TABLE catalog_sync_metadata ADD COLUMN last_delta_sweep_at TEXT;
