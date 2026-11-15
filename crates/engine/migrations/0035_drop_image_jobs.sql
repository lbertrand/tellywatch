-- Migration 0035: Drop image_jobs table in favor of direct TMDB CDN image serving
DROP TABLE IF EXISTS image_jobs;
