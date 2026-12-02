#!/usr/bin/env python3
"""Builds compact mmap-friendly `SIMWPT02` (`nasr_waypoints.bin`) from FAA 28-Day NASR CSV zip."""

from __future__ import annotations

import csv
import io
import os
import struct
import sys
import zipfile


KIND_AIRPORT = 0
KIND_VORTAC = 1
KIND_VORDME = 2
KIND_VOR = 3
KIND_TACAN = 4
KIND_NDB = 5
KIND_FIX = 6
KIND_VFR = 7
KIND_DME = 8
KIND_NDB_DME = 9
KIND_HELIPORT = 10
KIND_SEAPLANE = 11

# Airport flags (lower 16 bits of u32 flags)
FLAG_APT_TOWERED = 1 << 0
FLAG_APT_HARD_SURFACE = 1 << 1
FLAG_APT_HAS_FUEL = 1 << 2
FLAG_APT_HAS_BEACON = 1 << 3
FLAG_APT_HAS_LIGHTING = 1 << 4
FLAG_APT_LIGHTING_PART_TIME = 1 << 5
FLAG_APT_PRIVATE = 1 << 6
FLAG_APT_MILITARY = 1 << 7
FLAG_APT_LONG_RWY_OVER_8069 = 1 << 8
FLAG_APT_CROSS_RUNWAY = 1 << 9
FLAG_APT_BEACON_PART_TIME = 1 << 10

# Fix flags (upper 16 bits of u32 flags)
FLAG_FIX_COMPULSORY = 1 << 16
FLAG_FIX_RNAV_WP = 1 << 17
FLAG_FIX_REPORTING = 1 << 18
FLAG_FIX_CNF = 1 << 19
FLAG_FIX_MILITARY = 1 << 20

HARD_SURFACE_TOKENS = frozenset({"ASPH", "CONC", "PEM", "BRICK", "BEDROCK", "BITUM"})
MILITARY_OWNERSHIP = frozenset({"MA", "MN", "MR", "CG"})


def is_hard_surface(surface_code: str) -> bool:
    tokens = {
        tok.strip().upper()
        for tok in surface_code.replace("/", "-").split("-")
        if tok.strip()
    }
    return bool(tokens & HARD_SURFACE_TOKENS)


def classify_navaid(nav_type: str) -> int | None:
    upper = nav_type.strip().upper()
    if "VORTAC" in upper:
        return KIND_VORTAC
    if "VOR/DME" in upper or "VORDME" in upper:
        return KIND_VORDME
    if upper in ("VOR", "VOT"):
        return KIND_VOR
    if "NDB/DME" in upper or "NDB-DME" in upper:
        return KIND_NDB_DME
    if "TACAN" in upper:
        return KIND_TACAN
    if upper == "DME":
        return KIND_DME
    if "NDB" in upper:
        return KIND_NDB
    return None


def classify_fix(use_code: str, ident: str, compulsory_raw: str) -> tuple[int, int]:
    upper = use_code.strip().upper()
    flags = 0
    if compulsory_raw.strip():
        flags |= FLAG_FIX_COMPULSORY
    if upper == "CN":
        flags |= FLAG_FIX_CNF
        return KIND_FIX, flags
    if upper == "VFR" or ident.startswith("VP"):
        return KIND_VFR, flags
    if upper in ("MR", "MW"):
        flags |= FLAG_FIX_MILITARY
    if upper in ("WP", "MW", "NRS"):
        flags |= FLAG_FIX_RNAV_WP
        return KIND_FIX, flags
    if upper in ("RP", "MR", "RADAR"):
        flags |= FLAG_FIX_REPORTING
        return KIND_FIX, flags
    flags |= FLAG_FIX_RNAV_WP
    return KIND_FIX, flags


def ascii_clean(raw: str, max_len: int) -> bytes:
    cleaned = "".join(ch if 32 <= ord(ch) <= 126 else " " for ch in raw.strip())
    return cleaned[:max_len].encode("ascii", errors="ignore")


