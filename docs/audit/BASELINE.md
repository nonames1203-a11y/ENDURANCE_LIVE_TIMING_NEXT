# Legacy Codebase Audit — Baseline

Audit date: 2026-12-04  
Source repository: `nonames1203-a11y/ENDURANCE_TEST_minor_updates`, default branch `main`  
Target repository: `nonames1203-a11y/ENDURANCE_LIVE_TIMING_NEXT`  
Scope: repository-level static inspection. No production systems, Neon buckets, Deplexo volumes, Cloudflare settings, or live FiveM server were modified or scanned.

## Executive summary

The legacy project is a feature-rich monolithic Go application with a hybrid frontend and two FiveM Lua resources. It is not yet a Rust/PostgreSQL system. The current app's durable state is primarily JSON files in `DATA_DIR` (normally `/data`); the S3-compatible backup configuration uses `AWS_ENDPOINT_URL_S3`, `AWS_REGION`, credentials, `NEON_STORAGE_BUCKET`, and a 32-byte encryption key. The deployment guide explicitly says PostgreSQL migration is not complete and Neon is not the primary application backend. Do not treat the existing bucket mirror as a relational database.

The new repository was initially empty except for README. This audit and proposed architecture are being added on an isolated documentation branch; no application code has been migrated.

## 1. Backend, API and runtime

Observed:
- Go module in `backend/`; server uses Go `net/http` and `http.ServeMux`, with a single process hosting public, admin, timing, endurance, results, security and telemetry routes.
- Runtime domain logic is concentrated in `Engine` (`backend/timing.go`): cars, checkpoint progression, steward decisions, flags, incidents, blue flags, yellow hazards, track learning, endurance runtime, speedometer data and lap-panel state.
- Telemetry ingest accepts snapshots, caps rows at 256 and tracked cars at 2,048; the engine uses a shared mutex. Steward/track processing is throttled to about 300 ms.
- Important write endpoints include `POST /api/telemetry`, `POST /api/speed`, `POST /api/lap`, and `POST /api/lapdone`. Admin endpoints configure race, flags, rules, endurance, security, track and results.
- Public read endpoints include `/api/public/live`, `/api/public/pos`, `/api/public/stats`, `/api/public/sectors`, `/api/public/track`, `/api/public/speedo`, and `/api/public/driver`.
- Public responses are cached in process with per-key in-flight suppression and gzip. Observed TTLs include live 1,000 ms, positions 500 ms, stats 4,000 ms, sectors 2,000 ms and track 400 ms.
- Runtime telemetry and race progression are in memory. Startup converts an interrupted running session to finished only if a matching result archive is already committed; otherwise it marks the session interrupted. A running session cannot simply resume after process restart.
- `Store.Update` serializes a JSON deep copy, executes a mutation under a mutex, then writes `state.json` atomically. This is robustly defensive for small state but makes mutation cost scale with the full snapshot size. `Store.Get` returns a struct copy whose nested maps/slices may still share backing storage; audit every consumer for accidental mutation.
- `strictLapAPI = true`: official Last/Best/lap history is sourced from game lap API, while checkpoint data continues to support order, gap, sectors and delta. This source-of-truth distinction must survive migration.

Risks / design constraints:
- A large shared engine mutex serializes concurrent telemetry and public calculations; profile lock wait/hold time before partitioning state.
- Deep-copy JSON persistence on every admin state update is simple but not suitable as the long-term transactional data model.
- The current process restart behavior is deliberately conservative; a new backend must not claim to resume a race unless every required runtime state is durably recoverable.
- Maintain exact API compatibility during migration. Route names, payloads, units (mph, ms, GTA world coordinates), lap attribution, driver swaps, and session state transitions are externally relied upon.

## 2. Frontend and rendering

Observed:
- Vite + React 18 + TypeScript 5 + NextUI are used for some admin/results pages.
- Large parts of the in-game overlay, scoreboard, live timing, track map and speedometer remain vanilla JavaScript under `frontend/public/`.
- Vite build target is `chrome100` for FiveM CEF compatibility. Keep an explicit browser/CEF support matrix; do not upgrade syntax or CSS features without validating actual FiveM runtime.
- Speedometer currently polls public data around every 150 ms, sends vehicle data around every 120 ms, and draws its gauge at roughly 30 fps. The rendering panel work has already been throttled separately from gauge animation.
- Live timing polls live data and sectors independently; selected driver detail is polled around every second. The frontend updates DOM using HTML string generation and `innerHTML`; scoreboard rendering can replace the full table body.
- Existing manual observations reported about 5–10 FPS cost for speedometer and 3–5 FPS for scoreboard; these are user-reported observations, not independently reproduced benchmark results.

Risks / design constraints:
- Polling from 200 spectators can still produce about 200 live HTTP requests/second at a one-second interval even when cache reduces repeated computation. Cache does not eliminate request, TLS, serialization, or network overhead.
- Speedometer telemetry send cadence and public polling are separate concerns; do not blindly increase polling frequency. Consider one multiplexed stream, adaptive cadence, delta updates and server-side fanout after measuring.
- Replacing full DOM subtrees and per-row string generation may contribute to scoreboard cost. Profile layout, style recalculation, allocations and JS execution in CEF before choosing keyed DOM, Canvas, OffscreenCanvas or WebGL.
- TypeScript improves correctness and refactor safety, not runtime speed by itself. Keep hot paths allocation-conscious and test compiled output in FiveM CEF.

## 3. FiveM integration

