# NMS Relay (`nms-relay`) Client API Contract

`nms-relay` (in `SokolySystems/sokoly-cloud`, PR #27 / #30 / #31) shares the same API domain as
`leidos-relay`. The reverse proxy routes **only** `/v1/nms/*` to `nms-relay`; `/healthz`,
`/v1/auth/challenge`, and `/v1/leidos/*` belong to `leidos-relay`.

Because nonces issued by one service cannot be consumed by the other, `FlightDeckKit` keeps
the two auth flows strictly separated (`BriefingSettingsStore.makeAuthorizer(for:)` for Leidos
vs. `BriefingSettingsStore.makeNmsAuthorizer(for:)` for NMS).

## 1. Health & Authentication

| Endpoint | Service | Response / Purpose | Client entry point |
| --- | --- | --- | --- |
| `GET /healthz` | `leidos-relay` | `leidosConfigured`, `leidosHost`, … | `LeidosBriefingClient.checkHealth` |
| `GET /v1/auth/challenge` | `leidos-relay` | — | `BriefingSettingsStore.makeAuthorizer(for:)` |
| `GET /v1/nms/healthz` | `nms-relay` | `status`, `service`, `version`, `nmsConfigured`, `authMode`, `activeNotamCount`, `lastSyncUtc`, `stale`, `lastUpstreamError` | `NmsNotamClient.checkHealth` |
| `GET /v1/nms/auth/challenge` | `nms-relay` | `{nonce, audience, purpose: "nms-notams", expiresInSecs}` | `BriefingSettingsStore.makeNmsAuthorizer(for:)` |

Client rules enforced by `AerocredRelayAuthorizer`:

1. Every NMS data request fetches its own fresh single-use nonce from `GET /v1/nms/auth/challenge`.
2. When `expectedPurpose` is `"nms-notams"`, `AerocredRelayAuthorizer` fails closed with
   `RelayAuthorizationError.purposeMismatch` if the challenge `purpose` does not match `"nms-notams"`.
3. Each outgoing request sends both:
   - `Authorization: Bearer <aerocred SD-JWT presentation bound to nonce and audience>`
   - `x-aerocred-nonce: <nonce>`
4. Server status & error mapping (`{ "error": { "code", "message" } }`):
   - `401 unauthorized`: cross-service or replayed nonce (`NmsClientError.unauthorized`).
   - `403 access_denied`: issuer not on allow-list (`NmsClientError.accessDenied`).
   - `400 bad_request`: invalid query/body (`NmsClientError.badRequest`).
   - `429 rate_limited`: per-holder rate exceeded; carries `Retry-After` (`NmsClientError.rateLimited`).
   - `503 notams_unavailable`: nothing has been loaded from FAA NMS yet (`Retry-After: 30`); **never treat as an empty NOTAM list or display "no NOTAMs"** (`NmsClientError.notamsUnavailable`).

## 2. Data Endpoints & Query / Body Contract

All endpoints accept `format=geojson` (`?format=geojson` query on GET, or `"format": "geojson"` in
the corridor JSON body; a circular geometry is GeoJSON `Point` with foreign member `"circle_m"`).

- `GET /v1/nms/notams/facility/{code}` (`keywords`, `includeUpcomingHours`, `includeExpired`, `format`) — `NmsNotamClient.fetchFacilityNotams` / `fetchFacilityGeoJson`
- `GET /v1/nms/notams/point` (`lat`, `lon`, `radiusNm`, `airspaceKeys`, `includeUpcomingHours`, `includeExpired`, `format`) — `NmsNotamClient.fetchPointNotams` / `fetchPointGeoJson`
- `GET /v1/nms/notams/bbox` (`minLon`, `minLat`, `maxLon`, `maxLat`, `categories`, `includeUpcomingHours`, `includeExpired`, `format`) — `NmsNotamClient.fetchBboxNotams` / `fetchBboxGeoJson`
- `POST /v1/nms/notams/corridor` (`CorridorBody` with `deny_unknown_fields`: `{ waypoints: [[lat, lon], ...], corridorHalfWidthNm, minAltFt?, maxAltFt?, windowStartUtc?, windowEndUtc?, format? }`) — `NmsNotamClient.fetchCorridorNotams` / `fetchCorridorGeoJson`

## 3. Envelope, Freshness Headers & Tombstones

JSON responses carry:

```json
{
  "as_of_utc": "2026-12-16T08:00:00Z",
  "stale": false,
  "cache_age_s": 12,
  "source": "faa_nms",
  "coverage": "complete",
  "upstream_status": "ok",
  "items": [ ... ],
  "tombstones": [
    { "notam": { "...cancelled: true..." }, "cancelled_at_utc": "...", "replaced_by": "..." }
  ]
}
```

The same freshness facts are emitted on both JSON and GeoJSON responses in headers:
`X-NMS-Stale`, `X-NMS-As-Of`, `X-NMS-Cache-Age`, `X-NMS-Upstream-Status`.

- `coverage`: `"complete"` once full cache / on-demand facility / area / layers succeeded, or `"partial"` (treat `"partial"` as "may be missing NOTAMs", not an error).
- `upstream_status`: `"ok"`, `"unconfigured"`, or reason (`"http_429"`, `"http_503"`, `"timeout"`, `"network"`). When `stale: true`, items are the last known NOTAMs.
- `tombstones`: clients holding NOTAMs must drop any held item whose `notam_id` appears in `tombstones` (`NmsNotamEnvelope.applyingTombstones(to:)`).

## 4. `item.world_notice` JSON Mirror Schema

Because `world-notices` types (`SurfaceClosureNotice`, `SuaActivationNotice`, `TfrNotice`) have
no `serde` derives yet, `item.world_notice` is an **externally tagged** JSON mirror tagged by
one of `"surface_closure"`, `"sua_activation"`, or `"tfr"` (`crates/nms-relay/src/notam/projection.rs`):

```json
{ "surface_closure": { "id": "EWR 12/045", "facility": "KEWR", "element": { "runway": "04L/22R" }, "status": "closed", "valid": { "from_unix_s": 1797393600, "until_unix_s": 1797458400 }, "cancelled": false } }
{ "sua_activation": { "id": "FDC 4/1234", "airspace": "WALKER LO MOA", "kind": "moa", "vertical": { "floor": "surface", "ceiling": { "flight_level": 180 } }, "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700003600 }, "cancelled": false } }
{ "tfr": { "id": "FDC 9/9001", "kind": "vip", "lateral": { "circle": { "latitude_deg": 40.6895, "longitude_deg": -74.1745, "radius_m": 5556.0 } }, "vertical": { "floor": "surface", "ceiling": { "geometric_msl": 914.4 } }, "valid": { "from_unix_s": 1700000000, "until_unix_s": 1700010800 }, "cancelled": false } }
```

- `world_notice.id` drops the leading `"!"` of `notam_id` because `NoticeId::parse` rejects `'!'`.
- `valid` carries `{ "from_unix_s": <i64>, "until_unix_s": <i64> }` (`DecimalYear::from_unix_seconds`).
- `vertical` altitudes are `"surface"`, `{"geometric_msl": <m>}`, or `{"flight_level": <u16>}`.
- `lateral` is `{"circle": {"latitude_deg", "longitude_deg", "radius_m"}}` or `{"polygon": {"vertices": [[lat, lon], ...]}}`.
- `item.affected_airspace_key` uses canonical `AirspaceKey` form (`"WALKER LO MOA"`, `"R-4006"`), while `?airspaceKeys=...` also accepts `"MOA_WALKER_LO"`.