def encode_airport_aux(runways: list[tuple[int, bool, bool, bool, int | None]]) -> tuple[int, int, int]:
    """Computes (extra_flags, aux0, aux1) from airport runway tuples."""
    if not runways:
        return 0, 0xFFFF, 0

    longest_any = max(r[0] for r in runways)
    hard_rwys = [r for r in runways if r[1] and r[0] >= 1500]
    has_hard = bool(hard_rwys)
    has_lighting = any(r[2] for r in runways)
    has_nstd_lighting = any(r[3] for r in runways)

    extra_flags = 0
    if has_hard:
        extra_flags |= FLAG_APT_HARD_SURFACE
    if has_lighting:
        extra_flags |= FLAG_APT_HAS_LIGHTING
    if has_nstd_lighting:
        extra_flags |= FLAG_APT_LIGHTING_PART_TIME

    longest_hard = max((r[0] for r in hard_rwys), default=0)
    if longest_hard > 8069:
        extra_flags |= FLAG_APT_LONG_RWY_OVER_8069

    # Primary runway alignment comes from longest hard runway (or longest overall if soft)
    pool = hard_rwys if hard_rwys else runways
    pool_sorted = sorted(pool, key=lambda r: r[0], reverse=True)
    primary_hdg: int | None = None
    for _, _, _, _, hdg in pool_sorted:
        if hdg is not None:
            primary_hdg = hdg % 180
            break

    sec_step = 0x7F
    if primary_hdg is not None:
        for _, _, _, _, hdg in pool_sorted:
            if hdg is None:
                continue
            cand = hdg % 180
            diff = abs(cand - primary_hdg)
            diff = min(diff, 180 - diff)
            if diff >= 25:
                sec_step = (round(cand / 15.0) % 12) & 0x7F
                extra_flags |= FLAG_APT_CROSS_RUNWAY
                break

    prim_bits = (primary_hdg & 0x1FF) if primary_hdg is not None else 0x1FF
    aux0 = ((sec_step & 0x7F) << 9) | prim_bits

    hundreds, rem = divmod(longest_any, 100)
    aux1 = min(hundreds + (1 if rem >= 70 else 0), 65535)
    return extra_flags, aux0, aux1


