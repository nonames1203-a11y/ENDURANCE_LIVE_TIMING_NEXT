use std::{
    collections::{HashMap, HashSet},
    env,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, State},
    http::{Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use endurance_domain::{LapDoneInput, LapPanelInput, SpeedInput, TelemetryRow};
use endurance_engine::{CarEntry, RaceEngine};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tower_http::trace::TraceLayer;

#[derive(Clone, Default)]
struct AppState {
    ingest_key: Option<Arc<str>>,
    engine: Arc<Mutex<Option<RaceEngine>>>,
    lap_panels: Arc<Mutex<HashMap<String, LapPanelInput>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RosterCar {
    number: i32,
    class_name: String,
    class_rank: i32,
    team: String,
    drivers: Vec<String>,
}

fn engine_from_env() -> Result<Option<RaceEngine>, Box<dyn std::error::Error>> {
    let Ok(raw) = env::var("RACE_ROSTER_JSON") else {
        return Ok(None);
    };
    let roster: Vec<RosterCar> = serde_json::from_str(&raw)?;
    let entries = roster
        .into_iter()
        .map(|car| CarEntry {
            number: car.number,
            class_name: car.class_name,
            class_rank: car.class_rank,
            team: car.team,
            drivers: car.drivers,
        })
        .collect();
    let checkpoints_per_lap = env::var("CHECKPOINTS_PER_LAP")
        .ok()
        .map(|value| value.parse::<i32>())
        .transpose()?
        .unwrap_or(10);
    Ok(Some(RaceEngine::new(
        entries,
        checkpoints_per_lap,
        now_ms(),
    )?))
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    service: &'static str,
    implementation: &'static str,
}

#[derive(Serialize)]
struct ApiMeta {
    api_version: &'static str,
    ingest_enabled: bool,
    persistence: &'static str,
    migration_stage: &'static str,
}

#[derive(Serialize)]
struct ApiError {
    error: &'static str,
    message: &'static str,
}

async fn healthz() -> Json<Health> {
    Json(Health {
        status: "ok",
        service: "endurance-api",
        implementation: "rust-foundation",
    })
}

async fn public_live(State(state): State<AppState>) -> Response {
    let engine = match state.engine.lock() {
        Ok(engine) => engine,
        Err(_) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "engine_unavailable",
                "Race engine lock is unavailable.",
            );
        }
    };
    let Some(engine) = engine.as_ref() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "roster_not_configured",
            "Set RACE_ROSTER_JSON to enable the Rust live read model.",
        );
    };
    let snapshot = engine.classification(now_ms());
    let cars = snapshot
        .cars
        .iter()
        .map(|car| {
            serde_json::json!({
                "position": car.position,
                "classPosition": car.class_position,
                "car": car.car_number,
                "class": car.class_name,
                "classRank": car.class_rank,
                "team": car.team,
                "driver": car.active_driver,
                "laps": car.laps,
                "checkpointsThisLap": car.checkpoints_this_lap,
                "totalCheckpoints": car.total_checkpoints,
                "rawTimeDiffMs": car.raw_time_diff_ms,
                "speedMph": car.speed_mph,
                "inPit": car.in_pit,
                "pitStops": car.pit_stops,
                "bestGameLapMs": car.best_game_lap_ms,
                "finished": car.finished,
                "finishAtMs": car.finish_at_ms
            })
        })
        .collect::<Vec<_>>();
    Json(serde_json::json!({
        "generatedAt": snapshot.generated_at_ms,
        "checkpointsPerLap": snapshot.checkpoints_per_lap,
        "cars": cars
    }))
    .into_response()
}

async fn meta(State(state): State<AppState>) -> Json<ApiMeta> {
    Json(ApiMeta {
        api_version: "v1-foundation",
        ingest_enabled: state.ingest_key.is_some(),
        persistence: "not_configured",
        migration_stage: "foundation_only",
    })
}

async fn require_ingest_key(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let Some(expected) = state.ingest_key.as_deref() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "ingest_not_configured",
                message: "INGEST_KEY is not configured.",
            }),
        )
            .into_response();
    };

    let supplied = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));

    if supplied.is_none_or(|value| !constant_time_eq(value.as_bytes(), expected.as_bytes())) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ApiError {
                error: "unauthorized",
                message: "A valid bearer ingest token is required.",
            }),
        )
            .into_response();
    }

    next.run(request).await
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let mut difference = left.len() ^ right.len();
    let max_len = left.len().max(right.len());
    let left_bytes = left.iter().copied().chain(std::iter::repeat(0));
    let right_bytes = right.iter().copied().chain(std::iter::repeat(0));
    for (a, b) in left_bytes.zip(right_bytes).take(max_len) {
        difference |= usize::from(a ^ b);
    }
    difference == 0
}

