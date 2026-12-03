"""Explicit opt-in replay of an offline scenario to an isolated backend."""
from __future__ import annotations

import argparse
import ipaddress
import json
import math
import os
import sys
import time
from pathlib import Path
from urllib.error import HTTPError, URLError
from urllib.parse import urlparse
from urllib.request import Request, urlopen
from typing import Any


def _is_local(host: str | None) -> bool:
    if not host or host.lower() == "localhost":
        return True
    try:
        address = ipaddress.ip_address(host)
    except ValueError:
        return False
    return address.is_loopback or address.is_private


def _post(base_url: str, path: str, payload: Any, token: str, timeout: float) -> None:
    body = json.dumps(payload, separators=(",", ":"), allow_nan=False).encode("utf-8")
    request = Request(
        base_url.rstrip("/") + path,
        data=body,
        headers={
            "Authorization": "Bearer " + token,
            "Content-Type": "application/json",
            "Accept": "application/json",
        },
        method="POST",
    )
    with urlopen(request, timeout=timeout) as response:
        if not 200 <= response.status < 300:
            raise RuntimeError(f"{path} returned HTTP {response.status}")


def replay_scenario(
    scenario_path: Path,
    base_url: str,
    token: str,
    speed_factor: float = 1.0,
    max_frames: int | None = None,
    timeout: float = 10.0,
    allow_remote: bool = False,
) -> dict[str, int]:
    parsed = urlparse(base_url)
    if parsed.scheme not in {"http", "https"} or not parsed.netloc:
        raise ValueError("base URL must be an absolute HTTP(S) URL")
    if not _is_local(parsed.hostname) and not allow_remote:
        raise ValueError("remote replay requires explicit allow_remote opt-in")
    if not token:
        raise ValueError("INGEST_KEY is required")
    if not math.isfinite(speed_factor) or speed_factor <= 0:
        raise ValueError("speed_factor must be finite and greater than zero")
    if not math.isfinite(timeout) or timeout <= 0:
        raise ValueError("timeout must be finite and greater than zero")
    if max_frames is not None and max_frames < 1:
        raise ValueError("max_frames must be positive when specified")

    base_epoch_ms = time.time_ns() // 1_000_000
    start_clock = time.monotonic()
    frames = telemetry_requests = speed_requests = lap_requests = 0
    with scenario_path.open(encoding="utf-8") as source:
        for line_number, line in enumerate(source, 1):
            if not line.strip():
                continue
            if max_frames is not None and frames >= max_frames:
                break
            try:
                frame = json.loads(line)
                elapsed_ms = int(frame["elapsed_ms"])
                telemetry = frame["telemetry"]
                speed = frame["speed"]
                lapdone = frame["lapdone"]
            except (KeyError, TypeError, ValueError, json.JSONDecodeError) as error:
                raise ValueError(f"invalid scenario frame on line {line_number}: {error}") from error

            target = elapsed_ms / 1000 / speed_factor
            delay = target - (time.monotonic() - start_clock)
            if delay > 0:
                time.sleep(delay)

            rows = []
            for original in telemetry:
                row = dict(original)
                row["t"] = base_epoch_ms + elapsed_ms
                if row.get("pitSince", 0):
                    row["pitSince"] = base_epoch_ms + int(row["pitSince"])
                rows.append(row)
            _post(base_url, "/api/telemetry", rows, token, timeout)
            telemetry_requests += 1

            for item in speed:
                _post(base_url, "/api/speed", item, token, timeout)
                speed_requests += 1

            for item in lapdone:
                event = dict(item)
                event["at"] = base_epoch_ms + int(event["at"])
                _post(base_url, "/api/lapdone", event, token, timeout)
                lap_requests += 1

            frames += 1

    return {
        "frames": frames,
        "telemetry_requests": telemetry_requests,
        "speed_requests": speed_requests,
        "lapdone_requests": lap_requests,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", type=Path, required=True)
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--speed-factor", type=float, default=1.0)
    parser.add_argument("--max-frames", type=int)
    parser.add_argument("--timeout", type=float, default=10.0)
    parser.add_argument("--allow-remote", action="store_true")
    args = parser.parse_args()
    host = urlparse(args.base_url).hostname
    if not _is_local(host) and not args.allow_remote:
        print("refusing remote backend; pass --allow-remote only for an isolated staging target", file=sys.stderr)
        return 2
    token = os.environ.get("INGEST_KEY", "")
    try:
        result = replay_scenario(
            args.scenario,
            args.base_url,
            token,
            args.speed_factor,
            args.max_frames,
            args.timeout,
            args.allow_remote,
        )
    except (OSError, TypeError, ValueError, RuntimeError, HTTPError, URLError) as error:
        print(f"replay stopped: {error}", file=sys.stderr)
        return 1
    print(json.dumps({**result, "base_url": args.base_url, "remote_opt_in": args.allow_remote}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
