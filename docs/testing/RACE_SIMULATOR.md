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
