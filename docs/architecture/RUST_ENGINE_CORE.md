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
- Detects stopped, spin, prolonged-slow and collision/hard-impact crash hazards; contact requires vehicles within 3.8 world units and a speed drop of at least 16 mph, while hard impact uses the legacy 37 mph smoothed-drop or 19 mph raw-drop/deceleration threshold. Crash hazards immediately escalate to double yellow. Maintains yellow hazard zones, single/double-yellow levels, nearby-car yellow state and recovery clearing.
- Detects Blue Flags for lapped cars in race sessions and faster classes only in endurance sessions, tracks the faster car's approach, records 15-second ignored-flag infractions, emits the third-strike penalty event, and decays the count after 10 minutes. Blue Flag evaluation is suppressed during neutralization and timed sessions.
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
- No health-damage or wrong-way hazard detection, track-distance projection for yellow zones, sector timing, classification/gap calculation, track-limit penalties, safety-car/red-flag state machine, steward decision persistence or complete Race Control parity yet.
- No API route invokes this engine yet.
- No production traffic has been sent to this crate.

The next gates are golden tests against captured Go engine fixtures, collision/damage and track-limit parity, read-model projections, durable event journaling, API integration and only then shadow traffic against an isolated staging deployment.
