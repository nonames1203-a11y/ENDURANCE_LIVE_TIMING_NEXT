"""Deterministic, offline FiveM-shaped endurance race simulator."""
from __future__ import annotations

import argparse
import bisect
import itertools
import json
import math
import sys
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from endurance_sim.track import validate_track


@dataclass(frozen=True)
class PitStop:
    at_ms: int
    duration_ms: int


@dataclass(frozen=True)
class CarConfig:
    name: str
    number: int
    class_name: str
    team: str
    speed_mps: float
    start_offset_units: float
    drivers: tuple[str, ...]
    driver_swap_ms: int
    fuel_laps: float
    pit_stops: tuple[PitStop, ...]
    on_track_stops: tuple[PitStop, ...]
    z: float


@dataclass(frozen=True)
class RaceConfig:
    duration_ms: int
    sample_interval_ms: int
    checkpoints_per_lap: int
    cars: tuple[CarConfig, ...]


class TrackPath:
    def __init__(self, document: dict[str, Any]):
        report = validate_track(document)
        if not report.valid:
            raise ValueError("invalid track map: " + "; ".join(report.errors))
        self.points = [tuple(map(float, point)) for point in document["points"]]
        self.pit_points = [tuple(map(float, point)) for point in document.get("pit", [])]
        self.pit_in = tuple(map(float, document["pitIn"])) if document.get("pitIn") else None
        self.lengths = [0.0]
        for index, point in enumerate(self.points):
            nxt = self.points[(index + 1) % len(self.points)]
            self.lengths.append(self.lengths[-1] + math.dist(point, nxt))
        self.length = self.lengths[-1]
        if self.length <= 0:
            raise ValueError("track path length must be positive")
        self.corner_factors: list[float] = []
        for index, point in enumerate(self.points):
            previous = self.points[index - 1]
            following = self.points[(index + 1) % len(self.points)]
            incoming = (point[0] - previous[0], point[1] - previous[1])
            outgoing = (following[0] - point[0], following[1] - point[1])
            incoming_length = math.hypot(*incoming)
            outgoing_length = math.hypot(*outgoing)
            if incoming_length == 0 or outgoing_length == 0:
                factor = 1.0
            else:
                cosine = (
                    incoming[0] * outgoing[0] + incoming[1] * outgoing[1]
                ) / (incoming_length * outgoing_length)
                angle = math.acos(max(-1.0, min(1.0, cosine)))
                factor = 1.0 - 0.25 * angle / math.pi
            self.corner_factors.append(factor)
        mean_factor = sum(self.corner_factors) / len(self.corner_factors)
        self.corner_factors = [
            min(1.18, max(0.72, factor / mean_factor)) for factor in self.corner_factors
        ]
        self.pit_cumulative = [0.0]
        for index in range(1, len(self.pit_points)):
            self.pit_cumulative.append(
                self.pit_cumulative[-1] + math.dist(self.pit_points[index - 1], self.pit_points[index])
            )

    @staticmethod
    def _interpolate(a: tuple[float, float], b: tuple[float, float], fraction: float) -> tuple[float, float]:
        return a[0] + (b[0] - a[0]) * fraction, a[1] + (b[1] - a[1]) * fraction

    def position_at(self, distance: float) -> tuple[float, float]:
        target = distance % self.length
        index = min(bisect.bisect_right(self.lengths, target) - 1, len(self.points) - 1)
        segment_length = self.lengths[index + 1] - self.lengths[index]
        fraction = 0.0 if segment_length <= 0 else (target - self.lengths[index]) / segment_length
        return self._interpolate(self.points[index], self.points[(index + 1) % len(self.points)], fraction)

    def speed_factor_at(self, distance: float) -> float:
        target = distance % self.length
        index = min(bisect.bisect_right(self.lengths, target) - 1, len(self.points) - 1)
        segment_length = self.lengths[index + 1] - self.lengths[index]
        fraction = 0.0 if segment_length <= 0 else (target - self.lengths[index]) / segment_length
        first = self.corner_factors[index]
        second = self.corner_factors[(index + 1) % len(self.corner_factors)]
        return first + (second - first) * fraction

    def pit_position_at(self, fraction: float) -> tuple[float, float]:
        if len(self.pit_points) < 2 or self.pit_cumulative[-1] <= 0:
            return self.pit_in or self.points[0]
        target = min(1.0, max(0.0, fraction)) * self.pit_cumulative[-1]
        index = min(bisect.bisect_right(self.pit_cumulative, target) - 1, len(self.pit_points) - 2)
        segment_length = self.pit_cumulative[index + 1] - self.pit_cumulative[index]
        local = 0.0 if segment_length <= 0 else (target - self.pit_cumulative[index]) / segment_length
        return self._interpolate(self.pit_points[index], self.pit_points[index + 1], local)


