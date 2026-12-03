"""Conservative JSON track-coordinate validator; it does not alter source files."""
from __future__ import annotations

import argparse
import json
import math
import sys
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class TrackReport:
    points: int
    invalid_points: int
    minimum: tuple[float, float, float] | None
    maximum: tuple[float, float, float] | None

    @property
    def valid(self) -> bool:
        return self.points > 0 and self.invalid_points == 0


def _point(value: Any) -> tuple[float, float, float] | None:
    if isinstance(value, dict):
        lowered = {str(key).lower(): item for key, item in value.items()}
        keys = (("x", "y", "z"), ("x", "y"))
        for candidate in keys:
            if all(key in lowered for key in candidate):
                try:
                    coords = [float(lowered[key]) for key in candidate]
                except (TypeError, ValueError):
                    return None
                if len(coords) == 2:
                    coords.append(0.0)
                if all(math.isfinite(item) for item in coords):
                    return tuple(coords)  # type: ignore[return-value]
                return None
    if isinstance(value, (list, tuple)) and len(value) >= 2:
        try:
            coords = [float(item) for item in value[:3]]
        except (TypeError, ValueError):
            return None
        if len(coords) == 2:
            coords.append(0.0)
        if all(math.isfinite(item) for item in coords):
            return tuple(coords)  # type: ignore[return-value]
    return None


def validate_track(document: Any) -> TrackReport:
    points: list[tuple[float, float, float]] = []
    invalid = 0

    def walk(node: Any) -> None:
        nonlocal invalid
        candidate = _point(node)
        if candidate is not None:
            points.append(candidate)
            return
        if isinstance(node, dict):
            lowered = {str(key).lower() for key in node}
            if "x" in lowered and "y" in lowered:
                invalid += 1
                return
            for child in node.values():
                walk(child)
        elif isinstance(node, list):
            for child in node:
                walk(child)

    walk(document)
    if not points:
        return TrackReport(0, invalid, None, None)
    minimum = tuple(min(point[index] for point in points) for index in range(3))
    maximum = tuple(max(point[index] for point in points) for index in range(3))
    return TrackReport(len(points), invalid, minimum, maximum)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("track_json", type=Path)
    args = parser.parse_args()
    try:
        document = json.loads(args.track_json.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"cannot read track JSON: {error}", file=sys.stderr)
        return 2
    report = validate_track(document)
    print(json.dumps({**asdict(report), "valid": report.valid}, indent=2))
    return 0 if report.valid else 1


if __name__ == "__main__":
    raise SystemExit(main())
