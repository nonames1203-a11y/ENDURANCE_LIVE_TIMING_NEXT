"""Read-only validator for FiveM/GTA track-map JSON."""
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
    point_count: int
    pit_point_count: int
    turn_count: int
    width_marker_count: int
    closed: bool
    track_length_units: float
    minimum: tuple[float, float] | None
    maximum: tuple[float, float] | None
    errors: tuple[str, ...]

    @property
    def valid(self) -> bool:
        return not self.errors


def _coordinate(value: Any) -> tuple[float, float] | None:
    if not isinstance(value, (list, tuple)) or len(value) != 2:
        return None
    try:
        x, y = float(value[0]), float(value[1])
    except (TypeError, ValueError):
        return None
    if not math.isfinite(x) or not math.isfinite(y):
        return None
    return x, y


def _length(points: list[tuple[float, float]]) -> float:
    if len(points) < 2:
        return 0.0
    return sum(math.dist(points[index - 1], points[index]) for index in range(1, len(points))) + math.dist(
        points[-1], points[0]
    )


def validate_track(document: Any) -> TrackReport:
    errors: list[str] = []
    if not isinstance(document, dict):
        return TrackReport(0, 0, 0, 0, False, 0.0, None, None, ("track root must be a JSON object",))

    raw_points = document.get("points")
    if not isinstance(raw_points, list):
        raw_points = []
        errors.append("points must be an array")
    points = [point for raw in raw_points if (point := _coordinate(raw)) is not None]
    if len(points) != len(raw_points):
        errors.append("one or more track points are invalid")
    if not 25 <= len(points) <= 6000:
        errors.append("track points must contain between 25 and 6000 valid coordinates")

    closed = document.get("closed") is True
    if not closed:
        errors.append("track map must be marked closed")

    raw_pit = document.get("pit", [])
    if not isinstance(raw_pit, list):
        raw_pit = []
        errors.append("pit must be an array")
    pit_points = [point for raw in raw_pit if (point := _coordinate(raw)) is not None]
    if len(pit_points) != len(raw_pit) or len(pit_points) > 700:
        errors.append("pit points contain invalid coordinates or exceed 700 points")

    for key in ("pitIn", "pitOut"):
        if document.get(key) is not None and _coordinate(document[key]) is None:
            errors.append(f"{key} must be a finite [x, y] coordinate")

    raw_turns = document.get("turns", [])
    if not isinstance(raw_turns, list):
        raw_turns = []
        errors.append("turns must be an array")
    valid_turns = 0
    for turn in raw_turns:
        if not isinstance(turn, dict) or _coordinate(turn.get("p")) is None:
            errors.append("one or more turn markers are invalid")
            continue
        name = turn.get("name", "")
        if not isinstance(name, str):
            errors.append("turn marker names must be strings")
            continue
        if len(name) > 20:
            errors.append("turn marker names must be at most 20 characters")
            continue
        valid_turns += 1

    raw_widths = document.get("widths", [])
    if not isinstance(raw_widths, list):
        raw_widths = []
        errors.append("widths must be an array")
    valid_widths = 0
    for marker in raw_widths:
        if not isinstance(marker, dict) or _coordinate(marker.get("p")) is None:
            errors.append("one or more width markers have invalid coordinates")
            continue
        try:
            half_width = float(marker.get("h"))
        except (TypeError, ValueError):
            errors.append("track half-width must be numeric")
            continue
        if not math.isfinite(half_width) or not 0 < half_width <= 60:
            errors.append("track half-width must be greater than 0 and at most 60")
            continue
        valid_widths += 1

    track_length = _length(points)
    if points and track_length < 400:
        errors.append("closed track length must be at least 400 coordinate units")

    minimum = (
        (min(point[0] for point in points), min(point[1] for point in points)) if points else None
    )
    maximum = (
        (max(point[0] for point in points), max(point[1] for point in points)) if points else None
    )
    circuit = document.get("circuit", "")
    if not isinstance(circuit, str):
        errors.append("circuit must be a string")

    return TrackReport(
        point_count=len(points),
        pit_point_count=len(pit_points),
        turn_count=valid_turns,
        width_marker_count=valid_widths,
        closed=closed,
        track_length_units=round(track_length, 3),
        minimum=minimum,
        maximum=maximum,
        errors=tuple(dict.fromkeys(errors)),
    )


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
