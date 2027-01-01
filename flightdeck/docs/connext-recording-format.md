# Connext flight recording version 2

Staging builds record locally when a panel connects and raw capture is enabled
(default on). Use **Receivers → Next session → Share flight**
to share one directory. Raw wire records include positions and identities.
The app excludes recordings from backups and does not upload them.

## Flight directory

`Documents/connext-flights/20260101T120000000Z/` illustrates the UTC naming
pattern `yyyyMMddTHHmmssSSSZ` with literal T and Z. A numeric suffix such as
`-1` resolves collisions. A reconnect within 30 minutes resumes the same flight
in the running app. During that interval sensors and annotations can continue.
After 30 minutes disconnected the writer closes, including when it next wakes
from suspension. A subsequent connection starts a new flight.

Each directory has `manifest.json` and `part-001.tsv`, `part-002.tsv`, etc.
Read parts in manifest order, starting at one. Rotation happens **before** a
whole line would exceed 16 MiB (16,777,216 bytes). The 256 MiB budget includes
older flight directories, deleted oldest first, and reserves at least 8 KiB for
atomic manifest updates. The active flight is never evicted. Only exhausting
the total size budget stops capture for the rest of this flight. The Receivers
warning retains the first cause of loss and shows the most recent pause or
recovery, including the duration on recovery.

The manifest is UTF-8 JSON. This example describes the exact seven lines below,
including the final LF.

```json
{
  "version": 2,
  "appBuild": "42",
  "start": "2026-01-01T12:00:00.000Z",
  "end": "2026-01-01T12:00:01.000Z",
  "panelSoftware": ["2.91", "6.73"],
  "parts": [
    {"name": "part-001.tsv", "rows": 7, "sha256": "fb1d2c3cbeef616aac455d3431b5a1e0a2a4083b6eaa462b7a430d0f27a5ba49"}
  ]
}
```

- `version` is an integer. `appBuild` is the bundle build string or `unknown`.
- `start` and `end` are UTC at flight start and at the last saved row. UTC uses
  ISO 8601 with three fractional digits and Z. Clock corrections can move UTC
  backwards. Use elapsed milliseconds for ordering and durations.
- `panelSoftware` is a sorted array of distinct version strings from panel
  firmware and connected-box software, empty if unavailable. It carries no
  identifiers. The manifest has no tail, serial or address fields.
- `parts` is an ordered array. Each entry has the basename, number of complete
  lines (including clocks and markers), and lowercase hexadecimal SHA-256 of
  the exact bytes on disk. No line-ending conversion or whitespace trimming.

## Rows

UTF-8, no BOM or header. Each data line contains an unsigned decimal elapsed
millisecond count, a stream name and a payload separated by two literal TABs,
then LF. Elapsed time starts at zero and uses the same monotonic clock across
all parts. Preserve file order for ties. Markers are the only exception.

```tsv
0	clock	2026-01-01T12:00:00.000Z
0	app_state	{"altitude_class":"unknown","app":"foreground","attitude_source":"unknown","flight_phase":"unknown","guidance":"none","position_source":"unknown","route_cause":"initial","route_revision":0,"screen_locked":false}
20	device_to_controller	010c000c0022000000004843
35	controller_to_device	010d0002000000000102500010
100	device_pressure	1013.250
200	device_gps	0.0,0.0,100.0,5.0,30.0,90.0,24.0
# MARKER	1000	2026-01-01T12:00:01.000Z	STEP_END	obs-vor value=090
```

