"""Read-only inventory of legacy JSON persistence files for a future importer."""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path
from typing import Any


def _kind(relative: Path) -> str:
    name = relative.name.lower()
    parts = [part.lower() for part in relative.parts]
    if name == "state.json":
        return "state_snapshot"
    if name == "track.json" or "tracks" in parts:
        return "track_map"
    if "results" in parts and name.endswith(".tel.json"):
        return "result_telemetry"
    if "results" in parts and name.endswith(".json"):
        return "result_archive"
    return "other_json"


def _summary(kind: str, value: Any) -> dict[str, Any]:
    result: dict[str, Any] = {"root_type": type(value).__name__}
    if isinstance(value, dict):
        result["top_level_keys"] = sorted(str(key) for key in value)
        if kind == "state_snapshot":
            result["class_count"] = len(value.get("classes", [])) if isinstance(value.get("classes"), list) else 0
            result["entry_count"] = len(value.get("entries", [])) if isinstance(value.get("entries"), list) else 0
            session = value.get("session")
            result["session_status"] = session.get("status") if isinstance(session, dict) else None
        elif kind == "result_archive":
            result["result_id"] = value.get("id")
            result["mode"] = value.get("mode")
    elif isinstance(value, list):
        result["item_count"] = len(value)
    return result


def inventory_data_dir(data_dir: Path, max_file_bytes: int = 64 * 1024 * 1024) -> dict[str, Any]:
    root = data_dir.resolve(strict=True)
    if not root.is_dir():
        raise ValueError(f"data directory is not a directory: {root}")
    if max_file_bytes <= 0:
        raise ValueError("max_file_bytes must be positive")

    records: list[dict[str, Any]] = []
    for path in sorted(root.rglob("*.json")):
        if path.is_symlink() or not path.is_file():
            continue
        resolved = path.resolve(strict=True)
        if not resolved.is_relative_to(root):
            continue
        relative = path.relative_to(root)
        size = path.stat().st_size
        record: dict[str, Any] = {
            "path": relative.as_posix(),
            "kind": _kind(relative),
            "bytes": size,
        }
        if size > max_file_bytes:
            record["status"] = "skipped_too_large"
            records.append(record)
            continue

        digest = hashlib.sha256()
        try:
            with path.open("rb") as stream:
                chunks = []
                while chunk := stream.read(1024 * 1024):
                    digest.update(chunk)
                    chunks.append(chunk)
            raw = b"".join(chunks)
            record["sha256"] = digest.hexdigest()
            try:
                parsed = json.loads(raw)
            except (UnicodeDecodeError, json.JSONDecodeError) as error:
                record["status"] = "invalid_json"
                record["error"] = str(error)
            else:
                record["status"] = "valid"
                record.update(_summary(record["kind"], parsed))
        except OSError as error:
            record["status"] = "read_error"
            record["error"] = str(error)
        records.append(record)

    return {
        "format_version": 1,
        "root": str(root),
        "file_count": len(records),
        "valid_count": sum(record["status"] == "valid" for record in records),
        "invalid_count": sum(record["status"] in {"invalid_json", "read_error"} for record in records),
        "records": records,
        "read_only": True,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data-dir", type=Path, required=True)
    parser.add_argument("--max-file-bytes", type=int, default=64 * 1024 * 1024)
    args = parser.parse_args()
    try:
        report = inventory_data_dir(args.data_dir, args.max_file_bytes)
    except (OSError, ValueError) as error:
        print(f"inventory failed: {error}", file=sys.stderr)
        return 2
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 1 if report["invalid_count"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
