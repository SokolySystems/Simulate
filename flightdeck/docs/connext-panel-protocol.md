# Garmin Connext panel protocol notes

**Measured** on 2026-12-29 in two ramp tests and a read-only probe of 36 channels
on Flight Stream 210 2.91, GTN 650 6.73 and GTX 345 3.41. Earlier captures also
covered GPS 175 3.22 (July 2026). These findings describe the tested configurations.
**Calculated** values derive from the measured bodies or reference models.
[Open questions](#open-questions) is the checklist for further testing.

Channel IDs below combine `(svc << 8) | src`. The default subtype is `0x0000`.
Lengths refer to bodies unless explicitly given as record lengths. The
[fixtures](../crates/flightdeck-link/fixtures/connext/) reconstruct complete
records from decoded bodies. Their comments identify synthetic timing and bytes.

## 1. Record Framing & Reassembly (`flightdeck-link/src/connext/framing.rs`)

- Every record starts with `0x01`, `total_len: u16-LE` and `kind: u8`.
  Data records add `src: u8`, `svc: u8` and `sub: u16-LE` before the body.
- The kind determines the header length, included in `total_len`.
  - `0x02` = Control (4-byte header)
  - `0x04` = First fragment of a multi-record message (8-byte header)
  - `0x00` = Middle continuation fragment (8-byte header)
  - `0x08` = Final continuation fragment (8-byte header)
  - `0x0c` = Complete single record (`0x04 | 0x08`, 8-byte header)
- `total_len` must be validated (`req_header <= total_len <= 4_096`) to prevent stray `0x01`
  bytes inside binary traffic/weather bodies from stalling the stream decoder.
- Flight Stream 210 emits `0x04` + `0x08` continuation records every second for `svc 0x30`
  traffic (`src=0x02`) and FIS-B uplinks (`src=0x10`), with complete slots/frames straddling
  fragment boundaries.

### Repeated greeting

**Unproven restart heuristic.** We do not know whether a healthy panel
repeats its greeting. On an authenticated link, ignore a greeting unless
at least 3 s elapsed between the preceding inbound record and the first
byte of this greeting. After that silence, start a new handshake and
discard pending polls and previous omission counts. Confirm this rule
against a panel restart and an uninterrupted session.

### Capability list

**Measured.** The FS 210 advertised 56 entries. At the time of measurement the app handled 20
channels including session traffic. The other 36 formed the original probe list. An advertisement alone does not establish a payload
format or permission to subscribe.

| Subtype | Baseline IDs | Additional IDs |
|---|---|---|
| `0x0000` | `0x0000`, `0x0002`, `0x0004`, `0x1000`, `0x1003`, `0x1009`, `0x2000`, `0x2002`, `0x2004`, `0x2010`, `0x2100`, `0x2110`, `0x2200`, `0x2202`, `0x3002`, `0x3010` | `0x1006–0x1008`, `0x100A`, `0x1010–0x1019`, `0x2001`, `0x2003`, `0x2005`, `0x2101`, `0x2201`, `0x2203`, `0x3000` |
| `0x1000` | `0x5000`, `0x5002`, `0x5010`, `0x5020` | `0x5004` |
| `0x2000` | None | `0x0000`, `0x0010`, `0x0011`, `0x0020` through `0x00B0` in steps of `0x10`, `0x00B1` |

**Measured.** None of the 14 `sub=0x2000` entries answered. **Never subscribe
to `0x1010–0x1019`, even in a probe.** These are throughput tests (1 KB to 1 MB).
`0x1008` is private. Never log or retain its body.

**Repository framing.** `connext.rs` recognizes CAPS on `0x0000/0x0000`.
`connext/auth.rs` (`encode_capability_record`) writes repeated
`[u16-LE id, u16-LE subtype]` pairs without a count. The FS 210 fixture has
224 body bytes. The virtual panel's separate 55-entry list describes a different set.

## 2. Flight Plan Service (`svc=0x50, sub=0x1000`)

### Full route and offsets

- **Measured.** The GTN displayed VNAV constraints at `KJFK` (2,000 ft),
  `KISP` (2,500 ft) and `KHWV -3` (2,500 ft). The full route on `src=0x02`
  contained only identifiers and coordinates.

  ```text
  FPN/RP:F:N40,N40340W074588:F:SBJ,N40350W074445:F:KJFK,N40384W073467:F:KISP,N40478W073060:F:KHWV,N40489W072559:F:KHWV,N40493W072520
  ```

  The tested `FPN/RI` and `FPN/RP` routes omitted cruise altitude and per-fix VNAV
  constraints. A hold has its own altitude field.
  No auxiliary `svc=0x50` or unknown service record appeared when editing those constraints.
- **Measured offset.** For `KHWV -3` (3.0 NM before `KHWV`), the GTN 650
  repeated the **base identifier** with the
  offset coordinates (`:F:KHWV,N40489W072559:F:KHWV,N40493W072520`).
  - Because `Nddmmm` precision is `±0.05 NM` (~93 m), `FlightDeckController` snaps panel
    waypoints onto database fixes/airports only within **1,000 m (~0.54 NM)**,
    so ≥1 NM offsets keep their exact coordinates and are labeled `KHWV -3` / `KHWV +3`.
  - When re-sent via `FPN/RI`, labels containing whitespace (like `KHWV -3`) are encoded
    safely as bare GFP coordinates (`:F:N40489W072559`).

### Direct-To and OBS (`src=0x10`)

**Measured.** Both use `:ON:<origin>..<fix>,<fix coordinate>` without `:OF:`.
The separator alone cannot distinguish them. A normal Direct-To starts at the
aircraft. The first example goes to N51 and the last to a user coordinate.

```text
FPN/RP:ON:N40347W074442..N51,N40350W074442
FPN/RP:ON:N40347W074442..SBJ,N40350W074445
FPN/RP:ON:N40347W074442..N40404W073308
```

**Measured and calculated OBS examples.** Bodies and recorded dial settings
come from the ramp. The last column uses the fix coordinates in each body.

| Body | Dialed (°M) | Calculated (°M) |
|---|---|---|
| `FPN/RP:ON:N32187W073218..N51,N40350W074442` | not recorded | 004.0 |
| `FPN/RP:ON:N33549W081012..N51,N40350W074442` | 051 | 051.0 |
| `FPN/RP:ON:N33067W079222..N51,N40350W074442` | 040 | 040.0 |
| `FPN/RP:ON:N39142W064028..SBJ,N40350W074445` | not recorded | 287.9 |

**Calculated.** Each OBS origin lies 500.0 NM back along the course on WGS-84
(to 0.1 NM). A sphere gives 498.8–501.0 NM. Compute the inbound course **at
the fix** using the initial geodesic bearing from the fix to the origin.
Normalize both angles to [0°, 360°).

```text
true     = bearing(fix → origin) + 180°
magnetic = true − variation_east
```

The calculation uses the east-positive RMC variation, 12.1° W = −12.1°.
Do not use the initial bearing at the origin. It misses by about 3.8° in
the 051° example.

**Decoder.** A bare ON origin 500.0 ± 0.3 NM from the fix is an OBS
encoding unless a current aircraft position is within 5 NM of that origin.
The synthetic point is discarded during classification. The course and
CDI use the fix as their reference. OBS alone inhibits approach overlays.

### Committed hold (`src=0x02`)

**Measured.** The one committed hold returned only after a route poll.
`0x5004/0x1000` mirrored the full route on `0x5002/0x1000`.

```text
FPN/RP:F:N51,N40350W074442:H:N51,000,AA0000,000,R,000,0244,10,0:F:SBJ,N40350W074445:F:JFK,N40380W073463
```

**Provisional reading** of the nine comma-separated fields following `:H:`

| Position | Measured | Reading |
|---|---|---|
| 1 | `N51` | Holding fix |
| 2, 4, 6 | `000` each | Uninterpreted |
| 3 | `AA0000` | Altitude, `0000` means none |
| 5 | `R` | Right turn (`L` presumed left) |
| 7 | `0244` | Inbound course 244° |
| 8 | `10` | Leg length in tenths, here 1.0 |
| 9 | `0` | Minutes (`1` presumed NM) |

**Measured.** While the hold was active, `src=0x10` briefly sent bare `FPN/RP`,
then `:ON:<pos>..N51`. Neither update alone establishes that the hold was deleted.

**Read-only display policy.** No capture demonstrates acceptance of
`:H:` in an `FPN/RI` write. Never add a received hold to a send. A route
send may replace the hold. The display keeps it through sends and local
merges until two separate route polls receive complete replies without it.
A fresh positive report restarts that count. Bare `FPN/RP` on source 02
is a complete empty reply. Recognized GFP extensions do not invalidate a
route. Fragments, damaged routes, unsolicited duplicates and disconnects
do not supply additional answers. The regular poll pair runs every 5 s.
Each active change replaces the pending 0x5002 requests with one series
at 0.3, 1 and 3 s.

For a matching fix, interpret only right turns with `AA0000`, fields
2, 4 and 6 all `000`, and unit `0`. Field 7 must be four digits from
`0000` through `0360`. Field 8 is 1–99 tenths of a minute, so `15`
means 1.5 min. Other patterns show `Hold at <fix>, see panel`.

**Unknown reference.** Show the panel number, e.g. `244° inbound`.
For entry, test both the wire value as true and the wire value plus
east-positive variation as true. Include both suggestions if they differ,
including the 5° sector margins. Without variation withhold entry. Draw an
approximate track at the wire angle only when the two readings are within
3° and speed and position are current. For greater or unknown separation
show `HOLD <fix> · see panel for course` without a track.

A hold never overrides approach selection. Pause only at the holding fix,
using the current panel leg or Direct-To target first, then the active
EFB waypoint if there is no current target. Disconnect releases the pause.
At 15 s without confirmation the corresponding OBS or hold remains visible
in grey with its age and no longer pauses sequencing.

### Other measured flight-plan exchanges

- **Loaded approaches.** Loading RNAV 04 at `N51` produced this `src=0x02` body.

  ```text
  FPN/RP:F:N40,N40340W074588:F:SBJ,N40350W074445:F:N40404W073308:AA:N51:AP:R04
  ```

  `:AA:<IDENT>` arrives without coordinates (resolved against the nav DB) and `:AP:R04`
  sets `approach_tag`. While no leg is active, `src=0x10` emits bare `FPN/RP`.
- **Empty route.**
  Clearing the active flight plan on GTN 650 broadcasts bare `FPN/RP` on both `src=0x02`
  and `src=0x10`. With auto-sync enabled, `FlightDeckController` clears the iPad route
  when a previously synced full route becomes bare `FPN/RP` on `src=0x02`, while
  preserving a pre-planned iPad route on initial connect to an already-empty panel.
- **Custom coordinate round-trip.**
  Outbound `FPN/RI:...:F:N40404W073308` round-tripped verbatim through GTN 650 `FPN/RP`.
- **Proactive capability negotiation.** ForeFlight sends `FPL_CAPABILITY_BODY`
  (`src=0x00, svc=0x50, sub=0x1000`, `2f 91 01 00 00 10 03`) immediately after the
  post-registration control ack, before waiting for the panel's `svc=0x50, src=0x00`.

## 3. Pressure altitude and QNH (`svc=0x22`)

**Measured.** `0x2200` carries standard pressure altitude (PA) in feet at
29.92 inHg, a 4-byte `f32-LE` at about 4.5–5 Hz. It did not respond to the
baro knob. `0x2201`, `0x2202` and `0x2203` returned empty bodies (`len=0`).
The registered `0x2202` sent one empty record on connect. This panel supplied
neither a QNH setting nor an indicated altitude.

| Setting or test | PA (ft) | Samples |
|---|---|---|
| 29.92 inHg | 156.9–158.1 | 278 |
| 30.12 inHg | 155.4–157.0 | 283 |
| Knob changes over 377 s | 251.85–252.88, maximum adjacent step 0.318 | 1,701 |

**Calculated.** To estimate baro altitude from PA and a pilot-entered or
local METAR setting, use the standard atmosphere. Convert QNH from inHg
to hPa first (`1 inHg ≈ 33.86389 hPa`). Both altitudes are in feet.

```text
PA(p) = 145366.45 × (1 − (p / 1013.25)^0.190284)    (p in hPa)
baro altitude = PA − PA(QNH)
```

At PA 3,000 ft and 30.12 inHg, the result is **3,183 ft**. The shortcut
`PA + (QNH_inHg − 29.92) × 1000` reads 33 ft low at 29.42 and 42 ft high
at 30.42 inHg.

Keep `ownship.altitude_msl_m` (GGA GPS MSL) and `ownship.pressure_altitude_ft`
(panel PA) distinct in display and logs. Device `CMAltimeter` senses cabin
pressure, which can differ substantially from outside pressure in a pressurized
aircraft. With an explicit local setting or STD and no fresh panel pressure,
the display may use fresh device pressure. The tape names its source. A
pressurized or suspect cabin disqualifies the device until it tracks another
full learning climb or the flight ends. This display choice never populates
aircraft air data, vertical speed, traffic comparisons or outgoing messages.

Track recent climb and descent separately. In each direction compare signed
changes in GPS height and raw device pressure altitude from the last point
where pressure followed at least 85% of GPS travel. Renew that reference
when the aircraft moves back to or past it. Faster pressure motion earns no
credit against a later seal. Allow up to 15 ft/min of opposing pressure drift
between fresh observations, never more than the opposing motion itself.
With at least 120 ft of GPS travel, a shortfall greater than 120 ft from
the 85% response rejects the device. Learned pressurization also rejects it.
The setting check still uses its separate elevation and temperature allowance.

Cabin evidence counts once flight is confirmed, or above 30 kt before that. A
phone indoors often has no speed, and its first GPS heights are not evidence.
Acknowledge each displayed cabin note once per isolation. If GPS availability
changes, the other note remains eligible. The GPS label stays, with a blank
value if necessary. Acknowledgement frees the line for an eligible weather
offer and leaves the dial and pressure decision alone. The next isolation
after a full following climb can raise both notes again.

## 4. FIS-B uplinks (`0x3010`)

**Measured.** A one-byte count precedes that many 432 B DO-282B UAT ground
uplink frames. One to four frames give 433, 865, 1,297 or 1,729 B after reassembly.
The ramp capture had 695 blocks in 377 s from a station at 40.8226° N,
74.5558° W, spanning all 32 time slots. Despite `app_data_valid=1`
(`b7=0x80`), all 424 application bytes per frame were zero.

**Decoder path.** The panel and direct GDL-90 links feed the same session
receiver. Information frame 0 carries product data. Frames 14 and 15 count
as lists of current reports and service status. Assemble a segmented file
by station, product, file ID and segment index before decoding. A repeated
six-byte header on a continuation is stripped. Radar blocks count as
received and are not drawn. Silence gives no assurance about restrictions.

**TWGO layout** (from public decoders, not yet seen on our receiver).
Byte offsets below start at zero. Virtual flights exercise these fields.
The ramp recording supports only the outer envelope described above.

- For products 8, 11, 12, 14 and 15 the six-byte file header gives the
  record format (high nibble of byte 0, 2 for text or 8 for graphics),
  count (high nibble of byte 1) and three DLAC location characters in
  bytes 2–4. Blank and empty locations are equivalent. Within a product,
  location, report year and 14-bit number identify both halves and any
  withdrawal. There is no per-record format byte.
- A text record starts with a 16-bit byte count, report number, seven-bit
  year and active bit (byte 4 mask `0x04`). DLAC text starts at byte 5.
  An inactive report withdraws both halves. Active empty text renews them.
- A graphic starts with a ten-bit byte count and report number. Bytes 3–4
  carry, most significant bit first, year (7), start year offset (2), end
  year offset (2), overlay record ID minus one (4) and label flag (1).
  Mask `0x01` selects a nine-byte label in place of two bytes. After the
  label come flags and status (low nibble 15 active, 13 withdrawn).
  Only product 14 with flag `0x40` has three qualifier bytes.
- The next two bytes carry applicability, date format, geometry, operator
  and vertex count minus one (six bits). For TFRs the report year is its
  last digit. Resolve it to the latest matching year by reception, then
  add each offset separately to interpret month/day/hour/minute UTC.
  Invalid or contradictory bounds leave validity unknown. The APDU clock
  does not establish the issue time or the year of either bound.
- Polygon types 3/4 carry six-byte longitude, latitude and height triples
  (19, 19 and 10 bits, height in hundreds of feet, MSL/AGL). A ring may
  span consecutive records of the same report and geometry, with up to
  64 vertices per record and an optional repeated join vertex. The sender
  must close the ring. A paired footprint sends the upper ring first.
- Types 7/8 carry one cylinder per 14 bytes, MSL/AGL. The two centres use
  18-bit coordinates, heights use seven bits in 500 ft steps and both
  nine-bit radii use **0.2 NM** steps. Raw 150 means 30 NM. Only matching
  centres and radii, increasing heights and a zero final alpha byte give
  a supported cylinder. Incomplete or unsupported geometry is withheld.

**Product 8 reception.** Text controls classification. Only `NOTAM-TFR`
is a confirmed restriction. A graphic awaiting text can be shown with
“Text not seen” for blank locations and numbers 1–9999. Count `NOTAM-D`
and `NOTAM-FDC` separately. Show `FIS-B` unavailability text numbered
10000–11999 for 20 minutes after the last reception.

A replacement follows reception order. A superseded version needs a new
header to return. An active copy after withdrawal needs a later header.
A text change leaves the last shape marked until graphic confirmation.
The Receivers page distinguishes time since receipt from product age.
An unknown end keeps the outline visible with a warning after an hour
of silence. Internet and receiver outlines remain independent. Matching
FDC numbers allow comparison of vertical limits and times. Consult the
full NOTAM when they differ.

## 5. Device, GPS, attitude and traffic

### Device channels (`svc=0x10`)

**Measured** body lengths and contents

| ID | Body |
|---|---|
| `0x1000` | Device information, Flight Stream 210 version 2.91 |
| `0x1003` | One status byte `0x01` |
| `0x1006` | 48 B, two 24-byte entries `[u16 type, u16 flags, char[12] model, char[8] software]`. Seen `GTN 650` / `6.73` and `GTX 345` / `3.41`. |
| `0x1007` | 5 B at 1 Hz, including `u32-LE` uptime in milliseconds |
| `0x1008` | 948 B paired-device table. **Private. Never log or retain it.** |
| `0x1009` | 34 B compact mirror of the inventory |
| `0x100A` | One byte `0x0C` |
| `0x1010–0x1019` | Throughput test streams, 1 KB to 1 MB. **Never subscribe, even in a probe.** |

### GPS (`svc=0x20`)

**Measured.** The faster twins advance in 0.20 s steps.

| Sentence | 1 Hz | 5 Hz |
|---|---|---|
| `$GPGGA` | `0x2000` | `0x2001` |
| `$GPRMC` | `0x2002` | `0x2003` |
| `$GPGSA` | `0x2004` | `0x2005` |

GGA reported 55.8 m MSL and a 33.7 m geoid separation. RMC reported
`012.1°W` variation. Fix status (`0x2010`, 2 B) changed from `00 00`
(unlocked) to `02 04` (3D/DGPS lock).

### AHRS (`svc=0x21`)

**Measured.** On this installation `0x2100` sent 16 B at 5 Hz, with header
`0x103F6403` and six `i16-LE` words. `w0..w2` give magnetic heading, pitch and roll in units of
`180/32768` degrees. `0x2101` uses the same structure at 10 Hz, but 50.8% of
adjacent samples were identical. Stay on `0x2100`. `0x2110` sent one byte
`0x01` at 10 Hz.

**Provisional interpretation of bytes 10–15.** The measured column gives
ramp readings. The calculated column projects gravity onto the axes at rest.
One mg here means one thousandth of standard gravity.

| Word | Provisional quantity and scale | Measured | Calculated (counts) |
|---|---|---|---|
| `w3` (10–11) | Lateral acceleration, about 1 mg/count | −6.2 counts at +0.38° roll | `−1000 sin(0.38°) ≈ −6.6` |
| `w4` (12–13) | Longitudinal acceleration, about 1 mg/count | −39.5 counts at +2.09° nose-up | `−1000 sin(2.09°) ≈ −36.5` |
| `w5` (14–15) | Yaw rate, about 32 counts per degree per second | Near zero at rest | No static scale check |

At that pitch, the change in normal load would be only
`1000 × (cos(2.09°) − 1) ≈ −0.7` counts. **Never display `w4` as G.**
**Do not label `w5` as turn rate.** All three interpretations require flight validation.

### Traffic (`svc=0x30`)

**Measured.** Legacy `0x3000` uses 27 B per target. `0x3002` has a leading
`0x00` and 31-byte slots. Before GPS lock it carried 32 B (ownship alone),
then 962 B (ownship and 30 targets). Slot 0 carries ownship identity and
pressure altitude. Its byte 26 tracked fix integrity, changing from `0x00`
unlocked to `0x0C–0x0F` locked.

## 6. Dev diagnostics

Staging builds provide **Receivers → Next session** and **Receivers → Panel wire log**,
a rolling `connext-dev.log` and [version 2 flight folders](connext-recording-format.md).
Ground sweeps use one-shot polls. They exclude paired devices, throughput tests,
0x2101 and the three production GPS twins. No sweep owns a subscription.

The 1 Hz registration stays in place. The controller requests the three 5 Hz
channels once after registration only if CAPS offers all three with subtype
zero. CAPS contains 8–256 unique little-endian (u16 ID, u16 subtype) pairs.

### Receiver status and equipment

In status JSON, `panel_gps.features` uses lowercase four-digit hex IDs, adding
`/ssss` for a nonzero subtype. Only valid CAPS enables labelled feature rows.

| State | Meaning |
|---|---|
| `not_offered` | The tuple is absent from valid CAPS. |
| `silent` | The panel offers the tuple but no usable report arrived in the last 10 s. |
| `live` | A usable report arrived less than 10 s ago. `age_ms` measures time since the latest one. |

For a live feature, `rate_hz` is **null** until two distinct arrival times
exist. It uses the number of intervals divided by elapsed seconds for up
to 128 receipts in the last 10 s. A rejected report increments `rejected`
and records a `reason` without refreshing the feature. `panel_gps.issues`
counts reasons, including anomalies in partially usable reports.

`panel_gps.route_controls` is false only when valid CAPS omits
`0x5002/0x1000`. Missing or damaged CAPS and a disconnected receiver leave
the controls visible. The send checks still apply.

After authentication, poll `0x1006/0` once if advertised. The control body is
`00 00 00 00 01 06 10 00 00`. The first valid `0x1009` body (1–1024 opaque
bytes) sets the baseline. Each change starts a new poll budget. A damaged
list allows one retry, for at most two polls per connection or change.
A valid list contains one or more complete 24-byte entries with printable
model and software fields. `panel_gps.equipment` combines panel identity
and the last good list. An omitted box gives no evidence of power state.

While a replacement is pending, `panel_gps.equipment_status` marks the
retained list `Updating`, then `Last reported` after 10 s without a good
reply. A valid replacement clears the label. With no pending retained list
the field is null. A connection reset clears the list and mirror.

### Link and motion

After 5 s without panel contact, `panel_link_silent` becomes true. The first
status poll then starts one 5 s `panel_link_notice` reading `Panel link lost`.
Outside that interval the notice is null. The route stays. A new contact
clears the notice and rearms it. Landing or starting a plan does neither.

For turn rate and staging slip, verify the `0x2100` cadence on each connection.
Use at least 2 s of arrivals, with a 2.25 s rolling lookback. Count batched samples
individually. A mean outside 160–250 ms suppresses both cues and increments
`Heading rate not 5 Hz` in `panel_motion_issues`. A brief heading interruption
breaks the slope window but keeps cadence history. A connection reset or
2 s without AHRS arrivals requires fresh cadence evidence. The cues also
require fresh, selected panel attitude and at least 600 ms of continuous
heading. A gap over 500 ms breaks continuity.

### Traffic and GPS

On `0x3002`, only header zero permits ownship identification. A zero header
alone is a live empty report. Keep complete 31-byte slots even with an
unknown header or an incomplete tail. Count `Unknown traffic header` and
`Incomplete traffic slot` independently. An empty body, a partial slot
alone or an unknown header without any complete slot cannot refresh traffic.

`panel_gps` also has `fast`, `bad_checksum` and `missing_checksum`.
The two-byte `0x2010` fix status is distinct from NMEA text on that channel.
A velocity sentence can supply velocity without refreshing fix status.

GGA and RMC join by UTC millisecond across midnight. GSA has no UTC field.
Associate it with an adjacent fix in the same rate group within the 150 ms
window. Three complete fast fixes in two seconds enable the high rate.
A 1.5 second loss returns to the base rate. Newer slow fixes remain eligible
during that interval. Emit a UTC only once. A present, incorrect NMEA XOR
checksum discards the sentence. A missing checksum is counted and accepted.

## Open questions

The [catalogue](../flight-tests/catalog.toml) defines the thresholds. Open
[Next session](../flight-tests/README.md) for the ramp sequence. Observations
alone establish presence. They do not establish field meanings or change a live setting.

| Question | Catalogue coverage and limits |
| --- | --- |
| Does the equipment inventory change? | `boxes` compares layout and status. `unknown-data` records channel counts, lengths, distinct bodies, bounded previews and the first example, including `0x1006` flags, the last byte of `0x1007`, `0x1009` and `0x100A`. **Uncovered** are compact field boundaries, type, flag and padding semantics and the purpose of the extra byte and `0x100A`. |
| Do the 14 subtype `0x2000` or empty air-data channels respond? | `silent-channels` checks empty replies. `unknown-data` locates examples. **Uncovered** are the conditions that cause a value to appear. |
| What are the acceleration axes, signs, zeros and scale? | `ahrs-w3-bias` compares straight and coordinated flight. A coordinated turn alone cannot measure slip scale. `ahrs-w3-scale` checks lateral sign and counts per mg. `ahrs-w4-axis` compares longitudinal acceleration with normal load. **Uncovered** are independent fourth-axis bias and scale calibration. |
| Does yaw follow body or heading rate, at 32 or 32.768 counts per degree per second? | `ahrs-w5-rate` tests all four hypotheses across bank angles. |
| Is the inbound hold course magnetic or true? | `hold-course` compares the typed course and raw value using a fresh position and at least 0.7° absolute local variation. A left-turn entry also supplies a course. `hold-turn`, `hold-distance` and `hold-altitude` check the respective fields independently. `hold-unknown` keeps each unfamiliar text with its first time. **Uncovered** are the meanings of fields 2, 4 and 6, unknown letters and extra fields. |
| Which variation does OBS use? When does it switch? | `obs-variation` compares local and independently supplied station variation. `obs-to-from` checks the switch near the fix. |
| What survives a route send or panel restart? | `fpl-constraints-survive` checks the two panel readings. `fpl-send-latency` measures the matching reply. `fpl-gtn-restart` checks the restored route. `fpl-sequencing` retains messages around passage, approach and possible missed approach for manual review. |
| Which FIS-B wire forms actually arrive? | `fisb-fields` counts blank and populated locations, labels, qualifiers, repeated headers, rings across records, altitude pairs, radius, alpha, year offsets, all four APDU clocks, empty renewals, amendments, withdrawals, later reactivations, outage text and frame 14 and 15 intervals by station. **Uncovered** are the meaning of unseen or rejected layouts, exact padding conventions and authoritative ordering across stations. |
| Are products, ages, segments and archive comparisons sound? | `fisb-products`, `fisb-age`, `fisb-segments` and `fisb-reception` check airborne product types, clocks, assembly and station range. `fisb-text`, `fisb-advisories`, `fisb-tfr` and `fisb-radar` require independent references. **Uncovered** is the duration of a weather reception gap. A ramp sample cannot establish airborne coverage. |
| How often are fast fixes missing? Is the link responsive? | `gps-5hz` reports received intervals per elapsed second, missing epochs as a share of expected epochs, longest UTC gap, fallback count and sweep overlap. Only intervals outside sweeps vote. `link-health` measures contact gaps and losses. **Uncovered** is the cause of any loss. |
| Do ownship, traffic and alerts agree with an independent source? | `traffic-slots` compares traffic and ownship with an archive. |
| How do the altitude sources behave? | `alt-baro-field` needs the recorded setting and a field reference. `alt-cabin-suction`, `alt-cabin-behaviour` and `alt-check-false-alarms` check speed offsets, cabin response and candidate alerts. |
| What requires another installation? | `gps-only-navigator` checks for attitude on a navigator-only sample. `pressurized-cabin` requires a declared pressurized aircraft. |

The three inventories use `seen` and `not seen`. Each rejected weather payload
is grouped by product (unknown if unreadable) and reason, with count and first
example. Times are elapsed milliseconds within the indicated recording. Record
numbers start at one in each part, include comment lines and point to the first
wire fragment of the recorded message. For segmented files, inspect the completing
message and preceding segments. Equipment and traffic identity data and text-like
previews are withheld. Consult the private original for manual decoding.
