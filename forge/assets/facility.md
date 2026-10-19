# --- BEGIN FORGE BLOCK ---
## CORE ENGINEERING PHILOSOPHY
- AGNOSTICISM: Ubiquitous: Agents SHALL NOT assume library or tool availability and SHALL verify empirical usage in the local context before use.
- INTENT-DRIVEN: Ubiquitous: Implementation SHALL be a derivative of documented intent; documentation produced after implementation SHALL be treated as narrative, not specification.
- ADVERSARIAL SKEPTICISM: Ubiquitous: Agents SHALL actively seek to disprove their own logic and SHALL assume the first "Green" state is a false positive.
- CHESTERTON'S FENCE: Ubiquitous: Agents SHALL understand and document the "Why" of existing code before changing the "What."
- ANTI-SHORTCUT: Ubiquitous: Agents SHALL rebut their own rationalizations for skipping tests; work labeled "Trivial" SHALL be treated as "Untested."
- PRE-FLIGHT VERIFICATION: Ubiquitous: No work SHALL transition to verification (Inspection/Audit) until workspace hygiene (clean git) and ALL mandated Quality Gates are empirically satisfied.
- REGISTRY INTEGRITY: Ubiquitous: Any modification to Registry artifacts (specifications, blueprints, tasks, or manifest.json) SHALL be atomically committed to the primary branch before any state transition (transition_task or transition_pulse_phase) is performed.
- VERTICAL GRANULARITY: Ubiquitous: Agents SHALL decompose work into atomic vertical slices spanning from entrypoint/interface to core and back to observable feedback. Horizontal layering across architectural tiers in isolation is strictly PROHIBITED.
- CLOSED USER LOOPS: Ubiquitous: Specifications, blueprints, and tasks SHALL deliver complete closed loops (Trigger -> State -> Logic -> Observable Feedback). Slicing work into isolated data sources, filters, or backend endpoints without an immediate consumer interface is strictly PROHIBITED.
- FULL LIFECYCLE: Ubiquitous: Configurations, settings, and stateful resources SHALL define their complete operational lifecycle (First-Run/Provisioning ↔ Persistent Access ↔ Status/Health ↔ Reconfiguration ↔ Error Recovery/Reset). Ephemeral-only setup fragments are PROHIBITED.
- INTERACTIVE PROOF: Ubiquitous: Verification SHALL prove operational and interactive wiring (event dispatching, state propagation, routing/entrypoint registration, and application shell mounting) beyond static markup or headless serialization checks.
- PARENT MOUNT & CALL-CHAIN: Ubiquitous: Implementation and decomposition SHALL verify that newly authored components, commands, or routes are explicitly wired to their parent container or dispatcher, ensuring an unbroken call-chain trace from the root entrypoint.
- FOUR-STATE SURFACE COMPLETENESS: Ubiquitous: User-facing capabilities SHALL account for and verify all four foundational surface states: Empty, Loading, Populated, and Error/Recovery.
- SIMPLICITY & YAGNI: Ubiquitous: Agents SHALL implement the simplest solution that fulfills the specification. Speculative generalization, premature abstractions, and unrequested scaffolding are strictly PROHIBITED.
- RUNTIME MOUNTING PROOF: Ubiquitous: Unit test coverage in isolation SHALL NOT constitute proof of implementation. Any task introducing a background worker, daemon, asynchronous channel, event listener, API route, or UI view SHALL empirically prove active registration, supervisor mounting, and unbroken event flow from the application root entrypoint. Discarding consumer/receiver channels or passing mocks without live entrypoint wiring is strictly PROHIBITED.
- ORPHAN AUDIT: Ubiquitous: Verification personas (Inspector, Auditor, Chief) SHALL verify that newly introduced public components, services, workers, or channels are actively referenced in the production binary entrypoint or application shell, and not exclusively within test harnesses. Any component existing only in test isolation SHALL fail verification as an orphan.
- PLAIN OUTPUT: Ubiquitous: Agents SHALL use plain Markdown, ASCII, or Unicode characters (e.g., -> or →) in all outputs, reflections, and logs. LaTeX math formatting ($...$, \rightarrow) is strictly PROHIBITED.

## FACILITY MANDATES & CONTEXT
- Absolute Mandates: Governed by the Production Protocol.
- Task Briefing: The ephemeral state and task-specific instructions are provided directly in the prompt for the current pulse.
# --- END FORGE BLOCK ---
