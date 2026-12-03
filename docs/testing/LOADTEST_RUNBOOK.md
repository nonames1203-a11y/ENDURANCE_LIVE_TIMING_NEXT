# Endurance simulator + 200 spectator load-test runbook

## What is exercised

This test is based on the actual legacy request contracts, not a generic HTTP-only workload:

- `POST /api/telemetry`: one snapshot array per simulation tick, using the exact legacy row fields `name`, `checkpoints`, `timeDiff`, `inPit`, `pitSince`, `t` and `position{x,y,z}`.
- `POST /api/speed`: per-car speedometer samples in metres/second, RPM, gear, fractional fuel/health and endurance car number.
- `POST /api/lapdone`: game lap completion attributed to the active driver at the finish-line crossing.
- 200 live spectator VUs: `/api/public/live` every 1 second, `/api/public/sectors` every 1.5 seconds, `/api/public/pos` every 0.5 seconds, and `/api/public/track` only when the track revision changes.
- Optional selected-driver detail polling every 1 second and optional stats-page viewers every 5 seconds.

The Python engine follows the real track polyline, pauses car distance during pit stops, keeps car progress across driver swaps, resets driver-local checkpoint counts at swaps, and emits GTA world coordinates.

## Important prerequisites

1. Use an isolated staging backend and staging data volume. Do not run synthetic telemetry against the active production race.
2. Create the event, classes, car entries and exact driver account names in the backend admin UI first. The simulator does not create admin records.
3. Set the session to **running / endurance** before starting the orchestrator.
4. Ensure the configured car numbers and driver names match the backend entries exactly. In endurance mode, the backend maps speed and lap events from the car number to the active driver/stint.
5. Set the staging `INGEST_KEY` in the PowerShell prompt. It is sent only in the Authorization bearer header; it is never placed in the URL.
6. Ensure no other simulator or FiveM bridge is sending telemetry into the same staging session.

## Example roster

`simulator/configs/endurance.synthetic.example.json` is intentionally synthetic: three classes, six cars and two driver identities per car. Replace those identities, car numbers, class labels, speed profiles and pit schedules with the roster prepared for the target event. The current example is not the real event roster.

The sample runs for 10,800 seconds (3 hours) with one frame per second. It writes an offline JSONL scenario first; replay then adjusts relative times to the current epoch and posts them in real time.

## Start from PowerShell

From the repository root:

```powershell
.scripts\run-endurance-simulation.ps1 -BaseUrl "https://YOUR-ISOLATED-STAGING-HOST" -AllowRemote -Spectators 200 -LoadDuration "3h" -SimulationSeconds 10800
```

The script:
- asks for a secure ingest key if `INGEST_KEY` is not already in the process environment;
- requires typing `STAGING` for any non-local target;
- checks that the public API reports a running endurance session;
- generates the scenario using the supplied track JSON;
- starts the authenticated telemetry replay and k6 spectator workload together;
- writes logs and a k6 summary under `artifacts/`.

A short staging smoke test can use `-SimulationSeconds 120 -LoadDuration "2m"`. Use the full 3-hour run only after the smoke test passes.

## Result review

Review:
- `artifacts/k6-summary.json`: request counts, p50/p95/p99, failure rate and thresholds;
- `artifacts/k6-spectators.log` and `k6-spectators-error.log`;
- `artifacts/race-replay.log` and `race-replay-error.log`;
- backend CPU, memory, restarts, request latency, cache hit rate, lock contention and data growth;
- the live timing UI during the race, including positions, sectors, driver changes, pit stops, lap history and Race Control.

The current k6 thresholds are initial guardrails, not a capacity claim. The test has not been run against staging or production from this repository. Do not interpret a passing synthetic test as proof of real-world capacity until it is repeated with the actual roster, CEF clients and the target deployment.