Observed:
- `raceroom_fivem_bridge` is a server-side Lua resource that sends backend HTTP requests using server convars for API URL and ingest key. It exports driver/car/checkpoint/pit integration functions.
- `raceroom_fivem_race` supplies server-authoritative checkpoint progression. Client events request checkpoints; server validates player identity, seat, configured vehicle plate/entity, checkpoint order/radius, minimum interval and plausible speed before accepting progress.
- Driver identifiers and vehicle plate mappings are intended for a server-only `config_server.lua`, not shared/client scripts.
- Resources must start in bridge-then-race order. The race resource starts disarmed; resume is an explicit operator action.

Risks / design constraints:
- Keep all trust decisions on the FiveM server. A client event must never be allowed to assert lap/checkpoint totals, driver identity or car assignment.
- Preserve bridge exports and event contracts while changing backend internals. Add versioned protocol/capability negotiation before any breaking changes.
- Test reconnects, player drop, resource restart, backend restart, driver swap, vehicle replacement and bridge failure on a dedicated staging server.

## 4. Persistence, backup and data recovery

Observed:
- Primary app state is file-based under `DATA_DIR`: `state.json`, track and result archives, runtime support files, audit/journal and telemetry result files.
- The backup implementation builds a manifest with per-file SHA-256, archives data, encrypts in authenticated chunks using AES-GCM, uploads through an S3-compatible MinIO client, and verifies read-back before pruning old backups.
- `NEON_STORAGE_BUCKET` is an object-storage bucket setting, not evidence of PostgreSQL usage. The deployment guide says Neon/Postgres migration is a future phase and the app currently persists JSON files.
- Backup configuration requires endpoint, region, access key, secret key, bucket and a 32-byte encryption key; a partially configured backup causes startup failure to avoid silently running with empty state.
- Restore stages data before installation and verifies archive metadata/checksums.

Risks / design constraints:
- Build an inventory/importer for every persisted file type before introducing a relational schema. Preserve source files and checksums until parity is independently verified.
- Define transaction boundaries for session start/finish, lap completion, penalties, RCM, driver stints, backup checkpoints and result publication.
- Use Postgres for durable relational records only after migration tests. Keep object storage for encrypted backup/archive artifacts; these are separate responsibilities.
- Runtime telemetry needs an explicit durability/retention policy. Persisting every sample synchronously to Postgres could overload a small host; use bounded batches/partitioned append-only storage and quantify acceptable loss window.

## 5. Security

Observed:
- Admin API uses bearer token authentication, constant-time token comparison, failed-login rate limiting, temporary IP blocks, and audit records for mutating requests.
- Ingest uses a separate rotatable key and limiter. Client IP forwarding headers are trusted only when the direct peer is loopback/private.
- Request bodies are bounded on many endpoints; backup restore rejects unsafe archive paths and validates encrypted archive metadata/checksums.
- Production deployment requires `ADMIN_TOKEN` and `INGEST_KEY`; CORS is intended to be restricted to explicit frontend origins.
- Security testing includes Go tests, frontend dependency audit, static analysis and isolated local API smoke tests; documentation says there is no dedicated cloud staging environment yet.

Risks / design constraints:
- A shared ingest secret in a URL/query string can leak through logs, browser history, screenshots or referrers. Prefer authenticated headers for new protocol versions; retain query compatibility only during a controlled transition.
- Rate limiting and audit state are in process/files and reset characteristics must be documented. Add structured security events, secret redaction, request IDs and rotation drills.
- Add explicit CORS, origin, CSRF, authorization matrix and admin-session threat-model tests. Do not rely on CORS as authentication.
- Add dependency/license scanning, SBOM, secret scanning, container image scanning and a staging DAST workflow before production cutover.

## 6. Deployment, CI/CD and observability

Observed:
- Deployment guide describes Cloudflare Pages for static frontend and Deplexo Free container for Go API with persistent `/data`; frontend talks directly to backend. Cloudflare Workers are not in the primary API path.
- Docker image runs as a non-root user, requires admin and ingest secrets, exposes health check, and stores application data on `/data`.
- GitHub Actions currently run Go tests, Go race detector, frontend middleware tests/build, Lua syntax checks and mocked FiveM resource tests. Dependabot and security audit workflows exist.
- Public diagnostics and cache counters exist; logs include backup/restore activity. Metrics/traces are not yet a unified production observability system.

Risks / design constraints:
- Preserve existing Free-tier hosting and traffic path until measurements justify changes. Do not upgrade hosting or enable additional paid services without explicit approval.
- Add structured logs, Prometheus-compatible metrics, OpenTelemetry traces (sampled), health/readiness checks, deployment version and correlation IDs.
- Benchmark with realistic telemetry mix and 200 spectators; include tail latency, CPU, memory, DB connections, bandwidth, error rate, cache hit rate, lock contention and recovery time.
- Establish staging with isolated volume, database/schema and secrets before any destructive test or production cutover.

## Confirmed feature domains to preserve

Race/session lifecycle; race and quali; endurance classes/cars/drivers/stints; checkpoint progression; game-sourced lap timing; sector timing; gaps/positions; speedometer telemetry; live timing and track map; flags (green/yellow/double yellow/blue/red/checkered); Race Control messages; steward incidents and penalties; FCY/Safety Car/slow zones/pit speed; track limits/off-track; results archive; admin security and audit; backup/restore; FiveM bridge and authoritative checkpoint resource.

## Evidence and limitations

This is a static repository inspection, not a complete formal code review. Files inspected include backend engine, public cache/API, state/persistence, security, backup/restore, frontend package/build and hot-path scripts, FiveM bridge/race resources, deployment guide, security test guide and CI workflow. No local build/test suite was run in this audit. No live credentials, production data or cloud runtime were accessed. Findings should be refined by executable profiling and test coverage once the new repository's build foundation exists.
