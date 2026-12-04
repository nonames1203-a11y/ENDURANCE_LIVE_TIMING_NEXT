//! Pure endurance race state machine.
//!
//! This crate deliberately has no database, HTTP or FiveM dependency. It mirrors the
//! legacy Go engine's endurance checkpoint aggregation and can be tested independently
//! before the API adapter is allowed to mutate live race state.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use endurance_domain::{LapDoneInput, LapPanelInput, Position, SpeedInput, TelemetryRow};

pub const MAX_TELEMETRY_ROWS: usize = 256;
pub const MAX_CHECKPOINT_INDEX: i32 = 300_000;
pub const CHECKPOINT_RESYNC_GAP: i32 = 512;
pub const STALE_CHECKPOINT_WINDOW_MS: i64 = 3_000;
pub const PIT_GRACE_MS: i64 = 4_000;
pub const MIN_COUNTED_PIT_STOP_MS: i64 = 8_000;
const FRESH_DRIVER_WINDOW_MS: i64 = 3_000;
const MAX_PIT_AGE_MS: i64 = 30 * 60 * 1_000;
const MAX_POSITION_SAMPLE_GAP_MS: i64 = 5_000;
const METRES_PER_SECOND_TO_MPH: f64 = 2.236_936_292_054_4;

fn hazard_priority(kind: &HazardKind) -> u8 {
    match kind {
        HazardKind::Slow => 1,
        HazardKind::Spin => 2,
        HazardKind::Stopped => 3,
        HazardKind::Crash => 4,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarEntry {
    pub number: i32,
    pub class_name: String,
    /// Lower values indicate faster classes, matching the event's admin class order.
    pub class_rank: i32,
    pub team: String,
    pub drivers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineError {
    InvalidCheckpointRate,
    EmptyRoster,
    InvalidCarNumber(i32),
    DuplicateCarNumber(i32),
    InvalidClass(i32),
    InvalidDriver(i32),
    DuplicateDriver(String),
    UnknownCar(i32),
    UnknownDriver(String),
    InvalidVehicleSample,
    InvalidLapCompletion,
}

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCheckpointRate => {
                formatter.write_str("checkpoints per lap must be 1..=60")
            }
            Self::EmptyRoster => formatter.write_str("race roster must contain at least one car"),
            Self::InvalidCarNumber(number) => write!(formatter, "invalid car number {number}"),
            Self::DuplicateCarNumber(number) => write!(formatter, "duplicate car number {number}"),
            Self::InvalidClass(number) => write!(formatter, "car {number} has no class"),
            Self::InvalidDriver(number) => {
                write!(formatter, "car {number} has an invalid driver roster")
            }
            Self::DuplicateDriver(name) => {
                write!(formatter, "driver {name} is assigned to multiple cars")
            }
            Self::UnknownCar(number) => write!(formatter, "unknown car {number}"),
            Self::UnknownDriver(name) => write!(formatter, "unknown driver {name}"),
            Self::InvalidVehicleSample => {
                formatter.write_str("vehicle sample contains invalid numeric values")
            }
            Self::InvalidLapCompletion => {
                formatter.write_str("game lap completion is outside accepted ranges")
            }
        }
    }
}

impl std::error::Error for EngineError {}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DriverProgress {
    pub last_checkpoint: i32,
    pub base_checkpoint: i32,
    pub accumulated_checkpoints: i64,
    pub high_water_at_ms: i64,
    pub move_at_ms: i64,
    pub seen_at_ms: i64,
    pub initialized: bool,
    pub in_pit: bool,
    pub pit_since_ms: i64,
    pub last_position: Option<Position>,
    pub last_position_at_ms: i64,
}