| Stream | Payload |
|---|---|
| `clock` | UTC sampled with elapsed time at each part start and every 60 seconds while running. Use the next sample after a suspension. |
| `device_to_controller` | One inbound Connext inner record in lowercase hex, including the full header. |
| `controller_to_device` | One outbound inner record in the same encoding. A multi-record write produces multiple rows. |
| `device_pressure` | Raw device hPa with a decimal point and exactly three fractional digits. Cabin only, independent of GPS. |
| `device_gps` | Seven comma-separated decimal values in order. Latitude and longitude in signed degrees, MSL metres, vertical accuracy in metres, speed in knots, true track in degrees, age in milliseconds at delivery. Preserve empty fields for missing values. |
| `app_state` | Full compact JSON snapshot on initial capture, changes and recovery. Carry it across ordinary part boundaries. |
| `gap` | Compact JSON with the first cause of an interruption, start time and count of dropped data rows. |

### Interruptions

A full queue drops only submissions that do not fit. Recording resumes as
soon as the writer catches up. Disk space below 500,000,000 free bytes or
a write error pauses recording. The writer retries every 60 seconds while
the flight remains open. Each successful disk retry begins a new part with
a clock row. Previously checkpointed parts retain their counts and hashes.

A successful recovery emits one `gap` followed immediately by a full
`app_state` at the same elapsed time, before any further data. For example,
the following two rows report a 60-second interruption.

```tsv
72000	gap	{"reason":"low_disk","from_ms":12000,"dropped":24}
72000	app_state	{"altitude_class":"unknown","app":"foreground","attitude_source":"unknown","flight_phase":"unknown","guidance":"none","position_source":"unknown","route_cause":"initial","route_revision":0,"screen_locked":false}
```

- `reason` is one of `backlog`, `write_error` or `low_disk`. Failed retries
  extend the same interruption and preserve its first cause.
- `from_ms` is an unsigned integer on the flight clock. It marks the first
  lost row, or the pause time if the fault occurred between rows. Subtract it
  from the gap row time for duration in milliseconds.
- `dropped` is an unsigned count of lost submissions for wire, sensor, marker
  and changed state rows, including uncommitted rows discarded after a failed
  write. Generated clocks, recovery rows and rolling diagnostics do not count.

Treat the interval as missing data. Resume evaluation with the new snapshot.
If the flight ends during a pause there is no recovery row. The manifest
describes the last saved prefix.

### Wire privacy and replay

Keep the original record kinds including fragments. Service 0x00 sources
0x01–0x04 retain their headers and lengths with all body bytes zeroed.
For 0x1008 only, each recorded fragment has total length 10 and its body is
replaced by the original body length as a little-endian unsigned 16-bit integer.
For example, a four-byte body becomes `010a000c081000000400`. Never decode that
replacement as paired devices. See [framing](connext-panel-protocol.md).
Replay only inbound wire rows. Skip comments and other streams before decoding
hex, just as `parse_capture_tsv` does.

### App state

The following nine fields are required. JSON object order is immaterial.

| Field | Type and values |
|---|---|
| `altitude_class` | String. `baro_indicated`, `pressure`, `geometric_msl`, `local_relative` or `unknown` for the tape. |
| `guidance` | String. `none`, `leg`, `direct_to` or `obs`. |
| `route_revision` | Unsigned integer revision of the active app route. |
| `route_cause` | String. `initial`, `local`, `panel_auto` or `panel_manual` for the last revision. |
| `flight_phase` | String. `on_ground`, `airborne` or `unknown`. |
| `attitude_source`, `position_source` | Strings from fusion status, or `unknown`. Treat unrecognised labels as opaque. |
| `app` | String. `foreground` or `background`. |
| `screen_locked` | Boolean. iOS protected-data unavailability is the lock indicator. Other platforms default to false. |

An app state row is a complete snapshot. Six additional fields are optional
and remain private to the original flight. The redacted export omits them.

| Field | Type and values |
|---|---|
| `baro_setting_hpa` | Number. Pilot selection in hPa, preserving inHg precision. |
| `altitude_source` | String. `panel`, `device` or `gps` for the tape. No device height is copied into panel fields. |
| `gps_supports_panel` | Boolean. GPS movement supports the installed static system during a pressure discrepancy. For review only. |
| `baro_standard` | Boolean. True only for an explicit STD selection. |
| `cabin_behaviour` | String. `Unknown`, `Outside` or `Pressurized`. |
| `cabin_finding` | String. `Clear`, `Vent`, `OldSetting`, `StaticBlocked` or `CabinLeak`. These are observations for review only. |