async fn validate_payload(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let rows: Vec<TelemetryRow> = match serde_json::from_value(payload) {
        Ok(rows) => rows,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ApiError {
                    error: "invalid_payload",
                    message: "Telemetry payload must be a JSON array of valid telemetry rows.",
                }),
            )
                .into_response();
        }
    };

    if rows.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                error: "empty_payload",
                message: "Telemetry snapshot must contain at least one row.",
            }),
        )
            .into_response();
    }
    if rows.len() > 256 {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(ApiError {
                error: "too_many_rows",
                message: "Telemetry snapshot cannot contain more than 256 rows.",
            }),
        )
            .into_response();
    }

    let mut names = HashSet::with_capacity(rows.len());
    let valid = rows.iter().all(|row| {
        !row.name.trim().is_empty()
            && row.name.chars().count() <= 64
            && names.insert(row.name.as_str())
            && (0..=300_000).contains(&row.checkpoints)
            && row.pit_since >= 0
            && row.t >= 0
            && row.time_diff.is_finite()
            && row.position.x.is_finite()
            && row.position.y.is_finite()
            && row.position.z.is_finite()
    });
    if !valid {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                error: "invalid_row",
                message: "Telemetry rows contain invalid identity, checkpoint, time or coordinate values.",
            }),
        )
            .into_response();
    }

    let mut engine = match state.engine.lock() {
        Ok(engine) => engine,
        Err(_) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "engine_unavailable",
                "Race engine lock is unavailable.",
            );
        }
    };
    let Some(engine) = engine.as_mut() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "roster_not_configured",
            "Set RACE_ROSTER_JSON before accepting race telemetry.",
        );
    };
    let events = engine.apply_snapshot(&rows, now_ms(), true);
    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({
            "status": "accepted",
            "rows": rows.len(),
            "events": events.len()
        })),
    )
        .into_response()
}

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(i64::MAX)
}

fn api_error(status: StatusCode, error: &'static str, message: &'static str) -> Response {
    (status, Json(ApiError { error, message })).into_response()
}

const MAX_LAP_PANELS: usize = 200;

fn lap_panel_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn not_migrated(message: &'static str) -> Response {
    api_error(StatusCode::NOT_IMPLEMENTED, "ingest_not_migrated", message)
}

async fn validate_speed(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let input: SpeedInput = match serde_json::from_value(payload) {
        Ok(input) => input,
        Err(_) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_payload",
                "Speed payload must be a JSON object.",
            );
        }
    };
    let name = input.name.trim();
    let valid_identity = input.car > 0 || (!name.is_empty() && name.chars().count() <= 40);
    let valid_values = input.car >= 0
        && (input.car > 0 || name.chars().count() <= 40)
        && input.speed.is_finite()
        && input.rpm.is_finite()
        && input.fuel.is_finite()
        && input.health.is_finite()
        && input.odo.is_finite();
    if !valid_identity || !valid_values {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_speed",
            "Speed payload contains invalid identity or non-finite vehicle values.",
        );
    }
    let mut guard = match state.engine.lock() {
        Ok(guard) => guard,
        Err(_) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "engine_unavailable",
                "Race engine lock is unavailable.",
            );
        }
    };
    let Some(engine) = guard.as_mut() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "roster_not_configured",
            "Set RACE_ROSTER_JSON before accepting vehicle telemetry.",
        );
    };
    match engine.apply_speed(input, now_ms()) {
        Ok(()) => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({"status": "accepted"})),
        )
            .into_response(),
        Err(_) => api_error(
            StatusCode::BAD_REQUEST,
            "invalid_speed_sample",
            "Vehicle sample does not match the configured race roster.",
        ),
    }
}

