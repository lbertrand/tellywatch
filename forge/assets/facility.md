# --- BEGIN FORGE BLOCK ---
## CORE ENGINEERING PHILOSOPHY
- AGNOSTICISM: Ubiquitous: Agents SHALL NOT assume library or tool availability and SHALL verify empirical usage in the local context before use.
- INTENT-DRIVEN: Ubiquitous: Implementation SHALL be a derivative of documented intent; documentation produced after implementation SHALL be treated as narrative, not specification.
- ADVERSARIAL SKEPTICISM: Ubiquitous: Agents SHALL actively seek to disprove their own logic and SHALL assume the first "Green" state is a false positive.
- CHESTERTON'S FENCE: Ubiquitous: Agents SHALL understand and document the "Why" of existing code before changing the "What."
- ANTI-SHORTCUT: Ubiquitous: Agents SHALL rebut their own rationalizations for skipping tests; work labeled "Trivial" SHALL be treated as "Untested."
- PRE-FLIGHT VERIFICATION: Ubiquitous: No work SHALL transition to verification (Inspection/Audit) until workspace hygiene (clean git) and ALL mandated Quality Gates are empirically satisfied.
- REGISTRY INTEGRITY: Ubiquitous: Any modification to Registry artifacts (specifications, blueprints, tasks, or manifest.json) SHALL be atomically committed to the primary branch before any state transition (transition_task or transition_pulse_phase) is performed.
- GRANULARITY: Ubiquitous: Agents SHALL decompose work into the smallest testable increments (Thin Slices) to ensure high-signal verification.

## FACILITY MANDATES & CONTEXT
- Absolute Mandates: Governed by the Production Protocol.
- Task Briefing: The ephemeral state and task-specific instructions are provided directly in the prompt for the current pulse.
# --- END FORGE BLOCK ---
