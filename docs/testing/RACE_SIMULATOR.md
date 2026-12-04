# Deterministic FiveM-shaped race simulator

The Python simulator uses the exact legacy telemetry field shape accepted by `POST /api/telemetry` and emits separate request payloads for `POST /api/speed` and `POST /api/lapdone`. It does not send network traffic. Output is offline JSON Lines so a later replay/load-test adapter can add current epoch timestamps and route requests to an isolated staging backend.

## Track model

The simulator reads the original track JSON with `points`, `pit`, `pitIn`, `pitOut`, `turns` and `widths`. It interpolates position along the closed loop, pauses distance during configured pit stops, and produces GTA world coordinates.

## Endurance behavior

- One active game account per car at a time.
- Checkpoint counters are driver-local and reset at driver swaps, matching the legacy engine's per-driver counter aggregation.
- Car-level progress continues across driver changes.
- Driver swaps are time-configurable.
- Pit stops pause distance, set `inPit` / `pitSince`, and refill fuel at service completion.\n- Optional on-track stoppages pause a car outside the pit lane with `inPit=false`; these are hazard stimuli for Yellow Flag detection.
- Game lap completion events are attributed to the active driver at the crossing.
- Speedometer samples use metres/second, fractional fuel/health and a car number for endurance mapping.
- Telemetry frame is capped at 256 cars, matching the legacy endpoint.

## Run locally

```powershell
python -m pip install -e "./simulator[dev]"
endurance-race-sim --track ".\testdata\track.json" --config ".\simulator\configs\endurance.synthetic.example.json" --output ".\artifacts\race-scenario.jsonl"
```

The example config contains synthetic names only: 3 classes, 6 cars, two driver accounts per car, scheduled driver swaps and pit stops. Replace it with the real event roster before using it for an event-specific test.

The example duration is 3 hours at one telemetry frame per second. It is an offline scenario generator, not a live load test or a proof of production capacity. The spectator workload (for example 200 viewers) is a separate k6 scenario.


## Validation boundary (important)

The simulator is currently an **offline scenario generator**. The checked-in reference config represents 3 classes (GT3, GT4, TCR), 6 synthetic cars and 12 synthetic driver accounts over 3 hours. The simulator does not itself load-test spectators, prove backend capacity, or validate the in-game overlay's FPS.

The replay adapter and orchestration script currently speak the legacy Go API paths (`/api/telemetry`, `/api/speed`, `/api/lapdone`, and `/api/public/live`). The Rust API currently exposes versioned `/api/v1/*` paths and only an initial public live read model. Therefore, run the existing end-to-end replay and k6 workflow only against an isolated legacy-compatible staging backend until a versioned Rust adapter and all spectator read endpoints are implemented. Never use the production backend for this replay.

A full-duration regression test streams all 10,801 frames (including t=0) without retaining the scenario in memory and checks the three classes, driver swap, pit stop and on-track stoppage. This validates scenario generation only; it is not the 200-spectator / 3-hour staging acceptance test.
