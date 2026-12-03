# Rust endurance engine core

## Scope

`crates/engine` is a pure state machine. It has no HTTP, database, cloud, FiveM or process-global state. It is not wired into the API ingest routes yet; those routes continue to return `501 ingest_not_migrated` after validating payloads.

## Implemented parity foundation

- Validates event roster uniqueness, car number, class and 1–12 driver identities per car.
- Maps each registered driver to one car.
- Aggregates per-driver checkpoint counters into car-level progress.
- Preserves accumulated car progress across driver swaps while the driver's local counter resets.
- Ignores short-lived lower checkpoint samples; after the stale window, treats a lower counter as a new driver stint segment.
- Resynchronizes implausible checkpoint jumps without fabricating progress.
- Selects the active driver using recent movement, with deterministic name tie-breaking.
- Records driver stints and attributes a game lap to the driver active at the lap event timestamp.
- Tracks speedometer samples and lap-panel snapshots by driver.
- Merges pit-lane re-entry within the grace window, counts completed visits only after the minimum duration, and emits a typed pit-stop event.
- Supports explicit session reset without deleting the event roster.

## Preserved constants

| Rule | Value |
|---|---:|
| Telemetry rows per snapshot | 256 |
| Maximum local checkpoint counter | 300,000 |
| Checkpoint resync gap | 512 |
| Stale lower-counter window | 3,000 ms |
| Fresh driver sample window | 3,000 ms |
| Pit re-entry grace | 4,000 ms |
| Minimum counted pit duration | 8,000 ms |
| Maximum accepted pit age | 30 minutes |
| Position sample gap for speed | 5,000 ms |
| Active-driver movement threshold | 5 mph |

## Deliberately not complete

- No persistence or crash recovery.
- No transactional session/lap/penalty journal.
- No sector timing, classification/gap calculation, track-limit penalties, Blue Flag, Yellow Flag, safety car, red flag, steward decisions or Race Control parity yet.
- No API route invokes this engine yet.
- No production traffic has been sent to this crate.

The next gates are golden tests against captured Go engine fixtures, hazard/flag parity, read-model projections, durable event journaling and only then shadow traffic against an isolated staging deployment.
