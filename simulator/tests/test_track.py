import json
import math
from pathlib import Path

from endurance_sim.track import validate_track


def _closed_track():
    points = [
        [100 * math.cos(index * 2 * math.pi / 32), 100 * math.sin(index * 2 * math.pi / 32)]
        for index in range(32)
    ]
    return {
        "points": points,
        "pit": [[1.0, 2.0]],
        "closed": True,
        "circuit": "fixture",
        "pitIn": [3.0, 4.0],
        "pitOut": [5.0, 6.0],
        "turns": [{"p": [7.0, 8.0]}],
        "widths": [{"p": [9.0, 10.0], "h": 11.7}],
    }


def test_validates_complete_track_schema():
    report = validate_track(_closed_track())
    assert report.valid
    assert report.point_count == 32
    assert report.pit_point_count == 1
    assert report.turn_count == 1
    assert report.width_marker_count == 1
    assert report.track_length_units > 600
    assert report.minimum is not None
    assert report.maximum is not None


def test_rejects_open_or_too_short_track():
    track = _closed_track()
    track["closed"] = False
    track["points"] = [[0, 0], [10, 10]]
    report = validate_track(track)
    assert not report.valid
    assert any("closed" in error for error in report.errors)
    assert any("25 and 6000" in error for error in report.errors)


def test_rejects_non_finite_coordinates_and_invalid_width():
    track = _closed_track()
    track["points"][0] = [float("nan"), 2]
    track["widths"] = [{"p": [1, 2], "h": 0}]
    report = validate_track(track)
    assert not report.valid
    assert any("track points" in error for error in report.errors)
    assert any("half-width" in error for error in report.errors)


def test_validates_the_previous_user_supplied_track_fixture():
    fixture = Path(__file__).resolve().parents[2] / "testdata" / "track.json"
    track = json.loads(fixture.read_text(encoding="utf-8"))
    report = validate_track(track)
    assert report.valid, report.errors
    assert report.point_count == 99
    assert report.pit_point_count == 3
    assert report.turn_count == 14
    assert report.width_marker_count == 1
    assert report.closed is True