def build_pack(nasr_zip_path: str, output_path: str) -> None:
    # Tuple: (ident8, kind, state2, lat_e6, lon_e6, detail_bytes, flags, aux0, aux1)
    records: list[tuple[bytes, int, bytes, int, int, bytes, int, int, int]] = []

    with zipfile.ZipFile(nasr_zip_path, "r") as outer:
        csv_zips = [n for n in outer.namelist() if n.startswith("CSV_Data/") and n.endswith("_CSV.zip")]
        if not csv_zips:
            raise RuntimeError(f"No CSV_Data/*_CSV.zip found inside {nasr_zip_path}")
        inner_bytes = outer.read(csv_zips[0])

    with zipfile.ZipFile(io.BytesIO(inner_bytes), "r") as inner:
        # 1. Load true runway alignments from APT_RWY_END.csv
        end_hdg_map: dict[tuple[str, str], int] = {}
        with io.TextIOWrapper(inner.open("APT_RWY_END.csv"), encoding="latin-1") as end_file:
            for row in csv.DictReader(end_file):
                site = (row.get("SITE_NO") or "").strip()
                rwy_id = (row.get("RWY_ID") or "").strip()
                align_raw = (row.get("TRUE_ALIGNMENT") or "").strip()
                if not site or not rwy_id or not align_raw:
                    continue
                try:
                    hdg = int(round(float(align_raw))) % 180
                except ValueError:
                    continue
                key = (site, rwy_id)
                if key not in end_hdg_map:
                    end_hdg_map[key] = hdg

        # 2. Load runway summaries per SITE_NO from APT_RWY.csv
        site_runways: dict[str, list[tuple[int, bool, bool, bool, int | None]]] = {}
        with io.TextIOWrapper(inner.open("APT_RWY.csv"), encoding="latin-1") as rwy_file:
            for row in csv.DictReader(rwy_file):
                site = (row.get("SITE_NO") or "").strip()
                rwy_id = (row.get("RWY_ID") or "").strip()
                if not site:
                    continue
                try:
                    length_ft = int(round(float(row.get("RWY_LEN") or "0")))
                except ValueError:
                    length_ft = 0
                surf = (row.get("SURFACE_TYPE_CODE") or "").strip()
                lgt_code = (row.get("RWY_LGT_CODE") or "").strip().upper()
                has_rwy_lgt = bool(lgt_code) and lgt_code != "NONE"
                is_nstd_lgt = lgt_code == "NSTD"
                hdg = end_hdg_map.get((site, rwy_id))
                site_runways.setdefault(site, []).append(
                    (length_ft, is_hard_surface(surf), has_rwy_lgt, is_nstd_lgt, hdg)
                )

        # 3. Parse APT_BASE.csv with rich operational flags
        with io.TextIOWrapper(inner.open("APT_BASE.csv"), encoding="latin-1") as apt_file:
            for row in csv.DictReader(apt_file):
                if (row.get("ARPT_STATUS") or "").strip().upper() != "O":
                    continue
                site = (row.get("SITE_NO") or "").strip()
                site_type = (row.get("SITE_TYPE_CODE") or "").strip().upper()
                ownership = (row.get("OWNERSHIP_TYPE_CODE") or "").strip().upper()
                use_code = (row.get("FACILITY_USE_CODE") or "").strip().upper()

                rwys = site_runways.get(site, [])
                longest_ft = max((r[0] for r in rwys), default=0)

                if site_type == "H":
                    if use_code != "PU" and ownership not in MILITARY_OWNERSHIP:
                        continue
                    kind = KIND_HELIPORT
                elif site_type == "C":
                    if use_code != "PU" and longest_ft < 2000:
                        continue
                    kind = KIND_SEAPLANE
                elif site_type == "A":
                    # Include all public/military airports + meaningful private airfields (>= 1500 ft or hard)
                    has_meaningful_rwy = longest_ft >= 1500 or any(r[1] for r in rwys)
                    if use_code != "PU" and ownership not in MILITARY_OWNERSHIP and not has_meaningful_rwy:
                        continue
                    kind = KIND_AIRPORT
                else:
                    continue

                arpt_id = (row.get("ARPT_ID") or "").strip().upper()
                icao_id = (row.get("ICAO_ID") or "").strip().upper()
                primary_id = icao_id if (len(icao_id) == 4 and icao_id.isalnum()) else arpt_id
                if not primary_id or len(primary_id) > 7 or not primary_id.isalnum():
                    continue
                try:
                    lat = float(row.get("LAT_DECIMAL") or "")
                    lon = float(row.get("LONG_DECIMAL") or "")
                except ValueError:
                    continue
                if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
                    continue

                flags, aux0, aux1 = encode_airport_aux(rwys)
                twr = (row.get("TWR_TYPE_CODE") or "").strip().upper()
                if twr.startswith("ATCT"):
                    flags |= FLAG_APT_TOWERED
                fuel_raw = (row.get("FUEL_TYPES") or "").strip().upper()
                if fuel_raw and fuel_raw != "NONE":
                    flags |= FLAG_APT_HAS_FUEL
                bcn_sked = (row.get("BCN_LGT_SKED") or "").strip().upper()
                bcn_col = (row.get("BCN_LENS_COLOR") or "").strip().upper()
                if bcn_sked == "SS-SR":
                    flags |= FLAG_APT_HAS_BEACON
                elif bcn_sked == "SEE RMK" or (bcn_col and bcn_col != "NONE"):
                    flags |= FLAG_APT_BEACON_PART_TIME
                lgt_sked = (row.get("LGT_SKED") or "").strip().upper()
                if (flags & FLAG_APT_HAS_LIGHTING) and lgt_sked == "SEE RMK":
                    flags |= FLAG_APT_LIGHTING_PART_TIME
                if use_code == "PR":
                    flags |= FLAG_APT_PRIVATE
                joint_use = (row.get("JOINT_USE_FLAG") or "").strip().upper() == "Y"
                if ownership in MILITARY_OWNERSHIP and not joint_use:
                    flags |= FLAG_APT_MILITARY

                name = (row.get("ARPT_NAME") or "").strip().title()
                city = (row.get("CITY") or "").strip().title()
                detail_str = f"{name} - {city}" if (name and city and city not in name) else name
                state = ascii_clean((row.get("STATE_CODE") or "").upper(), 2).ljust(2, b"\x00")
                ident = primary_id.encode("ascii").ljust(8, b"\x00")
                records.append((
                    ident,
                    kind,
                    state,
                    int(round(lat * 1_000_000.0)),
                    int(round(lon * 1_000_000.0)),
                    ascii_clean(detail_str, 56),
                    flags,
                    aux0,
                    aux1,
                ))

        # 4. NAV_BASE.csv
        with io.TextIOWrapper(inner.open("NAV_BASE.csv"), encoding="latin-1") as nav_file:
            for row in csv.DictReader(nav_file):
                status = (row.get("NAV_STATUS") or "").upper()
                if "OPERATIONAL" not in status:
                    continue
                ident_str = (row.get("NAV_ID") or "").strip().upper()
                if not ident_str or len(ident_str) > 7 or not ident_str.isalnum():
                    continue
                kind = classify_navaid(row.get("NAV_TYPE") or "")
                if kind is None:
                    continue
                try:
                    lat = float(row.get("LAT_DECIMAL") or "")
                    lon = float(row.get("LONG_DECIMAL") or "")
                except ValueError:
                    continue
                if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
                    continue
                name = (row.get("NAME") or "").strip().title()
                freq = (row.get("FREQ") or "").strip()
                chan = (row.get("CHAN") or "").strip()
                if freq:
                    unit = "kHz" if kind in (KIND_NDB, KIND_NDB_DME) else "MHz"
                    detail = f"{name} ({freq} {unit})" if name else f"{freq} {unit}"
                elif chan:
                    detail = f"{name} (CH {chan})" if name else f"CH {chan}"
                else:
                    detail = name
                mag_aux = 0xFFFF
                mag_raw = (row.get("MAG_VARN") or "").strip()
                mag_hemis = (row.get("MAG_VARN_HEMIS") or "").strip().upper()
                if mag_raw and mag_hemis in ("E", "W"):
                    try:
                        mag_deg = int(round(float(mag_raw)))
                        signed_deg = mag_deg if mag_hemis == "E" else -mag_deg
                        if -180 <= signed_deg <= 180:
                            mag_aux = (signed_deg + 180) & 0xFFFF
                    except ValueError:
                        pass
                state = ascii_clean((row.get("STATE_CODE") or "").upper(), 2).ljust(2, b"\x00")
                ident = ident_str.encode("ascii").ljust(8, b"\x00")
                records.append((
                    ident,
                    kind,
                    state,
                    int(round(lat * 1_000_000.0)),
                    int(round(lon * 1_000_000.0)),
                    ascii_clean(detail, 64),
                    0,
                    mag_aux,
                    0,
                ))

        # 5. FIX_BASE.csv
        with io.TextIOWrapper(inner.open("FIX_BASE.csv"), encoding="latin-1") as fix_file:
            for row in csv.DictReader(fix_file):
                ident_str = (row.get("FIX_ID") or "").strip().upper()
                if not ident_str or len(ident_str) > 7 or not ident_str.isalnum():
                    continue
                try:
                    lat = float(row.get("LAT_DECIMAL") or "")
                    lon = float(row.get("LONG_DECIMAL") or "")
                except ValueError:
                    continue
                if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
                    continue
                use_code = (row.get("FIX_USE_CODE") or "").strip()
                comp_raw = (row.get("COMPULSORY") or "").strip()
                kind, flags = classify_fix(use_code, ident_str, comp_raw)
                artcc = (row.get("ARTCC_ID_LOW") or row.get("ARTCC_ID_HIGH") or "").strip().upper()
                detail_str = f"{artcc} Center" if artcc else "Published Fix"
                state = ascii_clean((row.get("STATE_CODE") or "").upper(), 2).ljust(2, b"\x00")
                ident = ident_str.encode("ascii").ljust(8, b"\x00")
                records.append((
                    ident,
                    kind,
                    state,
                    int(round(lat * 1_000_000.0)),
                    int(round(lon * 1_000_000.0)),
                    ascii_clean(detail_str, 40),
                    flags,
                    0xFFFF,
                    0,
                ))

    records.sort(key=lambda r: (r[0], r[1], r[2]))

    string_pool = bytearray()
    pool_offsets: dict[bytes, tuple[int, int]] = {}
    table = bytearray()

    for ident, kind, state, lat_e6, lon_e6, detail, flags, aux0, aux1 in records:
        if not detail:
            offset, length = 0, 0
        else:
            cached = pool_offsets.get(detail)
            if cached is None:
                offset = len(string_pool)
                length = min(len(detail), 255)
                string_pool.extend(detail[:length])
                pool_offsets[detail] = (offset, length)
            else:
                offset, length = cached
        table.extend(
            struct.pack(
                "<8sBB2siiIIHH",
                ident,
                kind,
                length,
                state,
                lat_e6,
                lon_e6,
                offset,
                flags,
                aux0,
                aux1,
            )
        )

    os.makedirs(os.path.dirname(output_path), exist_ok=True)
    with open(output_path, "wb") as out:
        out.write(struct.pack("<8sII", b"SIMWPT02", 2, len(records)))
        out.write(table)
        out.write(string_pool)

    print(
        f"Built SIMWPT02 {output_path}: {len(records)} waypoints "
        f"({os.path.getsize(output_path) / (1024 * 1024):.2f} MiB)"
    )


if __name__ == "__main__":
    src = (
        sys.argv[1]
        if len(sys.argv) > 1
        else "/Users/fangluo/Flightbag/data/cache/2026-10-29/28DaySubscription_Effective_2026-10-29.zip"
    )
    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
    dst = (
        sys.argv[2]
        if len(sys.argv) > 2
        else os.path.join(repo_root, "target", "ipad-bundle-resources", "nasr_waypoints.bin")
    )
    build_pack(src, dst)