An absent dial pair means no recorded selection. Automatic STD and a suggested
METAR leave both fields absent. The selection survives a loss of panel pressure,
clears on confirmed landing and starts empty at launch. The tape class describes
the reference even when the value is blank. With a pilot selection, a device
observation no older than 2.5 seconds may immediately replace absent panel
pressure. A suspect cabin forces an immediate GPS fallback. Without a usable
replacement, loss of previously indicated pressure blanks the tape until
4 seconds after the last sample, then the reference becomes GPS MSL. An absent finding means there was no current comparison.
Replay uses the live [directional cabin check](connext-panel-protocol.md)
on the recorded raw sensor streams. Pairs up to 1.5 seconds apart can reject
device pressure. Learning, recovery and diagnostic exposure require samples
within 500 ms and gaps no longer than 2.2 seconds. A GPS handoff breaks the
change history and retains isolation. Recovery needs a fresh 1,500 ft GPS
climb with at least 85% pressure response and no new isolation. A pressure
rise exceeding GPS rise by more than 120 ft in one step restarts the climb
so sudden equalization cannot count as following. Repeated settings do not
restart the comparison. A landing uses the last local selection before the
ground transition and requires agreement with archived QNH within 0.5 hPa.

### Markers and recovery

A marker has five TAB-separated columns. The literal `# MARKER` precedes
elapsed milliseconds, UTC, label and detail. Preserve an empty final field.
Tabs, CR and LF in user text become spaces. Guided steps use `STEP_START`
with the step ID and `STEP_END` with the ID followed by ` value=` and the
entered text. Split at the first delimiter only. The [catalogue](../flight-tests/catalog.toml)
supplies the marker ID and input for each ramp row. The two OBS markers
`obs-vor` and legacy `obs-fix` feed one question. Both `hold-course` and
`hold-left` take an inbound course. The latter also records a left turn.
`hold-nm` takes the leg length and `hold-altitude` takes feet. A constraint
stores both readings separated by `->`. Notes use `NOTE`. A sweep starts
with `PROBE_SWEEP_START` and ends with `PROBE_SWEEP_END` or `PROBE_STOPPED`.
Only a completed sweep counts as read. A gap breaks a guided comparison,
but cannot establish that polling stopped.

Flight labels are `takeoff`, `landing`, `turn_start`, `turn_end`, `climb`,
`descent` and `level_off`. For these markers subtract the integer in
`delay_ms=N` from the marker time (floor at zero) for the event time. A turn
can only be identified once the track change reaches 30°. Vertical markers
use a 500 ft change. Never reorder wire records around a delayed annotation.

A serial writer synchronizes pending rows on a one-second timer, background,
disconnect, termination and rotation. The active manifest is an atomic
checkpoint. A crash or live share may leave extra bytes or an additional part.
Report any hash or count mismatch. For recovery, scan numbered parts, keep
complete LF-terminated rows, and discard any torn final line. Never invent a
missing payload. A recovered prefix is not a verified whole recording.

### Postflight analysis

A writer that can checkpoint an interruption adds an optional `openGap` object to
the manifest. It uses the gap row fields `reason`, `from_ms` and `dropped` as of the
checkpoint. The first successful recovery checkpoint removes it. An open gap,
a gap without its recovery state, or an integrity failure marks a flight cut.
Older writers and failures preventing even a manifest update can leave only a
saved prefix, indistinguishable from a normal stop. A live report checks the
synchronized row counts and hashes in one manifest snapshot. Offline analysis
checks the entire directory, including any bytes beyond that prefix.

See [Mac replay](../flight-tests/replay.md) for analysis, redaction
and the optional offline reference files.
