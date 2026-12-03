# API v1 foundation contract

Status: foundation-only; not a production compatibility contract yet.

## Endpoints

- `GET /healthz`: process liveness. Returns `status=ok`, service name and implementation marker.
- `GET /api/v1/meta`: reports API version, whether an ingest key is configured, persistence state and migration stage.
- `POST /api/v1/telemetry`: accepts the legacy raw JSON array of telemetry rows (`name`, `checkpoints`, `timeDiff`, `inPit`, `pitSince`, `t`, `position{x,y,z}`). Requires `Authorization: Bearer <INGEST_KEY>`; maximum 256 rows and 128 KiB. Validates identity, finite coordinates/timing and checkpoint range.
- `POST /api/v1/speed`: accepts the legacy vehicle sample object (`name` or endurance `car`, `speed` in m/s, `rpm`, `gear`, fractional `fuel`/`health`, `engine`, lights/indicators/belt/lock and odometer in miles). Body limit 4 KiB.
- `POST /api/v1/lap`: accepts the overlay lap-panel snapshot (`name`, `last`, `best`, `curStart`, `frozen`, optional `delta`, `basis`). Times are milliseconds; body limit 4 KiB. Preserve Go behavior: out-of-range lap values are normalized to zero/nil and unsupported basis values are cleared rather than rejecting the snapshot.
- `POST /api/v1/lapdone`: accepts authoritative game lap completion (`name` or endurance `car`, `lap`, `time` in milliseconds, `at` as epoch milliseconds). Body limit 1 KiB.

All four ingest routes require the bearer ingest key, validate payload shape/ranges, and deliberately return `501 ingest_not_migrated` after validation. They do not persist or mutate race state yet. Invalid payloads return 400; telemetry row/body excess returns 413.

## Compatibility requirements before production routing

The migration must preserve legacy routes and payloads until FiveM bridge and all consumers have moved through a versioned adapter. Preserve units (mph, milliseconds and GTA world coordinates), lap source-of-truth rules, driver swaps, class/car identity, session transitions, flags, steward decisions, sectors, gaps and result semantics.

## Security

Never place ingest credentials in URLs. Keep secrets in server-side environment variables and use authorization headers. Do not log bearer tokens or raw credentials. CORS is not authentication.

## Persistence disclaimer

No database adapter is connected in this foundation. Do not route production telemetry to this service. PostgreSQL schema/import and recovery validation are separate migration gates.
