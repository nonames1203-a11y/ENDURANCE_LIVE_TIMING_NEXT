import http from "k6/http";
import { check, sleep } from "k6";

const BASE_URL = (__ENV.BASE_URL || "").replace(/\/+$/, "");
const VUS = Number.parseInt(__ENV.VUS || "200", 10);
const DURATION = __ENV.DURATION || "3h";
const DETAIL_FRACTION = Number(__ENV.DETAIL_FRACTION || "0.1");
const DRIVER_KEYS = (__ENV.DRIVER_KEYS || "").split(",").map((key) => key.trim()).filter(Boolean);
const STATS_VUS = Number.parseInt(__ENV.STATS_VUS || "0", 10);

if (!BASE_URL) {
  throw new Error("BASE_URL is required");
}
if (!Number.isInteger(VUS) || VUS < 1 || VUS > 2000) {
  throw new Error("VUS must be an integer between 1 and 2000");
}
if (!Number.isFinite(DETAIL_FRACTION) || DETAIL_FRACTION < 0 || DETAIL_FRACTION > 1) {
  throw new Error("DETAIL_FRACTION must be between 0 and 1");
}
if (!Number.isInteger(STATS_VUS) || STATS_VUS < 0 || STATS_VUS > 2000) {
  throw new Error("STATS_VUS must be an integer between 0 and 2000");
}

const scenarios = {
  live_spectators: {
    executor: "constant-vus",
    vus: VUS,
    duration: DURATION,
    gracefulStop: "15s",
    exec: "spectator",
  },
};
if (STATS_VUS > 0) {
  scenarios.stats_viewers = {
    executor: "constant-vus",
    vus: STATS_VUS,
    duration: DURATION,
    gracefulStop: "15s",
    exec: "statsViewer",
  };
}

export const options = {
  scenarios,
  thresholds: {
    http_req_failed: ["rate<0.01"],
    checks: ["rate>0.99"],
    "http_req_duration{endpoint:live}": ["p(95)<1500"],
    "http_req_duration{endpoint:pos}": ["p(95)<1000"],
    "http_req_duration{endpoint:sectors}": ["p(95)<1500"],
    "http_req_duration{endpoint:driver}": ["p(95)<1500"],
    "http_req_duration{endpoint:stats}": ["p(95)<2000"],
  },
};

function get(path, endpoint) {
  const response = http.get(BASE_URL + path, {
    headers: { Accept: "application/json" },
    tags: { endpoint },
  });
  check(response, {
    [endpoint + " returns HTTP 200"]: (r) => r.status === 200,
  });
  return response;
}

export function spectator() {
  const detailVus = Math.floor(VUS * DETAIL_FRACTION);
  const selected = DRIVER_KEYS.length > 0 && __VU <= detailVus;
  const driverKey = selected ? DRIVER_KEYS[(__VU - 1) % DRIVER_KEYS.length] : "";
  let trackRevision = -1;
  let nextLive = 0;
  let nextSectors = 0;
  let nextPositions = 0;
  let nextDriver = 0;

  sleep(Math.random() * 0.5);
  while (true) {
    const now = Date.now();
    if (now >= nextPositions) {
      const positions = get("/api/public/pos", "pos");
      if (positions.status === 200) {
        try {
          const payload = JSON.parse(positions.body);
          if (payload.rev !== trackRevision) {
            const track = get("/api/public/track", "track");
            if (track.status === 200) trackRevision = payload.rev;
          }
        } catch (_error) {
          // The endpoint status is already counted; malformed JSON remains visible in request metrics.
        }
      }
      nextPositions = Date.now() + 500;
    }
    if (now >= nextLive) {
      get("/api/public/live", "live");
      nextLive = Date.now() + 1000;
    }
    if (now >= nextSectors) {
      get("/api/public/sectors", "sectors");
      nextSectors = Date.now() + 1500;
    }
    if (selected && now >= nextDriver) {
      get("/api/public/driver?key=" + encodeURIComponent(driverKey), "driver");
      nextDriver = Date.now() + 1000;
    }
    sleep(0.25);
  }
}

export function statsViewer() {
  sleep(Math.random() * 5);
  while (true) {
    get("/api/public/stats", "stats");
    sleep(5);
  }
}
