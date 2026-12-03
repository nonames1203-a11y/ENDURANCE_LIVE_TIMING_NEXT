# Foundation limits and safe operating mode

The new repository is not a production replacement yet.

- Rust `/healthz` and `/api/v1/meta` are foundation endpoints only.
- `POST /api/v1/telemetry` deliberately returns 501 after authentication. No race state is accepted or persisted by the new service.
- PostgreSQL schema migration 0001 is a reviewed draft. CI does not connect to or apply it.
- Python track validation and legacy inventory are read-only tools.
- The frontend is only a Vite/React/TypeScript shell, built for the current Chrome 100 CEF target.
- The Dockerfile is build-only. No image has been deployed.
- No live FiveM bridge has been pointed at the Rust API.
- No production data, secrets, storage buckets, DNS, Cloudflare settings or Deplexo resources have been changed.

Production readiness requires golden API fixtures, deterministic race-engine parity, importer reconciliation, backup/restore drills, FiveM staging, CEF profiling, and realistic 200-spectator load tests.
