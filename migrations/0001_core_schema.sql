-- PostgreSQL core schema, migration 0001.
-- All epoch values remain BIGINT milliseconds to preserve the legacy API's exact time semantics.
-- Apply only to a new/staging database after review; this migration does not connect to production.

CREATE TABLE events (
    id UUID PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE race_sessions (
    id UUID PRIMARY KEY,
    event_id UUID REFERENCES events(id),
    mode TEXT NOT NULL CHECK (mode IN ('race', 'quali', 'practice', 'endurance')),
    status TEXT NOT NULL CHECK (status IN ('idle', 'running', 'finished', 'interrupted')),
    circuit TEXT NOT NULL DEFAULT '',
    started_at_ms BIGINT,
    ended_at_ms BIGINT,
    result_id TEXT UNIQUE,
    legacy_session JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (ended_at_ms IS NULL OR started_at_ms IS NULL OR ended_at_ms >= started_at_ms)
);

CREATE TABLE race_classes (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    legacy_class_id BIGINT,
    name TEXT NOT NULL,
    short_name TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT '',
    UNIQUE (session_id, legacy_class_id),
    UNIQUE (session_id, name)
);

CREATE TABLE drivers (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    game_name TEXT NOT NULL,
    display_name TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (session_id, game_name)
);

CREATE TABLE race_entries (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    class_id BIGINT REFERENCES race_classes(id),
    legacy_entry_id BIGINT,
    car_number INTEGER NOT NULL CHECK (car_number >= 0),
    team TEXT NOT NULL DEFAULT '',
    code TEXT NOT NULL DEFAULT '',
    logo_url TEXT NOT NULL DEFAULT '',
    current_driver_name TEXT NOT NULL DEFAULT '',
    legacy_entry JSONB NOT NULL DEFAULT '{}'::jsonb,
    UNIQUE (session_id, car_number),
    UNIQUE (session_id, legacy_entry_id)
);

CREATE TABLE entry_drivers (
    entry_id BIGINT NOT NULL REFERENCES race_entries(id) ON DELETE CASCADE,
    driver_id BIGINT NOT NULL REFERENCES drivers(id) ON DELETE CASCADE,
    roster_name TEXT NOT NULL DEFAULT '',
    ordinal INTEGER NOT NULL DEFAULT 0 CHECK (ordinal >= 0),
    PRIMARY KEY (entry_id, driver_id)
);

CREATE TABLE driver_stints (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    entry_id BIGINT NOT NULL REFERENCES race_entries(id) ON DELETE CASCADE,
    driver_id BIGINT NOT NULL REFERENCES drivers(id),
    start_checkpoint BIGINT NOT NULL DEFAULT 0,
    end_checkpoint BIGINT,
    started_at_ms BIGINT NOT NULL,
    ended_at_ms BIGINT,
    laps NUMERIC(10, 1) NOT NULL DEFAULT 0 CHECK (laps >= 0),
    driving_ms BIGINT,
    driving_time_known BOOLEAN NOT NULL DEFAULT FALSE,
    CHECK (ended_at_ms IS NULL OR ended_at_ms >= started_at_ms),
    CHECK (end_checkpoint IS NULL OR end_checkpoint >= start_checkpoint)
);

CREATE TABLE lap_times (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    entry_id BIGINT NOT NULL REFERENCES race_entries(id) ON DELETE CASCADE,
    driver_id BIGINT REFERENCES drivers(id),
    lap_number INTEGER NOT NULL CHECK (lap_number > 0),
    lap_time_ms BIGINT NOT NULL CHECK (lap_time_ms > 0),
    started_at_ms BIGINT,
    completed_at_ms BIGINT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('game_api', 'checkpoint_estimate')),
    raw_payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    UNIQUE (session_id, entry_id, driver_id, lap_number, source)
);

CREATE TABLE race_control_events (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    legacy_event_id BIGINT,
    occurred_at_ms BIGINT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('info', 'warn', 'pen', 'bad')),
    message TEXT NOT NULL,
    event_key TEXT,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb
);
CREATE UNIQUE INDEX race_control_event_key_unique
    ON race_control_events(session_id, event_key) WHERE event_key IS NOT NULL;
CREATE INDEX race_control_events_timeline
    ON race_control_events(session_id, occurred_at_ms, id);

