# Domain contract baseline

The `endurance-domain` Rust crate mirrors the legacy Go JSON structures using serde camelCase names. It is the shared contract layer for API, persistence adapters and compatibility tests.

## Included legacy models

- Flags and slow-zone selection.
- Lap configuration, including nullable checkpoints-per-lap and admin lock.
- Session lifecycle metadata.
- Drivers, classes, entries, roster and active driver.
- Rules, penalties, Race Control messages and incidents.
- Public live-display preferences.
- Telemetry row and GTA world-coordinate position.

## Compatibility rules

1. Keep legacy JSON field spelling (for example `startedAt`, `checkpointsPerLap`, `classId`, `timeDiff`).
2. Missing fields use legacy-safe defaults; unknown fields are not rejected during import so newer legacy snapshots can still be inventoried.
3. Keep epoch milliseconds as integer values; convert to database timestamps only at adapter boundaries.
4. Keep speed in mph and position in GTA world coordinates.
5. Keep official lap source explicit. Game API lap records must never be silently replaced with checkpoint-derived timing.
6. Endurance entry progress is car-level and aggregates its registered drivers; driver changes only create stint boundaries.

The current crate is an initial structural mirror, not proof of complete domain parity. Each route and result model must gain golden fixtures before cutover.
