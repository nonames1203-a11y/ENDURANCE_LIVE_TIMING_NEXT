import json
from pathlib import Path

from endurance_sim.race import RaceSimulator, TrackPath, load_race_config

ROOT = Path(__file__).resolve().parents[2]


def _track():
    return TrackPath(json.loads((ROOT / "testdata" / "track.json").read_text(encoding="utf-8")))


def test_generates_legacy_telemetry_speed_and_game_lap_payloads(tmp_path):
    config = {
        "duration_seconds": 60,
        "sample_interval_ms": 1000,
        "checkpoints_per_lap": 40,
        "cars": [
            {
                "name": "SIM_CAR_1",
                "number": 1,
                "class": "GT3",
                "speed_mps": 110,
                "drivers": ["SIM_DRIVER_A", "SIM_DRIVER_B"],
                "driver_swap_seconds": 20000 / 1000,
                "pit_stops": [{"at_seconds": 10, "duration_seconds": 2}],
            }
        ],
    }
    path = tmp_path / "race-config.json"
    path.write_text(json.dumps(config), encoding="utf-8")
    race_config = load_race_config(path)
    frames = list(RaceSimulator(_track(), race_config).frames())
    assert frames[0]["telemetry"][0]["name"] == "SIM_DRIVER_A"
    assert frames[20]["telemetry"][0]["name"] == "SIM_DRIVER_B"
    pit_frame = frames[10]
    assert pit_frame["telemetry"][0]["inPit"] is True
    assert pit_frame["speed"][0]["speed"] == 0
    assert pit_frame["speed"][0]["rpm"] == 0
    assert frames[0]["speed"][0]["car"] == 1
    assert frames[0]["speed"][0]["rpm"] > 0
    assert frames[12]["speed"][0]["fuel"] == 1.0
    assert any(frame["lapdone"] for frame in frames)
    lap_event = next(event for frame in frames for event in frame["lapdone"])
    assert {"name", "car", "lap", "time", "at"} <= lap_event.keys()


def test_generates_time_gap_and_respects_track_bounds():
    config_path = ROOT / "simulator" / "configs" / "endurance.synthetic.example.json"
    config = load_race_config(config_path, duration_seconds=5)
    frames = list(RaceSimulator(_track(), config).frames())
    frame = frames[-1]
    rows = frame["telemetry"]
    assert len(rows) == 6
    assert any(row["timeDiff"] > 0 for row in rows)
    track = _track()
    for row in rows:
        x = row["position"]["x"]
        y = row["position"]["y"]
        assert min(point[0] for point in track.points) - 1 <= x <= max(point[0] for point in track.points) + 1
        assert min(point[1] for point in track.points) - 1 <= y <= max(point[1] for point in track.points) + 1


def test_rejects_duplicate_car_numbers(tmp_path):
    config = {
        "duration_seconds": 10,
        "sample_interval_ms": 1000,
        "checkpoints_per_lap": 40,
        "cars": [
            {"name": "A", "number": 1, "class": "GT3", "speed_mps": 40, "drivers": ["A"]},
            {"name": "B", "number": 1, "class": "GT4", "speed_mps": 40, "drivers": ["B"]},
        ],
    }
    path = tmp_path / "race.json"
    path.write_text(json.dumps(config), encoding="utf-8")
    try:
        load_race_config(path)
    except ValueError as error:
        assert "unique" in str(error)
    else:
        raise AssertionError("duplicate car numbers must be rejected")

def test_rejects_driver_assigned_to_two_cars(tmp_path):
    config = {
        "duration_seconds": 10,
        "sample_interval_ms": 1000,
        "checkpoints_per_lap": 40,
        "cars": [
            {"name": "A", "number": 1, "class": "GT3", "speed_mps": 40, "drivers": ["SHARED"]},
            {"name": "B", "number": 2, "class": "GT4", "speed_mps": 40, "drivers": ["SHARED"]},
        ],
    }
    path = tmp_path / "race.json"
    path.write_text(json.dumps(config), encoding="utf-8")
    try:
        load_race_config(path)
    except ValueError as error:
        assert "already assigned" in str(error)
    else:
        raise AssertionError("driver identity must be unique across cars")


