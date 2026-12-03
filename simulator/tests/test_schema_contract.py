from pathlib import Path


def test_initial_schema_is_additive_and_preserves_legacy_units():
    schema = Path(__file__).resolve().parents[2] / "migrations" / "0001_core_schema.sql"
    sql = schema.read_text(encoding="utf-8").lower()
    assert "create table race_sessions" in sql
    assert "create table race_entries" in sql
    assert "create table driver_stints" in sql
    assert "create table lap_times" in sql
    assert "create table telemetry_batches" in sql
    assert "create table legacy_imports" in sql
    assert "started_at_ms bigint" in sql
    assert "observed_at_ms bigint" in sql
    assert "speed_mph double precision" in sql
    assert "drop table" not in sql
    assert "truncate " not in sql
