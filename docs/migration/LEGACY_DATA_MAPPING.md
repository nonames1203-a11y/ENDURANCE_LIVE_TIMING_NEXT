# Legacy JSON to PostgreSQL mapping

Status: schema and read-only inventory foundation. No importer writes to PostgreSQL yet.

## Source files

| Legacy source | Target | Notes |
| --- | --- | --- |
| `state.json` | `race_sessions`, `race_classes`, `race_entries`, `drivers`, `entry_drivers`, `session_config_snapshots`, `penalties`, `incidents`, `race_control_events` | Preserve the entire original object in the snapshot until every normalized field is compared. |
| `track.json` and `tracks/*.json` | `track_maps` | Preserve points, pit lane, start-line orientation, widths, turns, circuit slug, closed/locked state and original checksum. |
| `results/*.json` | `result_archives`, `lap_times`, `driver_stints`, `race_control_events`, `penalties`, `incidents` | Keep raw result payload and SHA-256. Do not infer missing values. |
| `results/*.tel.json` | `telemetry_batches` / later telemetry retention store | High-volume samples require batching, retention and load benchmarks before normalized expansion. |
| Audit, backup manifests and runtime files | Separate audit/backup migration stages | Never import credentials or encrypted backup blobs as application records. |

## Invariants

- Epoch timestamps stay in milliseconds; all speeds in domain/API contracts stay in mph; FiveM positions remain GTA world coordinates.
- The official lap source remains game lap API. Checkpoint-derived timing remains a separate source for ordering, gaps, sectors and delta. Never silently substitute one for the other.
- Endurance car progress aggregates driver checkpoint counters; a driver swap must not reset the car's progress.
- Driver identity is scoped to a session and game name; display roster names remain distinct from account names.
- A running session cannot be resumed after restart unless all required runtime state is proven durable. Interrupted sessions remain interrupted.
- Preserve JSON source files and checksums until row counts, key fields, totals, lap times, stints, flags, RCM and result payloads reconcile.

## Inventory command

The Python tool is read-only. It hashes and parses JSON files under a copied legacy `DATA_DIR`, reports classifications and structural counts, and never modifies source files:

```powershell
python -m pip install -e "./simulator[dev]"
endurance-legacy-inventory --data-dir "C:\path\to\copied-data"
```

The inventory intentionally skips oversized files and reports malformed JSON. It is not a restore tool and does not connect to a database.

## PostgreSQL migration 0001

`migrations/0001_core_schema.sql` defines the first relational model. Apply it only to a new isolated staging database after review. It is not executed by CI and must not be pointed at production as part of this phase. Partitioning, telemetry retention and SQLx integration are deferred until load characteristics are measured.