def load_race_config(path: Path, duration_seconds: float | None = None) -> RaceConfig:
    raw = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(raw, dict):
        raise TypeError("race config root must be an object")
    duration = duration_seconds if duration_seconds is not None else raw.get("duration_seconds", 180)
    interval = int(raw.get("sample_interval_ms", 1000))
    checkpoints = int(raw.get("checkpoints_per_lap", 40))
    if not math.isfinite(float(duration)) or float(duration) <= 0:
        raise ValueError("duration_seconds must be positive")
    if not 100 <= interval <= 10_000:
        raise ValueError("sample_interval_ms must be between 100 and 10000")
    if not 1 <= checkpoints <= 60:
        raise ValueError("checkpoints_per_lap must be between 1 and 60")

    raw_cars = raw.get("cars")
    if not isinstance(raw_cars, list) or not 1 <= len(raw_cars) <= 256:
        raise ValueError("cars must contain between 1 and 256 entries")
    cars: list[CarConfig] = []
    seen_names: set[str] = set()
    seen_numbers: set[int] = set()
    seen_drivers: set[str] = set()
    for item in raw_cars:
        if not isinstance(item, dict):
            raise TypeError("each car must be an object")
        raw_name = item.get("name")
        name = raw_name.strip() if isinstance(raw_name, str) else ""
        number = int(item.get("number", 0))
        raw_class = item.get("class")
        class_name = raw_class.strip() if isinstance(raw_class, str) else ""
        speed = float(item.get("speed_mps", 0))
        offset = float(item.get("start_offset_units", 0))
        drivers_raw = item.get("drivers", [])
        if not name or len(name) > 40 or name in seen_names:
            raise ValueError(f"car name must be unique and 1-40 characters: {name!r}")
        if not 1 <= number <= 999 or number in seen_numbers:
            raise ValueError(f"car number must be unique and between 1 and 999: {number}")
        if not class_name:
            raise ValueError(f"car {number} needs a class")
        if not math.isfinite(speed) or not 1 <= speed <= 120:
            raise ValueError(f"car {number} speed_mps must be between 1 and 120")
        if not math.isfinite(offset) or offset < 0:
            raise ValueError(f"car {number} start_offset_units must be non-negative")
        if not isinstance(drivers_raw, list) or not 1 <= len(drivers_raw) <= 12:
            raise ValueError(f"car {number} must have 1-12 drivers")
        drivers = tuple(driver.strip() if isinstance(driver, str) else "" for driver in drivers_raw)
        if any(not driver or len(driver) > 40 for driver in drivers) or len(set(drivers)) != len(drivers):
            raise ValueError(f"car {number} driver names must be unique and 1-40 characters")
        if any(driver in seen_drivers for driver in drivers):
            raise ValueError(f"car {number} contains a driver already assigned to another car")
        swap_seconds = float(item.get("driver_swap_seconds", 0))
        if not math.isfinite(swap_seconds) or swap_seconds < 0:
            raise ValueError(f"car {number} driver_swap_seconds must be non-negative")
        fuel_laps = float(item.get("fuel_laps", 4))
        if not math.isfinite(fuel_laps) or not 1 <= fuel_laps <= 20:
            raise ValueError(f"car {number} fuel_laps must be between 1 and 20")
        stops_raw = item.get("pit_stops", [])
        if not isinstance(stops_raw, list):
            raise TypeError(f"car {number} pit_stops must be an array")
        stops: list[PitStop] = []
        for stop in stops_raw:
            if not isinstance(stop, dict):
                raise TypeError(f"car {number} pit stop must be an object")
            at = float(stop.get("at_seconds", -1))
            length = float(stop.get("duration_seconds", 0))
            if not math.isfinite(at) or not math.isfinite(length) or at < 0 or length <= 0:
                raise ValueError(f"car {number} has an invalid pit stop")
            stops.append(PitStop(round(at * 1000), round(length * 1000)))
        stops.sort(key=lambda stop: stop.at_ms)

        track_stops_raw = item.get("on_track_stops", [])
        if not isinstance(track_stops_raw, list):
            raise TypeError(f"car {number} on_track_stops must be an array")
        track_stops: list[PitStop] = []
        for stop in track_stops_raw:
            if not isinstance(stop, dict):
                raise TypeError(f"car {number} on-track stop must be an object")
            at = float(stop.get("at_seconds", -1))
            length = float(stop.get("duration_seconds", 0))
            if not math.isfinite(at) or not math.isfinite(length) or at < 0 or length <= 0:
                raise ValueError(f"car {number} has an invalid on-track stop")
            track_stops.append(PitStop(round(at * 1000), round(length * 1000)))
        track_stops.sort(key=lambda stop: stop.at_ms)
        all_stops = sorted([*stops, *track_stops], key=lambda stop: stop.at_ms)
        if any(a.at_ms + a.duration_ms > b.at_ms for a, b in itertools.pairwise(all_stops)):
            raise ValueError(f"car {number} pit and on-track stops may not overlap")
        z = float(item.get("z", 0))
        if not math.isfinite(z):
            raise ValueError(f"car {number} z coordinate must be finite")
        cars.append(
            CarConfig(
                name=name,
                number=number,
                class_name=class_name,
                team=str(item.get("team", "")),
                speed_mps=speed,
                start_offset_units=offset,
                drivers=drivers,
                driver_swap_ms=round(swap_seconds * 1000),
                fuel_laps=fuel_laps,
                pit_stops=tuple(stops),
                on_track_stops=tuple(track_stops),
                z=z,
            )
        )
        seen_names.add(name)
        seen_numbers.add(number)
        seen_drivers.update(drivers)
    return RaceConfig(round(float(duration) * 1000), interval, checkpoints, tuple(cars))