def test_rejects_overlapping_pit_stops(tmp_path):
    config = {
        "duration_seconds": 10,
        "sample_interval_ms": 1000,
        "checkpoints_per_lap": 40,
        "cars": [
            {
                "name": "A",
                "number": 1,
                "class": "GT3",
                "speed_mps": 40,
                "drivers": ["A"],
                "pit_stops": [
                    {"at_seconds": 2, "duration_seconds": 5},
                    {"at_seconds": 6, "duration_seconds": 3},
                ],
            }
        ],
    }
    path = tmp_path / "race.json"
    path.write_text(json.dumps(config), encoding="utf-8")
    try:
        load_race_config(path)
    except ValueError as error:
        assert "overlap" in str(error)
    else:
        raise AssertionError("overlapping pit stops must be rejected")

def test_on_track_stop_creates_stationary_hazard_without_pit_flag(tmp_path):
    config = {
        "duration_seconds": 20,
        "sample_interval_ms": 1000,
        "checkpoints_per_lap": 40,
        "cars": [
            {
                "name": "HAZARD_CAR",
                "number": 1,
                "class": "GT3",
                "speed_mps": 50,
                "drivers": ["HAZARD_DRIVER"],
                "on_track_stops": [{"at_seconds": 10, "duration_seconds": 5}],
            }
        ],
    }
    path = tmp_path / "hazard.json"
    path.write_text(json.dumps(config), encoding="utf-8")
    frames = list(RaceSimulator(_track(), load_race_config(path)).frames())
    stopped = frames[10:15]
    assert all(frame["telemetry"][0]["inPit"] is False for frame in stopped)
    assert all(frame["telemetry"][0]["pitSince"] == 0 for frame in stopped)
    assert all(frame["speed"][0]["speed"] == 0 for frame in stopped)
    assert all(frame["speed"][0]["rpm"] == 0 for frame in stopped)
    positions = [frame["telemetry"][0]["position"] for frame in stopped]
    assert all(position == positions[0] for position in positions)
    assert frames[15]["speed"][0]["speed"] > 0


def test_rejects_overlapping_pit_and_on_track_stops(tmp_path):
    config = {
        "duration_seconds": 20,
        "sample_interval_ms": 1000,
        "checkpoints_per_lap": 40,
        "cars": [
            {
                "name": "A",
                "number": 1,
                "class": "GT3",
                "speed_mps": 40,
                "drivers": ["A"],
                "pit_stops": [{"at_seconds": 5, "duration_seconds": 10}],
                "on_track_stops": [{"at_seconds": 10, "duration_seconds": 3}],
            }
        ],
    }
    path = tmp_path / "race.json"
    path.write_text(json.dumps(config), encoding="utf-8")
    try:
        load_race_config(path)
    except ValueError as error:
        assert "may not overlap" in str(error)
    else:
        raise AssertionError("pit and on-track stops must not overlap")


def test_reference_three_hour_three_class_endurance_scenario_is_deterministic():
    config_path = ROOT / "simulator" / "configs" / "endurance.synthetic.example.json"
    config = load_race_config(config_path)
    assert config.duration_ms == 10_800_000
    assert len(config.cars) == 6
    assert {car.class_name for car in config.cars} == {"GT3", "GT4", "TCR"}

    simulator = RaceSimulator(_track(), config)
    frames = simulator.frames()
    first = next(frames)
    assert len(first["telemetry"]) == 6
    assert len(first["speed"]) == 6

    # The reference scenario is streamed rather than retained in memory.
    frame_count = 1
    driver_after_swap = None
    pit_seen = False
    on_track_stop_seen = False
    for frame in frames:
        frame_count += 1
        elapsed_ms = frame["elapsed_ms"]
        if elapsed_ms == 1_800_000:
            driver_after_swap = frame["telemetry"][0]["name"]
        if elapsed_ms == 2_400_000:
            pit_seen = frame["telemetry"][0]["inPit"] is True
        if elapsed_ms == 4_200_000:
            on_track_stop_seen = any(
                sample["speed"] == 0 and not row["inPit"]
                for row, sample in zip(frame["telemetry"], frame["speed"], strict=True)
            )

    assert frame_count == 10_801
    assert driver_after_swap == config.cars[0].drivers[1]
    assert pit_seen
    assert on_track_stop_seen
