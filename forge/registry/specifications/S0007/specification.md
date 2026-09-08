# S0007: UK Release Drop Alerts & Header Notifications

## 1. STATEMENT OF INTENT
- INTENT: Provide automated UK release drop detection, in-app "Dropping Today" header banner alerts, non-intrusive toast notifications, and native OS desktop alerts.
- SCOPE: Release drop calculation engine, `GET /api/v1/dashboard` alert banner feed, native desktop notification integration (`notify-rust`), and Leptos header alert banner & toast component.
- GOAL: Highlight new UK episode drops on app launch and notify users instantly when tracked shows drop new episodes on enabled UK subscriptions.
- CLOSED LOOP (RE-79): Sync worker detects today's UK episode release -> Evaluate show tracking status and active user UK subscriptions in SQLite -> Filter drop count and payload -> Mount "Dropping Today" header banner in Leptos UI and dispatch desktop notification.

## 2. FUNCTIONAL REQUIREMENTS (EARS) (RE-19)

### 2.1 Core Capabilities
- Ubiquitous: The engine SHALL evaluate upcoming UK episode air dates (`air_date_uk`) against tracked shows and user subscriptions on application launch and after sync cycles.
- Event-driven: WHEN a tracked show drops a new episode today in the UK on an enabled user provider, the Leptos UI SHALL render a prominent "Dropping Today" alert banner in the header with total drop count badge.
- Event-driven: WHEN `warpstream` launches and detects new episode drops for the current date (`GB` region), the backend SHALL trigger native OS desktop notifications via system notification services.
- Optional: WHERE the user disables native desktop alerts in `/settings`, the system SHALL suppress OS notification triggers while preserving in-app header alerts.
- Unwanted: IF no tracked shows drop episodes today, the system SHALL suppress the "Dropping Today" header banner without rendering empty placeholder elements.

### 2.2 Operational Lifecycle (RE-80)
- Event-driven: WHEN the user first launches the application, the system SHALL prompt for desktop notification permissions if supported by the host OS.
- Ubiquitous: The system SHALL provide persistent access in `/settings` to toggle desktop notifications, quiet hours, and alert sound preferences.
- State-driven: WHILE viewing the top header, the system SHALL display an interactive bell notification badge indicating the number of unread drop alerts.
- Unwanted: IF the user dismisses an alert banner or clears all notifications, the system SHALL persist dismissal state in SQLite and avoid re-alerting for the same episode drop.

### 2.3 Observable Presentation & Four-State Surface (RE-79, RE-81)
- Ubiquitous: The system SHALL present this capability in the global navigation header (`/`) via the "Dropping Today" alert banner.
- State-driven: WHILE there are no new drops (Empty State), the system SHALL hide the alert banner entirely without leaving blank layout space.
- State-driven: WHILE loading drop evaluations on boot, the system SHALL display a subtle loading indicator on the bell icon.
- Event-driven: WHEN drops are detected (Populated State), the system SHALL render a high-visibility banner spanning the header width indicating the count of drops and providing a "View Drops" action button.
- Unwanted: IF desktop notification dispatch fails, the system SHALL silently fallback to in-app banners and log the error without disrupting the UI.

### 2.4 End-to-End User Verification Walkthrough (RE-79, RE-80)
1. Step 1 (Cold Launch): User boots application `warpstream`.
2. Step 2 (Navigation): User views the main dashboard header.
3. Step 3 (Initial Observation): User observes the "Dropping Today" banner mounting dynamically based on today's UK schedule.
4. Step 4 (Execution): User clicks the banner.
5. Step 5 (Final Observation): User observes the dashboard feed filter to display only today's releases.

## 3. VERIFICATION-FIRST DESIGN (RE-20)

### 3.1 Edge Case Catalog
- [Dropping Today Alert Calculation]: GIVEN a tracked show dropping S02E01 today on BBC iPlayer (enabled in settings), WHEN app launches, THEN header SHALL display "Dropping Today: 1 Show" banner and trigger desktop notification.
- [Disabled Subscription Suppression]: GIVEN a show dropping S01E01 today on NOW (disabled in settings), WHEN app launches, THEN "Dropping Today" banner SHALL NOT count or display the NOW release drop.
- [Toast Auto-Dismissal]: GIVEN a sync completion toast rendered in UI, WHEN 4 seconds elapse, THEN the toast component SHALL smoothly fade out and unmount.
- [Alert Notification Dismissal]: GIVEN an active "Dropping Today" header alert, WHEN user clicks "Dismiss All", THEN the banner SHALL unmount and badge count SHALL reset to zero.

### 3.2 Provable Properties (Invariants)
- P-1 (Alert Accuracy Invariant): Total count in "Dropping Today" banner SHALL equal the exact number of distinct tracked shows dropping episodes on active user subscriptions for today's UK date.
- P-2 (Desktop Alert Idempotency): Native OS desktop alerts SHALL be triggered at most once per calendar day per release drop.

## 4. BOUNDARIES & CONSTRAINTS

### 4.1 Out-of-Scope (Non-Goals)
- Non-Goal: Third-party SMS or email notification services.

### 4.2 Technical Constraints (RE-35)
- `notify-rust` crate for cross-platform desktop notifications.
- Leptos reactive signals for toast queue management.

### 4.3 Architectural Rationale
- Selected Approach: Local notification evaluation during background sync paired with Leptos header alert banner and native OS notifications.
- Alternatives Considered: Persistent popup modal (discarded due to intrusive user disruption).
- Expected Consequences: Requires OS-level notification permission on macOS/Windows.

## 5. TECHNICAL DEVIATIONS
- N/A

## 6. SUCCESS CRITERIA
- App launch evaluates UK drops and displays "Dropping Today" header banner when drops occur.
- Background sync completion triggers auto-dismissing toast notifications.
- All quality gates pass cleanly.