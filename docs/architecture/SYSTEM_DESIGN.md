# Target System Architecture

Status: proposed baseline for ENDURANCE_LIVE_TIMING_NEXT  
Date: 2026-12-04

## Goals

1. Modernize the entire codebase, not only the Live Timing API.
2. Preserve every verified legacy feature and external integration.
3. Improve measured latency, CPU/memory efficiency, resilience and maintainability.
4. Keep FiveM NUI/CEF compatibility explicit.
5. Keep deployment compatible with the currently approved Deplexo Free + Cloudflare Pages topology until evidence and explicit approval justify a change.
6. Make migrations reversible; the legacy Go service remains the fallback until Rust parity and production acceptance are proven.

## Proposed high-level topology

```text
FiveM game clients
    | NUI overlay / speedometer (CEF)
    v
FiveM server resources (Lua, authoritative identity/checkpoints)
    | HTTPS ingest, versioned protocol
    v
Rust API + race domain services (Axum/Tokio)
    |                 |                 |
    |                 |                 +--> metrics / traces / structured logs
    |                 |
    |                 +--> bounded event pipeline --> live state / fanout
    |
    +--> PostgreSQL (durable transactional records)
    |
    +--> S3-compatible object storage (encrypted backup, exports, archives)
    
Web clients (Live Timing, admin, results, stats)
    | static assets
    +--> Cloudflare Pages
    |
    +--> read API / stream endpoint
```

The topology is logical, not a deployment instruction. Do not insert Cloudflare Workers into the live request path or introduce a paid service without an explicit decision.

## Backend

### Runtime and framework

- Rust stable toolchain, Tokio async runtime, Axum HTTP routing, Tower middleware, Serde serialization, SQLx PostgreSQL access, tracing + tracing-subscriber.
- Use one async stack. Do not mix Axum and Actix in the same service.
- Separate crates/modules by bounded context: `domain-race`, `domain-timing`, `domain-endurance`, `domain-steward`, `domain-track`, `ingest`, `public-api`, `admin-api`, `persistence`, `observability`.
- Start as a modular monolith, not microservices. Separate deployment units only after measured operational or scaling need.
- Use explicit typed units/newtypes for milliseconds, mph, coordinates, driver IDs, car IDs and session IDs to prevent accidental unit/key mixing.

### Event and concurrency model

- Keep authoritative race transitions deterministic and ordered per session.
- Validate and normalize inbound events at the edge; assign server receive time and preserve client event time separately.
- Use bounded channels with backpressure and explicit overload responses. Never allow unbounded queues.
- Partition mutable runtime state by session (and, if profiling warrants, by car) rather than one global lock for unrelated sessions.
- Publish immutable read snapshots for public endpoints; do not hold domain locks while serializing JSON, compressing payloads or writing to sockets.
- Add event sequence numbers, idempotency keys and deduplication for lap completion, checkpoint, penalty and RCM events.
- Keep a clear source-of-truth contract: game API owns official lap times; server checkpoint progression owns position/order/gaps/sectors/delta unless a documented future source supersedes it.

### API and live distribution

- Freeze the legacy route and JSON contract in OpenAPI/JSON Schema fixtures before rewriting handlers.
- Keep existing REST endpoints as compatibility adapters during migration.
- Introduce a versioned event stream (WebSocket or SSE after browser/CEF tests) to reduce repeated full-state polling. Initial REST fallback remains available.
- Stream compact deltas with sequence number, session ID and server timestamp; send periodic full snapshots for resynchronization.
- Batch ingest where possible, coalesce high-frequency speedometer values, and apply adaptive sampling based on motion/visibility/consumer demand.
- Use per-client bounded outbound queues and disconnect slow consumers safely; one slow spectator must not stall race processing.
- Cache immutable snapshots by session/version. Measure request count separately from cache compute savings.

## Data and persistence

### PostgreSQL

Use PostgreSQL (Neon is a candidate provider, not assumed configured) for durable business records:
- sessions and session configuration snapshots;
- classes, cars, drivers and driver membership;
- stints and driver swaps;
- lap records and sector records;
- incidents, penalties, steward decisions and Race Control messages;
- flags and session transitions;
- result publication metadata and audit events;
- track/circuit metadata and track marks.

Use migrations, foreign keys, uniqueness constraints, check constraints, transaction boundaries and optimistic versioning. Keep high-volume raw telemetry separate from normalized business records.

