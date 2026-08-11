# S0007: UK Release Drop Alerts & Header Notifications

## 1. STATEMENT OF INTENT
- INTENT: Provide automated UK release drop detection, in-app "Dropping Today" header banner alerts, non-intrusive toast notifications, and native OS desktop alerts.
- SCOPE: Release drop calculation engine, `GET /api/v1/dashboard` alert banner feed, native desktop notification integration (`notify-rust`), and Leptos header alert banner & toast component.
- GOAL: Highlight new UK episode drops on app launch and notify users instantly when tracked shows drop new episodes on enabled UK subscriptions.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 In-App Header Alerts & Toast Notifications
- Ubiquitous: The engine SHALL evaluate upcoming UK episode air dates (`air_date_uk`) against tracked shows and user subscriptions on application launch.
- Event-driven: WHEN a tracked show drops a new episode today in the UK on an enabled user provider, the Leptos UI SHALL render a prominent "Dropping Today" alert banner in the header with total drop count badge.
- Event-driven: WHEN a background delta sync completes, the UI SHALL display a brief toast notification (e.g. "Library Updated: 3 new episodes added") that auto-dismisses after 4 seconds.
- Unwanted: IF no tracked shows drop episodes today, the system SHALL suppress the "Dropping Today" header banner without rendering empty placeholder elements.

### 2.2 Native OS Desktop Alerts
- Event-driven: WHEN `warpstream` launches and detects new episode drops for the current date (`GB` region), the backend SHALL trigger native OS desktop notifications (macOS / Linux / Windows) via system notification services.
- Optional: WHERE the user disables native desktop alerts in `/settings`, the system SHALL suppress OS notification triggers while preserving in-app header alerts.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Dropping Today Alert Calculation]: GIVEN a tracked show dropping S02E01 today on BBC iPlayer (enabled in settings), WHEN app launches, THEN header SHALL display "Dropping Today: 1 Show" banner and trigger desktop notification.
- [Disabled Subscription Suppression]: GIVEN a show dropping S01E01 today on NOW (disabled in settings), WHEN app launches, THEN "Dropping Today" banner SHALL NOT count or display the NOW release drop.
- [Toast Auto-Dismissal]: GIVEN a sync completion toast rendered in UI, WHEN 4 seconds elapse, THEN the toast component SHALL smoothly fade out and unmount.

### 3.2 Provable Properties (Invariants)
- P-1 (Alert Accuracy Invariant): Total count in "Dropping Today" banner SHALL equal the exact number of distinct tracked shows dropping episodes on active user subscriptions for today's UK date.
- P-2 (Desktop Alert Idempotency): Native OS desktop alerts SHALL be triggered at most once per calendar day per release drop to prevent notification spam.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party SMS or email notification services.

### 4.2 Technical Constraints (RE-35)
- `notify-rust` crate for cross-platform desktop notifications.
- Leptos reactive signals for toast queue management.

### 4.3 Architectural Rationale
- Selected Approach: End-to-end vertical thin slice connecting backend release calculation engine, native desktop notification integration, and Leptos UI header alert banner + toast system.
- Alternatives Considered: Persistent popup modal (discarded due to intrusive user disruption).
- Expected Consequences: Requires OS-level notification permission on macOS/Windows.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- App launch evaluates UK drops and displays "Dropping Today" header banner when drops occur.
- Background sync completion triggers auto-dismissing toast notifications.
- All quality gates pass cleanly.
