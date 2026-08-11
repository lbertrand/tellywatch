# S0010: In-App Playable Trailer Modal & Video Gallery

## 1. STATEMENT OF INTENT
- INTENT: Integrate TMDB video trailer metadata to render responsive, embedded YouTube video trailer modals on show detail pages and expanded Bobble cards.
- SCOPE: Video metadata schema, `GET /api/v1/shows/:id/videos` REST API endpoint, Leptos trailer play button component, and modal iframe player.
- GOAL: Allow users to watch official YouTube trailers and teasers directly in the browser without leaving WarpStream.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Video Fetching & Modal Player
- Event-driven: WHEN a user clicks "Watch Trailer" on a show detail hero banner or Bobble card, the Leptos UI SHALL open a cinematic video modal embedding the official YouTube trailer iframe.
- State-driven: WHILE the trailer modal is active, keyboard events (`Escape`) SHALL close the modal and pause media playback immediately.
- Unwanted: IF no official trailer exists for a show on TMDB, the system SHALL suppress the "Watch Trailer" button to prevent empty modal popups.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Trailer Modal Escape Dismissal]: GIVEN active trailer modal playing video, WHEN user presses Escape key, THEN modal SHALL close instantly and stop iframe audio.

### 3.2 Provable Properties (Invariants)
- P-1 (Video Sanitize Invariant): YouTube embed URLs SHALL be strictly formatted (`https://www.youtube-nocookie.com/embed/{key}`) to enforce privacy.

## 4. BOUNDARIES & CONSTRAINTS
- Non-Goal: Hosting or proxying raw MP4 video streams directly.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Clicking "Watch Trailer" opens modal and plays YouTube trailer.
- All quality gates pass cleanly.
