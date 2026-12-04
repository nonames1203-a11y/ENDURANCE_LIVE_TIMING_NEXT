# End-to-end migration parity matrix

Date: 2026-12-04  
Baseline: legacy Go `ENDURANCE_TEST_minor_updates`; Rust target: this repository's `main` plus open feature branches.

This is an implementation ledger, not a claim of parity. A feature is considered migrated only when its write path, read model, persistence/recovery behavior, and golden tests are all present.

## 1. API and ingest contract

| Legacy Go route | Rust route | Current evidence | Status / missing acceptance |
|---|---|---|---|
| `POST /api/telemetry` | `POST /api/v1/telemetry` | Authenticated bounded JSON array; checkpoint telemetry applied to in-memory engine | Partial: verify pit, stale/out-of-order samples, position, and reset/session semantics against Go fixtures |
| `POST /api/speed` | `POST /api/v1/speed` | Numeric validation and speed sample applied to configured roster | Partial: freshness, alias keys, fuel history, vehicle overlays and public read path remain |
| `POST /api/lap` | `POST /api/v1/lap` | Personal lap panel values validated and stored in process memory on PR #16 branch | Pending PR/CI; public speedo read model, exact legacy keying and expiry/clear semantics remain |
| `POST /api/lapdone` | `POST /api/v1/lapdone` | Official game lap attributed to configured car/driver and stored in engine memory | Partial: corrections, reset floor, session filtering, lap lists and result integration need parity tests |

## 2. Public read models

| Legacy Go route | Rust route | Status |
|---|---|---|
| `GET /api/public/live` | `GET /api/v1/public/live` | Initial classification/live payload exists; complete JSON field parity and cache behavior not established |
| `GET /api/public/pos` | — | Not migrated |
| `GET /api/public/stats` | — | Not migrated |
| `GET /api/public/sectors` | — | Not migrated |
| `GET /api/public/track` | — | Not migrated |
| `GET /api/public/speedo` | — | Not migrated |
| `GET /api/public/driver` | — | Not migrated |
| `GET /live.json` | — | Not migrated |
| `GET /flags.json`, `GET /laps.json` | — | Not migrated |

## 3. Admin, steward and session control

The Go backend also exposes admin state/configuration, start/cancel/reset, session lifecycle, calibration, rules, incidents/penalties, endurance classes/entries/driver changes, track learning/import/export/select/marks, diagnostics and WebSocket routes. No equivalent Rust route set is currently exposed.

These operations are deliberately not treated as migrated merely because domain structs or internal engine event types exist. Each requires authenticated route adapters, validation parity, persistence semantics, auditability, and integration tests.

## 4. Domain acceptance

| Domain | Existing Rust foundation | Required Go-parity evidence |
|---|---|---|
| Overall/class classification | Engine classification and roster model | Golden fixtures for ties, missing laps, class order, finishers and penalties |
| Driver swaps/stints | Car/driver progress model | Carry-forward checkpoint math, active-driver selection, stint duration and swap-at-boundary tests |
| Pit | Initial engine pit state/events | Pit grace window, stop counting, pit total, entry/exit and false-positive tests |
| Game lap vs checkpoint lap | Separate input types | Preserve strict game-lap source for Last/Best while checkpoint source remains for progress/gap/sectors |
| Blue Flag | Initial state/event types | Approach/target selection, ignore counter, decay, penalty rules, spectator exclusion, overlay compatibility |
| Yellow / double yellow | Hazard and event types | Track position association, severity, debounce/clear, neutralization and overlay output |
| Collision / steward | Initial hazard/event domain | Incident attribution, duplicate suppression, review/auto rules, penalty/dismiss workflow |
| Session lifecycle | Session domain model | Start/cancel/pause/red-flag/resume/end/reset and timer boundary parity |
| Track geometry | Track fixture and Python validator | Exact coordinate bounds, pit lane, learned map revisions and out-of-track filtering |

## 5. Persistence, recovery and rollout

- The Rust API currently stores race engine and lap-panel state in process memory. A restart loses that runtime state.
- PostgreSQL migration 0001 is a schema foundation only. There is no proven SQLx repository adapter, legacy JSON/archive importer, dual-write, restore drill, or production migration.
- Legacy Go JSON state and its encrypted object-storage backups remain the fallback source of truth.
- No production database, storage bucket, backend deployment, Cloudflare configuration, or traffic routing has been changed.
- Shadow mode, reconciliation, canary, rollback and cutover are not yet performed.

## 6. Simulator and load-test boundaries

- `testdata/track.json` is the checked-in GTA/FiveM coordinate fixture used by the offline Python simulator.
- The example scenario has six synthetic cars across GT3, GT4 and TCR, two drivers per car, driver swaps, pit stops and one on-track stop. It is a test fixture, not a real event roster.
- The replay adapter and PowerShell orchestration currently use legacy Go route paths such as `/api/telemetry` and `/api/public/live`. They are not yet compatible with the Rust `/api/v1/*` API.
- The k6 spectator script calls legacy public paths (`/api/public/live`, `/pos`, `/sectors`, `/driver`, `/stats`). Do not point it at the Rust API until equivalent endpoints or an explicit adapter exist.
- A generated 3-hour scenario and a 200-VU k6 test are separate checks. Passing one does not prove the other, and neither proves in-game CEF FPS.

## 7. Required gates for stages 1–8

1. **Contract parity:** capture sanitized Go request/response fixtures; Rust adapters pass exact schema, validation, auth and boundary tests.
2. **Read/write parity:** every migrated ingest route has its corresponding public/admin read model and cache semantics.
3. **Domain parity:** deterministic golden tests cover all race-control, timing, pit, stint, class and session transitions.
4. **Persistence:** SQLx adapter, idempotent importer, source/target counts and checksums, backup and isolated restore drill.
5. **Simulator:** actual track geometry, three classes, driver swaps, pits, hazards and lap progression validated in a full-duration offline run.
6. **Load:** 200 spectators for 3 hours against an isolated staging target, with ingest/replay concurrent; record p50/p95/p99, error rate, CPU, memory, DB connections and queue/lock contention.
7. **FiveM/frontend:** protocol compatibility and CEF in-game profiling; measure FPS before/after with identical scene, cars and overlay settings.
8. **Release:** shadow compare against Go, reconcile outputs, canary, rollback rehearsal, then explicit production cutover approval.

## Current release decision

**Not production-ready.** Keep Go active. The Rust service is an isolated migration target until all relevant gates are evidenced and reviewed.
