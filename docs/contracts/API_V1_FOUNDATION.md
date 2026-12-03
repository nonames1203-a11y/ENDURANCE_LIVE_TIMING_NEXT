# API v1 foundation contract

Status: foundation-only; not a production compatibility contract yet.

## Endpoints

- `GET /healthz`: process liveness. Returns `status=ok`, service name and implementation marker.
- `GET /api/v1/meta`: reports API version, whether an ingest key is configured, persistence state and migration stage.
- `POST /api/v1/telemetry`: reserved ingest path. Requires `Authorization: Bearer <INGEST_KEY>`; body limit is 256 KiB. It deliberately returns `501 ingest_not_migrated` after authentication until schema, validation, durability and legacy parity are implemented.

## Compatibility requirements before production routing

The migration must preserve legacy routes and payloads until FiveM bridge and all consumers have moved through a versioned adapter. Preserve units (mph, milliseconds and GTA world coordinates), lap source-of-truth rules, driver swaps, class/car identity, session transitions, flags, steward decisions, sectors, gaps and result semantics.

## Security

Never place ingest credentials in URLs. Keep secrets in server-side environment variables and use authorization headers. Do not log bearer tokens or raw credentials. CORS is not authentication.

## Persistence disclaimer

No database adapter is connected in this foundation. Do not route production telemetry to this service. PostgreSQL schema/import and recovery validation are separate migration gates.
