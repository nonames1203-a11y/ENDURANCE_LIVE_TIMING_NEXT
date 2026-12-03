# API v1 foundation contract

Status: foundation-only; not a production compatibility contract yet.

## Endpoints

- `GET /healthz`: process liveness. Returns `status=ok`, service name and implementation marker.
- `GET /api/v1/meta`: reports API version, whether an ingest key is configured, persistence state and migration stage.
- `POST /api/v1/telemetry`: reserved ingest path. Requires `Authorization: Bearer <INGEST_KEY>` and accepts the legacy raw JSON array of telemetry rows (`name`, `checkpoints`, `timeDiff`, `inPit`, `pitSince`, `t`, `position{x,y,z}`). Maximum 256 rows and 128 KiB per request. It validates row identity, finite coordinates/timing and checkpoint range, then deliberately returns `501 ingest_not_migrated` until persistence, engine parity and durability are implemented. Invalid shapes return 400; excess rows return 413.

## Compatibility requirements before production routing

The migration must preserve legacy routes and payloads until FiveM bridge and all consumers have moved through a versioned adapter. Preserve units (mph, milliseconds and GTA world coordinates), lap source-of-truth rules, driver swaps, class/car identity, session transitions, flags, steward decisions, sectors, gaps and result semantics.

## Security

Never place ingest credentials in URLs. Keep secrets in server-side environment variables and use authorization headers. Do not log bearer tokens or raw credentials. CORS is not authentication.

## Persistence disclaimer

No database adapter is connected in this foundation. Do not route production telemetry to this service. PostgreSQL schema/import and recovery validation are separate migration gates.
