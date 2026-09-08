# S0010: In-App Playable Trailer Modal & Video Gallery

## 1. STATEMENT OF INTENT
- INTENT: Integrate TMDB video trailer metadata to render responsive, embedded YouTube video trailer modals on show detail pages and expanded Bobble cards.
- SCOPE: `show_videos` table, `GET /api/v1/shows/:id/videos` REST API endpoint, Leptos trailer play button component, and modal iframe player with keyboard and focus trapping.
- GOAL: Allow users to watch official YouTube trailers and teasers directly in the browser without leaving WarpStream.
- CLOSED LOOP (RE-79): User clicks "Watch Trailer" on show detail or Bobble card -> Query video metadata from `/api/v1/shows/:id/videos` -> Format privacy-enhanced YouTube embed iframe (`youtube-nocookie.com`) -> Mount interactive video modal with focus trapping and playback controls.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL store and serve sanitized YouTube video trailer keys for show entries via `GET /api/v1/shows/:id/videos`.
- Event-driven: WHEN a user clicks "Watch Trailer" on a show detail hero banner or Bobble card, the Leptos UI SHALL open a cinematic video modal embedding the official YouTube trailer iframe.
- State-driven: WHILE the trailer modal is active, keyboard events (`Escape`) SHALL close the modal and pause media playback immediately.
- Unwanted: IF no official trailer exists for a show on TMDB, the system SHALL suppress the "Watch Trailer" button to prevent empty modal popups.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN show metadata is first synchronized, the engine SHALL fetch and cache available trailer and teaser video keys.
- Ubiquitous: The system SHALL provide persistent access on show detail views to inspect available video clips and trailer variations.
- State-driven: WHILE video player iframe is loading, the UI SHALL display a loading skeleton and disable background scrolling.
- Unwanted: IF embedded iframe playback fails or is blocked by browser permissions, the system SHALL display an actionable error message with a "Watch on YouTube" external link fallback.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability via a "Watch Trailer" action button and an overlay modal component on `/shows/:id`.
- State-driven: WHILE a show has no trailers (Empty State), the system SHALL omit the "Watch Trailer" button entirely rather than displaying a disabled state.
- State-driven: WHILE the trailer modal is initializing the iframe (Loading State), the system SHALL dim the application backdrop and render a shimmering skeleton loader in the center of the modal.
- Event-driven: WHEN the iframe loads successfully, the system SHALL render the Populated State containing the interactive YouTube player, trapping keyboard focus within the modal.
- Unwanted: IF the video cannot be played or iframe is blocked, the system SHALL render an Actionable Error State inside the modal offering an "Open in YouTube" external link fallback.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream` and navigates to the dashboard.
2. Step 2 (Navigation): User clicks a poster to navigate to `/shows/:id`.
3. Step 3 (Initial Observation): User observes the "Watch Trailer" button on the hero banner.
4. Step 4 (Execution): User clicks the "Watch Trailer" button.
5. Step 5 (Final Observation): User observes the background dim, scroll lock engage, and the trailer modal open playing the YouTube embed. Pressing `Escape` successfully closes the modal.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Trailer Modal Escape Dismissal]: GIVEN active trailer modal playing video, WHEN user presses Escape key, THEN modal SHALL close instantly, stop iframe audio, and restore body scroll.
- [Missing Trailer Button Suppression]: GIVEN a show with 0 trailer records in database, WHEN rendering show detail banner, THEN the "Watch Trailer" button SHALL NOT be rendered.
- [External Link Fallback]: GIVEN an iframe loading error in video modal, WHEN error event fires, THEN the UI SHALL render a "Open in YouTube" button opening the trailer in a new tab.

### 3.2 Provable Properties (Invariants)
- P-1 (Video Sanitize Invariant): YouTube embed URLs SHALL be strictly formatted (`https://www.youtube-nocookie.com/embed/{key}`) to enforce user privacy.
- P-2 (Modal Body Scroll Lock Invariant): While the video trailer modal is mounted, `document.body` scroll SHALL be locked.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Hosting or proxying raw MP4 video streams directly or downloading local video files.

### 4.2 Technical Constraints (RE-35)
- YouTube privacy-enhanced embed endpoint (`youtube-nocookie.com`).
- WebAPI `KeyboardEvent` listeners for Escape key handling.

### 4.3 Architectural Rationale
- Selected Approach: Embedded responsive iframe player using privacy-enhanced YouTube domain combined with Leptos reactive modal component.
- Alternatives Considered: Direct redirection to YouTube in a new tab (discarded due to disruptive context switching).
- Expected Consequences: Requires external network connectivity to YouTube's CDN for video playback.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- Clicking "Watch Trailer" opens modal and plays YouTube trailer.
- Escape key or backdrop click closes modal immediately with clean audio cutoff.
- All quality gates pass cleanly.