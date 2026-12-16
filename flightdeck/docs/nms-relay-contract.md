# NMS Relay (`nms-relay`) Client API Contract

`nms-relay` (in `SokolySystems/sokoly-cloud`) shares the same API domain as `leidos-relay`.
The reverse proxy routes **only** `/v1/nms/*` to `nms-relay`; `/healthz`, `/v1/auth/challenge`,
and `/v1/leidos/*` belong to `leidos-relay`.

Because nonces issued by one service cannot be consumed by the other, `FlightDeckKit` keeps
the two auth flows strictly separated (`BriefingSettingsStore.makeAuthorizer(for:)` for Leidos
vs. `BriefingSettingsStore.makeNmsAuthorizer(for:)` for NMS).

## 1. Health & Authentication

| Endpoint | Service | Challenge `purpose` | Client entry point |
| --- | --- | --- | --- |
| `GET /healthz` | `leidos-relay` | — | `LeidosBriefingClient.checkHealth` |
| `GET /v1/auth/challenge` | `leidos-relay` | — | `BriefingSettingsStore.makeAuthorizer(for:)` |
| `GET /v1/nms/healthz` | `nms-relay` | — | `NmsNotamClient.checkHealth` |
| `GET /v1/nms/auth/challenge` | `nms-relay` | `"nms-notams"` | `BriefingSettingsStore.makeNmsAuthorizer(for:)` |

Challenge response from `GET /v1/nms/auth/challenge`:

```json
{
  "nonce": "...",
  "audience": "https://api.sokoly.systems",
  "purpose": "nms-notams",
  "expiresInSecs": 60
}
```

Client rules enforced by `AerocredRelayAuthorizer`:

1. Every NMS data request fetches its own fresh single-use nonce from `GET /v1/nms/auth/challenge`.
2. When `expectedPurpose` is `"nms-notams"`, `AerocredRelayAuthorizer` fails closed with
   `RelayAuthorizationError.purposeMismatch` if the challenge `purpose` does not match `"nms-notams"`.
3. Each outgoing request sends both:
   - `Authorization: Bearer <aerocred SD-JWT presentation bound to nonce and audience>`
   - `x-aerocred-nonce: <nonce>`
4. A nonce issued by `leidos-relay` (`/v1/auth/challenge`) is rejected by `nms-relay` with `401`, and vice versa.

## 2. Data Endpoints

All four data endpoints require fresh per-request `nms-relay` authorization:

- `GET /v1/nms/notams/facility/{code}` — `NmsNotamClient.fetchFacilityNotams`
- `GET /v1/nms/notams/point` — `NmsNotamClient.fetchPointNotams`
- `GET /v1/nms/notams/bbox` — `NmsNotamClient.fetchBboxNotams`
- `POST /v1/nms/notams/corridor` — `NmsNotamClient.fetchCorridorNotams`

Leidos briefing endpoints, `GET /healthz`, and `GET /v1/auth/challenge` remain unchanged.

## 3. Provisional `item.world_notice` JSON Mirror Schema

> **Provisional note:** Until the upstream `nms-relay` PR lands and `world-notices` grows native `serde` support, treat the JSON mirror shape below as provisional.

Because `world-notices` types (`SurfaceClosureNotice`, `SuaActivationNotice`, `TfrNotice`) have no `serde` derives:

- `item.world_notice` mirrors those three types using string keys validated with `FacilityKey::parse`, `RunwayKey::parse`, `AirspaceKey::parse`, and `NoticeId::parse` (implemented in `flightdeck_map::airspace::nms_mirror`).
- `world_notice.id` drops the leading `"!"` of `notam_id` because `NoticeId::parse` rejects `'!'`.
- `valid` carries `{ "from_unix_s": <i64>, "until_unix_s": <i64> }`, mapped to `world_core::ValidityWindow` via `DecimalYear::from_unix_seconds`.
- `item.affected_airspace_key` uses the canonical `AirspaceKey` form (for example `"WALKER LO MOA"`, `"R-4006"`).
- The `airspaceKeys` query parameter also accepts Flightbag-style underscored keys such as `"MOA_WALKER_LO"`.