impl DriverProgress {
    fn total_checkpoints(&self) -> i64 {
        self.accumulated_checkpoints + i64::from(self.last_checkpoint)
            - i64::from(self.base_checkpoint)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriverStint {
    pub driver: String,
    pub start_checkpoint: i32,
    pub start_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VehicleState {
    pub sample: SpeedInput,
    pub seen_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LapPanelState {
    pub sample: LapPanelInput,
    pub seen_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameLap {
    pub driver: String,
    pub lap: i32,
    pub time_ms: i64,
    pub at_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HazardKind {
    Stopped,
    Spin,
    Slow,
    Crash,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlueFlagState {
    pub active: bool,
    pub since_ms: i64,
    pub last_seen_ms: i64,
    pub infractions: u8,
    pub last_infraction_at_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaceControlContext {
    pub now_ms: i64,
    pub active: bool,
    pub neutralized: bool,
    pub timed_mode: bool,
    pub racing: bool,
    pub endurance_mode: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hazard {
    pub car_number: i32,
    pub x: f64,
    pub y: f64,
    pub kind: HazardKind,
    pub level: u8,
    pub since_ms: i64,
    pub moving_since_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineEvent {
    PitStopCompleted {
        car_number: i32,
        stop_number: u32,
        duration_ms: i64,
    },
    YellowHazardRaised {
        car_number: i32,
        kind: HazardKind,
        level: u8,
    },
    YellowHazardCleared {
        car_number: i32,
    },
    YellowFlagApplied {
        car_number: i32,
        level: u8,
    },
    BlueFlagStarted {
        car_number: i32,
    },
    BlueFlagCleared {
        car_number: i32,
    },
    BlueFlagIgnored {
        car_number: i32,
        infraction: u8,
    },
    BlueFlagPenalty {
        car_number: i32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CarProgress {
    pub entry: CarEntry,
    pub total_checkpoints: i32,
    pub checkpoint_times: BTreeMap<i32, i64>,
    pub active_driver: Option<String>,
    pub drivers: BTreeMap<String, DriverProgress>,
    pub stints: Vec<DriverStint>,
    pub in_pit: bool,
    pub pit_since_ms: i64,
    pub pending_pit_exit_ms: Option<i64>,
    pub pending_pit_start_ms: i64,
    pub pit_stops: u32,
    pub finished: bool,
    pub finish_at_ms: Option<i64>,
    pub last_seen_at_ms: i64,
    pub position: Option<Position>,
    pub speed_mph: f64,
    pub raw_speed_mph: f64,
    pub speed_drop_mph: f64,
    pub hard_hit_at_ms: i64,
    pub contact_at_ms: i64,
    pub velocity_x: f64,
    pub velocity_y: f64,
    pub time_diff_ms: f64,
    pub stopped_since_ms: i64,
    pub slow_since_ms: i64,
    pub fast_at_ms: i64,
    pub yellow_at_ms: i64,
    pub yellow_level: u8,
    pub blue_flag: BlueFlagState,
    pub blue_approach_at_ms: i64,
    pub vehicles: BTreeMap<String, VehicleState>,
    pub lap_panels: BTreeMap<String, LapPanelState>,
    pub game_laps: BTreeMap<String, BTreeMap<i32, GameLap>>,
}

impl CarProgress {
    fn new(entry: CarEntry) -> Self {
        Self {
            entry,
            total_checkpoints: 0,
            checkpoint_times: BTreeMap::new(),
            active_driver: None,
            drivers: BTreeMap::new(),
            stints: Vec::new(),
            in_pit: false,
            pit_since_ms: 0,
            pending_pit_exit_ms: None,
            pending_pit_start_ms: 0,
            pit_stops: 0,
            finished: false,
            finish_at_ms: None,
            last_seen_at_ms: 0,
            position: None,
            speed_mph: 0.0,
            raw_speed_mph: 0.0,
            speed_drop_mph: 0.0,
            hard_hit_at_ms: 0,
            contact_at_ms: 0,
            velocity_x: 0.0,
            velocity_y: 0.0,
            time_diff_ms: 0.0,
            stopped_since_ms: 0,
            slow_since_ms: 0,
            fast_at_ms: 0,
            yellow_at_ms: 0,
            yellow_level: 0,
            blue_flag: BlueFlagState::default(),
            blue_approach_at_ms: 0,
            vehicles: BTreeMap::new(),
            lap_panels: BTreeMap::new(),
            game_laps: BTreeMap::new(),
        }
    }

    pub fn laps_from_checkpoints(&self, checkpoints_per_lap: i32) -> i32 {
        if checkpoints_per_lap <= 0 {
            0
        } else {
            self.total_checkpoints / checkpoints_per_lap
        }
    }

    pub fn pit_shown(&self, now_ms: i64) -> bool {
        self.in_pit
            || self
                .pending_pit_exit_ms
                .is_some_and(|exit| now_ms.saturating_sub(exit) < PIT_GRACE_MS)
    }

    pub fn yellow_active(&self, now_ms: i64) -> bool {
        self.yellow_at_ms > 0 && now_ms.saturating_sub(self.yellow_at_ms) < 2_000
    }

    pub fn blue_approach_active(&self, now_ms: i64) -> bool {
        self.blue_approach_at_ms > 0 && now_ms.saturating_sub(self.blue_approach_at_ms) <= 2_000
    }

    pub fn pit_since_value(&self) -> i64 {
        if self.in_pit {
            self.pit_since_ms
        } else if self.pending_pit_exit_ms.is_some() {
            self.pending_pit_start_ms
        } else {
            0
        }
    }

    pub fn best_game_lap_ms(&self, driver: &str) -> Option<i64> {
        self.game_laps
            .get(driver)?
            .values()
            .map(|lap| lap.time_ms)
            .min()
    }

    pub fn last_game_lap(&self, driver: &str) -> Option<&GameLap> {
        self.game_laps.get(driver)?.values().next_back()
    }

    fn driver_at(&self, at_ms: i64) -> Option<String> {
        self.stints
            .iter()
            .rev()
            .find(|stint| stint.start_at_ms <= at_ms)
            .map(|stint| stint.driver.clone())
            .or_else(|| self.active_driver.clone())
            .or_else(|| self.entry.drivers.first().cloned())
    }
}

#[derive(Clone, Debug)]
pub struct RaceEngine {
    checkpoints_per_lap: i32,
    session_started_at_ms: i64,
    cars: BTreeMap<i32, CarProgress>,
    driver_to_car: HashMap<String, i32>,
    hazards: BTreeMap<i32, Hazard>,
}

impl RaceEngine {
    pub fn new(
        entries: Vec<CarEntry>,
        checkpoints_per_lap: i32,
        session_started_at_ms: i64,
    ) -> Result<Self, EngineError> {
        if !(1..=60).contains(&checkpoints_per_lap) {
            return Err(EngineError::InvalidCheckpointRate);
        }
        if entries.is_empty() {
            return Err(EngineError::EmptyRoster);
        }

        let mut cars = BTreeMap::new();
        let mut driver_to_car = HashMap::new();
        for mut entry in entries {
            entry.class_name = entry.class_name.trim().to_owned();
            entry.team = entry.team.trim().to_owned();
            for driver in &mut entry.drivers {
                *driver = driver.trim().to_owned();
            }
            if !(1..=999).contains(&entry.number) {
                return Err(EngineError::InvalidCarNumber(entry.number));
            }
            if cars.contains_key(&entry.number) {
                return Err(EngineError::DuplicateCarNumber(entry.number));
            }
            if entry.class_name.trim().is_empty() || entry.class_rank < 0 {
                return Err(EngineError::InvalidClass(entry.number));
            }
            if !(1..=12).contains(&entry.drivers.len())
                || entry
                    .drivers
                    .iter()
                    .any(|driver| driver.trim().is_empty() || driver.chars().count() > 40)
            {
                return Err(EngineError::InvalidDriver(entry.number));
            }
            let mut local_drivers = HashSet::new();
            for driver in &entry.drivers {
                if !local_drivers.insert(driver.clone()) || driver_to_car.contains_key(driver) {
                    return Err(EngineError::DuplicateDriver(driver.clone()));
                }
                driver_to_car.insert(driver.clone(), entry.number);
            }
            cars.insert(entry.number, CarProgress::new(entry));
        }

        Ok(Self {
            checkpoints_per_lap,
            session_started_at_ms,
            cars,
            driver_to_car,
            hazards: BTreeMap::new(),
        })
    }

    pub fn checkpoints_per_lap(&self) -> i32 {
        self.checkpoints_per_lap
    }

    pub fn car(&self, number: i32) -> Option<&CarProgress> {
        self.cars.get(&number)
    }

    pub fn cars(&self) -> impl Iterator<Item = &CarProgress> {
        self.cars.values()
    }

    pub fn reset_session(&mut self, session_started_at_ms: i64) {
        self.session_started_at_ms = session_started_at_ms;
        for car in self.cars.values_mut() {
            let entry = car.entry.clone();
            *car = CarProgress::new(entry);
        }
        self.hazards.clear();
    }

    pub fn car_for_driver(&self, driver: &str) -> Option<i32> {
        self.driver_to_car.get(driver).copied()
    }

    pub fn is_inactive_driver(&self, driver: &str) -> bool {
        self.car_for_driver(driver)
            .and_then(|number| self.cars.get(&number))
            .and_then(|car| car.active_driver.as_deref())
            .is_some_and(|active| active != driver)
    }

    pub fn apply_snapshot(
        &mut self,
        rows: &[TelemetryRow],
        now_ms: i64,
        running: bool,
    ) -> Vec<EngineEvent> {
        if now_ms < 0 {
            return Vec::new();
        }

        let mut touched = BTreeSet::new();
        let mut seen_in_snapshot = HashSet::new();

        for row in rows.iter().take(MAX_TELEMETRY_ROWS) {
            let name = row.name.trim();
            if name.is_empty()
                || name.chars().count() > 40
                || !(0..=MAX_CHECKPOINT_INDEX).contains(&row.checkpoints)
                || !row.time_diff.is_finite()
                || !row.position.x.is_finite()
                || !row.position.y.is_finite()
                || !row.position.z.is_finite()
                || row.pit_since < 0
                || row.t < 0
                || !seen_in_snapshot.insert(name.to_owned())
            {
                continue;
            }

            let Some(number) = self.driver_to_car.get(name).copied() else {
                continue;
            };
            let Some(car) = self.cars.get_mut(&number) else {
                continue;
            };

            let driver = car.drivers.entry(name.to_owned()).or_default();
            if driver.seen_at_ms > now_ms {
                continue;
            }
            driver.seen_at_ms = now_ms;
            let previous_checkpoint = if driver.initialized {
                driver.last_checkpoint
            } else {
                row.checkpoints
            };

            if !driver.initialized {
                driver.last_checkpoint = row.checkpoints;
                driver.high_water_at_ms = now_ms;
                if !running || row.checkpoints > CHECKPOINT_RESYNC_GAP {
                    driver.base_checkpoint = row.checkpoints;
                }
                driver.initialized = true;
            } else if !running {
                driver.last_checkpoint = row.checkpoints;
                driver.base_checkpoint = row.checkpoints;
                driver.accumulated_checkpoints = 0;
                driver.high_water_at_ms = now_ms;
            } else if row.checkpoints < driver.last_checkpoint {
                if now_ms.saturating_sub(driver.high_water_at_ms) < STALE_CHECKPOINT_WINDOW_MS {
                    continue;
                }
                driver.accumulated_checkpoints +=
                    i64::from(driver.last_checkpoint - driver.base_checkpoint);
                driver.base_checkpoint = 0;
                driver.last_checkpoint = row.checkpoints;
                driver.high_water_at_ms = now_ms;
            } else if row.checkpoints - driver.last_checkpoint > CHECKPOINT_RESYNC_GAP {
                driver.accumulated_checkpoints +=
                    i64::from(driver.last_checkpoint - driver.base_checkpoint);
                driver.base_checkpoint = row.checkpoints;
                driver.last_checkpoint = row.checkpoints;
                driver.high_water_at_ms = now_ms;
            } else {
                driver.last_checkpoint = row.checkpoints;
                driver.high_water_at_ms = now_ms;
            }

            if row.checkpoints > previous_checkpoint {
                driver.move_at_ms = now_ms;
            }

            car.speed_drop_mph = 0.0;
            let has_position = row.position.x != 0.0 || row.position.y != 0.0;
            if has_position {
                if let Some(previous_position) = &driver.last_position {
                    let elapsed = now_ms.saturating_sub(driver.last_position_at_ms);
                    if elapsed > 0 && elapsed <= MAX_POSITION_SAMPLE_GAP_MS {
                        let distance = (row.position.x - previous_position.x)
                            .hypot(row.position.y - previous_position.y);
                        let raw_mps = distance / (elapsed as f64 / 1_000.0);
                        if raw_mps < 120.0 {
                            let raw_mph = raw_mps * METRES_PER_SECOND_TO_MPH;
                            let previous_speed_mph = car.speed_mph;
                            let raw_drop_mph = car.raw_speed_mph - raw_mph;
                            car.speed_mph = 0.5 * car.speed_mph + 0.5 * raw_mph;
                            car.speed_drop_mph = previous_speed_mph - car.speed_mph;
                            let elapsed_seconds = elapsed as f64 / 1_000.0;
                            if !car.in_pit
                                && (car.speed_drop_mph >= 37.0
                                    || (raw_drop_mph >= 19.0
                                        && raw_drop_mph
                                            / METRES_PER_SECOND_TO_MPH
                                            / elapsed_seconds
                                            >= 25.0))
                            {
                                car.hard_hit_at_ms = now_ms;
                            }
                            car.raw_speed_mph = raw_mph;
                            if distance > 0.4 {
                                car.velocity_x = (row.position.x - previous_position.x) / distance;
                                car.velocity_y = (row.position.y - previous_position.y) / distance;
                            }
                            if car.speed_mph > 5.0 {
                                driver.move_at_ms = now_ms;
                            }
                        } else {
                            car.speed_drop_mph = 0.0;
                        }
                    }
                }
                driver.last_position = Some(row.position.clone());
                driver.last_position_at_ms = now_ms;
                car.position = Some(row.position.clone());
            }

            driver.in_pit = row.in_pit;
            driver.pit_since_ms = if row.in_pit {
                if row.pit_since > 0
                    && row.pit_since <= now_ms.saturating_add(500)
                    && now_ms.saturating_sub(row.pit_since) < MAX_PIT_AGE_MS
                {
                    row.pit_since
                } else {
                    now_ms
                }
            } else {
                0
            };
            car.time_diff_ms = row.time_diff;
            car.last_seen_at_ms = now_ms;
            touched.insert(number);
        }

        let touched_numbers = touched.iter().copied().collect::<Vec<_>>();
        let mut contact_pairs = Vec::new();
        let contact_samples = touched_numbers
            .iter()
            .filter_map(|number| {
                self.cars.get(number).and_then(|car| {
                    car.position.as_ref().map(|position| {
                        (
                            *number,
                            position.x,
                            position.y,
                            car.speed_drop_mph,
                            car.in_pit,
                        )
                    })
                })
            })
            .collect::<Vec<_>>();
        for left in 0..contact_samples.len() {
            for right in left + 1..contact_samples.len() {
                let a = contact_samples[left];
                let b = contact_samples[right];
                if !a.4 && !b.4 && (a.1 - b.1).hypot(a.2 - b.2) < 3.8 && a.3.max(b.3) >= 16.0 {
                    contact_pairs.push((a.0, b.0));
                }
            }
        }
        for (left, right) in contact_pairs {
            if let Some(car) = self.cars.get_mut(&left) {
                car.contact_at_ms = now_ms;
            }
            if let Some(car) = self.cars.get_mut(&right) {
                car.contact_at_ms = now_ms;
            }
        }

        let mut events = Vec::new();
        for number in touched {
            if let Some(car) = self.cars.get_mut(&number) {
                Self::update_car_progress(
                    car,
                    self.session_started_at_ms,
                    now_ms,
                    running,
                    &mut events,
                );
                if car.in_pit {
                    car.stopped_since_ms = 0;
                    car.slow_since_ms = 0;
                } else {
                    if car.speed_mph < 2.5 {
                        if car.stopped_since_ms == 0 {
                            car.stopped_since_ms = now_ms;
                        }
                    } else {
                        car.stopped_since_ms = 0;
                    }
                    if car.speed_mph < 12.0 {
                        if car.slow_since_ms == 0 {
                            car.slow_since_ms = now_ms;
                        }
                    } else {
                        car.slow_since_ms = 0;
                    }
                    if car.speed_mph >= 50.0 {
                        car.fast_at_ms = now_ms;
                    }
                }
            }
        }
        events
    }

    fn complete_pending_pit_stop(
        car: &mut CarProgress,
        exit_at_ms: i64,
        events: &mut Vec<EngineEvent>,
    ) {
        let duration = exit_at_ms.saturating_sub(car.pending_pit_start_ms);
        if duration >= MIN_COUNTED_PIT_STOP_MS {
            car.pit_stops += 1;
            events.push(EngineEvent::PitStopCompleted {
                car_number: car.entry.number,
                stop_number: car.pit_stops,
                duration_ms: duration,
            });
        }
        car.pending_pit_exit_ms = None;
        car.pending_pit_start_ms = 0;
    }

    fn update_car_progress(
        car: &mut CarProgress,
        session_started_at_ms: i64,
        now_ms: i64,
        running: bool,
        events: &mut Vec<EngineEvent>,
    ) {
        let total = car
            .drivers
            .values()
            .map(DriverProgress::total_checkpoints)
            .sum::<i64>()
            .max(0)
            .min(i64::from(i32::MAX)) as i32;

        if running && total > car.total_checkpoints {
            let previous = car.total_checkpoints;
            for checkpoint in previous + 1..=total {
                let mut crossed_at = now_ms;
                if let Some(previous_at) = car.checkpoint_times.get(&(checkpoint - 1)) {
                    crossed_at = crossed_at.max(*previous_at);
                }
                car.checkpoint_times.insert(checkpoint, crossed_at);
            }
            car.total_checkpoints = total;
        } else if !running {
            car.total_checkpoints = 0;
            car.checkpoint_times.clear();
        }

        let mut active: Option<(String, i64)> = None;
        for (name, driver) in &car.drivers {
            if driver.move_at_ms <= 0 {
                continue;
            }
            match &active {
                Some((active_name, active_at))
                    if driver.move_at_ms < *active_at
                        || (driver.move_at_ms == *active_at && name >= active_name) => {}
                _ => active = Some((name.clone(), driver.move_at_ms)),
            }
        }
        if let Some((name, move_at)) = active {
            if move_at > 0 {
                car.active_driver = Some(name);
            }
        } else if car.active_driver.is_none() {
            car.active_driver = car
                .entry
                .drivers
                .iter()
                .find(|name| car.drivers.contains_key(*name))
                .cloned();
        }

        if let Some(driver) = car.active_driver.clone() {
            let changed = car.stints.last().is_none_or(|stint| stint.driver != driver);
            if changed {
                let (start_checkpoint, start_at_ms) = if car.stints.is_empty() {
                    (0, session_started_at_ms)
                } else {
                    (car.total_checkpoints, now_ms)
                };
                car.stints.push(DriverStint {
                    driver,
                    start_checkpoint,
                    start_at_ms,
                });
            }
        }

        let mut pit = false;
        let mut pit_at = 0;
        for driver in car.drivers.values() {
            if now_ms.saturating_sub(driver.seen_at_ms) < FRESH_DRIVER_WINDOW_MS && driver.in_pit {
                pit = true;
                if driver.pit_since_ms > 0 && (pit_at == 0 || driver.pit_since_ms < pit_at) {
                    pit_at = driver.pit_since_ms;
                }
            }
        }

        if pit && !car.in_pit {
            if let Some(exit_at) = car.pending_pit_exit_ms {
                if now_ms.saturating_sub(exit_at) < PIT_GRACE_MS {
                    car.in_pit = true;
                    car.pit_since_ms = car.pending_pit_start_ms;
                    car.pending_pit_exit_ms = None;
                } else {
                    Self::complete_pending_pit_stop(car, exit_at, events);
                    car.in_pit = true;
                    car.pit_since_ms = if pit_at > 0 { pit_at } else { now_ms };
                }
            } else {
                car.in_pit = true;
                car.pit_since_ms = if pit_at > 0 { pit_at } else { now_ms };
            }
        } else if !pit && car.in_pit {
            car.in_pit = false;
            car.pending_pit_exit_ms = Some(now_ms);
            car.pending_pit_start_ms = car.pit_since_ms;
        }

        if !pit && !car.in_pit {
            if let Some(exit_at) = car.pending_pit_exit_ms {
                if now_ms.saturating_sub(exit_at) >= PIT_GRACE_MS {
                    Self::complete_pending_pit_stop(car, exit_at, events);
                }
            }
        }
    }

    pub fn hazards(&self) -> impl Iterator<Item = &Hazard> {
        self.hazards.values()
    }

    pub fn evaluate_race_control(
        &mut self,
        present_cars: &[i32],
        context: RaceControlContext,
    ) -> Vec<EngineEvent> {
        let RaceControlContext {
            now_ms,
            active,
            neutralized,
            timed_mode,
            racing,
            endurance_mode,
        } = context;
        let present = present_cars.iter().copied().collect::<BTreeSet<_>>();
        let mut events = self.evaluate_hazards(&present, now_ms, active, racing);
        events.extend(self.evaluate_blue_flags(
            &present,
            now_ms,
            active,
            neutralized,
            timed_mode,
            endurance_mode,
        ));
        events
    }

    fn evaluate_hazards(
        &mut self,
        present: &BTreeSet<i32>,
        now_ms: i64,
        active: bool,
        racing: bool,
    ) -> Vec<EngineEvent> {
        let before = self.hazards.clone();
        for number in present {
            let Some(car) = self.cars.get(number) else {
                continue;
            };
            let eligible = active
                && !car.in_pit
                && !car.finished
                && now_ms.saturating_sub(self.session_started_at_ms) > 8_000;
            let stopped_for = if car.stopped_since_ms > 0 {
                now_ms.saturating_sub(car.stopped_since_ms)
            } else {
                0
            };
            let slow_for = if car.slow_since_ms > 0 {
                now_ms.saturating_sub(car.slow_since_ms)
            } else {
                0
            };
            let recent_hit = (car.contact_at_ms > 0
                && now_ms.saturating_sub(car.contact_at_ms) < 15_000)
                || (car.hard_hit_at_ms > 0 && now_ms.saturating_sub(car.hard_hit_at_ms) < 12_000);
            let kind = if eligible && recent_hit && (stopped_for >= 2_000 || slow_for >= 1_000) {
                Some(HazardKind::Crash)
            } else if eligible && stopped_for >= 3_000 {
                Some(HazardKind::Stopped)
            } else if eligible
                && slow_for >= 1_000
                && car.fast_at_ms > 0
                && now_ms.saturating_sub(car.fast_at_ms) <= 4_000
            {
                Some(HazardKind::Spin)
            } else if eligible && racing && slow_for >= 5_000 {
                Some(HazardKind::Slow)
            } else {
                None
            };
            let (x, y) = car
                .position
                .as_ref()
                .map_or((0.0, 0.0), |position| (position.x, position.y));

            if let Some(kind) = kind {
                match self.hazards.get_mut(number) {
                    Some(hazard) => {
                        if hazard_priority(&kind) > hazard_priority(&hazard.kind) {
                            hazard.kind = kind;
                        }
                        hazard.x = x;
                        hazard.y = y;
                        hazard.moving_since_ms = 0;
                    }
                    None => {
                        self.hazards.insert(
                            *number,
                            Hazard {
                                car_number: *number,
                                x,
                                y,
                                kind,
                                level: 1,
                                since_ms: now_ms,
                                moving_since_ms: 0,
                            },
                        );
                    }
                }
            } else if self.hazards.contains_key(number) {
                if car.in_pit || car.finished || !active {
                    self.hazards.remove(number);
                    continue;
                }
                let Some((kind, moving_since)) = self
                    .hazards
                    .get(number)
                    .map(|hazard| (hazard.kind, hazard.moving_since_ms))
                else {
                    continue;
                };
                let resume_threshold = match kind {
                    HazardKind::Stopped | HazardKind::Crash => 9.0,
                    HazardKind::Spin | HazardKind::Slow => 22.0,
                };
                if car.speed_mph > resume_threshold {
                    let moving_since = if moving_since == 0 {
                        now_ms
                    } else {
                        moving_since
                    };
                    if now_ms.saturating_sub(moving_since) >= 1_500 {
                        self.hazards.remove(number);
                    } else if let Some(hazard) = self.hazards.get_mut(number) {
                        hazard.moving_since_ms = moving_since;
                    }
                } else if let Some(hazard) = self.hazards.get_mut(number) {
                    hazard.moving_since_ms = 0;
                    hazard.x = x;
                    hazard.y = y;
                }
            }
        }

        let stale = self
            .hazards
            .keys()
            .copied()
            .filter(|number| {
                if present.contains(number) {
                    return false;
                }
                self.cars.get(number).is_none_or(|car| {
                    !active
                        || car.in_pit
                        || car.finished
                        || now_ms.saturating_sub(car.last_seen_at_ms) > 10_000
                })
            })
            .collect::<Vec<_>>();
        for number in stale {
            self.hazards.remove(&number);
        }

        let hazard_numbers = self.hazards.keys().copied().collect::<Vec<_>>();
        for number in &hazard_numbers {
            let nearby = self.hazards.iter().any(|(other_number, other)| {
                other_number != number
                    && self.hazards.get(number).is_some_and(|hazard| {
                        (hazard.x - other.x).hypot(hazard.y - other.y) <= 120.0
                    })
            });
            if let Some(hazard) = self.hazards.get_mut(number) {
                hazard.level = if now_ms.saturating_sub(hazard.since_ms) > 20_000
                    || (hazard.kind == HazardKind::Spin
                        && now_ms.saturating_sub(hazard.since_ms) > 6_000)
                    || nearby
                {
                    2
                } else {
                    1
                };
            }
        }

        let mut events = Vec::new();
        for (number, hazard) in &self.hazards {
            let changed = before.get(number).is_none_or(|previous| {
                previous.kind != hazard.kind || previous.level != hazard.level
            });
            if changed {
                events.push(EngineEvent::YellowHazardRaised {
                    car_number: *number,
                    kind: hazard.kind,
                    level: hazard.level,
                });
            }
        }
        for number in before.keys() {
            if !self.hazards.contains_key(number) {
                events.push(EngineEvent::YellowHazardCleared {
                    car_number: *number,
                });
            }
        }

        for number in present {
            let Some(car) = self.cars.get(number) else {
                continue;
            };
            let mut level = 0;
            if !self.hazards.contains_key(number) {
                for hazard in self.hazards.values() {
                    let dx = hazard.x - car.position.as_ref().map_or(0.0, |p| p.x);
                    let dy = hazard.y - car.position.as_ref().map_or(0.0, |p| p.y);
                    let distance = dx.hypot(dy);
                    let radius = if hazard.level >= 2 { 350.0 } else { 250.0 };
                    let approaching = dx * car.velocity_x + dy * car.velocity_y > 0.0;
                    if distance <= radius && (distance < 60.0 || car.speed_mph < 7.5 || approaching)
                    {
                        level = level.max(hazard.level);
                    }
                }
            }

            if let Some(car) = self.cars.get_mut(number) {
                if level > 0 {
                    let was_active = car.yellow_active(now_ms);
                    let changed = !was_active || car.yellow_level != level;
                    car.yellow_at_ms = now_ms;
                    car.yellow_level = level;
                    if changed {
                        events.push(EngineEvent::YellowFlagApplied {
                            car_number: *number,
                            level,
                        });
                    }
                } else if !car.yellow_active(now_ms) {
                    car.yellow_level = 0;
                }
            }
        }
        events
    }

    fn evaluate_blue_flags(
        &mut self,
        present: &BTreeSet<i32>,
        now_ms: i64,
        active: bool,
        neutralized: bool,
        timed_mode: bool,
        endurance_mode: bool,
    ) -> Vec<EngineEvent> {
        let required_lap_gap = (self.checkpoints_per_lap - 1).max(1);
        let mut events = Vec::new();

        for receiver_number in present {
            let Some(receiver) = self.cars.get(receiver_number) else {
                continue;
            };
            let receiver_data = (
                receiver.entry.class_rank,
                receiver.total_checkpoints,
                receiver
                    .position
                    .as_ref()
                    .map_or((0.0, 0.0), |p| (p.x, p.y)),
                receiver.velocity_x,
                receiver.velocity_y,
                receiver.speed_mph,
                receiver.in_pit,
                receiver.finished,
            );
            let mut found = false;
            let mut approachers = Vec::new();

            if active
                && !neutralized
                && !timed_mode
                && self.checkpoints_per_lap > 0
                && !receiver_data.6
                && !receiver_data.7
                && receiver_data.5 > 5.0
            {
                for faster_number in present {
                    if faster_number == receiver_number {
                        continue;
                    }
                    let Some(faster) = self.cars.get(faster_number) else {
                        continue;
                    };
                    if faster.finished {
                        continue;
                    }
                    let lapped = i64::from(faster.total_checkpoints) - i64::from(receiver_data.1)
                        >= i64::from(required_lap_gap);
                    let faster_class = endurance_mode
                        && faster.entry.class_rank < receiver_data.0
                        && !faster.in_pit
                        && faster.speed_mph > 5.0;
                    if !lapped && !faster_class {
                        continue;
                    }
                    let (receiver_x, receiver_y) = receiver_data.2;
                    let (faster_x, faster_y) =
                        faster.position.as_ref().map_or((0.0, 0.0), |p| (p.x, p.y));
                    let dx = faster_x - receiver_x;
                    let dy = faster_y - receiver_y;
                    if dx.hypot(dy) < 130.0 && dx * receiver_data.3 + dy * receiver_data.4 < 0.0 {
                        found = true;
                        if !faster.in_pit && faster.speed_mph > 5.0 {
                            approachers.push(*faster_number);
                        }
                    }
                }
            }

            for faster_number in approachers {
                if let Some(faster) = self.cars.get_mut(&faster_number) {
                    faster.blue_approach_at_ms = now_ms;
                }
            }

            let Some(receiver) = self.cars.get_mut(receiver_number) else {
                continue;
            };
            if receiver.blue_flag.infractions > 0
                && receiver.blue_flag.last_infraction_at_ms > 0
                && now_ms.saturating_sub(receiver.blue_flag.last_infraction_at_ms) > 600_000
            {
                receiver.blue_flag.infractions = 0;
                receiver.blue_flag.last_infraction_at_ms = 0;
            }

            if found {
                if !receiver.blue_flag.active {
                    receiver.blue_flag.active = true;
                    receiver.blue_flag.since_ms = now_ms;
                    events.push(EngineEvent::BlueFlagStarted {
                        car_number: *receiver_number,
                    });
                }
                receiver.blue_flag.last_seen_ms = now_ms;
                if now_ms.saturating_sub(receiver.blue_flag.since_ms) >= 15_000 {
                    receiver.blue_flag.since_ms = now_ms;
                    receiver.blue_flag.infractions =
                        receiver.blue_flag.infractions.saturating_add(1);
                    receiver.blue_flag.last_infraction_at_ms = now_ms;
                    events.push(EngineEvent::BlueFlagIgnored {
                        car_number: *receiver_number,
                        infraction: receiver.blue_flag.infractions,
                    });
                    if receiver.blue_flag.infractions >= 3 {
                        events.push(EngineEvent::BlueFlagPenalty {
                            car_number: *receiver_number,
                        });
                        receiver.blue_flag.infractions = 0;
                    }
                }
            } else if receiver.blue_flag.active
                && now_ms.saturating_sub(receiver.blue_flag.last_seen_ms) > 2_000
            {
                receiver.blue_flag.active = false;
                receiver.blue_flag.since_ms = 0;
                events.push(EngineEvent::BlueFlagCleared {
                    car_number: *receiver_number,
                });
            }
        }
        events
    }

    pub fn apply_speed(&mut self, input: SpeedInput, now_ms: i64) -> Result<(), EngineError> {
        if input.car < 0
            || !input.speed.is_finite()
            || !input.rpm.is_finite()
            || !input.fuel.is_finite()
            || !input.health.is_finite()
            || !input.odo.is_finite()
        {
            return Err(EngineError::InvalidVehicleSample);
        }

        let number = if input.car > 0 {
            input.car
        } else {
            self.driver_to_car
                .get(input.name.trim())
                .copied()
                .ok_or_else(|| EngineError::UnknownDriver(input.name.clone()))?
        };
        let car = self
            .cars
            .get_mut(&number)
            .ok_or(EngineError::UnknownCar(number))?;
        let driver_name = if input.car > 0 {
            car.driver_at(now_ms)
                .or_else(|| car.active_driver.clone())
                .unwrap_or_else(|| input.name.clone())
        } else {
            input.name.trim().to_owned()
        };
        if !car.entry.drivers.contains(&driver_name) {
            return Err(EngineError::UnknownDriver(driver_name));
        }

        car.vehicles.insert(
            driver_name,
            VehicleState {
                sample: input,
                seen_at_ms: now_ms,
            },
        );
        Ok(())
    }

    pub fn apply_lap_panel(
        &mut self,
        input: LapPanelInput,
        now_ms: i64,
    ) -> Result<(), EngineError> {
        let name = input.name.trim();
        let number = self
            .driver_to_car
            .get(name)
            .copied()
            .ok_or_else(|| EngineError::UnknownDriver(name.to_owned()))?;
        let car = self
            .cars
            .get_mut(&number)
            .ok_or(EngineError::UnknownCar(number))?;
        car.lap_panels.insert(
            name.to_owned(),
            LapPanelState {
                sample: input,
                seen_at_ms: now_ms,
            },
        );
        Ok(())
    }

    pub fn apply_game_lap(
        &mut self,
        input: LapDoneInput,
        now_ms: i64,
    ) -> Result<GameLap, EngineError> {
        if input.car < 0
            || !(1..=10_000).contains(&input.lap)
            || !(3_000..=3_600_000).contains(&input.time)
            || input.at <= 0
            || input.at > now_ms.saturating_add(2_000)
            || now_ms.saturating_sub(input.at) > 6 * 3_600_000
        {
            return Err(EngineError::InvalidLapCompletion);
        }

        let (number, driver_name) = if input.car > 0 {
            let car = self
                .cars
                .get(&input.car)
                .ok_or(EngineError::UnknownCar(input.car))?;
            let driver = if input.at > 0 {
                car.driver_at(input.at)
            } else {
                None
            }
            .or_else(|| car.active_driver.clone())
            .or_else(|| (!input.name.trim().is_empty()).then(|| input.name.trim().to_owned()))
            .ok_or_else(|| EngineError::UnknownDriver(input.name.clone()))?;
            (input.car, driver)
        } else {
            let driver = input.name.trim().to_owned();
            let number = self
                .driver_to_car
                .get(&driver)
                .copied()
                .ok_or_else(|| EngineError::UnknownDriver(driver.clone()))?;
            (number, driver)
        };

        let car = self
            .cars
            .get_mut(&number)
            .ok_or(EngineError::UnknownCar(number))?;
        if !car.entry.drivers.contains(&driver_name) {
            return Err(EngineError::UnknownDriver(driver_name));
        }
        let lap = GameLap {
            driver: driver_name.clone(),
            lap: input.lap,
            time_ms: input.time,
            at_ms: input.at,
        };
        car.game_laps
            .entry(driver_name)
            .or_default()
            .insert(input.lap, lap.clone());
        Ok(lap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roster() -> Vec<CarEntry> {
        vec![CarEntry {
            number: 7,
            class_name: "GT3".to_owned(),
            class_rank: 0,
            team: "Synthetic Team".to_owned(),
            drivers: vec!["DRIVER_A".to_owned(), "DRIVER_B".to_owned()],
        }]
    }

    fn row(name: &str, checkpoints: i32, x: f64, in_pit: bool, pit_since: i64) -> TelemetryRow {
        TelemetryRow {
            name: name.to_owned(),
            checkpoints,
            time_diff: 0.0,
            in_pit,
            pit_since,
            t: 0,
            position: Position { x, y: 10.0, z: 0.0 },
        }
    }

    fn engine() -> RaceEngine {
        RaceEngine::new(roster(), 40, 1_000).unwrap()
    }

    #[test]
    fn driver_swap_preserves_car_progress_and_creates_new_stint() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 1_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 10, 200.0, false, 0)], 2_000, true);
        assert_eq!(engine.car(7).unwrap().total_checkpoints, 10);

        engine.apply_snapshot(&[row("DRIVER_B", 0, 300.0, false, 0)], 6_000, true);
        assert_eq!(engine.car(7).unwrap().total_checkpoints, 10);
        engine.apply_snapshot(&[row("DRIVER_B", 5, 400.0, false, 0)], 7_000, true);

        let car = engine.car(7).unwrap();
        assert_eq!(car.total_checkpoints, 15);
        assert_eq!(car.active_driver.as_deref(), Some("DRIVER_B"));
        assert_eq!(car.stints.len(), 2);
        assert_eq!(car.stints[0].start_at_ms, 1_000);
        assert_eq!(car.stints[1].start_checkpoint, 15);
    }

    #[test]
    fn lower_checkpoint_within_stale_window_is_ignored_then_becomes_new_stint() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 10, 100.0, false, 0)], 1_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 3, 110.0, false, 0)], 3_000, true);
        assert_eq!(engine.car(7).unwrap().total_checkpoints, 10);

        engine.apply_snapshot(&[row("DRIVER_A", 3, 120.0, false, 0)], 5_000, true);
        assert_eq!(engine.car(7).unwrap().total_checkpoints, 13);
    }

    #[test]
    fn large_counter_jump_resynchronizes_without_fabricating_progress() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 1_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 600, 200.0, false, 0)], 2_000, true);
        assert_eq!(engine.car(7).unwrap().total_checkpoints, 0);
        engine.apply_snapshot(&[row("DRIVER_A", 601, 210.0, false, 0)], 3_000, true);
        assert_eq!(engine.car(7).unwrap().total_checkpoints, 1);
    }