### Telemetry strategy

Do not write each high-frequency sample as an individual synchronous transaction. Evaluate:
- bounded in-memory ingest queue;
- batch inserts on a short interval or row/byte threshold;
- partitioning by session/time if volume justifies it;
- retention/rollup for raw samples;
- object-storage export for long-term immutable telemetry;
- explicit recovery point objective and accepted in-flight loss window.

Benchmark storage costs and DB connection limits on the existing plan before choosing batch size or retention. SQLx pool limits must be conservative and configurable.

### Object storage and backup

Keep S3-compatible object storage for encrypted backup bundles, exported telemetry and immutable result artifacts. Use authenticated encryption, manifest, per-file hashes, read-back verification, retention and staged restore. Database backups and object artifacts require a coordinated recovery manifest so a restored database never points to missing files.

### Migration requirements

- Inventory every file and JSON shape under DATA_DIR, plus backup archive format.
- Build an offline importer that is idempotent and reports counts, rejects, checksums and source-to-target IDs.
- Preserve original files and encrypted backup snapshots read-only until parity sign-off.
- Compare imported state/results with legacy output using golden fixtures.
- No destructive reset or overwrite of existing Neon/object storage during migration.

## Frontend and FiveM NUI

- TypeScript for new application modules; migrate vanilla scripts incrementally behind existing HTML and API contracts.
- Keep React for admin/results pages where it helps; do not force React into high-frequency NUI gauge loops without measured benefit.
- Keep rendering hot paths separate from data acquisition and business calculations.
- Use keyed DOM updates or Canvas only where browser profiling proves value. Avoid gratuitous re-rendering, object allocation and repeated layout reads/writes.
- Keep speedometer gauge animation smooth independently from lower-frequency metadata panels.
- Preserve the CEF compatibility target through an explicit test matrix. Validate fonts, CSS, WebSocket/SSE, pointer events and performance in actual FiveM.
- Rust/WASM is not a default. Introduce it only for a measured CPU-bound algorithm where JS/TS cannot meet the budget, with a fallback implementation.

## Python simulation and test tooling

Python is an independent test harness, not part of the production request path.
- Read the actual FiveM track coordinate JSON and validate route closure, checkpoint order, bounds and pit zones.
- Simulate deterministic multi-class races, multiple cars, driver swaps, lap/checkpoint progression, pit entry/exit, flags, incidents, retirements and reconnects.
- Generate realistic telemetry with controllable jitter, packet loss, out-of-order samples, clock skew and bursts.
- Model 200 spectators and realistic polling/stream consumption.
- Provide reproducible seeds, scenario manifests, expected outcomes and machine-readable reports.
- Run functional simulation separately from load generation; k6 or equivalent can load the API while Python drives realistic event sequences.
- Add golden scenarios for normal race, endurance driver swap, yellow/blue flags, pit stop, backend restart, result publication and recovery.

## Security and operations

- Separate admin authentication from ingest identity. Prefer headers over URL query secrets in the versioned protocol.
- Add authorization scopes for admin operations; rotate secrets with overlap window and audit every mutation.
- Validate payload sizes, schema, timestamps, numeric bounds, replay windows, per-driver/car ownership and rate limits.
- Redact secrets and personal identifiers from logs. Keep server-only FiveM identity/plate mapping outside client/shared scripts.
- Add structured logs, metrics and sampled traces with session/request correlation.
- Health/readiness endpoints must distinguish process alive, database ready, storage ready and ingest backpressure.
- Deploy with least privilege, non-root container, pinned dependencies, SBOM and image/dependency scanning.

## Non-goals until proven necessary

- Microservices.
- Kubernetes or new paid infrastructure.
- Replacing all frontend UI with a single framework.
- Rust/WASM by default.
- Realtime event streaming without REST fallback and CEF compatibility tests.
- Automatic resume of a race after restart without complete durable runtime reconstruction.

## Acceptance gates

No stage is production-ready until:
1. Legacy contract/golden tests pass.
2. Functional simulation passes all preserved feature scenarios.
3. Load test meets agreed p95/p99 latency, error, CPU, memory and bandwidth budgets.
4. Restart/restore drill succeeds with no unexplained data loss.
5. Security checks and authorization tests pass.
6. FiveM CEF and live dedicated-server practice tests pass.
7. Operator runbook, rollback and backup verification exist.