class RaceSimulator:
    def __init__(self, track: TrackPath, config: RaceConfig):
        self.track = track
        self.config = config
        for car in config.cars:
            if car.start_offset_units >= track.length:
                raise ValueError(f"car {car.number} start_offset_units must be shorter than the track")
        self.driver_laps: dict[str, int] = {}
        self.last_lap_at: dict[int, int] = {}
        self.last_global_lap: dict[int, int] = {
            car.number: math.floor(car.start_offset_units / track.length) for car in config.cars
        }
        self.car_distance = {car.number: car.start_offset_units for car in config.cars}
        self.last_elapsed = {car.number: 0 for car in config.cars}
        self.last_driving_ms = {car.number: 0 for car in config.cars}
        self.service_distance = {car.number: car.start_offset_units for car in config.cars}
        self.stint_index = {car.number: -1 for car in config.cars}
        self.stint_baseline_cp = {car.number: 0 for car in config.cars}

    @staticmethod
    def _pit_state(car: CarConfig, elapsed_ms: int) -> tuple[bool, int, float]:
        for stop in car.pit_stops:
            end = stop.at_ms + stop.duration_ms
            if stop.at_ms <= elapsed_ms < end:
                return True, stop.at_ms, (elapsed_ms - stop.at_ms) / stop.duration_ms
        return False, 0, 0.0

    @staticmethod
    def _driving_ms(car: CarConfig, elapsed_ms: int) -> int:
        stopped = 0
        for stop in (*car.pit_stops, *car.on_track_stops):
            stopped += max(0, min(elapsed_ms, stop.at_ms + stop.duration_ms) - stop.at_ms)
        return max(0, elapsed_ms - stopped)

    def _integrate_distance(self, car: CarConfig, delta_ms: int) -> None:
        if delta_ms <= 0:
            return
        steps = max(1, math.ceil(delta_ms / 100))
        step_seconds = delta_ms / steps / 1000
        distance = self.car_distance[car.number]
        for _ in range(steps):
            speed = car.speed_mps * self.track.speed_factor_at(distance)
            distance += speed * step_seconds
        self.car_distance[car.number] = distance

    def _advance_car(self, car: CarConfig, elapsed_ms: int) -> None:
        number = car.number
        previous_elapsed = self.last_elapsed[number]
        if elapsed_ms < previous_elapsed:
            raise ValueError("simulation frames must be generated in chronological order")
        driving_cursor = self.last_driving_ms[number]
        boundaries: list[tuple[int, bool]] = []
        for stop in car.pit_stops:
            end = stop.at_ms + stop.duration_ms
            if previous_elapsed < stop.at_ms <= elapsed_ms:
                boundaries.append((stop.at_ms, False))
            if previous_elapsed < end <= elapsed_ms:
                boundaries.append((end, True))
        for stop in car.on_track_stops:
            end = stop.at_ms + stop.duration_ms
            if previous_elapsed < stop.at_ms <= elapsed_ms:
                boundaries.append((stop.at_ms, False))
            if previous_elapsed < end <= elapsed_ms:
                boundaries.append((end, False))
        for boundary, is_service_complete in sorted(boundaries):
            driving_at_boundary = self._driving_ms(car, boundary)
            self._integrate_distance(car, driving_at_boundary - driving_cursor)
            driving_cursor = driving_at_boundary
            if is_service_complete:
                self.service_distance[number] = self.car_distance[number]
        driving_now = self._driving_ms(car, elapsed_ms)
        self._integrate_distance(car, driving_now - driving_cursor)
        self.last_driving_ms[number] = driving_now
        self.last_elapsed[number] = elapsed_ms

    def _track_stop_state(self, car: CarConfig, elapsed_ms: int) -> bool:
        return any(
            stop.at_ms <= elapsed_ms < stop.at_ms + stop.duration_ms
            for stop in car.on_track_stops
        )

    def _state(self, car: CarConfig, elapsed_ms: int) -> dict[str, Any]:
        self._advance_car(car, elapsed_ms)
        pit, pit_since, pit_fraction = self._pit_state(car, elapsed_ms)
        on_track_stop = self._track_stop_state(car, elapsed_ms)
        distance = self.car_distance[car.number]
        global_cp = math.floor(distance / self.track.length * self.config.checkpoints_per_lap)
        stint_index = elapsed_ms // car.driver_swap_ms if car.driver_swap_ms > 0 else 0
        driver = car.drivers[stint_index % len(car.drivers)]
        if self.stint_index[car.number] != stint_index:
            self.stint_index[car.number] = stint_index
            self.stint_baseline_cp[car.number] = global_cp
        driver_cp = max(0, global_cp - self.stint_baseline_cp[car.number])
        if pit:
            x, y = self.track.pit_position_at(pit_fraction)
            speed = 0.0
        else:
            x, y = self.track.position_at(distance)
            speed = 0.0 if on_track_stop else car.speed_mps * self.track.speed_factor_at(distance)
        distance_since_service = max(0.0, distance - self.service_distance[car.number])
        fuel = max(0.0, 1.0 - distance_since_service / (self.track.length * car.fuel_laps))
        return {
            "car": car,
            "driver": driver,
            "pit": pit,
            "on_track_stop": on_track_stop,
            "pit_since": pit_since,
            "distance": distance,
            "global_cp": global_cp,
            "driver_cp": driver_cp,
            "lap": math.floor(distance / self.track.length),
            "x": x,
            "y": y,
            "speed": speed,
            "fuel": fuel,
        }

    def frame(self, elapsed_ms: int) -> dict[str, Any]:
        states = [self._state(car, elapsed_ms) for car in self.config.cars]
        leader_distance = max(state["distance"] for state in states)
        telemetry: list[dict[str, Any]] = []
        speed: list[dict[str, Any]] = []
        lapdone: list[dict[str, Any]] = []

        for state in states:
            car: CarConfig = state["car"]
            driver = state["driver"]
            speed_mps = state["speed"]
            behind_units = max(0.0, leader_distance - state["distance"])
            time_diff_ms = behind_units / max(car.speed_mps, 1.0) * 1000
            telemetry.append(
                {
                    "name": driver,
                    "checkpoints": state["driver_cp"],
                    "timeDiff": round(time_diff_ms, 2),
                    "inPit": state["pit"],
                    "pitSince": state["pit_since"],
                    "t": elapsed_ms,
                    "position": {"x": round(state["x"], 4), "y": round(state["y"], 4), "z": car.z},
                }
            )
            distance = state["distance"]
            speed.append(
                {
                    "name": "",
                    "car": car.number,
                    "speed": round(speed_mps, 3),
                    "rpm": 0.0 if state["pit"] or state["on_track_stop"] else min(9000.0, 1500.0 + speed_mps * 85.0),
                    "gear": "N" if state["pit"] or state["on_track_stop"] else "5",
                    "fuel": round(state["fuel"], 4),
                    "health": 1.0,
                    "engine": True,
                    "lights": 0,
                    "left": False,
                    "right": False,
                    "belt": True,
                    "locked": False,
                    "odo": round(max(0.0, distance - car.start_offset_units) / 1609.344, 4),
                }
            )

            global_lap = state["lap"]
            previous_lap = self.last_global_lap[car.number]
            if global_lap > previous_lap:
                for _ in range(previous_lap + 1, global_lap + 1):
                    driver_lap = self.driver_laps.get(driver, 0) + 1
                    self.driver_laps[driver] = driver_lap
                    previous_at = self.last_lap_at.get(car.number, 0)
                    lap_time = max(3000, elapsed_ms - previous_at)
                    lapdone.append(
                        {
                            "name": driver,
                            "car": car.number,
                            "lap": driver_lap,
                            "time": lap_time,
                            "at": elapsed_ms,
                        }
                    )
                    self.last_lap_at[car.number] = elapsed_ms
                self.last_global_lap[car.number] = global_lap

        return {
            "elapsed_ms": elapsed_ms,
            "telemetry": telemetry,
            "speed": speed,
            "lapdone": lapdone,
        }

    def frames(self) -> Iterator[dict[str, Any]]:
        for elapsed_ms in range(0, self.config.duration_ms + 1, self.config.sample_interval_ms):
            yield self.frame(elapsed_ms)


def write_scenario(track_path: Path, config_path: Path, output_path: Path, duration_seconds: float | None = None) -> int:
    track_document = json.loads(track_path.read_text(encoding="utf-8"))
    track = TrackPath(track_document)
    config = load_race_config(config_path, duration_seconds)
    simulator = RaceSimulator(track, config)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    count = 0
    with output_path.open("w", encoding="utf-8") as output:
        for frame in simulator.frames():
            output.write(json.dumps(frame, separators=(",", ":"), allow_nan=False) + "\n")
            count += 1
    return count


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--track", type=Path, required=True)
    parser.add_argument("--config", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--duration-seconds", type=float)
    args = parser.parse_args()
    try:
        count = write_scenario(args.track, args.config, args.output, args.duration_seconds)
    except (OSError, TypeError, ValueError, json.JSONDecodeError) as error:
        print(f"simulation failed: {error}", file=sys.stderr)
        return 2
    print(json.dumps({"frames_written": count, "output": str(args.output), "offline_only": True}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