CREATE TABLE penalties (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    entry_id BIGINT REFERENCES race_entries(id),
    driver_id BIGINT REFERENCES drivers(id),
    legacy_penalty_id BIGINT,
    penalty_type TEXT NOT NULL,
    seconds INTEGER NOT NULL DEFAULT 0 CHECK (seconds >= 0),
    reason TEXT NOT NULL DEFAULT '',
    occurred_at_ms BIGINT NOT NULL,
    automatic BOOLEAN NOT NULL DEFAULT FALSE,
    kind TEXT NOT NULL DEFAULT '',
    payload JSONB NOT NULL DEFAULT '{}'::jsonb
);

CREATE TABLE incidents (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    legacy_incident_id BIGINT,
    occurred_at_ms BIGINT NOT NULL,
    kind TEXT NOT NULL,
    message TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'penalized', 'dismissed')),
    seconds INTEGER NOT NULL DEFAULT 0 CHECK (seconds >= 0),
    names JSONB NOT NULL DEFAULT '[]'::jsonb,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb
);

-- Store the legacy configuration snapshot intact during the first migration.
-- Normalized tables above are populated alongside it; never discard source JSON before parity checks.
CREATE TABLE session_config_snapshots (
    session_id UUID PRIMARY KEY REFERENCES race_sessions(id) ON DELETE CASCADE,
    flags JSONB NOT NULL DEFAULT '{}'::jsonb,
    laps JSONB NOT NULL DEFAULT '{}'::jsonb,
    rules JSONB NOT NULL DEFAULT '{}'::jsonb,
    live_display JSONB NOT NULL DEFAULT '{}'::jsonb,
    full_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,
    imported_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE track_maps (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    circuit_slug TEXT NOT NULL,
    circuit_name TEXT NOT NULL DEFAULT '',
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision > 0),
    closed BOOLEAN NOT NULL DEFAULT FALSE,
    locked BOOLEAN NOT NULL DEFAULT FALSE,
    map_payload JSONB NOT NULL,
    sha256 CHAR(64) NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (circuit_slug, revision)
);

-- Batch-first telemetry storage. Partitioning/retention is intentionally a later,
-- benchmark-driven migration; don't add synchronous per-sample writes on a Free-tier host.
CREATE TABLE telemetry_batches (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    source TEXT NOT NULL DEFAULT 'fivem_bridge',
    received_at_ms BIGINT NOT NULL,
    sample_count INTEGER NOT NULL CHECK (sample_count >= 0),
    payload JSONB NOT NULL,
    checksum CHAR(64)
);
CREATE INDEX telemetry_batches_session_time
    ON telemetry_batches(session_id, received_at_ms DESC);

CREATE TABLE telemetry_samples (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES race_sessions(id) ON DELETE CASCADE,
    batch_id BIGINT REFERENCES telemetry_batches(id) ON DELETE SET NULL,
    entry_id BIGINT REFERENCES race_entries(id),
    driver_id BIGINT REFERENCES drivers(id),
    observed_at_ms BIGINT NOT NULL,
    checkpoint_count BIGINT NOT NULL DEFAULT 0 CHECK (checkpoint_count >= 0),
    x DOUBLE PRECISION,
    y DOUBLE PRECISION,
    z DOUBLE PRECISION,
    speed_mph DOUBLE PRECISION,
    in_pit BOOLEAN NOT NULL DEFAULT FALSE,
    raw_payload JSONB NOT NULL DEFAULT '{}'::jsonb
);
CREATE INDEX telemetry_samples_session_time
    ON telemetry_samples(session_id, observed_at_ms DESC);
CREATE INDEX telemetry_samples_entry_time
    ON telemetry_samples(entry_id, observed_at_ms DESC);

CREATE TABLE result_archives (
    result_id TEXT PRIMARY KEY,
    session_id UUID NOT NULL UNIQUE REFERENCES race_sessions(id) ON DELETE CASCADE,
    payload JSONB NOT NULL,
    sha256 CHAR(64) NOT NULL,
    committed_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE legacy_imports (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source_path TEXT NOT NULL,
    source_sha256 CHAR(64) NOT NULL,
    source_bytes BIGINT NOT NULL CHECK (source_bytes >= 0),
    source_kind TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('inventoried', 'validated', 'imported', 'rejected')),
    imported_at TIMESTAMPTZ,
    error TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    UNIQUE (source_path, source_sha256)
);
