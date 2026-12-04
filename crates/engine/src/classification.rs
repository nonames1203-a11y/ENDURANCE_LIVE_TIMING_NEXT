//! Read-only classification projections derived from the in-memory race engine.
//!
//! Ordering is deterministic: completed checkpoint progress descending, then the
//! telemetry-provided time difference ascending, then car number. The time-difference
//! field is exposed as received; this projection does not infer sector or lap gaps.

use std::collections::BTreeMap;

use super::RaceEngine;

#[derive(Clone, Debug, PartialEq)]
pub struct ClassificationRow {
    pub position: usize,
    pub class_position: usize,
    pub car_number: i32,
    pub class_name: String,
    pub class_rank: i32,
    pub team: String,
    pub active_driver: Option<String>,
    pub laps: i32,
    pub checkpoints_this_lap: i32,
    pub total_checkpoints: i32,
    pub raw_time_diff_ms: f64,
    pub speed_mph: f64,
    pub in_pit: bool,
    pub pit_stops: u32,
    pub best_game_lap_ms: Option<i64>,
    pub finished: bool,
    pub finish_at_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClassificationSnapshot {
    pub generated_at_ms: i64,
    pub checkpoints_per_lap: i32,
    pub cars: Vec<ClassificationRow>,
}

impl RaceEngine {
    /// Build a stable read model without mutating race state.
    pub fn classification(&self, generated_at_ms: i64) -> ClassificationSnapshot {
        let mut cars = self.cars().collect::<Vec<_>>();
        cars.sort_by(|left, right| {
            right
                .total_checkpoints
                .cmp(&left.total_checkpoints)
                .then_with(|| left.time_diff_ms.total_cmp(&right.time_diff_ms))
                .then_with(|| left.entry.number.cmp(&right.entry.number))
        });

        let mut class_counts = BTreeMap::<String, usize>::new();
        let mut rows = Vec::with_capacity(cars.len());
        for (index, car) in cars.into_iter().enumerate() {
            let class_position = class_counts
                .entry(car.entry.class_name.clone())
                .and_modify(|count| *count += 1)
                .or_insert(1);
            let best_game_lap_ms = car
                .game_laps
                .values()
                .flat_map(|laps| laps.values())
                .map(|lap| lap.time_ms)
                .min();

            rows.push(ClassificationRow {
                position: index + 1,
                class_position: *class_position,
                car_number: car.entry.number,
                class_name: car.entry.class_name.clone(),
                class_rank: car.entry.class_rank,
                team: car.entry.team.clone(),
                active_driver: car.active_driver.clone(),
                laps: car.laps_from_checkpoints(self.checkpoints_per_lap),
                checkpoints_this_lap: car.total_checkpoints.rem_euclid(self.checkpoints_per_lap),
                total_checkpoints: car.total_checkpoints,
                raw_time_diff_ms: car.time_diff_ms,
                speed_mph: car.speed_mph,
                in_pit: car.in_pit,
                pit_stops: car.pit_stops,
                best_game_lap_ms,
                finished: car.finished,
                finish_at_ms: car.finish_at_ms,
            });
        }

        ClassificationSnapshot {
            generated_at_ms,
            checkpoints_per_lap: self.checkpoints_per_lap,
            cars: rows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CarEntry, RaceEngine};

    fn engine() -> RaceEngine {
        RaceEngine::new(
            vec![
                CarEntry {
                    number: 12,
                    class_name: "GT3".into(),
                    class_rank: 0,
                    team: "Alpha".into(),
                    drivers: vec!["A".into()],
                },
                CarEntry {
                    number: 7,
                    class_name: "GT3".into(),
                    class_rank: 0,
                    team: "Beta".into(),
                    drivers: vec!["B".into()],
                },
                CarEntry {
                    number: 22,
                    class_name: "LMP2".into(),
                    class_rank: 1,
                    team: "Gamma".into(),
                    drivers: vec!["C".into()],
                },
            ],
            10,
            1_000,
        )
        .unwrap()
    }

    #[test]
    fn empty_engine_projection_is_stable_and_uses_car_number_tie_break() {
        let snapshot = engine().classification(5_000);
        assert_eq!(snapshot.generated_at_ms, 5_000);
        assert_eq!(snapshot.checkpoints_per_lap, 10);
        assert_eq!(
            snapshot
                .cars
                .iter()
                .map(|row| row.car_number)
                .collect::<Vec<_>>(),
            vec![7, 12, 22]
        );
        assert_eq!(
            snapshot
                .cars
                .iter()
                .map(|row| row.position)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert_eq!(
            snapshot
                .cars
                .iter()
                .map(|row| row.class_position)
                .collect::<Vec<_>>(),
            vec![1, 2, 1]
        );
    }

    #[test]
    fn projection_does_not_mutate_engine_state() {
        let mut engine = engine();
        let before = engine
            .cars()
            .map(|car| car.total_checkpoints)
            .collect::<Vec<_>>();
        let _ = engine.classification(10_000);
        let after = engine
            .cars()
            .map(|car| car.total_checkpoints)
            .collect::<Vec<_>>();
        assert_eq!(before, after);
    }
}
