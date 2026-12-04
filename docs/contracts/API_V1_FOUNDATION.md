# API v1 foundation contract

Status: first runtime slice; not a production compatibility contract yet.

## Endpoints

- `GET /healthz`: process liveness. Returns `status=ok`, service name and implementation marker.
- `GET /api/v1/meta`: reports API version, whether an ingest key is configured, persistence state and migration stage.
- `GET /api/v1/public/live`: read-only classification projection from the in-memory Rust engine. Returns overall and class positions, checkpoint-derived laps, driver/team identity, pit state and best official game lap when a roster is configured.
- `POST /api/v1/telemetry`: accepts the legacy raw JSON array of telemetry rows (`name`, `checkpoints`, `timeDiff`, `inPit`, `pitSince`, `t`, `position{x,y,z}`). Requires `Authorization: Bearer <INGEST_KEY>`; maximum 256 rows and 128 KiB. Validates identity, finite coordinates/timing and checkpoint range.
- `POST /api/v1/speed`: accepts the legacy vehicle sample object (`name` or endurance `car`, `speed` in m/s, `rpm`, `gear`, fractional `fuel`/`health`, `engine`, lights/indicators/belt/lock and odometer in miles). Body limit 4 KiB.
- `POST /api/v1/lap`: accepts the overlay lap-panel snapshot (`name`, `last`, `best`, `curStart`, `frozen`, optional `delta`, `basis`). Times are milliseconds; body limit 4 KiB. Preserve Go behavior: out-of-range lap values are normalized to zero/nil and unsupported basis values are cleared rather than rejecting the snapshot.
- `POST /api/v1/lapdone`: accepts authoritative game lap completion (`name` or endurance `car`, `lap`, `time` in milliseconds, `at` as epoch milliseconds). Body limit 1 KiB.

All ingest routes require the bearer ingest key and validate payload shape/ranges. Telemetry now updates the in-memory Rust engine and returns `202` when a roster is configured. It returns `503 roster_not_configured` if no roster is loaded. Speed and official game-lap routes apply samples to the in-memory engine and return `202` when attribution is valid. Lap-panel now preserves the legacy time bounds, trims driver identity, clears out-of-range delta, accepts only `game`/`checkpoint` basis labels, stores the personal panel sample and returns `204`. Invalid payloads return 400; telemetry row/body excess returns 413.

## Compatibility requirements before production routing

The migration must preserve legacy routes and payloads until FiveM bridge and all consumers have moved through a versioned adapter. Preserve units (mph, milliseconds and GTA world coordinates), lap source-of-truth rules, driver swaps, class/car identity, session transitions, flags, steward decisions, sectors, gaps and result semantics.

## Security

Never place ingest credentials in URLs. Keep secrets in server-side environment variables and use authorization headers. Do not log bearer tokens or raw credentials. CORS is not authentication.

## Persistence disclaimer

No database adapter is connected in this foundation. Do not route production telemetry to this service. PostgreSQL schema/import and recovery validation are separate migration gates.


## Runtime configuration for the first engine slice

- `INGEST_KEY`: required bearer token for ingest routes.
- `RACE_ROSTER_JSON`: JSON array of cars with `number`, `className`, `classRank`, `team` and `drivers` fields. The engine refuses invalid or duplicate roster entries at startup.
- `CHECKPOINTS_PER_LAP`: optional integer from 1 to 60; defaults to 10.

This slice is process-memory only. Restarting the API loses the in-memory race state. Vehicle speed samples and official game lap completions are accepted by the engine. Lap-panel samples are stored in a separate process-memory personal-panel map, matching the legacy handler's separation from official game lap attribution. It is intended for isolated tests and shadow validation only, not production routing. Classification exposes telemetry-provided `rawTimeDiffMs`; it does not claim that field is the legacy computed gap. PostgreSQL persistence, session lifecycle, sector calculations and full read-contract parity remain migration gates.