async fn validate_lap(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let input: LapPanelInput = match serde_json::from_value(payload) {
        Ok(input) => input,
        Err(_) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_payload",
                "Lap panel payload must be a JSON object.",
            );
        }
    };
    let name = input.name.trim();
    if name.is_empty() || name.len() > 40 {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_lap_panel",
            "Lap panel driver identity is invalid.",
        );
    }
    const HOUR_MS: i64 = 3_600_000;
    let now = now_ms();
    if !(0..=HOUR_MS).contains(&input.last)
        || !(0..=HOUR_MS).contains(&input.best)
        || !(0..=HOUR_MS).contains(&input.frozen)
        || (input.cur_start != 0
            && (input.cur_start < 0
                || input.cur_start > now.saturating_add(2_000)
                || now.saturating_sub(input.cur_start) > HOUR_MS))
    {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_lap_panel",
            "Lap panel times are outside accepted ranges.",
        );
    }
    let mut normalized = input;
    normalized.name = name.to_owned();
    if normalized
        .delta
        .is_some_and(|delta| !(-HOUR_MS..=HOUR_MS).contains(&delta))
    {
        normalized.delta = None;
    }
    if normalized.basis != "game" && normalized.basis != "checkpoint" {
        normalized.basis.clear();
    }
    let mut panels = match state.lap_panels.lock() {
        Ok(panels) => panels,
        Err(_) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "lap_panel_unavailable",
                "Lap panel store is unavailable.",
            );
        }
    };
    let key = lap_panel_key(name);
    if !panels.contains_key(&key) && panels.len() >= MAX_LAP_PANELS {
        // Match the legacy store: silently ignore new identities after the safety cap.
        return StatusCode::NO_CONTENT.into_response();
    }
    panels.insert(key, normalized);
    StatusCode::NO_CONTENT.into_response()
}

async fn validate_lapdone(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let input: LapDoneInput = match serde_json::from_value(payload) {
        Ok(input) => input,
        Err(_) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_payload",
                "Lap completion payload must be a JSON object.",
            );
        }
    };
    let now = now_ms();
    let name = input.name.trim();
    let car_attribution = input.car > 0 && input.at > 0 && input.at <= now + 2_000;
    let valid_name = !name.is_empty() && name.chars().count() <= 40;
    let valid = input.car >= 0
        && (valid_name || car_attribution)
        && (name.is_empty() || name.chars().count() <= 40 || car_attribution)
        && (1..=10_000).contains(&input.lap)
        && (3_000..=3_600_000).contains(&input.time)
        && input.at > 0
        && input.at <= now + 2_000
        && now.saturating_sub(input.at) <= 6 * 3_600_000;
    if !valid {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_lap_completion",
            "Lap completion identity, lap number, duration or timestamp is invalid.",
        );
    }
    let mut guard = match state.engine.lock() {
        Ok(guard) => guard,
        Err(_) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "engine_unavailable",
                "Race engine lock is unavailable.",
            );
        }
    };
    let Some(engine) = guard.as_mut() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "roster_not_configured",
            "Set RACE_ROSTER_JSON before accepting game lap records.",
        );
    };
    match engine.apply_game_lap(input, now) {
        Ok(lap) => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({
                "status": "accepted",
                "driver": lap.driver,
                "car": engine.car_for_driver(&lap.driver),
                "lap": lap.lap,
                "time": lap.time_ms,
                "at": lap.at_ms
            })),
        )
            .into_response(),
        Err(_) => api_error(
            StatusCode::BAD_REQUEST,
            "invalid_game_lap",
            "Game lap attribution does not match the configured race roster.",
        ),
    }
}

