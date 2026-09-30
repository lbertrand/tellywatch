-- Migration 0006: Add poster_cached flag to shows table

ALTER TABLE shows ADD COLUMN poster_cached INTEGER NOT NULL DEFAULT 0;
