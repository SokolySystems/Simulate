"""Build the table of the marker beacons on the approaches of the United States.

    python3 tools/build_markers.py <NASR CSV zip>

The zip is the FAA's 28-day NASR subscription in its CSV form.
"""

import csv
import io
from pathlib import Path
import sys
import zipfile

KINDS = {"OM", "MM", "IM"}


def rows(path, member):
    with zipfile.ZipFile(path) as archive:
        name = next(n for n in archive.namelist() if Path(n).name == member)
        with archive.open(name) as fh:
            yield from csv.DictReader(io.TextIOWrapper(fh, encoding="utf-8-sig"))


def key(row):
    return tuple(row[k] for k in ("SITE_NO", "RWY_END_ID", "ILS_LOC_ID", "SYSTEM_TYPE_CODE"))


def main(path):
    courses, heights = {}, {}
    for row in rows(path, "ILS_BASE.csv"):
        if row["APCH_BEAR"] and row["MAG_VAR"]:
            west = row["MAG_VAR_HEMIS"] == "W"
            variation = float(row["MAG_VAR"]) * (-1 if west else 1)
            courses[key(row)] = (float(row["APCH_BEAR"]) + variation) % 360
            heights[key(row)] = row["SITE_ELEVATION"]
    found, date = [], ""
    for row in rows(path, "ILS_MKR.csv"):
        date = row["EFF_DATE"]
        # A compass locator alone transmits no marker beam.
        beam = row["MKR_FAC_TYPE_CODE"] != "R"
        works = row["COMPONENT_STATUS"].startswith("OPERATIONAL")
        if not (beam and works and row["ILS_COMP_TYPE_CODE"] in KINDS and key(row) in courses):
            continue
        # Where the beacon's own height is not surveyed, that of its localizer.
        height = float(row["SITE_ELEVATION"] or heights[key(row)])
        found.append((
            row["ILS_COMP_TYPE_CODE"], float(row["LAT_DECIMAL"]), float(row["LONG_DECIMAL"]),
            height, courses[key(row)], row["ARPT_ID"], row["RWY_END_ID"],
        ))
    found.sort(key=lambda m: (m[5], m[6], m[0]))
    lines = [
        f"# Marker beacons: FAA NASR ILS_MKR.csv and ILS_BASE.csv, effective {date}.",
        "# Made by tools/build_markers.py. Kind, latitude, longitude, feet above mean sea",
        "# level, true course of the approach, airport, runway.",
    ]
    lines += [
        f"{kind} {lat:.5f} {lon:.5f} {ft:.0f} {course:.1f} {airport} {runway}"
        for kind, lat, lon, ft, course, airport, runway in found
    ]
    table = Path(__file__).resolve().parents[1] / "data" / "markers.txt"
    table.write_text("\n".join(lines) + "\n")
    print(len(found), "marker beacons")


if __name__ == "__main__":
    main(sys.argv[1])
