//! Versioned domain contracts mirrored from the legacy Go JSON snapshot.
//! Field names intentionally serialize as legacy camelCase until compatibility adapters are retired.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn is_false(value: &bool) -> bool {
    !value
}

fn deserialize_null_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_null_map<'de, D, K, V>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    K: Ord + Deserialize<'de>,
    V: Deserialize<'de>,
{
    Ok(Option::<BTreeMap<K, V>>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Flags {
    pub safety_car_deployed: bool,
    pub safety_car_this_lap: bool,
    pub red_flag: bool,
    pub green_flag: bool,
    pub checkered_flag: bool,
    pub formation_lap: bool,
    pub full_course_yellow: bool,
    pub start_system: bool,
    pub start_time: String,
    pub start_at: i64,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub slow_zones: Vec<i32>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Laps {
    pub native_laps: bool,
    pub total_laps: i32,
    pub checkpoints_per_lap: Option<i32>,
    pub cp_locked: bool,
    pub reset_id: i32,
}

impl Default for Laps {
    fn default() -> Self {
        Self {
            native_laps: true,
            total_laps: 5,
            checkpoints_per_lap: None,
            cp_locked: false,
            reset_id: 0,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Driver {
    pub number: i32,
    pub code: String,
    pub team: String,
    pub color: String,
    pub logo: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Penalty {
    pub id: i32,
    pub name: String,
    #[serde(rename = "type")]
    pub penalty_type: String,
    pub seconds: i32,
    pub reason: String,
    pub at: i64,
    #[serde(skip_serializing_if = "is_false")]
    pub auto: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RaceControlMessage {
    pub id: i32,
    pub at: i64,
    pub level: String,
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub event_key: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Session {
    pub title: String,
    pub session: String,
    pub circuit: String,
    pub show_results: bool,
    pub mode: String,
    pub quali_minutes: i32,
    pub status: String,
    pub started_at: i64,
    pub ends_at: i64,
    pub paused_at: i64,
    pub grace_sec: i32,
    pub result_id: String,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            title: "JGVRP GRAND PRIX".into(),
            session: "RACE".into(),
            circuit: String::new(),
            show_results: false,
            mode: "race".into(),
            quali_minutes: 15,
            status: "idle".into(),
            started_at: 0,
            ends_at: 0,
            paused_at: 0,
            grace_sec: 90,
            result_id: String::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LiveDisplay {
    pub event_label: String,
    pub header_title: String,
    pub header_subtitle: String,
    pub track_condition: String,
    pub air_temp: i32,
    pub track_temp: i32,
    pub show_track_map: bool,
    pub show_race_control: bool,
    pub show_fastest_lap: bool,
    pub show_overview: bool,
    pub show_sectors: bool,
    pub show_vehicle_data: bool,
    pub default_preset: String,
    pub default_view: String,
}

impl Default for LiveDisplay {
    fn default() -> Self {
        Self {
            event_label: String::new(),
            header_title: String::new(),
            header_subtitle: String::new(),
            track_condition: "unknown".into(),
            air_temp: 0,
            track_temp: 0,
            show_track_map: true,
            show_race_control: true,
            show_fastest_lap: true,
            show_overview: true,
            show_sectors: true,
            show_vehicle_data: true,
            default_preset: "full".into(),
            default_view: "all".into(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rule {
    pub mode: String,
    pub seconds: i32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rules {
    pub jump_start: Rule,
    pub blue_flag: Rule,
    pub yellow_overtake: Rule,
    pub sc_overtake: Rule,
    pub collision: Rule,
    pub track_limits: Rule,
    pub fcy_speed: Rule,
    pub slow_zone: Rule,
    pub pit_speed: Rule,
    pub track_half_m: f64,
    pub tl_threshold: i32,
    pub zone_mph: f64,
    pub fcy_mph: f64,
    pub pit_mph: f64,
    pub pit_tol_mph: f64,
}

impl Default for Rules {
    fn default() -> Self {
        let auto = Rule {
            mode: "auto".into(),
            seconds: 5,
        };
        let review = Rule {
            mode: "review".into(),
            seconds: 5,
        };
        Self {
            jump_start: auto.clone(),
            blue_flag: auto,
            yellow_overtake: review.clone(),
            sc_overtake: review.clone(),
            collision: review.clone(),
            track_limits: review.clone(),
            fcy_speed: review.clone(),
            slow_zone: Rule {
                mode: "off".into(),
                seconds: 5,
            },
            pit_speed: review,
            track_half_m: 10.0,
            tl_threshold: 3,
            zone_mph: 50.0,
            fcy_mph: 60.0,
            pit_mph: 30.0,
            pit_tol_mph: 2.0,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Incident {
    pub id: i32,
    pub at: i64,
    pub kind: String,
    pub text: String,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub names: Vec<String>,
    pub status: String,
    pub seconds: i32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClassDef {
    pub id: i32,
    pub name: String,
    pub short: String,
    pub color: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub id: i32,
    pub number: i32,
    pub team: String,
    pub code: String,
    pub class_id: i32,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub drivers: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub roster: Vec<String>,
    pub logo: String,
    pub current: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Snapshot {
    pub flags: Flags,
    pub laps: Laps,
    #[serde(default, deserialize_with = "deserialize_null_map")]
    pub drivers: BTreeMap<String, Driver>,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub penalties: Vec<Penalty>,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub rcm: Vec<RaceControlMessage>,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub log: Vec<RaceControlMessage>,
    pub session: Session,
    pub live_display: LiveDisplay,
    pub rules: Rules,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub incidents: Vec<Incident>,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub classes: Vec<ClassDef>,
    #[serde(default, deserialize_with = "deserialize_null_vec")]
    pub entries: Vec<Entry>,
    pub next_id: i32,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Position {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TelemetryRow {
    pub name: String,
    pub checkpoints: i32,
    pub time_diff: f64,
    pub in_pit: bool,
    pub pit_since: i64,
    pub t: i64,
    pub position: Position,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SpeedInput {
    pub name: String,
    pub car: i32,
    pub speed: f64,
    pub rpm: f64,
    pub gear: String,
    pub fuel: f64,
    pub health: f64,
    pub engine: bool,
    pub lights: i32,
    pub left: bool,
    pub right: bool,
    pub belt: bool,
    pub locked: bool,
    pub odo: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LapPanelInput {
    pub name: String,
    pub car: i32,
    pub last: i64,
    pub best: i64,
    pub cur_start: i64,
    pub frozen: i64,
    pub delta: Option<i64>,
    pub basis: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LapDoneInput {
    pub name: String,
    pub car: i32,
    pub lap: i32,
    pub time: i64,
    pub at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_camel_case_snapshot_and_defaults_missing_fields() {
        let raw = r##"{
            "flags": {"greenFlag": true, "slowZones": [2, 4]},
            "laps": {"nativeLaps": true, "totalLaps": 24, "checkpointsPerLap": 42},
            "session": {"mode": "endurance", "status": "running", "startedAt": 1730000000000},
            "classes": [{"id": 1, "name": "GT3", "short": "GT3", "color": "#ff0000"}],
            "entries": [{"id": 9, "number": 99, "classId": 1, "drivers": ["driver_a"], "roster": ["Driver A"]}],
            "penalties": [{"id": 3, "type": "time", "seconds": 5, "at": 1730000000100}],
            "rcm": [{"id": 4, "at": 1730000000200, "level": "warn", "text": "YELLOW"}]
        }"##;
        let snapshot: Snapshot = serde_json::from_str(raw).unwrap();
        assert!(snapshot.flags.green_flag);
        assert_eq!(snapshot.flags.slow_zones, vec![2, 4]);
        assert_eq!(snapshot.laps.checkpoints_per_lap, Some(42));
        assert_eq!(snapshot.session.mode, "endurance");
        assert_eq!(snapshot.classes[0].name, "GT3");
        assert_eq!(snapshot.entries[0].class_id, 1);
        assert_eq!(snapshot.penalties[0].penalty_type, "time");
        assert_eq!(snapshot.rcm[0].text, "YELLOW");
        assert_eq!(snapshot.session.grace_sec, 90);
        assert_eq!(snapshot.live_display.default_preset, "full");
    }

    #[test]
    fn accepts_null_legacy_collections_and_omits_omitempty_fields() {
        let raw = r#"{"drivers":null,"penalties":[{"id":1,"auto":false,"kind":""}],"rcm":[{"id":2,"eventKey":""}]}"#;
        let snapshot: Snapshot = serde_json::from_str(raw).unwrap();
        assert!(snapshot.drivers.is_empty());
        let value = serde_json::to_value(snapshot).unwrap();
        assert!(value["penalties"][0].get("auto").is_none());
        assert!(value["penalties"][0].get("kind").is_none());
        assert!(value["rcm"][0].get("eventKey").is_none());
    }

    #[test]
    fn serializes_legacy_names_without_renaming_contract() {
        let snapshot = Snapshot::default();
        let value = serde_json::to_value(snapshot).unwrap();
        assert!(value.get("liveDisplay").is_some());
        assert!(value["session"].get("startedAt").is_some());
        assert!(value["laps"].get("checkpointsPerLap").is_some());
        assert!(value.get("nextId").is_some());
    }

    #[test]
    fn bundled_legacy_fixture_parses() {
        let snapshot: Snapshot =
            serde_json::from_str(include_str!("../../../testdata/legacy_state_minimal.json"))
                .unwrap();
        assert_eq!(snapshot.session.status, "idle");
        assert_eq!(snapshot.laps.total_laps, 5);
    }

    #[test]
    fn telemetry_position_uses_gta_coordinate_shape() {
        let row: TelemetryRow = serde_json::from_str(
            r#"{"name":"driver","checkpoints":12,"timeDiff":1500,"inPit":false,"position":{"x":1.25,"y":-2.5,"z":3.0}}"#,
        ).unwrap();
        assert_eq!(row.position.x, 1.25);
        assert_eq!(row.checkpoints, 12);
    }
}