    #[test]
    fn pit_reentry_inside_grace_is_one_visit_and_long_stops_are_counted() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, true, 1_000)], 1_000, true);
        assert!(engine.car(7).unwrap().in_pit);

        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 12_000, true);
        assert!(engine.car(7).unwrap().pit_shown(13_000));
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, true, 15_000)], 15_000, true);
        assert!(engine.car(7).unwrap().in_pit);
        assert_eq!(engine.car(7).unwrap().pit_since_value(), 1_000);

        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 30_000, true);
        let events = engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 34_000, true);
        assert_eq!(engine.car(7).unwrap().pit_stops, 1);
        assert_eq!(
            events,
            vec![EngineEvent::PitStopCompleted {
                car_number: 7,
                stop_number: 1,
                duration_ms: 29_000,
            }]
        );
    }

    #[test]
    fn game_lap_is_attributed_to_driver_active_at_event_timestamp() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 1_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 1, 150.0, false, 0)], 2_000, true);
        engine.apply_snapshot(&[row("DRIVER_B", 0, 200.0, false, 0)], 5_000, true);
        engine.apply_snapshot(&[row("DRIVER_B", 1, 250.0, false, 0)], 6_000, true);

        let lap = engine
            .apply_game_lap(
                LapDoneInput {
                    name: String::new(),
                    car: 7,
                    lap: 1,
                    time: 90_000,
                    at: 3_000,
                },
                6_000,
            )
            .unwrap();
        assert_eq!(lap.driver, "DRIVER_A");
        assert_eq!(
            engine.car(7).unwrap().best_game_lap_ms("DRIVER_A"),
            Some(90_000)
        );
    }

    #[test]
    fn speed_and_lap_panel_samples_are_attached_to_the_correct_driver() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 1_000, true);
        engine
            .apply_speed(
                SpeedInput {
                    name: String::new(),
                    car: 7,
                    speed: 50.0,
                    rpm: 0.8,
                    gear: "5".to_owned(),
                    fuel: 0.6,
                    health: 1.0,
                    engine: true,
                    lights: 0,
                    left: false,
                    right: false,
                    belt: true,
                    locked: false,
                    odo: 1.0,
                },
                2_000,
            )
            .unwrap();
        engine
            .apply_lap_panel(
                LapPanelInput {
                    name: "DRIVER_A".to_owned(),
                    last: 90_000,
                    best: 89_000,
                    basis: "game".to_owned(),
                    ..LapPanelInput::default()
                },
                2_000,
            )
            .unwrap();

        let car = engine.car(7).unwrap();
        assert!(car.vehicles.contains_key("DRIVER_A"));
        assert_eq!(car.speed_mph, 0.0);
        assert_eq!(car.lap_panels["DRIVER_A"].sample.best, 89_000);
    }

    #[test]
    fn late_pit_reentry_closes_previous_visit_before_starting_another() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, true, 1_000)], 1_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 12_000, true);

        let events =
            engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, true, 17_000)], 17_000, true);
        let car = engine.car(7).unwrap();
        assert_eq!(car.pit_stops, 1);
        assert!(car.in_pit);
        assert_eq!(car.pit_since_ms, 17_000);
        assert_eq!(
            events,
            vec![EngineEvent::PitStopCompleted {
                car_number: 7,
                stop_number: 1,
                duration_ms: 11_000,
            }]
        );

        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 30_000, true);
        let events = engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 34_000, true);
        assert_eq!(engine.car(7).unwrap().pit_stops, 2);
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn reset_session_clears_all_runtime_state_but_keeps_roster() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 1_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 10, 200.0, false, 0)], 2_000, true);
        engine
            .apply_speed(
                SpeedInput {
                    name: String::new(),
                    car: 7,
                    speed: 50.0,
                    ..SpeedInput::default()
                },
                2_000,
            )
            .unwrap();
        engine
            .apply_game_lap(
                LapDoneInput {
                    name: "DRIVER_A".to_owned(),
                    lap: 1,
                    time: 90_000,
                    at: 2_000,
                    ..LapDoneInput::default()
                },
                2_000,
            )
            .unwrap();

        engine.reset_session(10_000);
        let car = engine.car(7).unwrap();
        assert_eq!(car.total_checkpoints, 0);
        assert!(car.active_driver.is_none());
        assert!(car.stints.is_empty());
        assert!(car.vehicles.is_empty());
        assert!(car.game_laps.is_empty());
        assert_eq!(car.entry.drivers, vec!["DRIVER_A", "DRIVER_B"]);

        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, false, 0)], 11_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 1, 110.0, false, 0)], 12_000, true);
        assert_eq!(engine.car(7).unwrap().total_checkpoints, 1);
    }

    fn race_control_context(
        now_ms: i64,
        active: bool,
        neutralized: bool,
        timed_mode: bool,
        racing: bool,
        endurance_mode: bool,
    ) -> RaceControlContext {
        RaceControlContext {
            now_ms,
            active,
            neutralized,
            timed_mode,
            racing,
            endurance_mode,
        }
    }

    fn two_car_engine(class_rank_a: i32, class_rank_b: i32) -> RaceEngine {
        RaceEngine::new(
            vec![
                CarEntry {
                    number: 1,
                    class_name: "GT3".to_owned(),
                    class_rank: class_rank_a,
                    team: "Team A".to_owned(),
                    drivers: vec!["DRIVER_A".to_owned()],
                },
                CarEntry {
                    number: 2,
                    class_name: "GT4".to_owned(),
                    class_rank: class_rank_b,
                    team: "Team B".to_owned(),
                    drivers: vec!["DRIVER_B".to_owned()],
                },
            ],
            40,
            1_000,
        )
        .unwrap()
    }

    #[test]
    fn stopped_car_creates_yellow_hazard_and_nearby_car_gets_flag() {
        let mut engine = two_car_engine(0, 1);
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 100.0, false, 0),
                row("DRIVER_B", 0, 60.0, false, 0),
            ],
            9_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 100.0, false, 0),
                row("DRIVER_B", 0, 120.0, false, 0),
            ],
            12_000,
            true,
        );

        let events = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(12_000, true, false, false, true, false),
        );
        let hazard = engine.hazards().next().unwrap();
        assert_eq!(hazard.car_number, 1);
        assert_eq!(hazard.kind, HazardKind::Stopped);
        assert_eq!(hazard.level, 1);
        assert!(engine.car(2).unwrap().yellow_active(12_000));
        assert_eq!(engine.car(2).unwrap().yellow_level, 1);
        assert!(events.contains(&EngineEvent::YellowFlagApplied {
            car_number: 2,
            level: 1,
        }));

        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 100.0, false, 0),
                row("DRIVER_B", 0, 120.0, false, 0),
            ],
            32_001,
            true,
        );
        engine.evaluate_race_control(
            &[1, 2],
            race_control_context(32_001, true, false, false, true, false),
        );
        assert_eq!(engine.hazards().next().unwrap().level, 2);
        assert_eq!(engine.car(2).unwrap().yellow_level, 2);

        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 130.0, false, 0),
                row("DRIVER_B", 0, 140.0, false, 0),
            ],
            33_001,
            true,
        );
        engine.evaluate_race_control(
            &[1, 2],
            race_control_context(33_001, true, false, false, true, false),
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 160.0, false, 0),
                row("DRIVER_B", 0, 170.0, false, 0),
            ],
            34_501,
            true,
        );
        let events = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(34_501, true, false, false, true, false),
        );
        assert!(engine.hazards().next().is_none());
        assert!(events.contains(&EngineEvent::YellowHazardCleared { car_number: 1 }));
    }

    #[test]
    fn faster_class_behind_lapped_car_triggers_blue_flag_and_three_strikes() {
        let mut engine = two_car_engine(0, 1);
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 100.0, false, 0),
                row("DRIVER_B", 0, 200.0, false, 0),
            ],
            1_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 120.0, false, 0),
                row("DRIVER_B", 0, 220.0, false, 0),
            ],
            2_000,
            true,
        );

        let events = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(2_000, true, false, false, true, true),
        );
        assert!(events.contains(&EngineEvent::BlueFlagStarted { car_number: 2 }));
        assert!(engine.car(2).unwrap().blue_flag.active);
        assert!(engine.car(1).unwrap().blue_approach_active(2_000));

        let first = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(17_000, true, false, false, true, true),
        );
        let second = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(32_000, true, false, false, true, true),
        );
        let third = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(47_000, true, false, false, true, true),
        );
        assert!(first.contains(&EngineEvent::BlueFlagIgnored {
            car_number: 2,
            infraction: 1,
        }));
        assert!(second.contains(&EngineEvent::BlueFlagIgnored {
            car_number: 2,
            infraction: 2,
        }));
        assert!(third.contains(&EngineEvent::BlueFlagIgnored {
            car_number: 2,
            infraction: 3,
        }));
        assert!(third.contains(&EngineEvent::BlueFlagPenalty { car_number: 2 }));
        assert_eq!(engine.car(2).unwrap().blue_flag.infractions, 0);

        let cleared = engine.evaluate_race_control(
            &[2],
            race_control_context(50_001, true, false, false, true, true),
        );
        assert!(cleared.contains(&EngineEvent::BlueFlagCleared { car_number: 2 }));
        assert!(!engine.car(2).unwrap().blue_flag.active);
    }

    #[test]
    fn lapped_same_class_car_gets_blue_flag_but_neutralized_and_timed_modes_do_not() {
        let mut engine = two_car_engine(0, 0);
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 100, 100.0, false, 0),
                row("DRIVER_B", 0, 200.0, false, 0),
            ],
            1_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 100, 120.0, false, 0),
                row("DRIVER_B", 0, 220.0, false, 0),
            ],
            2_000,
            true,
        );
        let events = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(2_000, true, false, false, true, true),
        );
        assert!(events.contains(&EngineEvent::BlueFlagStarted { car_number: 2 }));

        let mut faster_class = two_car_engine(0, 1);
        faster_class.apply_snapshot(
            &[
                row("DRIVER_A", 0, 100.0, false, 0),
                row("DRIVER_B", 0, 200.0, false, 0),
            ],
            1_000,
            true,
        );
        faster_class.apply_snapshot(
            &[
                row("DRIVER_A", 0, 120.0, false, 0),
                row("DRIVER_B", 0, 220.0, false, 0),
            ],
            2_000,
            true,
        );
        let non_endurance = faster_class.evaluate_race_control(
            &[1, 2],
            race_control_context(2_000, true, false, false, true, false),
        );
        assert!(
            !non_endurance
                .iter()
                .any(|event| matches!(event, EngineEvent::BlueFlagStarted { .. }))
        );
        let endurance = faster_class.evaluate_race_control(
            &[1, 2],
            race_control_context(2_000, true, false, false, true, true),
        );
        assert!(endurance.contains(&EngineEvent::BlueFlagStarted { car_number: 2 }));

        let mut suppressed = two_car_engine(0, 1);
        suppressed.apply_snapshot(
            &[
                row("DRIVER_A", 0, 100.0, false, 0),
                row("DRIVER_B", 0, 200.0, false, 0),
            ],
            1_000,
            true,
        );
        suppressed.apply_snapshot(
            &[
                row("DRIVER_A", 0, 120.0, false, 0),
                row("DRIVER_B", 0, 220.0, false, 0),
            ],
            2_000,
            true,
        );
        assert!(
            suppressed
                .evaluate_race_control(
                    &[1, 2],
                    race_control_context(2_000, true, true, false, true, true),
                )
                .is_empty()
        );
        assert!(
            suppressed
                .evaluate_race_control(
                    &[1, 2],
                    race_control_context(2_000, true, false, true, true, true),
                )
                .is_empty()
        );
    }

    #[test]
    fn hard_contact_followed_by_slowdown_creates_double_yellow_crash_hazard() {
        let mut engine = two_car_engine(0, 1);
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 100.0, false, 0),
                row("DRIVER_B", 0, 102.0, false, 0),
            ],
            10_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 160.0, false, 0),
                row("DRIVER_B", 0, 102.0, false, 0),
            ],
            11_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 160.0, false, 0),
                row("DRIVER_B", 0, 160.0, false, 0),
            ],
            12_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 160.0, false, 0),
                row("DRIVER_B", 0, 160.0, false, 0),
            ],
            13_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 160.0, false, 0),
                row("DRIVER_B", 0, 160.0, false, 0),
            ],
            14_000,
            true,
        );
        engine.apply_snapshot(
            &[
                row("DRIVER_A", 0, 160.0, false, 0),
                row("DRIVER_B", 0, 160.0, false, 0),
            ],
            15_000,
            true,
        );

        let events = engine.evaluate_race_control(
            &[1, 2],
            race_control_context(16_000, true, false, false, true, false),
        );
        assert_eq!(
            engine
                .hazards()
                .filter(|hazard| hazard.kind == HazardKind::Crash)
                .count(),
            2
        );
        assert!(events.contains(&EngineEvent::YellowHazardRaised {
            car_number: 1,
            kind: HazardKind::Crash,
            level: 2,
        }));
        assert!(events.contains(&EngineEvent::YellowHazardRaised {
            car_number: 2,
            kind: HazardKind::Crash,
            level: 2,
        }));
    }

    #[test]
    fn stationary_car_in_pit_does_not_create_yellow_hazard() {
        let mut engine = engine();
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, true, 9_000)], 9_000, true);
        engine.apply_snapshot(&[row("DRIVER_A", 0, 100.0, true, 9_000)], 12_000, true);
        let events = engine.evaluate_race_control(
            &[7],
            race_control_context(12_000, true, false, false, true, false),
        );
        assert!(engine.hazards().next().is_none());
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, EngineEvent::YellowHazardRaised { .. }))
        );
    }

    #[test]
    fn roster_rejects_duplicate_driver_identity() {
        let entries = vec![
            CarEntry {
                number: 1,
                class_name: "GT3".to_owned(),
                class_rank: 0,
                team: "A".to_owned(),
                drivers: vec!["SHARED".to_owned()],
            },
            CarEntry {
                number: 2,
                class_name: "GT4".to_owned(),
                class_rank: 1,
                team: "B".to_owned(),
                drivers: vec!["SHARED".to_owned()],
            },
        ];
        assert_eq!(
            RaceEngine::new(entries, 40, 0).unwrap_err(),
            EngineError::DuplicateDriver("SHARED".to_owned())
        );
    }
}


mod classification;
pub use classification::{ClassificationRow, ClassificationSnapshot};
