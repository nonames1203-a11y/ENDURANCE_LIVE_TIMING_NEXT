# Migration Roadmap and Work Gates

Date: 2026-12-04  
Source of truth for migration: this document plus the audit baseline and system design.

## Guardrails

- Legacy repository `ENDURANCE_TEST_minor_updates` remains unchanged and deployable as fallback.
- Work in this repository on feature branches and PRs. Merge to `main` only after CI, review, parity tests and the stage acceptance gate pass.
- No production deployment, destructive data operation, database reset, hosting upgrade or paid service change without explicit approval.
- Do not delete old files/features until an equivalent implementation is proven with tests and operational evidence.
- Every migration step must be reversible and have an operator runbook.

## Stage 0 — Inventory and executable baseline

Deliverables:
- Feature inventory and route/payload contract fixtures.
- Data directory and backup format inventory.
- Existing CI/test baseline and known gaps.
- Reproducible local dev environment and pinned toolchain.
- Performance baseline for backend, frontend CEF and 200-spectator workload.

Exit gate:
- All routes and feature domains have owners and golden tests.
- Baseline test outcomes recorded; failures classified rather than ignored.
- Representative production-like telemetry trace/scenario captured without secrets or player identifiers.

## Stage 1 — Repository foundation

Deliverables:
- Workspace structure, Rust toolchain pin, formatting/lint/test CI.
- Python simulator package and scenario runner.
- TypeScript frontend tooling and CEF compatibility smoke harness.
- OpenAPI/JSON Schema contract fixtures.
- Security defaults, secret scanning, dependency audit, SBOM and container build.

Exit gate:
- CI reproducibly builds all components.
- No production behavior changed.
- Simulator validates actual track geometry and deterministic checkpoints.

## Stage 2 — Rust compatibility API

Deliverables:
- Axum/Tokio modular monolith.
- Legacy route adapters and exact JSON compatibility.
- Auth/ingest middleware, bounded body parsing, rate limits, audit.
- Health/readiness/metrics/tracing.
- In-memory deterministic engine skeleton with golden tests.

Exit gate:
- Contract tests pass against legacy fixtures.
- Rust API runs isolated from production and can be compared in shadow mode.
- No data writes to production.

## Stage 3 — Domain parity

Migrate and validate in this order:
1. Configuration/session lifecycle and flags.
2. Drivers/classes/cars/endurance roster and driver stints.
3. Checkpoint progression, positions, gaps, sectors and track map.
4. Game lap API, Last/Best/Current and results.
5. Speedometer telemetry and vehicle data.
6. Steward incidents, penalties, Blue Flag, Yellow/Double Yellow, FCY/Safety Car, slow zones, pit speed and track limits.
7. Race Control journal/queue and result publication/recovery.

Exit gate:
- Golden scenarios produce matching or explicitly approved outputs.
- Race determinism and event ordering tests pass.
- No feature silently falls back to a different source of truth.

## Stage 4 — Persistence migration

Deliverables:
- PostgreSQL schema and versioned migrations.
- Idempotent importer for all legacy JSON files and archives.
- Source/target counts, checksums, rejected rows and reconciliation report.
- Transactional result/penalty/session workflows.
- Coordinated DB + object-storage backup and restore.

Exit gate:
- Restore drills succeed in isolated environment.
- Imported data is reconciled with source files.
- Rollback procedure is tested.
- Production data is not reset or overwritten.

## Stage 5 — Frontend and FiveM protocol evolution

Deliverables:
- Incremental TypeScript migration of admin, live timing, results, overlay and speedometer.
- Keyed/partial rendering and event-driven updates where profiling justifies.
- Versioned bridge protocol with compatibility adapter.
- NUI CEF compatibility suite and FiveM dedicated-server practice run.

Exit gate:
- No regression in FPS, overlay functionality, driver identity, flags, timing or track map.
- Old bridge/API still works during compatibility window.
- Any new stream has REST fallback and reconnect/resync handling.

## Stage 6 — Python race simulator and realistic load tests

Scenario coverage:
- Multi-class field, configured car/driver roster, track coordinate bounds.
- 200 spectator clients.
- Checkpoints/laps/sectors, pit in/out, driver swap, retirement, incidents, flags, penalties, reconnect and packet loss.
- 3-hour endurance profile, with shorter deterministic CI smoke scenario.
- Restart during idle, race, result commit and backup/restore windows.

Exit gate:
- Deterministic functional outcomes.
- p50/p95/p99, error rate, CPU, memory, network, DB pool, queue depth and cache/fanout metrics recorded.
- Load profile reflects actual race event mix rather than HTTP-only request spam.

## Stage 7 — Shadow, canary and cutover

- Run Rust in isolated staging first.
- Shadow-read or mirror sanitized events without double-applying writes.
- Compare outputs against Go by session/event sequence.
- Canary with explicit operator approval and immediate rollback path.
- Switch one environment at a time; keep Go image, config and data snapshot available.

Exit gate:
- Agreed observation period passes with no unexplained parity mismatch.
- Restore/rollback rehearsal passes.
- User explicitly approves production cutover.

## Stage 8 — Decommission

Only after sustained production acceptance:
- Stop Go writes.
- Archive source repo, images, runbooks and migration reports.
- Remove legacy compatibility code in separately reviewed changes.
- Retain backups according to agreed policy.

## Immediate next implementation tasks

1. Finish contract inventory from all backend route registrations and frontend callers.
2. Extract persisted JSON schemas and define source-to-target mapping.
3. Create baseline Python track validator and simulator package.
4. Add Rust workspace skeleton and CI without production endpoints.
5. Add load/benchmark harness and baseline report.
6. Start parity implementation with session/config + read-only public snapshot endpoints.

## Current status

- Audit branch only; documentation is not yet merged to `main`.
- No application source has been changed.
- No tests or benchmarks have been run as part of the static audit.
- No production service or data has been touched.
