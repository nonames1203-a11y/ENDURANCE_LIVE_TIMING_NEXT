import json
from pathlib import Path

from endurance_sim.inventory import inventory_data_dir


def test_inventory_classifies_legacy_state_track_and_result_files(tmp_path: Path):
    (tmp_path / "results").mkdir()
    (tmp_path / "state.json").write_text(
        json.dumps({"session": {"status": "interrupted"}, "classes": [1], "entries": [1, 2]}),
        encoding="utf-8",
    )
    (tmp_path / "track.json").write_text(json.dumps({"points": [[1, 2], [3, 4]]}), encoding="utf-8")
    (tmp_path / "results" / "r-1.json").write_text(
        json.dumps({"id": "r-1", "mode": "race"}), encoding="utf-8"
    )
    (tmp_path / "results" / "r-1.tel.json").write_text(json.dumps({"driver": []}), encoding="utf-8")

    report = inventory_data_dir(tmp_path)
    assert report["read_only"] is True
    assert report["file_count"] == 4
    records = {record["path"]: record for record in report["records"]}
    assert records["state.json"]["kind"] == "state_snapshot"
    assert records["state.json"]["session_status"] == "interrupted"
    assert records["state.json"]["entry_count"] == 2
    assert records["track.json"]["kind"] == "track_map"
    assert records["results/r-1.json"]["kind"] == "result_archive"
    assert records["results/r-1.tel.json"]["kind"] == "result_telemetry"
    assert all(len(record["sha256"]) == 64 for record in records.values())


def test_inventory_marks_invalid_json_without_modifying_it(tmp_path: Path):
    source = tmp_path / "state.json"
    source.write_text("{broken", encoding="utf-8")
    before = source.read_bytes()

    report = inventory_data_dir(tmp_path)
    assert report["invalid_count"] == 1
    assert report["records"][0]["status"] == "invalid_json"
    assert source.read_bytes() == before


def test_inventory_skips_files_over_size_limit(tmp_path: Path):
    (tmp_path / "large.json").write_text('{"payload":"long"}', encoding="utf-8")
    report = inventory_data_dir(tmp_path, max_file_bytes=4)
    assert report["records"][0]["status"] == "skipped_too_large"
    assert "sha256" not in report["records"][0]


def test_inventory_rejects_non_positive_size_limit(tmp_path: Path):
    try:
        inventory_data_dir(tmp_path, max_file_bytes=0)
    except ValueError as error:
        assert "positive" in str(error)
    else:
        raise AssertionError("expected ValueError")