fn app(state: AppState) -> Router {
    let ingest = Router::new()
        .route(
            "/api/v1/telemetry",
            post(validate_payload).layer(DefaultBodyLimit::max(128 * 1024)),
        )
        .route(
            "/api/v1/speed",
            post(validate_speed).layer(DefaultBodyLimit::max(4 * 1024)),
        )
        .route(
            "/api/v1/lap",
            post(validate_lap).layer(DefaultBodyLimit::max(4 * 1024)),
        )
        .route(
            "/api/v1/lapdone",
            post(validate_lapdone).layer(DefaultBodyLimit::max(1024)),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            require_ingest_key,
        ));

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/meta", get(meta))
        .route("/api/v1/public/live", get(public_live))
        .merge(ingest)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "endurance_api=info,tower_http=info".into()),
        )
        .init();

    let state = AppState {
        engine: Arc::new(Mutex::new(engine_from_env().expect(
            "RACE_ROSTER_JSON must contain a valid roster and checkpoint configuration",
        ))),
        lap_panels: Arc::default(),
        ingest_key: env::var("INGEST_KEY")
            .ok()
            .filter(|value| !value.is_empty())
            .map(Arc::<str>::from),
    };
    let address: SocketAddr = env::var("BIND_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:8080".to_owned())
        .parse()
        .expect("BIND_ADDR must be a valid socket address");

    let listener = tokio::net::TcpListener::bind(address)
        .await
        .expect("failed to bind API listener");
    tracing::info!(%address, "Rust foundation API listening");
    axum::serve(listener, app(state))
        .await
        .expect("API server failed");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn telemetry_row(name: &str) -> Value {
        serde_json::json!({
            "name": name,
            "checkpoints": 0,
            "timeDiff": 0.0,
            "inPit": false,
            "pitSince": 0,
            "t": 0,
            "position": {"x": 1.0, "y": 2.0, "z": 3.0}
        })
    }

    async fn post_ingest(path: &str, payload: Value) -> axum::response::Response {
        let state = AppState {
            ingest_key: Some(Arc::from("test-secret")),
            engine: Arc::default(),
            lap_panels: Arc::default(),
        };
        app(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    async fn post_telemetry(payload: Value) -> axum::response::Response {
        post_ingest("/api/v1/telemetry", payload).await
    }

    #[tokio::test]
    async fn health_endpoint_is_live() {
        let response = app(AppState::default())
            .oneshot(
                Request::builder()
                    .uri("/healthz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["status"], "ok");
    }

    #[tokio::test]
    async fn telemetry_requires_authentication() {
        let state = AppState {
            ingest_key: Some(Arc::from("test-secret")),
            engine: Arc::default(),
            lap_panels: Arc::default(),
        };
        let response = app(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/telemetry")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!([telemetry_row("DRIVER_A")]).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn telemetry_requires_a_configured_roster_before_mutating_race_state() {
        let response = post_telemetry(serde_json::json!([telemetry_row("DRIVER_A")])).await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["error"], "roster_not_configured");
    }

    #[tokio::test]
    async fn telemetry_rejects_object_payload_instead_of_legacy_array() {
        let response = post_telemetry(serde_json::json!({"cars": []})).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn telemetry_rejects_empty_snapshot() {
        let response = post_telemetry(serde_json::json!([])).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn telemetry_rejects_more_than_256_rows() {
        let rows = (0..257)
            .map(|index| telemetry_row(&format!("DRIVER_{index}")))
            .collect::<Vec<_>>();
        let response = post_telemetry(serde_json::Value::Array(rows)).await;
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn telemetry_rejects_invalid_checkpoint_and_duplicate_driver_rows() {
        let mut invalid = telemetry_row("DRIVER_A");
        invalid["checkpoints"] = serde_json::json!(-1);
        let response = post_telemetry(serde_json::json!([invalid])).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let duplicate = telemetry_row("DRIVER_A");
        let response = post_telemetry(serde_json::json!([duplicate.clone(), duplicate])).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn telemetry_rejects_body_larger_than_legacy_limit() {
        let state = AppState {
            ingest_key: Some(Arc::from("test-secret")),
            engine: Arc::default(),
            lap_panels: Arc::default(),
        };
        let body = vec![b' '; 128 * 1024 + 1];
        let response = app(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/telemetry")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn speed_contract_accepts_legacy_car_number_payload() {
        let response = post_ingest(
            "/api/v1/speed",
            serde_json::json!({
                "name": "",
                "car": 7,
                "speed": 52.4,
                "rpm": 0.82,
                "gear": "5",
                "fuel": 0.7,
                "health": 1.0,
                "engine": true,
                "lights": 1,
                "left": false,
                "right": false,
                "belt": true,
                "locked": false,
                "odo": 12.5
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn speed_contract_rejects_missing_identity_and_non_finite_values() {
        let response = post_ingest("/api/v1/speed", serde_json::json!({"speed": 52.0})).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = post_ingest(
            "/api/v1/speed",
            serde_json::json!({"name": "DRIVER_A", "speed": "fast"}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[test]
    fn lap_panel_key_matches_legacy_case_and_whitespace_normalization() {
        assert_eq!(lap_panel_key("  Driver   One "), "driver one");
        assert_eq!(lap_panel_key("DRIVER ONE"), "driver one");
    }

    #[tokio::test]
    async fn lap_panel_contract_preserves_legacy_value_normalization() {
        let now = now_ms();
        let response = post_ingest(
            "/api/v1/lap",
            serde_json::json!({
                "name": "DRIVER_A",
                "car": 7,
                "last": 91000,
                "best": 89000,
                "curStart": now - 2000,
                "frozen": 0,
                "delta": -150,
                "basis": "game"
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);

        let response = post_ingest(
            "/api/v1/lap",
            serde_json::json!({"name": "DRIVER_A", "last": 3_700_000}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = post_ingest(
            "/api/v1/lap",
            serde_json::json!({"name": "DRIVER_A", "curStart": i64::MIN}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn game_lap_contract_accepts_driver_and_car_attribution() {
        let now = now_ms();
        let response = post_ingest(
            "/api/v1/lapdone",
            serde_json::json!({
                "name": "DRIVER_A",
                "car": 0,
                "lap": 1,
                "time": 91000,
                "at": now
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);

        let response = post_ingest(
            "/api/v1/lapdone",
            serde_json::json!({
                "name": "",
                "car": 7,
                "lap": 2,
                "time": 90500,
                "at": now
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn game_lap_contract_rejects_invalid_lap_duration() {
        let response = post_ingest(
            "/api/v1/lapdone",
            serde_json::json!({
                "name": "DRIVER_A",
                "lap": 1,
                "time": 2000,
                "at": now_ms()
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let response = post_ingest(
            "/api/v1/lapdone",
            serde_json::json!({
                "name": "DRIVER_A",
                "lap": 1,
                "time": 91000,
                "at": i64::MIN
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn speed_and_lapdone_routes_enforce_legacy_body_limits() {
        let state = AppState {
            ingest_key: Some(Arc::from("test-secret")),
            engine: Arc::default(),
            lap_panels: Arc::default(),
        };
        let speed_body = vec![b' '; 4 * 1024 + 1];
        let speed_response = app(state.clone())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/speed")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(speed_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(speed_response.status(), StatusCode::PAYLOAD_TOO_LARGE);

        let lapdone_body = vec![b' '; 1024 + 1];
        let lapdone_response = app(state)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/lapdone")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(lapdone_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(lapdone_response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn meta_discloses_unconfigured_persistence() {
        let response = app(AppState::default())
            .oneshot(
                Request::builder()
                    .uri("/api/v1/meta")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["persistence"], "not_configured");
    }
    fn configured_state() -> AppState {
        let engine = RaceEngine::new(
            vec![CarEntry {
                number: 7,
                class_name: "GT3".into(),
                class_rank: 0,
                team: "Test Team".into(),
                drivers: vec!["DRIVER_A".into()],
            }],
            10,
            now_ms(),
        )
        .unwrap();
        AppState {
            ingest_key: Some(Arc::from("test-secret")),
            engine: Arc::new(Mutex::new(Some(engine))),
            lap_panels: Arc::default(),
        }
    }

    #[tokio::test]
    async fn configured_telemetry_updates_rust_engine_and_live_read_model() {
        let state = configured_state();
        let response = app(state.clone())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/telemetry")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(
                        serde_json::json!([telemetry_row("DRIVER_A")]).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);

        let response = app(state)
            .oneshot(
                Request::builder()
                    .uri("/api/v1/public/live")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["cars"].as_array().unwrap().len(), 1);
        assert_eq!(value["cars"][0]["car"], 7);
        assert_eq!(value["cars"][0]["class"], "GT3");
    }

    #[tokio::test]
    async fn live_read_model_is_unavailable_without_a_roster() {
        let response = app(AppState::default())
            .oneshot(
                Request::builder()
                    .uri("/api/v1/public/live")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
    #[tokio::test]
    async fn configured_speed_sample_updates_rust_engine() {
        let response = app(configured_state())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/speed")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(
                        serde_json::json!({
                            "name": "",
                            "car": 7,
                            "speed": 52.4,
                            "rpm": 0.82,
                            "gear": "5",
                            "fuel": 0.7,
                            "health": 1.0,
                            "engine": true,
                            "lights": 1,
                            "left": false,
                            "right": false,
                            "belt": true,
                            "locked": false,
                            "odo": 12.5
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn configured_game_lap_is_attributed_and_accepted() {
        let now = now_ms();
        let response = app(configured_state())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/lapdone")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(
                        serde_json::json!({
                            "name": "DRIVER_A",
                            "car": 0,
                            "lap": 1,
                            "time": 91_000,
                            "at": now
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
    }
    #[tokio::test]
    async fn lap_panel_normalizes_delta_and_basis_like_legacy_handler() {
        let state = AppState {
            ingest_key: Some(Arc::from("test-secret")),
            engine: Arc::default(),
            lap_panels: Arc::default(),
        };
        let now = now_ms();
        let response = app(state.clone())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/lap")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer test-secret")
                    .body(Body::from(
                        serde_json::json!({
                            "name": "DRIVER_A",
                            "last": 91_000,
                            "best": 89_000,
                            "curStart": now - 2_000,
                            "frozen": 0,
                            "delta": 4_000_000,
                            "basis": "unknown"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let panels = state.lap_panels.lock().unwrap();
        let panel = panels.get("DRIVER_A").unwrap();
        assert_eq!(panel.last, 91_000);
        assert_eq!(panel.best, 89_000);
        assert_eq!(panel.delta, None);
        assert_eq!(panel.basis, "");
    }
}
